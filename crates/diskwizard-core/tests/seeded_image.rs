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
    // Reference listing filters ([SD] FUN_18001acc0 @ decompile :21186:
    // name[0] == '$', props flags & 4; name-table test FUN_180040f20 @
    // :52006-52011): metafiles never appear in results — the seeded
    // $LogFile/$Volume/$AttrDef carry resident $DATA and valid names, yet
    // must be filtered (skipped), not listed and not corrupt.
    assert!(
        !nodes.iter().any(|n| n.name.starts_with('$')),
        "metafiles must never appear in results: {:?}",
        nodes.iter().map(|n| n.name.as_str()).collect::<Vec<_>>()
    );
    // The volume root (".", hidden+system flagged on every real volume) is
    // the tree's structural root: kept (corpus silent on its fate —
    // worklog/PORT-MATRIX.md §5.11).
    assert!(
        nodes.iter().any(|n| n.is_directory && n.name == "."),
        "the volume root stays as the structural root"
    );
    // Healthy-volume honesty (real-device validation finding): records that
    // carry nothing listable on their own ($Bitmap-style metadata, extension
    // records, nameless records) are `skipped`, NOT `corrupt` — corruption
    // is reserved for parse/fixup failures. The synthetic seed carries the
    // $Bitmap record (data in a typed 0xB0 attribute, no $DATA).
    assert_eq!(
        summary.corrupt, 0,
        "healthy volume must report zero corrupt"
    );
    assert!(
        summary.skipped >= 1,
        "the seeded $Bitmap record must count as skipped, not corrupt: {summary:?}"
    );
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
fn torn_record_with_valid_walk_is_tolerated_not_dropped() {
    // Reference port (NTFSSearchDLL FUN_180041bb0 @ decompile :52513-52543,
    // worklog/REF-NTFS.md §2; docs/PARITY-DELTAS.md D1): a USN mismatch is
    // swallowed when the attribute walk validates the record. Corrupting the
    // USN tail of sector 0 (outside the attribute area) leaves the walk
    // valid — the record is salvaged and listed, not dropped.
    let seeded = build(&specs());
    let dir = temp_path("torn-tolerated");
    let img = dir.join("image.raw");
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
        on_node: &mut |n: FileNode| nodes.push(n),
        on_progress: &mut |_p| {},
    };
    let summary = scan::quick_scan(&volume, &control, &mut cb).unwrap();
    assert_eq!(summary.torn, 0, "a torn tail with a valid walk is salvaged");
    assert!(
        nodes.iter().any(|n| n.name == "photo.jpg"),
        "torn-but-valid record must still appear as a file (salvage)"
    );
}

#[test]
fn torn_record_with_broken_walk_is_rejected() {
    // The attribute walk is the acceptance gate (same citation): when the
    // walk fails on top of the torn tail, the record is rejected and counted
    // torn — never listed.
    let seeded = build(&specs());
    let dir = temp_path("torn-rejected");
    let img = dir.join("image.raw");
    // Corrupt the USN tail of sector 0 AND the first attribute's length
    // field (record offset 56+4..56+8): the walk fails.
    let record_start = (seeded.mft_lcn * 512 + 9 * 1024) as usize;
    let mut image = seeded.image.clone();
    image[record_start + 511] ^= 0xFF; // USN tail of sector 0
    image[record_start + 61] ^= 0xFF; // attribute length high byte
    std::fs::write(&img, &image).unwrap();
    let dev = Arc::new(ImageDevice::open(&img).unwrap());
    let volume = NtfsVolume::open(dev).unwrap();
    let control = scan::ScanControl::new();
    let mut nodes = Vec::new();
    let mut cb = scan::ScanCallbacks {
        on_node: &mut |n: FileNode| nodes.push(n),
        on_progress: &mut |_p| {},
    };
    let summary = scan::quick_scan(&volume, &control, &mut cb).unwrap();
    assert_eq!(
        summary.torn, 1,
        "torn record with broken walk is counted, not swallowed"
    );
    assert!(
        nodes.iter().all(|n| n.name != "photo.jpg"),
        "torn record with broken walk must not appear as a file"
    );
}

