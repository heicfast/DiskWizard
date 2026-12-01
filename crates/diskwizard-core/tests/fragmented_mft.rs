//! Fragmented-$MFT bootstrap tests (the reference's $ATTRIBUTE_LIST chain:
//! NTFSSearchDLL FUN_18001a540 @ decompile :20769 — worklog/REF-NTFS.md §1/§9).
//!
//! The seeded images here split the $MFT across two fragments: record 0's own
//! $DATA runlist describes only fragment 1; fragment 2 is reachable ONLY
//! through record 0's $ATTRIBUTE_LIST pointing at an extension record inside
//! fragment 1. The engine must follow the chain, merge the extent map, and
//! scan/recover records living in fragment 2.

use diskwizard_core::device::ImageDevice;
use diskwizard_core::ntfs::NtfsVolume;
use diskwizard_core::recover;
use diskwizard_core::scan::{self, FileNode};
use diskwizard_testkit::{build, build_fragmented_mft, SeedFile};
use std::path::{Path, PathBuf};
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
    let d = std::env::temp_dir().join(format!("dw-fragmft-{}-{}", std::process::id(), tag));
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn write_image(tag: &str, image: &[u8]) -> PathBuf {
    let img = temp_path(tag).join("image.raw");
    std::fs::write(&img, image).unwrap();
    img
}

fn scan_path(img: &Path) -> (NtfsVolume, Vec<FileNode>, scan::ScanSummary) {
    let dev = Arc::new(ImageDevice::open(img).unwrap());
    let volume = NtfsVolume::open(dev).unwrap();
    let control = scan::ScanControl::new();
    let mut nodes = Vec::new();
    let mut cb = scan::ScanCallbacks {
        on_node: &mut |n: FileNode| nodes.push(n),
        on_progress: &mut |_p| {},
    };
    let summary = scan::quick_scan(&volume, &control, &mut cb).unwrap();
    (volume, nodes, summary)
}

/// The $MFT split: 7 metadata records + the extension record + the first two
/// files live in fragment 1; every later record (most files) lives in
/// fragment 2.
const FRAGMENT1_RECORDS: u64 = 10;

#[test]
fn fragmented_mft_chain_walks_both_fragments() {
    let seeded = build_fragmented_mft(&specs(), FRAGMENT1_RECORDS);
    // Fragment 1 alone covers fewer records than the volume has.
    let img = write_image("chain", &seeded.image);
    let (volume, nodes, summary) = scan_path(&img);
    let n_records = 8 + specs().len() as u64;
    assert_eq!(
        volume.mft.total_records, n_records,
        "the merged extent map must cover the FULL $MFT (both fragments)"
    );
    // Every seeded file is found — including records that live in fragment 2.
    for spec in specs() {
        let found = nodes
            .iter()
            .find(|n| n.name == spec.name)
            .unwrap_or_else(|| panic!("record not found through the chain: {}", spec.name));
        assert_eq!(
            found.deleted, spec.deleted,
            "deleted flag for {}",
            spec.name
        );
        assert_eq!(found.size, spec.size, "size for {}", spec.name);
    }
    // The extension record itself is skipped (base record != 0), never listed.
    assert!(
        summary.skipped >= 1,
        "the extension record must count as skipped: {summary:?}"
    );
    assert!(!nodes.iter().any(|n| n.record == 7));
    assert_eq!(summary.corrupt, 0, "healthy volume: {summary:?}");
    assert!(!summary.cancelled);
}

#[test]
fn fragmented_mft_recovers_fragment2_records_byte_identical() {
    let seeded = build_fragmented_mft(&specs(), FRAGMENT1_RECORDS);
    let img = write_image("recover", &seeded.image);
    let (volume, nodes, _summary) = scan_path(&img);
    // Pick a file whose record lives in fragment 2 (records >= 10 are files
    // 8+ in build order — archive.zip is the third file, record 10).
    let node = nodes
        .iter()
        .find(|n| n.name == "archive.zip")
        .expect("fragment-2 file found through the chain")
        .clone();
    assert!(node.record >= FRAGMENT1_RECORDS, "record in fragment 2");
    let dest = temp_path("recover-dest");
    let outcome = recover::recover_file(&volume, &node, &dest, Some(&img)).unwrap();
    assert!(outcome.verified, "SHA-256 re-read must verify: {outcome:?}");
    let expected = seeded
        .manifest
        .iter()
        .find(|e| e.name == "archive.zip")
        .unwrap();
    assert_eq!(outcome.bytes, expected.size);
    assert_eq!(outcome.sha256, expected.sha256);
}

#[test]
fn record0_name_gate_falls_back_to_mirror() {
    let seeded = build(&specs());
    let mut image = seeded.image.clone();
    // Corrupt record 0's $FILE_NAME in the PRIMARY copy only: the $MFT name
    // sanity gate must reject the primary bootstrap and the $MFTMirr twin
    // (intact) must rescue it.
    corrupt_mft_name(&mut image, seeded.mft_lcn, seeded.record_size);
    let img = write_image("mirror-rescue", &image);
    let (_volume, nodes, _summary) = scan_path(&img);
    assert!(
        nodes.iter().any(|n| n.name == "photo.jpg"),
        "the mirror twin must bootstrap the scan"
    );
}

#[test]
fn record0_name_gate_rejects_when_mirror_also_fails() {
    let seeded = build(&specs());
    let mut image = seeded.image.clone();
    corrupt_mft_name(&mut image, seeded.mft_lcn, seeded.record_size);
    corrupt_mft_name(&mut image, seeded.mirr_lcn, seeded.record_size);
    let img = write_image("gate-reject", &image);
    let dev = Arc::new(ImageDevice::open(&img).unwrap());
    let err = NtfsVolume::open(dev)
        .err()
        .expect("open must fail the gate");
    // The failure must be the name gate (or its parse), never a panic.
    assert!(!err.to_string().is_empty());
}

/// Flip one byte of the "$MFT" name inside record 0's $FILE_NAME attribute at
/// the given copy (primary or mirror): "$MFT" → "$NTF".
fn corrupt_mft_name(image: &mut [u8], lcn: u64, record_size: u64) {
    let start = (lcn * 512) as usize;
    let end = start + record_size as usize;
    let rec = &mut image[start..end];
    let needle: [u8; 4] = [0x24, 0x00, 0x4D, 0x00]; // UTF-16LE "$M"
    let pos = rec
        .windows(4)
        .position(|w| w == needle)
        .expect("record 0 carries the $MFT name");
    // Corrupt the 'M' — "$MFT" becomes a name that fails the gate.
    rec[pos + 2] = 0x4E; // 'N'
}
