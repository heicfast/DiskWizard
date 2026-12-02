//! The connector-contract surface as thin `#[tauri::command]`s — 43 commands
//! (the invoke_handler registry in lib.rs is the source of truth; the
//! progress subscriptions are subscribe/unsubscribe pairs).
//!
//! Every command delegates to diskwizard-ipc (the Tauri-free bridge, fully
//! tested on Linux against seeded images). High-frequency streaming uses
//! `tauri::ipc::Channel<T>` adapted into the ipc crate's sink traits — the
//! Tauri-2-correct primitive for progress streaming, not events, not
//! polling. What the engine cannot truthfully do yet returns a typed
//! `not-implemented` / `health-unavailable` / `preview-unsupported` error —
//! never simulated data.

use diskwizard_ipc::dto::*;
use diskwizard_ipc::results;
use diskwizard_ipc::{
    AppState, BusType, HealthDeviceDto, HealthStatus, IpcError, IpcResult, RecoveryProgressSink,
    ScanProgressSink, SmartData,
};
use std::sync::Arc;
use tauri::ipc::Channel;
use tauri::State;

use crate::AppError;

fn ipr<T>(r: IpcResult<T>) -> Result<T, AppError> {
    r.map_err(AppError::from)
}

// ---- channel sinks -------------------------------------------------------

pub struct ChannelScanSink(pub Channel<ScanProgressEvent>);
impl ScanProgressSink for ChannelScanSink {
    fn send(&self, event: &ScanProgressEvent) {
        // Channel errors surface as dropped events for this subscriber; the
        // command surface (getScanState polling) stays authoritative.
        let _ = self.0.send(event.clone());
    }
}

pub struct ChannelRecoverySink(pub Channel<RecoveryProgressEvent>);
impl RecoveryProgressSink for ChannelRecoverySink {
    fn send(&self, event: &RecoveryProgressEvent) {
        let _ = self.0.send(event.clone());
    }
}

// ---- devices -------------------------------------------------------------

#[tauri::command]
pub fn list_devices(state: State<'_, Arc<AppState>>) -> Result<Vec<Device>, AppError> {
    ipr(state.list_devices())
}

#[tauri::command]
pub fn get_device_info(
    state: State<'_, Arc<AppState>>,
    device_id: String,
) -> Result<Device, AppError> {
    ipr(state.get_device_info(&device_id))
}

#[tauri::command]
pub fn refresh_devices(state: State<'_, Arc<AppState>>) -> Result<Vec<Device>, AppError> {
    ipr(state.refresh_devices().and_then(|_| state.list_devices()))
}

// ---- scan ----------------------------------------------------------------

