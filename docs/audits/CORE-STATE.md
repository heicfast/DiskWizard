> HISTORICAL — archived by the wiring-stable-release session (2026-12-02) from `worklog/CORE-STATE.md`.
> Engine/IPC/shell state sheet documented 2026-11-30 at 49d18b4+845139c — SUPERSEDED by worklog/CORE-SURFACE.md (2026-12-02, which absorbed the run_scan stage machine in §12). Its G1-G22 gap list is the 2026-11-30 assessment; several gaps are since fixed (skipped-classification 734b0ba, SMART subsystem, recycle flow).
> Content below is the point-in-time record, unmodified; file:line citations pin the tree of that day.

# CORE-STATE — current state of the DiskWizard core/IPC/shell (documented 2026-11-30, tree at 49d18b4+845139c)

Purpose: record exactly what the engine (`crates/diskwizard-core`), the contract bridge (`crates/diskwizard-ipc`), and the Tauri shell (`src-tauri`) do **today** — every stage, counter, structure, and query path — plus the complete gap list against the UI contract (`ui/src/connector/contract.ts`). All citations are repo-relative `file:line`, verified against the current tree. No fix design here.

---

## 1. Scan stages

**Engine side** (`crates/diskwizard-core/src/scan/mod.rs`): a single `Stage` enum with `Quick`/`Deep` exists (`scan/mod.rs:51-55`) but only `Quick` is ever produced (`scan/mod.rs:167`). `quick_scan` (`scan/mod.rs:99-176`) is one linear pass over MFT records 0..`total_records` (`scan/mod.rs:104,112`): per record it reads via `read_record_with_mirr` (with $MFTMirr fallback for records 0..4, `ntfs/mft.rs:167-181`), counts read-failure as `corrupt` (`scan/mod.rs:122-129`), zero-filled as `unused` (`scan/mod.rs:133-136`), USA-fixup failure as `torn` (`scan/mod.rs:137-141`), and unparseable-but-in-use as `corrupt` / freed-and-empty as `unused` (`scan/mod.rs:145-158`). Result is a `ScanSummary {total_records, live, deleted, corrupt, unused, torn, cancelled, elapsed_ms}` (`scan/mod.rs:65-75`).

**IPC side** (`crates/diskwizard-ipc/src/state.rs`), `run_scan` (`state.rs:763-884`) implements a four-stage string machine with fixed weights (comment at `state.rs:803-805`):

| Stage | Weight | Entry | Exit | What it actually does |
|---|---|---|---|---|
| `volume-analysis` | 0.04 | thread start (`state.rs:776-778`) | NTFS open + progress set `stage_progress=1.0, overall=0.04`, `bytes_total` reset to `boot.total_sectors * bytes_per_sector` (`state.rs:794-799`) | wraps device in `OffsetDevice`, `NtfsVolume::open`, stores the open volume on the job for preview/recovery (`state.rs:780-793`) |
| `quick-index` | 0.80 | `state.rs:800-801` | `quick_scan` returns (`state.rs:842-848`); then `errors = corrupt+torn`, `bytes_scanned = bytes_total` (`state.rs:849-855`) | the full MFT walk; every node appended to in-memory job state (`state.rs:808-824`) |
| `tree-build` | 0.16 | `state.rs:862-863` | immediately at `finish_scan` (`state.rs:902-926`) | `build_paths` + attach paths to DTOs (`state.rs:864-882`); **no intermediate progress — overall jumps 0.84 → 1.0 at finish** (`state.rs:911-912`) |
| `done` | — | `finish_scan`/`scan_failed` (`state.rs:908,887`) | terminal | sets `completed_at`, final broadcast, auto-saves the `.rsf` session (`state.rs:916-925`) |

Contract stages `deep-walk` and `carve` (`ui/src/connector/contract.ts:155-156`) are **never emitted**. Engine `ScanProgress.stage` is ignored by the IPC `on_progress` closure (`state.rs:825-837`).

## 2. Result emission path

