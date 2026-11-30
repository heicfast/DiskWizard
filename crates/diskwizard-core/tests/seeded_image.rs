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
use std::sync::atomic::Ordering;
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

fn scan_image(
    tag: &str,
) -> (
    NtfsVolume,
    Vec<FileNode>,
    scan::ScanSummary,
    Vec<scan::ScanProgress>,
) {
    let seeded = build(&specs());
    let img = temp_path(tag).join("image.raw");
    std::fs::write(&img, &seeded.image).unwrap();
    let dev = Arc::new(ImageDevice::open(&img).unwrap());
    let volume = NtfsVolume::open(dev).unwrap();
    let control = scan::ScanControl::new();
    let mut nodes = Vec::new();
    let mut progress = Vec::new();
    let mut cb = scan::ScanCallbacks {
        on_node: &mut |n: FileNode| nodes.push(n),
        on_progress: &mut |p| progress.push(p),
    };
    let summary = scan::quick_scan(&volume, &control, &mut cb).unwrap();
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
        assert_eq!(
            found.deleted, spec.deleted,
            "deleted flag for {}",
            spec.name
        );
        assert_eq!(found.size, spec.size, "size for {}", spec.name);
        assert_eq!(found.parent_record, 5, "parent (root) for {}", spec.name);
        if spec.deleted && !spec.resident {
            // Extents intact (clusters freed): high confidence
            assert_eq!(
                found.confidence,
                scan::Confidence::High,
                "confidence for {}",
                spec.name
            );
        }
        let _ = i;
    }
    assert!(!summary.cancelled);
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
    assert_eq!(
        progress.last().unwrap().records_done,
        progress.last().unwrap().records_total
    );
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
    let control = scan::ScanControl::new();
    let mut nodes = Vec::new();
    let mut cb = scan::ScanCallbacks {
        on_node: &mut |n| nodes.push(n),
        on_progress: &mut |_p| {},
    };
    let summary = scan::quick_scan(&volume, &control, &mut cb).unwrap();
    assert_eq!(summary.torn, 1, "torn record counted, not swallowed");
    assert!(
        nodes.iter().all(|n| n.name != "photo.jpg"),
        "torn record must not appear as a file"
    );
}

#[test]
fn cancellation_preserves_partial_results() {
    let seeded = build(&specs());
    let dir = temp_path("cancel");
    let img = dir.join("image.raw");
    std::fs::write(&img, &seeded.image).unwrap();
    let dev = Arc::new(ImageDevice::open(&img).unwrap());
    let volume = NtfsVolume::open(dev).unwrap();
    let control = scan::ScanControl::new();
    let mut nodes = Vec::new();
    let mut cb = scan::ScanCallbacks {
        on_node: &mut |n| {
            nodes.push(n);
            control.cancel.store(true, Ordering::Relaxed); // cancel after first node
        },
        on_progress: &mut |_p| {},
    };
    let summary = scan::quick_scan(&volume, &control, &mut cb).unwrap();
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
    let control = scan::ScanControl::new();
    let mut nodes = Vec::new();
    let mut cb = scan::ScanCallbacks {
        on_node: &mut |n| nodes.push(n),
        on_progress: &mut |_p| {},
    };
    scan::quick_scan(&volume, &control, &mut cb).unwrap();
    let dest = dir.join("out");
    std::fs::create_dir_all(&dest).unwrap();
    for entry in &seeded.manifest {
        let node = nodes
            .iter()
            .find(|n| n.name == entry.name)
            .unwrap_or_else(|| panic!("node missing for {}", entry.name));
        let outcome = recover::recover_file(&volume, node, &dest, Some(&img)).unwrap();
        assert!(
            outcome.verified,
            "post-write SHA-256 verification failed for {}",
            entry.name
        );
        assert_eq!(
            outcome.sha256, entry.sha256,
            "hash mismatch for {}",
            entry.name
        );
        assert_eq!(outcome.bytes, entry.size);
        // byte-for-byte against the manifest hash of deterministic content
        let written = std::fs::read(&outcome.path).unwrap();
        assert_eq!(hex::encode(Sha256::digest(&written)), entry.sha256);
    }
    // collision naming
    let node = nodes.iter().find(|n| n.name == "note.txt").unwrap();
    let second = recover::recover_file(&volume, node, &dest, None).unwrap();
    assert!(
        second.path.contains("(2)"),
        "collision naming: {}",
        second.path
    );
}

#[test]
fn deleted_file_recovery_with_intact_extents() {
    let seeded = build(&specs());
    let dir = temp_path("deleted");
    let img = dir.join("image.raw");
    std::fs::write(&img, &seeded.image).unwrap();
    let dev = Arc::new(ImageDevice::open(&img).unwrap());
    let volume = NtfsVolume::open(dev).unwrap();
    let control = scan::ScanControl::new();
    let mut nodes = Vec::new();
    let mut cb = scan::ScanCallbacks {
        on_node: &mut |n| nodes.push(n),
        on_progress: &mut |_p| {},
    };
    scan::quick_scan(&volume, &control, &mut cb).unwrap();
    let dest = dir.join("out");
    std::fs::create_dir_all(&dest).unwrap();
    let node = nodes.iter().find(|n| n.name == "deleted_doc.docx").unwrap();
    assert!(node.deleted);
    let outcome = recover::recover_file(&volume, node, &dest, Some(&img)).unwrap();
    let expected = seeded
        .manifest
        .iter()
        .find(|m| m.name == "deleted_doc.docx")
        .unwrap();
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
    store
        .save_checkpoint(&sid, "quick", nodes.len() as u64, nodes.len() as u64)
        .unwrap();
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
