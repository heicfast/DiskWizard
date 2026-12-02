# CAPABILITY-MATRIX — user-facing capabilities vs. backend reality

Observed 2026-12-02, from the Phase-0 survey sheets. One row per user-facing
capability: what the backend actually does, what the UI shows, and where the
evidence lives. Statuses are grounded in the sources, never in intent.
Context: the wiring-stable-release session (worklog/WIRING-PLAN.md) is a
PLAN with nothing implemented yet — every "IN FLIGHT" note below marks
planned work, not completed work. Shipped Rust source contains zero
TODO/FIXME markers; everything the engine cannot do returns a typed error,
an empty list, or an honest null (PRODUCT-STATE §9).

Sources (newest-first trust order when they disagree): worklog/PRODUCT-STATE.md
(§2 command inventory, §9 gaps, §10 verdict) · worklog/CORE-SURFACE.md (§8
cancellation, §11 gaps) · worklog/MOCK-INVENTORY.md (78 entries) ·
worklog/SMART-MATRIX.md + worklog/SMART-REMAINING.md · docs/ROADMAP.md ·
worklog/WIRING-PLAN.md. Evidence path keys: `cmds` = src-tauri/src/commands.rs,
`ipc` = crates/diskwizard-ipc/src, `core` = crates/diskwizard-core/src,
`ui` = ui/src.

## Status legend

| Status | Meaning |
| --- | --- |
| REAL | Works end-to-end: engine → IPC → UI. |
| REAL-WINDOWS-ONLY | Real on Windows; honest empty list or typed refusal on other OSes. |
| PARTIAL | Real but limited — some fields or paths are placeholders. |
| TRUTHFUL-STUB | Typed refusal, honest empty page, or honest null — never faked. |
| DEFERRED | A docs/ROADMAP.md item; no engine surface exists yet. |
| SIMULATED-DEVONLY | Mock-connector simulator only; **build-excluded from release bundles** (vite mock-exclusion → throwing stub; `pnpm build:mock` for dev preview/e2e). |

## 1. Devices and scan

The device + quick-scan pipeline is the product's verified core: physical
enumeration with elevation classification, the MFT walk, deleted detection
and recycle flow, all streamed over Tauri 2 IPC channels.

| Capability | Status | Backend reality | UI surface | Evidence |
| --- | --- | --- | --- | --- |
| Physical device enumeration | REAL-WINDOWS-ONLY | `enumerate_physical` probes `\\.\PhysicalDrive0..31` (CreateFileW GENERIC_READ, share read\|write); every probe denied → typed `device-permission`; non-Windows → honest empty list | Home/SD-card/health/repair pickers via `useDevices`; permission surface renders the reasonKey | ipc/state.rs:66-120; core/device/raw.rs:56-58,387-403; PRODUCT-STATE §5 |
| Device info / capacity | REAL | geometry IOCTLs (sector sizes, size) with GetFileSizeEx fallback; used bytes from $Bitmap on NTFS volumes | device cards, capacity/used display, refresh button | ipc/state.rs:137-188,286-345; core/device/raw.rs:213-324; cmds:49-64 |
| Partition / volume discovery (MBR/EBR/GPT) | REAL | MBR + EBR extended chains (cap 50 sectors) + GPT (header CRC32, 128-entry clamp, backup-GPT detection); `probe_ntfs` boot probe is the authoritative NTFS detector; `OffsetDevice` exposes a partition as a volume | volume rows on device cards | core/partitions.rs:1-49,75-103,437-457; ipc/state.rs:137-188 |
| Scan start / pause / resume / cancel | REAL | one thread per scan; `ScanControl` atomics; pause = 25 ms hold loop with cancel-wins; cancel re-checked before tree build; cancelled scan keeps partial results and auto-saves | wizard start; ScanProgressPage controls; stop-confirm dialog | ipc/state.rs:377-427,904-907; core/scan/mod.rs:152-183; CORE-SURFACE §8 |
| Scan progress streaming (ETA/throughput) | REAL | `Channel<ScanProgressEvent>` (17 fields incl. etaSeconds/throughput); monotonic progress every 128 MFT records; ETA from elapsed×remaining; Weak sinks, broadcast outside the lock | progress gauge + status line; `get_scan_state` polling stays authoritative | ipc/dto.rs:67-84; ipc/state.rs:734-747,811-968; core/scan/mod.rs:26,213-220; cmds:107-121 |
| Quick-scan MFT walk | REAL | records 0..total with USA fixup + $MFTMirr fallback (records 0..4); $ATTRIBUTE_LIST chains followed for a fragmented $MFT; corrupt/torn/unused/destroyed counted in ScanSummary | feeds the results index and live found-counts | core/scan/mod.rs:133-224; core/ntfs/mft.rs:354-427; PRODUCT-STATE §10 |
| Deleted-file detection + confidence grading | REAL | deleted viability via $Bitmap free-ratio + ClaimMap live-extent claims; Confidence High/Medium/Low (resident/size/sparse/free-ratio bands); `initialized` size is informational only | confidence pills; origin/confidence filters | core/scan/mod.rs:186-190,293-326,502-541; core/ntfs/bitmap.rs:17-284 |
| Recycle-bin flow | REAL | $I v1/v2 parse, $I/$R twin pairing (char[1] flip rule), original name restored onto the $R twin, consumed $I dropped from the result set; runs in the tree-build stage | Recycle-Bin quick target; results grouping | core/scan/recycle.rs:1-13,80-145,240-322; ipc/state.rs:811-968; PRODUCT-STATE §6 (e2e) |

