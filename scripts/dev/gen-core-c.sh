#!/usr/bin/env bash
# gen-core-c.sh — fixes/patches + diskwizard-testkit + integration tests + fuzz.
set -euo pipefail
cd "$(dirname "$0")/../.."

# ---------- patches (issues caught on review of generated code) ----------
# core needs uuid for session ids
perl -0pi -e 's/^tracing = \{ workspace = true \}$/tracing = { workspace = true }\nuuid = { workspace = true }/m' crates/diskwizard-core/Cargo.toml
# FileTimes must be serde-serializable (FileNode derives Serialize+Deserialize)
perl -0pi -e 's/#\[derive\(Debug, Clone, Default\)\]\npub struct FileTimes/#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]\npub struct FileTimes/' crates/diskwizard-core/src/ntfs/filename.rs
# filename test: use epoch-representable timestamps + correct assertions
perl -0pi -e 's/&1u64\.to_le_bytes\(\)\); \/\/ created/&1164447360000000u64.to_le_bytes()); \/\/ created (1970-01-01)/' crates/diskwizard-core/src/ntfs/filename.rs
perl -0pi -e 's/&2u64\.to_le_bytes\(\)\); \/\/ modified/&1164447360001000u64.to_le_bytes()); \/\/ modified (+100ms)/' crates/diskwizard-core/src/ntfs/filename.rs
perl -0pi -e 's/assert_eq!\(f\.times\.created, Some\(0\)\); \/\/ 100ns .*$/assert_eq!(f.times.created, Some(0));/' crates/diskwizard-core/src/ntfs/filename.rs
perl -0pi -e 's/assert_eq!\(f\.times\.modified, Some\(0\)\);/assert_eq!(f.times.modified, Some(100));/' crates/diskwizard-core/src/ntfs/filename.rs
# runlist: the old negative_delta_run test body was wrong (decode errors — no unwrap)
perl -0pi -e 's/        let runs = decode\(&\[0x11, 4, 5, 0x11, 4, 0xF0\]\)\.unwrap\(\);\n        assert_eq!\(runs\[0\]\.lcn, Some\(5\)\);\n        [^\n]*\n        assert!\(decode\(&\[0x11, 4, 5, 0x11, 4, 0xF0\]\)\.is_ok\(\) == false \|\| runs\[1\]\.lcn\.is_none\(\)\);/        \/\/ delta 0xF0 sign-extends to -16: 5 - 16 < 0 -> whole runlist rejected\n        assert!(decode(\&[0x11, 4, 5, 0x11, 4, 0xF0]).is_err());/' crates/diskwizard-core/src/ntfs/runlist.rs
# session: Error import for the serde map_err
perl -0pi -e 's/^use crate::error::Result;$/use crate::error::{Error, Result};/m' crates/diskwizard-core/src/session/mod.rs
perl -0pi -e 's/category: "other",/category: "other".to_string(),/' crates/diskwizard-core/src/session/mod.rs
# scan: drop unused import; category is String (Deserialize); fix runlist path
perl -0pi -e 's/^use crate::ntfs::mft::MftReader;\n//m' crates/diskwizard-core/src/scan/mod.rs
perl -0pi -e 's/pub category: &.static str,/pub category: String,/' crates/diskwizard-core/src/scan/mod.rs
perl -0pi -e 's/category: classify::category\(&best\.name\),/category: classify::category(\&best.name).to_string(),/' crates/diskwizard-core/src/scan/mod.rs
perl -0pi -e 's/super::super::ntfs::runlist::decode\(/crate::ntfs::runlist::decode(/' crates/diskwizard-core/src/scan/mod.rs
# bitmap: remove dead scratch lines
perl -0pi -e 's/^ *\n? *let phys = lcn \* cs \+ run\.vcn \* cs % cs;[^\n]*\n//m' crates/diskwizard-core/src/ntfs/bitmap.rs
perl -0pi -e 's/^ *let _ = phys;\n//m' crates/diskwizard-core/src/ntfs/bitmap.rs

