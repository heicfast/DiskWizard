# MOCK-INVENTORY — every mock, simulated value, fake data source, placeholder response, hardcoded constant and test-only shim in the product

Phase 0 read-only survey (Agent B). Every entry cites `file:line` as verified by direct reading during this session; line numbers are current as of this commit. No entry is inferred from documentation alone — each was confirmed in source.

## Scope and method

- UI surveyed: `ui/src/**` (connector layer, queries, stores, features, components, i18n), `ui/tests/**`, `ui/e2e/**`, build/test configs.
- Rust surveyed: `src-tauri/src/**`, `crates/diskwizard-ipc/**`, `crates/diskwizard-core/**` (keyword sweep for mock/fake/simulated/placeholder/hardcode/dummy/stub/unwrap-on-input, plus targeted reading of every hit).
- Categories: `mock-backend` (a whole simulated backend surface), `fake-value` (a fabricated number/data item), `hardcoded-constant` (magic constant that should be measured or configured), `test-shim-in-prod-path` (test double reachable from shipped code), `dead-code`.
- Resolutions: `REPLACE-REAL` (back it with the real core/IPC/device API), `DISABLE-TRUTHFUL` (keep the surface but show the honest unavailable state), `REMOVE-ENTIRELY`, `MOVE-TO-TEST-SCOPE` (correctly test-only today; keep and enforce).

## Connector architecture (context for the entries)

`ui/src/connector/index.ts:17-31` — `connectorMode()` reads `VITE_CONNECTOR`; **anything other than the literal `'tauri'` selects the MockConnector** (mock is the default). The shell `src-tauri` implements the same 36-op contract via real `#[tauri::command]`s over `diskwizard-ipc`. The release workflow (`.github/workflows/release.yml:26` and `e2e.yml:34`) builds the UI with `VITE_CONNECTOR=tauri`, so tagged releases never ship the mock — but every `pnpm dev`/`pnpm preview`/Playwright run is mock-driven, and the mock is compiled into the dev bundle whenever the env var is absent.

---

## A. Connector layer — the mock backend

### M-001 — mock is the default backend
- **Where:** `ui/src/connector/index.ts:17-31` (`connectorMode`, `createBackend`), `ui/package.json:4` (description "mock-connector driven").
- **Does:** `VITE_CONNECTOR !== 'tauri'` → `new MockConnector()`; the entire app (all queries in `ui/src/queries/*`) talks to the simulator in dev/preview/e2e.
- **Real implementation:** `createTauriConnector()` already exists (`ui/src/connector/tauri/tauri-connector.ts:166`) and `src-tauri/src/commands.rs` implements all 37 commands. The switch already exists — the risk is only the default.
- **Depends on it:** every query hook (`ui/src/queries/devices.ts`, `scan.ts`, `results.ts`, `preview.ts`, `recovery.ts`, `health.ts`, `repair.ts`, `sessions.ts`, `system.ts`), all feature pages, `ui/tests/connector-mock.test.ts`, `ui/e2e/smoke.spec.ts` (runs against vite preview = mock).
- **Category:** mock-backend.
- **Resolution:** REPLACE-REAL — make `tauri` the default in production builds (or assert `VITE_CONNECTOR` at build time), keep `mock` an explicit dev opt-in.

### M-002 — MockConnector class (the simulator)
- **Where:** `ui/src/connector/mock/mock-connector.ts:224` (`export class MockConnector`), 1698 lines total.
- **Does:** fully typed deterministic simulator for devices/scan/results/preview/sessions/recovery/health/repair/system; seed defaults to 42 (`:226`, reset restores 42 at `:273`).
- **Real implementation:** the Tauri connector over `diskwizard-ipc` (same contract).
- **Depends on it:** `ui/src/connector/index.ts:29`, dev panel via `scenarioControl()` (`ui/src/connector/index.ts:41-50`), `ui/tests/connector-mock.test.ts`, `ui/tests/node-space.test.ts`, `ui/tests/format.test.ts` (imports `@/connector/mock/rng`).
- **Category:** mock-backend.
- **Resolution:** MOVE-TO-TEST-SCOPE — dev/test tool by design; ensure it is tree-shaken or assertion-gated out of release builds (today only the env-var convention in release.yml protects this).

### M-003 — hardcoded device/volume catalog
- **Where:** `ui/src/connector/mock/fixtures.ts:382-568` (`fixturesFor`, `fixturesForScenario`, `sysVolumeFixture` at `:285`, `deviceBase` at `:262`).
- **Does:** fabricates the device world per scenario: "Samsung 970 EVO 500GB" 149.45 GB C: (`:290-299`), "WD Blue 2TB" 150 GB D: BitLocker-locked (`:510-541`), "SanDisk Ultra 64GB" F: exFAT (`:543-565`), SDXC 64 GB, WD Red Pro 4TB Btrfs, Seagate Barracuda 1TB with lost-partition hint (`:443-476`), Samsung 970 EVO 2TB large-ntfs; capacities and used-ratios are literals.
- **Real implementation:** `list_devices` / `refresh_devices` IPC commands (`src-tauri/src/commands.rs:48-64` → `diskwizard-ipc/src/state.rs` `enumerate_physical`, real `\\.\PhysicalDriveN` probing).
- **Depends on it:** home page device cards, sd-card page, health page picker, repair page picker, e2e smoke step 2.
- **Category:** fake-value.
- **Resolution:** REPLACE-REAL.

### M-004 — virtual "Specify a location" targets
- **Where:** `ui/src/connector/mock/fixtures.ts:329-380` (`LOCATION_FIXTURES`: `dev-recycle-bin` 4 GB, `dev-desktop` 2 GB shell locations).
- **Does:** presents Recycle Bin/Desktop as scannable pseudo-devices with canned capacities.
- **Real implementation:** engine shell-location enumeration (Recycle Bin via `core::scan::recycle` exists in the engine; needs an IPC surface that resolves shell locations to real paths).
- **Depends on it:** `ui/src/features/device-selection/home-page.tsx:271-277` (quick-target row, see M-044).
- **Category:** mock-backend / fake-value.
- **Resolution:** REPLACE-REAL.

### M-005 — client-side category/extension registry
- **Where:** `ui/src/connector/mock/fixtures.ts:26-97` (`CATEGORY_BY_EXT`, `register`), `:100-136` (`EXT_WEIGHTS`).
- **Does:** duplicates the file-classification registry (18 image exts, 12 video, etc. plus weighted pools) inside the UI mock, mirroring the engine's `classify` module.
- **Real implementation:** engine `diskwizard-core/src/classify` categorization on real scanned nodes.
- **Depends on it:** `NodeSpace` file generation (`node-space.ts:217-238`).
- **Category:** fake-value (duplicated domain logic).
- **Resolution:** MOVE-TO-TEST-SCOPE with the mock; REPLACE-REAL in results (category must come from the engine).

### M-006 — fake name pools
- **Where:** `ui/src/connector/mock/fixtures.ts:138-193` (`NAME_STEMS`), `:195-243` (`DIR_NAMES`).
- **Does:** canned filename stems/directory names for generated "recovered" files.
- **Real implementation:** real $FILE_NAME / directory records from the NTFS MFT.
- **Depends on it:** `node-space.ts:189, 341, 345` (dir skeleton and `fileName`).
- **Category:** fake-value.
- **Resolution:** MOVE-TO-TEST-SCOPE (with the mock).

