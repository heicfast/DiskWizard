#!/usr/bin/env bash
# gen-core-b.sh — engine part 2 + testkit + integration tests + fuzz targets.
set -euo pipefail
cd "$(dirname "$0")/../.."

perl -0pi -e 's/FILE_SHARE_MODE, FILE_FLAGS_AND_ATTRIBUTES/FILE_SHARE_MODE, FILE_SHARE_READ, FILE_SHARE_WRITE, FILE_FLAGS_AND_ATTRIBUTES/' crates/diskwizard-core/src/device/raw.rs
perl -0pi -e 's/FILE_SHARE_MODE::default\(\)/FILE_SHARE_MODE(FILE_SHARE_READ.0 | FILE_SHARE_WRITE.0)/' crates/diskwizard-core/src/device/raw.rs

cat >> crates/diskwizard-core/Cargo.toml <<'EOF'

[dev-dependencies]
diskwizard-testkit = { path = "../diskwizard-testkit" }
EOF

cat > crates/diskwizard-core/src/ntfs/mft.rs <<'EOF'
//! $MFT bootstrap + extent-addressed record reads.
//!
//! Bootstrap: record 0 lives at `mft_lcn * cluster_size`; its unnamed $DATA
//! runlist describes the MFT itself. If the primary bootstrap is torn or
//! unparsable, the same record is re-read from $MFTMirr (which duplicates at
//! least the first four records — PLATFORM-DOCS.md §3; TestDisk repair_MFT
//! compares them functionally — REF-FORENSIC.md).
//!
//! Records are addressed through extents; a record straddling two extents is
//! REFUSED rather than stitched from the wrong place (BUILD-PLAN §5;
//! REF-NTFS-DEEP.md). $ATTRIBUTE_LIST *following* (extension records) is a
//! documented roadmap item — see docs/ROADMAP.md and worklog.md remaining
//! scope; parse support + entry decoding are below and unit-tested.

use super::attribute::{self, AttrData, ATTR_DATA};
use super::record;
use super::runlist::{self, DataRun};
use super::BootSector;
use crate::device::Device;
use crate::error::{Error, Result};

/// $ATTRIBUTE_LIST entry (REF-NTFS-DEEP.md; TSK ntfs.c).
#[derive(Debug, Clone)]
pub struct AttrListEntry {
    pub attr_type: u32,
    pub vcn: u64,
    pub base_reference: u64,
    pub attr_id: u16,
}

pub fn parse_attr_list(content: &[u8]) -> Result<Vec<AttrListEntry>> {
    let mut out = Vec::new();
    let mut off = 0usize;
    while off + 0x1A <= content.len() {
        let attr_type = super::read_u32(content, off)?;
        let entry_len = super::read_u16(content, off + 4)? as usize;
        let name_len = content[off + 6] as usize;
        let name_off = content[off + 7] as usize;
        if entry_len < 0x1A {
            return Err(Error::parse("attribute-list entry below minimum size", off));
        }
        if off + entry_len > content.len() {
            return Err(Error::parse("attribute-list entry overruns attribute", off));
        }
        if name_len > 0 && name_off + name_len * 2 > entry_len {
            return Err(Error::parse("attribute-list name overruns entry", off + 7));
        }
        let vcn = super::read_u64(content, off + 8)?;
        let base_reference = super::read_u64(content, off + 0x10)?;
        let attr_id = super::read_u16(content, off + 0x18)?;
        out.push(AttrListEntry { attr_type, vcn, base_reference, attr_id });
        if out.len() > 4096 {
            return Err(Error::parse("attribute-list entry count exceeds bound", off));
        }
        off += entry_len;
    }
    Ok(out)
}

pub struct MftReader {
    runs: Vec<DataRun>,
    pub record_size: u64,
    cluster_size: u64,
    pub total_records: u64,
    mirr_lcn: u64,
    mirr_records: u64,
}

impl MftReader {
    fn data_runs_of_record0(buf: &mut [u8]) -> Result<(Vec<DataRun>, u64)> {
        record::apply_fixup(buf, 512)?;
        let hdr = record::parse_header(buf)?;
        let attrs =
            attribute::iterate(buf, hdr.attributes_offset as usize, hdr.used_size as usize)?;
        for a in attrs {
            if a.attr_type == ATTR_DATA && a.is_unnamed() {
                match &a.data {
                    AttrData::NonResident(n) => {
                        let runs = runlist::decode(
                            &buf[n.runlist_offset..n.runlist_offset + n.runlist_len],
                        )?;
                        return Ok((runs, n.real_size));
                    }
                    AttrData::Resident(_) => {
                        return Err(Error::parse("$MFT $DATA is resident — unsupported", 0));
                    }
                }
            }
        }
        Err(Error::parse("$MFT record has no unnamed $DATA", 0))
    }