## 2. Results, trees, and preview

Server-side queries, trees and bounded previews are real; the only honest
holes are the raw-origin tree (awaits deep scan) and rendered preview kinds.

| Capability | Status | Backend reality | UI surface | Evidence |
| --- | --- | --- | --- | --- |
| Results query (filter/sort/paging/count) | REAL | server-side: search, categories, extensions, origins, size, day-granularity dates, node-id scopes (dir:/cat:); junk folder/file suppression; PriorityDisplayType tier sort; page limit clamped 1..=10_000; count_results | filter bar; 3-pane explorer; 200-row infinite pages | ipc/results.rs:117-314; ui/src/queries/results.ts:12; cmds:126-171 |
| Results tree (path/type) | REAL | path_tree (500-node cap, MAX_DEPTH 128, orphans → "File Path Lost"); type_tree by category | tree pane; treeMode switch | ipc/results.rs:375-497; core/scan/mod.rs:562-600 |
| Raw-origin tree | TRUTHFUL-STUB | mode other than path/type → honest empty TreePage ("Raw-origin nodes come from the deep scan (deferred)") — never fabricated entries | Raw tree renders empty against the real backend; the mock fabricates one (dev/test only) | ipc/results.rs:388-394; MOCK-INVENTORY M-071; ROADMAP item 1 |
| Node detail | REAL | confidence_reason derived from runs/resident; cluster_count; attributes (mftRecord, deleted, resident, dataRuns) | preview-pane metadata block | ipc/results.rs:328-371; cmds:149 |
| Hex preview | REAL | real volume reads ≤ 256 KiB (`PREVIEW_MAX_BYTES`); hex capped 64 KiB; directories → `preview-unsupported` | preview pane; hex rows formatted in a Web Worker | ipc/results.rs:16,501-566; ui/src/workers/hex.worker.ts; cmds:171 |
| Text preview | REAL | Text kind for 14 known text extensions, truncated at 64 KiB | preview pane | ipc/results.rs:501-566 |
| Image / pdf / audio / video / office preview | DEFERRED | no engine previewer: `request_preview` yields Hex\|Text only — these files fall back to a hex dump of real bytes; rendered kinds are a ROADMAP deferral | mock renders its synthetic kinds (SIMULATED-DEVONLY, M-016); the real path previews hex/text truthfully | ROADMAP (preview/thumbnails deferral); MOCK-INVENTORY M-016, M-072 |
| Thumbnails | TRUTHFUL-STUB | `get_thumbnail` → always `None` ("no thumbnail renderer in the engine yet") | thumbnail card renders the absence; the mock draws SVG thumbnails (dev/test only) | cmds:180-189; MOCK-INVENTORY M-064, M-017 |

