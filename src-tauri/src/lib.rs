//! Tauri 2 shell: thin, typed IPC surface over diskwizard-core.
//!
//! Contract source of truth: ui/src/connector/contract.ts (the UI's
//! RecoveryConnector; see worklog/UI-SURFACE.md). Commands here are the
//! request/response surface; high-frequency streaming (scan progress, result
//! batches) belongs on `tauri::ipc::Channel<T>` (Tauri 2 docs: events are not
//! for high throughput — Channels are). The full connector bridge is tracked
//! in worklog.md remaining-scope; what exists here is real and typed — no
//! mock, no simulated data.

use serde::Serialize;

#[derive(Serialize)]
pub struct AppInfo {
    name: &'static str,
    version: &'static str,
    engine: &'static str,
}

/// Deterministic error surface mapped from the engine's error type
/// (worklog/BUILD-PLAN.md §4). Serialized as {kind, message}.
#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("{0}")]
    Engine(String),
    #[error("not available on this platform: {0}")]
    NotAvailable(String),
}

impl From<diskwizard_core::Error> for AppError {
    fn from(e: diskwizard_core::Error) -> Self {
        AppError::Engine(e.to_string())
    }
}

impl Serialize for AppError {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeStruct;
        let kind = match self {
            AppError::Engine(_) => "engine",
            AppError::NotAvailable(_) => "not-available",
        };
        let mut st = s.serialize_struct("AppError", 2)?;
        st.serialize_field("kind", kind)?;
        st.serialize_field("message", &self.to_string())?;
        st.end()
    }
}

#[tauri::command]
fn get_app_info() -> AppInfo {
    AppInfo {
        name: "DiskWizard",
        version: env!("CARGO_PKG_VERSION"),
        engine: "diskwizard-core (ntfs, pure rust)",
    }
}

/// Real device enumeration through the engine device layer. On Windows this
/// probes `\\.\PhysicalDriveN`; on non-Windows it returns an empty list (the
/// honest platform state — no simulated devices ever).
#[tauri::command]
fn list_devices() -> Result<Vec<diskwizard_core::device::DeviceDescriptor>, AppError> {
    diskwizard_core::device::list_devices().map_err(AppError::from)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![get_app_info, list_devices])
        .run(tauri::generate_context!())
        .expect("tauri runtime failed to start");
}
