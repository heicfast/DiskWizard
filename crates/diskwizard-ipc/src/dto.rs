//! Contract DTOs — the typed wire surface of the `RecoveryConnector`
//! (ui/src/connector/contract.ts, see worklog/UI-SURFACE.md §1.4). Field names
//! serialize camelCase to match the TS types exactly; every value in these
//! DTOs comes from the real engine or an honest typed error — never a
//! simulated number.

#![allow(clippy::struct_field_names)] // names mirror the contract file

use serde::{Deserialize, Serialize};

// ---- devices ------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Capacity {
    pub total_bytes: u64,
    pub used_bytes: u64,
    pub free_bytes: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Volume {
    pub id: String,
    pub device_id: String,
    pub label: String,
    pub letter: Option<String>,
    pub fs: String,
    pub capacity: Capacity,
    pub status: String,
    pub quick_scan_available: bool,
    pub sector_size: Option<u32>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Device {
    pub id: String,
    pub kind: String,
    pub model: String,
    pub label: String,
    pub serial: String,
    pub capacity: Capacity,
    pub status: String,
    pub volumes: Vec<Volume>,
    pub can_scan_whole_disk: bool,
}

// ---- scan ---------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanParams {
    pub target_id: String,
    pub path_scope: Option<String>,
}

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BadSectorRange {
    pub start_byte: u64,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanProgressEvent {
    pub scan_id: String,
    pub status: String,
    pub stage: String,
    pub stage_progress: f64,
    pub overall_progress: f64,
    pub bytes_scanned: u64,
    pub bytes_total: u64,
    pub files_found: u64,
    pub data_found_bytes: u64,
    pub errors: u64,
    pub bad_sector_map: Vec<BadSectorRange>,
    pub eta_seconds: Option<f64>,
    pub throughput_bytes_per_second: f64,
    pub recoverable_during_scan: bool,
    pub device_connected: bool,
    pub current_path: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanState {
    pub scan_id: String,
    pub params: ScanParams,
    pub target_label: String,
    pub status: String,
    pub started_at: String,
    pub completed_at: Option<String>,
    pub progress: ScanProgressEvent,
    pub failure: Option<FailureInfo>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FailureInfo {
    pub code: String,
    pub reason_key: Option<String>,
    /// Human detail from the failing layer — the engine's own message, never
    /// dropped at a boundary (AUDIT-QUALITY B-1/B-2: scan failures and failed
    /// recovery items previously arrived code-only with the reason discarded).
    pub message: Option<String>,
}

// ---- results ------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResultNode {
    pub id: String,
    pub scan_id: String,
    pub kind: String, // 'file' | 'directory'
    pub name: String,
    pub path: Option<String>,
    pub size_bytes: u64,
    pub modified_at: Option<String>,
    pub extension: Option<String>,
    pub category: Option<String>,
    pub confidence: String, // 'excellent' | 'good' | 'fair' | 'poor' | 'unknown'
    pub origin: String,     // 'existing' | 'deleted'
    pub child_count: Option<u64>,
    pub thumbnail_available: bool,
    pub parent_id: Option<String>,
    pub attributes: std::collections::BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TreeNode {
    pub id: String,
    pub parent_id: Option<String>,
    pub label: String,
    pub icon: String, // 'directory' | 'category' | 'group' | 'device'
    pub child_count: u64,
    pub file_count: u64,
    pub size_bytes: u64,
    pub origin: String,
    pub special: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TreePage {
    pub nodes: Vec<TreeNode>,
    pub parent_has_more: bool,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ResultsFilter {
    pub node_id: Option<String>,
    pub tree_mode: Option<String>,
    pub search: Option<String>,
    pub categories: Option<Vec<String>>,
    pub date_from: Option<String>,
    pub date_to: Option<String>,
    pub size_min_bytes: Option<u64>,
    pub size_max_bytes: Option<u64>,
    pub extensions: Option<Vec<String>>,
    pub origins: Option<Vec<String>>,
    pub hide_empty_files: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SortSpec {
    pub field: String,
    pub direction: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PageSpec {
    pub offset: u64,
    pub limit: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResultsPage {
    pub nodes: Vec<ResultNode>,
    pub total: u64,
    pub total_bytes: u64,
    pub offset: u64,
    pub page_size: u64,
    pub elapsed_ms: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NodeDetail {
    pub node: ResultNode,
    pub full_physical_path: Option<String>,
    pub created_at: Option<String>,
    pub accessed_at: Option<String>,
    pub confidence_reason: Option<String>,
    pub bad_sectors_overlap: bool,
    pub cluster_count: Option<u64>,
}

// ---- preview ------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum PreviewPayload {
    Hex {
        bytes: Vec<u8>,
        total_size: u64,
        base_offset: u64,
    },
    Text {
        text: String,
        encoding: String,
        total_size: u64,
        truncated: bool,
    },
}

// ---- sessions -----------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionMeta {
    pub id: String,
    pub file_name: String,
    pub saved_at: String,
    pub target_label: String,
    pub files_found: u64,
    pub data_found_bytes: u64,
    pub completed: bool,
}

// ---- recovery -----------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct RecoveryOptions {
    pub collision: Option<String>, // 'rename' | 'overwrite' | 'skip'
    pub rebuild_folders: Option<bool>,
    pub keep_empty_folders: Option<bool>,
    pub file_repair: Option<bool>,
    pub verify_on_write: Option<bool>,
}

/// Engine-computed selection statistics: exact file count + exact byte
/// total over the real node index — the source for the UI's neededBytes
/// and selected-bytes sums (never a client-side estimate over loaded
/// pages). Selection semantics match `start_recovery` exactly.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ResultsStats {
    pub count: u64,
    pub total_bytes: u64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(
    rename_all = "camelCase",
    tag = "kind",
    rename_all_fields = "camelCase"
)]
pub enum RecoverySelection {
    Nodes {
        node_ids: Vec<String>,
    },
    All {
        filter: Box<ResultsFilter>,
        /// Per-row exclusions the user made in all-mode — honored by BOTH
        /// the selection resolution and the stats. Previously dropped at
        /// the IPC boundary: recover-all with exclusions still recovered
        /// the excluded files (surfaced during T12 wiring).
        #[serde(default, rename = "excludeIds")]
        exclude_ids: Vec<String>,
    },
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecoveryItem {
    pub node_id: String,
    pub name: String,
    pub size_bytes: u64,
    pub state: String, // 'pending' | 'running' | 'done' | 'failed' | 'skipped'
    pub error: Option<FailureInfo>,
    pub saved_as: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecoveryProgressEvent {
    pub job_id: String,
    pub status: String,
    pub overall_progress: f64,
    pub current_file: Option<String>,
    pub current_file_progress: f64,
    pub completed_count: u64,
    pub failed_count: u64,
    pub skipped_count: u64,
    pub total_count: u64,
    pub throughput_bytes_per_second: f64,
    pub verifying: bool,
    pub eta_seconds: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecoveryReport {
    pub job_id: String,
    pub status: String,
    pub started_at: String,
    pub finished_at: Option<String>,
    pub succeeded: Vec<RecoveryItem>,
    pub failed: Vec<RecoveryItem>,
    pub skipped: Vec<RecoveryItem>,
    pub total_bytes_written: u64,
    pub verified: bool,
    pub processed_total: u64,
    pub truncated_item_lists: bool,
}

// ---- health / repair / system ------------------------------------------

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SmartAttribute {
    pub id: u32,
    pub name: String,
    pub current: Option<u32>,
    pub worst: Option<u32>,
    pub threshold: Option<u32>,
    pub raw: u64,
    pub status: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiskHealth {
    pub device_id: String,
    pub status: String,
    pub temperature_c: Option<f64>,
    pub power_on_hours: Option<u64>,
    pub disk_class: String,
    pub wear_percent: Option<f64>,
    pub trim_enabled: Option<bool>,
    pub reallocated_sectors: Option<u64>,
    pub pending_sectors: Option<u64>,
    pub attributes: Vec<SmartAttribute>,
}

/// The unified SMART model crossing the wire (SMART-PLAN §5). This is a
/// serde-native re-export of the core type: the core model already
/// serializes camelCase with per-field provenance, so the bridge passes
/// it through unchanged — no field copying, no drift.
pub type SmartDataDto = diskwizard_core::smart::SmartData;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RepairFinding {
    pub id: String,
    pub kind: String,
    /// Location of the finding (`where` is a Rust keyword; the wire key is
    /// `where` — see the `serde(rename)` below).
    #[serde(rename = "where")]
    pub where_: String,
    pub description_key: String,
    pub fixable: bool,
    pub severity: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RepairDryRun {
    pub device_id: String,
    pub findings: Vec<RepairFinding>,
    pub can_apply: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RepairUndoEntry {
    pub index: u32,
    pub action: String,
    /// Location of the undone action (`where` is a Rust keyword; the wire
    /// key is `where` — see the `serde(rename)` below).
    #[serde(rename = "where")]
    pub where_: String,
    pub at: String,
    pub snapshot_bytes: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DriverStatus {
    pub installed: bool,
    pub version: Option<String>,
    pub running: bool,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    pub name: String,
    pub version: String,
    pub connector_mode: String,
    pub engine_version: Option<String>,
    pub platform: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MountPoint {
    pub id: String,
    pub label: String,
    pub path: String,
    pub free_bytes: u64,
    pub total_bytes: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DestinationValidation {
    pub allowed: bool,
    pub reason: Option<String>,
    pub reason_key: Option<String>,
    pub free_bytes: Option<u64>,
    pub needed_bytes: Option<u64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecoveryJobInfo {
    pub job_id: String,
    pub scan_id: String,
    pub node_ids: Vec<String>,
    pub destination: String,
    /// The options the job actually runs with (resolved defaults), so the
    /// UI's RecoveryJob.options is the real value, not a client-side
    /// substitute. (T12 fix: get_recovery_state options.)
    pub options: RecoveryOptions,
    pub status: String,
}
