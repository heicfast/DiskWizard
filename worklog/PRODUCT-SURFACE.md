# PRODUCT-SURFACE.md — DiskWizard test-relevant product surface (Phase-0, read-first audit)

Audit base: git b27fb7e (`b27fb7e16bc41b6bf4834b7328e479b3a1c028e4`, "fix(device-e2e): deleted-extent trims + case-insensitive recycle paths").
Every claim below was verified by opening the cited file at the cited lines. Unknowns are marked `OPEN:`.
This sheet is read-only documentation; no product code was touched.

---

## 1. CLI surface — `dw-e2e`

The only Rust CLI binary in the workspace is `crates/diskwizard-testkit/src/bin/dw-e2e.rs` (638 lines; test-only, "never shipped" per its module doc, line 1). The desktop entry point is the Tauri shell (`src-tauri/src/main.rs:6-8` → `diskwizard_lib::run()`), not a CLI. The three cargo-fuzz targets (§6) are fuzz binaries, not user CLIs.

Subcommands (dispatch at dw-e2e.rs:204-249; module doc at lines 11-17 lists plan/scan/recover — note the doc comment OMITS the `seed` subcommand, but the dispatcher implements it at lines 237-243 and `windows-e2e/selfcheck.ps1:15` uses it):

| subcommand | flags (required ★ / optional) | output | error exit |
|---|---|---|---|
| `plan` | ★ `--device <path>` | stdout: JSON + a diagnostic line `plan: sector_size=… lba0[0..64]=…` (dw-e2e.rs:268-302) | 2 |
| `scan` | ★ `--device`, ★ `--out <scan.json>`, opt `--partition <index>` (dw-e2e.rs:307-312) | file: scan JSON (below) + stdout: volume line, boot[0..0x50] hex, full $MFT record-0 hexdump, summary line (dw-e2e.rs:343-364, 352, 371-389) | 2 |
| `recover` | ★ `--device`, ★ `--manifest <manifest.json>`, ★ `--out-dir <dir>`, ★ `--results <results.json>`, opt `--partition` (dw-e2e.rs:423-430) | file: results JSON (below) + stdout: `recover: N ok, M failed, B bytes in T ms (X B/s)` (dw-e2e.rs:634-636) | 2 on error, **1 on failed expectations** (dw-e2e.rs:226-235) |
| `seed` | ★ `--dir <dir>` (dw-e2e.rs:251-258) | writes `<dir>/image.raw` (MBR-wrapped) + `<dir>/manifest.json`; prints both paths (line 256) | 2 |

