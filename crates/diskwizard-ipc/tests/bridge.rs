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
        full_page.nodes.iter().map(|n| n.name.clone()).collect::<Vec<_>>()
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
    let sid = state.list_volume_directories(&target, "$RECYCLE.BIN").unwrap();
    assert_eq!(sid.len(), 1, "SID folder only: {sid:?}");
    assert!(sid[0].starts_with("S-1-5-"), "SID name: {sid:?}");

    // Children of the SID folder: none (files only — the $R/$I twins are
    // files, not directories).
    let leaf = state
        .list_volume_directories(&target, &format!("$RECYCLE.BIN/{}", sid[0]))
        .unwrap();
    assert!(leaf.is_empty(), "SID folder has no subdirectories: {leaf:?}");

    // Unknown parent: the typed scan-scope-invalid error.
    let err = state.list_volume_directories(&target, "No/Such").unwrap_err();
    assert_eq!(err.code, "scan-scope-invalid", "{err:?}");
}
