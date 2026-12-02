//! Tauri 2 shell: thin, typed IPC over the real engine.
//!
//! Contract source of truth: ui/src/connector/contract.ts (the UI's
//! `RecoveryConnector`; worklog/UI-SURFACE.md). All bridge logic lives in
//! the `diskwizard-ipc` crate (Tauri-free, tested on Linux against seeded
//! images); this shell only adapts `#[tauri::command]`s and
//! `tauri::ipc::Channel<T>` sinks. Commands are the request/response surface;
//! Channels are the Tauri-2-correct primitive for the high-frequency scan
//! and recovery progress streams — not events, not polling. No mock, no
//! simulated data, anywhere in this shell.

mod commands;

use diskwizard_ipc::AppState;
use std::sync::Arc;

/// Deterministic error surface mapped from the bridge's `IpcError`
/// (worklog/BUILD-PLAN.md §4). Serialized as `{kind, code, message,
/// reasonKey}` — the reason key is the UI's i18n hook and must survive the
/// boundary (audit N-03: it was dropped here, so every localized error fell
/// back to English).
#[derive(Debug, thiserror::Error)]
#[error("{inner}")]
pub struct AppError {
    inner: diskwizard_ipc::IpcError,
}

impl From<diskwizard_ipc::IpcError> for AppError {
    fn from(e: diskwizard_ipc::IpcError) -> Self {
        AppError { inner: e }
    }
}

impl serde::Serialize for AppError {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeStruct;
        let mut st = s.serialize_struct("AppError", 4)?;
        st.serialize_field("kind", "ipc")?;
        st.serialize_field("code", &self.inner.code)?;
        st.serialize_field("message", &self.inner.message)?;
        st.serialize_field("reasonKey", &self.inner.reason_key)?;
        st.end()
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            use tauri::Manager;
            let dir = app
                .path()
                .app_data_dir()
                .unwrap_or_else(|_| std::path::PathBuf::from("."));
            std::fs::create_dir_all(&dir)?;
            app.manage(Arc::new(AppState::new(dir.join("sessions"))));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::list_devices,
            commands::get_device_info,
            commands::refresh_devices,
            commands::start_scan,
            commands::pause_scan,
            commands::resume_scan,
            commands::cancel_scan,
            commands::get_scan_state,
            commands::subscribe_scan_progress,
            commands::unsubscribe_scan_progress,
            commands::get_result_tree,
            commands::query_results,
            commands::get_node_detail,
            commands::count_results,
            commands::request_preview,
            commands::get_thumbnail,
            commands::save_session,
            commands::list_sessions,
            commands::load_session,
            commands::get_session_meta,
            commands::start_recovery,
            commands::cancel_recovery,
            commands::get_recovery_state,
            commands::get_recovery_items,
            commands::subscribe_recovery_progress,
            commands::unsubscribe_recovery_progress,
            commands::get_results_stats,
            commands::get_recovery_report,
            commands::get_health,
            commands::get_smart_data,
            commands::list_health_devices,
            commands::dry_run_repair,
            commands::apply_repair,
            commands::get_undo_log,
            commands::undo_repairs,
            commands::get_driver_status,
            commands::get_app_info,
            commands::validate_destination,
            commands::pick_directory,
            commands::list_mount_points,
            commands::list_volume_directories,
            commands::unsubscribe_recovery_progress,
            commands::smart_selection,
            commands::open_path,
        ])
        .run(tauri::generate_context!())
        .expect("tauri runtime failed to start");
}