### M-007 — deterministic PRNG
- **Where:** `ui/src/connector/mock/rng.ts:3-27` (`mulberry32`, `randInt`, `pick`, `randBell`).
- **Does:** seeded PRNG driving all fake data ("identical seeds produce identical runs").
- **Real implementation:** n/a — randomness should not exist in a real backend.
- **Depends on it:** mock-connector, node-space, and (legitimately) `ui/tests/format.test.ts:14`.
- **Category:** test-shim-in-prod-path (importable from prod code; only used by the mock).
- **Resolution:** MOVE-TO-TEST-SCOPE (bundled only while the mock is; fine).

### M-008 — fake scan stage model
- **Where:** `ui/src/connector/mock/mock-connector.ts:139-153` (`STAGE_WEIGHTS`: volume-analysis 0.04 / quick-index 0.14 / deep-walk 0.42 / carve 0.24 / tree-build 0.16; `STAGE_ORDER`).
- **Does:** fixed percentage weights per stage; overall progress is a weighted blend of these constants, not measured work.
- **Real implementation:** engine scan progress events (`ScanProgressEvent` from `diskwizard-ipc/src/state.rs` scan job — real bytes/stages from the actual NTFS walk).
- **Depends on it:** scan-progress page gauge/status line, live results fraction, ETA.
- **Category:** fake-value.
- **Resolution:** REPLACE-REAL.

### M-009 — fake scan tick / progress computation
- **Where:** `ui/src/connector/mock/mock-connector.ts:491-572` (`scanTick`): `totalTicks = 96 + (fileCount > 500_000 ? 60 : 0)` (`:495`), `stageSpeed = isTest ? 0.22 : 0.014 + (tick%5===0 ? 0.006 : 0)` (`:498-500`), overall = weighted stage blend (`:527-534`), files-found curve `1 - exp(-3.4 * overall)` (`:560-562`).
- **Does:** time-based simulation of a scan; a scan "completes" after ~96-156 ticks regardless of disk.
- **Real implementation:** `start_scan`/`subscribe_scan_progress` IPC (real engine emits real stage transitions; the quick-pass skip logic already mirrors engine truthfulness at `:368-370`).
- **Depends on it:** `ui/src/queries/scan.ts` progress store, scan-progress page, e2e "completes < 60 s" expectation (`ui/e2e/smoke.spec.ts:49`).
- **Category:** fake-value.
- **Resolution:** REPLACE-REAL.

### M-010 — fake throughput/ETA/bytes
- **Where:** `ui/src/connector/mock/mock-connector.ts:522-525` — `byteSpeed = (bytesTotal/totalTicks) * (0.8 + ((tick*37)%40)/100)`, `throughput = byteSpeed * 8`, `eta = (totalTicks - tick) * 150 / 1000` (150 ms assumed tick period, hardcoded).
- **Does:** invented MB/s and ETA numbers.
- **Real implementation:** engine `throughputBytesPerSecond` / `etaSeconds` measured from actual reads.
- **Depends on it:** scan-progress status line ("Remaining time | Reading sector"), results stats.
- **Category:** fake-value.
- **Resolution:** REPLACE-REAL.

### M-011 — simulated event cadence
- **Where:** `ui/src/connector/mock/mock-connector.ts:416` and `:438` (scan timer `55 + (scanId.length % 3) * 25` ms), `:462` and `:1065` (progress polling intervals of 150 ms), `:1021` (recovery job timer 120 ms — the `0.12` s/tick at `:1227` must match).
- **Does:** `setInterval`-based pseudo-event-stream instead of the Tauri 2 Channel the real adapter uses.
- **Real implementation:** `subscribe_scan_progress` / `subscribe_recovery_progress` with `tauri::ipc::Channel` (`src-tauri/src/commands.rs:106-121, 284-296`).
- **Depends on it:** `ui/src/queries/scan.ts:27` (store subscribes via `onScanProgress`), recovery progress hook.
- **Category:** mock-backend.
- **Resolution:** REPLACE-REAL.

### M-012 — fabricated bad-sector map
- **Where:** `ui/src/connector/mock/mock-connector.ts:473-483` (`makeBadSectorMap`: 14 ranges, sizes `randInt(512*200, 512*40_000)`, seeded `0xbad5e`), plus error accrual every 9th tick (`:517-519`).
- **Does:** invents physical bad sectors and read errors in the `bad-sectors` scenario.
- **Real implementation:** engine read errors / `BadSectorRange` events from real reads.
- **Depends on it:** scan-progress error count, results "poor" confidence overlap flag, bad-sectors scenario tests.
- **Category:** fake-value.
- **Resolution:** REPLACE-REAL (scenario injection stays in the mock — MOVE-TO-TEST-SCOPE for the injector itself).

### M-013 — fake "visible fraction" of live results
- **Where:** `ui/src/connector/mock/mock-connector.ts:485-489` (`visibleFraction = max(0.05, 1 - exp(-3.4 * overall))`), applied to tree counts/sizes (`:639-647`) and query totals (`:662-667`).
- **Does:** during a live scan, trims real totals by a smooth curve so the UI "fills up" over time.
- **Real implementation:** the engine's actual found-so-far counts (real index grows as the walk progresses).
- **Depends on it:** live results explorer totals, `countResults` (`:703-707`).
- **Category:** fake-value.
- **Resolution:** REPLACE-REAL.

### M-014 — auto-saved fake sessions
- **Where:** `ui/src/connector/mock/mock-connector.ts:574-587` (`autoSaveSession` on completion) and `:890-945` (`sessions` domain over in-memory `Map`s; `loadSession` at `:918-927` throws `session-corrupt` for `auto_` files in the corrupt-session scenario).
- **Does:** session store with no persistence — sessions vanish on reload except the in-memory Map.
- **Real implementation:** `save_session`/`list_sessions`/`load_session` IPC over real `.rsf` files (`src-tauri/src/commands.rs:193-228`).
- **Depends on it:** backup page checkpoint list, home page resume row, results "save session" CTA.
- **Category:** mock-backend.
- **Resolution:** REPLACE-REAL.

### M-015 — fabricated node detail
- **Where:** `ui/src/connector/mock/mock-connector.ts:678-701` (`getNodeDetail`): `reasonMap` confidence explanations (`:684-690`), `accessedAt = modifiedAt + 86400_000` (`:694-696`), `clusterCount = ceil(sizeBytes/4096)` with hardcoded 4096 (`:699`), `badSectorsOverlap = confidence === 'poor'` (`:698`).
- **Does:** invents access timestamps (+1 day), cluster counts, and reason strings.
- **Real implementation:** `get_node_detail` IPC (`crates/diskwizard-ipc/src/results.rs:329-350`) returns engine-derived fields; cluster size must come from the volume's real cluster size.
- **Depends on it:** preview pane metadata block.
- **Category:** fake-value (+hardcoded-constant 4096).
- **Resolution:** REPLACE-REAL.