#[test]
fn fully_reallocated_deleted_record_is_destroyed_not_listed() {
    // Reference viability model (NTFSSearchDLL FUN_18001acc0 @ decompile
    // :21190-21263, worklog/REF-NTFS.md §6): a deleted non-directory file
    // larger than 0x3FF bytes whose every run's first cluster is claimed
    // (allocated in $Bitmap or by a live extent) is DESTROYED — not listed.
    let specs = vec![
        SeedFile::new("control.txt", 100, true).deleted(),
        SeedFile::new("victim.bin", 2000, false)
            .deleted()
            .reclaimed(),
        SeedFile::new("live.doc", 700, false),
    ];
    let seeded = build(&specs);
    let img = temp_path("destroyed").join("image.raw");
    std::fs::write(&img, &seeded.image).unwrap();
    let dev = Arc::new(ImageDevice::open(&img).unwrap());
    let volume = NtfsVolume::open(dev).unwrap();
    let control = scan::ScanControl::new();
    let mut nodes = Vec::new();
    let mut cb = scan::ScanCallbacks {
        on_node: &mut |n: FileNode| nodes.push(n),
        on_progress: &mut |_p| {},
    };
    let summary = scan::quick_scan(&volume, &control, &mut cb).unwrap();
    assert!(
        nodes.iter().all(|n| n.name != "victim.bin"),
        "a fully-reallocated deleted record must not be listed"
    );
    assert_eq!(
        summary.destroyed, 1,
        "the destroyed record is counted: {summary:?}"
    );
    // The controls behave as before: the freed deleted file and live file
    // are listed.
    assert!(nodes.iter().any(|n| n.name == "control.txt"));
    assert!(nodes.iter().any(|n| n.name == "live.doc"));
    assert_eq!(
        summary.deleted,
        1,
        "deleted nodes: {:?}",
        nodes
            .iter()
            .map(|n| (n.name.as_str(), n.deleted))
            .collect::<Vec<_>>()
    );
    // The volume root (".") also counts as a live node (the exempt
    // structural root — PORT-MATRIX §5.11).
    assert_eq!(summary.live, 2, "root + live.doc: {summary:?}");
}

#[test]
fn partially_overwritten_deleted_record_stays_listed() {
    // Same citation: partially-overwritten (only some runs claimed) deleted
    // files REMAIN listed — the destroy rule fires only when
    // 0 < total && claimed == total.
    let specs = vec![SeedFile::new("part.bin", 4096, false)
        .deleted()
        .fragmented()
        .reclaimed_first_run()];
    let seeded = build(&specs);
    let img = temp_path("partial").join("image.raw");
    std::fs::write(&img, &seeded.image).unwrap();
    let dev = Arc::new(ImageDevice::open(&img).unwrap());
    let volume = NtfsVolume::open(dev).unwrap();
    let control = scan::ScanControl::new();
    let mut nodes = Vec::new();
    let mut cb = scan::ScanCallbacks {
        on_node: &mut |n: FileNode| nodes.push(n),
        on_progress: &mut |_p| {},
    };
    let summary = scan::quick_scan(&volume, &control, &mut cb).unwrap();
    let node = nodes
        .iter()
        .find(|n| n.name == "part.bin")
        .expect("partially-overwritten deleted record stays listed");
    assert_eq!(node.runs.as_ref().unwrap().len(), 2);
    assert_eq!(summary.destroyed, 0);
    assert_eq!(summary.deleted, 1);
}

