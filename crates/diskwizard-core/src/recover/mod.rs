//! Recovery: extent reader (fragmented + resident + sparse), writer with
//! collision naming + atomic rename, post-write SHA-256 verification.
//!
//! Read-only-on-source invariant: the engine holds only the `Device` read
//! interface; the writer only ever touches `dest_dir` (BUILD-PLAN §5).

use crate::error::{Error, Result};
use crate::ntfs::attribute::{AttrData, ATTR_DATA};
use crate::ntfs::{NtfsVolume, ROOT_RECORD};
use crate::scan::FileNode;
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, serde::Serialize)]
pub struct RecoveryOutcome {
    pub path: String,
    pub bytes: u64,
    pub sha256: String,
    pub verified: bool,
}

/// Refuse destination overlapping the source (documented minimal guard:
/// canonical-path equality; volume-level check is Windows-platform-gated
/// roadmap — docs/ROADMAP.md).
fn assert_no_overlap(dest_dir: &Path, source: Option<&Path>) -> Result<()> {
    if let Some(src) = source {
        let d = std::fs::canonicalize(dest_dir).unwrap_or_else(|_| dest_dir.to_path_buf());
        let s = std::fs::canonicalize(src).unwrap_or_else(|_| src.to_path_buf());
        if d == s {
            return Err(Error::DestinationOverlapsSource);
        }
    }
    Ok(())
}

/// Windows-invalid filename chars (naming rules, PLATFORM-DOCS.md §1).
pub fn sanitize_name(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    for c in name.chars() {
        if matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*')
            || (c as u32) < 0x20
            || c == '\u{7F}'
        {
            out.push('_');
        } else {
            out.push(c);
        }
    }
    if out.is_empty() {
        out.push('_');
    }
    out
}

fn collision_free_path(dir: &Path, name: &str) -> Result<PathBuf> {
    let (stem, ext) = match name.rfind('.') {
        Some(i) if i > 0 => (&name[..i], &name[i..]),
        _ => (name, ""),
    };
    let mut candidate = dir.join(name);
    for n in 2..10_000u32 {
        if !candidate.exists() {
            return Ok(candidate);
        }
        candidate = dir.join(format!("{stem} ({n}){ext}"));
    }
    Err(Error::Limit("collision naming exhausted"))
}

/// Read the file's data through the same device layer and hash it.
pub fn read_data(
    volume: &NtfsVolume,
    node: &FileNode,
    sink: &mut dyn Write,
) -> Result<(u64, String)> {
    let mut hasher = Sha256::new();
    let mut total = 0u64;
    // Extraction budget: real_size (node.size) for non-resident data.
    // NOT initialized_size: Windows zeroes initialized_size on deleted
    // records — proven on a real volume (device-e2e run 46526525092: every
    // deleted file recovered as 0 bytes with the initialized-based budget,
    // while every live file was byte-identical; the freed extents are the
    // recoverable data, exactly what real_size covers). The references
    // budget real_size only (REF-NTFS-DEEP §4.2, must-fix #10).
    let budget = node.size;
    if let Some((_offset, _len)) = node.resident {
        // Resident: re-read the record (record bytes are not retained).
        let mut buf = Vec::new();
        volume.read_record(node.record, &mut buf)?;
        crate::ntfs::record::validate_and_fixup(&mut buf, volume.boot.bytes_per_sector)?;
        let hdr = crate::ntfs::record::parse_header(&buf)?;
        let attrs = crate::ntfs::attribute::iterate(
            &buf,
            hdr.attributes_offset as usize,
            hdr.used_size as usize,
        )?;
        for a in &attrs {
            if a.attr_type == ATTR_DATA && a.is_unnamed() {
                if let AttrData::Resident(r) = &a.data {
                    let end = (r.content_offset + r.content_len as usize).min(buf.len());
                    let bytes = &buf[r.content_offset.min(end)..end];
                    sink.write_all(bytes)?;
                    hasher.update(bytes);
                    total += bytes.len() as u64;
                    return Ok((total, hex::encode(hasher.finalize())));
                }
            }
        }
        return Err(Error::device("resident $DATA vanished on re-read", 0));
    }
    let runs = node
        .runs
        .as_ref()
        .ok_or_else(|| Error::parse("file has no data runs", 0))?;
    let cs = volume.cluster_size();
    if node.compressed {
        // Compressed $DATA: the LZNT1 read-through (REF-NTFSLIB §1/§7 —
        // the .mo line's compressed-copy driver: stage the stream in VCN
        // order — sparse extents contribute zeros — then decode one
        // compression unit at a time; a zero-header unit is stored raw).
        return read_compressed(volume, node, runs, cs, budget, sink);
    }
    let mut remaining = budget;
    for run in runs {
        if remaining == 0 {
            break;
        }
        let want = (run.clusters * cs).min(remaining);
        match run.lcn {
            Some(lcn) => {
                let phys = lcn * cs;
                let mut chunk = vec![0u8; want as usize];
                volume.device.read_at(phys, &mut chunk)?;
                sink.write_all(&chunk)?;
                hasher.update(&chunk);
            }
            None => {
                // sparse run: reads as zeros (documented NTFS semantics)
                let zeros = vec![0u8; want as usize];
                sink.write_all(&zeros)?;
                hasher.update(&zeros);
            }
        }
        total += want;
        remaining -= want;
    }
    Ok((total, hex::encode(hasher.finalize())))
}