# ---------- testkit ----------
mkdir -p crates/diskwizard-testkit/src
cat > crates/diskwizard-testkit/Cargo.toml <<'EOF'
[package]
name = "diskwizard-testkit"
description = "Deterministic seeded NTFS image builder + ground-truth manifest (test-only; never shipped)"
version.workspace = true
edition.workspace = true
license.workspace = true

[dependencies]
sha2 = { workspace = true }
hex = { workspace = true }
serde = { workspace = true }
serde_json = { workspace = true }
EOF

cat > crates/diskwizard-testkit/src/lib.rs <<'EOF'
//! Seeded NTFS images: deterministic on-disk structures written per the
//! documented layouts (worklog/PLATFORM-DOCS.md), with a ground-truth
//! manifest (name, size, SHA-256, deleted). This builder writes REAL NTFS
//! structures (valid boot sector, USA fixups, runlists, $Bitmap) that the
//! engine parses back — it is the Linux test vehicle; the Windows runner
//! additionally exercises real mkfs/deletions through the filesystem.
//!
//! Deletion here is on-disk-state surgery: in-use bit cleared and the file's
//! clusters freed in $Bitmap — byte-identical to the state a real deletion
//! leaves behind (documented limitation: the filesystem's own bookkeeping
//! like $LogFile entries is not replayed; Windows CI covers the full path).

use sha2::{Digest, Sha256};

pub struct SeedFile {
    pub name: String,
    pub size: u64,
    pub resident: bool,
    pub deleted: bool,
    pub fragments: u32,
}