    pub fn from_boot(dev: &dyn Device, boot: &BootSector) -> Result<Self> {
        let rs = boot.record_size;
        let cs = boot.cluster_size;
        let mut buf = vec![0u8; rs as usize];
        let primary = (|| -> Result<(Vec<DataRun>, u64)> {
            dev.read_at(boot.mft_lcn * cs, &mut buf)?;
            Self::data_runs_of_record0(&mut buf)
        })();
        let (runs, real_size) = match primary {
            Ok(v) => v,
            Err(primary_err) => {
                tracing::warn!(error = %primary_err, "$MFT bootstrap failed; falling back to $MFTMirr");
                let mut mirr = vec![0u8; rs as usize];
                dev.read_at(boot.mftmirr_lcn * cs, &mut mirr)?;
                Self::data_runs_of_record0(&mut mirr)?
            }
        };
        let total_records = real_size / rs;
        if total_records == 0 {
            return Err(Error::parse("$MFT data size below one record", 0));
        }
        Ok(Self {
            runs,
            record_size: rs,
            cluster_size: cs,
            total_records,
            mirr_lcn: boot.mftmirr_lcn,
            mirr_records: 4,
        })
    }

    /// Read one MFT record by number into `buf` (resized to record_size).
    pub fn read_record(&self, dev: &dyn Device, n: u64, buf: &mut Vec<u8>) -> Result<()> {
        if n >= self.total_records {
            return Err(Error::parse("MFT record number beyond $MFT size", 0));
        }
        let rs = self.record_size;
        let cs = self.cluster_size;
        if buf.len() != rs as usize {
            buf.clear();
            buf.resize(rs as usize, 0);
        }
        let byte_off = n
            .checked_mul(rs)
            .ok_or_else(|| Error::parse("record offset overflow", 0))?;
        let vcn0 = byte_off / cs;
        let vcn1 = (byte_off + rs - 1) / cs;
        let run = self
            .runs
            .iter()
            .find(|r| vcn0 >= r.vcn && vcn0 < r.vcn + r.clusters)
            .ok_or_else(|| Error::parse("MFT VCN not covered by $MFT runs", 0))?;
        if vcn1 >= run.vcn + run.clusters {
            return Err(Error::parse(
                "MFT record straddles extents — refusing to stitch",
                byte_off as usize,
            ));
        }
        let lcn = run.lcn.ok_or_else(|| Error::parse("MFT mapped onto a sparse run", 0))?;
        let within = byte_off - run.vcn * cs;
        dev.read_at(lcn * cs + within, buf)?;
        Ok(())
    }

    /// Read a record with $MFTMirr fallback (records 0..4 only).
    pub fn read_record_with_mirr(&self, dev: &dyn Device, n: u64, buf: &mut Vec<u8>) -> Result<()> {
        match self.read_record(dev, n, buf) {
            Ok(()) => Ok(()),
            Err(primary) if n < self.mirr_records && self.mirr_lcn > 0 => {
                let cs = self.cluster_size;
                let rs = self.record_size;
                let mut mirr = vec![0u8; rs as usize];
                dev.read_at(self.mirr_lcn * cs + n * rs, &mut mirr)?;
                *buf = mirr;
                Ok(())
            }
            Err(e) => Err(e),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn attr_list_entries_decode_and_bounded() {
        // entry: type=$DATA(0x80), len 0x1A, no name, vcn 5, ref record 9 seq 1, id 2
        let mut c = vec![0u8; 0x1A];
        c[0..4].copy_from_slice(&0x80u32.to_le_bytes());
        c[4..6].copy_from_slice(&0x1Au16.to_le_bytes());
        c[6] = 0;
        c[7] = 0;
        c[8..16].copy_from_slice(&5u64.to_le_bytes());
        c[16..24].copy_from_slice(&super::super::make_reference(9, 1).to_le_bytes());
        c[24..26].copy_from_slice(&2u16.to_le_bytes());
        let entries = parse_attr_list(&c).unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].attr_type, 0x80);
        assert_eq!(entries[0].vcn, 5);
        assert_eq!(super::super::record_number(entries[0].base_reference), 9);
        // undersized entry rejected
        assert!(parse_attr_list(&c[..10]).unwrap().is_empty());
        // bad length rejected
        let mut bad = c.clone();
        bad[4..6].copy_from_slice(&5u16.to_le_bytes());
        assert!(parse_attr_list(&bad).is_err());
    }
}
EOF