MFT record → `node_from_record` (`scan/mod.rs:178-294`): parses header, skips **extension records** entirely (`base_record != 0` → `None`, `scan/mod.rs:185-189`), iterates attributes (`ntfs/attribute.rs:84-178`, bounded at 1024), collects `$FILE_NAME` candidates + `$STANDARD_INFORMATION` times (`scan/mod.rs:199-229`), decodes unnamed `$DATA` into resident offset/len or runlist (`scan/mod.rs:231-248`; `ntfs/runlist.rs:31-102`, bounded at 16,384 runs), picks the display name by namespace rank (`ntfs/filename.rs:87-91`), drops records that are neither directories nor `$DATA`-bearing (`scan/mod.rs:254-258`), prefers SI times over FN times (`scan/mod.rs:261-263`), grades confidence (`scan/mod.rs:264-274,299-332` — High if live; deleted: resident→High, sparse→Low, else $Bitmap free-ratio thresholds; `Confidence::Medium` whenever the bitmap is unavailable), classifies by extension (`classify/mod.rs:5-23` via `scan/mod.rs:290`).

Each node is streamed through the `on_node` callback (`scan/mod.rs:164`) into the IPC closure (`state.rs:808-824`) which appends to **four parallel in-memory structures on `ScanJobHandle`** (`state.rs:578-599`):

- `nodes: Mutex<Vec<FileNode>>` — full engine node incl. `runs: Option<Vec<DataRun>>` and `resident` byte-window (`scan/mod.rs:26-42`),
- `dtos: Mutex<Vec<ResultNode>>` — contract DTO per node (`results.rs:50-98`); `path` is `None` until tree-build,
- `index: Mutex<BTreeMap<String,usize>>` — `"mft-{record}"` → dtos position (`state.rs:815`),
- `paths: Mutex<BTreeMap<u64,String>>` — record → materialized path, filled only at tree-build (`state.rs:869-872`).

**All are unbounded `Vec`/maps**; a 1M-file volume is fully materialized twice (engine node + DTO) plus paths. Results live in RAM only until a `.rsf` save; the SQLite store is not wired (§4). Raw record bytes are dropped and re-read on preview/recover (`recover/mod.rs:82-84`). Also dropped: extension-record data, `$FILE_NAME` alternates, allocated sizes/namespace, `TreeStats {orphans,cycles,resolved}` (`state.rs:864` discards it), and the engine `ScanSummary` (written to `job.summary` at `state.rs:849-851`, **never read anywhere**).

## 3. Progress computation

**Engine**: `fraction = (n+1)/total` emitted every `PROGRESS_INTERVAL_RECORDS = 128` records (`scan/mod.rs:23,165-172`). Because the emit sits after `on_node` in the loop body, every early `continue` (corrupt/unused/torn/unparseable, `scan/mod.rs:127,134,140,156,158`) **skips the tick** — long stretches of unused MFT slots produce no progress events. `ScanProgress` payload: `{stage, records_done, records_total, fraction}` (`scan/mod.rs:57-63`).