## 3. Recovery and sessions

Recovery is real with SHA-256 verification and real collision policies; the
open gap is progress granularity (placeholder fields), not correctness.

| Capability | Status | Backend reality | UI surface | Evidence |
| --- | --- | --- | --- | --- |
| Recovery (selection modes, collision policy, SHA-256) | REAL | RecoverySelection Nodes\|All; destination probe-write + canonical-path overlap guard; collision skip/overwrite/rename against real destination state; sanitize_name + atomic rename; post-write SHA-256 verification; `fileRepair:true` → typed not-available; 500-item report cap | recovery queue page; report dialog | ipc/results.rs:588-662,675-836; core/recover/mod.rs:17-69,210-252; cmds:233-299 |
| Recovery progress (per-item states) | PARTIAL | real per-item outcomes with typed FailureInfo, real bytes/throughput, statuses completed/completed-partial/cancelled; BUT currentFile/currentFileProgress/failedCount/skippedCount/verifying/etaSeconds are constant None/0 placeholders — progress is per-item, not per-byte | recovery progress via Channel; T12 fills the fields or marks them truthfully unavailable — IN FLIGHT | ipc/results.rs:897-913,935-958; ipc/dto.rs:278-291; CORE-SURFACE §11.4 |
| Sessions (save/list/load/resume, auto-save) | REAL | `.rsf` JSON v1 (params, nodes, paths); auto-save on every finish incl. cancelled (`auto_<target>_<timestamp>.rsf`); load restores the full result index as a completed scan; list sorted saved_at DESC. Limit: resume restores results, not a mid-scan checkpoint (a rescan starts at record 0) | Backup page checkpoint list; home resume row; results save CTA | ipc/state.rs:450-484,486-574,1010-1013; CORE-SURFACE §4; cmds:194-223 |

## 4. SMART and health

Real IOCTL + WMI hybrid on Windows with per-field provenance; honest
absence everywhere else. Hardware value-evidence is pending (see
docs/OPEN-ITEMS.md group d).

| Capability | Status | Backend reality | UI surface | Evidence |
| --- | --- | --- | --- | --- |
| Smart select ("select best files") | REAL | engine-side `smart_selection` IPC: best recovery-condition file per name over the FULL filtered set (deleted beats existing, then confidence grade); mock parity mirrors the engine semantics | results-explorer magic-wand + context menu; engine ids returned | src-tauri commands.rs `smart_selection`; ipc/results.rs `smart_selection`; ui/src/queries/results.ts |
| Selection statistics (neededBytes / selected bytes) | REAL | `get_results_stats` IPC: exact file count + byte total over the real node index, all-mode `excludeIds` honored (the recover-all exclusions defect — fixed) | recovery destination space check; results bottom bar | ipc/results.rs `results_stats`; ui/src/queries/results.ts `useResultsStats`; bridge test `results_stats_counts_selection_exactly` |
| Scan close guard | REAL | window close mid-scan: first request warns, second within 5 s cancels the scan honestly then closes (browser dev: beforeunload) | app shell | ui/src/app/shell.tsx onCloseRequested; i18n scan.closeGuardWarning |
| Scan sector ticker | REAL | sector counts derived from the scanned volume\'s real sectorSize (hidden when unknown — never a fabricated divisor) | scan HUD | ui/src/features/scan-progress/scan-progress-page.tsx |
| SMART on Windows (NVMe log, ATA table, WMI counters, provenance) | REAL-WINDOWS-ONLY | hybrid dispatch behind `SmartProviders`: IOCTL NVMe health log + ATA SMART table (SMART_RCV_DRIVE_DATA) + WMI MSFT_PhysicalDisk/reliability counters; merge with per-field provenance; every field `Option`; unsupported_reason failure chain; no synthesized health score. USB-bridged SAT fallback unimplemented; SMART-capable-hardware evidence PENDING | Health page telemetry tiles, NVMe/ATA/WMI cards, provenance chips, unsupported state | ipc/health.rs:14-105; core/smart/query.rs:119-324; core/smart/win.rs; core/smart/wmi.rs; SMART-MATRIX; cmds:310-321 |
| SMART non-Windows | TRUTHFUL-STUB | no provider on non-Windows: `list_health_devices` → empty list; registry devices (images) get `SmartData::unsupported`, never omission | Health page shows the honest empty state | ipc/health.rs:107-118,130-141; CORE-SURFACE §9 |
| Health legacy adapter (`get_health`) | PARTIAL | SmartData → legacy DiskHealth shape; per-attribute status derived ONLY from raw counters 5/197/198, everything else "unknown" — never a guessed green; disk_class/trimEnabled stay unknown/None (no truthful source) | legacy attribute table renders the unknowns | cmds:330-394; PRODUCT-STATE §9 |