`--device` semantics (dw-e2e.rs:36-44): on Windows, paths starting `\\.` or `\\?` open as `RawDevice` (real raw device, incl. `\\?\` plain files); everything else opens as `ImageDevice`. Volume resolution (dw-e2e.rs:48-73): whole-device NTFS (boot probe at 0) else MBR/GPT partition table + NTFS probe, wrapped in `OffsetDevice`; `--partition <i>` selects entry by `index`, default = first NTFS entry (lines 57-66).

**Exit codes** (dw-e2e.rs:18): `0` success; `1` = recover ran but ≥1 manifest expectation FAILED (only the recover subcommand can produce 1); `2` = usage/IO/internal error (no command, unknown command, plan/scan/seed/recover error — lines 207-248).

### scan.json shape (`ScanOut`, dw-e2e.rs:101-108; serde snake_case — `#[derive(Serialize)]` structs with no rename)

- `volume: VolumeInfo` (lines 75-86): `device_id: String, partition_index: Option<usize>, partition_style: Option<String> ("mbr"/"gpt", line 123-125), partition_offset_bytes: u64, cluster_size: u64, record_size: u64, total_sectors: u64, mft_byte_offset: u64, total_records: u64`
- `summary: ScanSummary` (core scan/mod.rs:70-80): `total_records, live, deleted, corrupt, unused, torn: u64, cancelled: bool, elapsed_ms: u128`
- `scan_ms: u128`, `records_per_sec: f64` (dw-e2e.rs:327-331)
- `nodes: Vec<NodeOut>` (lines 88-99): `record: u64, name: String, path: Option<String>, is_directory: bool, deleted: bool, size: u64, confidence: String ("high"/"medium"/"low", line 170), category: String, parent_record: u64`

### results.json shape (`RecoverResults`, dw-e2e.rs:404-415)

`volume: VolumeInfo, scan: ScanSummary, scan_ms: u128, entries: Vec<EntryResult>, ok: usize, failed: usize, recovered_bytes: u64, recovery_ms: u128, throughput_bytes_per_sec: f64`.
`EntryResult` (lines 391-402): `path: String, expect: String, outcome: String, node_path: Option<String>, sha256_match: bool, size_match: Option<bool>, recovered_bytes: u64, ms: u128, note: Option<String>`.
`outcome` values produced: `ok`, `still-present`, `not-found`, `wrong-state`, `is-directory`, `sha-mismatch`, `error`, `not-found-in-recycle`, `unknown-expect` (dw-e2e.rs:484-609). "ok" for live/deleted requires sha256 match + size match + `outcome.verified` (dw-e2e.rs:529-536).

### manifest.json shape (`E2eManifest`, testkit seed.rs:13-26)

`{ entries: [ { path: String (volume-root-relative, forward slashes), size: u64, sha256: String (hex, lowercase), expect: "live"|"deleted"|"recycle"|"gone" } ] }`. Local seed writes expect=`live`/`deleted` only (seed.rs:144-147); the Windows phases rewrite `expect` after real deletions (common.ps1:176-186, phase1.ps1:63-86, phase2.ps1:70).

Recycle expectation handling (dw-e2e.rs:546-605): original path must be gone; then any path containing `$recycle.bin` (case-insensitive, lines 561-564) whose node name starts with `$R` is recovered and sha-compared. Image vs device: the overlap-guard `source` hint is passed to `recover_file` only when the device is an image file (dw-e2e.rs:432, 517-523, 576-581).

---

## 2. IPC surface

### 2.1 Tauri shell commands — `src-tauri/src/commands.rs` (461 lines)

37 `#[tauri::command]` functions (module doc line 2: "36 ops, 37 commands — onScanProgress is a subscribe/unsubscribe pair"; the `generate_handler!` list in src-tauri/src/lib.rs:47-84 registers exactly 37). Error type for all fallible commands: `AppError`, serialized as `{kind, code, message, reasonKey}` (src-tauri/src/lib.rs:23-45). The shell delegates everything to `diskwizard-ipc`; it has no engine dependency of its own (src-tauri/Cargo.toml:29-32).

| command (line) | request | response | notes |
|---|---|---|---|
| list_devices (45-48) | — | `Vec<Device>` | |
| get_device_info (50-56) | `device_id: String` | `Device` | |
| refresh_devices (58-61) | — | `Vec<Device>` | |
| start_scan (65-72) | `params: ScanParams` | `ScanStarted {scan_id}` (74-78, camelCase) | |
| pause_scan (80-83) | `scan_id` | `()` | |
| resume_scan (85-88) | `scan_id` | `()` | |
| cancel_scan (90-93) | `scan_id` | `()` | |
| get_scan_state (95-101) | `scan_id` | `ScanState` | |
| subscribe_scan_progress (103-110) | `scan_id`, `channel: Channel<ScanProgressEvent>` | `()` | sink adapter ChannelScanSink (27-34) |
| unsubscribe_scan_progress (112-118) | `scan_id` | `()` | |
| get_result_tree (122-131) | `scan_id`, `parent_id: Option<String>`, `mode: String` | `TreePage` | |
| query_results (133-143) | `scan_id`, `filter: ResultsFilter`, `sort: SortSpec`, `page: PageSpec` | `ResultsPage` | |
| get_node_detail (145-153) | `scan_id`, `node_id` | `NodeDetail` | |
| count_results (155-163) | `scan_id`, `filter` | `u64` | |
| request_preview (167-175) | `scan_id`, `node_id` | `PreviewPayload` | |
| get_thumbnail (177-186) | `scan_id`, `node_id` | `Option<Value>` | always `None` — honest null (183-185) |
| save_session (190-197) | `scan_id`, `path: Option<String>` | `SessionMeta` | |
| list_sessions (199-202) | — | `Vec<SessionMeta>` | |
| load_session (204-211) | `path: String` | `SessionLoaded {scan_id}` (213-217) | |
| get_session_meta (219-225) | `path` | `SessionMeta` | |
| start_recovery (229-246) | `scan_id`, `selection: RecoverySelection`, `destination: String`, `options: RecoveryOptions` | `RecoveryStarted {job_id}` (248-252) | |
| cancel_recovery (254-259) | `job_id` | `()` | sets `job.cancel` AtomicBool |
| get_recovery_state (261-268) | `job_id` | `RecoveryJobInfo` | |
| get_recovery_items (270-279) | `job_id`, `offset: u64`, `limit: u64` | `Vec<RecoveryItem>` | |
| subscribe_recovery_progress (281-293) | `job_id`, `channel: Channel<RecoveryProgressEvent>` | `()` | primes new subscriber with snapshot (289-291) |
| get_recovery_report (295-302) | `job_id` | `RecoveryReport` | error until finished (results.rs:852-858) |
| get_health (306-317) | `device_id` | `DiskHealth` | always typed error `health-unavailable` (313-316) |
| dry_run_repair (319-325) | `device_id` | `RepairDryRun` | real boot/backup-DBR checks (state.rs:1102-1142) |
| apply_repair (327-339) | `device_id`, `options: Value` | `RepairedCount` | always `not-implemented` (335-338) |
| get_undo_log (347-350) | `device_id` | `Vec<RepairUndoEntry>` | always empty (349) |
| undo_repairs (352-361) | `device_id` | `RolledBack` | always `not-implemented` (357-360) |
| get_driver_status (371-381) | — | `DriverStatus` | `installed:false, running:false` + note (375-380) |
| get_app_info (383-392) | — | `AppInfo` | |
| validate_destination (394-441) | `path`, `source_device_id`, `needed_bytes: u64` | `DestinationValidation` | real probe-file + free-space check |
| pick_directory (448-451) | — | `Option<String>` | always `None` (deferred, docs/ROADMAP.md) |
| list_mount_points (453-456) | — | `Vec<MountPoint>` | |
| open_path (458-461) | `path` | `()` | explorer on Windows (state.rs:1081-1097) |

### 2.2 The `diskwizard-ipc` bridge (Tauri-free)

Public surface (crates/diskwizard-ipc/src/lib.rs:12-20): modules `dto`, `results`, `state`; re-exports `dto::*`, `RecoveryJobHandle`, `dry_run_repair`, `list_mount_points`, `open_path`, `system_free_bytes`, `AppState`, `ScanJobHandle`; error type `IpcError {code, message, reason_key}` (lib.rs:27-55) with `From<diskwizard_core::Error>` mapping every engine variant to a distinct machine code (lib.rs:57-85, e.g. `engine-parse`, `engine-torn-record`, `destination-overlap`, `device-permission`).

Ops exposed (state.rs): `AppState::register_image` (217-236), `refresh_devices` (238-245), `list_devices` (286-338), `get_device_info` (340-345), `start_scan` (355-381, spawns worker thread), `get_scan_job` (383-389), `pause_scan` (391-401), `resume_scan` (403-412), `cancel_scan` (414-427), `get_scan_state` (429-432), `subscribe_scan` (434-440), `unsubscribe_scan` (442-446), `save_session` (450-484), `load_session` (486-551), `list_sessions` (553-574), `get_session_meta` (576-586), `get_recovery_job` (590-596), `insert_recovery` (598-603); free functions `dry_run_repair` (1102-1142), `system_free_bytes` (982-1016), `list_mount_points` (1020-1077), `open_path` (1081-1097). results.rs: `query_results` (246-280), `count_results` (282-292), `get_node_detail` (294-337), `get_result_tree` (341-361), `request_preview` (472-532), `start_recovery` (554-628), `node_dto` (50-98).

Device enumeration (state.rs:66-120): Windows probes `\\.\PhysicalDrive0..31` (raw.rs:377-393, PHYSICAL_DRIVE_PROBE_COUNT=32 at raw.rs:58); every access-denied probe collected, and all-denied → typed `device-permission` error, "never a silent empty list" (state.rs:108-118). Non-Windows: empty list (66-76, honest platform state).

### 2.3 Streaming / progress / pause / cancel

- **Channel/event types**: `ScanProgressEvent` (dto.rs:66-84) and `RecoveryProgressEvent` (dto.rs:276-291) — the ONLY event types. The Tauri shell adapts `tauri::ipc::Channel<T>` into the bridge's sink traits `ScanProgressSink` / `RecoverySink` (ipc lib.rs:97-104; adapters commands.rs:27-41). "Channels … not events, not polling" (src-tauri/src/lib.rs:7-9).
- **ScanProgressEvent fields** (dto.rs:66-84): `scan_id, status, stage: String, stage_progress: f64, overall_progress: f64, bytes_scanned: u64, bytes_total: u64, files_found: u64, data_found_bytes: u64, errors: u64, bad_sector_map: Vec<BadSectorRange{start_byte,size_bytes}> (58-63), eta_seconds: Option<f64>, throughput_bytes_per_second: f64, recoverable_during_scan: bool, device_connected: bool, current_path: Option<String>`.
- **Cadence**: the engine emits `ScanProgress` every `PROGRESS_INTERVAL_RECORDS = 128` records or at the final record (scan/mod.rs:23, 170-177); every engine progress callback triggers an IPC `broadcast_progress` to all sinks (state.rs:884). Node callbacks update counters (files_found, data_found_bytes, current_path, throughput — state.rs:856-872) but do not broadcast; `get_scan_state` polling reads the same snapshot (state.rs:787-798). Note the scan/mod.rs:5-7 doc cites sectorforge's 200 ms / 2000-row batching as a reference and says "the IPC boundary applies the batching" — no time-based throttle exists in the IPC today; the effective throttle is the 128-record engine interval.
- **Stages**: `volume-analysis` (weight 0.04, state.rs:824, 851-853), `quick-index` (0.80, the MFT walk — overall = `0.04 + 0.80*fraction` clamped ≤ 0.84, state.rs:848, 876), `tree-build` (0.16, state.rs:909-911), `done` (959). The reference's deep-walk/carve stages are deferred (state.rs:851-853 comment).
- **Statuses** (ScanState.status, dto.rs:93): `starting`, `running`, `resuming`, `pausing`, `paused`, `cancelled`, `completed`, `failed` (set at state.rs:824, 398, 409, 905, 931, 948).
- **Pause**: `pause_scan` requires status running/resuming (else typed `scan-not-running`, state.rs:391-396) and sets `ScanControl.pause` (AtomicBool, scan/mod.rs:85-94). The engine loop spins at 25 ms sleep while paused (scan/mod.rs:120-122). **Cancel**: sets `cancel` and clears `pause` so a paused scan can still be stopped (state.rs:423-426); engine breaks the loop and marks `summary.cancelled` (scan/mod.rs:123-126); partial results are preserved and a cancelled scan still auto-saves its session (state.rs:904-906, 973-976).
- **Subscribe**: weak-arc sink list; subscribe primes the fresh subscriber by broadcasting the current snapshot (state.rs:434-440); broadcast snapshots live sinks under the lock and sends outside it (state.rs:734-747).
- **Recovery events**: one broadcast after every item (results.rs:768-770) plus final (801). `RecoveryProgressEvent` fields (dto.rs:276-291): `job_id, status, overall_progress, current_file, current_file_progress, completed_count, failed_count, skipped_count, total_count, throughput_bytes_per_second, verifying, eta_seconds`. NOTE (honest gaps): in both `snapshot_progress` (results.rs:860-880) and `broadcast_recovery` (results.rs:901-926) the fields `failed_count`, `skipped_count`, `current_file`, `current_file_progress`, `verifying`, `eta_seconds` are hard-coded `0 / None / false` (results.rs:870-878, 911-923) — the DTO carries them but the worker never populates per-item failure counts or current-file identity.
- **Recovery cancel**: `cancel_recovery` sets the job's `AtomicBool` (commands.rs:254-259); worker checks it per item (results.rs:660-662); terminal status `cancelled` (0 bytes written) or `completed-partial` (some bytes or any failure) (results.rs:772-782).

---

## 3. Scan modes

**Exactly one scan mode exists: the quick scan (MFT walk).** `quick_scan` is the only public scan function (scan/mod.rs:104-181; lib.rs public API = modules only, crates/diskwizard-core/src/lib.rs:8-16). It walks records `0..mft.total_records` (scan/mod.rs:117), applies USA fixup (142), skips all-zero unused slots (137-141), classifies torn (142-146) and corrupt/unused parse failures (148-163), streams `FileNode`s and 128-record progress, then the CALLER rebuilds paths via `build_paths` (349-387; orphan→`Lost Files/…`, cycles→`Lost Files/Cycle`, MAX_DEPTH 128 at line 350).

**There is NO deep scan, NO raw-sector orphan-record scan, and NO carving.** Concretely:

- `Stage` enum has a `Deep` variant (scan/mod.rs:57-60) but `Stage::Deep` is never constructed anywhere in the workspace (only construction is `Stage::Quick`, scan/mod.rs:172) — a declared-but-dead variant.
- The IPC result tree has a `raw` branch that is deliberately an empty page: "Raw-origin nodes come from the deep scan (deferred … never fabricated entries)" (results.rs:351-360).
- `Stage::Deep`-style functionality is ROADMAP item 1: "Deep scan. Scope: raw-sector scan for orphaned FILE records … merged with quick scan … checkpointed in the .rsf session format" (docs/ROADMAP.md:54-60).
- Carving: only a placeholder signature registry `classify::sniff` (png/jpeg/pdf/zip magic, classify/mod.rs:31-44) — "Full carving … is deferred" (docs/ROADMAP.md:83-86).
- Other deferred modes/none-existents: no SMART/health (typed error, commands.rs:313-316), no repair write path (commands.rs:335-338), no thumbnails (183-185), no native folder picker (448-451), no $ATTRIBUTE_LIST following (extension records skipped at scan/mod.rs:189-193; entry decoding exists and is unit-tested, mft.rs:31-66), no other filesystems (docs/ROADMAP.md "Deferred explicitly" section).

---

## 4. Output formats

**Engine `FileNode`** (scan/mod.rs:26-47, serde snake_case, Serialize+Deserialize): `record: u64, sequence: u16, parent_record: u64, name: String, is_directory: bool, deleted: bool, size: u64, initialized: u64, runs: Option<Vec<DataRun>>, resident: Option<(usize,u32)>, times: FileTimes {created, modified, mft_modified, accessed: Option<i64> unix-millis} (filename.rs:17-22), confidence: Confidence, category: String`. `DataRun` (runlist.rs:25-31): `vcn: u64, lcn: Option<u64> (None = sparse), clusters: u64`.

**`RecoveryOutcome`** (recover/mod.rs:15-21): `path: String, bytes: u64, sha256: String (hex), verified: bool`.

**Session file `.rsf`** (state.rs:608-624): JSON (pretty, state.rs:479), `SessionFile { version: u32 (=1), meta: SessionMeta, params: ScanParams, nodes: Vec<FileNode>, paths: BTreeMap<u64,String> }`. Mixed casing is intentional and frozen (state.rs:608-616): `meta`/`params` are bridge DTOs (camelCase); `nodes` keep engine snake_case. `SessionMeta` (dto.rs:230-240): `id, file_name, saved_at: ISO-8601, target_label, files_found: u64, data_found_bytes: u64, completed: bool`. Written by `save_session` (state.rs:450-484); auto-saved on completion/cancel as `auto_<target>_<timestamp>.rsf` in the app-data sessions dir (state.rs:452-458, 973-976); load enforces version 1 (state.rs:502-507) and rebuilds the DTO index (514-537). NO hashes are stored per node in the session — sha256 exists only in the manifest/testkit and in `RecoveryOutcome`/`RecoveryItem.error`-less flow.

**IPC result DTOs** (dto.rs, all camelCase):
- `ResultNode` (113-130): `id ("mft-<record>"), scan_id, kind ('file'|'directory'), name, path: Option<String>, size_bytes, modified_at: Option<ISO>, extension, category: Option<String>, confidence: String, origin ('existing'|'deleted'), child_count, thumbnail_available (always false), parent_id, attributes: BTreeMap<String,String` (keys: `mftRecord`, `deleted`, `resident`, `dataRuns` — results.rs:51-68)`.
- `ResultsPage` (183-192): `nodes, total, total_bytes, offset, page_size, elapsed_ms`.
- `NodeDetail` (194-204): `node, full_physical_path, created_at, accessed_at, confidence_reason, bad_sectors_overlap (always false, results.rs:334), cluster_count: Option<u64> (sum of run clusters, results.rs:311-315)`.
- `TreePage`/`TreeNode` (132-151): `nodes, parent_has_more`; `id, parent_id, label, icon ('directory'|'category'), child_count, file_count, size_bytes, origin, special`.
- `PreviewPayload` (208-226, tagged enum `kind`): `Hex {bytes, total_size, base_offset}` | `Text {text, encoding, total_size, truncated}`; caps: preview max 256 KiB (results.rs:16), text/hex payload 64 KiB (513-531).
- `RecoveryItem` (265-274): `node_id, name, size_bytes, state ('pending'|'running'|'done'|'failed'|'skipped'), error: Option<FailureInfo>, saved_as`.
- `RecoveryReport` (293-307): `job_id, status, started_at, finished_at, succeeded/failed/skipped: Vec<RecoveryItem>, total_bytes_written, verified (always true today, results.rs:795), processed_total, truncated_item_lists`; item lists capped at 500 (REPORT_ITEM_CAP, results.rs:17; 729-738, 815-820).
- `FailureInfo` (99-108): `code, reason_key, message` — message carries the engine's own text (audit B-1/B-2 fix).

**Categories**: engine values from `classify::category` (classify/mod.rs:7-24): `images, video, audio, documents, archives, applications, no-extension, other`; IPC maps to contract ids `graphics, video, audio, document, archive`, everything else → `other` (results.rs:20-29 — note `applications` and `no-extension` both land in `other`).

**Timestamps**: NTFS 100ns→unix-millis (ntfs/mod.rs:35-43); ISO-8601 rendering chrono-free (ipc lib.rs:130-152, second+ms precision, tested lib.rs:166-182); `modified_at` from $STANDARD_INFORMATION with $FILE_NAME fallback (scan/mod.rs:265-267).

dw-e2e's own JSON shapes are in §1.

---

## 5. Metrics currently instrumented

Engine level:
- `ScanSummary.elapsed_ms` (scan/mod.rs:79, computed 179) + counts (70-80).
- `ScanProgress {stage, records_done, records_total, fraction}` (scan/mod.rs:62-68).
- Recovery: per-file ms (`EntryResult.ms`, dw-e2e.rs:611), `RecoveryOutcome.bytes`, sha256, post-write re-read verification (recover/mod.rs:167-181).

IPC scan job (`ScanProgressEvent`, computed in state.rs):
- `bytes_total`: initially the registered volume size hint (state.rs:819, 822), then `boot.total_sectors * boot.bytes_per_sector` (state.rs:846).
- `bytes_scanned = records_done * record_size_hint` where `record_size_hint = 1024` **hard-coded** (state.rs:818, 877) — see mislabel note below.
- `files_found` / `data_found_bytes` accumulate per node (state.rs:864-867; files only for non-directories).
- `errors = summary.corrupt + summary.torn` (state.rs:901).
- `throughput_bytes_per_second = bytes_scanned / elapsed` (state.rs:869-870) — derived from the same estimated bytes_scanned, updated inside on_node.
- `eta_seconds = (elapsed / fraction) * (1 - fraction)` gated to elapsed > 0.05 s and fraction > 0.02 (state.rs:879-882).
- On completion `bytes_scanned` is snapped to `bytes_total` (state.rs:902).
- `bad_sector_map`: always empty — no bad-sector tracking exists (only the DTO field, dto.rs:78).
- Recovery job: `bytes_written` (AtomicU64, results.rs:742), `processed` (768), throughput `bytes/elapsed` (results.rs:917-921); report totals (786-798).

dw-e2e: `scan_ms`, `records_per_sec = total_records / seconds` (dw-e2e.rs:327-331), `recovery_ms`, `recovered_bytes`, `throughput_bytes_per_sec` (dw-e2e.rs:614-631), per-entry `ms`.

**Mislabel status (prior audit: "bytesScanned = records×1024 mislabeled as sectors")**: the sector mislabel is GONE — the field is now `bytes_scanned` and `bytes_total` is in bytes (state.rs:846, 877). Remaining imprecision, verified: (a) the multiplier is a hard-coded 1024 hint, not the actual `volume.boot.record_size` which is available but unused (state.rs:818 vs dw-e2e.rs:127 which does read `vol.boot.record_size`); (b) semantically it measures MFT-record bytes walked, not data-extent bytes; (c) it is force-completed to `bytes_total` at the end (state.rs:902), so end-state bytes_scanned equals volume size even though the quick scan never reads the data area; (d) `RecoveryProgressEvent.failed_count/skipped_count/current_file/verifying/eta` are never populated (results.rs:870-878, 911-923, §2.3).

---

## 6. Existing tests and fixtures

### 6.1 Per-crate test inventory (counts verified by grep of `#[test]`)

**diskwizard-core** — 34 unit tests inline + 7 integration tests:
- `src/ntfs/runlist.rs` (8): LE multi-byte fields, sign-extension, negative deltas, sparse runs, physical_offset mapping, bad field sizes (runlist.rs:166-254).
- `src/device/mod.rs` (6): AlignedBuf alignment, access-denied classification, fully-denied signature, image-device bounds, `clamped_read` regression over >1 MiB spans + error propagation (device/mod.rs:309-465; the zero-fill-tail regression case at 416-441).
- `src/ntfs/boot.rs` (4): valid boot, wrong OEM, bogus record size, positive clusters-per-record (boot.rs:97-151).
- `src/ntfs/record.rs` (4): fixup restores originals, torn rejected, header/magic validation, bad USA count (record.rs:105-164).
- `src/ntfs/attribute.rs` (3): resident decodes, overrun rejected, non-resident header decodes (attribute.rs:172-257).
- `src/ntfs/filename.rs` (3): name/parent/namespace parse, Win32-over-DOS choice, truncated name rejected (filename.rs:94-137).
- `src/partitions.rs` (3): MBR entry + NTFS boot probe, GPT entry + probe, non-MBR rejected not guessed (partitions.rs:219-341).
- `src/ntfs/mft.rs` (1): $ATTRIBUTE_LIST entry decode + bounds (mft.rs:184-211).
- `src/classify/mod.rs` (1): categories + magic (classify/mod.rs:42-55).
- `src/recover/mod.rs` (1): sanitize_name (recover/mod.rs:190-197).
- `tests/seeded_image.rs` (7): quick_scan finds live+deleted w/ monotonic progress (59-101); tree paths (103-115); torn record skipped-not-swallowed (117-143); cancellation preserves partial results (145-165); recovery roundtrip byte-identical + collision naming (167-213); **deleted_file_with_zeroed_initialized_size_recovers_fully** — the real-Windows regression for the initialized_size budget bug (215-281); deleted-with-intact-extents recovery (283-310).
- Fuzz (cargo-fuzz, excluded from workspace, Cargo.toml:3-5): `fuzz_mft_record` (fixup+header on 1024-byte inputs), `fuzz_attribute` (iterate), `fuzz_runlist` (decode) — crash/panic/loop guards only (crates/diskwizard-core/fuzz/fuzz_targets/*.rs).

**diskwizard-ipc** — 1 unit test (`iso8601` known instants, lib.rs:163-183) + `tests/bridge.rs` (8): monotonic streamed progress + completion (51-83); honest pause/resume/cancel state machine on a finished scan (85-103); filter/sort/tree/detail (105-178); text/hex preview + bounds + directory refusal (180-241); session save/list/load roundtrip + corrupt-session failure (243-299); exact wire shapes vs the TS contract (`nodeIds`/`nodeIds` camelCase, 301-328); recover-all byte-identical vs manifest (330-402); collision skip/overwrite policies (404-491).

**diskwizard-testkit** — no tests itself; it is the fixture factory (below) + the dw-e2e runner + windows-e2e scripts.

**UI** — `ui/tests/` holds 22 vitest files (connector-mock, i18n-parity, reference-surfaces, confidence-pill, dialog-choreography, theme-snapshot, …) run by `pnpm --dir ui test` in e2e.yml; the worklog claims 145 tests green (worklog.md:162) — OPEN: not executed in this audit.

**src-tauri** — no tests of its own; e2e.yml compiles the whole workspace (`cargo test --workspace`).

### 6.2 Seed model (`crates/diskwizard-testkit/src/lib.rs` + `src/seed.rs`)

`build(&[SeedFile]) -> SeededImage {image, manifest, total_clusters, record_size, mft_lcn}` (lib.rs:254-470). What it can synthesize:
- **File mix**: arbitrary list; `SeedFile {name, size, resident, deleted, fragments}` (lib.rs:17-23). Resident data in-record (limit 400 B, lib.rs:389); non-resident via runlists. Deterministic content PRNG xorshift64* keyed by record number (lib.rs:65-81) → manifest sha256 is ground truth.
- **Fragmentation**: `fragments: 2` splits clusters into two runs placed apart (first fragments sequential, second fragments after all firsts — "true fragmentation", lib.rs:270-299). No >2-fragment files, no interleaving.
- **Deletion**: on-disk-state surgery — in-use flag cleared + clusters freed in $Bitmap; data extents left intact (lib.rs:396-397, 448-459, doc 7-12). Limitation documented: $LogFile etc. not replayed (lib.rs:7-12).
- **Metadata records**: $MFT (with own runlist), $MFTMirr (first 4 records duplicated, lib.rs:431-434), $LogFile, $Volume, $AttrDef, root ".", $Bitmap (typed 0xB0 attr, lib.rs:192-204) — records 0..6, files from record 7 (lib.rs:257, 312-380, 384).
- **Geometry**: fixed 512 B sectors / 1-sector clusters / 1024 B records (lib.rs:255-256) — NOT parameterizable: no cluster-size variation, no 4K-sector volumes, no GPT seed (local), no MFT record straddling, no $ATTRIBUTE_LIST/extension records, no compressed/sparse/encrypted attributes, no multi-cluster $Bitmap beyond 8 clusters (lib.rs:264-266, 300-304).
- Runlist encoder writes little-endian minimal fields with sign-bit reservation (lib.rs:83-118) — matching the real format after the endianness fix (runlist.rs:10-18).
- `seed.rs` local e2e set (11 files: 3 resident tinies incl. 1-byte, 780 B–5 MB non-resident docs/images/media, one 2-fragment file, 2 deleted — seed.rs:49-129) wrapped in an MBR (type 0x07 @ LBA 1, seed.rs:30-44) + manifest.

### 6.3 Windows device-e2e phases (`crates/diskwizard-testkit/windows-e2e/`, driven by .github/workflows/device-e2e.yml)

- **common.ps1** (186 lines): diskpart wrapper `Invoke-DwDiskpart` (12-19); VHD discovery by BusType 'File Backed Virtual' (21-31); `New-DwVhd` — **fixed-size VHD via `create vdisk … type=fixed` + attach** (56-60), Initialize-Disk MBR/GPT (62-64), New-Partition + `Format-Volume NTFS` label DWDATA (65-66); **TRIM disable `fsutil behavior set disabledeletenotify 1` before any deletion** with the full root-cause comment (41-52); mount/dismount (71-87); `New-DwSeedFile` (deterministic random bytes, measured sha, 89-120); `New-DwFragSet` — N files written round-robin in 1 MiB chunks so NTFS interleaves extents (real multi-run fragmentation, 122-163); manifest read/write + `Set-DwExpect` (165-186).
- **phase1.ps1** (MBR VHD, 768 MB per device-e2e.yml): seeds 14 entries across folders (docs/, photos/, media/, trash/ — 25-41); deletions in a documented ORDER (recycle FIRST so its new $R/$I MFT records cannot steal freed records from the later permanent deletes, 43-51): recycle-bin delete via Microsoft.VisualBasic FileIO with an honest permanent-delete fallback if the API is unavailable (52-72); permanent delete (74-77); whole-folder `media/` delete (78-82); second permanent delete (84-86); **Write-VolumeCache flush before raw reads** (90-98); then `dw-e2e plan/scan/recover` against `\\.\PhysicalDriveN` with exit-code-enforced expectations (100-110); $Recycle.Bin $R-twin check (112-114).
- **phase2.ps1** (GPT VHD, 512 MB): seeds 7 entries incl. a frag pair and `crash-target.bin` (26-35); scan #1 attached (47-49); **locates the target's MFT record number using the engine's own scan output** (51-54); detaches, overwrites exactly that record with 0xEE garbage through the VHD file at `partition_offset + mft_byte_offset + record*record_size` (fixed VHD = linear bytes, 56-68); marks it `gone` (70-71); re-attaches (disk number may differ, 73-76), scans and recovers survivors — target proven gone, survivors byte-identical (77-82).
- **phase3.ps1**: re-attaches the phase-2 GPT VHD, **quick-formats** the volume with Format-Volume (no -Full, 22-30), flushes (32-36), scans the fresh volume (37-39), and asserts **zero phantom user files** (nodes whose path is not `$*` / `System Volume Information*`, 47-55); deletes the VHD (57-58). Recovery of pre-format data is explicitly deferred to deep scan (module doc 1-4).
- **selfcheck.ps1**: on every device-e2e run, `dw-e2e seed` then plan/scan/recover through the `\\?\` raw-file path — the regression guard for the ReadFile-pointer bug (run 46498702569: probe(0) advanced the handle pointer; engine now seeks before every read, raw.rs:177-194; selfcheck.ps1:1-30).

Workflows: **ci.yml** (Linux + Windows: fmt --check, clippy -D warnings, cargo test, release build; Linux adds cargo-deny), **e2e.yml** (Windows: UI typecheck+test, VITE_CONNECTOR=tauri UI build, `cargo test --workspace`, full release build, elevation-manifest assertion, artifact upload), **device-e2e.yml** (Windows, 45 min timeout: rustfmt/clippy components, build dw-e2e release, selfcheck → phase1 → phase2 → phase3, always-upload results), **fuzz.yml** (nightly + cargo-fuzz 0.13.2, 3 targets × 60 s).

---

## 7. Recovery path and the zero-fill failure

### 7.1 How recover works

`recover_file(volume, node, dest_dir, source)` (recover/mod.rs:146-188): refuses directories (152-154); overlap guard via canonical-path equality (26-35, 155); creates dest dir; collision-free naming `name (2).…(9999)` (56-69, 158); writes through a temp file `.dwtmp-5-<record>` then atomic rename (159-166); **post-write verification** re-reads the written file and compares SHA-256 + byte count (167-181). `read_data` (72-142):

- **Resident $DATA**: re-reads the MFT record (bytes are not retained after scan), re-applies fixup, re-iterates attributes, writes the resident content (87-110). Resident deleted files survive because the MFT record bytes persist.
- **Non-resident $DATA**: budget = `node.size` (line 86 — the $DATA `real_size`), then walks `node.runs` and for each run reads `want = min(run.clusters * cluster_size, remaining)` bytes at `phys = lcn * cluster_size` through `volume.device` (which is the `OffsetDevice` adding the partition base, device/mod.rs:216-224) (112-140).
- How the runs got there (deleted records included): during scan, `node_from_record` iterates the record's attributes; for the unnamed non-resident $DATA it decodes the runlist with `runlist::decode` (scan/mod.rs:242-246, `.ok()` — a decode failure yields `runs = None` and the file is then NOT listed at all, scan/mod.rs:260-262), records `size = nr.real_size`, `initialized = nr.initialized_size`, `sparse = nr.sparse` (247-249). `decode` (runlist.rs:45-124) reads little-endian length/offset fields, sign-extends the delta from the top bit, accumulates absolute LCNs, treats offset-field-size 0 as a sparse run (`lcn = None`, runlist.rs:79-81, 108-113), and errors on negative LCN / overflow / missing terminator / >16 384 runs (23, 95-121).

### 7.2 The known-failure signature and where zeros can enter

Known-failure context (task brief): on real NTFS VHDs, deleted files recover at correct SIZE but 100% ZERO bytes; live and recycle-bin files recover fine. Size comes from the MFT record's `real_size` (scan/mod.rs:247) which survives deletion, so "correct size" is expected; the zeros are the data path. Verified candidate sites:

1. **VHD TRIM/UNMAP — the documented root cause (environmental, not engine code).** common.ps1:41-52: the runner's NTFS sends UNMAP for freed clusters, the fixed-VHD stack deallocates those pages in the backing file, and every deleted file's extents read back as zeros — "proven in the phase-1 artifact of run 46529066159 (every deleted non-resident file recovered as exactly-sized zero buffers while every live file was byte-identical; the resident 100 B file survived because resident data lives in the MFT record)". The harness now disables it with `fsutil behavior set disabledeletenotify 1` (common.ps1:50) at commit b27fb7e. This exactly matches the signature: freed (=deleted) extents zeroed, live/recycle (still-allocated) extents intact, resident deleted files intact. `fsutil behavior set` is a global Windows setting — OPEN: whether it takes effect for the volume's lifetime on the runner (the script verifies via `query` and logs it, common.ps1:51-52); OPEN: no in-repo evidence of a green device-e2e run after b27fb7e.
2. **Sparse-run zero-fill — the only unconditional zero-fill in the engine** (recover/mod.rs:131-137): a run whose decoded `lcn` is `None` writes `vec![0u8; want]`. Reachable if a deleted record's runlist contains an offset-field-size-0 header (runlist.rs:79-81). Windows does not convert deleted files to sparse on deletion, so on real volumes this is a shape to rule out, not the observed cause; on a mis-decoded runlist it would produce zeros-at-correct-size silently (no error is raised).
3. **Zero-initialized read buffer** (recover/mod.rs:126): `chunk = vec![0u8; want]` before `read_at`. A silently short/no-op `read_at` would leave zeros with `Ok(())`. This path is guarded by contract today: `Device::read_at` "Never zero-fills silently: short reads and dead sectors surface as errors" (device/mod.rs:71-74); `RawDevice::aligned_read` errors on short reads (raw.rs:198-206) and always seeks before reading (raw.rs:177-194); `clamped_read` writes every byte of `buf` exactly once or errors (device/mod.rs:246-307, regression-tested 416-441 — the historical exact-scratch-multiple silent zero-fill tail bug, worklog.md:182). So an in-device silent zero-fill is a FIXED historical class (audit D / run 46513579975), not current behavior.
4. **Ruled-out lookalikes (fixed, distinct signatures):**
   - `initialized_size` budgeting produced **0-byte** files (empty), not zeros-at-size: Windows zeroes $DATA initialized_size on deleted records (run 46526525092); budget switched to `real_size` at b85f473 (recover/mod.rs:79-86 comment; FileNode.initialized doc scan/mod.rs:34-41; regression test seeded_image.rs:215-281).
   - Volume-cache incoherence produced a stale/16-record MFT (run 46524023960), fixed by Write-VolumeCache flushes (phase1.ps1:90-98, phase2.ps1:38-45) — scanning state, not zero data.
   - The runlist big-endian bug (77d7100) failed the whole scan ("negative absolute LCN", runlist.rs:10-18), not zero files.
5. **Mis-mapped LCNs** would read wrong (possibly zero) clusters at the right size, but the same mapping recovers live files correctly through the identical code path (recover/mod.rs:117-140 is deleted-agnostic), so a systematic deleted-only LCN error in `decode` is not supported by the evidence; the deleted-vs-live difference is allocation state (TRIM), not mapping.

Where the failure surfaces in validation: `dw-e2e recover` marks the entry `sha-mismatch` (dw-e2e.rs:529-536) — recovered_bytes and size_match both correct, sha256 differs; post-write `verified` is also true (source hash == written hash, both of the zero buffer) — i.e. the engine's own verification cannot distinguish "recovered zeros faithfully" from "recovered real data"; only the manifest hash can (dw-e2e.rs:528).

---

## 8. Confidence / grading

- **Engine** `Confidence` enum: `High | Medium | Low` (scan/mod.rs:49-54). Computed per record: in-use → `High` (scan/mod.rs:268-271); deleted → `confidence_for` (297-329): resident → High ("data is in the MFT record itself", 303-305); sparse flag → Low (306-308); no runs → Medium; with $Bitmap `free_ratio` over the runs (bitmap.rs:86-103): all-extents-free → High, ≥ half free → Medium, else Low; no bitmap loaded → Medium. Rationale: "extent viability against $Bitmap" (scan/mod.rs:294-296).
- **dw-e2e** emits lowercase debug strings `"high"/"medium"/"low"` (dw-e2e.rs:170).
- **IPC grade mapping** (results.rs:31-40): `size == 0` → `"poor"`; High → `"good"`, Medium → `"fair"`, Low → `"poor"`. The contract/sort vocabulary includes `"excellent"` (dto.rs:124 comment; confidence_rank results.rs:204-212) but **nothing in the engine can produce "excellent"** — the best achievable grade is "good".
- `confidence_reason` (NodeDetail, results.rs:316-327): strings like "MFT record N with K data run(s); extents checked against $Bitmap" or "resident data (N bytes) inside MFT record M".
- No confidence exists on `RecoveryItem`/`RecoveryReport` (dto.rs:265-307) — recovery outcomes carry state/error only.

---

## 9. Windows elevation contract

- **Manifest**: `src-tauri/windows-app-manifest.xml` — `<requestedExecutionLevel level="requireAdministrator" uiAccess="false"/>` (line 28) plus a Common-Controls v6 dependency (lines 13-24). The header comment (lines 3-15) states the contract: raw `\\.\PhysicalDriveN` enumeration is the entry point, "7 of the 37 connector commands" need it, one UAC prompt at launch, no other elevation point (no runas, no retry loops), and access-denied at the boundary is a typed `device-permission` error, never a silent empty device list.
- **Embedding**: `src-tauri/build.rs` passes the manifest to `tauri_build` via `WindowsAttributes::app_manifest(include_str!("windows-app-manifest.xml"))` (build.rs:3-10).
- **CI verification**: e2e.yml step "Elevation manifest is embedded (ADR 0002)" builds the workspace release then asserts `Select-String -Path 'target\release\diskwizard.exe' -Pattern 'requireAdministrator' -SimpleMatch -Quiet` and throws "the elevation contract regressed" on miss (e2e.yml, step after `cargo build --release --workspace`).
- **Boundary behavior**: `CreateFileW` GENERIC_READ, share-read|write, buffered (raw.rs:98-108); `ACCESS_DENIED_HRESULT = 0x80070005` classification (device/mod.rs:34-39, unit-tested 324-332); every-denied enumeration → typed `device-permission` IpcError with i18n key `errors.devicePermission` (state.rs:108-118, ipc lib.rs:77-81). Decision record: docs/ADR/0002-privilege-model.md (commit 5ed9ded).

---

## Appendix: what does NOT exist (verified absences)

- No deep scan / raw-sector orphan scan / carving / signature validators beyond `classify::sniff` (§3).
- No $ATTRIBUTE_LIST following (extension records skipped, scan/mod.rs:189-193); no compressed/encrypted $DATA decoding (flags parsed, attribute.rs:153-155, but sparse→Low confidence and no decompression).
- No bad-sector tracking (`bad_sector_map` always empty, state.rs:665/763); no SMART; no repair write path; no thumbnails; no native folder picker; no driver.
- No EBR/extended-partition support (partitions.rs:89-93); no non-NTFS filesystems.
- No per-item recovery failure counts in progress events (§5); no "excellent" confidence grade (§8).
- Session format has no per-node hashes; recovery jobs are in-memory only (not persisted in `.rsf`).
- dw-e2e module doc omits the `seed` subcommand it implements (§1).
- OPEN: post-b27fb7e device-e2e status (green run evidence) not present in the repo; OPEN: UI "145 tests" count not re-run here.