/// Compressed-$DATA read-through: stage the run stream (VCN order, sparse
/// runs staging zeros — the reference's memset semantics, REF-NTFSLIB §7
/// `FUN_18005b3b0 @ :70491-71000`), then LZNT1-decode unit by unit
/// (`FUN_180020e90`, `ntfs/lznt1.rs`). The compression unit is
/// `2^field × bytes-per-cluster`: the field on default real volumes is 4
/// and the corpus's own ntfscopy site pins the canonical 16-cluster unit
/// (`FUN_1800799f0(ctx) << 4` @ :70557/:70583) — the two corpus sites
/// reconcile only under the exponent reading (PARITY-DELTAS).
fn read_compressed(
    volume: &NtfsVolume,
    node: &crate::scan::FileNode,
    runs: &[crate::ntfs::DataRun],
    cs: u64,
    budget: u64,
    sink: &mut dyn Write,
) -> Result<(u64, String)> {
    use crate::ntfs::lznt1;
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    // Stage the compressed stream in VCN order.
    let mut stream: Vec<u8> = Vec::new();
    for run in runs {
        let want = (run.clusters * cs) as usize;
        match run.lcn {
            Some(lcn) => {
                let phys = lcn * cs;
                let start = stream.len();
                stream.resize(start + want, 0);
                volume.device.read_at(phys, &mut stream[start..])?;
            }
            None => {
                // Sparse extents stage zeros (memset semantics, :70870).
                stream.resize(stream.len() + want, 0);
            }
        }
    }
    // The corpus's zero-unit refusal (`:0x1D`) fires for a compressed
    // attribute whose header carries no unit field — a damaged record. The
    // upper bound keeps the shift in-range for a u64 (implausible fields on
    // damaged records must not become a panic).
    if node.compression_unit == 0 || node.compression_unit >= 64 {
        return Err(Error::parse(
            "compressed $DATA carries an implausible compression-unit field",
            0,
        ));
    }
    let unit = (1u64 << node.compression_unit) * cs;
    let mut out: Vec<u8> = Vec::new();
    lznt1::decompress_stream(&stream, unit as usize, &mut out)?;
    // The logical size wins: intact streams decode to real_size; damage
    // can only yield less (or a typed error above), never more.
    let emit = (out.len() as u64).min(budget) as usize;
    sink.write_all(&out[..emit])?;
    hasher.update(&out[..emit]);
    Ok((emit as u64, hex::encode(hasher.finalize())))
}

/// Real recovery phases, reported while they happen — never estimated.
/// `Reading` covers the extent-reader extraction into the destination
/// (bytes written so far of the real_size budget); `Verifying` the
/// post-write re-read + hash. A monitor returning `false` aborts: the
/// in-flight temp file is removed and the call fails with
/// `Error::Cancelled` (the abort path that constructs it — error.rs:18 was
/// previously dead on this route). An abort during `Verifying` leaves the
/// already-written file in place (deleting recovered data would be worse)
/// and still reports `Cancelled`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecoveryPhase {
    Reading { bytes: u64, total: u64 },
    Verifying { bytes: u64, total: u64 },
}

/// Phase monitor: receives real phases; return `false` to abort.
pub type RecoveryMonitor<'a> = &'a mut dyn FnMut(RecoveryPhase) -> bool;

