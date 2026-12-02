# IPC contract — every Tauri command (the 43-command registry)

Source of truth: `src-tauri/src/lib.rs` `invoke_handler` (generated from it —
commands are counted from the registry, not from memory). Each command is a
`#[tauri::command]` in `src-tauri/src/commands.rs` delegating to `diskwizard-ipc`
(Tauri-free engine bridge). Serialization is serde `camelCase` on both sides;
the TS contract mirrors it in `ui/src/connector/contract.ts`. Arg names below
are the Rust parameter names (the JS side passes camelCase keys; Tauri 2
auto-converts).

| Domain | Command | Arguments | Returns |
|---|---|---|---|
| devices | `list_devices` | — | `Vec<Device>` |
| devices | `refresh_devices` | — | `Vec<Device>` |
| devices | `get_device_info` | device_id: String | `Device` |
| scan | `start_scan` | params: ScanParams | `ScanStarted` |
| scan | `pause_scan` | scan_id: String | `()` |
| scan | `resume_scan` | scan_id: String | `()` |
| scan | `cancel_scan` | scan_id: String | `()` |
| scan | `get_scan_state` | scan_id: String | `ScanState` |
| scan | `subscribe_scan_progress` | scan_id: String, channel: Channel<ScanProgressEvent> | `()` |
| scan | `unsubscribe_scan_progress` | scan_id: String | `()` |
| sessions | `save_session` | scan_id: String, path: Option<String> | `SessionMeta` |
| sessions | `load_session` | path: String | `SessionLoaded` |
| sessions | `list_sessions` | — | `Vec<SessionMeta>` |
| sessions | `get_session_meta` | path: String | `SessionMeta` |
| results | `query_results` | scan_id: String, filter: ResultsFilter, sort: SortSpec, page: PageSpec | `ResultsPage` |
| results | `count_results` | scan_id: String, filter: ResultsFilter | `u64` |
| results | `smart_selection` | scan_id: String, filter: ResultsFilter | `Vec<String>` |
| results | `get_results_stats` | scan_id: String, selection: RecoverySelection (all-mode `excludeIds` honored) | `ResultsStats` |
| results | `get_result_tree` | scan_id: String, parent_id: Option<String>, mode: String | `TreePage` |
| results | `get_node_detail` | scan_id: String, node_id: String | `NodeDetail` |
| preview | `request_preview` | scan_id: String, node_id: String | `PreviewPayload` |
| preview | `get_thumbnail` | _state: >, _scan_id: String, _node_id: String | `Option<serde_json::Value>` |
| recovery | `start_recovery` | scan_id: String, selection: RecoverySelection (all-mode carries `excludeIds` — honored by the resolution), destination: String, options: RecoveryOptions | `RecoveryStarted` |
| recovery | `cancel_recovery` | job_id: String | `()` |
| recovery | `get_recovery_state` | job_id: String | `RecoveryJobInfo` |
| recovery | `get_recovery_items` | job_id: String, offset: u64, limit: u64 | `Vec<RecoveryItem>` |
| recovery | `get_recovery_report` | job_id: String | `RecoveryReport` |
| recovery | `subscribe_recovery_progress` | job_id: String, channel: Channel<RecoveryProgressEvent> | `()` |
| recovery | `unsubscribe_recovery_progress` | job_id: String | `()` |
| health | `list_health_devices` | — | `Vec<HealthDeviceDto>` |
| health | `get_health` | device_id: String | `DiskHealth` |
| health | `get_smart_data` | device_id: String | `SmartData` |
| repair | `dry_run_repair` | device_id: String | `RepairDryRun` |
| repair | `apply_repair` | _state: >, _device_id: String, _options: serde_json::Value | `RepairedCount` |
| repair | `get_undo_log` | _state: >, _device_id: String | `Vec<RepairUndoEntry>` |
| repair | `undo_repairs` | _state: >, _device_id: String | `RolledBack` |
| system | `get_app_info` | — | `AppInfo` |
| system | `get_driver_status` | — | `DriverStatus` |
| system | `list_mount_points` | — | `Vec<MountPoint>` |
| system | `list_volume_directories` | target_id: String, parent_rel: String | `Vec<String>` |
| system | `validate_destination` | _state: >, path: String, _source_device_id: String, needed_bytes: u64 | `DestinationValidation` |
| system | `pick_directory` | — | `Option<String>` |
| system | `open_path` | path: String | `()` |

## Channels (streaming)

- `subscribe_scan_progress(scan_id, channel: Channel<ScanProgressEvent>)` — scan
  progress/result stream; unsubscribe via `unsubscribe_scan_progress(scan_id)`.
- `subscribe_recovery_progress(job_id, channel: Channel<RecoveryProgressEvent>)` —
  recovery progress (real currentFile/ETA/counts); unsubscribe via
  `unsubscribe_recovery_progress(job_id)`.

## Error mapping

Every command's `Err` is the serialized `IpcError { code, message, reasonKey? }` —
typed machine codes (`engine-*`, `device-gone`, `scan-not-found`,
`destination-overlap`, `not-implemented`, …) mapped 1:1 in the TS
`ConnectorErrorCode` union; `reasonKey` drives i18n. Cancellation is honored
on both streams (scan pause/cancel; recovery mid-file via the phase monitor).

## Truthfulness notes

- `apply_repair`/`undo_repairs` return typed `not-implemented` (the repair WRITE
  path is deferred; the repair page surfaces the verdict verbatim).
- `pick_directory` returns `null` (dialog-plugin conflict — typed-path input +
  `validate_destination` do the real work).
- Preview: hex/text only, 256 KB cap (typed `preview-unsupported` for the rest).