## 5. Repair

Dry-run verdicts are real engine output; every write path is a typed
refusal (the engine is read-only on sources by design).

| Capability | Status | Backend reality | UI surface | Evidence |
| --- | --- | --- | --- | --- |
| Repair dry-run | REAL | real volume_check verdicts: strict DBR → loose recognize → 6-step check_volume, MFT assessment, root-dir check, backup-DBR at $Bitmap-derived last sector → findings; `canApply` always false | repair page findings + consent flow | ipc/state.rs:1143-1301; core/ntfs/volume_check.rs:82-380; cmds:397 |
| Repair apply / undo | TRUTHFUL-STUB | `apply_repair`/`undo_repairs` → typed not-implemented ("repair apply is deferred: the engine is read-only on sources"); `get_undo_log` → always empty | repair page "Repair All" currently fakes success client-side (M-038) — IN FLIGHT fix T13; the mock simulates apply/undo (dev/test only) | cmds:404-438; MOCK-INVENTORY M-065–M-067, M-021, M-038; ROADMAP (repair ops) |

## 6. System and shell

| Capability | Status | Backend reality | UI surface | Evidence |
| --- | --- | --- | --- | --- |
| Driver status | REAL | honest report: installed=false, "no kernel driver — userspace raw-volume access" | settings engine-status row; about dialog | cmds:449-458; MOCK-INVENTORY M-068 |
| App info | REAL | version = CARGO_PKG_VERSION (0.1.0), engine_version, OS; deliberate version split vs UI package 0.3.4 | settings page; about dialog | cmds:461-469; PRODUCT-STATE §8 |
| Destination validation | REAL | real create_dir_all + probe write + free-space check (GetDiskFreeSpaceExW); destination-overlap guard; typed destination-invalid/destination-unwritable | recovery destination gate + drive rows | cmds:472-518; ipc/state.rs:1019-1053; core/recover/mod.rs:26-35 |
| Folder picker | TRUTHFUL-STUB | `pick_directory` → always `None` (rfd conflicts with tauri 2.13 webkit2gtk on Linux); typed-path input + validate_destination carry the flow; native picker = ROADMAP item 3 | home choose-folder dialog currently invents subfolders (M-046) — IN FLIGHT fix T9 | cmds:520-528; MOCK-INVENTORY M-069, M-046; ROADMAP item 3 |
| Open path | REAL-WINDOWS-ONLY | explorer spawn on Windows; typed not-available elsewhere | results context menu "Open location" | ipc/state.rs:1118-1134; cmds:536 |
| Mount points / free space | REAL-WINDOWS-ONLY | GetLogicalDrives + GetDiskFreeSpaceExW; honest empty/None elsewhere | destination drive rows | ipc/state.rs:1019-1114; cmds:531 |
| Settings persistence | REAL | theme/locale/density + diagnostics log export, all client-side (localStorage); no server-side settings store | settings page | PRODUCT-STATE §5; ui/src/stores/ui-store.ts; ui/src/i18n/index.ts:11-19 |

## 7. Deferred surfaces and the dev simulator