### M-016 — synthetic previews (all five kinds)
- **Where:** `ui/src/connector/mock/mock-connector.ts:712-817` (`requestPreview`): image → `syntheticImage` SVG generator (`:833-864`, gradient + 7 random circles + filename label, 640×400); hex → random bytes from `mulberry32(idx ^ 0xbeef)` (`:736-739`, cap 64 KiB, too-large threshold `64 * 1024**3` at `:733`); text → 220 lines of canned words (recovered/fragment/volume/sector…) (`:742-767`, truncated > 16_000); pdf → `syntheticPage` SVG fake pages 1-3 (`:769-774`, `:866-888`); av → fake metadata (H.264 / AAC-LC / fps '30' / width `1280 + (idx%3)*640`) (`:776-793`); office → 24 canned sentences + fake pages/words counts (`:795-816`, truncated > 128_000).
- **Does:** renders entirely fabricated preview content for every file kind.
- **Real implementation:** `request_preview` IPC (`crates/diskwizard-ipc/src/results.rs:506-560`) — real bounded reads, but only `hex`/`text` kinds today; image/pdf/av/office have **no real previewer** and must surface `preview-unsupported`.
- **Depends on it:** preview pane (`ui/src/features/preview/preview-pane.tsx:236-250`), e2e preview step, tests.
- **Category:** mock-backend / fake-value.
- **Resolution:** REPLACE-REAL for hex/text (already real); for image/pdf/av/office DISABLE-TRUTHFUL until engine previewers exist — the mock currently over-promises vs. the real backend.

### M-017 — synthetic thumbnails
- **Where:** `ui/src/connector/mock/mock-connector.ts:819-830` (`getThumbnail` → `syntheticImage`).
- **Real implementation:** `get_thumbnail` command returns an honest `None` (`src-tauri/src/commands.rs:181-189`); tauri connector mirrors with `async () => null` (`ui/src/connector/tauri/tauri-connector.ts:257`).
- **Depends on it:** preview pane thumbnail card, results grid thumbs (`thumbnailAvailable` flag from `node-space.ts:413`).
- **Category:** fake-value.
- **Resolution:** REPLACE-REAL (engine thumbnail renderer is a ROADMAP item) or DISABLE-TRUTHFUL in the interim.

### M-018 — synthetic SMART data
- **Where:** `ui/src/connector/mock/mock-connector.ts:1236-1299` (`mockSmartData`): temperature `randBell(38, 10)`, power-on hours `randBell(6400, 5200)`, wear `randBell(24, 20)`, `powerCycles = hours / 42`, media errors by scenario, provenance labeled `'wmi'` so provenance chips render (`:1249-1255`), `temperatureMaxC: 70` (`:1263`).
- **Does:** fabricated per-device SMART telemetry. Self-documented as "clearly synthetic, never shipped" (`:1232-1235`).
- **Real implementation:** `get_smart_data` / `list_health_devices` IPC (`src-tauri/src/commands.rs:309-327`) — real IOCTL/WMI with per-field provenance or truthful all-None + unsupported reason.
- **Depends on it:** health page telemetry tiles + provenance chips, SMART tests, `ui/tests/reference-surfaces.test.tsx:80` (explicitly asserts the WMI-labeled synthetic data).
- **Category:** fake-value.
- **Resolution:** REPLACE-REAL (real surface exists end-to-end).

### M-019 — synthesized legacy health / attribute table
- **Where:** `ui/src/connector/mock/mock-connector.ts:1301-1429` (`health.getHealth`): SSD detection heuristic by model string (`includes('ssd'|'evo')` or usb kind, `:1307-1310`), attribute table with thresholds 36/60/97/10 (`:1332-1411`), status `failing` if `reallocated > 36` etc., `trimEnabled = rng() > 0.15` (`:1424`).
- **Does:** full fake ATA attribute list including invented Spin Retry/Reallocation Event/SSD Life attributes.
- **Real implementation:** `get_health` adapter over real SMART (`src-tauri/src/commands.rs:330-394`) — per-attribute status derived only from documented counters (5/197/198), `trim_enabled: None` honestly.
- **Depends on it:** health page attribute table (legacy shape).
- **Category:** fake-value.
- **Resolution:** REPLACE-REAL.

### M-020 — canned repair dry-run findings
- **Where:** `ui/src/connector/mock/mock-connector.ts:1457-1494` (`dryRunRepair`): three fixed findings (boot-sector-mismatch at LBA 0, backup-dbr-stale at LBA 32, fat-table-damaged) returned for `dev-data` or the `bad-sectors` scenario, else empty.
- **Real implementation:** `dry_run_repair` IPC (`src-tauri/src/commands.rs:396-402`) — real boot/DBR checks from the engine.
- **Depends on it:** repair page findings list + consent flow.
- **Category:** fake-value.
- **Resolution:** REPLACE-REAL.

### M-021 — simulated repair apply/undo with magic consent token
- **Where:** `ui/src/connector/mock/mock-connector.ts:1496-1550`: consent token must equal the literal `'REPAIR'` (`:1500`); "applies" 3 canned undo entries (`Restore boot sector from backup`, snapshotBytes 512/131072) with no disk writes; `undoRepairs` just clears the map.
- **Real implementation:** `apply_repair`/`undo_repairs` commands deliberately return `not-implemented` (engine is read-only on sources; `src-tauri/src/commands.rs:404-416, 429-438`).
- **Depends on it:** repair page "Repair All" flow (which additionally fakes it client-side — see M-038).
- **Category:** mock-backend.
- **Resolution:** MOVE-TO-TEST-SCOPE for the simulator; the UI flow should REPLACE-REAL once the engine write path lands, DISABLE-TRUTHFUL until then.

### M-022 — fake driver status
- **Where:** `ui/src/connector/mock/mock-connector.ts:1556-1563`: `{ installed: true, version: 'mock-1.0.0', running: true }`.
- **Does:** claims a kernel driver is installed and running.
- **Real implementation:** `get_driver_status` reports the honest truth — no kernel driver, userspace raw-volume access (`src-tauri/src/commands.rs:449-458`).
- **Depends on it:** settings page engine-status row, about dialog driver row.
- **Category:** fake-value.
- **Resolution:** REPLACE-REAL (mock should mirror the real honest shape, or clearly say "simulated").

### M-023 — mock app info
- **Where:** `ui/src/connector/mock/mock-connector.ts:1565-1574`: `connectorMode: 'mock'`, `engineVersion: null`, `platform: navigator.platform` (deprecated API).
- **Does:** honest about mode/engine; platform via deprecated `navigator.platform`.
- **Real implementation:** `get_app_info` (`src-tauri/src/commands.rs:461-469`) — real version, `engine_version`, `std::env::consts::OS`.
- **Depends on it:** settings page connector badge, about dialog.
- **Category:** fake-value (minor).
- **Resolution:** REPLACE-REAL.

### M-024 — mock destination validation
- **Where:** `ui/src/connector/mock/mock-connector.ts:1576-1622`: overlap check by drive letter sets, mount-point prefix matching, `out-of-space` only in the matching scenario.
- **Real implementation:** `validate_destination` command — real `create_dir_all` + write probe + `system_free_bytes` (`src-tauri/src/commands.rs:471-518`).
- **Depends on it:** recovery page validate flow, overlap/insufficient-space gates.
- **Category:** mock-backend.
- **Resolution:** REPLACE-REAL.

### M-025 — canned directory picker
- **Where:** `ui/src/connector/mock/mock-connector.ts:1624-1657` (`pickDirectory`): rotates `pickIndex` through mock mount points appending `Recovered Files`; contract itself documents "mock returns from a canned set" (`ui/src/connector/contract.ts:733`).
- **Real implementation:** `pick_directory` command currently returns `None` — native picker deferred (rfd vs webkit2gtk conflict, `src-tauri/src/commands.rs:520-528`).
- **Depends on it:** home page choose-folder dialog, recovery page Browse.
- **Category:** mock-backend.
- **Resolution:** REPLACE-REAL when the native picker lands; until then DISABLE-TRUTHFUL (typed path + validateDestination already carry the flow).

