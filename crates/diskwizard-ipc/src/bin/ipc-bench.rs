//! ipc-bench — the DiskWizard IPC-path benchmark runner (T9).
//!
//! Drives the REAL IPC surface the UI uses: `AppState` (the same state
//! machine behind every src-tauri command, crates/diskwizard-ipc/src/state.rs)
//! with a timed `ScanProgressSink` recording every streamed event. Captures:
//! latency to first event, latency to complete, event cadence distribution,
//! session save/load timings + resume correctness, and cancellation
//! responsiveness with partial-results preservation.
//!
//! Boundary documented in worklog/BENCHMARK-PLAN.md §0.3: this exercises the
//! library-level IPC state machine, not the Tauri webview transport (that is
//! covered by the e2e UI tests). All numbers are real measurements.
//!
//! usage: ipc-bench --device <\\?\path-to.vhd> --out <ipc-results.json>

use diskwizard_ipc::dto::ScanParams;
use diskwizard_ipc::state::AppState;
use diskwizard_ipc::{ScanProgressEvent, ScanProgressSink};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

struct TimedScanSink {
    start: Instant,
    events: Mutex<Vec<(f64, ScanProgressEvent)>>,
    first_seen: AtomicBool,
}

impl ScanProgressSink for TimedScanSink {
    fn send(&self, event: &ScanProgressEvent) {
        let ms = self.start.elapsed().as_secs_f64() * 1000.0;
        self.first_seen.store(true, Ordering::SeqCst);
        self.events
            .lock()
            .map(|mut v| v.push((ms, event.clone())))
            .ok();
    }
}

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
struct IpcBenchReport {
    tool: String,
    device: String,
    started_at_unix_ms: u128,
    scan: ScanBlock,
    events: EventBlock,
    session: SessionBlock,
    cancel: CancelBlock,
    notes: Vec<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
struct ScanBlock {
    scan_id: String,
    status: String,
    /// engine-reported counters (raw; the METRICS.md ban list still applies:
    /// bytes_scanned is the synthetic records*1024 estimate, not a measurement)
    files_found: u64,
    errors: u64,
    bytes_scanned_estimate: u64,
    failure_message: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
struct EventBlock {
    count: usize,
    first_event_ms: Option<f64>,
    complete_ms: f64,
    events_per_second: f64,
    inter_event_ms_median: Option<f64>,
    inter_event_ms_p95: Option<f64>,
    inter_event_ms_max: Option<f64>,
}

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
struct SessionBlock {
    save_ms: f64,
    load_ms: f64,
    session_path: String,
    loaded_scan_id: String,
    loaded_files_found: u64,
    resume_correct: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
struct CancelBlock {
    requested_after_ms: f64,
    stop_ms: Option<f64>,
    files_found_at_cancel: u64,
    status: String,
    partial_results_preserved: bool,
}

fn percentile(sorted: &[f64], p: f64) -> Option<f64> {
    if sorted.is_empty() {
        return None;
    }
    let idx = (((sorted.len() - 1) as f64) * p).round() as usize;
    Some(sorted[idx.min(sorted.len() - 1)])
}

fn wait_terminal(
    state: &AppState,
    scan_id: &str,
    sink_first: &AtomicBool,
) -> (String, u64, Option<String>, f64) {
    let t0 = Instant::now();
    loop {
        if let Ok(s) = state.get_scan_state(scan_id) {
            let st = s.status.clone();
            let files = s.progress.files_found;
            let fail = s
                .failure
                .as_ref()
                .map(|f| format!("{}: {}", f.code, f.message.clone().unwrap_or_default()));
            if st != "running" && st != "queued" && st != "paused"
                || sink_first.load(Ordering::SeqCst) && st == "completed"
            {
                if st == "running" {
                    continue;
                }
                return (st, files, fail, t0.elapsed().as_secs_f64() * 1000.0);
            }
            if st == "failed" || st == "cancelled" || st == "canceled" || st == "completed" {
                return (st, files, fail, t0.elapsed().as_secs_f64() * 1000.0);
            }
        } else {
            // job gone from registry — treat as terminal
            return (
                "gone".into(),
                0,
                Some("scan job vanished".into()),
                t0.elapsed().as_secs_f64() * 1000.0,
            );
        }
        std::thread::sleep(Duration::from_millis(5));
        if t0.elapsed() > Duration::from_secs(600) {
            return (
                "timeout".into(),
                0,
                Some("bench: scan > 600 s".into()),
                t0.elapsed().as_secs_f64() * 1000.0,
            );
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let dev = arg(&args, "--device").expect("usage: ipc-bench --device <path> --out <json>");
    let out = arg(&args, "--out").unwrap_or_else(|| "ipc-results.json".into());
    let notes = vec![
        "IPC-path bench drives crates/diskwizard-ipc AppState (the state machine behind src-tauri commands) — webview transport is covered by e2e UI tests".to_string(),
        "bytes_scanned_estimate is the engine's synthetic records*1024 estimate (METRICS.md ban list) — recorded raw, never used as throughput".to_string(),
    ];

    let sessions_dir = std::env::temp_dir().join("ipc-bench-sessions");
    let state = Arc::new(AppState::new(sessions_dir));

    // ---- main scan with a timed event sink --------------------------------
    let device_id = state
        .register_image(Path::new(&dev))
        .unwrap_or_else(|e| panic!("register_image({dev}) failed: {}", e.message));
    let sink = Arc::new(TimedScanSink {
        start: Instant::now(),
        events: Mutex::new(Vec::new()),
        first_seen: AtomicBool::new(false),
    });
    let scan_start = Instant::now();
    let scan_id = state
        .start_scan(
            ScanParams {
                target_id: device_id.clone(),
                path_scope: None,
            },
            Some(sink.clone() as Arc<dyn ScanProgressSink>),
        )
        .unwrap_or_else(|e| panic!("start_scan failed: {}", e.message));
    let (status, files_found, failure, _ms) = wait_terminal(&state, &scan_id, &sink.first_seen);
    let complete_ms = scan_start.elapsed().as_secs_f64() * 1000.0;

    let (count, first_ms, mut gaps) = {
        let ev = sink.events.lock().map(|v| v.clone()).unwrap_or_default();
        let first = ev.first().map(|(ms, _)| *ms);
        let mut g: Vec<f64> = Vec::new();
        for i in 1..ev.len() {
            g.push(ev[i].0 - ev[i - 1].0);
        }
        (ev.len(), first, g)
    };
    let scan_block = {
        let s = state.get_scan_state(&scan_id).ok();
        ScanBlock {
            scan_id: scan_id.clone(),
            status: status.clone(),
            files_found,
            errors: s.as_ref().map(|x| x.progress.errors).unwrap_or(0),
            bytes_scanned_estimate: s.as_ref().map(|x| x.progress.bytes_scanned).unwrap_or(0),
            failure_message: failure,
        }
    };
    gaps.sort_by(|a, b| a.partial_cmp(b).unwrap());

    // ---- session save / load / resume correctness --------------------------
    let session_path: PathBuf =
        std::env::temp_dir().join(format!("ipc-bench-{}.rsf", std::process::id()));
    let t = Instant::now();
    let meta = state
        .save_session(&scan_id, Some(session_path.to_string_lossy().into_owned()))
        .unwrap_or_else(|e| panic!("save_session failed: {}", e.message));
    let save_ms = t.elapsed().as_secs_f64() * 1000.0;
    let t = Instant::now();
    let loaded = state
        .load_session(session_path.to_string_lossy().as_ref())
        .unwrap_or_else(|e| panic!("load_session failed: {}", e.message));
    let load_ms = t.elapsed().as_secs_f64() * 1000.0;
    let loaded_state = state.get_scan_state(&loaded).ok();
    let loaded_files = loaded_state
        .as_ref()
        .map(|s| s.progress.files_found)
        .unwrap_or(0);
    let session_block = SessionBlock {
        save_ms,
        load_ms,
        session_path: meta.file_name.clone(),
        loaded_scan_id: loaded.clone(),
        loaded_files_found: loaded_files,
        resume_correct: loaded_files == files_found,
    };

    // ---- cancellation responsiveness ---------------------------------------
    let sink2 = Arc::new(TimedScanSink {
        start: Instant::now(),
        events: Mutex::new(Vec::new()),
        first_seen: AtomicBool::new(false),
    });
    let cancel_scan = state
        .start_scan(
            ScanParams {
                target_id: device_id,
                path_scope: None,
            },
            Some(sink2 as Arc<dyn ScanProgressSink>),
        )
        .expect("second scan (cancel test) failed to start");
    std::thread::sleep(Duration::from_millis(30));
    let requested_at = Instant::now();
    let _ = state.cancel_scan(&cancel_scan);
    let mut stop_ms = None;
    let mut files_at_cancel = 0u64;
    let mut cancel_status = "unknown".into();
    for _ in 0..2000 {
        if let Ok(s) = state.get_scan_state(&cancel_scan) {
            files_at_cancel = s.progress.files_found;
            cancel_status = s.status.clone();
            if s.status != "running" && s.status != "queued" && s.status != "paused" {
                stop_ms = Some(requested_at.elapsed().as_secs_f64() * 1000.0);
                break;
            }
        }
        std::thread::sleep(Duration::from_millis(5));
        if requested_at.elapsed() > Duration::from_secs(30) {
            break;
        }
    }
    let cancel_block = CancelBlock {
        requested_after_ms: 30.0,
        stop_ms,
        files_found_at_cancel: files_at_cancel,
        status: cancel_status,
        partial_results_preserved: files_at_cancel > 0,
    };

    // ---- report -------------------------------------------------------------
    let report = IpcBenchReport {
        tool: "diskwizard-ipc".into(),
        device: dev.clone(),
        started_at_unix_ms: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0),
        scan: scan_block,
        events: EventBlock {
            count,
            first_event_ms: first_ms,
            complete_ms,
            events_per_second: if complete_ms > 0.0 {
                count as f64 / (complete_ms / 1000.0)
            } else {
                0.0
            },
            inter_event_ms_median: percentile(&gaps, 0.5),
            inter_event_ms_p95: percentile(&gaps, 0.95),
            inter_event_ms_max: gaps.last().copied(),
        },
        session: session_block,
        cancel: cancel_block,
        notes,
    };
    let json = serde_json::to_string_pretty(&report).expect("serialize report");
    std::fs::write(&out, json).unwrap_or_else(|e| panic!("write {out}: {e}"));
    println!("ipc-bench: {} events, complete {complete_ms:.0} ms, save {:.0} ms, load {:.0} ms, resume_correct={}",
        count, report.session.save_ms, report.session.load_ms, report.session.resume_correct);
}

fn arg(args: &[String], name: &str) -> Option<String> {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1))
        .cloned()
}