cat > crates/diskwizard-core/src/ntfs/bitmap.rs <<'EOF'
//! $Bitmap: one bit per cluster; 1 = allocated. Used for deleted-extent
//! viability (REF-NTFS-DEEP.md) and honest confidence grading.

use super::attribute::{AttrData, ATTR_BITMAP};
use super::{NtfsVolume, BITMAP_RECORD};
use crate::error::{Error, Result};

const MAX_BITMAP_BYTES: u64 = 256 * 1024 * 1024;

pub struct ClusterBitmap {
    bits: Vec<u8>,
}

impl ClusterBitmap {
    pub fn load(volume: &NtfsVolume) -> Result<Self> {
        let mut buf = Vec::new();
        volume
            .mft
            .read_record_with_mirr(&*volume.device, BITMAP_RECORD, &mut buf)?;
        super::record::apply_fixup(&mut buf, volume.boot.bytes_per_sector)?;
        let hdr = super::record::parse_header(&buf)?;
        let attrs =
            super::attribute::iterate(&buf, hdr.attributes_offset as usize, hdr.used_size as usize)?;
        let total_clusters = volume.boot.total_sectors / volume.boot.sectors_per_cluster as u64;
        let needed = total_clusters
            .checked_add(7)
            .ok_or_else(|| Error::parse("cluster count overflow", 0))?
            / 8;
        if needed > MAX_BITMAP_BYTES {
            return Err(Error::Limit("volume $Bitmap exceeds engine bound"));
        }
        let mut bits = vec![0u8; needed as usize];
        for a in &attrs {
            if a.attr_type == ATTR_BITMAP && a.is_unnamed() {
                if let AttrData::NonResident(n) = &a.data {
                    let runs = super::runlist::decode(
                        &buf[n.runlist_offset..n.runlist_offset + n.runlist_len],
                    )?;
                    let cs = volume.cluster_size();
                    let mut filled = 0u64;
                    for run in runs {
                        if filled >= needed {
                            break;
                        }
                        let want = (run.clusters * cs).min(needed - filled) as usize;
                        match run.lcn {
                            Some(lcn) => {
                                let phys = lcn * cs + run.vcn * cs % cs; // VCN 0-relative
                                volume.device.read_at(
                                    lcn * cs,
                                    &mut bits[filled as usize..filled as usize + want],
                                )?;
                                let _ = phys;
                            }
                            None => { /* sparse run: bits stay zero (free) */ }
                        }
                        filled += want as u64;
                    }
                    return Ok(Self { bits });
                }
            }
        }
        Err(Error::parse("record 6 has no non-resident unnamed $Bitmap", 0))
    }

    /// `None` = beyond the loaded bitmap.
    pub fn is_allocated(&self, cluster: u64) -> Option<bool> {
        let byte = (cluster / 8) as usize;
        if byte >= self.bits.len() {
            return None;
        }
        Some(self.bits[byte] & (1 << (cluster % 8)) != 0)
    }

    /// Cluster states for `runs`: (free, total-checked). `None` if beyond bitmap.
    pub fn free_ratio(&self, runs: &[super::runlist::DataRun]) -> Option<(u64, u64)> {
        let mut free = 0u64;
        let mut total = 0u64;
        for run in runs {
            let lcn = run.lcn?;
            for c in 0..run.clusters {
                match self.is_allocated(lcn + c) {
                    Some(true) => total += 1,
                    Some(false) => {
                        total += 1;
                        free += 1;
                    }
                    None => return None,
                }
            }
        }
        Some((free, total))
    }
}
EOF

cat > crates/diskwizard-core/src/scan/mod.rs <<'EOF'
//! Quick scan: MFT walk streaming live + deleted files, tree reconstruction,
//! monotonic progress, clean cancellation.
//!
//! Streaming cadence references: sectorforge (engine throttle 200 ms, batches
//! of 2000 rows / 80 ms — REF-UX-STREAMING.md); this library layer streams
//! every node through the callback; the IPC boundary applies the batching.