#[test]
fn small_deleted_files_take_the_fast_path() {
    // Erratum #7: the viability gate is STRICT `0x3ff < size` — files at or
    // below 1023 bytes are listed unconditionally, even fully reallocated.
    let specs = vec![
        SeedFile::new("small-victim.bin", 1023, false)
            .deleted()
            .reclaimed(),
        SeedFile::new("resident-victim.txt", 300, true)
            .deleted()
            .reclaimed(),
    ];
    let seeded = build(&specs);
    let img = temp_path("fastpath").join("image.raw");
    std::fs::write(&img, &seeded.image).unwrap();
    let dev = Arc::new(ImageDevice::open(&img).unwrap());
    let volume = NtfsVolume::open(dev).unwrap();
    let control = scan::ScanControl::new();
    let mut nodes = Vec::new();
    let mut cb = scan::ScanCallbacks {
        on_node: &mut |n: FileNode| nodes.push(n),
        on_progress: &mut |_p| {},
    };
    let summary = scan::quick_scan(&volume, &control, &mut cb).unwrap();
    assert!(
        nodes.iter().any(|n| n.name == "small-victim.bin"),
        "size 1023 takes the fast path (strict 0x3ff < size)"
    );
    assert!(
        nodes.iter().any(|n| n.name == "resident-victim.txt"),
        "resident files have no runs to lose"
    );
    assert_eq!(summary.destroyed, 0);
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
fn deleted_file_with_zeroed_initialized_size_recovers_fully() {
    // Real-Windows behavior regression (device-e2e run 46526525092): Windows
    // zeroes $DATA initialized_size on deleted records — a recovery budget
    // derived from initialized_size recovered deleted files as 0 bytes while
    // live files were byte-identical. The budget is real_size; this test
    // simulates the zeroed field on disk and asserts full recovery.
    let seeded = build(&specs());
    let dir = temp_path("zeroed-init");
    let img = dir.join("image.raw");
    // Locate "deleted_doc.docx" (record 7+6 = 13) and zero its non-resident
    // $DATA initialized_size field (attribute-level offset 0x38 from the
    // attribute start; the testkit lays $DATA out last before the end
    // marker — find it by scanning the record for the attribute).
    let mut image = seeded.image.clone();
    let rec_no: u64 = 13;
    let rec_off = (seeded.mft_lcn * 512 + rec_no * 1024) as usize;
    assert_eq!(&image[rec_off..rec_off + 4], b"FILE");
    // Walk the record's attributes to find the unnamed $DATA (0x80).
    let mut off = rec_off + 56; // attributes_offset per the testkit layout
    loop {
        let attr_type = u32::from_le_bytes(image[off..off + 4].try_into().unwrap());
        if attr_type == 0xFFFF_FFFF {
            panic!("no $DATA attribute found in the seeded record");
        }
        let len = u32::from_le_bytes(image[off + 4..off + 8].try_into().unwrap()) as usize;
        if attr_type == 0x80 && image[off + 8] == 1 {
            // Non-resident $DATA: zero initialized_size (attribute offset
            // 0x38) — exactly what Windows leaves behind on a deleted file.
            image[off + 0x38..off + 0x40].fill(0);
            break;
        }
        off += len;
    }
    std::fs::write(&img, &image).unwrap();
    let dev = Arc::new(ImageDevice::open(&img).unwrap());
    let volume = NtfsVolume::open(dev).unwrap();
    let control = scan::ScanControl::new();
    let mut nodes = Vec::new();
    let mut cb = scan::ScanCallbacks {
        on_node: &mut |n: FileNode| nodes.push(n),
        on_progress: &mut |_| {},
    };
    scan::quick_scan(&volume, &control, &mut cb).unwrap();
    let node = nodes
        .iter()
        .find(|n| n.name == "deleted_doc.docx")
        .expect("deleted node still listed after initialized_size is zeroed");
    assert_eq!(
        node.initialized, 0,
        "the zeroed field must be reported as-is"
    );
    let dest = dir.join("out");
    std::fs::create_dir_all(&dest).unwrap();
    let outcome = recover::recover_file(&volume, node, &dest, Some(&img)).unwrap();
    let expected = seeded
        .manifest
        .iter()
        .find(|m| m.name == "deleted_doc.docx")
        .unwrap();
    assert!(outcome.verified);
    assert_eq!(
        outcome.bytes, expected.size,
        "full real_size budget recovered"
    );
    assert_eq!(outcome.sha256, expected.sha256);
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
fn bitmap_located_by_name_when_record6_is_not_bitmap() {
    // Reference location by NAME ([SD] FUN_1800410e0 @ decompile :52049-52074,
    // FUN_180040d70 @ :51895-51940): swap the $Bitmap record with a file
    // record through the image bytes — record 6 is no longer $Bitmap, and the
    // scan must still load the bitmap (deleted-file confidence keeps working)
    // by finding the hidden+system "$Bitmap" record at its new slot.
    let specs_local = vec![
        SeedFile::new("photo.jpg", 2500, false),
        SeedFile::new("gone.doc", 2000, false).deleted(),
    ];
    let seeded = build(&specs_local);
    let mut image = seeded.image.clone();
    let rs = seeded.record_size as usize;
    let off = |rec: u64| (seeded.mft_lcn * 512) as usize + rec as usize * rs;
    // Move $Bitmap to slot 7 (the first file slot) and the file to slot 6.
    let mut bitmap_rec = vec![0u8; rs];
    bitmap_rec.copy_from_slice(&image[off(6)..off(6) + rs]);
    let mut file_rec = vec![0u8; rs];
    file_rec.copy_from_slice(&image[off(7)..off(7) + rs]);
    image[off(6)..off(6) + rs].copy_from_slice(&file_rec);
    image[off(7)..off(7) + rs].copy_from_slice(&bitmap_rec);
    let img = temp_path("bitmap-by-name").join("image.raw");
    std::fs::write(&img, &image).unwrap();
    let dev = Arc::new(ImageDevice::open(&img).unwrap());
    let volume = NtfsVolume::open(dev).unwrap();
    let control = scan::ScanControl::new();
    let mut nodes = Vec::new();
    let mut cb = scan::ScanCallbacks {
        on_node: &mut |n: FileNode| nodes.push(n),
        on_progress: &mut |_p| {},
    };
    let summary = scan::quick_scan(&volume, &control, &mut cb).unwrap();
    // The deleted file still gets bitmap-graded confidence (High: clusters
    // freed) — the bitmap was found by name at slot 7.
    let gone = nodes.iter().find(|n| n.name == "gone.doc").unwrap();
    assert_eq!(gone.confidence, scan::Confidence::High);
    assert!(summary.corrupt == 0, "{summary:?}");
}

#[test]
fn bitmap_loads_from_unnamed_data_real_volume_shape() {
    // Real-NTFS $Bitmap shape: the cluster bits live in the record's
    // UNNAMED $DATA (0x80), not a typed 0xB0 attribute (real-volume
    // device-e2e run 46596436834 — `ClusterBitmap::load` rejected the real
    // phase-1 volume's record 6; TSK's loader likewise takes the $Bitmap
    // record's $DATA, REF-FORENSIC.md §2.5 `ntfs_load_bmap` @
    // ntfs.c:3287-3303). Patch the seeded record 6's typed 0xB0 attribute
    // into an unnamed $DATA — the attribute layout is identical apart from
    // the type word — and the bitmap must load and keep grading deleted
    // files (the real-volume parity the device-e2e surgical-delete guard
    // depends on: `scan output carries no $Bitmap data locations`).
    let specs_local = vec![
        SeedFile::new("photo.jpg", 2500, false),
        SeedFile::new("gone.doc", 2000, false).deleted(),
    ];
    let seeded = build(&specs_local);
    let mut image = seeded.image.clone();
    let rs = seeded.record_size as usize;
    let off = |rec: u64| (seeded.mft_lcn * 512) as usize + rec as usize * rs;
    // Record 6's attribute sequence is $SI, $FILE_NAME, then the typed
    // 0xB0 bitmap attribute. Walk from attributes_offset (record +20) and
    // rewrite the first attribute whose type word is 0xB0 into 0x80.
    let rec6 = off(6);
    let attrs_off = u16::from_le_bytes([image[rec6 + 20], image[rec6 + 21]]) as usize;
    let mut off_in_rec = attrs_off;
    let mut patched = false;
    loop {
        let at = rec6 + off_in_rec;
        let attr_type =
            u32::from_le_bytes([image[at], image[at + 1], image[at + 2], image[at + 3]]);
        if attr_type == 0xFFFF_FFFF {
            break;
        }
        let attr_len =
            u32::from_le_bytes([image[at + 4], image[at + 5], image[at + 6], image[at + 7]])
                as usize;
        if attr_type == 0xB0 {
            // Type word 0xB0 → 0x80 ($DATA): the real-volume carrier.
            image[at..at + 4].copy_from_slice(&0x80u32.to_le_bytes());
            patched = true;
            break;
        }
        off_in_rec += attr_len;
    }
    assert!(
        patched,
        "the seeded record 6 must carry the typed 0xB0 attribute to patch"
    );
    let img = temp_path("bitmap-data-shape").join("image.raw");
    std::fs::write(&img, &image).unwrap();
    let dev = Arc::new(ImageDevice::open(&img).unwrap());
    let volume = NtfsVolume::open(dev).unwrap();
    let control = scan::ScanControl::new();
    let mut nodes = Vec::new();
    let mut cb = scan::ScanCallbacks {
        on_node: &mut |n: FileNode| nodes.push(n),
        on_progress: &mut |_p| {},
    };
    let summary = scan::quick_scan(&volume, &control, &mut cb).unwrap();
    // The deleted file is still graded against the loaded bitmap (High:
    // its clusters are freed in $Bitmap) — proving the $DATA-carrier load,
    // and the data locations are surfaced for the surgical-delete tooling.
    let gone = nodes.iter().find(|n| n.name == "gone.doc").unwrap();
    assert_eq!(gone.confidence, scan::Confidence::High);
    // Direct load check: the bitmap's data locations are non-empty (the
    // device-e2e guard requires at least one segment).
    let bitmap = diskwizard_core::ntfs::bitmap::ClusterBitmap::load(&volume).unwrap();
    assert!(
        !bitmap.data_locations().is_empty(),
        "the $DATA-carrier bitmap must report its on-disk data locations"
    );
    assert!(summary.corrupt == 0, "{summary:?}");
}
