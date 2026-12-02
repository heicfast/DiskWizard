//! diskwizard-ipc — the connector-contract bridge behind the Tauri shell.
//!
//! Everything the UI's `RecoveryConnector` (36 ops, see
//! ui/src/connector/contract.ts) talks to lives here,
//! Tauri-free: typed DTOs (`dto`), the device registry + scan/recovery job
//! machinery (`state`), result queries/preview (`results`). The Tauri shell
//! (src-tauri) only adapts `#[tauri::command]` calls and
//! `tauri::ipc::Channel<T>` into the sinks defined here — so the entire
//! bridge is testable on Linux against seeded images, and every value the UI
//! sees comes from the real engine or an honest typed error.

pub mod dto;
pub mod health;
pub mod results;
pub mod state;

pub use dto::*;
pub use health::{get_smart_data, list_health_devices, HealthDeviceDto};
// Engine types that legitimately cross the bridge (the shell's legacy
// get_health adapter maps them); re-exported so src-tauri keeps its
// design rule of depending only on diskwizard-ipc (src-tauri/Cargo.toml
// note), never on diskwizard-core directly.
pub use diskwizard_core::smart::{BusType, HealthStatus, SmartData};
pub use results::RecoveryJobHandle;
pub use state::{
    dry_run_repair, list_mount_points, list_volume_directories, open_path, system_free_bytes,
    AppState, ScanJobHandle,
};

use std::sync::Arc;

/// Deterministic error surface: machine `code` (a `ConnectorErrorCode`
/// string from ui/src/connector/contract.ts) + human message + optional
/// i18n `reason_key`.
#[derive(Debug, Clone)]
pub struct IpcError {
    pub code: String,
    pub message: String,
    pub reason_key: Option<String>,
}

impl IpcError {
    pub fn new(code: &str, message: impl Into<String>) -> Self {
        Self {
            code: code.to_string(),
            message: message.into(),
            reason_key: None,
        }
    }

    pub fn with_reason_key(code: &str, message: impl Into<String>, reason_key: &str) -> Self {
        Self {
            code: code.to_string(),
            message: message.into(),
            reason_key: Some(reason_key.to_string()),
        }
    }

    /// Something the engine truthfully cannot do yet.
    pub fn not_available(message: impl Into<String>) -> Self {
        Self::new("not-implemented", message)
    }
}

impl From<diskwizard_core::Error> for IpcError {
    fn from(e: diskwizard_core::Error) -> Self {
        use diskwizard_core::Error as Core;
        // Distinct machine codes per engine variant (CONTRIBUTING.md rule 6:
        // never collapse a typed variant to `unknown`). The `engine-*` codes
        // are added to the TS `ConnectorErrorCode` union in the same commit;
        // the human message always carries the engine's own detail.
        match e {
            Core::DestinationOverlapsSource => Self::with_reason_key(
                "destination-overlap",
                e.to_string(),
                "errors.destinationOverlap",
            ),
            Core::Io(_) => Self::new("engine-io", e.to_string()),
            Core::Cancelled => Self::new("engine-cancelled", e.to_string()),
            Core::Parse { .. } => Self::new("engine-parse", e.to_string()),
            Core::Runlist { .. } => Self::new("engine-parse", e.to_string()),
            Core::TornRecord => Self::new("engine-torn-record", e.to_string()),
            Core::Device { .. } => Self::new("engine-device", e.to_string()),
            Core::Limit(_) => Self::new("engine-limit", e.to_string()),
            Core::PermissionDenied => Self::with_reason_key(
                "device-permission",
                e.to_string(),
                "errors.devicePermission",
            ),
            Core::Windows { .. } => Self::new("engine-device", e.to_string()),
        }
    }
}

pub type IpcResult<T> = Result<T, IpcError>;

impl std::fmt::Display for IpcError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.message)
    }
}

/// Progress sink — the Tauri shell adapts `tauri::ipc::Channel<ScanProgressEvent>`
/// into this trait; tests push events into a Vec and assert on them.
pub trait ScanProgressSink: Send + Sync {
    fn send(&self, event: &ScanProgressEvent);
}

/// Recovery progress sink (same pattern).
pub trait RecoveryProgressSink: Send + Sync {
    fn send(&self, event: &RecoveryProgressEvent);
}

/// A sink that records events in memory (tests + diagnostics).
#[derive(Default)]
pub struct RecordingScanSink(pub std::sync::Mutex<Vec<ScanProgressEvent>>);
impl ScanProgressSink for RecordingScanSink {
    fn send(&self, event: &ScanProgressEvent) {
        // Poison-recovering: this sink is test/diagnostic tooling that must
        // never panic a caller (a poisoned recorder is a lost log, not a
        // failed operation — AUDIT-QUALITY class 10).
        self.0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(event.clone());
    }
}

#[derive(Default)]
pub struct RecordingRecoverySink(pub std::sync::Mutex<Vec<RecoveryProgressEvent>>);
impl RecoveryProgressSink for RecordingRecoverySink {
    fn send(&self, event: &RecoveryProgressEvent) {
        // Same poison-recovering discipline as RecordingScanSink.
        self.0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(event.clone());
    }
}

/// Shared Arc alias used by the shell.
pub type SharedScanSink = Arc<dyn ScanProgressSink>;
pub type SharedRecoverySink = Arc<dyn RecoveryProgressSink>;

/// ISO-8601 (UTC, second precision) from Unix milliseconds. Civil-date
/// conversion per Howard Hinnant's `civil_from_days` (public-domain
/// algorithm, chrono-free; verified against fixed offsets in tests).
pub fn iso8601(unix_millis: i64) -> Option<String> {
    let secs = unix_millis.div_euclid(1000);
    let millis = unix_millis.rem_euclid(1000);
    let days = secs.div_euclid(86_400);
    let tod = secs.rem_euclid(86_400);
    let (h, m, s) = (tod / 3600, (tod % 3600) / 60, tod % 60);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if month <= 2 { y + 1 } else { y };
    if !(1..=9999).contains(&year) {
        return None;
    }
    Some(format!(
        "{year:04}-{month:02}-{d:02}T{h:02}:{m:02}:{s:02}.{millis:03}Z"
    ))
}

/// Current wall clock as ISO-8601.
pub fn now_iso8601() -> String {
    let ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or_default();
    iso8601(ms).unwrap_or_else(|| "1970-01-01T00:00:00.000Z".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn iso8601_matches_known_instants() {
        assert_eq!(iso8601(0).as_deref(), Some("1970-01-01T00:00:00.000Z"));
        // 2001-09-09T01:46:40Z = 1_000_000_000 s
        assert_eq!(
            iso8601(1_000_000_000_000).as_deref(),
            Some("2001-09-09T01:46:40.000Z")
        );
        // 2026-11-30T00:00:00Z = 1_795_996_800 s
        assert_eq!(
            iso8601(1_795_996_800_000).as_deref(),
            Some("2026-11-30T00:00:00.000Z")
        );
        // Negative pre-epoch time renders correctly.
        assert_eq!(iso8601(-1).as_deref(), Some("1969-12-31T23:59:59.999Z"));
    }
}
