# PRODUCT-STATE — DiskWizard Phase-0 product-state sheet

Agent A (read-only survey), 2026-12-02. This sheet was produced by surveying
every source file end to end: crates/diskwizard-core/src/**, crates/diskwizard-ipc/src/**
(+ tests + bin), crates/diskwizard-testkit/src/**, src-tauri/src/**, ui/src/**
(app, components, connector, features, hooks, i18n, lib, queries, stores,
theme, workers), ui/tests + ui/e2e, tests/bench, .github/workflows, Cargo.toml,
rust-toolchain.toml, ui/package.json, src-tauri/tauri.conf.json. Every claim
cites `file:line` from code read in this session. This file replaces the
earlier port-session sheet (prior file, 1177 lines, refresh agent P era).

Repo: Tauri 2 + Rust disk-recovery app (NTFS-first, Windows-target). Workspace
version 0.1.0 (Cargo.toml:10), rust-toolchain pin 1.100.1 (rust-toolchain.toml:7).
UI package "recovery-wizard-ui" v0.3.4 (ui/package.json:4). Tauri app
"DiskWizard" 0.1.0, identifier com.heicfast.diskwizard, NSIS bundle
(src-tauri/tauri.conf.json:3-24). Workspace members: core, ipc, testkit,
src-tauri; default-members exclude src-tauri (Linux CI cannot build webkit2gtk)
(Cargo.toml:5-12). fuzz/ excluded (nightly) (Cargo.toml:3-5).

---

## 1. Module inventory (what each module actually does, from the code)

### crates/diskwizard-core — pure-Rust NTFS engine (src/lib.rs:8-16)

| Module (lines) | What it does |
| --- | --- |
| `error.rs` (63) | Typed `Error` enum: Io, Cancelled, Parse{context,offset}, Runlist{context,offset}, TornRecord, Device{context,offset}, DestinationOverlapsSource, PermissionDenied, Windows{code,message}, Limit; constructors enforce the variant discipline (error.rs:12-41). |
| `device/mod.rs` (465) | `Device` trait; `ImageDevice` file-backed (mod.rs:80-101); `OffsetDevice` partition-window device (mod.rs:178-206); `ACCESS_DENIED_HRESULT`/`is_access_denied` elevation classification (mod.rs:42-54); `DeviceEnumeration.fully_denied()` (mod.rs:61-77). |
| `device/raw.rs` (406, cfg windows) | `\\.\PhysicalDriveN` via CreateFileW GENERIC_READ + FILE_SHARE_READ\|WRITE; geometry IOCTLs (logical/physical sector, size) with GetFileSizeEx fallback; sector-aligned transfers, seek-before-read; every Win32 failure → `Error::Windows` with HRESULT (raw.rs:1-26). |
| `partitions.rs` (953) | MBR + EBR extended chains (cap 50 sectors) + GPT (header CRC32 0xEDB88320, 128-entry clamp, backup-GPT detection); `probe_ntfs` boot probe is the authoritative NTFS detector; `with_ntfs_probes` annotates entries (partitions.rs:1-49). |
| `ntfs/mod.rs` (98) | `NtfsVolume::open` facade over any Device (mod.rs:76-83); record-number masking; NTFS→Unix millis; LE readers. |
| `ntfs/boot.rs` (151) | BootSector/BPB parse (`parse`, boot.rs:45): sector/cluster sizes, MFT LCN, totals. |
| `ntfs/record.rs` (298) | MFT record header + USA fixup; `validate_and_fixup` rejects implausible header/attribute walk, tolerates USN mismatch when the walk validates (record.rs:1-8). |
| `ntfs/attribute.rs` (365) | Resident/non-resident attribute layouts (`AttrData`, `Attribute`, `Resident`); decodes only what is in the record. |
| `ntfs/runlist.rs` (254) | Runlist decode: LE length/offset fields, sign-extended LCN deltas, sparse runs, bounded (runlist.rs:1-6). |
| `ntfs/filename.rs` (218) | `$FILE_NAME` (0x30): parent ref, 4 timestamps, namespaces, UTF-16LE name. |
| `ntfs/metafiles.rs` (107) | Metafile identification: hidden+system flags AND name-match against the metafile table (metafiles.rs:1-8). |
| `ntfs/mft.rs` (559) | `$MFT` bootstrap (record 0 at mft_lcn×cluster; $MFTMirr fallback), extent-addressed `read_record`/`read_record_with_mirr` (mft.rs:354-414), `parse_attr_list` $ATTRIBUTE_LIST chains (mft.rs:56). |
| `ntfs/bitmap.rs` (288) | `$Bitmap` `ClusterBitmap` (allocated_count, is_allocated, free_ratio — deleted viability) + `ClaimMap` secondary live-extent claim layer (bitmap.rs:17-284). |
| `ntfs/lznt1.rs` (536) | LZNT1 decompressor for compressed $DATA read-through (lznt1.rs:1-8). |
| `ntfs/volume_check.rs` (609) | Repair verdict surfaces: `strict_dbr_validate` (boot.rs-level), `loose_ntfs_recognize`, `check_volume` 6-step, `check_mft_assessment`, `total_sectors_from_bitmap`, `is_valid_root_dir` (volume_check.rs:82-380). |
| `scan/mod.rs` (679) | `quick_scan` MFT walk: streams `FileNode`s via callbacks; pause-hold loop (25 ms poll) with cancel-wins (mod.rs:171-183); zero-slot records counted unused, corrupt/torn accounted; deleted detection + Confidence via $Bitmap/ClaimMap; monotonic progress every 128 records (`PROGRESS_INTERVAL_RECORDS`, mod.rs:38); `build_paths` orphan/cycle-safe tree reconstruction; `ScanControl` atomics; `ScanSummary{corrupt,unused,destroyed,torn,cancelled,elapsed_ms}`. `FileNode` carries record, times, size, initialized (documented as NOT the extraction budget), runs, resident, compressed, compression_unit, confidence, category, recycled (mod.rs:43-95). |
| `scan/recycle.rs` (431) | Recycle flow: `$I` reader (version 1/2, dynamic UTF-16 path), `$I`/`$R` twin pairing, original-name restore onto the $R twin, consumed-`$I` drop (recycle.rs:1-13). |
| `recover/mod.rs` (261) | `read_data` extent reader (fragmented/resident/sparse/LZNT1 compressed, mod.rs:72); `recover_file` writer: `sanitize_name` (mod.rs:38), collision-free naming, atomic rename, post-write SHA-256; destination-overlap canonical-path guard (mod.rs:17-46); `RecoveryOutcome{path,bytes,sha256,verified}`. |
| `classify/mod.rs` (664) + `classify/filefilter_pairs.rs` (373) | FileFilter.xml port: 1,481 extensions / 8 categories (`category`, mod.rs:77); junk lists `JUNK_FOLDERS`/`JUNK_FILES`/`JUNK_FOLDER_NAMES` incl. localized New Folder names (mod.rs:22-61); `summary_group` (mod.rs:396); `priority_rank` 5-tier presentation order (mod.rs:419); `sniff` re-based on the u32 magic registry (mod.rs:473). |
| `signatures/mod.rs` (200) | Three-layer identification: composed `identify(head, tail, size)` = magic32 → magic16 → raw-signs → validators, candidates carry `Source` (mod.rs:88). |
| `signatures/magic.rs` (1020) | u32 4CC + u16 first-2-bytes registries; `dispatch_u32`/`dispatch_u16` (magic.rs:807,844). |
| `signatures/raw_signs.rs` (505) + `raw_signs_data.rs` (981) | raw_signs.json extension-signature registry port: header/tail signs, `identify` (raw_signs.rs:200), per-extension entry lookup (raw_signs.rs:74). |
| `signatures/validate.rs` (1059) | 8 structural validators: zip, pst, rar4, ebml, mkv, heic, pdf, jpeg, wpg (validate.rs:166-650). |
| `smart/mod.rs` (382) | Unified `SmartData`: every field `Option<T>` + per-field `provenance`; BusType/HealthStatus enums; deliberately no synthesized numeric health score (mod.rs:1-20). |
| `smart/ata.rs` (371) | Pure parser, 512-byte ATA SMART attribute table (30×12 entries). |
| `smart/nvme_log.rs` (267) | Pure parser, 512-byte NVMe SMART/Health log page. |
| `smart/query.rs` (660) | Hybrid dispatch + merge: `SmartProviders` seam, `dispatch_all` (query.rs:314), `assemble` with provenance (query.rs:119); synthetic-provider tests run on Linux (query.rs:552+). |
| `smart/win.rs` (384, cfg windows) | IOCTL providers: bus type, device number/descriptor, NVMe health log, ATA SMART table. |
| `smart/wmi.rs` (303, cfg windows) | WMI provider: MSFT_PhysicalDisk identity + reliability counters via the wmi crate. |

### crates/diskwizard-ipc — Tauri-free connector bridge

| Module (lines) | What it does |
| --- | --- |
| `lib.rs` (190) | `IpcError{code,message,reason_key}` with `From<core::Error>` mapping each engine variant to a distinct machine code (lib.rs:64-92); `ScanProgressSink`/`RecoveryProgressSink` traits + Recording sinks (lib.rs:104-128); `iso8601`/`now_iso8601` civil-date conversion (lib.rs:137-168) with unit test. |
| `dto.rs` (426) | The entire wire surface, camelCase: Device/Volume/Capacity; ScanParams/ScanProgressEvent (17 fields, dto.rs:67-84)/ScanState/FailureInfo{code,reasonKey,message}; ResultNode/TreeNode/TreePage/ResultsFilter/SortSpec/PageSpec/ResultsPage/NodeDetail; PreviewPayload{Hex\|Text}; SessionMeta; RecoveryOptions/Selection/Item/ProgressEvent/Report; DiskHealth/SmartAttribute; RepairFinding/DryRun/UndoEntry; DriverStatus/AppInfo/MountPoint/DestinationValidation/RecoveryJobInfo. |
| `state.rs` (1301) | `AppState` (devices + scans + recoveries BTreeMaps, state.rs:192-201). `enumerate_physical`: Windows `\\.\PhysicalDrive0..31` probe, access-denied classification → typed `device-permission` error when every probe denied (state.rs:66-120); empty list on non-Windows (honest). `discover_volumes`: whole-disk NTFS at offset 0 or partition-table entries with NTFS probes; used bytes from $Bitmap (state.rs:137-188). `register_image` for real image devices (dev vehicle + tests, state.rs:217-236). Scan jobs: `start_scan` spawns `run_scan` thread (state.rs:377-379); pause/resume/cancel via ScanControl atomics with status guards (state.rs:391-427); subscribe/unsubscribe with Weak sinks, broadcast outside the lock (state.rs:734-747). Sessions: `.rsf` JSON v1 (`SessionFile`, state.rs:617-624), auto-save on finish (state.rs:1010-1013), load restores dtos/nodes/paths/index as completed (state.rs:486-551). `run_scan` stages: volume-analysis 4% → quick-index 80% (real MFT walk, per-node dtos, ETA) → tree-build 16% incl. recycle flow + junk-suppressed index rebuild (state.rs:811-968). `system_free_bytes`/`list_mount_points`/`open_path` real Windows APIs, honest None/empty/typed error elsewhere (state.rs:1019-1134). `dry_run_repair`: real volume_check verdicts → findings, `can_apply` always false (state.rs:1143-1301). |
| `results.rs` (962) | `node_dto` FileNode→ResultNode (id `mft-<record>`, confidence grade, category, origin, attributes mftRecord/deleted/resident/dataRuns, results.rs:56-104). `filter_matches`: node-id scopes (dir:/cat:), junk folder/file suppression, search, categories, extensions, origins, size, date (day-granularity, results.rs:117-222). `sort_nodes` with PriorityDisplayType tier ordering (results.rs:224-276). `query_results` limit clamped 1..10_000 (results.rs:280-314); `count_results`; `get_node_detail` (confidence_reason from runs/resident, cluster_count, results.rs:328-371). Trees: `path_tree` (500-node cap), `type_tree`, raw mode = honest empty page (results.rs:375-497). `request_preview`: reads real volume data ≤256 KB, Hex ≤64 KB or Text for 14 extensions (results.rs:501-566). Recovery: `start_recovery` validates destination + rejects `fileRepair:true` as not-available (results.rs:588-662); `run_recovery` thread: collision policy against real destination state (skip/overwrite/rename), per-item outcomes with typed FailureInfo, 500-item report cap, cancel → completed-partial (results.rs:675-836). `RecoveryJobHandle` snapshots/broadcast. |
| `health.rs` (173) | `list_health_devices`/`get_smart_data`: Windows → real hybrid dispatch via `WindowsSmartProviders` behind `SmartProviders` (health.rs:14-105); non-Windows → empty list (health.rs:107-118); registry device without a SMART row gets `SmartData::unsupported`, never omission (health.rs:130-141). `HealthDeviceDto` (health.rs:168-173). |
| `bin/ipc-bench.rs` (318) | IPC benchmark runner over the real `AppState` with a timed sink: first-event latency, event cadence, session save/load/resume, cancellation responsiveness (ipc-bench.rs:1-24). |
| `tests/bridge.rs` (774) | Bridge integration suite against a seeded image through the real AppState: scans, queries, previews, sessions, recovery (bridge.rs:1-8). |

### crates/diskwizard-testkit — test-only, never shipped

| Module (lines) | What it does |
| --- | --- |
| `lib.rs` (973) | Seeded NTFS image builder writing REAL structures (boot sector, USA fixups, runlists, $Bitmap); `SeedFile` DSL: deleted/fragmented/reclaimed/reclaimed_first_run/compressed (lib.rs:43-79); `build`, `build_with_recycle_bin`, `build_fragmented_mft` (lib.rs:395-420); deletion = on-disk surgery (in-use bit cleared + clusters freed; $LogFile not replayed — documented limitation, lib.rs:1-13). |
| `seed.rs` (179) | Device-e2e seed: `wrap_mbr` (MBR + single type-0x07 partition at LBA 1) + ground-truth `E2eManifest{path,size,sha256,expect: live\|deleted\|recycle\|gone}` (seed.rs:17-40). |
| `bin/dw-e2e.rs` (760) | Device-level runner: plan / scan / recover subcommands against an image OR a real raw device (`\\.\PhysicalDriveN` via RawDevice on Windows, dw-e2e.rs:30-35); exit 0 success / 1 failed expectation / 2 usage (dw-e2e.rs:1-24). |
| `windows-e2e/*.ps1` (5) | common, selfcheck (seek-before-read), phase1 (MBR VHD: seed + permanent/recycle/folder deletions + byte-identical recovery), phase2 (GPT + engine-located MFT record corruption), phase3 (quick-format rescan). |

### src-tauri — the Tauri 2 shell

| File (lines) | What it does |
| --- | --- |
| `main.rs` (8) | Calls `diskwizard_app::run()` (main.rs:1-8). |
| `lib.rs` (102) | Builder setup: creates app-data dir, manages `Arc<AppState>` (lib.rs:47-58); registers 38 commands (lib.rs:59-99); `AppError` serializes `{kind:"ipc", code, message, reasonKey}` (lib.rs:24-44). |
| `commands.rs` (538) | 38 thin `#[tauri::command]`s delegating to diskwizard-ipc; `ChannelScanSink`/`ChannelRecoverySink` adapt `tauri::ipc::Channel<T>` to the ipc sink traits (commands.rs:30-44). Honest stubs listed in §9. `get_health` is a legacy-shape adapter over the real SmartData; per-attribute status derived ONLY from raw counters 5/197/198, everything else "unknown" — never a guessed green (commands.rs:330-394). `validate_destination` does real create/probe-write/free-space checks (commands.rs:472-518). |

### ui/ — React 19 UI (recovery-wizard-ui v0.3.4)

| Area (lines) | What it does |
| --- | --- |
| `connector/contract.ts` (782) | Single source of truth: `RecoveryConnector` = 9 domains (devices/scan/results/preview/sessions/recovery/health/repair/system), 36 ops; full DTO types; 30-value `ConnectorErrorCode` union (contract.ts:56-86); `ScenarioControl` mock surface. |
| `connector/index.ts` (50) | Factory: `VITE_CONNECTOR=tauri` → real adapter, else mock; `scenarioControl()` only in mock mode (index.ts:27-50). |
| `connector/tauri/tauri-connector.ts` (357) | Real IPC adapter: every op = typed `invoke('cmd', args)`; progress = `new Channel()` + `onmessage` → `subscribe_scan_progress`/`subscribe_recovery_progress` (tauri-connector.ts:217-223, 310-314); outside Tauri runtime every call throws typed `not-implemented` (tauri-connector.ts:113-128); Rust AppError wrapped into ConnectorError with code+reasonKey (tauri-connector.ts:95-111). |
| `connector/mock/mock-connector.ts` (1697) + `fixtures.ts` (568) + `node-space.ts` (945) + `rng.ts` (27) | Deterministic simulator: 11 scenarios incl. `large-ntfs` (~1.2 M nodes via typed-array procedural node space), behavior injections (permission-denied, disconnect-mid-scan, bad-sectors, out-of-space, corrupt-session); setInterval-driven scan (55-80 ms) and recovery (120 ms) tickers (mock-connector.ts:416,1021); mulberry32 PRNG; dev/test builds only. |
| `stores/` (4 zustand) | `filter-store.ts` (216): results filter UI state (treeMode, debounced search, category checkboxes, date/size presets, extensions, existingOnly, hideEmptyFiles). `scan-session-store.ts` (49): active+known scan ids, celebration handoff. `selection-store.ts` (92): ids-mode / select-all-over-filter-snapshot with exclusions+anchor. `ui-store.ts` (75): viewMode, preview pane width, sidebar collapse (localStorage), dev panel flags. |
| `queries/` (11 files) | TanStack Query hooks per domain; scan/recovery progress bypass the cache via `useSyncExternalStore` per-id stores (scan.ts:22-31, recovery.ts:14-25); `RESULTS_PAGE_SIZE = 200` (results.ts:12); device cache map + error-code mapping in the tauri adapter. |
| `app/` | `router.tsx` (49): hash router, 12 routes (router.tsx:24-49) incl. scan/:deviceId/live, results/:scanId, recover/:scanId, health, repair, lost-partition, sd-card, backup, settings; `shell.tsx` (439): wizard shell, sidebar, theme/locale menus, About + Activation dialogs, dev panel (DEV-gated), WindowControls (Tauri-runtime-gated); `providers.tsx` (29): theme→query→tooltip→toaster + main-thread watchdog in dev; `theme.tsx` (161) + `theme/adopted/themes.ts` (113): two-layer data-theme/data-scheme, 5 palettes (light/dark/ember/tide/blossom). |
| `features/` (11 dirs) | device-selection (home-page 669 + sd-card-page 315), scan-progress (540), results-explorer (results-explorer 629 + filter-bar 276 + results-route 102 + page-fallback), preview (preview-pane 510), recovery-queue (843), health (682), repair (586), lost-partition (487), backup (148), settings-about (settings 232 + about 89 + activation 157), dev-panel (206). |
| `components/ui/` (23 files) | Radix-based primitives: button, dialog, menus, table, tooltip, checkbox, radio-group, switch, stepper, progress, skeleton, alert, badge, label, input, toaster; plus virtual-file-list (@tanstack/react-virtual), results-tree, confidence-badge, file-icon, brand-icons, empty-state, window-controls. |
| `workers/` | `hex.worker.ts` (26) + `hex-worker-client.ts` (31): Web Worker formats hex rows off the main thread, inline fallback shares the same `lib/hex-format` formatter. |
| `lib/` | `runtime.ts` (20): `isTauriRuntime()` via `__TAURI_INTERNALS__`; `logger.ts` (106): ring-buffer structured logger, the only logging surface (eslint no-console); `format.ts` (131): bytes/date/integer/duration; `hex-format.ts` (33); `utils.ts`. |
| `i18n/` | en.ts (513) + zh-CN.ts (501) via i18next; locale persisted in localStorage (i18n/index.ts:11-19). |
| `hooks/` | `use-physical-devices.ts` (37): device picker excluding virtual targets, `?device=` preselection. |

---

## 2. IPC command inventory (src-tauri/src/commands.rs — 38 commands)

All take `State<'_, Arc<AppState>>` unless noted; return `Result<T, AppError>` unless noted. Registration list: lib.rs:59-99. The IPC surface mirrors the TS `RecoveryConnector` (36 ops; `onScanProgress`/`onRecoveryProgress` map to subscribe/unsubscribe pairs).

| Command | file:line | Args | Return |
| --- | --- | --- | --- |
| `list_devices` | commands.rs:49 | — | `Vec<Device>` |
| `get_device_info` | commands.rs:54 | `deviceId: String` | `Device` |
| `refresh_devices` | commands.rs:62 | — | `Vec<Device>` |
| `start_scan` | commands.rs:69 | `params: ScanParams{targetId, pathScope?}` | `ScanStarted{scanId}` |
| `pause_scan` | commands.rs:84 | `scanId` | `()` |
| `resume_scan` | commands.rs:89 | `scanId` | `()` |
| `cancel_scan` | commands.rs:94 | `scanId` | `()` |
| `get_scan_state` | commands.rs:99 | `scanId` | `ScanState` |
| `subscribe_scan_progress` | commands.rs:107 | `scanId`, `channel: Channel<ScanProgressEvent>` | `()` |
| `unsubscribe_scan_progress` | commands.rs:116 | `scanId` | `()` |
| `get_result_tree` | commands.rs:126 | `scanId`, `parentId: Option<String>`, `mode: String` | `TreePage` |
| `query_results` | commands.rs:137 | `scanId`, `filter: ResultsFilter`, `sort: SortSpec`, `page: PageSpec` | `ResultsPage` |
| `get_node_detail` | commands.rs:149 | `scanId`, `nodeId` | `NodeDetail` |
| `count_results` | commands.rs:159 | `scanId`, `filter` | `u64` |
| `request_preview` | commands.rs:171 | `scanId`, `nodeId` | `PreviewPayload` (Hex\|Text) |
| `get_thumbnail` | commands.rs:181 | `scanId`, `nodeId` | `Option<serde_json::Value>` — always `None` (honest stub) |
| `save_session` | commands.rs:194 | `scanId`, `path: Option<String>` | `SessionMeta` |
| `list_sessions` | commands.rs:203 | — | `Vec<SessionMeta>` |
| `load_session` | commands.rs:208 | `path` | `SessionLoaded{scanId}` |
| `get_session_meta` | commands.rs:223 | `path` | `SessionMeta` |
| `start_recovery` | commands.rs:233 | `scanId`, `selection: RecoverySelection{Nodes\|All}`, `destination`, `options: RecoveryOptions` | `RecoveryStarted{jobId}` |
| `cancel_recovery` | commands.rs:258 | `jobId` | `()` |
| `get_recovery_state` | commands.rs:265 | `jobId` | `RecoveryJobInfo` |
| `get_recovery_items` | commands.rs:274 | `jobId`, `offset: u64`, `limit: u64` | `Vec<RecoveryItem>` |
| `subscribe_recovery_progress` | commands.rs:285 | `jobId`, `channel: Channel<RecoveryProgressEvent>` | `()` (primes subscriber with snapshot) |
| `get_recovery_report` | commands.rs:299 | `jobId` | `RecoveryReport` |
| `get_smart_data` | commands.rs:310 | `deviceId` | `SmartData` |
| `list_health_devices` | commands.rs:321 | — | `Vec<HealthDeviceDto>` |
| `get_health` | commands.rs:330 | `deviceId` | `DiskHealth` (legacy adapter over SmartData) |
| `dry_run_repair` | commands.rs:397 | `deviceId` | `RepairDryRun` (real verdicts; canApply always false) |
| `apply_repair` | commands.rs:405 | `deviceId`, `options: serde_json::Value` | Err `not-implemented` |
| `get_undo_log` | commands.rs:425 | `deviceId` | `Vec<RepairUndoEntry>` — always empty |
| `undo_repairs` | commands.rs:430 | `deviceId` | Err `not-implemented` |
| `get_driver_status` | commands.rs:449 | — | `DriverStatus{installed:false, running:false, note}` |
| `get_app_info` | commands.rs:461 | — | `AppInfo` (version = CARGO_PKG_VERSION) |
| `validate_destination` | commands.rs:472 | `path`, `sourceDeviceId`, `neededBytes: u64` | `DestinationValidation` |
| `pick_directory` | commands.rs:526 | — | `Option<String>` — always `None` |
| `list_mount_points` | commands.rs:531 | — | `Vec<MountPoint>` |
| `open_path` | commands.rs:536 | `path` | `()` |

## 3. Tauri events / channels used for streaming

There are **no `app.emit()` event sites** in src-tauri or the crates (grep for
emit/Emitter: zero matches in source; only generated schema JSON mentions the
event plugin). All streaming uses Tauri 2 IPC channels:

- **Scan progress**: payload `ScanProgressEvent` (dto.rs:67-84) over
  `Channel<ScanProgressEvent>` passed into `subscribe_scan_progress`
  (commands.rs:107-113; adapted by `ChannelScanSink` commands.rs:30-37).
  Emit sites = `ScanJobHandle::broadcast_progress()` (state.rs:734-747),
  invoked on status/stage transitions and inside the MFT-walk `on_progress`
  callback (state.rs:884). Sinks are Weak — unsubscribe clears them
  (state.rs:730-732).
- **Recovery progress**: payload `RecoveryProgressEvent` (dto.rs:278-291) over
  `Channel<RecoveryProgressEvent>` passed into `subscribe_recovery_progress`
  (commands.rs:285-296; `ChannelRecoverySink` commands.rs:39-44). Emit sites =
  `RecoveryJobHandle::broadcast` (results.rs:923-932) from
  `broadcast_recovery` after each processed item and at finish
  (results.rs:804,835).
- **UI side**: `new Channel<ScanProgressEvent>(); channel.onmessage = cb`
  (tauri-connector.ts:217-218), recovery twin (tauri-connector.ts:310-311);
  unsubscribe = invoke `unsubscribe_scan_progress` (tauri-connector.ts:220-222).
- Channel send errors surface as dropped events for that subscriber only;
  `get_scan_state` polling stays authoritative (commands.rs:33-36).

## 4. UI stores and connectors

- Four zustand stores (see §1 ui/stores row): filter-store (filter UI state,
  feeds `filterPayload` used by results/recovery queries), scan-session-store
  (active/known scan ids + celebration handoff, drives routing),
  selection-store (ids vs select-all-over-filter with exclusions),
  ui-store (view mode, pane widths, sidebar, dev flags).
- Connector selection is a single factory (`connector/index.ts:27-35`): the
  rest of the UI imports only `src/queries` (enforced by eslint boundaries +
  `scripts/arch-lint.mjs`, package.json scripts `arch:lint`). The mock
  connector ships only in dev/test builds; production pins
  `VITE_CONNECTOR=tauri` (e2e.yml "Build UI with the REAL connector bridge").
- Scan/recovery progress bypass the TanStack cache: per-id external stores
  push raw events into `useSyncExternalStore` (scan.ts:22-31;
  recovery.ts:14-25) and trigger cache invalidations on status change.

## 5. Workflows (traced through code)

- **Device list**: Home (`useDevices`, home-page.tsx:63 area) → `list_devices`
  → `AppState::list_devices` re-enumerates physical drives each call
  (state.rs:286-351); refresh button → `refresh_devices`. Non-Windows → empty
  list; Windows unelevated → typed `device-permission` error with reasonKey
  (state.rs:108-118) rendered by the permission surface.
- **Scan start → progress → results**: Home/SD-card/Lost-partition page →
  `useStartScan` (scan.ts:87) → `start_scan` → `AppState::start_scan` spawns
  the `run_scan` thread (state.rs:377-379). Stages: volume-analysis (4%),
  quick-index (80% — the real MFT walk; every parsed node appended to
  dtos/nodes/index, ETA computed from elapsed×remaining), tree-build (16% —
  `build_paths` + recycle flow + consumed-$I drop + index rebuild)
  (state.rs:811-968). Pause/resume/cancel map to ScanControl atomics with
  status guards (state.rs:391-427). On finish, a session auto-saves
  (state.rs:1010-1013). ScanProgressPage subscribes via Channel and polls
  `get_scan_state`; completion routes to `results/:scanId`
  (home-page.tsx:92) → 3-pane explorer (tree + infinite list of 200-row pages
  + preview).
- **Health/SMART**: Health page `useHealthDevices` (single round trip,
  health-page.tsx:53) → `list_health_devices` → Windows: real IOCTL+WMI
  hybrid dispatch (`WindowsSmartProviders`, health.rs:14-105); elsewhere:
  devices listed with `SmartData::unsupported` (health.rs:107-118,130-141).
  `get_health` adapts the same SmartData into the legacy DiskHealth shape.
- **Recovery**: Recovery page `useStartRecovery` → `start_recovery` →
  destination validated (create + probe write; results.rs:664-673) → worker
  thread recovers file-by-file with `recover_file` (SHA-256 verified),
  collision policy against real destination state, per-item outcome capture,
  500-item report cap, cancel → completed-partial if bytes written
  (results.rs:675-836). Progress via Channel; report + paginated items after
  finish. `fileRepair:true` → typed not-available (results.rs:597-601).
- **Session save/load**: auto-save at scan finish; Backup page lists `.rsf`
  files (`list_sessions`), `load_session` restores the full result index as
  a completed scan (state.rs:486-551) and navigates to results.
- **Settings**: theme/locale/density + diagnostics log export
  (settings-page.tsx) — client-side only, except `get_app_info` /
  `get_driver_status` display.

## 6. Tests

**Rust** — 153 `#[test]` inside core src modules (parsers, scan, classify,
signatures, smart incl. Linux-runnable synthetic SMART providers in
query.rs:552+), 1 in ipc (iso8601). Integration suites:
- `core/tests/seeded_image.rs` (802): end-to-end engine tests vs seeded
  images — resident/non-resident/fragmented/deleted (freed/reclaimed/
  partial)/compressed-LZNT1/recycle-bin twins; recovered bytes verified
  against SHA-256 ground truth.
- `core/tests/fragmented_mft.rs` (165): $ATTRIBUTE_LIST / fragmented $MFT
  bootstrap.
- `ipc/tests/bridge.rs` (774): full connector-contract bridge against a
  seeded image through the real AppState — scans, queries, previews,
  sessions, recovery; no mocks (bridge.rs:1-8).
- `core/fuzz/`: 3 cargo-fuzz targets (mft_record, attribute, runlist), run
  60 s each in fuzz.yml.

**UI vitest** — `ui/tests/` 24 files, ~141 cases: connector-mock contract,
component/press-state/reference-surface tests, i18n parity + sweep,
theme snapshot/persist, stores (scan-session, ui), format, logger,
node-space, toaster, dialog choreography, route fade. Config: vite.config.ts
test include `tests/**/*.test.{ts,tsx}`. Run under the mock connector (the
real adapter honestly throws outside Tauri runtime).

**Playwright e2e** — `ui/e2e/` 10 tests: smoke.spec.ts golden path
home→scan→results→recover + Recycle-Bin quick target + fallback surfaces +
window chrome gating + sidebar persistence + dialog choreography;
responsive.spec.ts layout invariants 800×600→1920×1080, DPI 150%, keyboard
flow. Served by `vite preview` in mock mode (playwright.config.ts:5-8).

**tests/bench** — 13 Windows VHD scenarios (run_bench.ps1: VHD lifecycle,
~908 MB corpus, decay, ground truth = seed manifest + engine-independent
cluster checks), dw-e2e CLI + ipc-bench capture, compute_metrics.py
(recall/precision/F1, regression gate vs baseline.json — still a BOOTSTRAP
placeholder, baseline.json:5), Linux reference runs (TSK, ntfs-recover,
mft-rescue) recorded NOT-COMPARABLE, never faked.

## 7. CI workflows (.github/workflows/)

| Workflow | Trigger | What it actually runs |
| --- | --- | --- |
| `ci.yml` | push(main)/PR | Linux + Windows: `cargo fmt --check`, `clippy -D warnings`, `cargo test`, `cargo build --release`; cargo-deny licenses/advisories (Linux). Linux tests default-members (engine + testkit); Windows mirrors engine gates. |
| `e2e.yml` | push/PR/dispatch | Windows full-workspace: pnpm UI install, typecheck + vitest (mock connector), UI build with `VITE_CONNECTOR=tauri` (real bridge baked in — no mock in the shipped build), `cargo test --workspace`, `cargo build --release --workspace`, elevation-manifest check. |
| `device-e2e.yml` | push(main)/dispatch | Windows real-device validation: selfcheck (seek-before-read), phase1 MBR VHD (seed + permanent/recycle/folder deletions + byte-identical recovery), phase2 GPT VHD (engine-located MFT record corruption), phase3 quick format (clean rescan, zero phantoms). |
| `smart-e2e.yml` | push(main)/dispatch | Windows real-hardware SMART: ground truth from Get-PhysicalDisk/Get-StorageReliabilityCounter, engine SMART tests, best-effort smartctl cross-check. |
| `fuzz.yml` | push(main)/dispatch | 60 s-per-target cargo-fuzz smoke of the 3 parsers (nightly). |
| `bench-smoke.yml` | PR/dispatch | 3-scenario bench subset + clean-detach contract + Linux reference runs. |
| `bench-regression.yml` | push(main) | 3-scenario subset + compute_metrics.py gate vs baseline.json (bootstrap = record-candidate). |
| `bench-full.yml` | nightly/dispatch | Full 13-scenario matrix in 2 groups, clean-detach check, 90-day retention. |
| `bench-release.yml` | tag v* | Full matrix on the tagged tree + published metrics. |
| `release.yml` | tag v* | Windows release: UI built with the real connector, `cargo tauri build` NSIS, self-signed DEV certificate (structural gate: every exe signed by exactly the created cert), SHA-256 checksums, GitHub dev release. |

## 8. Version numbers

- Workspace + all crates: `0.1.0` (Cargo.toml:10).
- `src-tauri/tauri.conf.json`: DiskWizard `0.1.0`, identifier
  `com.heicfast.diskwizard`, NSIS bundle targets, window 1280×800 (min
  960×600) (tauri.conf.json:3-24).
- `ui/package.json`: `recovery-wizard-ui` `0.3.4` (package.json:4).
- Toolchain: `1.100.1` pinned (rust-toolchain.toml:7).
- Key UI deps: react 19.3.1, @tauri-apps/api 2.13.0, tauri-cli-side
  @tauri-apps/cli 2.12.4, @tanstack/react-query 5.104.5, zustand 5.0.16,
  react-router 7.18.4, vite 8.3.5, vitest 4.1.12, playwright 1.64.1
  (package.json:35-79).
- `get_app_info` reports `CARGO_PKG_VERSION` = 0.1.0 (commands.rs:461-469) —
  note the deliberate version split: UI package 0.3.4 vs Rust app 0.1.0.

## 9. Notable gaps (markers + honest stubs)

Grep for `TODO|FIXME|unimplemented!|todo!()` across crates/, src-tauri/src/,
ui/src/: **zero matches in shipped source**. The only string hits are
non-work-marker literals: the license-code placeholder "XXXXX-XXXXX…"
(ui/src/i18n/en.ts:26, ui/src/i18n/zh-CN.ts:28) and a `$RXXXXXX.ext`
filename-pattern comment (crates/diskwizard-testkit/src/bin/dw-e2e.rs:670).
This matches the AGENTS.md non-negotiable "No TODO/FIXME/stub markers in
shipped source" (AGENTS.md, Non-negotiables).

Deferred functionality is expressed as typed errors or honest nulls instead
(all verified in code):

- `get_thumbnail` → always `None`; "no thumbnail renderer in the engine yet"
  (commands.rs:180-189).
- `apply_repair` → `not-implemented` "repair apply is deferred: the engine
  is read-only on sources" (commands.rs:404-416).
- `undo_repairs` → `not-implemented` (commands.rs:429-438);
  `get_undo_log` → always empty (commands.rs:424-427).
- `pick_directory` → always `None`; rfd conflicts with tauri 2.13
  webkit2gtk on Linux dependency resolution (commands.rs:520-528).
- `get_driver_status` → installed:false "no kernel driver — userspace
  raw-volume access" (commands.rs:448-458).
- Deep scan / carving / raw tree mode → honest empty TreePage
  (results.rs:388-394); the three-layer signatures surface exists but is not
  yet consumed by a scan stage (signatures/mod.rs:36-46 integration note).
- Recovery `fileRepair:true` → `not-implemented` (results.rs:597-601).
- Bad-sector map is a fixed empty `Vec` in every progress event
  (dto.rs:78; initialized empty at state.rs:666) — no bad-sector detection.
- Recovery progress granularity: `currentFile`, `currentFileProgress`,
  `failedCount`, `skippedCount`, `verifying`, `etaSeconds` are constant
  placeholders in the broadcast (results.rs:897-913, 935-958) — progress is
  per-item, not per-byte.
- SMART: non-Windows = honest empty/unsupported (health.rs:107-118);
  `disk_class`/`trimEnabled` in `get_health` stay "unknown"/None — no
  truthful source (commands.rs:378-383).
- Mock connector (1,697 lines) exists only in dev/test builds.
- Bench baseline.json is an unpopulated bootstrap
  (tests/bench/baseline.json:5).
- Activation dialog is UI-only; no backend command exists for it.

## 10. Verdict — how complete is this product really

**Real and verified** (code read, tests inspected): the NTFS quick-scan
engine (MFT walk with fixups/runlists/$Bitmap+ClaimMap viability/confidence,
recycle flow, LZNT1), the partition layer (MBR/EBR/GPT), the Windows
raw-device layer with elevation classification, recovery with SHA-256
verification and real collision policies, server-side result queries/trees
(hex/text preview), .rsf sessions with auto-save, the 38-command Tauri shell
with Channel-based streaming, the SMART subsystem (real IOCTL/WMI on
Windows with per-field provenance; honest elsewhere), repair dry-run
verdicts, and an unusually large validation surface (153 core unit tests +
3 integration suites + ~141 vitest cases + 10 Playwright tests + real-VHD
device e2e + 13-scenario benchmarks). The "no simulated data" discipline
holds everywhere I checked: unimplemented surfaces return typed errors,
empty lists, or honest nulls — never fabricated values.

**Stubbed or absent**: deep scan/carving (signatures built but unwired),
raw tree mode (empty page), thumbnails, image/pdf/av/office preview kinds
(only hex + text), repair write/apply/undo, native folder picker,
bad-sector detection, per-byte recovery progress fields, non-NTFS
filesystems (NTFS-first by design), real activation backend.

**Bottom line**: a genuinely working NTFS quick-scan + recovery product for
Windows with an honest boundary. The quick-scan→results→recover slice is
real, engine-backed, and validated end-to-end on real devices; surfaces
beyond that either render honest empty/unsupported states or refuse with
typed `not-implemented` errors. Rough per-surface completeness: engine
quick-scan 90%+, recovery 85% (progress granularity and repair deferred),
IPC/bridge 95%, UI 90% (all designed pages present; several show
honest-empty production states), SMART 80% (Windows-only),
repair 40% (dry-run verdicts only), deep scan 0% (infrastructure ready,
unwired).
