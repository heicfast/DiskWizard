# UI Surface Inventory — DiskWizard Phase 0 (agent A, session 6)

> **Supersedes the session-5 sheet; its content remains in git history.** The session-5
> sheet described the UI as an external reference checkout (`refs/recovery-wizard-ui-new`)
> with a throwing `tauri-connector` stub; since then the UI landed at `ui/`, the repo
> gained `crates/diskwizard-ipc` + a real root `src-tauri` shell, and
> `ui/src/connector/tauri/tauri-connector.ts` became a **real invoke/Channel adapter**.
> Everything below is re-verified against the tree at `49d18b4..845139c` (2026-11-30);
> **refresh note 2026-12-02**: the command count grew 37 → 39 (SMART added
> `get_smart_data`/`list_health_devices`), the Disk Health page is fully rewired to real
> SMART, and the recycle-flow landed in the bridge. The page/element demand list below
> remains the UI inventory; the authoritative current state is
> `worklog/UI-EXPECTATIONS.md` (2026-12-02).

Purpose: the complete UI→core demand list — every page, interactive element, displayed
value, filter control, progress indicator, and UI state in `ui/src`, each mapped to the
connector op that feeds it, the exact TS/Rust DTO shape, the update cadence the UI
assumes, and whether the value is real core data, an honest gap, or mock fabrication.

Citations are `path:line` relative to the repo root (`ui/src/...`, `src-tauri/src/...`,
`crates/diskwizard-ipc/src/...`). Rust backing status legend: **REAL** (engine-computed),
**PARTIAL** (real but reduced semantics), **HONEST-EMPTY/ERROR** (typed gap, no fake
data), **MOCK-ONLY** (only the simulator fabricates it), **UI-LOCAL** (hardcoded in the
page, no op involved).

---

## 1. App chrome, routes, and layering

- Router: React Router v7 `createHashRouter`, all pages under an `ErrorBoundary`-wrapped
  `WizardShell` (ui/src/app/router.tsx:22-45). Routes: `/` home, `/sd-card`, `/tools` and
  `/health` (both → HealthPage), `/backup`, `/scan/:deviceId/live`, `/results/:scanId`,
  `/recover/:scanId`, `/repair`, `/settings`, `/lost-partition`, `*` → fallback.
- Sidebar nav (ui/src/app/shell.tsx:55-96): Data Recovery = Hardware Disk `/`,
  SD Card `/sd-card`, Disk Health `/health`; Advanced = File Repair `/repair`,
  Lost Partition `/lost-partition`; File Backup = Scan Snapshot `/backup`; footer
  Settings + About. Window chrome (minimize/maximize/close) via
  `@tauri-apps/api/window` gated on `isTauriRuntime()` (ui/src/lib/runtime.ts:19-21).
- Layering: `components/ui` ← `features/*` ← `queries/*` ← `connector` (mock | tauri).
  Only `src/queries/**` and `src/connector/**` may import the connector; only
  `src/connector/**` may call `invoke`. The contract is the shared type vocabulary.
- Connector selection is **build-time**: `VITE_CONNECTOR` env var, default `mock`
  (ui/src/connector/index.ts:17-20). `tauri` → `createTauriConnector()` (index.ts:27-31).
  Mock-only `scenarioControl()` returns `null` on the real connector (index.ts:41-50).

## 2. The connector seam

- **Contract**: `ui/src/connector/contract.ts` (663 lines) — the single source of truth.
  The binding interface `RecoveryConnector` has 9 domain namespaces
  (contract.ts:631-641). Method count by domain: devices 3, scan 6, results 4, preview 2,
  sessions 4, recovery 6, health 1, repair 4, system 6 = **36 methods** (the repo's own
  docs say "35-op" — src-tauri/src/commands.rs:1, tauri-connector.ts:4; the arithmetic in
  the interface is 36; treat "35-op" as the branding, 36 as the real surface).
- **Tauri adapter** `ui/src/connector/tauri/tauri-connector.ts` (313 lines) — now a REAL
  bridge, not the session-5 throwing stub. Every method invokes a snake_case
  `#[tauri::command]`; progress streams use Tauri 2 `Channel` (`subscribe_scan_progress`,
  `subscribe_recovery_progress`), not events, not polling (tauri-connector.ts:186-193,
  278-283). `call()` refuses to run outside the Tauri runtime with a typed
  `not-implemented` error (tauri-connector.ts:96-111). Rust `AppError {kind, code,
  message}` is mapped into `ConnectorError` by code allowlist (tauri-connector.ts:46-94).
- **Rust shell**: `src-tauri/src/commands.rs` registers **37 commands**
  (src-tauri/src/lib.rs:58-96) = the 34 request/response contract ops +
  `subscribe_scan_progress` + `unsubscribe_scan_progress` + `subscribe_recovery_progress`
  (the 2 contract subscription ops map to 3 commands; the recovery unsubscribe is a
  no-op client-side, tauri-connector.ts:282). All logic lives in `crates/diskwizard-ipc`
  (Tauri-free): DTOs `dto.rs`, device registry + scan jobs + sessions `state.rs`,
  results/preview/recovery `results.rs`.

### 2.1 The 36-method contract table (op → shapes → Rust backing)

Rust DTO column cites `crates/diskwizard-ipc/src/dto.rs` (D:) or `state.rs`/`results.rs`
where the wire type lives. "Command" cites `src-tauri/src/commands.rs` (C:).