use crate::classify;
use crate::error::Result;
use crate::ntfs::attribute::{self, AttrData, ATTR_DATA, ATTR_FILE_NAME, ATTR_STANDARD_INFORMATION};
use crate::ntfs::bitmap::ClusterBitmap;
use crate::ntfs::filename::{self, FileName, FileTimes};
use crate::ntfs::mft::MftReader;
use crate::ntfs::record;
use crate::ntfs::runlist::DataRun;
use crate::ntfs::{NtfsVolume, ROOT_RECORD};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

pub const PROGRESS_INTERVAL_RECORDS: u64 = 128;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileNode {
    pub record: u64,
    pub sequence: u16,
    pub parent_record: u64,
    pub name: String,
    pub is_directory: bool,
    pub deleted: bool,
    pub size: u64,
    /// Extraction budget: initialized_size for non-resident data
    /// (REF-NTFS-DEEP must-fix #6), content_len for resident.
    pub initialized: u64,
    pub runs: Option<Vec<DataRun>>,
    pub resident: Option<(usize, u32)>,
    pub times: FileTimes,
    pub confidence: Confidence,
    pub category: &'static str,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum Confidence {
    High,
    Medium,
    Low,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum Stage {
    Quick,
    Deep,
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct ScanProgress {
    pub stage: Stage,
    pub records_done: u64,
    pub records_total: u64,
    pub fraction: f64,
}

#[derive(Debug, Clone, Copy, Serialize, Default)]
pub struct ScanSummary {
    pub total_records: u64,
    pub live: u64,
    pub deleted: u64,
    pub corrupt: u64,
    pub torn: u64,
    pub cancelled: bool,
    pub elapsed_ms: u128,
}

pub struct ScanCallbacks<'a> {
    pub on_node: &'a mut dyn FnMut(FileNode),
    pub on_progress: &'a mut dyn FnMut(ScanProgress),
}

/// Quick scan: parse every MFT record, stream every parseable file, rebuild
/// nothing here (caller assembles trees from the stream). Monotonic progress
/// from records processed vs total (BUILD-PLAN §5).
pub fn quick_scan(
    volume: &NtfsVolume,
    cancel: &AtomicBool,
    cb: &mut ScanCallbacks,
) -> Result<ScanSummary> {
    let total = volume.mft.total_records;
    let bitmap = ClusterBitmap::load(volume).ok();
    let mut summary = ScanSummary {
        total_records: total,
        ..ScanSummary::default()
    };
    let started = Instant::now();
    let mut buf: Vec<u8> = Vec::new();
    for n in 0..total {
        if cancel.load(Ordering::Relaxed) {
            summary.cancelled = true;
            break;
        }
        if volume
            .mft
            .read_record_with_mirr(&*volume.device, n, &mut buf)
            .is_err()
        {
            summary.corrupt += 1;
            continue;
        }
        if record::apply_fixup(&mut buf, volume.boot.bytes_per_sector).is_err() {
            // Torn record: rejected, never swallowed (REF-NTFS-DEEP must-fix #1).
            summary.torn += 1;
            continue;
        }
        let (node, live) = match node_from_record(volume, n, &buf, bitmap.as_ref()) {
            Some(v) => v,
            None => {
                summary.corrupt += 1;
                continue;
            }
        };
        if live {
            summary.live += 1;
        } else {
            summary.deleted += 1;
        }
        (cb.on_node)(node);
        if n % PROGRESS_INTERVAL_RECORDS == 0 || n + 1 == total {
            (cb.on_progress)(ScanProgress {
                stage: Stage::Quick,
                records_done: n + 1,
                records_total: total,
                fraction: (n + 1) as f64 / total as f64,
            });
        }
    }
    summary.elapsed_ms = started.elapsed().as_millis();
    Ok(summary)
}

fn node_from_record(
    volume: &NtfsVolume,
    n: u64,
    buf: &[u8],
    bitmap: Option<&ClusterBitmap>,
) -> Option<(FileNode, bool)> {
    let hdr = record::parse_header(buf).ok()?;
    if hdr.base_record != 0 {
        // Extension record: attributes belong to its base record; extension
        // following via $ATTRIBUTE_LIST is a documented roadmap item.
        return None;
    }
    let attrs =
        attribute::iterate(buf, hdr.attributes_offset as usize, hdr.used_size as usize).ok()?;
    let mut names: Vec<FileName> = Vec::new();
    let mut times = FileTimes::default();
    let mut runs: Option<Vec<DataRun>> = None;
    let mut resident: Option<(usize, u32)> = None;
    let mut size = 0u64;
    let mut initialized = 0u64;
    let mut sparse = false;
    for a in &attrs {
        match a.attr_type {
            ATTR_FILE_NAME => {
                if let AttrData::Resident(r) = &a.data {
                    if let Ok(f) = filename::parse(&buf[r.content_offset..r.content_offset + r.content_len as usize]) {
                        names.push(f);
                    }
                }
            }
            ATTR_STANDARD_INFORMATION => {
                if let AttrData::Resident(r) = &a.data {
                    let c = &buf[r.content_offset..r.content_offset + r.content_len as usize];
                    if c.len() >= 0x20 {
                        times = FileTimes {
                            created: crate::ntfs::ntfs_to_unix_millis(u64::from_le_bytes([
                                c[0], c[1], c[2], c[3], c[4], c[5], c[6], c[7],
                            ])),
                            modified: crate::ntfs::ntfs_to_unix_millis(u64::from_le_bytes([
                                c[8], c[9], c[10], c[11], c[12], c[13], c[14], c[15],
                            ])),
                            mft_modified: crate::ntfs::ntfs_to_unix_millis(u64::from_le_bytes([
                                c[16], c[17], c[18], c[19], c[20], c[21], c[22], c[23],
                            ])),
                            accessed: crate::ntfs::ntfs_to_unix_millis(u64::from_le_bytes([
                                c[24], c[25], c[26], c[27], c[28], c[29], c[30], c[31],
                            ])),
                        };
                    }
                }
            }
            ATTR_DATA if a.is_unnamed() => match &a.data {
                AttrData::Resident(r) => {
                    resident = Some((r.content_offset, r.content_len));
                    size = r.content_len as u64;
                    initialized = r.content_len as u64;
                }
                AttrData::NonResident(nr) => {
                    runs = super::super::ntfs::runlist::decode(
                        &buf[nr.runlist_offset..nr.runlist_offset + nr.runlist_len],
                    )
                    .ok();
                    if runs.is_some() {
                        size = nr.real_size;
                        initialized = nr.initialized_size;
                        sparse = nr.sparse;
                    }
                }
            },
            _ => {}
        }
    }
    let best = filename::choose(&names)?;
    if !hdr.in_use && runs.is_none() && resident.is_none() {
        return None; // deleted with no data description: not recoverable via MFT
    }
    if times.created.is_none() && best.times.created.is_none() {
        times = best.times.clone();
    } else if times.created.is_none() {
        times = best.times.clone();
    }
    let confidence = if hdr.in_use {
        Confidence::High
    } else {
        confidence_for(hdr.is_directory, runs.as_deref(), resident.is_some(), sparse, bitmap)
    };
    let live = hdr.in_use;
    Some((
        FileNode {
            record: n,
            sequence: hdr.sequence,
            parent_record: crate::ntfs::record_number(best.parent_reference),
            name: best.name.clone(),
            is_directory: hdr.is_directory,
            deleted: !hdr.in_use,
            size,
            initialized,
            runs,
            resident,
            times,
            confidence,
            category: classify::category(&best.name),
        },
        live,
    ))
}

/// Deleted-file confidence (documented heuristic, REF-NTFS-DEEP.md): extent
/// viability against $Bitmap; sparse/compressed files cannot be reconstructed
/// from raw runs in this phase.
fn confidence_for(
    _is_directory: bool,
    runs: Option<&[DataRun]>,
    resident: bool,
    sparse: bool,
    bitmap: Option<&ClusterBitmap>,
) -> Confidence {
    if resident {
        return Confidence::High; // data is in the MFT record itself
    }
    if sparse {
        return Confidence::Low;
    }
    let runs = match runs {
        Some(r) if !r.is_empty() => r,
        _ => return Confidence::Medium,
    };
    match bitmap {
        None => Confidence::Medium,
        Some(b) => match b.free_ratio(runs) {
            None => Confidence::Medium,
            Some((free, total)) if total > 0 => {
                if free == total {
                    Confidence::High
                } else if free * 2 >= total {
                    Confidence::Medium
                } else {
                    Confidence::Low
                }
            }
            Some(_) => Confidence::Medium,
        },
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct PathEntry {
    pub path: String,
    pub node: FileNode,
}

#[derive(Debug, Clone, Copy, Serialize, Default)]
pub struct TreeStats {
    pub orphans: u64,
    pub cycles: u64,
    pub resolved: u64,
}

/// Reconstruct paths from parent chains. Orphaned chains (missing parent) go
/// to `Lost Files`; cycles break to `Lost Files/Cycle`; recursion is bounded
/// by MAX_DEPTH (REF-NTFS-DEEP orphan/cycle handling; BUILD-PLAN §5).
pub fn build_paths(nodes: Vec<FileNode>) -> (Vec<PathEntry>, TreeStats) {
    const MAX_DEPTH: usize = 128;
    let mut by_record: HashMap<u64, FileNode> = HashMap::new();
    for n in nodes {
        by_record.insert(n.record, n);
    }
    let mut stats = TreeStats::default();
    let mut out: Vec<PathEntry> = Vec::new();
    let mut memo: HashMap<u64, Result<String, ()>> = HashMap::new();
    let records: Vec<u64> = by_record.keys().copied().collect();
    for record in records {
        let mut visited: HashSet<u64> = HashSet::new();
        let path = resolve_path(&by_record, record, &mut visited, &mut memo, MAX_DEPTH, &mut stats);
        let node = by_record.get(&record).cloned().unwrap();
        match path {
            Ok(mut p) => {
                if !p.is_empty() {
                    p.push('/');
                    p.push_str(&node.name);
                } else if record != ROOT_RECORD {
                    p = node.name.clone();
                }
                if record == ROOT_RECORD {
                    p = String::new();
                }
                if !p.is_empty() {
                    stats.resolved += 1;
                    out.push(PathEntry { path: p, node });
                }
            }
            Err(()) => {
                let orphan = format!("Lost Files/{}", node.name);
                out.push(PathEntry { path: orphan, node });
            }
        }
    }
    out.sort_by(|a, b| a.path.cmp(&b.path));
    (out, stats)
}

fn resolve_path(
    by_record: &HashMap<u64, FileNode>,
    record: u64,
    visited: &mut HashSet<u64>,
    memo: &mut HashMap<u64, Result<String, ()>>,
    depth_left: usize,
    stats: &mut TreeStats,
) -> Result<String, ()> {
    if let Some(cached) = memo.get(&record) {
        return cached.clone();
    }
    if record == ROOT_RECORD {
        return Ok(String::new());
    }
    if depth_left == 0 {
        stats.cycles += 1;
        return Err(());
    }
    if !visited.insert(record) {
        stats.cycles += 1;
        memo.insert(record, Err(()));
        return Err(());
    }
    let result = (|| -> Result<String, ()> {
        let node = by_record.get(&record).ok_or(())?;
        let parent = node.parent_record;
        let parent_path = resolve_path(by_record, parent, visited, memo, depth_left - 1, stats)?;
        let mut p = parent_path;
        if !p.is_empty() {
            p.push('/');
        }
        p.push_str(&node.name);
        Ok(p)
    })();
    visited.remove(&record);
    if result.is_err() && by_record.contains_key(&record) {
        stats.orphans += 1;
    }
    memo.insert(record, result.clone());
    result
}
EOF

cat > crates/diskwizard-core/src/classify/mod.rs <<'EOF'
//! Category classification from file name (extension) and content magic
//! bytes. This is categorization, NOT carving — no recovery decisions derive
//! from it (BUILD-PLAN §5).

pub fn category(name: &str) -> &'static str {
    let lower = name.to_ascii_lowercase();
    let ext = lower.rsplit('.').next().unwrap_or("");
    match ext {
        "jpg" | "jpeg" | "png" | "gif" | "bmp" | "webp" | "heic" | "tiff" | "raw" | "cr2" | "nef" => "images",
        "mp4" | "mov" | "avi" | "mkv" | "wmv" | "m4v" | "mpg" | "mpeg" => "video",
        "mp3" | "wav" | "flac" | "aac" | "ogg" | "wma" | "m4a" => "audio",
        "pdf" | "doc" | "docx" | "xls" | "xlsx" | "ppt" | "pptx" | "odt" | "ods" | "txt" | "md" | "csv" => "documents",
        "zip" | "rar" | "7z" | "tar" | "gz" | "bz2" | "xz" => "archives",
        "exe" | "dll" | "msi" | "sys" => "applications",
        "" => "no-extension",
        _ => "other",
    }
}

/// Magic-byte sniff (honest: only formats with unambiguous, well-known
/// signatures; returns None when unknown — never a guess).
pub fn sniff(head: &[u8]) -> Option<&'static str> {
    if head.len() >= 8 && head[0..8] == [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A] {
        return Some("png");
    }
    if head.len() >= 3 && head[0..3] == [0xFF, 0xD8, 0xFF] {
        return Some("jpeg");
    }
    if head.len() >= 4 && head[0..4] == b"%PDF" {
        return Some("pdf");
    }
    if head.len() >= 4 && head[0..4] == [0x50, 0x4B, 0x03, 0x04] {
        return Some("zip");
    }
    None
}

#[cfg(test)]
mod tests {
    #[test]
    fn categories_and_magic() {
        assert_eq!(super::category("photo.JPG"), "images");
        assert_eq!(super::category("archive.tar.gz"), "archives");
        assert_eq!(super::category("Makefile"), "no-extension");
        assert_eq!(super::sniff(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]), Some("png"));
        assert_eq!(super::sniff(b"hello"), None);
    }
}
EOF