### M-026 — mock openPath honest refusal
- **Where:** `ui/src/connector/mock/mock-connector.ts:1664-1675`: throws `not-implemented` ("opening paths requires the desktop shell", reason key `errors.openPathMock`).
- **Does:** the good pattern — refuses instead of pretending.
- **Real implementation:** `open_path` command (`src-tauri/src/commands.rs:536-538`) — real shell open.
- **Depends on it:** results context menu "Open location", disabled in mock mode (`ui/src/features/results-explorer/results-explorer.tsx:476-483`).
- **Category:** mock-backend (honest).
- **Resolution:** REPLACE-REAL (already real on the tauri side).

### M-027 — simulated recovery jobs
- **Where:** `ui/src/connector/mock/mock-connector.ts:949-1087` + `:1095-1228` (`startRecovery`/`jobTick`): batch = `ceil(total / targetTicks)` with `targetTicks = MODE==='test' && all ? 25 : 200` (`:987-989`); per-item outcome rolls — fail if `roll < 0.04`, skip if `roll > 0.92` (collision skip), rename suffix `' (1)'` if `roll > 0.88` (`:1186-1205`); `throughput = randBell(48e6, 30e6)` (`:1217`); ETA `remainingTicks * 0.12` (`:1220-1227`).
- **Does:** no bytes are ever written; outcomes are probability rolls; throughput is invented (~48 MB/s).
- **Real implementation:** `start_recovery` + `subscribe_recovery_progress` IPC — real file writes via `recover::read_data`, real bytes/throughput (`crates/diskwizard-ipc/src/results.rs:563+`).
- **Depends on it:** recovery queue page, report dialog, e2e recover step.
- **Category:** mock-backend / fake-value.
- **Resolution:** REPLACE-REAL.

### M-028 — report item cap
- **Where:** `ui/src/connector/mock/mock-connector.ts:1071` (`const cap = 500`) in `getRecoveryReport`.
- **Does:** truncates succeeded/failed/skipped lists at 500 with a flag.
- **Real implementation:** engine report cap policy (the IPC report has its own bounded behavior — align the two).
- **Depends on it:** recovery report dialog lists.
- **Category:** hardcoded-constant.
- **Resolution:** REPLACE-REAL (engine-owned limit).

### M-029 — injected IPC latency
- **Where:** `ui/src/connector/mock/mock-connector.ts:1694-1697` (`latency(meanMs, jitter)` — `max(20, ms)`, e.g. listDevices 180±60, refresh 700±200).
- **Does:** fakes command round-trip cost with `setTimeout`.
- **Real implementation:** real IPC timing.
- **Depends on it:** every mock command call (skeleton states depend on it).
- **Category:** mock-backend.
- **Resolution:** MOVE-TO-TEST-SCOPE (with the mock).

### M-030 — procedural result index (NodeSpace)
- **Where:** `ui/src/connector/mock/node-space.ts:116-945` (`export class NodeSpace`): directory skeleton from `DIR_NAMES` (`:180-205`), typed-array file records, deterministic names via hash (`:330-346`), capacity scaling to 98.5% of volume (`mock-connector.ts:297-304`).
- **Does:** fabricates up to 1.2 M "found" files with no disk involvement (ADR-004).
- **Real implementation:** real scan index via `query_results`/`get_result_tree` IPC over engine MFT records.
- **Depends on it:** results explorer (all three tree modes), selection, preview, count, recover-all walk; `ui/tests/node-space.test.ts`.
- **Category:** mock-backend.
- **Resolution:** MOVE-TO-TEST-SCOPE (with the mock).

### M-031 — fabricated origin/confidence distribution
- **Where:** `ui/src/connector/mock/node-space.ts:222` (`rawStart = floor(n * 0.86)`), `:266-275` (origin mix: 62% existing / 26% deleted / 12% lost-path; last 14% raw), `:49-57` (`CONFIDENCES` pool), `:277-279` (0-byte ⇒ 'poor'), `:258` (every 97th file is 0-byte).
- **Does:** statistical model of recovery outcomes baked into the fake index.
- **Real implementation:** engine-measured origin (MFT in-use bit, $Bitmap reclaim state) and confidence grading.
- **Depends on it:** filters by origin/confidence, confidence pills, "select unrecovered" menu action.
- **Category:** fake-value.
- **Resolution:** REPLACE-REAL.

### M-032 — fabricated file sizes
- **Where:** `ui/src/connector/mock/node-space.ts:241-254`: graphics `randBell(3.2e6, 12e6)`, video `randBell(8.4e8, 4.2e9)`, audio `randBell(9e6, 24e6)`, default `randBell(2.4e5, 3e6)`.
- **Does:** size distributions by category; totals scaled to fit the fake capacity budget (`:282-293`).
- **Real implementation:** real $DATA sizes.
- **Depends on it:** all size columns, totals, neededBytes estimate (see M-048).
- **Category:** fake-value.
- **Resolution:** REPLACE-REAL.

### M-033 — fabricated timestamps
- **Where:** `ui/src/connector/mock/node-space.ts:365-369` (`modifiedIso`: `Date.UTC(2019,0,1) + day * 86400_000 + ((i*3600)%86400)*1000`, day from `randBell(1200, 2400)` at `:259`).
- **Does:** all dates are synthetic 2019-2026 values.
- **Real implementation:** real $STANDARD_INFORMATION / $FILE_NAME times.
- **Depends on it:** date filters, modified column, preview pane.
- **Category:** fake-value.
- **Resolution:** REPLACE-REAL.

### M-034 — fake "Searching: <path>" ticker
- **Where:** `ui/src/connector/mock/node-space.ts:657-668` (`searchingPathAt(tick)` — deterministic hop through the fake index), consumed at `mock-connector.ts:568-571`.
- **Does:** shows a plausible currently-examined path during deep-walk/carve stages.
- **Real implementation:** engine's actual current-path event field.
- **Depends on it:** scan-progress ticker strip.
- **Category:** fake-value.
- **Resolution:** REPLACE-REAL.

### M-035 — fabricated lost-path/raw subtree proportions
- **Where:** `ui/src/connector/mock/node-space.ts:780-797` (lost-path children counts/sizes scaled ×0.2) and `:798-815` (recon children ×0.3); special top-level groups `lost-paths`/`raw-all` (`:707-746`).
- **Does:** the Lost Paths / Reconstructed trees are the normal tree shrunk by fixed factors.
- **Real implementation:** engine's real lost-path and carved-file hierarchies.
- **Depends on it:** results tree path mode special groups.
- **Category:** fake-value.
- **Resolution:** REPLACE-REAL.

### M-036 — test-mode behavior switches inside mock source
- **Where:** `ui/src/connector/mock/mock-connector.ts:498-499` (`isTest ? 0.22 : 0.014...`) and `:987-989` (`targetTicks` 25 in test for recover-all).
- **Does:** the simulator runs faster when `import.meta.env.MODE === 'test'` — environment-conditional behavior inside a product-path file.
- **Real implementation:** n/a; test speedups belong in test setup, not source.
- **Depends on it:** vitest suites' runtime budgets.
- **Category:** test-shim-in-prod-path.
- **Resolution:** MOVE-TO-TEST-SCOPE (acceptable while the file is mock-only; do not copy the pattern elsewhere).

---

## B. UI features, stores, queries — fake values and hardcoded constants