impl SeedFile {
    pub fn new(name: &str, size: u64, resident: bool) -> Self {
        Self {
            name: name.to_string(),
            size,
            resident,
            deleted: false,
            fragments: 1,
        }
    }
    pub fn deleted(mut self) -> Self {
        self.deleted = true;
        self
    }
    pub fn fragmented(mut self) -> Self {
        self.fragments = 2;
        self
    }
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ManifestEntry {
    pub name: String,
    pub size: u64,
    pub sha256: String,
    pub deleted: bool,
    pub resident: bool,
}

#[derive(Debug, Clone)]
pub struct SeededImage {
    pub image: Vec<u8>,
    pub manifest: Vec<ManifestEntry>,
    pub total_clusters: u64,
    pub record_size: u64,
    pub mft_lcn: u64,
}

/// Deterministic content (xorshift64*) so image, manifest, and recovery
/// verification all derive from the same seed.
pub fn content_bytes(seed: u64, len: usize) -> Vec<u8> {
    let mut state = if seed == 0 { 0x9E3779B97F4A7C15 } else { seed };
    let mut out = Vec::with_capacity(len);
    while out.len() < len {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        let bytes = state.to_le_bytes();
        for b in bytes {
            if out.len() == len {
                break;
            }
            out.push(b);
        }
    }
    out
}

fn be_minimal(v: u64) -> Vec<u8> {
    // Big-endian minimal byte encoding without leading zero bytes.
    let b = v.to_be_bytes();
    let first = b.iter().position(|x| *x != 0).unwrap_or(7);
    b[first..].to_vec()
}

fn encode_runs(runs: &[(u64, u64)]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut prev_lcn: u64 = 0;
    for (lcn, clusters) in runs {
        let mut delta_bytes = be_minimal(*lcn);
        if prev_lcn > 0 {
            delta_bytes = be_minimal(lcn.wrapping_sub(prev_lcn));
        } else {
            delta_bytes = be_minimal(*lcn);
        }
        if delta_bytes.is_empty() {
            delta_bytes.push(0);
        }
        if delta_bytes[0] & 0x80 != 0 {
            delta_bytes.insert(0, 0); // keep positive sign
        }
        let len_bytes = be_minimal(*clusters);
        let len_bytes = if len_bytes.is_empty() { vec![0] } else { len_bytes };
        out.push(((delta_bytes.len() as u8) << 4) | len_bytes.len() as u8);
        out.extend_from_slice(&len_bytes);
        out.extend_from_slice(&delta_bytes);
        prev_lcn = *lcn;
    }
    out.push(0); // terminator
    out
}

fn attr_header_common(out: &mut Vec<u8>, attr_type: u32, len: u32, non_resident: bool, flags: u16, id: u16) {
    out.extend_from_slice(&attr_type.to_le_bytes());
    out.extend_from_slice(&len.to_le_bytes());
    out.push(if non_resident { 1 } else { 0 });
    out.push(0); // name length
    out.extend_from_slice(&0x18u16.to_le_bytes()); // name offset
    out.extend_from_slice(&flags.to_le_bytes());
    out.extend_from_slice(&id.to_le_bytes());
}

fn attr_file_name(name: &str, parent: u64, id: u16) -> Vec<u8> {
    let units: Vec<u16> = name.encode_utf16().collect();
    let mut content = Vec::new();
    content.extend_from_slice(&parent.to_le_bytes());
    for t in [1164447360000000u64; 4] {
        content.extend_from_slice(&t.to_le_bytes());
    }
    content.extend_from_slice(&0u64.to_le_bytes()); // allocated
    content.extend_from_slice(&0u64.to_le_bytes()); // real
    content.extend_from_slice(&0u32.to_le_bytes()); // flags
    content.extend_from_slice(&0u32.to_le_bytes()); // reparse/reserved
    content.push(units.len() as u8);
    content.push(1); // namespace WIN32
    for u in units {
        content.extend_from_slice(&u.to_le_bytes());
    }
    let mut out = Vec::new();
    let len = 0x18 + content.len();
    attr_header_common(&mut out, 0x30, len as u32, false, 0, id);
    out.extend_from_slice(&(content.len() as u32).to_le_bytes());
    out.extend_from_slice(&0x18u16.to_le_bytes()); // content offset
    out.extend_from_slice(&content);
    out
}

fn attr_resident_data(content: &[u8], id: u16) -> Vec<u8> {
    let mut out = Vec::new();
    let len = 0x18 + content.len();
    attr_header_common(&mut out, 0x80, len as u32, false, 0, id);
    out.extend_from_slice(&(content.len() as u32).to_le_bytes());
    out.extend_from_slice(&0x18u16.to_le_bytes());
    out.extend_from_slice(content);
    out
}

fn attr_nonres_data(runs: &[(u64, u64)], allocated: u64, real: u64, init: u64, id: u16) -> Vec<u8> {
    let runlist = encode_runs(runs);
    let total_clusters: u64 = runs.iter().map(|r| r.1).sum();
    let mut out = Vec::new();
    let len = 0x40 + runlist.len();
    attr_header_common(&mut out, 0x80, len as u32, true, 0, id);
    out.extend_from_slice(&0u64.to_le_bytes()); // start VCN
    out.extend_from_slice(&(total_clusters.saturating_sub(1)).to_le_bytes()); // last VCN
    out.extend_from_slice(&0x40u16.to_le_bytes()); // runlist offset
    out.extend_from_slice(&0u16.to_le_bytes()); // compression unit
    out.extend_from_slice(&0u32.to_le_bytes()); // padding
    out.extend_from_slice(&allocated.to_le_bytes());
    out.extend_from_slice(&real.to_le_bytes());
    out.extend_from_slice(&init.to_le_bytes());
    out.extend_from_slice(&runlist);
    out
}

/// Assemble one MFT record with the given attributes, then apply the USA
/// fixup (USN at the tail of each 512-byte sector, originals in the USA).
fn build_record(sequence: u16, flags: u16, attrs: &[Vec<u8>]) -> Vec<u8> {
    let mut b = vec![0u8; 1024];
    b[0..4].copy_from_slice(b"FILE");
    b[4..6].copy_from_slice(&48u16.to_le_bytes());
    b[6..8].copy_from_slice(&3u16.to_le_bytes());
    b[16..18].copy_from_slice(&sequence.to_le_bytes());
    let mut off = 56usize;
    b[20..22].copy_from_slice(&off.to_le_bytes());
    b[22..24].copy_from_slice(&flags.to_le_bytes());
    for a in attrs {
        b[off..off + a.len()].copy_from_slice(a);
        off += a.len();
    }
    b[off..off + 4].copy_from_slice(&0xFFFF_FFFFu32.to_le_bytes());
    off += 4;
    b[24..28].copy_from_slice(&(off as u32).to_le_bytes());
    b[28..32].copy_from_slice(&1024u32.to_le_bytes());
    // USA fixup: usn = 3, originals captured from sector tails
    let usn: u16 = 3;
    b[48..50].copy_from_slice(&usn.to_le_bytes());
    let t0 = u16::from_le_bytes([b[510], b[511]]);
    let t1 = u16::from_le_bytes([b[1022], b[1023]]);
    b[50..52].copy_from_slice(&t0.to_le_bytes());
    b[52..54].copy_from_slice(&t1.to_le_bytes());
    b[510..512].copy_from_slice(&usn.to_le_bytes());
    b[1022..1024].copy_from_slice(&usn.to_le_bytes());
    b
}

fn boot_sector(total_sectors: u64, mft_lcn: u64, mirr_lcn: u64) -> Vec<u8> {
    let mut b = vec![0u8; 512];
    b[0..3].copy_from_slice(&[0xEB, 0x52, 0x90]);
    b[3..11].copy_from_slice(b"NTFS    ");
    b[0x0B..0x0D].copy_from_slice(&512u16.to_le_bytes());
    b[0x0D] = 1; // sectors per cluster
    b[0x28..0x30].copy_from_slice(&total_sectors.to_le_bytes());
    b[0x30..0x38].copy_from_slice(&mft_lcn.to_le_bytes());
    b[0x38..0x40].copy_from_slice(&mirr_lcn.to_le_bytes());
    b[0x40] = 0xF6; // 2^10 = 1024-byte records
    b[0x44] = 0x01; // 1 cluster index blocks (512)
    b[0x48..0x50].copy_from_slice(&0x1234_5678_9ABC_DEF0u64.to_le_bytes());
    b[510] = 0x55;
    b[511] = 0xAA;
    b
}

pub fn build(files: &[SeedFile]) -> SeededImage {
    const CS: u64 = 512;
    const RS: u64 = 1024;
    let n_records = (7 + files.len()) as u64;
    let mft_lcn = 4u64;
    let mft_clusters = n_records * (RS / CS);
    let mirr_lcn = mft_lcn + mft_clusters + 1;
    let mirr_clusters = 4 * (RS / CS); // first four records
    let bitmap_lcn = mirr_lcn + mirr_clusters + 1;
    let bitmap_clusters = 1u64;
    let data_lcn = bitmap_lcn + bitmap_clusters;

    // Data allocation. Fragmented files split into two runs; second fragments
    // are placed after all first fragments (true fragmentation).
    let mut runs_per_file: Vec<Option<Vec<(u64, u64)>>> = Vec::new();
    let mut next1 = data_lcn;
    let mut next2;
    for f in files {
        if f.resident || f.size == 0 {
            runs_per_file.push(None);
            continue;
        }
        let clusters = f.size.div_ceil(CS);
        if f.fragments >= 2 && clusters >= 2 {
            let first = clusters.div_ceil(2);
            let second = clusters - first;
            runs_per_file.push(Some(vec![(next1, first), (0, second)])); // second lcn patched below
            next1 += first;
        } else {
            runs_per_file.push(Some(vec![(next1, clusters)]));
            next1 += clusters;
        }
    }
    next2 = next1;
    for (i, runs) in runs_per_file.iter_mut().enumerate() {
        if let Some(r) = runs {
            if r.len() == 2 {
                let second = r[1].1;
                r[1].0 = next2;
                next2 += second;
            }
            let _ = i;
        }
    }
    let total_clusters = next2 + 4; // slack
    assert!(total_clusters <= bitmap_clusters * CS * 8, "image exceeds 1-cluster bitmap");

    let mut image = vec![0u8; (total_clusters * CS) as usize];
    image[0..512].copy_from_slice(&boot_sector(total_clusters, mft_lcn, mirr_lcn));

    // Metadata records
    let in_use_dir = 0x0001 | 0x0002;
    let in_use = 0x0001u16;
    let mut records: Vec<Vec<u8>> = Vec::new();
    records.push(build_record(1, in_use, &[
        attr_file_name("$MFT", 5, 1),
        attr_nonres_data(&[(mft_lcn, mft_clusters)], mft_clusters * CS, n_records * RS, n_records * RS, 2),
    ]));
    records.push(build_record(1, in_use, &[
        attr_file_name("$MFTMirr", 5, 1),
        attr_nonres_data(&[(mirr_lcn, mirr_clusters)], mirr_clusters * CS, 4 * RS, 4 * RS, 2),
    ]));
    records.push(build_record(1, in_use, &[
        attr_file_name("$LogFile", 5, 1),
        attr_resident_data(&[0u8; 16], 2),
    ]));
    records.push(build_record(1, in_use, &[
        attr_file_name("$Volume", 5, 1),
        attr_resident_data(&[0u8; 8], 2),
    ]));
    records.push(build_record(1, in_use, &[
        attr_file_name("$AttrDef", 5, 1),
        attr_resident_data(&[0u8; 8], 2),
    ]));
    records.push(build_record(1, in_use_dir, &[
        attr_file_name(".", 5, 1),
    ]));
    let bitmap_len = (total_clusters as usize).div_ceil(8);
    records.push(build_record(1, in_use, &[
        attr_file_name("$Bitmap", 5, 1),
        attr_nonres_data(&[(bitmap_lcn, bitmap_clusters)], bitmap_clusters * CS, bitmap_len as u64, bitmap_len as u64, 2),
    ]));

    // File records + data + manifest
    let mut manifest = Vec::new();
    for (i, f) in files.iter().enumerate() {
        let record_no = (7 + i) as u64;
        let content = content_bytes(record_no, f.size as usize);
        let mut attrs = vec![attr_file_name(&f.name, 5, 1)];
        if f.resident {
            assert!(f.size as usize <= 400, "resident seed too large");
            attrs.push(attr_resident_data(&content, 2));
        } else {
            let runs = runs_per_file[i].clone().unwrap_or_default();
            let total: u64 = runs.iter().map(|r| r.1).sum();
            attrs.push(attr_nonres_data(&runs, total * CS, f.size, f.size, 2));
        }
        let flags = if f.deleted { 0 } else { in_use };
        records.push(build_record((record_no + 1) as u16, flags, &attrs));
        let sha = hex::encode(Sha256::digest(&content));
        manifest.push(ManifestEntry {
            name: f.name.clone(),
            size: f.size,
            sha256: sha,
            deleted: f.deleted,
            resident: f.resident,
        });
        // Write data at its runs (deleted files too: extents remain intact)
        if !f.resident {
            if let Some(runs) = &runs_per_file[i] {
                for (lcn, clusters) in runs {
                    let off = (lcn * CS) as usize;
                    let len = (*clusters * CS) as usize;
                    image[off..off + len].copy_from_slice(&content[..len.min(content.len())]);
                }
            }
        }
    }

    // Place MFT records
    for (i, rec) in records.iter().enumerate() {
        let off = (mft_lcn * CS + i as u64 * RS) as usize;
        image[off..off + 1024].copy_from_slice(rec);
    }
    // $MFTMirr: first four records
    for (i, rec) in records.iter().take(4).enumerate() {
        let off = (mirr_lcn * CS + i as u64 * RS) as usize;
        image[off..off + 1024].copy_from_slice(rec);
    }
    // $Bitmap: mark live clusters
    let mut bits = vec![0u8; 512];
    let mark = |bits: &mut Vec<u8>, lcn: u64| {
        bits[(lcn / 8) as usize] |= 1 << (lcn % 8);
    };
    mark(&mut bits, 0); // boot
    for c in mft_lcn..mft_lcn + mft_clusters {
        mark(&mut bits, c);
    }
    for c in mirr_lcn..mirr_lcn + mirr_clusters {
        mark(&mut bits, c);
    }
    mark(&mut bits, bitmap_lcn);
    for (i, f) in files.iter().enumerate() {
        if f.resident || f.deleted || f.size == 0 {
            continue;
        }
        if let Some(runs) = &runs_per_file[i] {
            for (lcn, clusters) in runs {
                for c in *lcn..lcn + clusters {
                    mark(&mut bits, c);
                }
            }
        }
    }
    let off = (bitmap_lcn * CS) as usize;
    image[off..off + bitmap_len].copy_from_slice(&bits[..bitmap_len]);

    SeededImage {
        image,
        manifest,
        total_clusters,
        record_size: RS,
        mft_lcn,
    }
}
EOF

# ---------- integration test ----------
mkdir -p crates/diskwizard-core/tests
cat > crates/diskwizard-core/tests/seeded_image.rs <<'EOF'
//! End-to-end engine tests against deterministic seeded NTFS images
//! (diskwizard-testkit). This is the Linux CI validation surface; the Windows
//! E2E workflow runs the same suite plus the full workspace build.

use diskwizard_core::device::ImageDevice;
use diskwizard_core::ntfs::NtfsVolume;
use diskwizard_core::recover;
use diskwizard_core::scan::{self, FileNode};
use diskwizard_testkit::{build, SeedFile};
use sha2::{Digest, Sha256};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

fn specs() -> Vec<SeedFile> {
    vec![
        SeedFile::new("note.txt", 60, true),
        SeedFile::new("report.pdf", 300, true),
        SeedFile::new("photo.jpg", 2500, false),
        SeedFile::new("video.mp4", 5000, false),
        SeedFile::new("archive.zip", 1500, false),
        SeedFile::new("fragmented.bin", 4096, false).fragmented(),
        SeedFile::new("deleted_doc.docx", 2000, false).deleted(),
        SeedFile::new("deleted_note.txt", 100, true).deleted(),
        SeedFile::new("tiny.dat", 1, true),
    ]
}

fn temp_path(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("dw-e2e-{}-{}", std::process::id(), tag));
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn scan_image(tag: &str) -> (NtfsVolume, Vec<FileNode>, scan::ScanSummary, Vec<scan::ScanProgress>) {
    let seeded = build(&specs());
    let img = temp_path(tag).join("image.raw");
    std::fs::write(&img, &seeded.image).unwrap();
    let dev = Arc::new(ImageDevice::open(&img).unwrap());
    let volume = NtfsVolume::open(dev).unwrap();
    let cancel = AtomicBool::new(false);
    let mut nodes = Vec::new();
    let mut progress = Vec::new();
    let mut cb = scan::ScanCallbacks {
        on_node: &mut |n: FileNode| nodes.push(n),
        on_progress: &mut |p| progress.push(p),
    };
    let summary = scan::quick_scan(&volume, &cancel, &mut cb).unwrap();
    (volume, nodes, summary, progress)
}

#[test]
fn quick_scan_finds_live_and_deleted_files() {
    let (_volume, nodes, summary, progress) = scan_image("scan");
    let seeded = specs();
    for (i, spec) in seeded.iter().enumerate() {
        let found = nodes
            .iter()
            .find(|n| n.name == spec.name)
            .unwrap_or_else(|| panic!("seed not found: {}", spec.name));
        assert_eq!(found.deleted, spec.deleted, "deleted flag for {}", spec.name);
        assert_eq!(found.size, spec.size, "size for {}", spec.name);
        assert_eq!(found.parent_record, 5, "parent (root) for {}", spec.name);
        if spec.deleted && !spec.resident {
            // Extents intact (clusters freed): high confidence
            assert_eq!(found.confidence, scan::Confidence::High, "confidence for {}", spec.name);
        }
        let _ = i;
    }
    assert_eq!(summary.cancelled, false);
    // live + deleted seeded files are all present (plus metadata records)
    assert!(summary.live + summary.deleted >= (seeded.len()) as u64);
    // Progress: monotonic and complete
    let mut last = 0.0f64;
    for p in &progress {
        assert!(p.fraction >= last, "progress must be monotonic");
        assert!(p.fraction <= 1.0);
        last = p.fraction;
    }
    assert_eq!(progress.last().unwrap().fraction, 1.0);
    assert_eq!(progress.last().unwrap().records_done, progress.last().unwrap().records_total);
}

#[test]
fn tree_reconstruction_paths() {
    let (_v, nodes, _s, _p) = scan_image("tree");
    let (entries, stats) = scan::build_paths(nodes);
    for spec in specs() {
        let e = entries
            .iter()
            .find(|e| e.node.name == spec.name)
            .unwrap_or_else(|| panic!("no path for {}", spec.name));
        assert_eq!(e.path, spec.name, "root children must map to bare names");
    }
    assert_eq!(stats.cycles, 0);
}

#[test]
fn torn_record_is_skipped_not_swallowed() {
    let seeded = build(&specs());
    let dir = temp_path("torn");
    let img = dir.join("image.raw");
    std::fs::write(&img, &seeded.image).unwrap();
    // Corrupt the USN tail of the first sector of file record for
    // "photo.jpg" (record 7+2 = 9): offset mft_lcn*512 + 9*1024 + 511
    let corrupt_at = (seeded.mft_lcn * 512 + 9 * 1024 + 511) as usize;
    let mut image = seeded.image.clone();
    image[corrupt_at] ^= 0xFF;
    std::fs::write(&img, &image).unwrap();
    let dev = Arc::new(ImageDevice::open(&img).unwrap());
    let volume = NtfsVolume::open(dev).unwrap();
    let cancel = AtomicBool::new(false);
    let mut nodes = Vec::new();
    let mut cb = scan::ScanCallbacks {
        on_node: &mut |n| nodes.push(n),
        on_progress: &mut |_p| {},
    };
    let summary = scan::quick_scan(&volume, &cancel, &mut cb).unwrap();
    assert_eq!(summary.torn, 1, "torn record counted, not swallowed");
    assert!(nodes.iter().all(|n| n.name != "photo.jpg"), "torn record must not appear as a file");
}

#[test]
fn cancellation_preserves_partial_results() {
    let seeded = build(&specs());
    let dir = temp_path("cancel");
    let img = dir.join("image.raw");
    std::fs::write(&img, &seeded.image).unwrap();
    let dev = Arc::new(ImageDevice::open(&img).unwrap());
    let volume = NtfsVolume::open(dev).unwrap();
    let cancel = AtomicBool::new(false);
    let mut nodes = Vec::new();
    let mut cb = scan::ScanCallbacks {
        on_node: &mut |n| {
            nodes.push(n);
            cancel.store(true, Ordering::Relaxed); // cancel after first node
        },
        on_progress: &mut |_p| {},
    };
    let summary = scan::quick_scan(&volume, &cancel, &mut cb).unwrap();
    assert!(summary.cancelled, "cancellation must be reported");
    assert!(!nodes.is_empty(), "partial results preserved");
}

#[test]
fn recovery_roundtrip_byte_identical() {
    let seeded = build(&specs());
    let dir = temp_path("recover");
    let img = dir.join("image.raw");
    std::fs::write(&img, &seeded.image).unwrap();
    let dev = Arc::new(ImageDevice::open(&img).unwrap());
    let volume = NtfsVolume::open(dev).unwrap();
    let cancel = AtomicBool::new(false);
    let mut nodes = Vec::new();
    let mut cb = scan::ScanCallbacks {
        on_node: &mut |n| nodes.push(n),
        on_progress: &mut |_p| {},
    };
    scan::quick_scan(&volume, &cancel, &mut cb).unwrap();
    let dest = dir.join("out");
    std::fs::create_dir_all(&dest).unwrap();
    for entry in &seeded.manifest {
        let node = nodes
            .iter()
            .find(|n| n.name == entry.name)
            .unwrap_or_else(|| panic!("node missing for {}", entry.name));
        let outcome = recover::recover_file(&volume, node, &dest, Some(&img)).unwrap();
        assert!(outcome.verified, "post-write SHA-256 verification failed for {}", entry.name);
        assert_eq!(outcome.sha256, entry.sha256, "hash mismatch for {}", entry.name);
        assert_eq!(outcome.bytes, entry.size);
        // byte-for-byte against the manifest hash of deterministic content
        let written = std::fs::read(&outcome.path).unwrap();
        assert_eq!(hex::encode(Sha256::digest(&written)), entry.sha256);
    }
    // collision naming
    let node = nodes.iter().find(|n| n.name == "note.txt").unwrap();
    let second = recover::recover_file(&volume, node, &dest, None).unwrap();
    assert!(second.path.contains("(2)"), "collision naming: {}", second.path);
}

#[test]
fn deleted_file_recovery_with_intact_extents() {
    let seeded = build(&specs());
    let dir = temp_path("deleted");
    let img = dir.join("image.raw");
    std::fs::write(&img, &seeded.image).unwrap();
    let dev = Arc::new(ImageDevice::open(&img).unwrap());
    let volume = NtfsVolume::open(dev).unwrap();
    let cancel = AtomicBool::new(false);
    let mut nodes = Vec::new();
    let mut cb = scan::ScanCallbacks {
        on_node: &mut |n| nodes.push(n),
        on_progress: &mut |_p| {},
    };
    scan::quick_scan(&volume, &cancel, &mut cb).unwrap();
    let dest = dir.join("out");
    std::fs::create_dir_all(&dest).unwrap();
    let node = nodes.iter().find(|n| n.name == "deleted_doc.docx").unwrap();
    assert!(node.deleted);
    let outcome = recover::recover_file(&volume, node, &dest, Some(&img)).unwrap();
    let expected = seeded.manifest.iter().find(|m| m.name == "deleted_doc.docx").unwrap();
    assert!(outcome.verified);
    assert_eq!(outcome.sha256, expected.sha256);
}

#[test]
fn session_persistence_roundtrip() {
    use diskwizard_core::session::SessionStore;
    let (_v, nodes, _s, _p) = scan_image("session");
    let dir = temp_path("session-store");
    let db = dir.join("session.db");
    let store = SessionStore::open(&db).unwrap();
    let sid = store.create_session("image:e2e").unwrap();
    store.save_nodes(&sid, &nodes).unwrap();
    store.save_checkpoint(&sid, "quick", nodes.len() as u64, nodes.len() as u64).unwrap();
    let reloaded = SessionStore::open(&db).unwrap();
    let sessions = reloaded.list_sessions().unwrap();
    assert_eq!(sessions.len(), 1);
    let loaded = reloaded.load_nodes(&sid).unwrap();
    assert_eq!(loaded.len(), nodes.len());
    for (a, b) in loaded.iter().zip(nodes.iter()) {
        assert_eq!(a.name, b.name);
        assert_eq!(a.record, b.record);
        assert_eq!(a.deleted, b.deleted);
    }
    let cp = reloaded.load_checkpoint(&sid).unwrap().unwrap();
    assert_eq!(cp.0, "quick");
}
EOF

# ---------- fuzz targets ----------
mkdir -p crates/diskwizard-core/fuzz/fuzz_targets
cat > crates/diskwizard-core/fuzz/Cargo.toml <<'EOF'
[package]
name = "diskwizard-core-fuzz"
version = "0.0.0"
publish = false
edition = "2021"

[package.metadata]
cargo-fuzz = true

[dependencies]
libfuzzer-sys = "0.4.13"
diskwizard-core = { path = ".." }

[[bin]]
name = "fuzz_mft_record"
path = "fuzz_targets/fuzz_mft_record.rs"
test = false
doc = false
bench = false

[[bin]]
name = "fuzz_attribute"
path = "fuzz_targets/fuzz_attribute.rs"
test = false
doc = false
bench = false

[[bin]]
name = "fuzz_runlist"
path = "fuzz_targets/fuzz_runlist.rs"
test = false
doc = false
bench = false
EOF

cat > crates/diskwizard-core/fuzz/fuzz_targets/fuzz_mft_record.rs <<'EOF'
#![no_main]
// Fuzz the MFT record parser + USA fixup: no crash, no panic, no unbounded loop.
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    if data.len() < 1024 {
        return;
    }
    let mut buf = data[..1024].to_vec();
    let _ = diskwizard_core::ntfs::record::apply_fixup(&mut buf, 512);
    let _ = diskwizard_core::ntfs::record::parse_header(&buf);
});
EOF

cat > crates/diskwizard-core/fuzz/fuzz_targets/fuzz_attribute.rs <<'EOF'
#![no_main]
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let _ = diskwizard_core::ntfs::attribute::iterate(data, 0, data.len());
});
EOF

cat > crates/diskwizard-core/fuzz/fuzz_targets/fuzz_runlist.rs <<'EOF'
#![no_main]
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let _ = diskwizard_core::ntfs::runlist::decode(data);
});
EOF

echo "gen-core-c done"
