# UI EXPECTATIONS — Phase 4 wiring contract from the UI side

Survey date: 2026-12-02. Scope: `ui/src` as it exists TODAY (React 19 + TS).
Every claim cites `file:line` (paths relative to `ui/`). This sheet is the
map of what the UI does and what it expects the backend to provide.

---

## 1. Connector architecture (`ui/src/connector/**`)

Files: `contract.ts` (783 lines), `index.ts` (51), `mock/mock-connector.ts`
(1697), `mock/fixtures.ts` (568), `mock/node-space.ts` (945), `mock/rng.ts`
(27), `tauri/tauri-connector.ts` (357).

### 1.1 The interface

`RecoveryConnector` (contract.ts:751-761) is the single boundary. Nine
domains: `devices`, `scan`, `results`, `preview`, `sessions`, `recovery`,
`health`, `repair`, `system`. Header comment (contract.ts:2-13): "the UI
talks ONLY to this interface (via src/queries). Swapping the Mock Connector
for a real IPC bridge must require zero changes above this layer"; "No
UI-side intelligence that belongs in the backend (no filesystem parsing, no
confidence re-grading, no scan orchestration)"; errors carry machine codes +
i18n reason keys, "the UI never string-matches error text".

Key shared primitives (contract.ts:20-47): `Iso8601`, `FileCategoryId`
(8 values: graphics/video/audio/document/email/archive/bookmarks/other),
`ConfidenceGrade` (excellent/good/fair/poor/unknown — "comes from the
connector; the UI never re-grades", contract.ts:25-26), `DeviceKind`
(internal/usb/sd/optical/virtual), `VolumeFs` (10 values + unknown),
`DeviceStatus`, `Capacity {totalBytes,usedBytes,freeBytes}`,
`ConnectorError {code, reasonKey?, detail?}` with 30 error codes
(contract.ts:56-86).

### 1.2 How the active connector is chosen

`connector/index.ts:17-20`: `connectorMode()` reads `import.meta.env
.VITE_CONNECTOR` — `'tauri'` selects the real adapter, ANYTHING else
(including unset) selects mock. This is a **build-time env var**, not
runtime detection. `createBackend()` (index.ts:27-33) runs once at module
load; `export const connector` (index.ts:35) is the app-wide singleton.
There is NO `.env` file in the repo and no npm script sets `VITE_CONNECTOR`
(package.json scripts, ui/package.json:11-27) — so `pnpm dev` runs mock by
default; the tauri shell must inject the env var.

Two more decisions at the connector layer:

- `scenarioControl()` (index.ts:41-50) returns the mock-only scenario API or
  `null` on the real connector; the dev panel hides controls when null
  (features/dev-panel/dev-panel.tsx uses `useScenarioControl`).
- `isTauriRuntime()` (lib/runtime.ts:18-20) checks
  `window.__TAURI_INTERNALS__` — runtime detection used to gate window
  chrome (components/ui/window-controls.tsx:150) and as a hard guard inside
  the real connector: `call()` throws `not-implemented` when invoked outside
  the Tauri shell (tauri-connector.ts:113-122) — "Never simulate engine data
  here".

Architecture is enforced by eslint boundaries + `scripts/arch-lint.mjs`
(index.ts:6-8): components never import the connector directly; only
`src/queries/**` does.

### 1.3 Mock connector

`MockConnector` class (mock-connector.ts:224) with 11 scenario ids
(contract.ts:771-782: standard, large-ntfs, sd-card, btrfs-disk,
lost-partition, permission-denied, disconnect-mid-scan, bad-sectors,
failing-disk, out-of-space, corrupt-session), deterministic seed 42
(mock-connector.ts:226), `setScenario/setSeed/reset` rebuild the world
(mock-connector.ts:246-268). Timing: progress ticks 100–250 ms, cancel within
300 ms (mock-connector.ts:5-6); actual tick interval is 55–105 ms
(mock-connector.ts:416) with a 150 ms poll for `onScanProgress`
(mock-connector.ts:457-464) and 150 ms for `onRecoveryProgress`
(mock-connector.ts:1056-1064).

Mock owns: device fixtures (`fixtures.ts:382 fixturesFor`), a full synthetic
result space (`node-space.ts: NodeSpace` with query/count/typeTree/rawTree/
pathTreeChildren, node-space.ts:576-907), stage machine with weights
volume-analysis .04 / quick-index .14 / deep-walk .42 / carve .24 /
tree-build .16 (mock-connector.ts:139-144), ETA/throughput simulation
(mock-connector.ts:522-525), preview-kind inference by extension
(mock-connector.ts:119-134 + 66-117 ext sets), synthetic images/pages
(mock-connector.ts:836-880), and destination validation by drive-letter
overlap (mock-connector.ts:1580-1619).

### 1.4 Tauri connector

`createTauriConnector()` (tauri-connector.ts:166-357) implements the same
nine domains via `invoke` + Tauri 2 `Channel` (tauri-connector.ts:13). It
keeps a device cache (tauri-connector.ts:167-184), maps Rust `AppError`
`{code,message,reasonKey}` to `ConnectorError` via `wrapError`
(tauri-connector.ts:94-111, code validated against the 30-code list at
tauri-connector.ts:48-79), and re-hydrates two wire shapes:
`ScanStateWire` (get_scan_state returns `targetLabel`; connector resolves
the full Device itself, tauri-connector.ts:130-140 + 202-215) and hex
preview bytes arriving as JSON number arrays converted to `Uint8Array`
(`PreviewWire`, tauri-connector.ts:142-156 + 239-256). Notable honest gaps:
`getThumbnail` always returns `null` (tauri-connector.ts:257),
`onRecoveryProgress` unsubscribe is a no-op stub (tauri-connector.ts:313),
`getRecoveryState` options fall back to a DEFAULT constant because the
backend wire type has no options field (tauri-connector.ts:158-164 + 285-300),
`pickDirectory` drops the hint argument (tauri-connector.ts:350).

Feature-to-connector routing (both connectors, same nine domains): devices
→ `listDevices/getDeviceInfo/refreshDevices`; scan →
`startScan/pauseScan/resumeScan/cancelScan/getScanState/onScanProgress`;
results → `getResultTree/queryResults/getNodeDetail/countResults`; preview →
`requestPreview/getThumbnail`; sessions →
`saveSession/listSessions/loadSession/getSessionMeta`; recovery →
`startRecovery/cancelRecovery/getRecoveryState/getRecoveryItems/
onRecoveryProgress/getRecoveryReport`; health →
`getHealth/listHealthDevices/getSmartData`; repair →
`dryRunRepair/applyRepair/getUndoLog/undoRepairs`; system →
`getDriverStatus/getAppInfo/validateDestination/pickDirectory/
listMountPoints/openPath`.

---

## 2. Tauri invoke() call sites — command, args, return type

All 37 call sites live in ONE file: `tauri-connector.ts` (verified via grep:
no other file calls `invoke`, only `@tauri-apps/api/window` imports exist
elsewhere in shell.tsx/window-controls.tsx for window chrome). All go through
`call<T>(cmd, args)` (tauri-connector.ts:113-128). Command names use
snake_case; the Rust side (src-tauri/src/commands.rs:49-536, 37 commands)
matches exactly.

| Command | Args | Expected return (TS) | Line |
|---|---|---|---|
| `list_devices` | — | `readonly Device[]` | tauri-connector.ts:188 |
| `get_device_info` | `{deviceId}` | `Device` | tauri-connector.ts:173 |
| `refresh_devices` | — | `readonly Device[]` | tauri-connector.ts:191 |
| `start_scan` | `{params: ScanParams}` | `{scanId: string}` | tauri-connector.ts:196 |
| `pause_scan` | `{scanId}` | `void` | tauri-connector.ts:199 |
| `resume_scan` | `{scanId}` | `void` | tauri-connector.ts:200 |
| `cancel_scan` | `{scanId}` | `void` | tauri-connector.ts:201 |
| `get_scan_state` | `{scanId}` | `ScanStateWire` (target resolved separately) | tauri-connector.ts:203 |
| `subscribe_scan_progress` | `{scanId, channel}` | Channel stream | tauri-connector.ts:219 |
| `unsubscribe_scan_progress` | `{scanId}` | `void` | tauri-connector.ts:221 |
| `get_result_tree` | `{scanId, parentId, mode}` | `TreePage` | tauri-connector.ts:226-227 |
| `query_results` | `{scanId, filter, sort, page}` | `ResultsPage` | tauri-connector.ts:228-233 |
| `get_node_detail` | `{scanId, nodeId}` | `NodeDetail` | tauri-connector.ts:234-235 |
| `count_results` | `{scanId, filter}` | `number` | tauri-connector.ts:236 |
| `request_preview` | `{scanId, nodeId}` | `PreviewWire` (hex/text only typed) | tauri-connector.ts:240 |
| `save_session` | `{scanId, path}` | `SessionMeta` | tauri-connector.ts:260 |
| `list_sessions` | — | `readonly SessionMeta[]` | tauri-connector.ts:261 |
| `load_session` | `{path}` | `{scanId: string}` | tauri-connector.ts:263 |
| `get_session_meta` | `{path}` | `SessionMeta` | tauri-connector.ts:266 |
| `start_recovery` | `{scanId, selection, destination, options}` | `{jobId: string}` | tauri-connector.ts:275-276 |
| `cancel_recovery` | `{jobId}` | `void` | tauri-connector.ts:284 |
| `get_recovery_state` | `{jobId}` | `{jobId,scanId,nodeIds,destination,status}` | tauri-connector.ts:286-292 |
| `get_recovery_items` | `{jobId, offset, limit}` (FLATTENED, not `{page}`) | `readonly RecoveryItem[]` | tauri-connector.ts:302-304 |
| `subscribe_recovery_progress` | `{jobId, channel}` | Channel stream | tauri-connector.ts:312 |
| `get_recovery_report` | `{jobId}` | `RecoveryReport` | tauri-connector.ts:315 |
| `get_health` | `{deviceId}` | `DiskHealth` | tauri-connector.ts:318 |
| `list_health_devices` | — | `readonly HealthDevice[]` | tauri-connector.ts:319-321 |
| `get_smart_data` | `{deviceId}` | `SmartData` | tauri-connector.ts:322 |
| `dry_run_repair` | `{deviceId}` | `RepairDryRun` | tauri-connector.ts:325 |
| `apply_repair` | `{deviceId, options:{consentToken}}` | `{applied: number}` | tauri-connector.ts:326-328 |
| `get_undo_log` | `{deviceId}` | `readonly RepairUndoEntry[]` | tauri-connector.ts:333-334 |
| `undo_repairs` | `{deviceId}` | `{rolledBack: number}` | tauri-connector.ts:336-337 |
| `get_driver_status` | — | `DriverStatus` | tauri-connector.ts:342 |
| `get_app_info` | — | `AppInfo` | tauri-connector.ts:343 |
| `validate_destination` | `{path, sourceDeviceId, neededBytes}` | `DestinationValidation` | tauri-connector.ts:344-346 |
| `pick_directory` | (hint dropped) | `string \| null` | tauri-connector.ts:350 |
| `list_mount_points` | — | `readonly MountPoint[]` | tauri-connector.ts:351-353 |
| `open_path` | `{path}` | `void` | tauri-connector.ts:354 |

Return-shape definitions the backend must satisfy: `Device`/`Volume`
(contract.ts:92-124), `ScanProgressEvent` (contract.ts:181-202),
`ScanState` (contract.ts:209-219), `TreeNode`/`TreePage`
(contract.ts:259-274), `ResultsFilter` (contract.ts:279-292),
`ResultsPage` (contract.ts:294-302), `NodeDetail` (contract.ts:304-312),
`PreviewPayload` 6 kinds (contract.ts:334-375), `SessionMeta`
(contract.ts:389-397), `RecoveryJob/Item/ProgressEvent/Report`
(contract.ts:420-472), `DiskHealth` (contract.ts:513-524), the full
`SmartData` unified model (contract.ts:602-628, ~30 nullable fields +
provenance map), `RepairDryRun/UndoEntry` (contract.ts:648-677),
`DriverStatus/AppInfo/MountPoint/DestinationValidation` (contract.ts:693-722).

Wiring gotchas: `query_results` sends `{filter, sort, page}` as nested
objects (tauri-connector.ts:230-233) while `get_recovery_items` flattens
`page` into `offset`/`limit` (tauri-connector.ts:305-307) — the backend must
accept both shapes as written. `overallProgress`/`stageProgress` are 0..1
fractions, never percents (contract.ts:184-188).

---

## 3. Event / channel listen() call sites

The UI never uses `tauri Event.listen()`. Two Tauri 2 `Channel<T>` streams
exist, both created in the connector layer and consumed through
`useSyncExternalStore` wrappers in queries:

### 3.1 Scan progress — `subscribe_scan_progress`

- Creation: `new Channel<ScanProgressEvent>` with `onmessage = cb`
  (tauri-connector.ts:216-223); unsubscribe calls `unsubscribe_scan_progress`
  and swallows errors.
- Mock equivalent: 150 ms `setInterval` poll emitting `toProgress(rt)`
  snapshots (mock-connector.ts:457-464).
- Consumer: `getScanStore()` (queries/scan.ts:21-83) — one external store
  per scanId. Store behavior: on each event it (a) invalidates the
  `scanState` query when `status` changes; (b) when status hits
  completed/cancelled/failed it invalidates `tree`, `results`, `count`,
  `sessions` queries (scan.ts:38-49); (c) while running it invalidates
  tree/results/count each time `Math.floor(overallProgress*10)` advances a
  bucket (scan.ts:36, 50-55); (d) unsubscribes when the last listener leaves
  (scan.ts:72-78); (e) primes itself from `getScanState` if no event arrived
  yet (scan.ts:58-67).
- What the UI renders from `ScanProgressEvent` (features/scan-progress/
  scan-progress-page.tsx): status (75), overallProgress (76, gauge),
  stage→phase label via `scanPhaseOf` (79; contract.ts:167-171),
  filesFound/dataFoundBytes (183-185), errors count badge (187-194),
  deviceConnected for the device-lost modal (78, 307-337),
  recoverableDuringScan gating the Recover button (291-296),
  currentPath ticker (144-153), etaSeconds as "Remaining time"
  (259-265), bytesScanned/bytesTotal as "Reading sector: X/Y"
  (120-121, 270-275). `badSectorMap`, `throughputBytesPerSecond`,
  `stageProgress` are carried in the contract but NOT rendered by any
  component today (formatThroughput exists unused, lib/format.ts:122-125).

### 3.2 Recovery progress — `subscribe_recovery_progress`

- Creation: `new Channel<RecoveryProgressEvent>` (tauri-connector.ts:309-313);
  unsubscribe is a no-op `() => undefined` (line 313) — mock clears its
  interval (mock-connector.ts:1064).
- Consumer: `getJobStore()` (queries/recovery.ts:22-61) — invalidates
  `job`/`jobItems` on status change and `report` when status leaves
  running/validating (recovery.ts:36-43).
- Rendered by `QueueProgress` (recovery-page.tsx:637-677): overallProgress
  (percent + bar), currentFile, completedCount/totalCount, failedCount,
  verifying flag, etaSeconds; done = status not running/validating (641).

Both streams deliver full-state snapshots (not deltas), 150 ms cadence in
mock; the UI tolerates any cadence (comment scan.ts:112-114: "The 100–250 ms
mock ticks render directly").

Window-level events (not backend channels): `onResized` on the Tauri window
with 120 ms debounce to refresh maximize state (window-controls.tsx:123-148);
a 1 s `window.setInterval` for elapsed-time display (scan-progress-page.tsx:102-107);
`keydown` Escape listener to close the preview pane (results-explorer.tsx:104-113).

---

## 4. Stores and queries layers

### 4.1 Stores (`ui/src/stores/`, zustand)

- `filter-store.ts` — `ResultsFilterUi` (13-32): treeMode ('path'|'type'|
  'raw'), treeNodeId, search + debounced searchApplied, categories[]
  (FileCategoryId), datePreset ('any'|'yesterday'|'week'|'month'|'custom')
  + dateFrom/dateTo (yyyy-MM-dd), sizePreset
  ('any'|'tiny'|'small'|'medium'|'large'|'huge'|'custom') + sizeMin/sizeMax
  (MB strings), extensionInput + extensions[], existingOnly, hideEmptyFiles.
  `dateRangeOf` (71-92) and `sizeRangeOf` (94-121) convert presets to ISO
  dates / byte bounds — **preset→bounds math is UI-local** (tiny <512KB,
  small 512KB-1MB, medium 1MB-512MB, large 512MB-1GB, huge >1GB).
  `resolveFilter()` (199-216) builds the wire `ResultsFilter`:
  `origins: existingOnly ? ['existing'] : null`. `useSortStore` (184-196):
  default `modified desc`, toggles asc/desc; name/type default asc (192).
- `scan-session-store.ts` — `active/known/celebrationSeenFor` +
  `setActiveScan/markScanStopped/setActiveStatus/markCelebrationSeen`
  (8-49). In-memory only (lost on reload); `useStartScan` seeds it
  (scan.ts:89-96), cancel marks stopped (scan.ts:150-161), the scan page
  observes completion to retire 'active' (scan-progress-page.tsx:89-97).
- `selection-store.ts` — two modes (12-27): 'ids' (explicit Set) or 'all'
  (filter snapshot `allFilter` + `allCount` captured at select-all, minus
  `exclusions`). `selectedCountOf` (85-92) computes
  `allCount - exclusions.size` or `ids.size`. Select-all captures the
  RESOLVED filter payload + countQuery total (results-explorer.tsx:434-444)
  so the recovery "kind: all" selection reuses it (recovery-page.tsx:478-483).
- `ui-store.ts` — viewMode details/icons, previewPaneWidth clamped 240-560
  (52), sidebarCollapsed persisted to `localStorage['rw.ui.sidebarCollapsed']`
  (8-17, 53-71), devPanelOpen, perfOverlayVisible.

### 4.2 Queries (`ui/src/queries/`, react-query)

`client.ts:4-16` — retry 1, staleTime 5 s, gcTime 5 min,
refetchOnWindowFocus false; full key map at client.ts:18-42.

- `devices.ts` — `useDevices` (list), `useRefreshDevices` mutation writes
  the fresh list straight into the cache (12-20).
- `scan.ts` — `useStartScan` (89-97), `useScanState` with conditional
  500 ms polling ONLY while status is running/starting (99-109),
  `useScanProgress` external store (112-128), `usePauseScan/useResumeScan/
  useCancelScan` (134-161).
- `results.ts` — `RESULTS_PAGE_SIZE = 200` (11); `filterKeyOf` = JSON of
  the filter (13-15); `useResultTree` (21-32, staleTime 10 s);
  `useResultsPages` infinite query, `getNextPageParam` from
  `offset+pageSize < total` (34-55); `useCountResults` (58-66);
  `useNodeDetail` (68-74); `useThumbnail` staleTime Infinity (76-83).
- `preview.ts` — `usePreview` staleTime 60 s, `retry: false` ("preview
  failures are terminal diagnostics", preview.ts:13).
- `sessions.ts` — `useSessions/useSaveSession/useLoadSession`; load
  invalidates the whole `['scan', scanId]` subtree (20-29).
- `recovery.ts` — progress store (22-61), `useStartRecovery` (66-84),
  `useRecoveryProgress` (86-93), `useRecoveryJob` (95-101),
  `useRecoveryItems` fetches `{offset:0, limit:500}` (103-109),
  `useCancelRecovery` (111-120), `useRecoveryReport` (122-128).
- `health.ts` — `useHealth` (staleTime 60 s, retry false),
  `useHealthDevices` (['health-devices'] key, staleTime 60 s,
  retry false, 21-33), `useInvalidateHealth` invalidates both keys (36-42).
- `repair.ts` — `useRepairDryRun` (retry false), `useApplyRepair` mutation
  takes a consentToken string (14-23), `useUndoLog`, `useUndoRepairs`.
- `system.ts` — `useAppInfo/useDriverStatus` staleTime Infinity,
  `useMountPoints` 30 s, `useValidateDestination` mutation keyed by
  sourceDeviceId ("the scan TARGET — connector resolves volumes to the
  owning device for the overlap refusal", 29-37), `usePickDirectory` (39-44).
- `dev.ts` — `useConnectorMode` reads `AppInfo.connectorMode`
  ('mock'|'tauri'|'loading', 6-13); `useScenarioControl` (19-25).

---

## 5. Feature surfaces (`ui/src/features/**`)

### 5.1 Device selection / Home (`device-selection/home-page.tsx`, 670 lines)

Renders: title + circular refresh, "Internal drives (N)" card grid
(DeviceCard: 3D icon, compact label, capacity bar, free/total GB, volume
chips clickable to scan a volume, lost-partition badge, locked/offline
hints, 499-645), "Specify a location" quick targets (Recycle Bin
`vol-recycle-bin`, Desktop `vol-desktop` as HARDCODED ids 52-53; Select
Folder dialog with HARDCODED Windows folder names `Users\Documents` etc.
386-395, then real `pickDirectory`), recent sessions (first 3, resume →
`/results/${scanId}`, 288-317), footer "Search for Lost Data" starts the
scan on the selected device (353-362). `?media=1` toggles
internal/removable (75-81). States: loading skeletons (145-156), error
retry+refresh (158-176), empty+refresh (178-190), permission/disconnected
banners (192-238). Values from `listDevices`: label/model, capacity
{total,used,free}, volumes[].{label,letter,fs,status,bitlocker,
lostPartition}. Double-click card = scan; `beginScan` navigates
`/scan/${targetId}/live?scanId=...` (87-100).

`sd-card-page.tsx` (315 lines): same queries; filters `kind==='sd'||'usb'`
(30); the top card is a static styled row; "show all external devices"
toggle; beginScan identical (37-48). `lost-partition-page.tsx` (487):
device list filtered by `canScanWholeDisk` (147); deep-scan CTA calls
`startScan` on the whole device (158); the partition table itself renders
from a HARDCODED `RESCUE_DISK_SPECS` array (48-120), NOT from the
connector — wiring gap for `LostPartitionHint`.

### 5.2 Scan flow (`scan-progress/scan-progress-page.tsx`, 541 lines)

Renders the 3-pane `ResultsExplorer liveMode` INSIDE the scan (133-140),
the "Searching: path" ticker strip (144-153), and the bottom control
cluster: circular ProgressGauge on `overallProgress` (157-162), status
line "Quick/Advanced Scanning, Files Found: N (size)" (164-195), failure
line from `scanState.data.failure.{code,message}` (197-210), pause/resume/
stop (212-255), "Remaining time | Reading sector X/Y" (257-281), Recover
All/Selected gated by `recoverableDuringScan` (284-302). Device-lost modal
(`deviceConnected===false && paused`, 78, 307-337): non-dismissable,
resume = reconnect. Stop-confirm shows {filesFound, elapsed} and calls
`cancelScan` → navigate `/results/${scanId}` (339-397). Completion
celebration shows filesFound + dataFoundBytes → results (399-460),
one-shot per scanId via `celebrationSeenFor`. States from
ScanProgressEvent.status: starting (default 75), running, paused,
completed, cancelled, failed.

### 5.3 Results explorer (`results-explorer/`, 630 lines main file)

Toolbar (208-346): nav buttons, breadcrumb ("Search results for q" or tree
node label + compact total, 248-286), details/icons toggle, Filter button
with active dot, search (Enter commits, 328-344). Left tree: path/type
segmented + ResultsTree on `useResultTree` (354-381). Center:
VirtualFileList — loading skeletons (389-393), empty states split by
"hasActiveFilters" (395-412), 6-item context menu: Recover, Preview, Open
Location (**disabled when connectorMode==='mock'**, 476-483), Select
Unrecovered (filters `origin!=='existing'` client-side over LOADED rows,
484-493), Smart Select, Clear (456-508). Right preview pane on
activeNodeId + drag-resizer (512-527, 593-629). Bottom bar (non-live,
535-583): completed gauge, "Scan Completed, Files Found: N (size)" from
the LAST infinite page's `total`/`totalBytes` (542-547, 588-591), Save
Session (561-568), Recover CTA.

Filters (filter-bar.tsx, 276 lines): category checkboxes over all 8
FileCategoryIds (96-105), custom extension input parsed on `[;, ]+`,
`*.doc`→`doc` (filter-store.ts:150-157), date presets + custom from/to,
size presets + custom MB, Existing toggle (→ origins=['existing']), Hide
0KB, Reset (26-70). Pagination: infinite query, 200/page, `loadMore` on
scroll (450-452). Sorting: column headers map to SortField
name/modified/type/size/confidence via `useSortStore` (448-449); the
backend does the ordering (`queryResults` receives sort; mock node-space
implements it, node-space.ts:576).

`results-route.tsx` (102): guard — `useScanState` verifies the session;
error/missing → fallback; `status==='cancelled'` renders the PartialBanner
("results may be incomplete") with a rescan CTA that re-runs startScan with
the same target+pathScope (45-101).

### 5.4 Recovery (`recovery-queue/recovery-page.tsx`, 844 lines)

Pre-job form: Local|Cloud tabs (cloud is a placeholder body 353-357),
mount-point radio rows from `useMountPoints` with free/total, low-space
warning icon when `neededBytes > m.freeBytes` (241-246 — **computed in the
UI**), overlap warning when `m.path` starts with 'C:' (246 — hardcoded
heuristic), Choose-folder via `pickDirectory({excludeDeviceId: source})`
(143-155), manual path input validated on blur (384), collision radio
rename/overwrite/skip (390-407), file-repair switch (446-459), Save button
disabled until validation.allowed (462-495). `neededBytes` estimate is
UI-local: `avgFileBytes = dataFoundBytes/filesFound` (fallback 2.4 MB)
× count (75-82). Validation via `useValidateDestination(sourceTargetId)`
mutation (89, 116-141); out-of-space reason opens the modal gate
(501-548). Running view: `RecoveryQueue` = QueueProgress (progress event
fields) + item list (first 500 items from `getRecoveryItems`, "show more"
adds 200 locally, 597-634) + QueueReport after finish
(679-802): status banner success/partial/failed, processedTotal vs
failed/skipped counts, failed list with `error.reasonKey` translated,
`truncatedItemLists` notice (749-753), totalBytesWritten + verified flag,
JSON report export built in the browser (766-797). Cancel with confirm
(553-590). Item state badges: pending/running/verifying/done/failed/
skipped (804-843).

### 5.5 Health (`health/health-page.tsx`, 682 lines)

"REAL SMART data... nulls render '—'... The old simulated gauge is gone by
design" (41-47). One query `useHealthDevices` powers disk selector cards +
detail. Values displayed per SmartData: temperatureC, powerOnHours,
wearPercent, availableSparePercent, powerCycles, mediaErrors,
unsafeShutdowns — each with a provenance chip from
`provenance[field]` (372-438); identity model/serial/firmware/busType +
`source` label (440-463); NVMe health-log section (percentageUsed,
availableSpare%, criticalWarning hex, mediaErrors, unsafeShutdowns,
errorInfoLogEntryCount, temperatureSensorsKelvin→°C, 498-548); ATA
attributes table (549+); `unsupportedReason` renders a truthful
not-supported card (341-347). Refresh = invalidate (133-141); scan CTA
starts a scan on the selected disk (60-73). States: loading skeleton,
isError EmptyState, empty list.

### 5.6 Repair (`repair/repair-page.tsx`, 586 lines)

Two faces mixed: (a) the corpus "file repair" 2-step UI whose queue rows
come from HARDCODED `SAMPLE_REPAIR_FILES` paths (35-54) and
handleRepairAll just flips local state (121-125) — purely cosmetic mock UI;
(b) the REAL volume-repair surface: device picker from `usePhysicalDevices`
(hooks/use-physical-devices.ts:11-37, filters kind!=='virtual'),
`useRepairDryRun` findings list with severity badge + kind + where
(456-475), consent gate = checkbox + typed "REPAIR" token
(503-529 — token must literally be 'REPAIR', 521), `useApplyRepair`
passes `consentToken` (522-529), `useUndoLog` list with index/action/where/
snapshotBytes + `useUndoRepairs` rollback (531-580).

### 5.7 Sessions, settings, backup, dev panel

Sessions: saved implicitly on scan completion by the MOCK only
(autoSaveSession, mock-connector.ts:574-591); explicit Save Session button
in results explorer (561-568, `saveSession(scanId, null)` → default file
name). Resume from Home/Backup lists via `loadSession(path)` — note the UI
passes `SessionMeta.fileName` as the path (home-page.tsx:127-143,
backup-page.tsx:22-27) so backend must treat fileName as the load key.
Settings (`settings-about/settings-page.tsx`): theme/scale/density/locale
(local only), diagnostics log copy (in-memory logger, lib/logger.ts:63-88),
About table: version, connectorMode badge (196-205), driver status
installed/version/running (207-216). Backup page = sessions list reusing
`useSessions` + `useLoadSession` (backup-page.tsx:19-27). Dev panel
(features/dev-panel/dev-panel.tsx, DEV-only via shell.tsx:353): scenario
select + seed + reset (32-127) + perf overlay FPS counter (160-175).

---

## 6. Values the UI computes LOCALLY (backend should own or verify)

Everything below is fabricated/derived in the UI today — the Phase 4
contract should decide which move to the core:

1. **Sector counts**: `sectorsScanned = bytesScanned / 512`,
   `sectorsTotal = bytesTotal / 512` — hard 512 divisor in the UI
   (scan-progress-page.tsx:120-121). Volume sector size exists in the
   contract (`Volume.sectorSize`, contract.ts:121) but is never used.
2. **Elapsed time**: `nowMs` ticker, elapsed = `completedAt ?? now` minus
   `startedAt` (scan-progress-page.tsx:102-114). Uses engine timestamps
   but the "now" leg and the 1 s cadence are local.
3. **Needed-space estimate for destination validation**:
   `avgFileBytes = dataFoundBytes/filesFound` (fallback constant
   2_400_000) × item count (recovery-page.tsx:75-82) — an estimate the
   backend could compute exactly.
4. **Drive-overlap heuristic**: `m.path.toUpperCase().startsWith('C:')`
   flags the system-drive row red locally (recovery-page.tsx:246, 274).
5. **Low-space warning**: `neededBytes > mount.freeBytes` computed per row
   (recovery-page.tsx:247) before/in addition to the backend validation.
6. **Capacity bar percent + free bytes**: `freeBytes = total-used`,
   `usedRatio` clamped 2..100 rounded (home-page.tsx:526-536); health page
   repeats it (health-page.tsx:154-166).
7. **Smart-select ranking**: `CONFIDENCE_RANK`
   (excellent 4 … unknown 0) + `origin!=='existing' ? 1e6 : 0` score over
   the LOADED page window only (results-explorer.tsx:55-61, 165-187).
8. **Date/size preset→bounds math**: yesterday/week/month = now − N days;
   tiny…huge byte buckets; MB×1024² parsing
   (filter-store.ts:69-121) — the wire only carries resolved bounds.
9. **Completed totals in the bottom bar**: last page's `total`/
   `totalBytes` of the infinite query (results-explorer.tsx:542-547,
   588-591) rather than a dedicated "final stats" call.
10. **Selected bytes sum**: `rows.filter(isSelected).reduce(sizeBytes)`
    over loaded rows only (results-explorer.tsx:126-130).
11. **ATA data-units → GB**: `dataUnitsRead*0.512` conversion in the
    health page (health-page.tsx:431).
12. **Nvme sensor Kelvin→°C**: `k - 273` (health-page.tsx:548).
13. **Smart-select / select-unrecovered / shift-range** operate on the
    currently loaded 200-row pages (results-explorer.tsx:139-148, 484-493)
    — counts are exact (backend `countResults`) but membership is partial.
14. **Debounced search commit, extension parsing, preset dates** are
    store-side (filter-store.ts:128, 150-157).
15. `ProgressGauge` clamps value 0..1 and derives the integer % label
    (components/ui/progress.tsx:59-61) — benign, display-only.

Conversely, correctly backend-owned values the UI renders verbatim:
overallProgress, etaSeconds, filesFound, dataFoundBytes, errors count,
badSectorMap (rendered as a tooltip hint only, scan-progress-page.tsx:188),
currentPath, confidence grades (ConfidenceBadge: "renders grades exactly as
the connector returns them — never re-graded", confidence-badge.tsx:11-13),
preview kind dispatch (contract comment contract.ts:378-381; mock does it
in-connector at mock-connector.ts:119-134), recovery per-item states and
report totals, SmartData nulls.

---

## 7. i18n

- Two languages: `en` and `zh-CN` (i18n/index.ts:6), resources
  i18n/en.ts (513 lines) and i18n/zh-CN.ts (501 lines); fallbackLng 'en';
  locale detected from `localStorage['rw.ui.locale']` then
  `navigator.language` zh-prefix (i18n/index.ts:11-20); `setLocale`
  persists + sets `document.documentElement.lang` (33-41).
- All chrome labels go through `t()`. Hardcoded strings that bypass i18n:
  the English `— Choose where to look for lost data` inside an aria-label
  (home-page.tsx:208); dev panel 'ON'/'OFF' strings (dev-panel.tsx:136);
  severity/kind raw enum text in repair findings (repair-page.tsx:474);
  hardcoded folder names `Users\Documents`… (home-page.tsx:386-395);
  hardcoded `D:\Recovered Files` placeholder (recovery-page.tsx:382);
  sample repair file paths (repair-page.tsx:40-52); lost-partition
  RESCUE_DISK_SPECS labels (lost-partition-page.tsx:48-120); mock connector
  error `message` strings shown untranslated when reasonKey is absent
  (e.g. scan-progress-page.tsx:328, sd-card-page.tsx:45).
- Error localisation contract: components prefer `err.reasonKey` → `t()`
  with `err.message` fallback (home-page.tsx:94-97, lost-partition-page.tsx:166).

---

## 8. Cancel / close / minimize behavior

- **Scan cancel**: stop button → confirm dialog → `cancelScan` →
  `markStopped()` + invalidate sessions + navigate to results as PARTIAL
  (scan-progress-page.tsx:374-384; partial banner results-route.tsx:45-54).
  The engine reports status 'cancelled'; mock clears its tick timer
  (mock-connector.ts:442-449).
- **Recovery cancel**: confirm dialog → `cancelRecovery` → invalidate job
  + report (recovery-page.tsx:553-590; queries/recovery.ts:111-120).
- **Window controls**: rendered ONLY in Tauri runtime
  (window-controls.tsx:150); minimize/maximize-restore/close call
  `getCurrentWindow()` (159-170); maximize state synced via `onResized`
  + `isMaximized()` with 120 ms debounce (123-148). Title-bar
  double-click toggles maximize, also Tauri-gated (shell.tsx:121-125).
  No `beforeunload` handler exists anywhere (verified by grep) — nothing
  warns on close mid-scan; closing the window kills the app without
  cancelling jobs (a Phase 4 decision point).
- **Channel cleanup**: scan store unsubscribes `unsubscribe_scan_progress`
  when its last React listener leaves (queries/scan.ts:72-78 →
  tauri-connector.ts:221-222); mock clearInterval equivalents
  (mock-connector.ts:462-463, 1064). Recovery channel cleanup is a NO-OP in
  the tauri connector (tauri-connector.ts:313) — leak/gap to fix.
- **Minimize**: no special handler — OS-minimize only. No
  `visibilitychange` handling. Polling `useScanState` (500 ms) pauses only
  via react-query's `refetchOnWindowFocus:false` — it never stops on hide.

---

## 9. Workers (`ui/src/workers/`)

Exactly one web worker: `hex.worker.ts` (27 lines). It formats a bounded
byte slice into offset/hex/ascii rows using shared `lib/hex-format.ts`
(hex.worker.ts:22-26); client `hex-worker-client.ts:11-31` posts a
transferable ArrayBuffer copy and terminates after one job, falling back to
inline formatting when `Worker` is unavailable (jsdom). It is purely
presentation formatting of already-bounded data — the "capping" is done by
the connector (mock caps hex at 64 KB, mock-connector.ts:737-742; comment
hex.worker.ts:4-6: "Input is capped by the connector contract, never by the
UI"). No data processing that the core should own happens in workers.

---

## 10. lib / hooks / duplicated types

- `lib/runtime.ts` — `isTauriRuntime()` via `window.__TAURI_INTERNALS__`
  (18-20). `lib/format.ts` — all localized Intl formatting (bytes, dates,
  durations, percent, compact counts, drive-Gb); pure display. `lib/utils.ts`
  — `cn`. `lib/logger.ts` — in-memory ring buffer + longtask watchdog
  (dev-only, providers.tsx:19-24). `lib/hex-format.ts` — row formatter
  shared by worker + fallback.
- `hooks/use-physical-devices.ts` — thin device picker helper over
  `useDevices` (11-37); `?device=` query-param state.
- **Typed invoke helper**: the `call<T>()` wrapper IS the binding layer
  (tauri-connector.ts:113-128); there is no separate bindings module, no
  generated `bindings.ts`, no schema package. The DTO mirror is
  `connector/contract.ts` itself — hand-maintained TS, the single source
  that must be kept in sync with `diskwizard-ipc` Rust DTOs
  (tauri-connector.ts:1-11 says commands "delegate to the diskwizard-ipc
  bridge crate").
- **Mismatch-prone duplications found**:
  - `ScanStateWire` (tauri-connector.ts:130-140) restates `ScanState`
    minus `target`, plus `targetLabel` — the backend's get_scan_state must
    return `targetLabel` (a string), NOT a Device, or the hydration at
    tauri-connector.ts:202-215 breaks.
  - `PreviewWire` (tauri-connector.ts:142-156) only types hex+text; image/
    pdf/av/office kinds are passed through untyped (249-255) — wire drift
    there compiles fine but would break at runtime.
  - `get_recovery_state` wire lacks `options` and the connector substitutes
    a local default (tauri-connector.ts:285-300 + 158-164) — RecoveryJob
    contract says options must exist (contract.ts:420-427).
  - `DiskHealth` (contract.ts:513-524) vs `SmartData` (contract.ts:602-628)
    overlap heavily (temperatureC/powerOnHours/wearPercent appear twice with
    different shapes); `SmartAttribute` vs `SmartAtaAttribute` are two
    similar-but-different attribute types (contract.ts:503-511 vs 552-561).
  - Home page hardcodes volume ids `vol-sys`/`vol-data` (71-74) and
    quick-target ids (52-53) that must exist in real device data.
  - `AppInfo.connectorMode` must honestly report 'mock'|'tauri'
    (contract.ts:703; settings badge depends on it, settings-page.tsx:196-205).

---

## 11. Route map (for completeness)

Hash router (app/router.tsx:22-45): `/` Home, `/sd-card`, `/tools`→Health
(alias), `/backup`, `/scan/:deviceId/live` ScanProgress, `/results/:scanId`
ResultsRoute, `/recover/:scanId` RecoveryPage, `/health`, `/repair`,
`/settings`, `/lost-partition`, `*` fallback. Sidebar groups defined in
shell.tsx:54-98; sidebar collapses to "back to devices + active scan" link
inside results flows (263-299).