**IPC** `on_progress` (`state.rs:825-837`): `stage_progress = fraction.clamp(0,1)`; `overall_progress = (0.04 + 0.80*fraction).clamp(0,0.84)`; `bytes_scanned = records_done * 1024` where `1024` is a hardcoded `record_size_hint` (`state.rs:770,829`) — **bytesScanned is synthetic, not measured**; ETA = `(elapsed/fraction)*(1-fraction)` only after `elapsed>0.05 && fraction>0.02` (`state.rs:831-834`), never refreshed while paused. Full `ScanProgressEvent` payload at `dto.rs:64-83` (badSectorMap always empty, `state.rs:616,715`; `recoverableDuringScan` and `deviceConnected` hardcoded `true`, `state.rs:619-620`; `currentPath` = the node's **name**, not a path, `state.rs:820`). Emission cadence: broadcast on every 128-record tick (`state.rs:836`), stage transitions (`778,801,863`), pause/resume/subscribe (`358,369,397`), and finish (`921`). `bytes_total` is first guessed as `volume.size` (`state.rs:771-774`) then replaced by the real boot-sector volume size (`state.rs:798`); at walk end `bytes_scanned` is snapped to `bytes_total` (`state.rs:854`). Monotonicity of `overall_progress` across the event stream is asserted by `crates/diskwizard-ipc/tests/bridge.rs:70-79`; within quick-index the formula is monotone, and finish sets 1.0 (`state.rs:910-915`) — but tree-build contributes no gradual progress (jump 0.84→1.0).

Pause/cancel: engine loop parks on `control.pause` with 25 ms sleeps while cancel wins (`scan/mod.rs:115-121`); IPC `cancel_scan` clears the pause flag so a paused scan stops (`state.rs:382-384`); status flips `running→paused→running` (`state.rs:350-371`) — the contract's `pausing`/`resuming`/`stopping` statuses (`contract.ts:143-153`) are matched (`state.rs:353,378`) but never emitted. A cancelled scan keeps partial `dtos` and auto-saves (`state.rs:856-859,922-925`).

**Recovery progress** (`results.rs:858-878,894-919`): `overall = processed/total` (1.0 if total 0), per-item broadcast (`results.rs:768`); `failed_count`/`skipped_count` are **hardcoded 0** in every event (`results.rs:871-872,907-908`), `current_file` always `None`, `current_file_progress` 0, `verifying` false, `eta_seconds` None; throughput = bytes/elapsed (`results.rs:910-914`).

**Loaded sessions**: `load_session` (`state.rs:445-510`) never repopulates progress counters — a completed session reports `overall_progress 0.0`, `stage_progress 0.0`, `files_found 0`, `data_found_bytes 0`, `bytes_total 0` (defaults from `state.rs:605-622` survive the status/stage overwrite at `state.rs:496-506`).

## 4. Session persistence

Two **independent, non-connected** mechanisms:

**(a) Core SQLite `SessionStore`** (`crates/diskwizard-core/src/session/mod.rs:29-146`): pragmas WAL + `synchronous=NORMAL` + `foreign_keys=ON` (`session/mod.rs:32-34`); schema `sessions(id PK, device, created_at)`, `nodes(session_id, record, node_json, PK(session_id,record))`, `scan_state(session_id PK, stage, records_done, records_total, updated_at)` (`session/mod.rs:35-54`). `save_nodes` upserts one INSERT-per-node with JSON-serialized `FileNode` (`session/mod.rs:67-81`); `save_checkpoint`/`load_checkpoint` (`session/mod.rs:83-90,111-127`); `load_nodes` skips corrupt rows with `tracing::warn` (`session/mod.rs:92-109`); `list_sessions` ordered by created_at (`session/mod.rs:129-145`). **It is wired to nothing**: zero references in `crates/diskwizard-ipc/src` or `src-tauri/src` (grep-verified); used only by its own unit test (`session/mod.rs:148-196`) and `crates/diskwizard-core/tests/seeded_image.rs:246-267`. No scan writes checkpoints; nothing resumes from `scan_state`.

**(b) IPC `.rsf` JSON sessions** (`state.rs:409-545,567-574`): `SessionFile {version:1, meta, params, nodes: Vec<FileNode>, paths: BTreeMap<u64,String>}` serialized as **pretty JSON** (`state.rs:438`). `save_session` defaults to `sessions_dir/auto_{target}_{timestamp}.rsf` (`state.rs:411-417`) and is auto-called on every scan finish/cancel (`state.rs:922-925`); `files_found = dto_count()` (includes directories), `data_found_bytes` = sum of file sizes (`state.rs:430-432,724-737`). `list_sessions` **reads and fully parses every `.rsf` in the directory** per call (`state.rs:512-533`). `load_session` resolves bare file names against `sessions_dir` (`state.rs:448-452`), rebuilds dtos + id index from nodes/paths (`state.rs:473-495`), marks the job completed — but **does not restore `job.volume`**, so preview/recovery on a loaded session always fails (`results.rs:497-508,588-593`). `get_session_meta` takes the raw path with **no** sessions-dir resolution (`state.rs:535-545`) — inconsistent with `load_session`. `sessions_dir` = app data dir /`sessions` (`src-tauri/src/lib.rs:50-55`).

## 5. Query surfaces (results.rs)

All queries serve from the in-memory `job.dtos` (`Vec<ResultNode>`), cloned per call:

- `query_results` (`results.rs:246-280`): **clones the entire dtos Vec** (`results.rs:253-257`), linear `filter_matches` (`results.rs:126-202`), full sort of the matched set (`results.rs:214-242`), `total`/`total_bytes` over all matched (`results.rs:263-264`), `offset.min(total)`, `limit.clamp(1,10_000)` (`results.rs:265-266`), real `elapsed_ms`. Complexity O(N) clone + O(M log M) sort per page request; nothing is indexed except id→position.
- `count_results` (`results.rs:282-292`): full clone + linear scan per call.
- `get_result_tree` (`results.rs:341-361`): full clone; modes `path`/`type`/`raw` (raw → honest-empty page).
- `get_node_detail` (`results.rs:294-337`): id index lookup; `cluster_count` = sum of run clusters; `confidence_reason` string from runs/resident; `bad_sectors_overlap` always `false` (`results.rs:334`).
- Filters honored: `node_id` scope (`dir:` subtree via path prefix, `cat:` category, exact id) (`results.rs:127-149`), `hide_empty_files` (zero-size files only), `search` (lowercased contains over name+path), `categories`, `extensions` (nodes without extension excluded), `origins` (`existing`/`deleted` only), `size_min/max`, `date_from/to` with day-granularity conversion (`date_millis`, `results.rs:111-119`; **null modified dates become 0** and are excluded by any `date_from`, `results.rs:191-200`). `tree_mode` is **never read** (`dto.rs:152`, grep-verified).
- Sort: name (lowercased), modified (null = 0), type (category then extension), size, confidence rank; direction flag; id tiebreak (`results.rs:204-242`).

**At 1M nodes**: every `queryResults`, `countResults`, and `getResultTree` is a full-Vec clone + linear pass (+ sort); `listSessions` re-parses every session file; `getScanState` polls clone the progress struct (`state.rs:739-750`). No caches, no result-set indexes, no incremental evaluation anywhere.

## 6. Tree building

`build_paths` (`scan/mod.rs:352-432`): runs **once, after the walk** (`state.rs:862-867`), not incremental. Memoized `resolve_path` with `MAX_DEPTH 128` (`scan/mod.rs:353,400`); root record 5 resolves to "" and is not emitted (`scan/mod.rs:377,403-405`). Orphans (parent record absent from the map) → `Err` → flat `Lost Files/{name}` (`scan/mod.rs:382-385`); cycles → also `Err` → the same flat `Lost Files/{name}` (`scan/mod.rs:410-413`) — the doc comment's `Lost Files/Cycle` (`scan/mod.rs:350-351`) **does not exist in code**, and orphan subtrees are flattened (every descendant of a missing parent becomes its own top-level `Lost Files/<name>` entry; intermediate structure is lost). Deleted-parent-with-live-children works transparently (deleted parents are nodes too, so paths resolve through them; no origin marking). Paths attach to DTOs by parallel-vector zip (`state.rs:874-881`); before tree-build all `dtos.path = None` (`results.rs:48-49`).

`path_tree` (`results.rs:363-432`): derived by **string-splitting paths**, not from the parent graph. Root-level buckets never increment `childCount` (`results.rs:376-387`) — root-level directories always show `childCount 0` — while files at any depth count into the root bucket's `fileCount`; at deeper levels direct files count `fileCount`, directories and deeper items count `childCount` (`results.rs:388-399`). Directory sizes are added at root level only (`results.rs:381-382` vs `394-398`). Hard 500-children cap with `parent_has_more` (`results.rs:402-407`) but no sibling paging. `origin` hardcoded `"existing"`, `special` always `None` (`results.rs:424-425`). `type_tree` (`results.rs:434-463`): a **single category level** (files only); `parent` is echoed but ignored — no drill-down below a category. `raw` mode: always an empty page (`results.rs:354-359`). Synthetic roots: only the `Lost Files` path prefix. `TreeStats {orphans, cycles, resolved}` computed then discarded (`state.rs:864`).

## 7. Totals / counts

- `filesFound`: incremented per streamed node **including directories** (`state.rs:816`); `dataFoundBytes` sums `node.size` (real_size, not initialized) for non-directories during the walk (`state.rs:817-819`).
- `SessionMeta.files_found` = dto count (all nodes); `data_found_bytes` = Σ size of `kind=="file"` (`state.rs:429-432,724-737`).
- `ResultsPage.total`/`total_bytes` recomputed per query over the matched set (`results.rs:263-264`); `count_results` recomputes per call. No cached totals.
- Engine `ScanSummary` live/deleted/corrupt/unused/torn/elapsed (`scan/mod.rs:65-75,159-163`) is stored (`state.rs:849-851`) and never surfaced; the live/deleted split reaches the UI only per-node via `origin`; `errors = corrupt + torn` (`state.rs:853`).
- Per-category totals exist only on-demand via `type_tree` (`results.rs:434-463`); **per-grade totals are computed nowhere**.
- Recovered bytes: atomic `bytes_written` (`results.rs:741`), reported in `RecoveryReport.total_bytes_written` (`results.rs:792`).

## 8. Errors

Scan-side: per-record failures become summary counters only (§1) — no per-node error records, no bad-sector ranges (`bad_sector_map` always empty, `state.rs:616,715`), no read retry or sector probing. Fatal scan failure sets status `failed` with `FailureInfo{code:"unknown", reason_key:None}` — the human message is **dropped** (`let _ = message;` `state.rs:886-900`). Channel send failures are silently ignored (`src-tauri/src/commands.rs:26-40`). Recovery-side: per-item `RecoveryItem` with the mapped `IpcError` code (`results.rs:751-764`); core `Error::Io` maps to code `"unknown"` (`lib.rs:54-65`). Actually produced error codes: `unknown`, `device-gone`, `scan-not-found/not-running/not-paused`, `session-corrupt/not-found`, `destination-overlap/invalid/unwritable`, `preview-unsupported/too-large/missing-data`, `not-implemented`, `health-unavailable`. Contract codes never produced anywhere: `device-permission`, `scan-scope-invalid`, `out-of-space` (only as a `validateDestination` outcome, `commands.rs:422-431`), `preview-damaged/encrypted/timeout`, `recovery-item-failed`, `repair-consent-required`, `repair-failed` (`contract.ts:56-80`). Logging: `tracing` macros exist (`session/mod.rs:104`, `ntfs/mft.rs:112`, `device/raw.rs:288`) but **no tracing subscriber is installed in src-tauri** (`src-tauri/src/lib.rs:45-99`) — logs go nowhere in the shipped app.

## 9. The 37 src-tauri commands (`src-tauri/src/commands.rs`, registered `src-tauri/src/lib.rs:58-96`)

| # | Command | Delegates to | Status |
|---|---|---|---|
| 1 | `list_devices` (`:44`) | `AppState::list_devices` → `enumerate_physical` | real (Windows); empty list off-Windows (honest) |
| 2 | `get_device_info` (`:49`) | `list_devices` + find (`state.rs:299-304`) | real, full re-probe per call |
| 3 | `refresh_devices` (`:57`) | `AppState::refresh_devices` | real |
| 4 | `start_scan` (`:64`) | `AppState::start_scan` → `run_scan` thread | real |
| 5 | `pause_scan` (`:79`) | `AppState::pause_scan` | real |
| 6 | `resume_scan` (`:84`) | `AppState::resume_scan` | real |
| 7 | `cancel_scan` (`:89`) | `AppState::cancel_scan` | real |
| 8 | `get_scan_state` (`:94`) | `job.snapshot_state` | real |
| 9 | `subscribe_scan_progress` (`:102`) | `subscribe_scan` + Channel sink | real |
| 10 | `unsubscribe_scan_progress` (`:111`) | `unsubscribe_scan` | real (clears ALL sinks, `state.rs:401-405`) |
| 11 | `get_result_tree` (`:121`) | `results::get_result_tree` | real for path/type; raw = honest-empty |
| 12 | `query_results` (`:132`) | `results::query_results` | real |
| 13 | `get_node_detail` (`:144`) | `results::get_node_detail` | real (`badSectorsOverlap` always false) |
| 14 | `count_results` (`:154`) | `results::count_results` | real |
| 15 | `request_preview` (`:166`) | `results::request_preview` | real for text/hex only |
| 16 | `get_thumbnail` (`:176`) | — | **honest null** (no renderer) |
| 17 | `save_session` (`:189`) | `AppState::save_session` (.rsf JSON) | real |
| 18 | `list_sessions` (`:198`) | `AppState::list_sessions` | real (parses every file) |
| 19 | `load_session` (`:203`) | `AppState::load_session` | real (no volume → no preview/recovery after load) |
| 20 | `get_session_meta` (`:218`) | `AppState::get_session_meta` | real (path-resolution inconsistency) |
| 21 | `start_recovery` (`:228`) | `results::start_recovery` | real |
| 22 | `cancel_recovery` (`:253`) | atomic cancel flag | real |
| 23 | `get_recovery_state` (`:260`) | `job.snapshot_job` | real (node_ids capped at 500) |
| 24 | `get_recovery_items` (`:269`) | `job.items(offset,limit)` | real (items capped at 500) |
| 25 | `subscribe_recovery_progress` (`:280`) | sink + prime snapshot | real |
| 26 | `get_recovery_report` (`:294`) | `job.report()` | real |
| 27 | `get_health` (`:305`) | — | **not-implemented** typed error |
| 28 | `dry_run_repair` (`:318`) | `state::dry_run_repair` (boot/backup-DBR checks, `state.rs:1032-1072`) | real read-only checks; `can_apply` always false |
| 29 | `apply_repair` (`:326`) | — | **not-implemented** |
| 30 | `get_undo_log` (`:346`) | — | **honest empty** (no repairs ever applied) |
| 31 | `undo_repairs` (`:351`) | — | **not-implemented** |
| 32 | `get_driver_status` (`:370`) | — | honest static state (no kernel driver) |
| 33 | `get_app_info` (`:382`) | — | real (version from CARGO_PKG_VERSION) |
| 34 | `validate_destination` (`:393`) | probe + `system_free_bytes` | real write probe; **overlap not checked here** (sourceDeviceId ignored); free bytes None off-Windows |
| 35 | `pick_directory` (`:447`) | — | **honest null** (rfd/tauri-plugin-dialog not in `src-tauri/Cargo.toml`) |
| 36 | `list_mount_points` (`:452`) | `state::list_mount_points` | real on Windows; empty elsewhere |
| 37 | `open_path` (`:457`) | `state::open_path` (explorer) | real on Windows; typed error elsewhere |

Counting note: the connector interface itself has **36** methods (`contract.ts:128-625`); the shell has 37 commands because `onScanProgress` splits into subscribe/unsubscribe (`commands.rs:102-117`). The "35-op" wording in `dto.rs:1` and `state.rs:3` is stale. The older `ui/src-tauri` shell (`recovery-wizard-ui` v0.3.4, `ui/src-tauri/Cargo.toml`) is a separate app with its own 3 commands (`ui/src-tauri/src/commands/system.rs:14-58`) and is not part of this surface.

## 10. GAP LIST (current behavior vs. what the UI contract promises)

### Storage
- **G1. Results are 100% in-memory, unbounded, duplicated.** Whole result set lives as `nodes` + `dtos` + `paths` + `index` on the job (`state.rs:589-592`); engine `FileNode` and contract `ResultNode` both carry name/path/category. 1M files → two full materializations in RAM. No spill, no database backing.
- **G2. Jobs are never evicted.** `Inner.scans`/`Inner.recoveries` BTreeMaps only insert (`state.rs:331-333,557-562`); every scan/recovery leaks its full result set for the app's lifetime.
- **G3. SQLite SessionStore is dead code in the product** (§4) — no checkpoint/resume of in-progress scans exists; "resume" is only loading a completed `.rsf`.
- **G4. Loaded sessions cannot preview or recover** — `job.volume` is never restored (`state.rs:473-495`), so `request_preview` fails `preview-missing-data` and `start_recovery` fails "the scan source volume is no longer open" (`results.rs:497-508,588-593`).
- **G5. `list_sessions` parses every full `.rsf` on every call** (`state.rs:512-533`) — O(all session bytes) per listing; `get_session_meta` lacks the bare-name resolution `load_session` has (`state.rs:535-545` vs `448-452`).
- **G6. Session files are pretty-printed whole-file JSON** (`state.rs:438`) — maximal size; no streaming/compact form.

### Streaming
- **G7. Progress ticks only every 128th node-emitting record** and are skipped entirely across corrupt/unused stretches (`scan/mod.rs:127-172`) — the UI can see long silent periods on real volumes (most MFT slots are unused).
- **G8. `bytesScanned` is synthetic**: `records_done * 1024` with a hardcoded record size (`state.rs:770,829`), then snapped to `bytes_total` at the end (`state.rs:854`). Throughput derives from that synthetic number (`state.rs:821-822`).
- **G9. `tree-build` (0.16 weight) has no progress** — overall jumps 0.84 → 1.0 (`state.rs:910-912`).
- **G10. `badSectorMap` is always empty** (`state.rs:616,715`); no bad-sector detection exists anywhere in the engine; `NodeDetail.badSectorsOverlap` is hardcoded false (`results.rs:334`).
- **G11. `currentPath` is the bare file name, not a path** (`state.rs:820`); ETA goes stale during pause (`scan/mod.rs:115-117` emits nothing).
- **G12. Channel drops are silent** (`commands.rs:29-31,37-39`); `unsubscribe_scan` removes every subscriber, not just the caller's (`state.rs:401-405`).
- **G13. Recovery progress events carry `failed_count: 0`, `skipped_count: 0`, `current_file: None`, `current_file_progress: 0.0`, `verifying: false`, `eta_seconds: None` always** (`results.rs:858-878,894-919`).

### Calculations
- **G14. Loaded sessions report zeroed progress**: `overall 0.0, filesFound 0, dataFoundBytes 0, bytesTotal 0` with status `completed` (`state.rs:467-509` + defaults `605-622`) — the UI cannot show "N files found" for a restored session from ScanState.
- **G15. `childCount` on directory ResultNodes is hardcoded `Some(0)`** (`results.rs:89`).
- **G16. Recovery `processed_total` excludes skipped items** (skip branch `continue`s before the increment, `results.rs:699-712` vs `766`) — the contract defines it as succeeded+failed+skipped (`contract.ts:460-462`). Directories passed in a `Nodes` selection are silently ignored (`results.rs:692-694`).
- **G17. `RecoveryReport.verified` is hardcoded `true`** (`results.rs:792`); the per-file `RecoveryOutcome.verified` from `recover_file` (`recover/mod.rs:176-182`) is discarded — a job with hash-mismatch files still reports verified.
- **G18. `errors` (= corrupt + torn, `state.rs:853`) is structurally inflated on healthy volumes**: every in-use record that yields no node counts as corrupt — that includes extension records (`scan/mod.rs:185-189` + `145-156`) and system metadata records without unnamed `$DATA` (e.g. `$Volume`, per the no-$DATA drop at `scan/mod.rs:254-258`). A clean volume reports nonzero "errors" (code-derived; real-volume magnitude unverified).
- **G19. Confidence grades never reach `excellent` or `unknown`** (`contract.ts:26`); engine High→`good` only (`results.rs:31-40`); **live zero-byte files are graded `poor`** by the size==0 early return (`results.rs:32-34`).
- **G20. `dataFoundBytes` uses `real_size`** while recovery is bounded by `initialized.min(size)` (`recover/mod.rs:79`) — "found bytes" overstates what is recoverable for uninitialized tails.
- **G21. Root-level path-tree buckets compute `childCount`/`fileCount` inconsistently** with deeper levels and across depths (§6, `results.rs:376-399`) — root directories always show childCount 0.
- **G22. `pickDirectory` always returns null** and `validate_destination` ignores `sourceDeviceId` (no overlap check in the validation surface, `commands.rs:394-440`); the only overlap guard is canonical-path equality inside `recover_file` (`recover/mod.rs:26-35`), which cannot match a `\\.\PhysicalDriveN` source against a filesystem destination.
- **G23. Device DTO hardcodes**: `serial` always "" (`state.rs:261`), `letter` always None (`state.rs:279`), `status` always "ok" (`state.rs:271,289`), `kind` only `virtual`/`internal` (`state.rs:253-258`), `canScanWholeDisk` always true (`state.rs:294`), image sector size hardcoded 512 (`state.rs:185`). `isSourceOfActiveScan` (`contract.ts:96`) has no backing.
- **G24. `list_devices` re-enumerates physical drives (opens up to 32 `\\.\PhysicalDriveN`, NTFS-probes each partition, loads $Bitmap) on every call** (`state.rs:245-310,51-122`) — including every `get_device_info`.

### Tree
- **G25. Trees exist only after the scan ends.** During the walk all `path` are None (`results.rs:48-49`), the path tree filters them out (`results.rs:374`) — yet `recoverableDuringScan` is hardcoded `true` (`state.rs:619`). Recovering mid-scan rebuilds no folders (path is None → flat destination, `results.rs:802-811`).
- **G26. `raw` tree mode is permanently empty** (`results.rs:354-359`); `deep-walk`/`carve` stages, `raw`/`lost-path`/`unsaved` origins (`contract.ts:155-156,231`) are unbacked.
- **G27. Orphan handling flattens subtrees** into sibling `Lost Files/<name>` entries; the documented `Lost Files/Cycle` bucket does not exist (§6). Orphan nodes' `parentId` points at ids that resolve to nothing (`results.rs:91-95`).
- **G28. `type_tree` is one level deep** and ignores `parentId` — no extension drill-down (`results.rs:434-463`). Categories `email`/`bookmarks` are never produced; `applications`/`no-extension` collapse into `other` (`results.rs:20-29`).
- **G29. 500-child cap with no sibling paging** (`results.rs:402-407`); `TreeStats` (orphan/cycle counts) computed then discarded (`state.rs:864`).

### Filters / queries
- **G30. `treeMode` is accepted and ignored** (`dto.rs:152`, never read).
- **G31. Date filters drop undated nodes** (null modified → 0, `results.rs:191-200`) and use 30.44-day month approximation (`results.rs:111-119`).
- **G32. Every query is a full clone + linear scan + full sort** of all results (§5) — at 1M nodes each keystroke of search, each page turn, each count is O(N)+; nothing indexed or cached.
- **G33. Sort `modified` treats null as epoch 1970** (`results.rs:223-225`).

### IPC surface
- **G34. Preview supports only `text`/`hex`** (`results.rs:472-532`); the contract's `image`, `pdf`, `av`, `office` payload kinds (`contract.ts:328-369`) have no backing — **photo preview, the headline recovery scenario, is unsupported**; `getThumbnail` always null (`commands.rs:176-185`), `thumbnailAvailable` always false (`results.rs:90`).
- **G35. Scan statuses `pausing`/`resuming`/`stopping` are never emitted** (`state.rs:350-386`); pause transitions are instantaneous.
- **G36. `RecoveryJob.nodeIds` is capped at 500** (`results.rs:610`) — recover-all selections larger than that are not fully represented in `get_recovery_state`.
- **G37. Session meta `savedAt` sort is string comparison** of ISO timestamps (`state.rs:531`) — correct only because all writers use the same format.
- **G38. `dry_run_repair` checks only boot sector + backup DBR** (`state.rs:1032-1072`); the contract's other finding kinds (`fat-table-damaged`, `mft-record-error`, `sectors-per-cluster-corrupt`, `checksum-mismatch`, `contract.ts:528-534`) are unbacked; every finding is `fixable: false`.
- **G39. Real-volume $Bitmap risk (unverified)**: the engine reads the cluster bitmap from record 6's unnamed `0xB0` attribute (`ntfs/bitmap.rs:36-38`; the seeded images are built that way, `diskwizard-testkit/src/lib.rs:193-203`). If real NTFS volumes store $Bitmap's data in unnamed `$DATA` (public docs don't settle the numeric attribute layout — `worklog/PLATFORM-DOCS.md:188`), `ClusterBitmap::load` fails on physical volumes, degrading every deleted file to `Confidence::Medium` (`scan/mod.rs:316-317`) and used-bytes to unknown (`state.rs:114-122`), and record 6 would instead be emitted as a `$Bitmap` file node. Needs real-volume validation.
- **G40. Off-Windows the app surface is honest-empty everywhere** (no devices, no mount points, no free bytes, `open_path` error) — correct-by-design, but the Linux dev experience has no physical path except `register_image` (test/dev vehicle, `state.rs:151-195`, not exposed as a command).

---

Sources: `crates/diskwizard-core/src/**` (engine), `crates/diskwizard-ipc/src/{dto,results,state}.rs` (bridge), `src-tauri/src/{commands,lib}.rs` (shell), `crates/diskwizard-ipc/tests/bridge.rs` (verified behaviors), `ui/src/connector/contract.ts` + `ui/src/connector/tauri/tauri-connector.ts` (UI contract + adapter), `crates/diskwizard-testkit/src/{lib,seed}.rs` (seeded layout), all `Cargo.toml`s. Line numbers reflect the current checkout (2026-11-30).