| Capability | Status | Backend reality | UI surface | Evidence |
| --- | --- | --- | --- | --- |
| Deep scan / carving | DEFERRED | three-layer signatures surface exists (magic32/16 registries, raw_signs, 8 grammar validators) but is consumed by no scan stage; deep pass = bitmap-gated free-space sweep + RSTR-page anchor + INDX block claim + region merge (ROADMAP item 1) | none — the raw tree is honestly empty | core/signatures/mod.rs:36-46; ROADMAP item 1; PRODUCT-STATE §10 |
| Lost-partition search | DEFERRED | partition enumeration is real, but no lost-partition search job exists in the engine | page renders a canned 3-disk catalog and flips to "Scan Completed" without scanning — IN FLIGHT fix T13 | MOCK-INVENTORY M-040, M-041; WIRING-PLAN T13 |
| File repair (photo/document/video) | DEFERRED | product intent only — no code exists anywhere | repair page queue is canned samples with an instant fake "repaired" state — IN FLIGHT fix T13 | ROADMAP (deferred list); MOCK-INVENTORY M-037, M-038 |
| Cloud destinations | DEFERRED | no cloud provider behind the connector contract | placeholder Cloud tab with generic copy — IN FLIGHT (DISABLE-TRUTHFUL or REMOVE) | MOCK-INVENTORY M-050; WIRING-PLAN worklist |
| Licensing / activation | DEFERRED | no backend command exists for activation | UI-only dialog; fallback license key on paste-block + "provider unavailable" — IN FLIGHT (M-042/M-043) | PRODUCT-STATE §9; MOCK-INVENTORY M-042, M-043; ROADMAP (licensing deferral) |
| Mock backend (dev/test simulator) | SIMULATED-DEVONLY | MockConnector: 11 scenarios, ~1.2 M-node procedural index, behavior injections, setInterval-driven scan/recovery tickers; runtime-selected only OUTSIDE the Tauri shell (browser dev/preview/Playwright); production builds EXCLUDE the module (vite alias → stub) — the shipped installer carries no simulator code | DEV-gated dev panel + scenario control (explicit opt-in inside the shell) | ui/src/connector/index.ts; ui/src/connector/mock/mock-connector.ts + mock-connector-stub.ts; vite.config.ts; ui/playwright.config.ts |

## Streaming and error model (context for the REAL rows)

- No `app.emit()` event sites exist anywhere; all streaming is Tauri 2 IPC
  channels (`Channel<ScanProgressEvent>`, `Channel<RecoveryProgressEvent>`)
  adapted to the ipc sink traits; scan sinks are Weak and pruned, sends
  happen outside the locks (PRODUCT-STATE §3).
- Error chain: core `Error` → `IpcError` (one machine code per variant,
  engine message preserved) → shell `AppError` `{kind, code, message,
  reasonKey}` → TS `ConnectorError`; the codesets match by design
  (CORE-SURFACE §7).

## Source disagreements observed while compiling

- Command count: PRODUCT-STATE §2's header says "38 commands" but its table
  lists 39, and CORE-SURFACE §6 says 39 verified 1:1; the tree registers 39
  `#[tauri::command]`s (src-tauri/src/lib.rs:59-99). The commands.rs header
  comment still says "36 ops, 37 commands" (stale — SMART-REMAINING G9).
- USB/SAT ATA passthrough: SMART-MATRIX's USB row calls the
  IOCTL_ATA_PASS_THROUGH fallback "implemented but untested";
  SMART-REMAINING G3 says unimplemented. The tree agrees with
  SMART-REMAINING: no ATA-passthrough code exists in core/smart/win.rs and
  the `Win32_Storage_IscsiDisc` feature is declared but unused
  (crates/diskwizard-core/Cargo.toml:21-30).

## Per-surface completeness — quoted from PRODUCT-STATE §10 (2026-12-02)

- engine quick-scan: **90%+**
- recovery: **85%** (progress granularity and repair deferred)
- IPC/bridge: **95%**
- UI: **90%** (all designed pages present; several show honest-empty
  production states)
- SMART: **80%** (Windows-only)
- repair: **40%** (dry-run verdicts only)
- deep scan: **0%** (infrastructure ready, unwired)

PRODUCT-STATE §10 bottom line: "a genuinely working NTFS quick-scan +
recovery product for Windows with an honest boundary. The
quick-scan→results→recover slice is real, engine-backed, and validated
end-to-end on real devices; surfaces beyond that either render honest
empty/unsupported states or refuse with typed `not-implemented` errors."