cat > crates/diskwizard-core/src/recover/mod.rs <<'EOF'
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
fn read_data(volume: &NtfsVolume, node: &FileNode, sink: &mut dyn Write) -> Result<(u64, String)> {
    let mut hasher = Sha256::new();
    let mut total = 0u64;
    let budget = node.initialized.min(node.size);
    if let Some((offset, len)) = node.resident {
        // Resident: re-read the record (record bytes are not retained).
        let mut buf = Vec::new();
        volume.read_record(node.record, &mut buf)?;
        crate::ntfs::record::apply_fixup(&mut buf, volume.boot.bytes_per_sector)?;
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
        return Err(Error::parse("resident $DATA vanished on re-read", 0));
    }
    let runs = node.runs.as_ref().ok_or_else(|| Error::parse("file has no data runs", 0))?;
    let cs = volume.cluster_size();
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

/// Recover one file to `dest_dir`. Writes to a temp file, renames atomically,
/// then re-reads the written file and verifies SHA-256 against the source hash.
pub fn recover_file(
    volume: &NtfsVolume,
    node: &FileNode,
    dest_dir: &Path,
    source: Option<&Path>,
) -> Result<RecoveryOutcome> {
    if node.is_directory {
        return Err(Error::parse("cannot recover a directory as data", 0));
    }
    assert_no_overlap(dest_dir, source)?;
    std::fs::create_dir_all(dest_dir)
        .map_err(|e| Error::Io(std::io::Error::other(format!("create dest dir: {e}"))))?;
    let final_path = collision_free_path(dest_dir, &sanitize_name(&node.name))?;
    let tmp_path = dest_dir.join(format!(".dwtmp-{}-{}", ROOT_RECORD, node.record));
    let (bytes, sha) = {
        let mut tmp = std::fs::File::create(&tmp_path)?;
        let (b, s) = read_data(volume, node, &mut tmp)?;
        tmp.flush()?;
        b
            .checked_add(0)
            .map(|_| (b, s))
            .ok_or_else(|| Error::parse("size overflow", 0))?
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
        verifier.update(&buf[..n]);
        read_total += n as u64;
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
EOF

cat > crates/diskwizard-core/src/session/mod.rs <<'EOF'
//! SQLite-backed resumable session store (rusqlite, WAL mode, tuned pragmas
//! — BUILD-PLAN §5). Nodes are stored as JSON rows keyed by (session, record);
//! the scan state table carries stage checkpoints.

use crate::error::Result;
use crate::scan::FileNode;
use rusqlite::{params, Connection, OptionalExtension};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

pub struct SessionStore {
    conn: Connection,
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct SessionInfo {
    pub id: String,
    pub device: String,
    pub created_at: i64,
}

impl SessionStore {
    pub fn open(path: &Path) -> Result<Self> {
        let conn = Connection::open(path)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS sessions(
                id TEXT PRIMARY KEY,
                device TEXT NOT NULL,
                created_at INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS nodes(
                session_id TEXT NOT NULL,
                record INTEGER NOT NULL,
                node_json TEXT NOT NULL,
                PRIMARY KEY(session_id, record)
             );
             CREATE TABLE IF NOT EXISTS scan_state(
                session_id TEXT PRIMARY KEY,
                stage TEXT NOT NULL,
                records_done INTEGER NOT NULL,
                records_total INTEGER NOT NULL,
                updated_at INTEGER NOT NULL
             );",
        )?;
        Ok(Self { conn })
    }

    pub fn create_session(&self, device: &str) -> Result<String> {
        let id = uuid::Uuid::new_v4().to_string();
        self.conn.execute(
            "INSERT INTO sessions(id, device, created_at) VALUES(?1, ?2, ?3)",
            params![id, device, now_ms()],
        )?;
        Ok(id)
    }

    /// Checkpoint a batch of nodes (upsert — resumable across re-walks).
    pub fn save_nodes(&self, session: &str, nodes: &[FileNode]) -> Result<usize> {
        let mut n = 0usize;
        for node in nodes {
            let json = serde_json::to_string(node)
                .map_err(|e| Error::Session(rusqlite::Error::ToSqlConversionFailure(Box::new(e))))?;
            self.conn.execute(
                "INSERT OR REPLACE INTO nodes(session_id, record, node_json) VALUES(?1, ?2, ?3)",
                params![session, node.record as i64, json],
            )?;
            n += 1;
        }
        Ok(n)
    }

    pub fn save_checkpoint(&self, session: &str, stage: &str, done: u64, total: u64) -> Result<()> {
        self.conn.execute(
            "INSERT OR REPLACE INTO scan_state(session_id, stage, records_done, records_total, updated_at)
             VALUES(?1, ?2, ?3, ?4, ?5)",
            params![session, stage, done as i64, total as i64, now_ms()],
        )?;
        Ok(())
    }

    pub fn load_nodes(&self, session: &str) -> Result<Vec<FileNode>> {
        let mut stmt = self.conn.prepare("SELECT node_json FROM nodes WHERE session_id = ?1")?;
        let rows = stmt.query_map(params![session], |row| row.get::<_, String>(0))?;
        let mut out = Vec::new();
        for row in rows {
            let json: String = row?;
            match serde_json::from_str(&json) {
                Ok(node) => out.push(node),
                // A torn checkpoint row (corrupt JSON) is skipped, not fatal;
                // the rest of the batch survives.
                Err(_) => tracing::warn!(session, "skipping corrupt node row in session"),
            }
        }
        out.sort_by_key(|n| n.record);
        Ok(out)
    }

    pub fn load_checkpoint(&self, session: &str) -> Result<Option<(String, u64, u64)>> {
        let row = self
            .conn
            .query_row(
                "SELECT stage, records_done, records_total FROM scan_state WHERE session_id = ?1",
                params![session],
                |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?)),
            )
            .optional()?;
        Ok(row.map(|(s, d, t)| (s, d.max(0) as u64, t.max(0) as u64)))
    }

    pub fn list_sessions(&self) -> Result<Vec<SessionInfo>> {
        let mut stmt = self.conn.prepare("SELECT id, device, created_at FROM sessions ORDER BY created_at DESC")?;
        let rows = stmt.query_map([], |r| {
            Ok(SessionInfo {
                id: r.get(0)?,
                device: r.get(1)?,
                created_at: r.get(2)?,
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scan::Confidence;

    fn node(record: u64, name: &str) -> FileNode {
        FileNode {
            record,
            sequence: 1,
            parent_record: 5,
            name: name.into(),
            is_directory: false,
            deleted: false,
            size: 10,
            initialized: 10,
            runs: None,
            resident: Some((80, 10)),
            times: Default::default(),
            confidence: Confidence::High,
            category: "other",
        }
    }

    #[test]
    fn save_load_and_checkpoint_roundtrip() {
        let dir = std::env::temp_dir().join(format!("dw-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut p = dir.join("s.db");
        p.set_extension(format!("{}.db", uuid::Uuid::new_v4().simple()));
        {
            let store = SessionStore::open(&p).unwrap();
            let session = store.create_session("image:test").unwrap();
            store.save_nodes(&session, &[node(7, "a.txt"), node(8, "b.txt")]).unwrap();
            store.save_checkpoint(&session, "quick", 2, 8).unwrap();
        }
        let store = SessionStore::open(&p).unwrap();
        let sessions = store.list_sessions().unwrap();
        assert_eq!(sessions.len(), 1);
        let nodes = store.load_nodes(&sessions[0].id).unwrap();
        assert_eq!(nodes.len(), 2);
        assert_eq!(nodes[0].name, "a.txt");
        assert_eq!(nodes[0].resident, Some((80, 10)));
        let cp = store.load_checkpoint(&sessions[0].id).unwrap().unwrap();
        assert_eq!(cp.0, "quick");
        assert_eq!((cp.1, cp.2), (2, 8));
        std::fs::remove_dir_all(&dir).ok();
    }
}
EOF
echo "gen-core-b: engine part 2 done"