/// `Write` wrapper over the destination temp file: counts bytes, reports
/// `Reading` phases. A monitor abort becomes `ErrorKind::Interrupted` plus
/// the `cancelled` flag, which `recover_file_monitored` maps to
/// `Error::Cancelled` — the abort is never a silent partial write.
struct CountingSink<'w, 'm> {
    // Two independent lifetimes: the destination-file borrow ('w) must not
    // outlive the sink; the monitor reborrow ('m) moves back out at the end.
    inner: &'w mut dyn Write,
    written: u64,
    total: u64,
    monitor: Option<RecoveryMonitor<'m>>,
    cancelled: bool,
}

impl Write for CountingSink<'_, '_> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        if let Some(cb) = self.monitor.as_mut() {
            if !cb(RecoveryPhase::Reading {
                bytes: self.written + buf.len() as u64,
                total: self.total,
            }) {
                self.cancelled = true;
                // NOT ErrorKind::Interrupted: write_all treats Interrupted
                // as retryable and would loop forever on the abort.
                return Err(std::io::Error::other("recovery cancelled by monitor"));
            }
        }
        let n = self.inner.write(buf)?;
        self.written += n as u64;
        Ok(n)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.inner.flush()
    }
}

/// Recover one file to `dest_dir`. Writes to a temp file, renames atomically,
/// then re-reads the written file and verifies SHA-256 against the source hash.
pub fn recover_file(
    volume: &NtfsVolume,
    node: &FileNode,
    dest_dir: &Path,
    source: Option<&Path>,
) -> Result<RecoveryOutcome> {
    recover_file_monitored(volume, node, dest_dir, source, None)
}

/// `recover_file` with real phase reporting and mid-file cancellation.
/// See [`RecoveryPhase`] and [`RecoveryMonitor`].
pub fn recover_file_monitored(
    volume: &NtfsVolume,
    node: &FileNode,
    dest_dir: &Path,
    source: Option<&Path>,
    monitor: Option<RecoveryMonitor<'_>>,
) -> Result<RecoveryOutcome> {
    if node.is_directory {
        return Err(Error::Limit("cannot recover a directory as data"));
    }
    assert_no_overlap(dest_dir, source)?;
    std::fs::create_dir_all(dest_dir)
        .map_err(|e| Error::Io(std::io::Error::other(format!("create dest dir: {e}"))))?;
    let final_path = collision_free_path(dest_dir, &sanitize_name(&node.name))?;
    let tmp_path = dest_dir.join(format!(".dwtmp-{}-{}", ROOT_RECORD, node.record));
    let (bytes, sha, mut monitor) = {
        let mut tmp = std::fs::File::create(&tmp_path)?;
        let mut sink = CountingSink {
            inner: &mut tmp,
            written: 0,
            total: node.size,
            monitor,
            cancelled: false,
        };
        let r = read_data(volume, node, &mut sink);
        // Destructure (moves the monitor back out; drops the &mut file borrow).
        let CountingSink {
            monitor, cancelled, ..
        } = sink;
        if r.is_err() && cancelled {
            let _ = std::fs::remove_file(&tmp_path);
            return Err(Error::Cancelled);
        }
        match r {
            Ok((b, s)) => {
                tmp.flush()?;
                (b, s, monitor)
            }
            Err(e) => {
                let _ = std::fs::remove_file(&tmp_path);
                return Err(e);
            }
        }
    };
    std::fs::rename(&tmp_path, &final_path)?;
    // Post-write verification: re-read what we wrote and hash it.
    let mut written = std::fs::File::open(&final_path)?;
    let mut verifier = Sha256::new();
    let mut buf = vec![0u8; 128 * 1024];
    let mut read_total = 0u64;
    loop {
        let n = written.read(&mut buf)?;
        if n == 0 {
            break;
        }
        read_total += n as u64;
        if let Some(cb) = monitor.as_mut() {
            if !cb(RecoveryPhase::Verifying {
                bytes: read_total,
                total: bytes,
            }) {
                return Err(Error::Cancelled);
            }
        }
        verifier.update(&buf[..n]);
    }
    let written_sha = hex::encode(verifier.finalize());
    let verified = written_sha == sha && read_total == bytes;
    Ok(RecoveryOutcome {
        path: final_path.display().to_string(),
        bytes,
        sha256: sha,
        verified,
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn sanitize() {
        assert_eq!(super::sanitize_name("a<b>:c?"), "a_b__c_");
        assert_eq!(super::sanitize_name(""), "_");
    }
}