#[tauri::command]
pub fn start_scan(
    state: State<'_, Arc<AppState>>,
    params: ScanParams,
) -> Result<ScanStarted, AppError> {
    let scan_id = ipr(state.inner().clone().start_scan(params, None))?;
    Ok(ScanStarted { scan_id })
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanStarted {
    pub scan_id: String,
}

#[tauri::command]
pub fn pause_scan(state: State<'_, Arc<AppState>>, scan_id: String) -> Result<(), AppError> {
    ipr(state.pause_scan(&scan_id))
}

#[tauri::command]
pub fn resume_scan(state: State<'_, Arc<AppState>>, scan_id: String) -> Result<(), AppError> {
    ipr(state.resume_scan(&scan_id))
}

#[tauri::command]
pub fn cancel_scan(state: State<'_, Arc<AppState>>, scan_id: String) -> Result<(), AppError> {
    ipr(state.cancel_scan(&scan_id))
}

#[tauri::command]
pub fn get_scan_state(
    state: State<'_, Arc<AppState>>,
    scan_id: String,
) -> Result<ScanState, AppError> {
    ipr(state.get_scan_state(&scan_id))
}

#[tauri::command]
pub fn subscribe_scan_progress(
    state: State<'_, Arc<AppState>>,
    scan_id: String,
    channel: Channel<ScanProgressEvent>,
) -> Result<(), AppError> {
    ipr(state.subscribe_scan(&scan_id, Arc::new(ChannelScanSink(channel))))
}

#[tauri::command]
pub fn unsubscribe_scan_progress(
    state: State<'_, Arc<AppState>>,
    scan_id: String,
) -> Result<(), AppError> {
    ipr(state.unsubscribe_scan(&scan_id))
}

// ---- results -------------------------------------------------------------

#[tauri::command]
pub fn get_result_tree(
    state: State<'_, Arc<AppState>>,
    scan_id: String,
    parent_id: Option<String>,
    mode: String,
) -> Result<TreePage, AppError> {
    let job = ipr(state.get_scan_job(&scan_id))?;
    ipr(results::get_result_tree(&job, parent_id, &mode))
}

#[tauri::command]
pub fn query_results(
    state: State<'_, Arc<AppState>>,
    scan_id: String,
    filter: ResultsFilter,
    sort: SortSpec,
    page: PageSpec,
) -> Result<ResultsPage, AppError> {
    let job = ipr(state.get_scan_job(&scan_id))?;
    ipr(results::query_results(&job, &filter, &sort, &page))
}

#[tauri::command]
pub fn get_node_detail(
    state: State<'_, Arc<AppState>>,
    scan_id: String,
    node_id: String,
) -> Result<NodeDetail, AppError> {
    let job = ipr(state.get_scan_job(&scan_id))?;
    ipr(results::get_node_detail(&job, &node_id))
}

#[tauri::command]
pub fn count_results(
    state: State<'_, Arc<AppState>>,
    scan_id: String,
    filter: ResultsFilter,
) -> Result<u64, AppError> {
    let job = ipr(state.get_scan_job(&scan_id))?;
    ipr(results::count_results(&job, &filter))
}

#[tauri::command]
pub fn smart_selection(
    state: State<'_, Arc<AppState>>,
    scan_id: String,
    filter: ResultsFilter,
) -> Result<Vec<String>, AppError> {
    let job = ipr(state.get_scan_job(&scan_id))?;
    ipr(results::smart_selection(&job, &filter))
}

// ---- preview -------------------------------------------------------------

#[tauri::command]
pub fn request_preview(
    state: State<'_, Arc<AppState>>,
    scan_id: String,
    node_id: String,
) -> Result<PreviewPayload, AppError> {
    let job = ipr(state.get_scan_job(&scan_id))?;
    ipr(results::request_preview(&job, &node_id))
}

#[tauri::command]
pub fn get_thumbnail(
    _state: State<'_, Arc<AppState>>,
    _scan_id: String,
    _node_id: String,
) -> Option<serde_json::Value> {
    // Honest null: there is no thumbnail renderer in the engine yet
    // (docs/ROADMAP.md). Never a fabricated image.
    None
}

// ---- sessions ------------------------------------------------------------

#[tauri::command]
pub fn save_session(
    state: State<'_, Arc<AppState>>,
    scan_id: String,
    path: Option<String>,
) -> Result<SessionMeta, AppError> {
    ipr(state.save_session(&scan_id, path))
}

#[tauri::command]
pub fn list_sessions(state: State<'_, Arc<AppState>>) -> Result<Vec<SessionMeta>, AppError> {
    ipr(state.list_sessions())
}

#[tauri::command]
pub fn load_session(
    state: State<'_, Arc<AppState>>,
    path: String,
) -> Result<SessionLoaded, AppError> {
    let scan_id = ipr(state.inner().clone().load_session(&path))?;
    Ok(SessionLoaded { scan_id })
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionLoaded {
    pub scan_id: String,
}

#[tauri::command]
pub fn get_session_meta(
    state: State<'_, Arc<AppState>>,
    path: String,
) -> Result<SessionMeta, AppError> {
    ipr(state.get_session_meta(&path))
}

// ---- recovery ------------------------------------------------------------

#[tauri::command]
pub fn start_recovery(
    state: State<'_, Arc<AppState>>,
    scan_id: String,
    selection: RecoverySelection,
    destination: String,
    options: RecoveryOptions,
) -> Result<RecoveryStarted, AppError> {
    let job_id = ipr(results::start_recovery(
        state.inner(),
        &scan_id,
        selection,
        destination,
        options,
        None,
    ))?;
    Ok(RecoveryStarted { job_id })
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecoveryStarted {
    pub job_id: String,
}

#[tauri::command]
pub fn cancel_recovery(state: State<'_, Arc<AppState>>, job_id: String) -> Result<(), AppError> {
    let job = ipr(state.get_recovery_job(&job_id))?;
    job.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
    Ok(())
}

#[tauri::command]
pub fn get_recovery_state(
    state: State<'_, Arc<AppState>>,
    job_id: String,
) -> Result<RecoveryJobInfo, AppError> {
    let job = ipr(state.get_recovery_job(&job_id))?;
    Ok(job.snapshot_job())
}

#[tauri::command]
pub fn get_recovery_items(
    state: State<'_, Arc<AppState>>,
    job_id: String,
    offset: u64,
    limit: u64,
) -> Result<Vec<RecoveryItem>, AppError> {
    let job = ipr(state.get_recovery_job(&job_id))?;
    Ok(job.items(offset, limit))
}

#[tauri::command]
pub fn subscribe_recovery_progress(
    state: State<'_, Arc<AppState>>,
    job_id: String,
    channel: Channel<RecoveryProgressEvent>,
) -> Result<(), AppError> {
    let job = ipr(state.get_recovery_job(&job_id))?;
    job.add_sink(Arc::new(ChannelRecoverySink(channel)));
    // Prime the fresh subscriber with the current snapshot.
    let event = job.snapshot_progress();
    job.broadcast(&event);
    Ok(())
}

#[tauri::command]
pub fn unsubscribe_recovery_progress(
    state: State<'_, Arc<AppState>>,
    job_id: String,
) -> Result<(), AppError> {
    // The unsubscribe half of the recovery progress pair — drops the
    // channel sink so a closed page stops holding one.
    ipr(state.unsubscribe_recovery(&job_id))
}

#[tauri::command]
pub fn get_results_stats(
    state: State<'_, Arc<AppState>>,
    scan_id: String,
    selection: RecoverySelection,
) -> Result<ResultsStats, AppError> {
    // Engine-computed selection statistics: exact count + bytes (the
    // neededBytes / selected-bytes source — never a client estimate).
    Ok(ipr(state.get_results_stats(&scan_id, selection))?)
}

#[tauri::command]
pub fn get_recovery_report(
    state: State<'_, Arc<AppState>>,
    job_id: String,
) -> Result<RecoveryReport, AppError> {
    let job = ipr(state.get_recovery_job(&job_id))?;
    ipr(job.report())
}

// ---- health / repair ------------------------------------------------------

#[tauri::command]
pub fn get_smart_data(
    state: State<'_, Arc<AppState>>,
    device_id: String,
) -> Result<SmartData, AppError> {
    // The unified SMART model (SMART-PLAN §5): real IOCTL/WMI data with
    // per-field provenance, or a truthful all-None state with
    // unsupported_reason — never fabricated values.
    ipr(diskwizard_ipc::get_smart_data(&state, &device_id))
}

#[tauri::command]
pub fn list_health_devices(
    state: State<'_, Arc<AppState>>,
) -> Result<Vec<HealthDeviceDto>, AppError> {
    // Every physical disk with its current SMART data (fields may be
    // None); unsupported drives appear with their truthful reason.
    ipr(diskwizard_ipc::list_health_devices(&state))
}

#[tauri::command]
pub fn get_health(
    state: State<'_, Arc<AppState>>,
    device_id: String,
) -> Result<DiskHealth, AppError> {
    // Legacy-shape adapter over the real subsystem (same data the
    // get_smart_data surface returns, mapped into the original
    // DiskHealth contract fields). Attributes come from the ATA table
    // when present; NVMe-only drives truthfully show an empty attribute
    // list with their real telemetry in the scalar fields.
    let smart = ipr(diskwizard_ipc::get_smart_data(&state, &device_id))?;
    let attributes = smart
        .ata_attributes
        .clone()
        .unwrap_or_default()
        .into_iter()
        .map(|a| SmartAttribute {
            id: u32::from(a.id),
            name: a.name.unwrap_or_else(|| format!("Attribute {:03}", a.id)),
            current: a.current.map(u32::from),
            worst: a.worst.map(u32::from),
            threshold: a.threshold.map(u32::from),
            raw: a.raw,
            // Status per attribute: the engine reports raw values
            // truthfully; per-attribute ok/failing is derived ONLY from
            // the documented damage counters (5/197/198), everything
            // else is 'unknown' — never a guessed green.
            status: match a.id {
                5 | 197 | 198 => {
                    if a.raw > 0 {
                        "failing".into()
                    } else {
                        "ok".into()
                    }
                }
                _ => "unknown".into(),
            },
        })
        .collect();
    Ok(DiskHealth {
        device_id: smart.device_id.clone(),
        status: match smart.health_status {
            Some(HealthStatus::Healthy) => "good".into(),
            Some(HealthStatus::Warning) => "caution".into(),
            Some(HealthStatus::Critical) => "bad".into(),
            _ => "unknown".into(),
        },
        temperature_c: smart.temperature_c.map(f64::from),
        power_on_hours: smart.power_on_hours,
        disk_class: match smart.bus_type {
            Some(BusType::Nvme) => "ssd".into(),
            _ => "unknown".into(),
        },
        wear_percent: smart.wear_percent.map(f64::from),
        trim_enabled: None, // no truthful source yet — never guessed
        reallocated_sectors: smart
            .ata_attributes
            .as_ref()
            .and_then(|attrs| attrs.iter().find(|a| a.id == 5).map(|a| a.raw)),
        pending_sectors: smart
            .ata_attributes
            .as_ref()
            .and_then(|attrs| attrs.iter().find(|a| a.id == 197).map(|a| a.raw)),
        attributes,
    })
}

#[tauri::command]
pub fn dry_run_repair(
    state: State<'_, Arc<AppState>>,
    device_id: String,
) -> Result<RepairDryRun, AppError> {
    ipr(diskwizard_ipc::dry_run_repair(&state, &device_id))
}

#[tauri::command]
pub fn apply_repair(
    _state: State<'_, Arc<AppState>>,
    _device_id: String,
    _options: serde_json::Value,
) -> Result<RepairedCount, AppError> {
    // The engine never writes to a scanned source; the repair WRITE path is
    // deliberately deferred with consent/undo semantics (docs/ROADMAP.md).
    Err(AppError::from(IpcError::new(
        "not-implemented",
        "repair apply is deferred: the engine is read-only on sources (docs/ROADMAP.md)",
    )))
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RepairedCount {
    pub applied: u64,
}

#[tauri::command]
pub fn get_undo_log(_state: State<'_, Arc<AppState>>, _device_id: String) -> Vec<RepairUndoEntry> {
    Vec::new() // no repairs were ever applied
}

#[tauri::command]
pub fn undo_repairs(
    _state: State<'_, Arc<AppState>>,
    _device_id: String,
) -> Result<RolledBack, AppError> {
    Err(AppError::from(IpcError::new(
        "not-implemented",
        "repair undo is deferred with the repair write path (docs/ROADMAP.md)",
    )))
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RolledBack {
    pub rolled_back: u64,
}

// ---- system --------------------------------------------------------------

#[tauri::command]
pub fn get_driver_status() -> DriverStatus {
    // Honest state: there is no kernel driver — raw-volume access is
    // userspace (CreateFileW on \\.\PhysicalDriveN).
    DriverStatus {
        installed: false,
        version: None,
        running: false,
        note: Some("no kernel driver — userspace raw-volume access".into()),
    }
}

#[tauri::command]
pub fn get_app_info() -> AppInfo {
    AppInfo {
        name: "DiskWizard".into(),
        version: env!("CARGO_PKG_VERSION").into(),
        connector_mode: "tauri".into(),
        engine_version: Some("diskwizard-core".into()),
        platform: std::env::consts::OS.into(),
    }
}

#[tauri::command]
pub fn validate_destination(
    _state: State<'_, Arc<AppState>>,
    path: String,
    _source_device_id: String,
    needed_bytes: u64,
) -> Result<DestinationValidation, AppError> {
    let dest = std::path::Path::new(&path);
    if std::fs::create_dir_all(dest).is_err() {
        return Ok(DestinationValidation {
            allowed: false,
            reason: Some("invalid".into()),
            reason_key: Some("errors.destinationInvalid".into()),
            free_bytes: None,
            needed_bytes: Some(needed_bytes),
        });
    }
    let probe = dest.join(format!(".dw-probe-{}", std::process::id()));
    if std::fs::write(&probe, b"probe").is_err() {
        return Ok(DestinationValidation {
            allowed: false,
            reason: Some("unwritable".into()),
            reason_key: Some("errors.destinationUnwritable".into()),
            free_bytes: None,
            needed_bytes: Some(needed_bytes),
        });
    }
    let _ = std::fs::remove_file(&probe);
    let free = diskwizard_ipc::system_free_bytes(&path);
    if let Some(free) = free {
        if needed_bytes > 0 && free < needed_bytes {
            return Ok(DestinationValidation {
                allowed: false,
                reason: Some("out-of-space".into()),
                reason_key: Some("errors.outOfSpace".into()),
                free_bytes: Some(free),
                needed_bytes: Some(needed_bytes),
            });
        }
    }
    Ok(DestinationValidation {
        allowed: true,
        reason: None,
        reason_key: None,
        free_bytes: free,
        needed_bytes: Some(needed_bytes),
    })
}

/// Native folder picker. The dialog plugin (rfd) currently conflicts with
/// tauri 2.13's webkit2gtk on Linux dependency resolution, so the v1 bridge
/// resolves null (no picker) — the destination dialog keeps its typed-path
/// input and validateDestination does the real work. Native picker deferred
/// (docs/ROADMAP.md).
#[tauri::command]
pub fn pick_directory() -> Option<String> {
    None
}

#[tauri::command]
pub fn list_mount_points() -> Vec<MountPoint> {
    diskwizard_ipc::list_mount_points()
}

#[tauri::command]
pub fn list_volume_directories(
    state: State<'_, Arc<AppState>>,
    target_id: String,
    parent_rel: String,
) -> Result<Vec<String>, AppError> {
    ipr(diskwizard_ipc::list_volume_directories(
        state.inner(),
        &target_id,
        &parent_rel,
    ))
}

#[tauri::command]
pub fn open_path(path: String) -> Result<(), AppError> {
    ipr(diskwizard_ipc::open_path(&path))
}
