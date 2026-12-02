//! Bridge integration tests — the connector-contract surface against a real
//! seeded NTFS image through ImageDevice (the same AppState the Tauri shell
//! manages). No mocks: scans, queries, previews, sessions, and recovery all
//! run the real engine; every byte compared is measured.

use diskwizard_ipc::dto::*;
use diskwizard_ipc::{results, AppState, RecordingRecoverySink, RecordingScanSink};
use std::sync::Arc;
use std::time::{Duration, Instant};

fn setup(name: &str) -> (Arc<AppState>, std::path::PathBuf, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("dw-ipc-{}-{}", std::process::id(), name));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let (img, manifest) = diskwizard_testkit::seed::write_seed(&dir).unwrap();
    let state = Arc::new(AppState::new(dir.join("sessions")));
    (state, img, manifest)
}

fn wait_scan_done(state: &AppState, scan_id: &str) -> ScanState {
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let s = state.get_scan_state(scan_id).unwrap();
        if matches!(s.status.as_str(), "completed" | "cancelled" | "failed") {
            return s;
        }
        assert!(
            Instant::now() < deadline,
            "scan did not finish in time: {s:?}"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn scan_seed(state: &Arc<AppState>, img: &std::path::Path) -> String {
    let target = state.register_image(img).unwrap();
    let scan_id = state
        .start_scan(
            ScanParams {
                target_id: target,
                path_scope: None,
            },
            None,
        )
        .unwrap();
    let s = wait_scan_done(state, &scan_id);
    assert_eq!(s.status, "completed", "seeded scan must complete: {s:?}");
    scan_id
}

#[test]
fn scan_streams_monotonic_progress_and_completes() {
    let (state, img, _m) = setup("scan-progress");
    let target = state.register_image(&img).unwrap();
    let sink = Arc::new(RecordingScanSink::default());
    let scan_id = state
        .start_scan(
            ScanParams {
                target_id: target,
                path_scope: None,
            },
            Some(sink.clone()),
        )
        .unwrap();
    let s = wait_scan_done(&state, &scan_id);
    assert_eq!(s.status, "completed");
    assert!(s.progress.overall_progress + 1e-9 >= 1.0);
    assert_eq!(s.progress.stage, "done");
    let events = sink.0.lock().unwrap();
    assert!(events.len() >= 2, "progress must stream, not just complete");
    let mut last = 0.0f64;
    for e in events.iter() {
        assert!(
            e.overall_progress + 1e-9 >= last,
            "overall progress must never regress: {} < {last}",
            e.overall_progress
        );
        last = e.overall_progress;
    }
    assert_eq!(events.last().unwrap().stage, "done");
    assert!(events.last().unwrap().bytes_scanned >= events.last().unwrap().bytes_total);
    assert!(s.progress.files_found >= 9);
}

#[test]
fn pause_resume_cancel_state_machine_is_honest() {
    let (state, img, _m) = setup("scan-states");
    let scan_id = scan_seed(&state, &img);
    // A finished scan can no longer be paused or resumed — typed errors,
    // not silent no-ops.
    assert_eq!(
        state.pause_scan(&scan_id).unwrap_err().code,
        "scan-not-running"
    );
    assert_eq!(
        state.resume_scan(&scan_id).unwrap_err().code,
        "scan-not-paused"
    );
    assert_eq!(
        state.cancel_scan(&scan_id).unwrap_err().code,
        "scan-not-running"
    );
}

#[test]
fn results_query_filter_sort_tree_detail() {
    let (state, img, _m) = setup("results-query");
    let scan_id = scan_seed(&state, &img);
    let job = state.get_scan_job(&scan_id).unwrap();

    // Query with a real filter + sort.
    let filter = ResultsFilter {
        hide_empty_files: true,
        ..Default::default()
    };
    let sort = SortSpec {
        field: "size".into(),
        direction: "desc".into(),
    };
    let page = results::query_results(
        &job,
        &filter,
        &sort,
        &PageSpec {
            offset: 0,
            limit: 5,
        },
    )
    .unwrap();
    assert!(page.total >= 9, "seeded files must be indexed: {page:?}");
    for w in page.nodes.windows(2) {
        assert!(w[0].size_bytes >= w[1].size_bytes, "sort must hold");
    }

    // Every file has its reconstructed path attached after tree-build.
    let all = results::query_results(
        &job,
        &Default::default(),
        &SortSpec {
            field: "name".into(),
            direction: "asc".into(),
        },
        &PageSpec {
            offset: 0,
            limit: 200,
        },
    )
    .unwrap();
    let files: Vec<_> = all.nodes.iter().filter(|n| n.kind == "file").collect();
    assert!(files.len() >= 9);
    for f in &files {
        let path = f.path.as_deref().expect("path attached after tree build");
        assert!(
            path.ends_with(&f.name),
            "path {path} must end in {}",
            f.name
        );
    }

    // Deleted files carry their origin.
    assert!(
        all.nodes.iter().any(|n| n.origin == "deleted"),
        "the seeded deletions must be visible"
    );

    // Trees: path root + type categories.
    let path_root = results::get_result_tree(&job, None, "path").unwrap();
    assert!(!path_root.nodes.is_empty());
    let type_root = results::get_result_tree(&job, None, "type").unwrap();
    assert!(!type_root.nodes.is_empty());
    assert!(type_root.nodes.iter().all(|n| n.icon == "category"));

    // Detail carries engine facts.
    let sample = &files[0];
    let detail = results::get_node_detail(&job, &sample.id).unwrap();
    assert_eq!(detail.node.id, sample.id);
    assert!(detail.node.attributes.contains_key("mftRecord"));
}

#[test]
fn preview_text_hex_and_bounds() {
    let (state, img, _m) = setup("preview");
    let scan_id = scan_seed(&state, &img);
    let job = state.get_scan_job(&scan_id).unwrap();
    let all = results::query_results(
        &job,
        &Default::default(),
        &SortSpec {
            field: "name".into(),
            direction: "asc".into(),
        },
        &PageSpec {
            offset: 0,
            limit: 200,
        },
    )
    .unwrap();
    let text_node = all
        .nodes
        .iter()
        .find(|n| n.extension.as_deref() == Some("txt"))
        .expect("seeded text file");
    match results::request_preview(&job, &text_node.id).unwrap() {
        PreviewPayload::Text {
            text,
            encoding,
            total_size,
            truncated,
        } => {
            assert_eq!(encoding, "utf-8");
            assert!(total_size > 0);
            assert!(!truncated, "seeded text files are small");
            assert!(!text.is_empty());
        }
        other => panic!("text file must preview as text: {other:?}"),
    }
    let bin_node = all
        .nodes
        .iter()
        .find(|n| n.extension.as_deref() == Some("bin"))
        .expect("seeded binary file");
    match results::request_preview(&job, &bin_node.id).unwrap() {
        PreviewPayload::Hex {
            bytes,
            total_size,
            base_offset,
        } => {
            assert!(!bytes.is_empty());
            assert!(total_size > 0);
            assert_eq!(base_offset, 0);
        }
        other => panic!("binary file must preview as hex: {other:?}"),
    }
    let dir_node = all.nodes.iter().find(|n| n.kind == "directory").unwrap();
    assert_eq!(
        results::request_preview(&job, &dir_node.id)
            .unwrap_err()
            .code,
        "preview-unsupported"
    );
}

#[test]
fn session_save_list_load_roundtrip() {
    let (state, img, _m) = setup("sessions");
    let scan_id = scan_seed(&state, &img);
    let before = results::query_results(
        &state.get_scan_job(&scan_id).unwrap(),
        &Default::default(),
        &SortSpec {
            field: "name".into(),
            direction: "asc".into(),
        },
        &PageSpec {
            offset: 0,
            limit: 200,
        },
    )
    .unwrap();

    let meta = state.save_session(&scan_id, None).unwrap();
    assert!(meta.completed, "the scan completed before the save");
    assert!(meta.files_found >= 9);

    let listed = state.list_sessions().unwrap();
    assert!(
        listed.iter().any(|m| m.id == meta.id),
        "saved session must list"
    );

    // loadSession resolves a bare file name against the sessions directory.
    let loaded = state.load_session(&meta.file_name).unwrap();
    let after = results::query_results(
        &state.get_scan_job(&loaded).unwrap(),
        &Default::default(),
        &SortSpec {
            field: "name".into(),
            direction: "asc".into(),
        },
        &PageSpec {
            offset: 0,
            limit: 200,
        },
    )
    .unwrap();
    assert_eq!(
        before.total, after.total,
        "node count must survive the roundtrip"
    );
    assert_eq!(before.total_bytes, after.total_bytes);

    // Corrupt session files fail loudly, never partially load.
    let bad = state.sessions_dir.join("corrupt.rsf");
    std::fs::write(&bad, "{ not json").unwrap();
    assert_eq!(
        state.load_session("corrupt.rsf").unwrap_err().code,
        "session-corrupt"
    );
}

// ---- .rsf v2 (reference alignment, wiring session T6) --------------------

/// The auto-save name follows the reference convention
/// `auto_<volume>_<MM>_<DD>_<HH>_<MM>_<SS>.rsf` with the volume label
/// sanitized per FUN_140286930 (corpus rsf-format--scan-session.md §5.5).
/// The seeded image's record 3 carries the label "Seeded NTFS".
#[test]
fn session_auto_name_follows_the_reference_convention() {
    let (state, img, _m) = setup("auto-name");
    let scan_id = scan_seed(&state, &img);
    let meta = state.save_session(&scan_id, None).unwrap();
    assert!(
        regex_auto_name(&meta.file_name).is_some(),
        "auto-save name must be auto_<label>_<MM>_<DD>_<HH>_<MM>_<SS>.rsf, got {:?}",
        meta.file_name
    );
    // get_session_meta resolves the SAME bare name load_session does.
    let m = state.get_session_meta(&meta.file_name).unwrap();
    assert_eq!(m.id, meta.id, "bare-name resolution must work for meta too");
}

/// Manual, dependency-free shape check for the reference name convention
/// (a regex crate would be a new dependency for one assertion).
fn regex_auto_name(name: &str) -> Option<()> {
    let rest = name.strip_prefix("auto_Seeded NTFS_")?;
    let stem = rest.strip_suffix(".rsf")?;
    let parts: Vec<&str> = stem.split('_').collect();
    if parts.len() != 5 {
        return None;
    }
    for p in &parts {
        if p.len() != 2 || !p.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
    }
    // MM_DD_HH_MM_SS ranges (a stamp outside these is not a clock).
    let n: Vec<u32> = parts.iter().map(|p| p.parse().unwrap()).collect();
    let clock_ok =
        (1..=12).contains(&n[0]) && (1..=31).contains(&n[1]) && n[2] < 24 && n[3] < 60 && n[4] < 60;
    if clock_ok {
        Some(())
    } else {
        None
    }
}

/// v1 session files (pre-v2 tree, no volume context) still load: results
/// are browsable; the volume is NOT auto-attached because v1 carries no
/// identity to verify against — the documented v1 limitation, never a
/// silent wrong-volume attach (preview fails its typed preview-missing-data).
#[test]
fn v1_session_file_loads_results_without_volume_attach() {
    let (state, img, _m) = setup("v1-load");
    let scan_id = scan_seed(&state, &img);
    let meta = state.save_session(&scan_id, None).unwrap();
    // Manufacture a v1 document: same tree, version 1, no volume_context.
    let v2_text = std::fs::read_to_string(state.sessions_dir.join(&meta.file_name)).unwrap();
    let mut v: serde_json::Value = serde_json::from_str(&v2_text).unwrap();
    v["version"] = serde_json::json!(1);
    v.as_object_mut().unwrap().remove("volume_context");
    let v1_name = "v1-session.rsf";
    std::fs::write(
        state.sessions_dir.join(v1_name),
        serde_json::to_string(&v).unwrap(),
    )
    .unwrap();

    let loaded = state.load_session(v1_name).unwrap();
    let job = state.get_scan_job(&loaded).unwrap();
    let page = results::query_results(
        &job,
        &Default::default(),
        &SortSpec {
            field: "name".into(),
            direction: "asc".into(),
        },
        &PageSpec {
            offset: 0,
            limit: 200,
        },
    )
    .unwrap();
    assert!(page.total >= 9, "v1 results must load");
    // The v1 limitation is honest: no identity → no volume → typed refusal.
    let file_node = page
        .nodes
        .iter()
        .find(|n| n.extension.as_deref() == Some("txt"))
        .expect("seeded text file");
    let err = results::request_preview(&job, &file_node.id).unwrap_err();
    assert_eq!(err.code, "preview-missing-data");
}

/// The v2 regression for the loaded-session volume gap (archived
/// CORE-STATE G4): a restored session re-opens its source volume by
/// identity, so preview (and recovery) work after load — the reference's
/// resume-without-rescan semantics (corpus workflow §7 step 5).
#[test]
fn loaded_v2_session_restores_volume_by_identity() {
    let (state, img, _m) = setup("v2-attach");
    let scan_id = scan_seed(&state, &img);
    let before = results::query_results(
        &state.get_scan_job(&scan_id).unwrap(),
        &Default::default(),
        &SortSpec {
            field: "name".into(),
            direction: "asc".into(),
        },
        &PageSpec {
            offset: 0,
            limit: 200,
        },
    )
    .unwrap();
    let meta = state.save_session(&scan_id, None).unwrap();

    // The persisted document carries the reference's record-2/3 semantics.
    let text = std::fs::read_to_string(state.sessions_dir.join(&meta.file_name)).unwrap();
    let doc: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(doc["version"].as_u64(), Some(2), "save_session writes v2");
    let ctx = &doc["volume_context"];
    assert_eq!(ctx["volume_serial"].as_u64(), Some(0x1234_5678_9ABC_DEF0));
    let boot = ctx["boot_sector"].as_array().unwrap();
    assert_eq!(boot.len(), 512, "the boot-sector snapshot is 512 bytes");
    let first2: Vec<u8> = boot[..2]
        .iter()
        .filter_map(|b| b.as_u64().map(|v| v as u8))
        .collect();
    assert_eq!(&first2, &[0xEB, 0x52], "snapshot bytes are the real DBR");

    let loaded = state.load_session(&meta.file_name).unwrap();
    let job = state.get_scan_job(&loaded).unwrap();
    let after = results::query_results(
        &job,
        &Default::default(),
        &SortSpec {
            field: "name".into(),
            direction: "asc".into(),
        },
        &PageSpec {
            offset: 0,
            limit: 200,
        },
    )
    .unwrap();
    assert_eq!(before.total, after.total, "tree survives the roundtrip");

    // BEFORE the fix this failed preview-missing-data; now the volume is
    // re-attached by identity and the real read succeeds.
    let file_node = after
        .nodes
        .iter()
        .find(|n| n.extension.as_deref() == Some("txt"))
        .expect("seeded text file");
    let payload = results::request_preview(&job, &file_node.id).unwrap();
    match payload {
        PreviewPayload::Hex { .. } | PreviewPayload::Text { .. } => {}
    }
}

/// Identity is enforced, not assumed: a session whose stored serial matches
/// no live volume attaches nothing — preview fails its typed refusal rather
/// than reading a wrong volume.
#[test]
fn wrong_serial_session_attaches_no_volume() {
    let (state, img, _m) = setup("wrong-serial");
    let scan_id = scan_seed(&state, &img);
    let meta = state.save_session(&scan_id, None).unwrap();
    let text = std::fs::read_to_string(state.sessions_dir.join(&meta.file_name)).unwrap();
    let mut v: serde_json::Value = serde_json::from_str(&text).unwrap();
    v["volume_context"]["volume_serial"] = serde_json::json!(0xDEAD_BEEFu64);
    let tampered = "tampered-serial.rsf";
    std::fs::write(
        state.sessions_dir.join(tampered),
        serde_json::to_string(&v).unwrap(),
    )
    .unwrap();

    let loaded = state.load_session(tampered).unwrap();
    let job = state.get_scan_job(&loaded).unwrap();
    let page = results::query_results(
        &job,
        &Default::default(),
        &SortSpec {
            field: "name".into(),
            direction: "asc".into(),
        },
        &PageSpec {
            offset: 0,
            limit: 200,
        },
    )
    .unwrap();
    assert!(page.total >= 9, "results still browse without a volume");
    let file_node = page
        .nodes
        .iter()
        .find(|n| n.extension.as_deref() == Some("txt"))
        .expect("seeded text file");
    let err = results::request_preview(&job, &file_node.id).unwrap_err();
    assert_eq!(
        err.code, "preview-missing-data",
        "a serial mismatch must never attach a volume"
    );
}

#[test]
fn wire_shapes_match_the_ts_contract_exactly() {
    // The TS adapter sends `{ kind: 'nodes', nodeIds: [...] }` and
    // `{ kind: 'all', filter: {...} }` (tauri-connector.ts). The first
    // bridge shipped `node_ids` (enum-level rename_all does not touch
    // variant fields) and every recover-selected call failed silently in
    // deserialization — this test pins the exact wire spellings so a
    // mismatch can never ship again (CONTRIBUTING.md rule 10).
    let nodes: RecoverySelection =
        serde_json::from_str(r#"{"kind":"nodes","nodeIds":["a","b"]}"#).unwrap();
    match nodes {
        RecoverySelection::Nodes { node_ids } => assert_eq!(node_ids, vec!["a", "b"]),
        other => panic!("wrong variant deserialized: {other:?}"),
    }
    let all: RecoverySelection =
        serde_json::from_str(r#"{"kind":"all","filter":{"hideEmptyFiles":false}}"#).unwrap();
    match all {
        RecoverySelection::All { .. } => {}
        other => panic!("wrong variant deserialized: {other:?}"),
    }
    // Serialized DTOs must emit camelCase keys back to the UI.
    let bad_sector = serde_json::to_string(&BadSectorRange {
        start_byte: 1,
        size_bytes: 2,
    })
    .unwrap();
    assert_eq!(bad_sector, r#"{"startByte":1,"sizeBytes":2}"#);
}

#[test]
fn recovery_recover_all_is_byte_identical() {
    let (state, img, manifest) = setup("recovery");
    let scan_id = scan_seed(&state, &img);
    let sink = Arc::new(RecordingRecoverySink::default());
    let dest = state
        .sessions_dir
        .parent()
        .unwrap()
        .join("recovered")
        .display()
        .to_string();

    let job_id = results::start_recovery(
        &state,
        &scan_id,
        RecoverySelection::All {
            filter: Box::new(ResultsFilter::default()),
            exclude_ids: Vec::new(),
        },
        dest.clone(),
        RecoveryOptions::default(),
        Some(sink.clone()),
    )
    .unwrap();

    let deadline = Instant::now() + Duration::from_secs(60);
    let report = loop {
        let job = state.get_recovery_job(&job_id).unwrap();
        match job.report() {
            Ok(r) => break r,
            Err(_) => {
                assert!(Instant::now() < deadline, "recovery did not finish in time");
                std::thread::sleep(Duration::from_millis(10));
            }
        }
    };
    assert_eq!(report.status, "completed", "{report:?}");
    assert!(report.processed_total >= 9);
    assert!(report.total_bytes_written > 0);
    assert!(report.verified);

    // Progress streamed and never regressed.
    {
        let events = sink.0.lock().unwrap();
        let mut last = 0.0f64;
        for e in events.iter() {
            assert!(e.overall_progress + 1e-9 >= last);
            last = e.overall_progress;
        }
        assert!(!events.is_empty());
    }

    // Every recovered file is byte-identical to the ground-truth manifest.
    let manifest: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&manifest).unwrap()).unwrap();
    let mut checked = 0usize;
    for entry in manifest["entries"].as_array().unwrap() {
        let path = entry["path"].as_str().unwrap();
        let sha = entry["sha256"].as_str().unwrap().to_lowercase();
        let recovered = std::path::Path::new(&dest).join(path);
        assert!(recovered.exists(), "recovered file missing: {path}");
        let data = std::fs::read(&recovered).unwrap();
        use sha2::Digest;
        let digest = sha2::Sha256::digest(&data);
        assert_eq!(
            hex::encode(digest),
            sha,
            "recovered {path} must be byte-identical"
        );
        checked += 1;
    }
    assert!(checked >= 9);
}

#[test]
fn recovery_skip_and_overwrite_collision_policies() {
    let (state, img, _m) = setup("collision");
    let scan_id = scan_seed(&state, &img);
    let dest = state
        .sessions_dir
        .parent()
        .unwrap()
        .join("coll")
        .display()
        .to_string();
    // Seed the destination with a same-named file to collide against.
    std::fs::create_dir_all(&dest).unwrap();
    let job = state.get_scan_job(&scan_id).unwrap();
    let all = results::query_results(
        &job,
        &Default::default(),
        &SortSpec {
            field: "name".into(),
            direction: "asc".into(),
        },
        &PageSpec {
            offset: 0,
            limit: 200,
        },
    )
    .unwrap();
    let victim = all
        .nodes
        .iter()
        .find(|n| n.kind == "file")
        .expect("a seeded file");
    std::fs::write(
        std::path::Path::new(&dest).join(&victim.name),
        b"pre-existing",
    )
    .unwrap();

    let job_id = results::start_recovery(
        &state,
        &scan_id,
        RecoverySelection::Nodes {
            node_ids: vec![victim.id.clone()],
        },
        dest.clone(),
        RecoveryOptions {
            collision: Some("skip".into()),
            ..Default::default()
        },
        None,
    )
    .unwrap();
    let report = wait_report(&state, &job_id);
    assert_eq!(report.status, "completed");
    assert_eq!(
        report.skipped.len(),
        1,
        "skip policy must skip the collision"
    );
    assert_eq!(
        std::fs::read(std::path::Path::new(&dest).join(&victim.name)).unwrap(),
        b"pre-existing",
        "skip must leave the existing file untouched"
    );

    let job_id = results::start_recovery(
        &state,
        &scan_id,
        RecoverySelection::Nodes {
            node_ids: vec![victim.id.clone()],
        },
        dest.clone(),
        RecoveryOptions {
            collision: Some("overwrite".into()),
            ..Default::default()
        },
        None,
    )
    .unwrap();
    let report = wait_report(&state, &job_id);
    assert_eq!(report.status, "completed");
    let data = std::fs::read(std::path::Path::new(&dest).join(&victim.name)).unwrap();
    assert_ne!(
        data, b"pre-existing",
        "overwrite must replace the existing file"
    );
    assert_eq!(data.len() as u64, victim.size_bytes);
}

fn wait_report(state: &AppState, job_id: &str) -> RecoveryReport {
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        let job = state.get_recovery_job(job_id).unwrap();
        match job.report() {
            Ok(r) => return r,
            Err(_) => {
                assert!(Instant::now() < deadline, "recovery did not finish");
                std::thread::sleep(Duration::from_millis(10));
            }
        }
    }
}

/// T15 port: junk suppression + priority type-sort over the seeded scan.
#[test]
fn junk_filter_and_priority_ordering() {
    use diskwizard_ipc::results::query_results;
    let (state, img, _m) = setup("t15-filter");
    let scan_id = scan_seed(&state, &img);
    let job = state.get_scan_job(&scan_id).unwrap();
    // Junk names never appear (FilterFolder.ini equality port).
    let all = query_results(
        &job,
        &Default::default(),
        &SortSpec {
            field: "name".into(),
            direction: "asc".into(),
        },
        &PageSpec {
            offset: 0,
            limit: 500,
        },
    )
    .unwrap();
    for n in &all.nodes {
        assert!(
            !diskwizard_core::classify::is_junk_file(&n.name),
            "{:?}",
            n.name
        );
        assert!(
            !diskwizard_core::classify::is_junk_folder(&n.name),
            "{:?}",
            n.name
        );
    }
    // Type sort: tier (Picture<Video<Document<Audio<Archive) then 2-digit key.
    let by_type = query_results(
        &job,
        &Default::default(),
        &SortSpec {
            field: "type".into(),
            direction: "asc".into(),
        },
        &PageSpec {
            offset: 0,
            limit: 500,
        },
    )
    .unwrap();
    // The type sort is category-major, priority-minor: within one category
    // the PriorityDisplayType tier+key order must hold monotonically.
    let per_cat: Vec<(&str, (u8, u8))> = by_type
        .nodes
        .iter()
        .filter(|n| n.kind == "file")
        .filter_map(|n| n.category.as_deref().map(|c| (c, n)))
        .map(|(c, n)| {
            (
                c,
                n.extension
                    .as_deref()
                    .map(|e| diskwizard_core::classify::priority_rank(&e.to_ascii_lowercase()))
                    .unwrap_or((5, 0)),
            )
        })
        .collect();
    let mut last: Option<(&str, (u8, u8))> = None;
    for (cat, rank) in &per_cat {
        if let Some((lc, lr)) = last {
            if lc == *cat {
                assert!(lr <= *rank, "priority order within {lc} must hold");
            }
        }
        last = Some((*cat, *rank));
    }
}

// ---- smart wire shapes -----------------------------------------------------

#[test]
fn smart_wire_shapes_match_the_ts_contract_exactly() {
    // CONTRIBUTING rule 10: the exact camelCase spellings the TS adapter
    // reads (health.ts / tauri-connector.ts). Pins: provenance map keys,
    // HealthDeviceDto's nesting, and the unified model's field names.
    let sd = diskwizard_core::smart::SmartData::unsupported(" PhysicalDrive0 ", "test reason");
    let json = serde_json::to_value(&sd).unwrap();
    let obj = json.as_object().unwrap();
    for key in [
        "deviceId",
        "model",
        "serial",
        "firmware",
        "busType",
        "temperatureC",
        "temperatureMaxC",
        "wearPercent",
        "powerOnHours",
        "powerCycles",
        "healthStatus",
        "mediaErrors",
        "readErrorsUncorrected",
        "writeErrorsUncorrected",
        "criticalWarning",
        "availableSparePercent",
        "dataUnitsRead",
        "dataUnitsWritten",
        "unsafeShutdowns",
        "ataAttributes",
        "nvmeHealthLog",
        "wmiCounters",
        "source",
        "provenance",
        "unsupportedReason",
    ] {
        assert!(obj.contains_key(key), "missing wire key {key}: {obj:?}");
    }
    assert_eq!(obj["healthStatus"], serde_json::json!("unknown"));
    assert_eq!(obj["source"], serde_json::json!("composite"));
    assert_eq!(obj["unsupportedReason"], serde_json::json!("test reason"));
    // No snake_case leaks on the wire.
    assert!(!obj.contains_key("device_id"));

    // A populated NVMe shape round-trips through the SmartDataDto alias
    // with sensors and counters spelled exactly as the TS types expect.
    let attr = diskwizard_core::smart::AtaAttribute {
        id: 194,
        flags: 0x22,
        current: Some(65),
        worst: Some(45),
        threshold: None,
        raw: 33,
        raw_bytes: [33, 0, 0, 0, 0, 0],
        name: Some("Temperature".into()),
    };
    let mut populated = sd.clone();
    populated.temperature_c = Some(33);
    populated.ata_attributes = Some(vec![attr]);
    let json = serde_json::to_value(&populated).unwrap();
    let attr0 = &json["ataAttributes"][0];
    assert_eq!(attr0["id"], serde_json::json!(194));
    assert_eq!(attr0["current"], serde_json::json!(65));
    assert_eq!(attr0["worst"], serde_json::json!(45));
    assert_eq!(attr0["threshold"], serde_json::json!(null));
    assert_eq!(attr0["raw"], serde_json::json!(33));
    assert_eq!(attr0["rawBytes"], serde_json::json!([33, 0, 0, 0, 0, 0]));
    assert_eq!(attr0["name"], serde_json::json!("Temperature"));

    // HealthDeviceDto nests { device, smart } camelCase.
    let state =
        AppState::new(std::env::temp_dir().join(format!("dw-ipc-smart-{}", std::process::id())));
    let devices = state.list_devices().unwrap();
    let hd = diskwizard_ipc::HealthDeviceDto {
        device: devices.into_iter().next().unwrap_or_else(|| Device {
            id: "none".into(),
            kind: "internal".into(),
            model: "m".into(),
            label: "l".into(),
            serial: String::new(),
            capacity: Capacity {
                total_bytes: 1,
                used_bytes: 0,
                free_bytes: 1,
            },
            status: "ok".into(),
            volumes: vec![],
            can_scan_whole_disk: true,
        }),
        smart: sd,
    };
    let json = serde_json::to_value(&hd).unwrap();
    assert!(json["device"].is_object());
    assert!(json["smart"].is_object());
    assert!(json["smart"]["deviceId"].is_string());
}

#[test]
fn list_health_devices_is_honest_per_platform_and_reports_unknown_devices() {
    // Platform-truthful honesty contract (CI run 46832947573 lesson: the
    // Windows runner's real disks came back Healthy via WMI — real data,
    // correct):
    // - Image devices (registered file paths) have NO SMART surface on
    //   any platform: all-None, status Unknown, honest reason.
    // - Real physical disks (Windows runners only): whatever the real
    //   providers produced — status present, telemetry possibly
    //   populated; never asserted to be Unknown.
    // - On Linux there are no physical-disk rows at all.
    let dir = std::env::temp_dir().join(format!("dw-ipc-hlth-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let (img, _m) = diskwizard_testkit::seed::write_seed(&dir).unwrap();
    let state = Arc::new(AppState::new(dir.join("sessions")));
    state.register_image(&img).unwrap();

    let out = diskwizard_ipc::list_health_devices(&state).unwrap();
    assert!(!out.is_empty(), "registered devices must appear");
    for hd in &out {
        if hd.device.id.starts_with("image:") {
            // The image device: no SMART data by construction.
            let s = &hd.smart;
            assert_eq!(
                s.health_status,
                Some(diskwizard_core::smart::HealthStatus::Unknown)
            );
            assert!(s.temperature_c.is_none());
            assert!(s.power_on_hours.is_none());
            assert!(s.unsupported_reason.is_some());
        } else if cfg!(windows) {
            // A real disk: the row EXISTS and carries a real status —
            // Healthy/Warning/Critical from real providers (never
            // fabricated), or Unknown with a reason when the transport
            // has no SMART surface (SD card).
            let s = &hd.smart;
            assert!(
                s.health_status.is_some(),
                "real disk rows always carry a health_status (possibly Unknown)"
            );
            if s.health_status == Some(diskwizard_core::smart::HealthStatus::Unknown) {
                assert!(
                    s.unsupported_reason.is_some(),
                    "Unknown status on a real disk must carry its reason"
                );
            }
        }
    }

    // Unknown device id -> typed device-gone.
    let err = diskwizard_ipc::get_smart_data(&state, "nope").unwrap_err();
    assert_eq!(err.code, "device-gone");
}

#[test]
fn repair_dry_run_is_reference_derived_on_healthy_and_damaged_volumes() {
    use diskwizard_ipc::dry_run_repair;

    // A healthy seeded volume: no findings from the strict validator, the
    // 6-step check, the CheckMFT assessment, or the $Bitmap-derived backup
    // probe.
    let (state, img, _manifest) = setup("repair-healthy");
    let target = state.register_image(&img).unwrap();
    let report = dry_run_repair(&state, &target).unwrap();
    assert!(
        report.findings.is_empty(),
        "healthy volume must produce no findings: {:?}",
        report.findings
    );
    assert!(!report.can_apply, "the write path stays deferred");

    // A damaged boot sector (spc not a power of two — the strict
    // validator's class, FUN_1800637c0 :68186-68190): the boot finding.
    let (state2, img2, _m2) = setup("repair-damaged");
    let mut bytes = std::fs::read(&img2).unwrap();
    // The seed image is MBR-wrapped: the NTFS boot sector sits at the
    // partition start (LBA 1), not at byte 0.
    bytes[512 + 0x0D] = 3; // sectors-per-cluster: not a power of two
    let dir = std::env::temp_dir().join(format!("dw-ipc-{}-repair-damaged2", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let img2 = dir.join("damaged.raw");
    std::fs::write(&img2, &bytes).unwrap();
    let target2 = state2.register_image(&img2).unwrap();
    let report2 = dry_run_repair(&state2, &target2).unwrap();
    assert!(
        report2
            .findings
            .iter()
            .any(|f| f.kind == "boot-sector-mismatch"),
        "the strict validator's spc class must surface: {:?}",
        report2.findings
    );
}

/// T9-2: folder-scoped scans are real — the scope is validated against the
/// volume's actual MFT directory tree (scan-scope-invalid on unknown folder),
/// and a valid scope narrows the result stream to entries at/under it.
/// Fixture: the recycle seed's real directory chain — the volume's `$RECYCLE.BIN`
/// holding the `S-1-5-21-100-200-300-1000` SID subfolder (build_with_recycle_bin).
#[test]
fn path_scope_validates_against_real_tree_and_narrows_results() {
    let dir = std::env::temp_dir().join(format!("dw-ipc-{}-scope", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    // The recycle seed: top-level files + $RECYCLE.BIN/S-…/ directory chain.
    let specs = vec![
        diskwizard_testkit::SeedFile::new("readme.txt", 24, true),
        diskwizard_testkit::SeedFile::new("photo.jpg", 2500, false),
    ];
    let seeded = diskwizard_testkit::build_with_recycle_bin(&specs);
    let image = diskwizard_testkit::seed::wrap_mbr(seeded.image);
    let img = dir.join("recycle.raw");
    std::fs::write(&img, &image).unwrap();

    let state = Arc::new(AppState::new(dir.join("sessions")));
    let target = state.register_image(&img).unwrap();

    // 1) Unknown folder → the typed scan-scope-invalid error (validated
    //    against the real tree — never a silent full-volume fallback).
    let err = state
        .start_scan(
            ScanParams {
                target_id: target.clone(),
                path_scope: Some("No/Such/Directory".into()),
            },
            None,
        )
        .unwrap_err();
    assert_eq!(err.code, "scan-scope-invalid", "{err:?}");
    assert_eq!(err.reason_key.as_deref(), Some("errors.scanScopeInvalid"));

    // 2) Windows-lettered scope (C:\$RECYCLE.BIN) is normalized and valid.
    let scan_id = state
        .start_scan(
            ScanParams {
                target_id: target.clone(),
                path_scope: Some("C:\\$RECYCLE.BIN".into()),
            },
            None,
        )
        .unwrap();
    let s = wait_scan_done(&state, &scan_id);
    assert_eq!(s.status, "completed", "scoped scan must complete: {s:?}");
    // Scoped: only entries under $RECYCLE.BIN (the $R twin + desktop.ini),
    // not the top-level readme/photo.
    let filter = ResultsFilter::default();
    let page = results::query_results(
        &state.get_scan_job(&scan_id).unwrap(),
        &filter,
        &SortSpec {
            field: "name".into(),
            direction: "asc".into(),
        },
        &PageSpec {
            offset: 0,
            limit: 10_000,
        },
    )
    .unwrap();
    // The scope's tree: $RECYCLE.BIN itself, the SID subfolder, and the
    // $R twin (renamed to its original name by the recycle flow).
    // desktop.ini is a junk file the listing filter drops. The consumed
    // $I twin is removed by the recycle flow.
    assert_eq!(page.total, 3, "scoped results: {page:?}");
    for n in &page.nodes {
        assert!(
            n.path.as_deref().unwrap_or("").starts_with("$RECYCLE.BIN"),
            "every scoped entry must live under the scope: {:?}",
            n.path
        );
    }

    // 3) Unscoped control: the full volume (top-level files included).
    let full_id = state
        .start_scan(
            ScanParams {
                target_id: target,
                path_scope: None,
            },
            None,
        )
        .unwrap();
    wait_scan_done(&state, &full_id);
    let full_page = results::query_results(
        &state.get_scan_job(&full_id).unwrap(),
        &filter,
        &SortSpec {
            field: "name".into(),
            direction: "asc".into(),
        },
        &PageSpec {
            offset: 0,
            limit: 10_000,
        },
    )
    .unwrap();
    assert!(
        full_page.total > page.total,
        "unscoped scan must see more than the scoped one: {} vs {}",
        full_page.total,
        page.total
    );
    assert!(
        full_page.nodes.iter().any(|n| n.name == "readme.txt"),
        "unscoped scan must see top-level files: {:?}",
        full_page
            .nodes
            .iter()
            .map(|n| n.name.clone())
            .collect::<Vec<_>>()
    );
}

/// T9-2: the folder picker's directory listing is real — children read
/// from the MFT directory tree (the recycle seed's root listing contains
/// $RECYCLE.BIN; the SID subfolder lists under it; unknown paths reject
/// with the typed scan-scope-invalid).
#[test]
fn list_volume_directories_reads_real_tree() {
    let dir = std::env::temp_dir().join(format!("dw-ipc-{}-dirlist", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    let specs = vec![diskwizard_testkit::SeedFile::new("readme.txt", 24, true)];
    let seeded = diskwizard_testkit::build_with_recycle_bin(&specs);
    let image = diskwizard_testkit::seed::wrap_mbr(seeded.image);
    let img = dir.join("recycle.raw");
    std::fs::write(&img, &image).unwrap();

    let state = Arc::new(AppState::new(dir.join("sessions")));
    let target = state.register_image(&img).unwrap();

    // Root listing: $RECYCLE.BIN is there (System Volume Information too —
    // a browser shows the real tree; junk filtering belongs to results).
    let root = state.list_volume_directories(&target, "").unwrap();
    assert!(
        root.iter().any(|n| n.eq_ignore_ascii_case("$RECYCLE.BIN")),
        "root listing must contain $RECYCLE.BIN: {root:?}"
    );

    // Children of $RECYCLE.BIN: the SID subfolder.
    let sid = state
        .list_volume_directories(&target, "$RECYCLE.BIN")
        .unwrap();
    assert_eq!(sid.len(), 1, "SID folder only: {sid:?}");
    assert!(sid[0].starts_with("S-1-5-"), "SID name: {sid:?}");

    // Children of the SID folder: none (files only — the $R/$I twins are
    // files, not directories).
    let leaf = state
        .list_volume_directories(&target, &format!("$RECYCLE.BIN/{}", sid[0]))
        .unwrap();
    assert!(
        leaf.is_empty(),
        "SID folder has no subdirectories: {leaf:?}"
    );

    // Unknown parent: the typed scan-scope-invalid error.
    let err = state
        .list_volume_directories(&target, "No/Such")
        .unwrap_err();
    assert_eq!(err.code, "scan-scope-invalid", "{err:?}");
}

// ---- T12/T10 wiring regressions (wiring session) -----------------------------

/// RecoveryProgressEvent now carries real fields: the current file from the
/// engine's phases, verifying observed, failure/skip counters, ETA — the
/// DTO previously promised them as None/0 placeholders.
#[test]
fn recovery_progress_events_carry_real_fields() {
    let (state, img, _m) = setup("recovery-progress");
    let scan_id = scan_seed(&state, &img);
    let job = state.get_scan_job(&scan_id).unwrap();
    let all = results::query_results(
        &job,
        &Default::default(),
        &SortSpec {
            field: "name".into(),
            direction: "asc".into(),
        },
        &PageSpec {
            offset: 0,
            limit: 200,
        },
    )
    .unwrap();
    let ids: Vec<String> = all
        .nodes
        .iter()
        .filter(|n| n.kind == "file")
        .map(|n| n.id.clone())
        .collect();
    assert!(ids.len() >= 8, "seeded files: {}", ids.len());
    let sink = Arc::new(RecordingRecoverySink::default());
    let dest = state
        .sessions_dir
        .parent()
        .unwrap()
        .join("recover-out")
        .display()
        .to_string();
    let job_id = results::start_recovery(
        &state,
        &scan_id,
        RecoverySelection::Nodes {
            node_ids: ids.clone(),
        },
        dest,
        RecoveryOptions::default(),
        Some(sink.clone()),
    )
    .unwrap();
    wait_report(&state, &job_id);

    let events = sink.0.lock().unwrap().clone();
    assert!(events.len() >= 2, "events: {}", events.len());
    assert!(
        events.iter().any(|e| e.current_file.is_some()),
        "the current file must be reported: {events:?}"
    );
    assert!(
        events.iter().any(|e| e.verifying),
        "the verify phase must be reported (per-file events): {events:?}"
    );
    assert!(
        events.iter().any(|e| e.current_file_progress > 0.0),
        "in-file byte progress must be reported: {events:?}"
    );
    let last = events.last().unwrap();
    assert_eq!(last.status, "completed");
    assert_eq!(last.total_count, ids.len() as u64);
    assert_eq!(last.failed_count, 0);
    assert_eq!(last.skipped_count, 0);
    assert!(
        last.eta_seconds.is_some(),
        "a finished job reports a (zero) ETA, not a placeholder: {last:?}"
    );
}

/// unsubscribe_recovery_progress (the previously missing unsubscribe half):
/// a dropped subscription receives nothing from later broadcasts.
#[test]
fn unsubscribed_recovery_sink_receives_nothing() {
    let (state, img, _m) = setup("recovery-unsub");
    let scan_id = scan_seed(&state, &img);
    let job = state.get_scan_job(&scan_id).unwrap();
    let all = results::query_results(
        &job,
        &Default::default(),
        &SortSpec {
            field: "name".into(),
            direction: "asc".into(),
        },
        &PageSpec {
            offset: 0,
            limit: 200,
        },
    )
    .unwrap();
    let ids: Vec<String> = all
        .nodes
        .iter()
        .filter(|n| n.kind == "file")
        .take(2)
        .map(|n| n.id.clone())
        .collect();
    let dest = state
        .sessions_dir
        .parent()
        .unwrap()
        .join("recover-out")
        .display()
        .to_string();
    let job_id = results::start_recovery(
        &state,
        &scan_id,
        RecoverySelection::Nodes { node_ids: ids },
        dest,
        RecoveryOptions::default(),
        None,
    )
    .unwrap();
    let handle = state.get_recovery_job(&job_id).unwrap();
    let sink = Arc::new(RecordingRecoverySink::default());
    handle.add_sink(sink.clone());
    state.unsubscribe_recovery(&job_id).unwrap();
    // A later broadcast (exactly what the worker would send) must not reach
    // the dropped subscription.
    handle.broadcast(&handle.snapshot_event("running"));
    assert!(
        sink.0.lock().unwrap().is_empty(),
        "a dropped subscription receives nothing"
    );
    wait_report(&state, &job_id);
}

/// get_results_stats: exact count + bytes over the real node index, both
/// selection modes, matching start_recovery's selection semantics.
#[test]
fn results_stats_counts_selection_exactly() {
    let (state, img, _m) = setup("stats");
    let scan_id = scan_seed(&state, &img);
    let job = state.get_scan_job(&scan_id).unwrap();
    let all = results::query_results(
        &job,
        &Default::default(),
        &SortSpec {
            field: "name".into(),
            direction: "asc".into(),
        },
        &PageSpec {
            offset: 0,
            limit: 200,
        },
    )
    .unwrap();
    let files: Vec<&ResultNode> = all.nodes.iter().filter(|n| n.kind == "file").collect();
    let ids: Vec<String> = files.iter().map(|n| n.id.clone()).collect();
    let expected_bytes: u64 = files.iter().map(|n| n.size_bytes).sum();
    assert!(ids.len() >= 8);

    // Nodes mode: exactly the listed files.
    let s = state
        .get_results_stats(
            &scan_id,
            RecoverySelection::Nodes {
                node_ids: ids.clone(),
            },
        )
        .unwrap();
    assert_eq!(s.count, ids.len() as u64);
    assert_eq!(s.total_bytes, expected_bytes);

    // All mode: the full file set (dirs are not recoverable bytes).
    let s2 = state
        .get_results_stats(
            &scan_id,
            RecoverySelection::All {
                filter: Box::new(ResultsFilter::default()),
                exclude_ids: Vec::new(),
            },
        )
        .unwrap();
    assert_eq!(s2.count, files.len() as u64);
    assert_eq!(s2.total_bytes, expected_bytes);

    // Exclusions are honored by the stats (the recover-all semantics fix).
    let exclude: Vec<String> = files.iter().take(2).map(|n| n.id.clone()).collect();
    let s4 = state
        .get_results_stats(
            &scan_id,
            RecoverySelection::All {
                filter: Box::new(ResultsFilter::default()),
                exclude_ids: exclude.clone(),
            },
        )
        .unwrap();
    assert_eq!(s4.count, (files.len() - 2) as u64, "excluded ids drop out");
    let excluded_bytes: u64 = files.iter().take(2).map(|n| n.size_bytes).sum();
    assert_eq!(s4.total_bytes, expected_bytes - excluded_bytes);

    // All mode with a filter: matches the same filter's query page.
    let f = ResultsFilter {
        origins: Some(vec!["deleted".to_string()]),
        ..Default::default()
    };
    let deleted = results::query_results(
        &job,
        &f,
        &SortSpec {
            field: "name".into(),
            direction: "asc".into(),
        },
        &PageSpec {
            offset: 0,
            limit: 200,
        },
    )
    .unwrap();
    let deleted_files = deleted.nodes.iter().filter(|n| n.kind == "file").count() as u64;
    let deleted_bytes: u64 = deleted
        .nodes
        .iter()
        .filter(|n| n.kind == "file")
        .map(|n| n.size_bytes)
        .sum();
    let s3 = state
        .get_results_stats(
            &scan_id,
            RecoverySelection::All {
                filter: Box::new(f),
                exclude_ids: Vec::new(),
            },
        )
        .unwrap();
    assert_eq!(s3.count, deleted_files);
    assert_eq!(s3.total_bytes, deleted_bytes);
    assert!(s3.count > 0, "the seed carries deleted files");
}

/// get_recovery_state now reports the options the job actually runs with
/// (the UI previously fell back to its own DEFAULT_RECOVERY_OPTIONS).
#[test]
fn get_recovery_state_reports_the_real_options() {
    let (state, img, _m) = setup("recovery-options");
    let scan_id = scan_seed(&state, &img);
    let job = state.get_scan_job(&scan_id).unwrap();
    let all = results::query_results(
        &job,
        &Default::default(),
        &SortSpec {
            field: "name".into(),
            direction: "asc".into(),
        },
        &PageSpec {
            offset: 0,
            limit: 200,
        },
    )
    .unwrap();
    let ids: Vec<String> = all
        .nodes
        .iter()
        .filter(|n| n.kind == "file")
        .take(1)
        .map(|n| n.id.clone())
        .collect();
    let dest = state
        .sessions_dir
        .parent()
        .unwrap()
        .join("recover-out")
        .display()
        .to_string();
    let opts = RecoveryOptions {
        collision: Some("skip".to_string()),
        rebuild_folders: Some(false),
        keep_empty_folders: None,
        file_repair: None,
        verify_on_write: None,
    };
    let job_id = results::start_recovery(
        &state,
        &scan_id,
        RecoverySelection::Nodes { node_ids: ids },
        dest,
        opts,
        None,
    )
    .unwrap();
    let info = state.get_recovery_job(&job_id).unwrap().snapshot_job();
    assert_eq!(info.options.collision, Some("skip".to_string()));
    assert_eq!(info.options.rebuild_folders, Some(false));
    wait_report(&state, &job_id);
}

/// The node-id contract, pinned (docs/IPC-CONTRACT.md): scan node ids are
/// `mft-<record>`, type-tree roots `cat:<label>`, device ids
/// `disk-<n>:volume-<n>` on Windows / `image:<path>` for registered images.
/// The UI treats ids as opaque; the bridge owns these formats.
#[test]
fn node_id_formats_are_the_documented_contract() {
    let (state, img, _m) = setup("node-ids");
    let target = state.register_image(&img).unwrap();
    assert!(target.starts_with("image:"));
    let scan_id = scan_seed(&state, &img);
    let job = state.get_scan_job(&scan_id).unwrap();
    let all = results::query_results(
        &job,
        &Default::default(),
        &SortSpec {
            field: "name".into(),
            direction: "asc".into(),
        },
        &PageSpec {
            offset: 0,
            limit: 200,
        },
    )
    .unwrap();
    assert!(all.nodes.iter().all(|n| n
        .id
        .strip_prefix("mft-")
        .is_some_and(|r| r.parse::<u64>().is_ok())));
    let type_root = results::get_result_tree(&job, None, "type").unwrap();
    assert!(type_root.nodes.iter().any(|n| n.id.starts_with("cat:")));
}

/// The scan HUD's currentPath is a resolved real path (parents are streamed
/// before children in MFT order) — previously it was always the bare node
/// NAME. The recycle subtree proves multi-segment resolution.
#[test]
fn scan_current_path_is_a_resolved_real_path() {
    let (state, img, _m) = setup("current-path");
    let sink = Arc::new(RecordingScanSink::default());
    let target = state.register_image(&img).unwrap();
    let scan_id = state
        .start_scan(
            ScanParams {
                target_id: target,
                path_scope: None,
            },
            Some(sink.clone()),
        )
        .unwrap();
    let s = wait_scan_done(&state, &scan_id);
    assert_eq!(s.status, "completed");
    let events = sink.0.lock().unwrap().clone();
    let sample: Vec<String> = events
        .iter()
        .filter_map(|e| e.current_path.clone())
        .take(8)
        .collect();
    assert!(
        events.iter().any(|e| e
            .current_path
            .as_deref()
            .is_some_and(|p| p.contains('/') && !p.starts_with('/'))),
        "at least one resolved multi-segment path (recycle subtree): {sample:?}"
    );
}

/// T11: engine-side smart selection covers the FULL filtered set — the best
/// file per name (deleted beats existing; then confidence), independent of
/// pagination/loading.
#[test]
fn smart_selection_ranks_full_filtered_set() {
    let (state, img, _m) = setup("t11-smart");
    let scan_id = scan_seed(&state, &img);
    let job = state.get_scan_job(&scan_id).unwrap();

    // The seed carries 'readme.txt' (live) and 'deleted_note.txt' +
    // 'deleted_doc.docx' (deleted): smart selection must pick every file
    // name once — files win their name class; the count equals the distinct
    // file names in the results stream.
    let picked = results::smart_selection(&job, &ResultsFilter::default()).unwrap();
    assert!(!picked.is_empty(), "{picked:?}");

    // Cross-check against the full DTO stream: distinct file names.
    let dtos = job.dtos.lock().unwrap().clone();
    let names: std::collections::BTreeSet<String> = dtos
        .iter()
        .filter(|n| n.kind == "file")
        .map(|n| n.name.to_lowercase())
        .collect();
    assert_eq!(
        picked.len(),
        names.len(),
        "smart selection picks exactly one winner per file name: {picked:?} vs {names:?}"
    );
    // Every picked id must exist in the DTO index (the UI will recover by it).
    let ids: std::collections::BTreeSet<String> = dtos.into_iter().map(|n| n.id).collect();
    for id in &picked {
        assert!(
            ids.contains(id),
            "picked id {id} must exist in the node index"
        );
    }

    // A name with BOTH a live and deleted twin must resolve to the DELETED
    // one (non-existing beats existing). The recycle seed provides it via
    // a dedicated image.
    let dir = std::env::temp_dir().join(format!("dw-t11-recycle-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let specs = vec![
        diskwizard_testkit::SeedFile::new("twin.txt", 100, false),
        diskwizard_testkit::SeedFile::new("twin.txt", 200, false).deleted(),
    ];
    let seeded = diskwizard_testkit::build(&specs);
    let image = diskwizard_testkit::seed::wrap_mbr(seeded.image);
    let img2 = dir.join("twin.raw");
    std::fs::write(&img2, &image).unwrap();
    let target = state.register_image(&img2).unwrap();
    let scan2 = state
        .start_scan(
            ScanParams {
                target_id: target,
                path_scope: None,
            },
            None,
        )
        .unwrap();
    let s2 = wait_scan_done(&state, &scan2);
    assert_eq!(s2.status, "completed", "{s2:?}");
    let job2 = state.get_scan_job(&scan2).unwrap();
    let picked2 = results::smart_selection(&job2, &ResultsFilter::default()).unwrap();
    assert_eq!(
        picked2.len(),
        1,
        "one winner for the shared name: {picked2:?}"
    );
    // The winner must be the DELETED twin (deleted record number > live one
    // in the fixture order: live first, deleted second).
    let dtos2 = job2.dtos.lock().unwrap().clone();
    let winner = dtos2.iter().find(|n| n.id == picked2[0]).unwrap();
    assert_eq!(
        winner.origin, "deleted",
        "deleted twin must win: {winner:?}"
    );
}