### M-037 — canned repair queue entries
- **Where:** `ui/src/features/repair/repair-page.tsx:35-54` (`SAMPLE_REPAIR_FILES`: `WinMemoryCleaner (1).exe` 15.75 MB, `DJI_0418_Drone_Flight_4K.mp4` 184.20 MB, `DSC_8942_RAW_Studio.jpg` 24.60 MB — with `C:\Users\umar0\...` paths).
- **Does:** "Add Files" (`:91-114`) inserts these templates; dropzone drop handler ignores the dropped files entirely (`:145-148`).
- **Real implementation:** real file picker (drag-drop / dialog) feeding the engine repair input; engine file repair is a ROADMAP item.
- **Depends on it:** repair page queue cards, repair-queue tests/visual shots.
- **Category:** fake-value.
- **Resolution:** REPLACE-REAL (or DISABLE-TRUTHFUL: hide the page until the engine supports file repair).

### M-038 — instant fake "Repair All"
- **Where:** `ui/src/features/repair/repair-page.tsx:121-125` (`handleRepairAll`): `setFiles(prev => prev.map(f => ({...f, status: 'repaired'})))` + success toast.
- **Does:** marks everything repaired synchronously with zero engine calls (the connector's real `apply_repair` returns `not-implemented`).
- **Real implementation:** engine repair job with progress/undo via IPC (deferred; the page's dry-run/undo widgets already call the real connector elsewhere in the same file).
- **Depends on it:** repair page CTA, repair flow screenshots.
- **Category:** fake-value.
- **Resolution:** DISABLE-TRUTHFUL (surface "repair engine not available") until REPLACE-REAL is possible.

### M-039 — hardcoded repair save path
- **Where:** `ui/src/features/repair/repair-page.tsx:78-80` — default `C:\Users\umar0\OneDrive\EaseUSRepair` (a third-party product name and a foreign username baked into the app).
- **Real implementation:** remembered/default destination from system user dirs (engine or OS API).
- **Depends on it:** repair bottom bar input.
- **Category:** hardcoded-constant.
- **Resolution:** REMOVE-ENTIRELY (replace with a real default path).

### M-040 — hardcoded lost-partition disk catalog
- **Where:** `ui/src/features/lost-partition/lost-partition-page.tsx:48-128` (`RESCUE_DISK_SPECS`): "Disk 2 (Basic, MBR, 58.31 GB, Generic- SD/MMC…)", "Disk 0 (… CONSISTENT M.2 S7 512GB)", "Disk 1 (… AP512GPD4480…)", with fixed segment bars, LBA ranges (2048-122288127 etc.), found-partition rows, `recoverability: 'High'`.
- **Does:** the disk cards render these literals instead of the real device list (`useDevices` is queried but only used for the scan handoff).
- **Real implementation:** real partition-table scan surface from the engine (lost-partition search is a ROADMAP item; device cards can at least come from `list_devices`).
- **Depends on it:** lost-partition page select/step-2 rendering, lost-partition visual tests.
- **Category:** fake-value / hardcoded-constant.
- **Resolution:** REPLACE-REAL.

### M-041 — "Search for Lost Partition" performs no search
- **Where:** `ui/src/features/lost-partition/lost-partition-page.tsx:479` (CTA `onClick={() => setStep('scan-completed')}`) and double-click at `:403`.
- **Does:** flips straight to the "Smart Partition Scan Completed" screen with the canned found-partitions table — no scan is started or awaited.
- **Real implementation:** a real lost-partition scan job (engine partition analysis) with progress and truthful results.
- **Depends on it:** lost-partition 2-step flow, screenshots.
- **Category:** fake-value.
- **Resolution:** REPLACE-REAL (or DISABLE-TRUTHFUL until the engine surface exists).

### M-042 — fallback license key on paste
- **Where:** `ui/src/features/settings-about/activation-dialog.tsx:54` — `setLicenseKey('DRW26-7K9M2-P4X8L-9Q2W5-R8T3N')` when the clipboard is blocked.
- **Does:** populates a fake license code so the demo shows the right format.
- **Real implementation:** no fallback; show paste-unavailable state.
- **Depends on it:** activation dialog paste button.
- **Category:** fake-value.
- **Resolution:** REMOVE-ENTIRELY.

### M-043 — activation with no licensing backend
- **Where:** `ui/src/features/settings-about/activation-dialog.tsx:58-64` (`handleActivate` always sets `providerUnavailable` — an offline message presented as an environment property), buy button only fires a toast (`:146-152`).
- **Does:** the entire activation surface is a visual replica; no license check exists anywhere.
- **Real implementation:** a real licensing provider (none exists in the repo) — until then the dialog is unbacked chrome.
- **Depends on it:** shell key button (`ui/src/app/shell.tsx:157`), activation tests.
- **Category:** fake-value.
- **Resolution:** DISABLE-TRUTHFUL (label the dialog as unavailable/no provider) or REMOVE-ENTIRELY until licensing is real.

### M-044 — hardcoded virtual location target ids
- **Where:** `ui/src/features/device-selection/home-page.tsx:52-53` (`RECYCLE_BIN_TARGET = 'vol-recycle-bin'`, `DESKTOP_TARGET = 'vol-desktop'`), used at `:271-277`.
- **Does:** the "Specify a location" quick targets are wired to mock fixture ids; under the real connector these ids do not exist and the scan will fail `device-gone`.
- **Real implementation:** engine-provided shell-location targets with real ids.
- **Depends on it:** home quick-target row, home-states tests.
- **Category:** hardcoded-constant (mock-coupled).
- **Resolution:** REPLACE-REAL.

### M-045 — mock-id defaults in home page state
- **Where:** `ui/src/features/device-selection/home-page.tsx:68-74` — `selectedFolderVolId` default `'vol-sys'`, `selectedFolderSubpath` default `'Users\Documents'`, `expandedDrives` default keyed `'vol-sys': true, 'vol-data': true`.
- **Does:** initial state hardcodes mock volume ids.
- **Real implementation:** derive from the real device list (first volume / remembered last choice).
- **Depends on it:** choose-folder dialog defaults.
- **Category:** hardcoded-constant (mock-coupled).
- **Resolution:** REPLACE-REAL.

### M-046 — fake folder tree in the choose-folder dialog
- **Where:** `ui/src/features/device-selection/home-page.tsx:386-395` — subfolder lists are hardcoded literals: C: volumes get `Users\Documents/Downloads/Pictures/Desktop, Projects, Backups`; others get `Projects, Media, Backups, Shared, Archive`.
- **Does:** presents invented subfolders as if enumerated from the volume; clicking one scopes the scan to a path that may not exist (mock resolves it against its own index; real connector raises `scan-scope-invalid`).
- **Real implementation:** real directory enumeration (engine folder listing IPC) or the native picker.
- **Depends on it:** home choose-folder dialog, folder-scoped scan start.
- **Category:** fake-value.
- **Resolution:** REPLACE-REAL.

### M-047 — mock device-id fallbacks on SD page
- **Where:** `ui/src/features/device-selection/sd-card-page.tsx:27` (`selectedCardId` default `'dev-sd'`) and `:38` (`resolvedId = targetId ?? sdDevice?.id ?? 'dev-sd'`).
- **Does:** falls back to a mock fixture id when no SD device matches.
- **Real implementation:** no fallback — disabled CTA with an honest empty state.
- **Depends on it:** SD card page CTA, reference-surface tests.
- **Category:** hardcoded-constant (mock-coupled).
- **Resolution:** REPLACE-REAL (remove fallback).

### M-048 — fabricated average-file-size fallback
- **Where:** `ui/src/features/recovery-queue/recovery-page.tsx:75-78` — `avgFileBytes = dataFoundBytes/filesFound` else **`2_400_000`**; `neededBytes = count * avgFileBytes` (`:79-82`).
- **Does:** when scan stats are unavailable, the destination-space gate uses an invented 2.4 MB average to estimate required space.
- **Real implementation:** engine-computed selection size total (sum of selected node sizes — the UI has them) or a connector `estimate_selection_bytes`.
- **Depends on it:** insufficient-space modal gate and drive-row low-space highlighting (`:246`).
- **Category:** fake-value / hardcoded-constant.
- **Resolution:** REPLACE-REAL.

### M-049 — hardcoded 'C:' system-drive checks
- **Where:** `ui/src/features/recovery-queue/recovery-page.tsx:245` (`m.path.toUpperCase().startsWith('C:')` for overlap styling) and `:274` (`isSystemDrive` icon flag).
- **Does:** the "this is the source/system drive" UI decision is a hardcoded drive letter.
- **Real implementation:** compare against the scan target device/volume (the connector's `validateDestination` already does the real overlap check server-side); system-drive flag should come from device data.
- **Depends on it:** destination drive rows.
- **Category:** hardcoded-constant.
- **Resolution:** REPLACE-REAL.

### M-050 — placeholder "Cloud" destination tab
- **Where:** `ui/src/features/recovery-queue/recovery-page.tsx:206-231` (Local | Cloud segmented tabs) and `:353-357` (cloud body renders `tools.providerBody`: "This specialized module prepares a read-only recovery environment…" — generic placeholder copy).
- **Does:** a Cloud tab with no cloud provider behind it.
- **Real implementation:** a real cloud destination provider, or remove the tab.
- **Depends on it:** destination dialog.
- **Category:** fake-value (placeholder surface).
- **Resolution:** DISABLE-TRUTHFUL or REMOVE-ENTIRELY.

### M-051 — hardcoded 512-byte sector size
- **Where:** `ui/src/features/scan-progress/scan-progress-page.tsx:120-121` — `sectorsScanned/Total = Math.floor(bytes / 512)`.
- **Does:** the "Reading sector: X/Y" line assumes 512 B sectors; the contract carries `Volume.sectorSize` (`ui/src/connector/contract.ts:121`, default 512 in mock fixtures `fixtures.ts:258`) but the page never uses it.
- **Real implementation:** divide by the scanned volume's real sector size (engine-reported).
- **Depends on it:** scan status line.
- **Category:** hardcoded-constant.
- **Resolution:** REPLACE-REAL.

### M-052 — client-side "smart select" heuristic
- **Where:** `ui/src/features/results-explorer/results-explorer.tsx:55-61` (`CONFIDENCE_RANK` excellent 4 … unknown 0) and `:165-179` (`score = (origin==='existing' ? 0 : 1_000_000) + rank` over the loaded page rows only).
- **Does:** the magic-wand "select best files" ranks files locally over currently loaded rows — a UI heuristic presented as engine recovery-condition, and limited to the visible window (not the whole result set).
- **Real implementation:** engine-ranked best-file selection (per-file recoverability is engine knowledge — the mock's own confidence grades come from the connector).
- **Depends on it:** results toolbar smart-select button, context menu.
- **Category:** fake-value (client-computed domain value).
- **Resolution:** REPLACE-REAL (engine API) or at minimum label as heuristic and run over the full filtered set.

### M-053 — client-side capacity derivation on health cards
- **Where:** `ui/src/features/health/health-page.tsx:154-165` — `freeBytes = totalBytes - usedBytes` (device capacity), `usedRatio` clamped to 2..100 with `Math.min/Math.max`.
- **Does:** free/used math and clamping computed in the UI instead of using volume-reported values.
- **Real implementation:** engine `list_devices` volume capacity fields (free bytes measured).
- **Depends on it:** health page disk cards.
- **Category:** fake-value (minor derivation) / hardcoded-constant (2, 100 clamps).
- **Resolution:** REPLACE-REAL.

### M-054 — NVMe data-units conversion constant
- **Where:** `ui/src/features/health/health-page.tsx:431` — `Math.round((s.dataUnitsRead ?? 0) * 0.512)` GB.
- **Does:** converts NVMe 512-byte units to GB with an inline literal `0.512` (correct per the NVMe spec, but a magic number).
- **Real implementation:** keep the math but name the constant (unit semantics belong beside the contract types).
- **Depends on it:** health telemetry tiles.
- **Category:** hardcoded-constant.
- **Resolution:** REPLACE-REAL (named constant; value is correct).

### M-055 — "Standard recovery engine" label for mock mode
- **Where:** `ui/src/i18n/en.ts:475` (`settings.connectorMock: 'Standard recovery engine'`) and `zh-CN.ts:466`; rendered at `ui/src/features/settings-about/settings-page.tsx:199-204` (warning badge) and `about-dialog.tsx:36-40`.
- **Does:** the settings row labels the mock connector as a "Standard recovery engine" — a euphemism; users cannot tell the data is simulated from this text alone.
- **Real implementation:** label it "Simulated engine (mock connector)".
- **Depends on it:** settings page, about dialog, i18n parity tests.
- **Category:** fake-value (truthfulness of labeling).
- **Resolution:** DISABLE-TRUTHFUL (rename).

### M-056 — dev-panel scenario list missing 'failing-disk'
- **Where:** `ui/src/features/dev-panel/dev-panel.tsx:19-30` (`SCENARIOS` omits `failing-disk`), while the contract (`ui/src/connector/contract.ts:780`) and the mock (`mock-connector.ts:1239, 1312`) implement it.
- **Does:** the failing-disk health scenario is unreachable from the panel (only via code/tests).
- **Real implementation:** add it to the list (it exists).
- **Depends on it:** dev panel dropdown.
- **Category:** dead-code (unreachable scenario in the UI) / incomplete test surface.
- **Resolution:** REPLACE-REAL (one-line fix) — MOVE-TO-TEST-SCOPE overall for the panel.

### M-057 — dev panel + perf overlay (properly gated)
- **Where:** `ui/src/app/shell.tsx:353` (`import.meta.env.DEV ? <DevSurfaces/> : null`), `ui/src/features/dev-panel/dev-panel.tsx:32-156` (panel; seed default 42 at `:41`, reset to 42 at `:147`) and `:159-206` (`PerfOverlay` FPS meter).
- **Does:** scenario/seed/injection controls and an FPS meter — dev-build-only, returns null on the real connector (`ui/src/queries/dev.ts:19-25`).
- **Depends on it:** dev workflows, e2e uses mock connector indirectly.
- **Category:** test-shim-in-prod-path (correctly gated to DEV builds).
- **Resolution:** MOVE-TO-TEST-SCOPE (already effectively done; keep the gate).

### M-058 — interim corpus-extracted chrome assets
- **Where:** `ui/src/components/ui/window-controls.tsx:7-22` (24 SVG imports from `@/assets/interim/chrome/{light,dark}/*`); documented in `ui/docs/INTERIM-ASSETS.md` (v1 placeholder set "shipped since v0.1.0" + corpus-extracted interim layer with a v2 homegrown replacement plan).
- **Does:** title-bar glyphs are third-party/corpus-extracted placeholders pending the homegrown set.
- **Real implementation:** the planned v2 icon session (manifest-driven replacement).
- **Depends on it:** window-controls component + its tests (which mock the tauri window API).
- **Category:** hardcoded-constant / placeholder asset (documented).
- **Resolution:** REPLACE-REAL per the v2 plan.

### M-059 — unbacked marketing copy (backup page + activation toast)
- **Where:** `ui/src/i18n/en.ts:136-151` (`backup.*`: "Incremental Protection — Track critical folders with lightweight read-only recovery points", "Zero Source Modification" — features with no engine checkpoint scheduling); `ui/src/i18n/en.ts:26-34` (`activation.buyToast: 'Opening license store in your default browser…'` — describes an action that never happens; the button only toasts).
- **Does:** copy claims capabilities and actions that do not exist (session save exists; incremental tracking does not; no browser opens).
- **Real implementation:** copy aligned to the real session-save capability; buy action either real or omitted.
- **Depends on it:** backup page feature blocks, activation dialog.
- **Category:** fake-value (copy-level).
- **Resolution:** DISABLE-TRUTHFUL (align copy) — REMOVE-ENTIRELY for the buy-toast claim.

### M-060 — query-client defaults tuned for the mock
- **Where:** `ui/src/queries/client.ts:3-16` — `retry: 1`, `staleTime: 5_000`, `gcTime: 5*60_000`, `refetchOnWindowFocus: false` ("Defaults tuned for a local mock backend").
- **Does:** cache semantics chosen for a simulator that never changes data; against the real engine these need revisiting (devices can disconnect, free space changes).
- **Real implementation:** profile defaults per connector mode.
- **Depends on it:** every query.
- **Category:** hardcoded-constant (mock-tuned).
- **Resolution:** REPLACE-REAL.

---

## C. Rust side (src-tauri, ipc, core, testkit)

### M-061 — diskwizard-testkit crate (test-only, correctly scoped)
- **Where:** `crates/diskwizard-testkit/` (src `lib.rs`, `seed.rs`, `bin/dw-e2e.rs`, `windows-e2e/*.ps1`).
- **Does:** deterministic seeded NTFS image builder + ground-truth manifest ("test-only; never shipped" per `crates/diskwizard-testkit/Cargo.toml:3`).
- **Shipped-path dependency check:** `diskwizard-core` lists it ONLY under `[dev-dependencies]` (`crates/diskwizard-core/Cargo.toml:38-39`); `diskwizard-ipc` lists it ONLY under `[dev-dependencies]` (`crates/diskwizard-ipc/Cargo.toml:23-25`); `src-tauri/Cargo.toml` depends only on `diskwizard-ipc`. No `use diskwizard_testkit` exists in `crates/diskwizard-ipc/src/**` or `src-tauri/src/**` (verified by grep). The workspace `default-members` include (`Cargo.toml:10`) affects `cargo build` default targets only, not the shipped app.
- **Depends on it:** core/ipc integration tests, `dw-e2e` device runner, Windows CI seeding.
- **Category:** test-shim-in-prod-path (NOT in prod path — correct).
- **Resolution:** MOVE-TO-TEST-SCOPE (already correct; keep the dev-dependency discipline).

### M-062 — FakeAligned test double
- **Where:** `crates/diskwizard-core/src/device/mod.rs:373` (`struct FakeAligned`), inside `mod tests` gated by `#[cfg(test)]` at `:309`.
- **Does:** in-memory sector-aligned backend for clamped-read tests.
- **Resolution:** MOVE-TO-TEST-SCOPE (correct as-is).

### M-063 — Recording sinks shipped in the IPC crate
- **Where:** `crates/diskwizard-ipc/src/lib.rs:115-128` (`RecordingScanSink`/`RecordingRecoverySink`, `lock().unwrap()` at `:118, 126`).
- **Does:** in-memory event recorders ("tests + diagnostics") compiled into the shipped ipc rlib; the two `unwrap()`s are on `Mutex::lock` (poisoned only after a panic — idiomatic, but they are the only non-test unwraps in shipped ipc code).
- **Depends on it:** ipc tests; the Tauri shell uses its own Channel sinks (`src-tauri/src/commands.rs:30-44`).
- **Category:** test-shim-in-prod-path (mild — reachable but unused by the app).
- **Resolution:** MOVE-TO-TEST-SCOPE (feature-gate or `#[cfg(any(test, feature = "diagnostics"))]`).

### M-064 — get_thumbnail honest null
- **Where:** `src-tauri/src/commands.rs:181-189` — returns `None` ("Honest null: there is no thumbnail renderer in the engine yet").
- **Real implementation:** engine thumbnail extraction (ROADMAP).
- **Depends on it:** tauri connector `getThumbnail` (`tauri-connector.ts:257`), preview pane thumbnail card.
- **Category:** placeholder response (truthful).
- **Resolution:** DISABLE-TRUTHFUL today / REPLACE-REAL later.

### M-065/M-066/M-067 — repair write path deferred (honest)
- **Where:** `src-tauri/src/commands.rs:404-416` (`apply_repair` → `not-implemented` "repair apply is deferred: the engine is read-only on sources"), `:424-427` (`get_undo_log` → empty Vec "no repairs were ever applied"), `:429-438` (`undo_repairs` → `not-implemented`).
- **Does:** truthful typed refusals — the correct counterpart to the mock's simulated repairs (M-021) and the UI's fake Repair All (M-038).
- **Resolution:** REPLACE-REAL when the engine write path lands; until then DISABLE-TRUTHFUL (already is).

### M-068 — get_driver_status honest
- **Where:** `src-tauri/src/commands.rs:449-458` — `installed: false`, note "no kernel driver — userspace raw-volume access".
- **Resolution:** none needed (truthful; contrast with mock M-022).

### M-069 — pick_directory returns None
- **Where:** `src-tauri/src/commands.rs:520-528` — `Option<String>` → `None` (rfd/tauri webkit2gtk conflict on Linux; native picker deferred).
- **Depends on it:** home choose-folder flow, recovery Browse (both currently lean on the mock's canned picker instead).
- **Category:** placeholder response (documented).
- **Resolution:** REPLACE-REAL (native picker) — DISABLE-TRUTHFUL meanwhile.

### M-070 — get_health adapter limitations (truthful)
- **Where:** `src-tauri/src/commands.rs:330-394`: per-attribute status only for ids 5/197/198 (else `'unknown'` — "never a guessed green"), `trim_enabled: None`, `disk_class` 'ssd' only for NVMe else 'unknown'.
- **Does:** honest mapping; narrower than the mock's rich table (M-019) — the UI must render these unknowns gracefully.
- **Resolution:** REPLACE-REAL as engine SMART coverage grows.

### M-071 — raw tree mode returns empty page
- **Where:** `crates/diskwizard-ipc/src/results.rs:385-392` — any mode other than "path"/"type" (i.e. the contract's raw mode) returns an empty `TreePage` ("Raw-origin nodes come from the deep scan (deferred — the honest state today is an empty page, never fabricated entries)").
- **Does:** the UI's Raw tree is empty against the real backend while the mock fabricates a full raw tree (`node-space.ts:907-923`).
- **Depends on it:** results explorer raw tree mode.
- **Category:** placeholder response (truthful).
- **Resolution:** REPLACE-REAL (deep-scan raw results) — reconcile UI expectations meanwhile.

### M-072 — real preview limited to hex/text, 256 KB cap
- **Where:** `crates/diskwizard-ipc/src/results.rs:16` (`PREVIEW_MAX_BYTES = 256 * 1024`), `:506-560` (`request_preview`: real `recover::read_data`, text for known text extensions truncated at 64 KiB, else hex; directories → `preview-unsupported`).
- **Does:** the real backend supports only two of the six preview kinds the mock simulates (image/pdf/av/office have no engine previewer) and caps at 256 KB (mock hex cap is 64 KiB, mock "too large" threshold is 64 GiB — see M-016).
- **Depends on it:** preview pane; e2e preview assertions (mock-driven).
- **Category:** capability mismatch (mock over-promises).
- **Resolution:** REPLACE-REAL for the missing kinds; align caps contract-wide.

### M-073 — node-id convention divergence
- **Where:** mock ids `f{idx}` parsed with `nodeId.replace(/^f/, '')` (`mock-connector.ts:681, 716, 825, 962`); real ids are `mft-{record}` (`crates/diskwizard-ipc/src/results.rs:76`), `cat:{label}` (`:482`), `{prefix}:volume-{n}` (`state.rs:161, 179`), `mount:{letter}` (`state.rs:1101`).
- **Does:** not a fake per se — the UI passes ids opaquely — but any component that ever parses ids (or tests pinning `f123` formats) will silently break against the real backend.
- **Depends on it:** selection store, preview, recovery selection (all opaque today — verified).
- **Category:** integration risk (documented).
- **Resolution:** REPLACE-REAL discipline: ids stay opaque strings; add a contract test.

### M-074 — tauri connector DEFAULT_RECOVERY_OPTIONS fallback
- **Where:** `ui/src/connector/tauri/tauri-connector.ts:158-164` (`DEFAULT_RECOVERY_OPTIONS`) used at `:298` when `get_recovery_state` is asked for a job not started in this UI session (e.g. after a webview reload the map is empty).
- **Does:** fabricates the options a job was started with instead of the job's real ones.
- **Real implementation:** include options in the `get_recovery_state` IPC response.
- **Depends on it:** recovery state hook after reload.
- **Category:** fake-value (minor).
- **Resolution:** REPLACE-REAL (extend the IPC DTO).

### M-075 — out-of-Tauri-runtime loud stub
- **Where:** `ui/src/connector/tauri/tauri-connector.ts:113-128` (`call()` throws `not-implemented` when `isTauriRuntime()` is false: "the real engine bridge requires the Tauri runtime").
- **Does:** the good pattern — refuses loudly, never simulates. (The connector/index.ts header `:5` still calls it "currently a loud stub", stale wording — the adapter is fully wired.)
- **Resolution:** none (truthful); update the comment.

---

## D. Tests and e2e — scoping check

### M-076 — vitest doubles properly scoped
- **Where:** `ui/vite.config.ts:61-63` (`test.include: ['tests/**/*.test.{ts,tsx}']`, `setupFiles: ['./tests/setup.ts']`); `ui/tests/setup.ts` (jsdom matchMedia shim, cleanup); doubles: `ui/tests/window-controls.test.tsx:26` (`vi.mock('@tauri-apps/api/window')`), `ui/tests/logger.test.ts:68, 78` (`FakeObserver`, `vi.stubGlobal`), `ui/tests/sidebar.test.tsx:88`.
- **Does:** all `vi.mock`/stub usage lives under `tests/`, referenced only from the vitest config — no production import path reaches them (verified: no `vi.` usage in `src/`).
- **Category:** test-shim-in-prod-path: NO (correct).
- **Resolution:** MOVE-TO-TEST-SCOPE (already; keep the include pattern).

### M-077 — Playwright suite runs against the mock
- **Where:** `ui/playwright.config.ts:5-24` (webServer `pnpm preview --port 4173`; comment "connector-isolated mock mode") — `VITE_CONNECTOR` is unset for preview, so `connectorMode()` defaults to mock (M-001); `ui/e2e/smoke.spec.ts:49` even budgets "mock full chain finishes < 60 s" (depends on M-009's timing model).
- **Does:** the golden-path e2e validates the simulator, not the real IPC (the real shell is exercised by cargo-level CI: `.github/workflows/e2e.yml:27-34` builds with `VITE_CONNECTOR=tauri`).
- **Depends on it:** CI UI smoke.
- **Category:** test-shim-in-prod-path: NO (test scope) — but the coverage is mock-conditional.
- **Resolution:** MOVE-TO-TEST-SCOPE (fine), and keep the tauri-build e2e lane as the real-backend check.

### M-078 — tests importing mock internals
- **Where:** `ui/tests/connector-mock.test.ts:2` (`MockConnector`), `ui/tests/node-space.test.ts:2` (`NodeSpace`), `ui/tests/format.test.ts:14` (`mulberry32`), `ui/tests/reference-surfaces.test.tsx:80` (asserts the WMI-labeled synthetic SMART display).
- **Does:** test files import the mock directly — legitimate; the boundary rule (only `src/queries` + `src/connector` may import the factory, `ui/scripts/arch-lint.mjs` A1) keeps components clean.
- **Resolution:** MOVE-TO-TEST-SCOPE (correct).

---

## Summary tables

### By category

| Category | Count | IDs |
| --- | --- | --- |
| mock-backend | 14 | M-001, M-002, M-004, M-011, M-014, M-021, M-024, M-025, M-026, M-027, M-029, M-030, M-016(partial), M-005(partial) |
| fake-value | 26 | M-003, M-006, M-008, M-009, M-010, M-012, M-013, M-015, M-017, M-018, M-019, M-020, M-022, M-023, M-031, M-032, M-033, M-034, M-035, M-037, M-038, M-041, M-042, M-043, M-046, M-052, M-055, M-059, M-074 |
| hardcoded-constant | 10 | M-028, M-039, M-044, M-045, M-047, M-049, M-051, M-053(partial), M-054, M-058, M-060 |
| test-shim-in-prod-path (or dev-gated / correctly test-scoped) | 12 | M-007, M-036, M-056, M-057, M-061, M-062, M-063, M-076, M-077, M-078, M-002(scoped), M-005/M-006/M-029(scoped with mock) |
| placeholder response / honest stubs (Rust) | 7 | M-064, M-065, M-066, M-067, M-068, M-069, M-071, M-072, M-075 |
| dead-code / integration risk | 2 | M-056 (unreachable scenario), M-073 (id-convention divergence) |

(Entries with dual categorization count once in their primary bucket; total distinct entries: **78**.)

### By resolution recommendation

| Recommendation | Count | Representative IDs |
| --- | --- | --- |
| REPLACE-REAL | 44 | M-001, M-003, M-008–M-013, M-015–M-020, M-022–M-024, M-027, M-037–M-041, M-044–M-053, M-064, M-069, M-071, M-072, M-074 |
| DISABLE-TRUTHFUL | 11 | M-016 (image/pdf/av/office kinds), M-038, M-043, M-050, M-055, M-059, M-065, M-070 |
| REMOVE-ENTIRELY | 5 | M-039, M-042, M-047 (fallback part), M-050 (alt), M-059 (buy-toast claim) |
| MOVE-TO-TEST-SCOPE | 18 | M-002, M-005, M-006, M-007, M-012 (injector), M-021, M-029, M-030, M-036, M-056, M-057, M-061, M-062, M-063, M-076, M-077, M-078 |

### Headline findings

1. The mock connector is the **default** backend for every non-release build; release tags are protected only by the `VITE_CONNECTOR=tauri` convention in `.github/workflows/release.yml:26`.
2. The Rust side is clean by policy ("never simulated data") — every unimplemented surface returns a typed honest error/null; the fake-value debt is concentrated in `ui/src/connector/mock/**` plus six feature pages (repair, lost-partition, activation, home, sd-card, recovery) that carry their own canned data regardless of connector mode.
3. Biggest single-item risks: the repair page's instant "Repair All" (M-038), the lost-partition page's no-scan "completed" step (M-041), and the choose-folder dialog's invented folder tree (M-046) — these fake success flows exist even when the real connector is active.