| # | Op (contract.ts) | TS request → response | Rust DTO | Cmd | Rust backing | Mock fabricates |
|---|---|---|---|---|---|---|
| 1 | `devices.listDevices` :129 | `—` → `Device[]` (:86-100) | D:35-47 | C:44 | REAL on Windows (partition probe + $Bitmap used bytes, state.rs:51-97,245-297); empty list elsewhere | 12 scenarios of fixtures incl. virtual Recycle Bin/Desktop (fixtures.ts:329-385) |
| 2 | `devices.getDeviceInfo` :135 | `deviceId` → `Device` | D:35-47 | C:49 | REAL (state.rs:299-304); also used internally by the tauri adapter to resolve scan targets | same |
| 3 | `devices.refreshDevices` :136 | `—` → `Device[]` | D:35-47 | C:57 | REAL (state.rs:197-204; re-enumerates, keeps registered images) | rebuilds fixtures |
| 4 | `scan.startScan` :216 | `ScanParams {targetId, pathScope?}` (:167-173) → `{scanId}` | D:51-56 → `ScanStarted` C:73-77 | C:64 | REAL (MFT quick_scan on a thread, state.rs:314-340,763-884). `pathScope` currently **ignored** by the engine (only `target_id` used, state.rs:319) | full stage chain incl. pathScope resolution (node-space.ts scope mask) |
| 5 | `scan.pauseScan` :217 | `scanId` → void | — | C:79 | REAL (state.rs:350-360; only from running/resuming else `scan-not-running`) | pause/resume simulation |
| 6 | `scan.resumeScan` :218 | `scanId` → void | — | C:84 | REAL (state.rs:362-371; only from paused else `scan-not-paused`) | disconnect reconnect behavior |
| 7 | `scan.cancelScan` :219 | `scanId` → void | — | C:89 | REAL (state.rs:373-386; cancels + unpauses) | partial-result honesty |
| 8 | `scan.getScanState` :220 | `scanId` → `ScanState` (:203-213; `target: Device\|Volume`) | D:85-96 has `targetLabel: String`, **not** a target object — adapter resolves it via op 2 (tauri-connector.ts:114-123,172-185) | C:94 | REAL (state.rs:388-391,739-750) | full state object |
| 9 | `scan.onScanProgress` :222 | `scanId, cb` → unsubscribe; event `ScanProgressEvent` (:175-196) | D:64-83; sink trait lib.rs:71-73; Channel adapter commands.rs:26-40 | C:102 (+C:111 unsubscribe) | REAL, per-progress-callback broadcast (state.rs:825-837) + prime-on-subscribe (state.rs:393-399) | 150 ms polling over tick state (mock-connector.ts:453-460) |
| 10 | `results.getResultTree` :309-313 | `scanId, parentId, mode('path'\|'type'\|'raw')` → `TreePage {nodes: TreeNode[], parentHasMore}` (:253-268) | D:127-146 | C:121 | PARTIAL: path + type modes real (results.rs:341-463); **raw mode returns an empty page** (results.rs:354-360); no `lost-paths`/`raw-all` groups; children capped at 500 with `parentHasMore` | 3-mode trees with root/lost-paths/raw-all groups (node-space.ts:683-921) |
| 11 | `results.queryResults` :314-319 | `scanId, filter: ResultsFilter (:273-286), sort {field,direction}, page {offset,limit}` → `ResultsPage {nodes,total,totalBytes,offset,pageSize,elapsedMs}` (:288-296) | D:148-187 | C:132 | REAL full filter/sort/paginate (results.rs:126-280); limit clamped 1..10,000 | same semantics over generated corpus |
| 12 | `results.getNodeDetail` :320 | `scanId, nodeId` → `NodeDetail` (:298-306) | D:189-199 | C:144 | REAL (results.rs:294-337); `badSectorsOverlap` hardcoded false | `badSectorsOverlap` = confidence==='poor' (mock-connector.ts:694) |
| 13 | `results.countResults` :321 | `scanId, filter` → `number` | — | C:154 | REAL (results.rs:282-292) | live-scan × visibleFraction (mock-connector.ts:700-702) |
| 14 | `preview.requestPreview` :375 | `scanId, nodeId` → `PreviewPayload` 6-kind union (:328-369) | D:203-221 **hex/text only**; adapter maps hex bytes `number[]`→`Uint8Array` and passes text through (tauri-connector.ts:126-128,208-225) | C:166 | PARTIAL: real read via `recover::read_data`; **only Hex and Text kinds**; overall cap 256 KiB → `preview-too-large`; 64 KiB hex/text bound; directories → `preview-unsupported` (results.rs:16,472-532). image/pdf/av/office kinds: no engine source | all 6 kinds, synthetic SVG/data payloads (mock-connector.ts:709-815) |
| 15 | `preview.getThumbnail` :376 | `scanId, nodeId` → `{dataUrl}\|null` | — | C:176 | HONEST-EMPTY: always `null` (commands.rs:176-185); adapter also returns null (tauri-connector.ts:226) | SVG data URLs for image-category nodes |
| 16 | `sessions.saveSession` :394 | `scanId, path\|null` → `SessionMeta` (:383-391) | D:225-235 | C:189 | REAL: JSON `.rsf` (SessionFile v1 `{version, meta, params, nodes: FileNode[], paths}`, state.rs:567-574,409-443); default name `auto_<target>_<iso>.rsf` under app-data `sessions/` | in-memory store only |
| 17 | `sessions.listSessions` :395 | `—` → `SessionMeta[]` | D:225-235 | C:198 | REAL (state.rs:512-533; scans sessions dir for `.rsf`, sorts by savedAt desc) | in-memory list |
| 18 | `sessions.loadSession` :396 | `path` → `{scanId}` | `SessionLoaded` C:212-216 | C:203 | REAL (state.rs:445-510): rehydrates a completed scan; bare names resolve against sessions dir; `session-corrupt` on bad JSON/version | auto-saved sessions resumable |
| 19 | `sessions.getSessionMeta` :397 | `path` → `SessionMeta` | D:225-235 | C:218 | REAL but **takes the path as-is** (state.rs:535-545) while UI resume passes bare file names (works only because… it doesn't: `getSessionMeta` does NOT resolve bare names — see gap G-7) | — |
| 20 | `recovery.startRecovery` :475-480 | `scanId, selection: RecoverySelection (:470-472: {kind:'nodes',nodeIds}\|{kind:'all',filter}), destination, options: RecoveryOptions (:406-412)` → `{jobId}` | D:239-259 | C:228 | REAL (results.rs:554-628): resolves selection, validates destination (create+probe), spawns thread; **`fileRepair:true` → `not-implemented` error** (results.rs:563-566); destination overlap NOT checked here (per-item via core) | full job simulation, 120 ms ticks |
| 21 | `recovery.cancelRecovery` :481 | `jobId` → void | — | C:253 | REAL (commands.rs:253-258 sets cancel flag; loop breaks, results.rs:659-661) | immediate cancel |
| 22 | `recovery.getRecoveryState` :482 | `jobId` → `RecoveryJob` (:414-421) | `RecoveryJobInfo` D:402-410 has **no options field** — adapter reconstructs from a local map set at startRecovery, defaulting `DEFAULT_RECOVERY_OPTIONS` (tauri-connector.ts:130-136,254-270) | C:260 | REAL (results.rs:828-836) | full object |
| 23 | `recovery.getRecoveryItems` :483-486 | `jobId, {offset,limit}` → `RecoveryItem[]` (:426-433) | D:261-270 | C:269 | PARTIAL: items list capped at 500 (`REPORT_ITEM_CAP`, results.rs:17,813-818) | unbounded slice |
| 24 | `recovery.onRecoveryProgress` :487 | `jobId, cb` → unsubscribe; event `RecoveryProgressEvent` (:435-448) | D:272-287 | C:280 | PARTIAL: broadcast fires **per completed item** (results.rs:768,894-919); `currentFile` always null, `currentFileProgress` 0, `failedCount`/`skippedCount` always 0 (counts only in report), `verifying` false, `etaSeconds` null | rich per-tick simulation incl. currentFile (mock-connector.ts:1155-1225) |
| 25 | `recovery.getRecoveryReport` :488 | `jobId` → `RecoveryReport` (:450-466) | D:289-303 | C:294 | REAL (results.rs:784-800); `verified` hardcoded true; per-item lists capped 500 with `truncatedItemLists`; `processedTotal` exact | same caps |
| 26 | `health.getHealth` :521 | `deviceId` → `DiskHealth` (:507-518) | D:307-332 | C:305 | HONEST-ERROR: always `health-unavailable` (commands.rs:305-316) — HealthPage renders its error empty state | per-device SMART fixtures |
| 27 | `repair.dryRunRepair` :560 | `deviceId` → `RepairDryRun` (:545-549) | D:334-351 | C:318 | PARTIAL: real boot-sector + backup-DBR checks; only 2 of 6 finding kinds ever emitted; `canApply` always false (state.rs:1032-1072) | findings list |
| 28 | `repair.applyRepair` :561-564 | `deviceId, {consentToken}` → `{applied}` | — | C:326 | HONEST-ERROR: `not-implemented` (write path deferred, commands.rs:326-338) | applies with consent |
| 29 | `repair.getUndoLog` :565 | `deviceId` → `RepairUndoEntry[]` (:551-557) | D:353-361 | C:346 | HONEST-EMPTY: `[]` (commands.rs:346-349) | undo entries after apply |
| 30 | `repair.undoRepairs` :566 | `deviceId` → `{rolledBack}` | — | C:351 | HONEST-ERROR: `not-implemented` (commands.rs:351-360) | rollback |
| 31 | `system.getDriverStatus` :605 | `—` → `DriverStatus` (:573-578) | D:363-370 | C:370 | REAL honest: `installed:false, running:false, note:"no kernel driver — userspace raw-volume access"` (commands.rs:370-380) | `mock-1.0.0` installed/running |
| 32 | `system.getAppInfo` :606 | `—` → `AppInfo` (:580-586) | D:372-380 | C:382 | REAL: name "DiskWizard", CARGO_PKG_VERSION, connectorMode "tauri", engineVersion "diskwizard-core", OS (commands.rs:382-391) | mock mode badge |
| 33 | `system.validateDestination` :607-611 | `path, sourceDeviceId, neededBytes` → `DestinationValidation` (:596-602) | D:392-400 | C:393 | PARTIAL: real create-dir + write-probe + free-space check; **`sourceDeviceId` unused → reason `'overlap'` never returned** (commands.rs:393-440); overlap instead surfaces per-item as `destination-overlap` from core `DestinationOverlapsSource` (lib.rs:54-65, results.rs:719-724) | overlap + out-of-space reasons incl. scenario injection |
| 34 | `system.pickDirectory` :619-622 | `hint {volumeId?, excludeDeviceId?}` → `path\|null` | — | C:447 | HONEST-EMPTY: always `null` (dialog plugin conflicts with tauri 2.13 webkit2gtk on Linux; typed-path input remains the path, commands.rs:442-450). Adapter drops the hint arg (tauri-connector.ts:308) | canned suggestion respecting exclude-deviceId (mock-connector.ts:1529-1567) |
| 35 | `system.listMountPoints` :623 | `—` → `MountPoint[]` (:588-594) | D:382-390 | C:452 | REAL on Windows (GetLogicalDrives + GetDiskFreeSpaceExW, state.rs:961-1007); empty elsewhere | from volume letters |
| 36 | `system.openPath` :624 | `path` → void | — | C:457 | REAL on Windows (explorer spawn); `not-implemented` elsewhere (state.rs:1011-1027) | throws `not-implemented` honestly (mock-connector.ts:1569-1580) |

Contract-adjacent mock-only surface: `ScenarioControl` (setScenario/getScenario/setSeed/reset,
contract.ts:643-649) + 11 `MockScenarioId`s (contract.ts:651-662): standard, large-ntfs,
sd-card, btrfs-disk, lost-partition, permission-denied, disconnect-mid-scan, bad-sectors,
failing-disk, out-of-space, corrupt-session.

**Ops with zero UI consumers today**: `sessions.getSessionMeta` (no hook calls it —
queries/sessions.ts has only useSessions/useSaveSession/useLoadSession) and
`system.openPath` (the results context-menu "Open location" item has no onClick at all —
results-explorer.tsx:475-483 — and is disabled in mock mode).

### 2.2 DTO deltas the Rust engineer must know (TS contract vs dto.rs)

- `Volume` (contract.ts:102-118) vs D:21-33: Rust omits `lostPartition`, `bitlocker`,
  `letter` (always `None`, state.rs:279). Consequences downstream: no lost-partition
  badge, no BitLocker chip, and `letter === 'C'` system-drive styling never fires
  (home-page.tsx:519, health-page.tsx:145).
- `Device` (contract.ts:86-100) vs D:35-47: Rust omits `isSourceOfActiveScan`; `kind` is
  only `"virtual"` (registered images) or `"internal"` (state.rs:253-257) — the UI's
  removable/USB/SD filters (`d.kind !== 'internal'`, home-page.tsx:79-80; sd-card
  external list, sd-card-page.tsx:30) get nothing on a real Windows box until kinds are
  widened.
- `PreviewPayload` (contract.ts:328-369) vs D:203-221: only `Hex`/`Text` variants exist;
  `image`/`pdf`/`av`/`office` have no Rust source and the adapter has no wire type for
  them (tauri-connector.ts:126-128 — a future engine image payload would be mis-mapped
  through the text branch).
- `RecoveryJob` (contract.ts:414-421) vs `RecoveryJobInfo` D:402-410: no `options` on
  the wire; adapter-side reconstruction (see table #22).
- `ScanState` (contract.ts:203-213) vs D:85-96: `target` object vs `targetLabel` string;
  adapter compensates with a second `get_device_info` round-trip per `getScanState`
  call (tauri-connector.ts:172-185).
- `ResultNode.kind` (contract.ts:229) is `'file' | 'directory' | 'group'` in TS; Rust
  emits only `'file' | 'directory'` (results.rs:72). `origin` TS is 5-way
  (existing/deleted/raw/lost-path/unsaved, contract.ts:231); Rust emits only
  `existing`/`deleted` today (results.rs:88).
- `RepairFinding.where` (contract.ts:539) is produced from the Rust field `where_`
  (dto.rs:339) — serde `camelCase` renaming; `descriptionKey` values in use:
  `repair.bootSectorMismatch`, `repair.backupDbrStale` (state.rs:1044,1062).
- Wire node ids: Rust `mft-{record}` (results.rs:70); mock `f{index}`
  (mock-connector.ts:677 `nodeId.replace(/^f/, '')`). One UI component keys behavior on
  the mock's prefix: the confidence tooltip only loads `getNodeDetail` when
  `nodeId?.startsWith('f')` (confidence-badge.tsx:50) → **with the real backend the
  `confidenceReason` tooltip never fires** (ids start `mft-`).

## 3. Progress / streaming consumption (the two event ops)

### 3.1 onScanProgress

- Payload: `ScanProgressEvent` (contract.ts:175-196) — status, stage, stageProgress,
  overallProgress, bytesScanned/Total, filesFound, dataFoundBytes, errors,
  badSectorMap, etaSeconds, throughputBytesPerSecond, recoverableDuringScan,
  deviceConnected, currentPath.
- Transport: mock = 150 ms interval polling (mock-connector.ts:453-460); tauri = Channel
  `subscribe_scan_progress` with immediate snapshot prime (commands.rs:102-109,
  state.rs:393-399); engine broadcast cadence = every core `on_progress` callback
  (state.rs:825-837) plus per stage/status change. `useScanState` additionally polls
  `getScanState` at **500 ms** while status is running/starting as a fallback
  (queries/scan.ts:104-108).
- Consumption (queries/scan.ts): one external store per scanId (`useSyncExternalStore`);
  the tick sets the snapshot and:
  - on **status change** → invalidate `scanState` (scan.ts:37-40);
  - on **completed/cancelled/failed** → invalidate tree/results/count + sessions
    (scan.ts:41-49);
  - while running → invalidate tree/results/count on every **10 % progress bucket**
    (`Math.floor(overallProgress * 10)`, scan.ts:36,51-58) — this is the assumed live
    refresh cadence for browse-while-scanning.
  - store primed by a one-shot `getScanState` (scan.ts:59-67); store torn down when the
    last listener unsubscribes (scan.ts:68-82).
- Status values the UI renders: `starting/running/paused/completed/cancelled/failed`
  (scan-progress-page.tsx:75-97). `idle/pausing/resuming/stopping` exist in the TS union
  (contract.ts:143-153) but Rust never emits them (state.rs status machine) and the UI
  has no visual for them.
- Rust payload honesty (state.rs): `bytesTotal` initially volume size then
  `boot.total_sectors * bytes_per_sector` (state.rs:771-775,798);
  `bytesScanned = records_done * 1024` — a **record-count-as-KiB pseudo-metric**, not
  real bytes read (state.rs:770,829); `throughput = bytes_scanned/elapsed` (state.rs:821);
  `eta = (elapsed/fraction)*remaining` (state.rs:830-834); `errors = corrupt+torn`
  (state.rs:853); `currentPath` = the current MFT entry **name only**, not a path
  (state.rs:820); `recoverableDuringScan` and `deviceConnected` hardcoded `true`
  (state.rs:619-620); `badSectorMap` always empty; `failure.code` always `"unknown"`
  (state.rs:886-900).
- Mock payload semantics for comparison: stage weights 0.04/0.14/0.42/0.24/0.16
  (mock-connector.ts:135-141), tick 55-130 ms, `currentPath` a full synthetic path only
  during deep-walk/carve (mock-connector.ts:531-535), eta = remaining ticks × 150 ms,
  recoverableDuringScan threshold overall > 0.4 (deep-walk/carve > 0.15)
  (mock-connector.ts:600-609), device disconnect one-shot at overall > 0.38
  (mock-connector.ts:498-507), bad-sectors accumulates 1 error / 9 ticks + 14 ranges
  (mock-connector.ts:397,469-479,509-511).

### 3.2 onRecoveryProgress

- Payload: `RecoveryProgressEvent` (contract.ts:435-448).
- Transport: mock = 150 ms polling (mock-connector.ts:1059-1066); tauri = Channel
  `subscribe_recovery_progress` with snapshot prime (commands.rs:280-292); engine
  broadcast **once per completed item** (results.rs:768). No unsubscribe command —
  adapter's teardown is a no-op (tauri-connector.ts:282), and the ipc crate holds the
  sink forever (results.rs:880-891).
- Consumption (queries/recovery.ts:16-60): external store per jobId; on status change →
  invalidate job + items; when status leaves running/validating → invalidate report.
- Rust honesty: `overallProgress = processed/total`; `completedCount` = processed
  (includes failures/skips); `failedCount`/`skippedCount` **always 0** in events
  (results.rs:894-919) — the live "N ✕" failure count (recovery-page.tsx:665-667) can
  never render non-zero from the real backend; `currentFile`/`currentFileProgress`/
  `verifying`/`etaSeconds` unused. `RecoveryItem.state` never uses `'verifying'` in
  Rust (only in TS/mock).

## 4. Device landing (Home) — `/`

File: ui/src/features/device-selection/home-page.tsx (669 lines).

| Element | Lines | Value / behavior | Source op | Real core today |
|---|---|---|---|---|
| Device tiles grid ("Internal drives (N)" / removable via `?media`) | 240-261 | radiogroup; double-click = scan | `devices.listDevices` | yes (Windows) |
| Capacity bar + `free/total GB` | 593-612 | `usedRatio` and `freeBytes` computed UI-side from `Device.capacity` fields | `listDevices` → `Capacity {totalBytes, usedBytes, freeBytes}` (contract.ts:43-47) | yes — used = Σ volume $Bitmap allocated bytes (state.rs:263-269,114-122) |
| Lost-partition badge | 518,580 | shown if any `volume.lostPartition` | `listDevices` | **no** — DTO has no `lostPartition` (G-2) |
| Permission-denied / disconnected chips + banners | 192-238,581-590 | `Device/Volume.status` | `listDevices` | status always `"ok"` (state.rs:271,289) |
| Health chip ("Good"/"Caution") | 616-620 | from locked/offline status only, **not** SMART | `listDevices` | yes (trivially) |
| Volume chips row (per-volume scan buttons) | 621-642 | `v.label`, disabled on bad status | `listDevices` | yes; `letter` always null (no `C:` styling) |
| BitLocker state on drive icon | 520-524,573 | `volume.bitlocker` or locked status | `listDevices` | **no** — DTO omits it |
| Quick targets: Recycle Bin / Desktop | 52-53,267-279 | `startScan('vol-recycle-bin'\|'vol-desktop')` | `scan.startScan` | **no** — mock-only virtual devices; real startScan → `device-gone` (G-5) |
| "Select Folder" dialog | 364-494 | volume list + **hardcoded subfolder rows** (home-page.tsx:385-395: Users\Documents etc.) — the tree is UI-local; the chosen folder goes through `pickDirectory({volumeId})` then `startScan(targetId, pickedPath)` | `system.pickDirectory` + `scan.startScan(pathScope)` | pickDirectory → null (no picker); pathScope ignored by engine (G-4) |
| Recent sessions (max 3) | 288-317 | `targetLabel`, `savedAt`, `filesFound`; resume button | `sessions.listSessions` + `loadSession(fileName)` | yes (JSON .rsf; bare-name resolution works, state.rs:448-452) |
| Refresh button | 215-224 | `devices.refreshDevices` | yes |
| Help popover → lost-partition | 322-350 | navigation only | — |

## 5. Scan flow — `/scan/:deviceId/live` (the scan HUD)

File: ui/src/features/scan-progress/scan-progress-page.tsx (524 lines). The scan runs
**inside the results surface**: the page renders `ResultsExplorer liveMode` above the
status cluster (scan-progress-page.tsx:134-140).

| Element | Lines | Value | Source | Real core today |
|---|---|---|---|---|
| "Searching: <path>" full-width ticker | 144-153 | `progress.currentPath`, hidden when completed | `onScanProgress` | yes but name-only (see §3.1) |
| Circular progress gauge | 156-162 | `overallProgress` 0..1, monotonic | `onScanProgress` | yes |
| Line 1: "Quick/Advanced Scanning {percent} , Files Found: N (size)" | 164-193 | phase from `scanPhaseOf(stage)` (quick for volume-analysis/quick-index; advanced for deep-walk/carve; organizing otherwise, contract.ts:161-165); percent via `formatPercent`; count/size via `filesFound`/`dataFoundBytes` | `onScanProgress` | yes; **"Advanced Scanning" never appears** (engine skips deep-walk/carve, state.rs:803-805) so the label is always "Quick Scanning" then "Organizing" |
| Errors badge (bad-sector map hint) | 185-192 | `errors > 0` | `onScanProgress.errors` | yes (= corrupt+torn MFT records) |
| Pause/Resume buttons | 199-221 | running → pause; paused → resume | `scan.pauseScan/resumeScan` | yes |
| Stop (square) + stop-confirm dialog | 222-238,322-380 | stats grid: files found + elapsed/eta time | `scan.cancelScan` | yes |
| "Remaining time" | 242-248 | `formatDuration(etaSeconds)` when > 0 | `onScanProgress.etaSeconds` | yes (elapsed-derived estimate) |
| "Reading sector: X/Y" | 250-258 | `floor(bytesScanned/512)` / `floor(bytesTotal/512)` — **UI-side sector conversion of a bytes field that the engine fills with records×1024** | `onScanProgress` | misleading today (G-6) |
| Used time (completed) | 99-114,260-264 | `completedAt − startedAt`, 1 s local ticker while running | `scan.getScanState` | yes |
| Recover All / Recover Selected CTA | 267-285 | disabled while `!completed && !recoverableDuringScan` | `onScanProgress.recoverableDuringScan` | always true (hardcoded) |
| Device-lost modal (non-dismissable, reconnect → resume) | 288-320 | shown when `deviceConnected===false && status==='paused'` | `onScanProgress.deviceConnected` | never (hardcoded true) |
| Celebration modal | 382-443 | files found + size + verdict; one-shot per scanId via `scan-session-store` | `onScanProgress` status completed | yes |
| Live results while scanning | 134-140 | partial tree/list/count, refreshed on 10 % buckets (§3.1) | `results.*` | yes, but no visibleFraction gating (all found-so-far rows appear immediately as the walk appends) |

## 6. Results surface — `/results/:scanId` (and live mode)

Files: results-route.tsx (guard + partial banner), results-explorer.tsx (629 lines),
filter-bar.tsx (277), components/ui/results-tree.tsx (400), virtual-file-list.tsx (503),
preview-pane.tsx (511).

### 6.1 Route guard and partial state
- `ResultsRoute` verifies the scan exists via `getScanState`, else fallback page
  (results-route.tsx:22-43). A `cancelled` scan shows the partial-results banner with a
  rescan CTA reusing `params.targetId/pathScope` (results-route.tsx:45-101).

### 6.2 Toolbar (results-explorer.tsx:207-346)
- Home/Back/Up-one-level buttons (up = tree node reset, path mode only, :221-238).
- Breadcrumb: "Search results for <q>" while a search is applied (with clear ✕);
  otherwise tree-mode label + current tree node label + `{{count}} items` compact total
  (results-explorer.tsx:241-287, i18n en.ts:217). Total = last loaded page's `total`
  (results-explorer.tsx:102).
- View toggle details/icons (Segmented, :289-307) — persisted in `ui-store.viewMode`.
- Filter button with active-filter dot (:308-326). Search box: Enter-committed
  (`filter.commitSearch()`, :327-345) — the applied search goes into `ResultsFilter.search`.

### 6.3 Filter bar — every control (filter-bar.tsx)
All controls mutate `filter-store`; `resolveFilter()` (filter-store.ts:199-216) builds
the final `ResultsFilter` pushed to the backend:

| Control | Lines | Maps to ResultsFilter field | Real core support |
|---|---|---|---|
| File Type popover: 8 category checkboxes (graphics/video/audio/document/email/archive/bookmarks/other) | 96-125 | `categories: FileCategoryId[]\|null` | yes — but engine categories never include email/bookmarks (both map to "other", results.rs:20-29) |
| Custom type suffix entry ("*.doc; *.xlsx") | 126-163 | `extensions: string[]\|null` (strip `*.`/`.` on commit, filter-store.ts:150-157) | yes (case-insensitive, results.rs:167-175) |
| Date Modified popover: any/yesterday/week/month radios + custom from/to date inputs | 168-223 | `dateFrom`/`dateTo` ISO (UI converts presets via `dateRangeOf`, filter-store.ts:71-92) | yes (day-granularity approximated millis compare, results.rs:111-119,191-200) |
| File Size popover: any/tiny(<512K)/small(512K-1M)/medium(1-512M)/large(512M-1G)/huge(>1G) radios + custom min/max MB inputs | 225-276 | `sizeMinBytes`/`sizeMaxBytes` (filter-store.ts:94-121) | yes |
| "Existing" checkbox | 40-50 | `origins: ['existing']` when checked (filter-store.ts:213) | yes (engine only emits existing/deleted) |
| "Hide 0 KB files" checkbox | 52-62 | `hideEmptyFiles: boolean` | yes (results.rs:150-152) |
| Reset (clear all) | 64-69 | resets store | — |

Sort: column-header toggles in the list (name/modified/type/size/confidence;
virtual-file-list.tsx:221-261) via `sort-store.setSort` (name/type default asc, else
desc, filter-store.ts:184-196); the sort is server-side (`SortSpec`, dto.rs:164-169;
results.rs:214-242 with id tiebreak).

### 6.4 Tree panel — Path / Type / Raw modes
- Mode switcher renders only Path|Type segments; `raw` mode is reachable only via the
  breadcrumb label mapping (results-explorer.tsx:359-371; `treeModeLabel.raw` exists,
  :189-193). `setTreeMode` clears the selected node.
- Each level is its own `getResultTree(scanId, parentId, mode)` query (lazy children,
  staleTime 10 s, results-tree.tsx:290-350, queries/results.ts:23-32). Path-mode node
  ids are `dir:<path>`; type-mode `cat:<category>` (Rust, results.rs:409-413,447-448;
  mock also has `root`, `lost-paths`, `raw-all`, `lost-d*`, `recon-d*`, `ext:` ids,
  node-space.ts:707-812).
- Row shows label + `(fileCount)` compact + sr-only size (results-tree.tsx:268-272).
- **Path mode**: mock provides three top-level groups (root / lost-paths / raw-all);
  the real backend returns only first-path-segment directories capped at 500 with
  `parentHasMore` (results.rs:363-432). **Type mode**: category nodes with count+size
  (results.rs:434-463). **Raw mode**: real backend returns an **empty page** (deep scan
  deferred, results.rs:354-360); mock fabricates raw-found groups.

### 6.5 File list — columns and the pagination/virtualization contract
- Columns (details view): checkbox, Name, Date Modified, Type (extension uppercase,
  dot stripped), Size (formatBytes), Condition (confidence pill) —
  virtual-file-list.tsx:19-26,221-261,348-393.
- Rows come from `useResultsPages`: an **infinite query, page size 200**
  (`RESULTS_PAGE_SIZE`, queries/results.ts:11,38-58); `getNextPageParam` from
  `offset+pageSize < total`; virtualized with `@tanstack/react-virtual` (overscan 16,
  virtual-file-list.tsx:150-155); next page fetched on scroll within 400 px of the
  bottom with a 120 ms cooldown (virtual-file-list.tsx:157-174). So the request cadence
  is **user-scroll-driven, 200 rows per `queryResults` call**.
- Select-all is tri-state over the FULL filtered set: if `countResults` > loaded rows,
  the UI switches the selection store to filter-all mode with the count
  (results-explorer.tsx:428-445); per-row checkbox toggles ids or exclusions
  (selection-store.ts:245-298).
- Row interactions: click → activate preview pane + selection anchor; shift = range;
  ctrl/cmd = toggle; double-click = activate (results-explorer.tsx:132-148).
- Context menu (results-explorer.tsx:456-508): Recover, Preview (activates row), Open
  Location (disabled in mock; **no onClick even in tauri mode**), Select Unrecovered
  (rows with `origin !== 'existing'`, :484-493), Smart Select best files (UI-local
  heuristic over loaded rows: non-existing origin preferred, confidence-ranked,
  :162-187), Clear Selection.
- Icon view: 120-row cap, 112×82 thumbnail tiles using `getThumbnail` when
  `node.thumbnailAvailable` (virtual-file-list.tsx:428,485-502) — with the real backend
  `thumbnailAvailable` is always false (results.rs:90) so tiles always fall back to
  file icons.

### 6.6 Preview pane (right, opens on row click, closable, drag-resizable 240-560 px)
- Header: thumbnail card (`getThumbnail` gated on `node.thumbnailAvailable`,
  preview-pane.tsx:73-75), filename, light-blue Preview button (opens the modal).
- Metadata stack (preview-pane.tsx:96-149): Size (`node.sizeBytes`), Date Modified
  (`node.modifiedAt`), Path (`node.path`), Status = origin mapping
  existing/raw/deleted + extension uppercase, Recovery Chances = `ConfidenceBadge`.
- `ConfidenceBadge` renders the grade verbatim (never re-graded) and shows the
  connector's `confidenceReason` as a tooltip via `getNodeDetail` — but only when the
  node id starts with `'f'` (confidence-badge.tsx:49-52), which mock ids do and real
  `mft-*` ids do not (gap G-8).
- Preview modal body renders the 6-kind `PreviewPayload` union: image (zoom 0.25-8×),
  hex (worker-formatted offset/hex/ascii table, hex.worker.ts:22-26), text (encoding
  badge + truncated note), pdf (per-page dataUrl pager), av (metadata kv + duration),
  office (metadata + extracted text) — preview-pane.tsx:202-253,257-510. Engine today
  supplies only hex/text (§2.1 #14), so image/pdf/av/office previews never render from
  the real core.
- Bottom status bar (non-live): "Scan Completed, Files Found: {total} ({totalBytes})"
  from the last page's `total`/`totalBytes` (results-explorer.tsx:535-547,588-591);
  selection count + bytes (UI-computed over loaded rows only, :126-130); Save Session
  button (`sessions.saveSession(null)` → auto-named file); Recover CTA.

## 7. Totals / aggregates — which op supplies each

| Displayed aggregate | Where | Op |
|---|---|---|
| Home drive free/used/total | home-page.tsx:526-612 | `devices.listDevices` (core-computed from $Bitmap) |
| SD card row + external list model/size | sd-card-page.tsx:106-143 | `devices.listDevices` (header card text is static i18n) |
| Scan filesFound / dataFoundBytes / errors | scan HUD :180-193 | `onScanProgress` |
| "{count} items" breadcrumb total | results-explorer.tsx:280-285 | `queryResults` last-page `total` |
| "N results match" search header | results-explorer.tsx:248-265 | same (searchApplied from filter store) |
| Found size in completed status bar | results-explorer.tsx:542-547 | `queryResults` last-page `totalBytes` |
| Tree node (fileCount, sizeBytes) | results-tree.tsx:269-272 | `getResultTree` per level |
| Type/category counts+sizes | type tree + filter chips | `getResultTree('type')` |
| Select-all full-set count | results-explorer.tsx:435-441 | `results.countResults` |
| Selected count / selected bytes | results-explorer.tsx:125-130,549-553 | UI-computed over loaded rows (approximation) |
| Smart-select count | results-explorer.tsx:162-187 | UI-local heuristic |
| Preview metadata (size/dates/condition) | preview-pane.tsx:96-149 | `getNodeDetail` + `ResultNode` |
| "Files to recover {count} ({size})" | recovery-page.tsx:176-183 | count = selection store; **size is a UI estimate**: avgFileBytes = dataFoundBytes/filesFound (fallback 2.4 MB) × count (recovery-page.tsx:75-82) |
| Recovery queue completed/total, failed ✕ | recovery-page.tsx:656-673 | `onRecoveryProgress` (failed always 0 from real core) |
| Report done/failed/skipped tiles + processedTotal + truncatedItemLists + totalBytesWritten | recovery-page.tsx:715-757 | `getRecoveryReport` (exact counts; item lists capped 500) |
| Session filesFound/dataFoundBytes | home + backup lists | `sessions.listSessions` (`SessionMeta`) |
| Health status/score/temperature/POH/TRIM/wear/SMART rows | health-page.tsx:100-535 | `health.getHealth` (typed error today); healthScore % is **UI-derived** from status+wearPercent (:100-108) |
| SMART attribute count badge | health-page.tsx:453-455 | `getHealth` |
| Repair findings count (CTA "Fix N") | repair-page.tsx:530 | `repair.dryRunRepair` |

## 8. Recovery funnel — `/recover/:scanId`

File: ui/src/features/recovery-queue/recovery-page.tsx (844 lines).

- Entry: `?all=1` (filter-all) or `?ids=1` (explicit ids); selectedCount from the
  selection store (all-mode = allCount − exclusions).
- Destination dialog: Local|Cloud tabs (Cloud is an empty placeholder, :353-357);
  mount-point radio rows from `system.listMountPoints` showing `free/total GB`
  (:236-318). **UI-side overlap heuristic**: any `C:` path is treated as overlap-red
  (:243-245) plus whatever `validateDestination` returns; low-space warning triangle
  when `neededBytes > m.freeBytes` (:246).
- Manual path input + collision radios (rename/overwrite/skip) under "Advanced"
  (:359-409); validation runs on row select, on blur, and before start
  (`system.validateDestination`, :116-141,384).
- **"Enable file repair" switch defaults ON** (:105-111) — but the real backend rejects
  `fileRepair:true` at `startRecovery` with `not-implemented` (results.rs:563-566), so
  the default real-backend flow fails until the user turns it off (gap G-1).
- Insufficient-space modal gate on `reason === 'out-of-space'` with reselect →
  `pickDirectory({excludeDeviceId: source})` (:501-548). `pickDirectory` returns null
  today → the manual typed path remains the only way to choose a destination.
- Job view once `jobId` exists: `RecoveryQueue` = progress card
  (`onRecoveryProgress`: percent, currentFile, completed/total, failed ✕, verifying,
  eta) + item list (`getRecoveryItems` offset 0 limit 500, show-more +200 local
  pagination, :592-635) + report card (`getRecoveryReport`).
- Cancel with confirm dialog → `cancelRecovery` (:553-590).
- Report card: success/partial/failed variants; `done = processedTotal − failed −
  skipped` over `processedTotal`; three stat tiles; failed list (first 20 with
  reasonKey tooltip); lists-truncated note; totalBytesWritten + verified flag; JSON
  export via browser download (client-side blob, :679-802).
- Mock behavior the UI is tested against: ~4 % deterministic per-item failures,
  skip/` (1)` rename suffixes per collision policy, 120 ms job ticks, recover-all
  batching to finish in bounded wall time (mock-connector.ts:988-1017,1180-1225).

## 9. Sessions

- Resume banner/list on Home (top 3) and the full list on `/backup` (Scan Snapshot
  page): `targetLabel`, `savedAt`, `filesFound`, per-file; open → `loadSession(fileName)`
  → navigate `/results/{scanId}` (home-page.tsx:288-317, backup-page.tsx:22-27,116-141).
- Save: results explorer "Save Session" → `saveSession(scanId, null)` → auto-named
  `auto_<target>_<iso>.rsf` (state.rs:411-417) or mock `auto_<volumeId>_<iso>.rsf`
  (mock-connector.ts:570-580).
- A saved session is expected to contain (real format, state.rs:567-574): version 1,
  `SessionMeta` (id, fileName, savedAt, targetLabel, filesFound, dataFoundBytes,
  completed), the original `ScanParams`, the engine `FileNode[]` (full MFT records
  incl. timestamps/runs), and the record→path map. Loaded scans are marked
  `completed`/stage `done` with no live volume handle — preview/recovery on a loaded
  session fail with preview-missing-data-style errors (results.rs:497-508 requires an
  open `volume`, which only live scans have).
- Mock injects `corrupt-session` (session-corrupt on auto_ files,
  mock-connector.ts:916-918).

## 10. Other pages

- **`/sd-card`** (sd-card-page.tsx): static hero card (i18n labels "Others 58 GB",
  "Disk 2" — not data-driven), expandable external device list (`kind==='sd'||'usb'`)
  with per-device scan buttons, SDR/SSR/DVR feature cards, "Search for Lost Data" CTA
  → `startScan`. External list is empty on the real backend (no sd/usb kinds).
- **`/health`** (health-page.tsx): physical-device picker (reuse of device cards),
  health score ring (UI-derived %), 4 KPI tiles (temperature, power-on hours, class,
  TRIM/wear; the "· 512B" sub-label is hardcoded, :402-404), SMART attribute table with
  count badge. All data from `health.getHealth` → **typed error today**, rendered as a
  "not available" empty state with retry (health-page.tsx:215-222).
- **`/repair`** (repair-page.tsx): the primary 2-step file-repair flow (dropzone →
  queue) is **entirely UI-local** — hardcoded `SAMPLE_REPAIR_FILES` (:35-54), local
  status flips, "Repair All" only mutates local state (:121-125); no contract op. The
  "Advanced Repair" workbench is real: device chips, `dryRunRepair` findings list,
  consent checkbox + typed `REPAIR` token + `applyRepair(consentToken)` (:505-531),
  `getUndoLog` list, `undoRepairs` rollback. Apply/undo are honest not-implemented
  errors; undo log is always empty → the rollback button never renders.
- **`/lost-partition`** (lost-partition-page.tsx): **both steps are UI-local** —
  `RESCUE_DISK_SPECS` hardcodes Disk 0/1/2 cards, partition segment bars, and the found
  partitions table incl. LBA ranges and "High/Lost" recoverability (:48-128); the CTA
  calls real `startScan` on the matching device id or the first disk (:152-170). No
  lost-partition ops exist in the contract; `Volume.lostPartition` is the only hook and
  the Rust DTO omits it.
- **`/settings`** (settings-page.tsx): theme (7 modes), scale (100/150/200 %, CSS zoom,
  localStorage), density, language — all local; diagnostics copy-log (local ring
  buffer); About table: version (`getAppInfo`), connector-mode badge
  (mock=warning/tauri=success), engine status (`getDriverStatus` — renders
  "✕ — (idle)" honestly today), licenses placeholder text.
- **About dialog** (about-dialog.tsx): 5 rows from `getAppInfo` + `getDriverStatus`.
- **Activation dialog** (activation-dialog.tsx): purely visual — paste/uppercase input,
  Activate sets a local "provider unavailable" message (:58-64); **no licensing op in
  the contract**.
- **Dev panel** (dev-panel.tsx, DEV builds only): scenario select, seed, language,
  density, perf overlay (local FPS/long-task meter), reset — all via `scenarioControl()`
  (null on the real connector → panel hides).

## 11. UI-state matrix (per surface)

| State | Home | Scan HUD | Results | Recovery | Health | Repair |
|---|---|---|---|---|---|---|
| Initial/loading | skeletons (home-page.tsx:145-156) | starts `starting` | skeleton grid (results-route.tsx:28-39; explorer :389-394) | mount skeletons (:237-240) | skeletons (:69-84,210-214) | skeletons (:408-449) |
| Streaming/live | — | ticker + partial results (10 % bucket refetch) | liveMode hides its own status bar | per-item events | — | — |
| Paused | — | paused title + resume; device-lost modal | — | — | — | — |
| Cancelled/partial | — | stop-confirm → markStopped | partial banner + rescan (:45-101) | `cancelled`/`completed-partial` report variant | — | — |
| Complete | — | celebration modal, frozen used-time | status bar w/ totals | success report + JSON export | — | toast |
| Error | device error empty state + retry | failure → fallback page on reload | fallback page; tree/list row errors inline | toast + invalid-destination alert | "not available" empty state + retry | alert / toast |
| Empty | no-devices empty state | — | empty/no-filter empty states | — | no-devices empty state | no-findings empty state |

Toast-based error surface: every mutation onError uses `reasonKey` when present
(e.g. home-page.tsx:94-99,138-141), matching the contract's "machine code + i18n key"
principle (contract.ts:49-54).

## 12. UI→core demand list — the gaps (what the real core must grow)

Priority-ordered; each names the UI surface that breaks today.

- **G-1 Recovery "Enable file repair" default ON vs engine refusal.** UI default
  `fileRepair: true` (recovery-page.tsx:105-111); engine rejects the whole job with
  `not-implemented` (results.rs:563-566). Either implement repair or flip the default
  and disable the switch (like Open Location does for mock).
- **G-2 Device richness.** Real `Volume` lacks `letter` (system-drive styling, C:\
  folders, SD header), `bitlocker`, `lostPartition`; `Device` lacks
  `isSourceOfActiveScan` and only internal/virtual kinds; `serial` empty
  (state.rs:245-297). Home/SD/health pickers and the lost-partition badge degrade.
- **G-3 `Reading sector: X/Y` is a mislabel for the current engine metric.**
  `bytesScanned` is MFT-records×1024 (state.rs:770,829) — the HUD divides by 512 and
  presents it as sectors (scan-progress-page.tsx:120-121). Either emit real bytes read
  or expose a records-based field with its own label.
- **G-4 `pathScope` is accepted but ignored** (state.rs:319 only uses target_id). The
  Select Folder flow sends a real path (home-page.tsx:110-125); scans must scope to it
  (the mock implements scope masks; node-space.rs equivalent is a core TODO).
- **G-5 Virtual quick targets.** Recycle Bin / Desktop tiles call
  `startScan('vol-recycle-bin'/'vol-desktop')` (home-page.tsx:52-53,267-279) — real
  backend has no virtual devices → `device-gone`. Core needs either virtual targets or
  the tiles must be removed for tauri mode.
- **G-6 Preview kinds.** Engine emits hex/text only; the UI renders 6 kinds and the
  adapter has no wire mapping for image/pdf/av/office (tauri-connector.ts:126-128).
  256 KiB overall cap is far below the mock's per-kind behavior; thumbnails always
  absent (`thumbnailAvailable` false, `getThumbnail` null).
- **G-7 `getSessionMeta` bare-name inconsistency.** `loadSession` resolves bare file
  names against the sessions dir (state.rs:448-452) but `getSessionMeta` does not
  (state.rs:535-545) — harmless today because nothing calls it, but any future caller
  passing `SessionMeta.fileName` (as the UI does for load) will hit session-not-found.
- **G-8 Confidence tooltip prefix gate.** `ConfidenceBadge` only queries detail for ids
  starting `'f'` (confidence-badge.tsx:49-52); real ids are `mft-*` (results.rs:70) →
  `confidenceReason` tooltips never appear. Fix is one-character-scale UI-side, but it
  is a live seam break to track.
- **G-9 Raw tree + origins.** `raw` tree mode returns empty (results.rs:354-360) and
  `origin` never leaves existing/deleted, so "Select Unrecovered", the raw tree tab,
  and path-mode lost-paths/raw-all groups have no data. Deep scan (carve) is the
  backing demand.
- **G-10 Destination overlap at validation time.** `validateDestination` ignores
  `sourceDeviceId` (commands.rs:397) so the UI's hard-overlap refusal path
  (recovery-page.tsx:418-444) never triggers from the backend; overlap surfaces only
  per-item as `destination-overlap` at write time. The UI's own C:-is-overlap
  heuristic (:243-245) partially papers over it.
- **G-11 Recovery event fidelity.** `failedCount`/`skippedCount` always 0 in progress
  events, `currentFile`/`currentFileProgress`/`verifying`/`etaSeconds` unused
  (results.rs:894-919) — the live queue shows less than the mock trains users to
  expect; final counts only appear via the report.
- **G-12 Health.** `getHealth` is a typed error; the whole Health page is an error
  empty state on the real backend (SMART deferred per docs/ROADMAP.md).
- **G-13 Recovery progress unsubscribe leak.** The adapter's `onRecoveryProgress`
  teardown is a no-op (tauri-connector.ts:282) and ipc keeps the Channel sink alive
  forever (results.rs:880-891) — a per-job leak, minor but real.
- **G-14 Native picker.** `pickDirectory` always null (commands.rs:442-450, dialog
  plugin conflict); the typed-path input carries the flow.

## 13. Cadence summary (what the UI assumes)

| Stream / query | Cadence the UI is built for | Real backend today |
|---|---|---|
| `onScanProgress` | mock 150 ms; UI renders every tick; refetches tree/list/count at each 10 % progress bucket; `getScanState` poll 500 ms while running | per-engine-progress-callback (MFT walk fractions) + stage/status transitions; also 500 ms state poll |
| `onRecoveryProgress` | mock 150 ms rich ticks (currentFile, eta, per-item progress) | one broadcast per completed item, sparse fields |
| `queryResults` pages | 200 rows/request, scroll-edge triggered (400 px, 120 ms cooldown) | same contract; limit clamp 1..10,000 |
| `getResultTree` levels | on expand (staleTime 10 s) | same |
| `countResults` | on filter change + 10 % scan buckets (staleTime 5 s) | same |
| `getScanState` | 500 ms while running/starting; on demand otherwise | same |
| preview / thumbnail / nodeDetail | on selection; preview staleTime 60 s retry 0; thumbnail staleTime ∞ | same |
| health | staleTime 60 s retry 0 | typed error, rendered terminally |
| mounts | staleTime 30 s | real on Windows |
| appInfo / driverStatus | staleTime ∞ | real |

## 14. Unverified / notes

- serde `camelCase` rename of the Rust `where_` field (dto.rs:339,358) is intended to
  serialize as `where` (matching the TS `RepairFinding.where`, contract.ts:539). I did
  not run cargo to confirm serde's exact handling of a trailing underscore; the RUST
  sheet owner should verify the wire key once (`repair.where` vs `repair.where_`).
- `failing-disk` scenario is in the contract union but not in the dev panel's list
  (dev-panel.tsx:68-79) — mock-only nuance; not verified whether the mock still
  implements it.
- i18n: `en` + `zh-CN` full parity assumed from tests (not re-run); key strings cited
  from ui/src/i18n/en.ts (e.g. `home.title` :87, `scan.quickScanning` :177,
  `scan.readingSector` :180, `results.countOnly` :217, `recovery.filesToRecover`
  :325).
- (Fixed 2026-12-02 — this conclusion was stale) `ui/src-tauri/` NO LONGER EXISTS: the
  old dev shell was removed when the real shell landed (verified by `ls ui/`; the removal
  is recorded in worklog.md Task 5 / docs/audits/CORE-STATE.md's counting note). The one
  and only shell is root `src-tauri` (diskwizard-app, 39 commands, tauri.conf.json with
  `frontendDist: "../ui/dist"`).
