# PRODUCT-BEHAVIOR.md — DiskWizard product behavior inventory (for reference-parity diff)

Audit base: git HEAD `30c0943` (DiskWizard workspace, read-only audit). Every claim below was re-verified against the current tree by opening the cited file at the cited lines; comments were NOT trusted where code disagrees (two such cases are flagged inline). Citations are repo-relative `file:line`. "Bridge" = `crates/diskwizard-ipc` (real backend), "mock" = `ui/src/connector/mock/mock-connector.ts` (dev/browser-mode connector only). This sheet documents the product AS IT EXISTS TODAY, including gaps.
Corpus re-verified 2026-12-02 against heicfast/DiskWizard_research @ 0a2f26a (re-upload of easeus-drw-research, same content); 0/0 corpus citations resolve (this sheet cites only the DiskWizard product tree, no corpus paths).

---

## 1. SCAN STAGES

### 1.1 Engine side (`crates/diskwizard-core`)

- Engine `Stage` enum has two variants, `Quick` and `Deep`, but only `Stage::Quick` is ever constructed (progress events carry it) — `crates/diskwizard-core/src/scan/mod.rs:56-60`, `scan/mod.rs:172`.
- `quick_scan` is ONE linear pass over MFT records `0..total_records` where `total_records = $MFT real_size / record_size` — `scan/mod.rs:104-117`, `crates/diskwizard-core/src/ntfs/mft.rs:118`.
- Per-record classification inside the walk: read failure → `corrupt` — `scan/mod.rs:127-133`; first 16 bytes all zero → `unused` — `scan/mod.rs:135-141`; USA fixup mismatch → `torn` — `scan/mod.rs:142-146`; record yields no node → `corrupt` if in-use, `unused` if freed — `scan/mod.rs:147-163`.
- Extension records (`base_record != 0`) yield no node, so in-use extension records of large/fragmented files are counted `corrupt` — `scan/mod.rs:189-193` + `scan/mod.rs:153-161`.
- Metadata records with no `$DATA` and not a directory (e.g. `$Bitmap`) yield no node — `scan/mod.rs:258-262`.
- Result is `ScanSummary {total_records, live, deleted, corrupt, unused, torn, cancelled, elapsed_ms}` — `scan/mod.rs:70-80`.
- Tree reconstruction (`build_paths`) is a separate engine function, but it is invoked by the IPC layer after the walk, not inside `quick_scan` — `scan/mod.rs:349-387`, `crates/diskwizard-ipc/src/state.rs:909-915`.
- No deep / advanced / complete / carving scan exists in the engine; `$ATTRIBUTE_LIST` following (extension records) is parse-supported but never followed — `crates/diskwizard-core/src/ntfs/mft.rs:9-13`, `mft.rs:22-66`.

### 1.2 Bridge side (`crates/diskwizard-ipc/src/state.rs`, `run_scan`)

Stage string machine (DTO field `stage`): `volume-analysis` → `quick-index` → `tree-build` → `done`. Set at `state.rs:657-658` (initial `volume-analysis` in the progress event) and `state.rs:676-677` (status/stage fields), then `state.rs:825`, `state.rs:848`, `state.rs:910`, `state.rs:939` (failure path) / `state.rs:960` (finish). The stages `deep-walk` and `carve` are NEVER set by the bridge.

Status string machine: `starting` (initial, `state.rs:657`, `state.rs:676`) → `running` (`state.rs:824`) → `paused` (`state.rs:398`) ↔ `running` (`state.rs:410`) → terminal `completed` / `cancelled` (`state.rs:905`, `state.rs:931`) or `failed` (`state.rs:948`). The contract statuses `pausing`, `resuming`, `stopping`, `idle` are never set by the bridge — `ui/src/connector/contract.ts:149-159` vs the `set_status` call sites above.

Scan job runs on a spawned std thread — `state.rs:377-379`.

### 1.3 UI-visible phase names

- Contract `ScanStage` union: `'volume-analysis' | 'quick-index' | 'deep-walk' | 'carve' | 'tree-build' | 'done'` — `ui/src/connector/contract.ts:161-162`.
- `scanPhaseOf` groups stages: `quick-index`/`volume-analysis` → `'quick'`; `deep-walk`/`carve` → `'advanced'`; everything else (`tree-build`, `done`) → `'organizing'` — `contract.ts:164-171`.
- Scan HUD (bottom control cluster) status line 1 renders `Quick Scanning {{percent}}` when phase is `quick`, otherwise `Advanced Scanning {{percent}}` — i18n strings at `ui/src/i18n/en.ts:177-178`, selection logic at `ui/src/features/scan-progress/scan-progress-page.tsx:170-179`. Note: during `tree-build` (organizing) the HUD still shows the "Advanced Scanning" label, because the ternary only special-cases `quick` — `scan-progress-page.tsx:177-179`.
- Other HUD strings: `Files Found: {{count}} ({{size}})` — `en.ts:176`; `Reading sector: {{current}}/{{total}}` — `en.ts:182`; `Remaining time: {{time}}` — `en.ts:187`; `Searching: {{path}}` full-width ticker — `en.ts:210`, `scan-progress-page.tsx:144-153`; `Scan Completed` / `Scan Failed` / `Scan Paused` — `en.ts:179,180,199`.

### 1.4 Mock connector (dev mode only; not the real backend)

Mock simulates the full 6-stage chain `volume-analysis → quick-index → deep-walk → carve → tree-build → done` with weights 0.04/0.14/0.42/0.24/0.16 — `ui/src/connector/mock/mock-connector.ts:135-149`. When `quickScanAvailable` is false it drops `quick-index` — `mock-connector.ts:364-366`. This is the only place `deep-walk`/`carve` exist in the product — `mock-connector.ts:142-149`.

---

## 2. STAGE-TRANSITION CONDITIONS

- `starting → volume-analysis/running`: thread spawn immediately sets status `running` and stage `volume-analysis`, broadcasts — `state.rs:377-379`, `state.rs:824-826`.
- `volume-analysis → quick-index`: triggered by successful `NtfsVolume::open` on the `OffsetDevice`-wrapped source (transition after storing the open volume for later preview/recovery) — `state.rs:828-849`. On open failure the job goes to `failed` with stage `done` and a typed `FailureInfo` — `state.rs:830-836`, `state.rs:934-952`.
- `quick-index → tree-build`: triggered by `quick_scan` returning `Ok(summary)` (loop exhausted `total_records` or broke on cancel); progress errors set to `corrupt+torn` and `bytes_scanned = bytes_total` first — `state.rs:890-910`. If the cancel flag is set at that moment, the job goes to `cancelled` and tree-build is SKIPPED — `state.rs:904-907`.
- `tree-build → done/completed`: `build_paths` + path attachment to DTOs complete synchronously, then `finish_scan` sets stage `done`, `stage_progress = 1.0`, `overall_progress = 1.0`, ETA `None`, `completed_at`, status `completed`, and auto-saves the session — `state.rs:909-931`, `state.rs:954-977`.
- In-walk stage progress advances per record; a progress event fires every `PROGRESS_INTERVAL_RECORDS = 128` records and on the final record — `scan/mod.rs:170-177`, `scan/mod.rs:23`.
- No user action changes stages; there is NO quick→deep/complete transition anywhere in the real bridge (the "scan ALWAYS runs quick -> advanced automatically" comment in the contract is aspirational, not implemented) — `ui/src/connector/contract.ts:175-179` vs `state.rs:811-931`.
- Completion condition of the walk: `for n in 0..total` loop ends (all records) or cancel break — `scan/mod.rs:117`, `scan/mod.rs:123-126`.
- Session load creates a job directly in status `completed` / stage `done` with a synthesized progress snapshot — `state.rs:537-551`.
- Mock transition condition: `stageProgress >= 1` advances to the next stage — `mock-connector.ts:532-547`.

---

## 3. SCAN PARAMETERS (every numeric constant, value + unit + definition site)

Engine / parsing:

| Parameter | Value | Defined at |
|---|---|---|
| Progress event interval | 128 MFT records | `scan/mod.rs:23` |
| Pause poll sleep | 25 ms | `scan/mod.rs:121` |
| Path recursion MAX_DEPTH | 128 | `scan/mod.rs:350` |
| MFT record size | parsed from BPB 0x40 signed encoding (0x80-0xFF = 2^(256-v)); validated power-of-two in 512..=65_536 bytes | `ntfs/boot.rs:23-38`, `boot.rs:75-79` |
| Bytes per sector | validated power-of-two in 256..=4096 | `boot.rs:56-58` |
| Sectors per cluster | validated power-of-two (any) | `boot.rs:59-62` |
| Cluster size | bytes_per_sector × sectors_per_cluster | `boot.rs:63` |
| $MFTMirr fallback coverage | records 0..4 (`mirr_records = 4`) | `ntfs/mft.rs:127-128`, `mft.rs:168-181` |
| Attributes per record bound | 1024 | `ntfs/attribute.rs:17` |
| Data runs per runlist bound | 16_384 | `ntfs/runlist.rs:23` |
| $ATTRIBUTE_LIST entry bound | 4096 entries | `ntfs/mft.rs:57` |
| $Bitmap load bound | 256 MiB (256×1024×1024 bytes) | `ntfs/bitmap.rs:8` |
| GPT entry bounds | 1024 entries max, entry size 92..=1024 | `partitions.rs:26-28` |

Device layer:

| Parameter | Value | Defined at |
|---|---|---|
| PhysicalDrive probe range | 0..=31 (32 probes, `PHYSICAL_DRIVE_PROBE_COUNT`) | `device/raw.rs:57-58` |
| Raw scratch transfer buffer | 1 MiB (1_048_576 bytes) | `device/raw.rs:64-65` |
| Raw logical sector validation | power-of-two, 512..=65_536 | `device/raw.rs:142-154` |
| Geometry-IOCTL fallback sector size | 512/512 for plain `\\?\` files | `device/raw.rs:302-314` |
| Physical enumeration cadence | re-run on EVERY `list_devices`/`get_device_info` call | `ipc/src/state.rs:347-351` |

Bridge / progress:

| Parameter | Value | Defined at |
|---|---|---|
| Stage weights | volume-analysis 0.04, quick-index 0.80, tree-build 0.16 | `state.rs:851-853` (comment), `state.rs:876` (formula) |
| `bytes_total` initial hint | volume (partition) size in bytes; replaced by `boot.total_sectors × bytes_per_sector` after boot parse | `state.rs:818-823`, `state.rs:843-847` |
| `bytes_scanned` conversion | `records_done × 1024` (`record_size_hint`, fixed, not the real record size) | `state.rs:818`, `state.rs:877` |
| ETA gating | only when `elapsed > 0.05 s && fraction > 0.02` | `state.rs:879` |
| Session file version | 1 (`SessionFile.version`) | `state.rs:617-624` |

Results / preview / recovery:

| Parameter | Value | Defined at |
|---|---|---|
| Preview max file size | 256 KiB (`PREVIEW_MAX_BYTES`) | `ipc/src/results.rs:16` |
| Preview text/hex content cap | 64 KiB | `results.rs:514-531` |
| Text-preview extension list | txt, md, json, csv, log, xml, html, ini, yaml, yml, toml, rs, ts, js, css | `results.rs:467-470` |
| Report item cap (per-list) | 500 (`REPORT_ITEM_CAP`) | `results.rs:17` |
| Results page limit clamp | 1..=10_000 | `results.rs:266` |
| Tree children cap | 500 entries per level | `results.rs:402-407` |
| Collision naming tries | `n` in 2..10_000, then `Error::Limit("collision naming exhausted")` | `core/src/recover/mod.rs:62-68` |
| Post-write verify buffer | 128 KiB | `recover/mod.rs:170` |
| Extraction budget | `$DATA real_size` (NOT `initialized_size`) | `recover/mod.rs:78-86` |

UI:

| Parameter | Value | Defined at |
|---|---|---|
| Results page size | 200 (`RESULTS_PAGE_SIZE`) | `ui/src/queries/results.ts:11` |
| Scan-state poll | 500 ms while status running/starting | `ui/src/queries/scan.ts:104-108` |
| Live invalidation bucket | every 10% of overallProgress (`floor(overall×10)`) | `scan.ts:36,50-55` |
| Elapsed-time ticker | 1000 ms | `scan-progress-page.tsx:102-107` |
| Progress event `overall`→percent | rendered via `formatPercent` | `scan-progress-page.tsx:177-179` |

Mock (dev mode only): tick interval `55 + (scanId.length % 3)×25` ms — `mock-connector.ts:412`; progress poll 150 ms — `mock-connector.ts:458`; stage speed `0.014 + (tick%5==0 ? 0.006 : 0)` per tick (0.22 in test mode) — `mock-connector.ts:493-496`; pause latency 180 ms — `mock-connector.ts:422`; resume 200 ms — `mock-connector.ts:435`; cancel 220 ms — `mock-connector.ts:444`.

---

## 4. PROGRESS COMPUTATION

Engine: `ScanProgress.fraction = (n+1) / total_records`, emitted every 128 records — `scan/mod.rs:170-177`.

Bridge (`run_scan`):

- `stage_progress = ev.fraction.clamp(0,1)` — `state.rs:875`.
- `overall_progress = (0.04 + 0.80 × ev.fraction).clamp(0, 0.84)` during the MFT walk — `state.rs:876`. Volume-analysis exit sets `stage_progress=1.0, overall=0.04` — `state.rs:843-847`. Finish sets both to 1.0 — `state.rs:962-966`. So overall is: 0→0.04 (volume open), 0.04→0.84 (walk), jump 0.84→1.0 (tree-build + finish; no intermediate values during tree-build).
- `files_found` increments for EVERY streamed node, including directories — `state.rs:864`.
- `data_found_bytes` sums `node.size` for non-directories only — `state.rs:865-867`.
- `current_path` is the node's own NAME (not a reconstructed path) — `state.rs:868`.
- `bytes_scanned = records_done × 1024` during the walk; set equal to `bytes_total` when the walk ends — `state.rs:877`, `state.rs:902`.
- `errors = summary.corrupt + summary.torn` (record-parse failures, not unreadable sectors) — `state.rs:899-901`.
- `throughput_bytes_per_second = bytes_scanned / elapsed`, recomputed on every node callback using the `bytes_scanned` value as of the last 128-record progress event — `state.rs:869-870`.
- `eta_seconds = (elapsed / fraction) × (1 − fraction)`, only once `elapsed > 0.05 s && fraction > 0.02`; cleared (None) at finish — `state.rs:879-882`, `state.rs:965`.
- `recoverable_during_scan` is constant `true` — `state.rs:669` (initial), never mutated.
- `device_connected` is constant `true` — `state.rs:670`.
- `bad_sector_map` is always empty — `state.rs:666` (never written elsewhere in `run_scan`).
- Broadcast points: initial start, volume open, stage changes, every 128-record progress event, pause/resume, subscriber prime — `state.rs:826`, `state.rs:849`, `state.rs:884`, `state.rs:911`, `state.rs:734-747`, `state.rs:434-440`.
- Node-level streaming: the engine streams every node through `on_node` — `scan/mod.rs:96-99` — but the bridge only accumulates them in job state; there is NO node event stream to the UI (the UI re-queries `queryResults`/tree, invalidated every 10% bucket) — `state.rs:856-872`, `ui/src/queries/scan.ts:36,50-55`. The claim in `scan/mod.rs:4-6` that "the IPC boundary applies the batching" is stale: no node batching exists.

UI: circular gauge = `overallProgress` — `scan-progress-page.tsx:157-162`; "Reading sector X/Y" = `floor(bytesScanned/512)` / `floor(bytesTotal/512)` — `scan-progress-page.tsx:120-121`; used-time computed from engine `startedAt`/`completedAt` with a 1 s ticker — `scan-progress-page.tsx:99-114`.

Recovery progress: `overall_progress = processed / total` (1.0 when total is 0) — `results.rs:860-879`, `results.rs:901-910`; `throughput = bytes_written / elapsed` — `results.rs:917-921`; `current_file`, `current_file_progress`, `eta_seconds`, `failed_count`, `skipped_count` are always None/0 in events — `results.rs:901-915`; `verifying` always false in events even though every file IS verified post-write — `results.rs:922` vs `core/src/recover/mod.rs:167-181`.

---

## 5. CANCELLATION / PAUSE

- `pause_scan` accepted only when status is `running` or `resuming` (else typed error `scan-not-running`); sets `control.pause=true`, status `paused`, broadcasts — `state.rs:391-401`.
- `resume_scan` accepted only from `paused` (else `scan-not-paused`); clears pause, status `running` — `state.rs:403-411`.
- `cancel_scan` accepted from statuses `running | paused | starting | resuming | pausing`; sets the cancel flag AND clears pause so a paused loop exits — `state.rs:414-427`.
- Engine loop: pause holds in a 25 ms sleep loop while paused and not cancelled (no records consumed) — `scan/mod.rs:120-122`; cancel is checked before every record → `summary.cancelled = true`, break — `scan/mod.rs:123-126`.
- Cancellation is effective ONLY during the MFT walk (quick-index). After the walk returns, cancel is checked once → `finish_scan(..., "cancelled")` which SKIPS tree-build — `state.rs:904-907`. During tree-build there is no cancel or pause check; a cancel issued during tree-build still ends `completed` — `state.rs:909-931`.
- On cancel, everything streamed so far is preserved: `nodes`/`dtos`/`index` stay on the job, status `cancelled`, `overall=1.0`, stage `done`, `completed_at` set — `state.rs:954-971`. Because tree-build is skipped, a cancelled scan's DTOs have `path = None` (flat list; no path tree) — `state.rs:909-930` vs `results.rs:49-54`.
- Every finished scan (completed OR cancelled) auto-saves a `.rsf` session in the sessions dir (partial results preserved across restarts) — `state.rs:973-976`, session write `state.rs:450-484`.
- UI stop flow: stop button → confirmation dialog with stats → `cancelScan` mutation → navigate to results — `scan-progress-page.tsx:239-254`, `scan-progress-page.tsx:339-397`.
- Recovery cancel: `cancel_recovery` sets an AtomicBool checked between items — `src-tauri/src/commands.rs:255-259`, `results.rs:660-662`; final status `cancelled` if nothing was written, else `completed-partial` — `results.rs:772-782`. Recovery has NO pause/resume.
- Device-lost reconnect modal (`deviceConnected === false && paused`) can never trigger on the real bridge (device_connected is constant true) — `scan-progress-page.tsx:78`, `state.rs:670`; mock injects it — `mock-connector.ts:498-510`.

---

## 6. FILTERS

Where filters run: ALL result filtering is post-scan, in-memory, inside the bridge. `query_results` clones the whole DTO vector and runs `filter_matches` linearly — `results.rs:246-280`. There is NO SQLite, NO SQL pushdown, NO engine pushdown: no `rusqlite`/`sqlite` dependency in any Cargo.toml (verified by grep over `Cargo.toml`, `crates/*/Cargo.toml`) and no filter code in `crates/diskwizard-core`. The same in-memory `filter_matches` also scopes recover-all selections — `results.rs:573-585`. The mock connector applies equivalent filtering over its node space (mock-only).

Contract filter shape (UI → bridge): `ResultsFilter { nodeId, treeMode, search, categories, dateFrom, dateTo, sizeMinBytes, sizeMaxBytes, extensions, origins, hideEmptyFiles }` — `ui/src/connector/contract.ts:279-292`; Rust mirror `results.rs:153-167` (dto.rs:154-167).

Semantics (bridge, `results.rs:126-202`):

- `node_id` scoping: `dir:<path>` = subtree prefix match on reconstructed path (missing-path nodes fail); `cat:<category>` = category equality; anything else = exact node-id equality — `results.rs:127-149`.
- `hide_empty_files`: drops kind `file` with `size_bytes == 0` — `results.rs:150-152`.
- `search`: case-insensitive substring over `"name + path"` concatenated, trimmed, empty ignored — `results.rs:153-158`.
- `categories`: any-of on node category (contract ids) — `results.rs:159-166`.
- `extensions`: any-of, ASCII-case-insensitive; nodes WITHOUT an extension are excluded whenever the filter is active — `results.rs:167-175`.
- `origins`: any-of on `origin` (`existing`/`deleted`) — `results.rs:176-180`.
- `size_min_bytes` / `size_max_bytes`: inclusive bounds — `results.rs:181-190`.
- `date_from` / `date_to`: compared against `modified_at` at day granularity via an approximate civil-date→millis formula (31_556_952 s/year, 2_629_800 s/month) — `results.rs:111-124`, `results.rs:191-200`.
- Sort: `name` (case-folded), `modified` (millis, missing=0), `type` (category then extension), `size`, `confidence` (rank excellent=0, good=1, fair=2, poor=3, unknown=4); tie-break by id; direction asc/desc — `results.rs:204-242`. UI default sort: `modified desc` — `ui/src/stores/filter-store.ts:184-186`.
- `count_results` uses the same filter — `results.rs:282-292`.
- Tree modes: `path` (dir-prefix aggregation, cap 500 children per level, `parentHasMore` flag) and `type` (category rollup); mode `raw` returns an EMPTY page (comment: raw-origin nodes are deferred) — `results.rs:341-363`.

UI filter bar and filter store (client-side resolution into the contract payload):

- Controls: File Type (category checkboxes + custom extension input), Date Modified (presets + custom range), File Size (presets + custom MB), "Existing files" checkbox, "Hide 0 KB files" checkbox, Reset — `ui/src/features/results-explorer/filter-bar.tsx:26-70`.
- Category list offered: graphics, video, audio, document, email, archive, bookmarks, other — `filter-bar.tsx:96-105` (`email`/`bookmarks` are never produced by the bridge, see §6 mapping).
- Date presets: yesterday = now−1 d, week = now−7 d, month = now−30 d; custom = from `T00:00:00` to `T23:59:59` — `filter-store.ts:69-92`.
- Size presets: tiny <512 KiB; small 512 KiB..1 MiB; medium 1 MiB..512 MiB; large 512 MiB..1 GiB; huge >1 GiB; custom in MB — `filter-store.ts:94-121`.
- Extension custom input parses `*.doc; *.xlsx` (split on `;,` space, strip leading `*.`) — `filter-store.ts:150-157`, hint `filter-bar.tsx:126-152`.
- "Existing files" toggle maps to `origins: ['existing']`; there is NO deleted-only toggle in the product — `filter-store.ts:213`, `filter-bar.tsx:40-50`.
- NO confidence/grade filter exists anywhere (not in contract, not in bridge) — `contract.ts:279-292`.
- Search box feeds `search` after explicit commit — `filter-store.ts:127-128`.

Category mapping engine→contract: `images→graphics, video→video, audio→audio, documents→document, archives→archive, everything else→other`; engine `applications`, `no-extension`, `other` all collapse to contract `other`; `email` and `bookmarks` are never produced — `results.rs:20-29`, `core/src/classify/mod.rs:5-23`. Engine category is derived purely from the file-name extension (lowercased) — `classify/mod.rs:5-23`.

---

## 7. FILESYSTEM RECONSTRUCTION RULES

- Input: the flat `FileNode` stream; `build_paths` indexes nodes by MFT record number — `scan/mod.rs:349-358`.
- Parent linking: each node's `parent_record` = low 48 bits of the chosen `$FILE_NAME` parent reference (`record_number(reference) & 0x0000_FFFF_FFFF_FFFF`) — `scan/mod.rs:278`, `core/src/ntfs/mod.rs:29-32`.
- Path resolution: recursive parent-chain walk with per-record memoization and a visited set; root record 5 resolves to `""` and the root node itself is never emitted — `scan/mod.rs:389-429`, `scan/mod.rs:374,400-402`.
- Depth bound: recursion capped at `MAX_DEPTH = 128`; exhaustion counts a cycle and returns Err — `scan/mod.rs:350`, `scan/mod.rs:403-405`.
- Cycle handling: re-entering a visited record counts a cycle, memoizes Err, unwinds — `scan/mod.rs:407-411`.
- Orphan handling: a chain whose parent record is missing resolves to Err; the node is emitted under `Lost Files/<name>` — `scan/mod.rs:379-382`. IMPORTANT code-vs-comment divergence: the doc comment claims cycles break to `Lost Files/Cycle` — `scan/mod.rs:346-348` — but the code sends BOTH orphans and cycle members to `Lost Files/<node.name>`; no `Cycle` group exists — `scan/mod.rs:379-382`.
- Stats: `TreeStats {orphans, cycles, resolved}` — `scan/mod.rs:339-344`; orphans counted when an Err chain contains a present record — `scan/mod.rs:424-426`; the stats are computed but DISCARDED by the bridge (`let (entries, _stats)`) — `state.rs:912-915`.
- Output sorted by path string — `scan/mod.rs:385`.
- Deleted parents: no special handling. A deleted directory still resolves its children's paths through itself; names are unmodified (no "(deleted)" suffix, no separate deleted-tree); live children of deleted parents keep the full original path — no origin-specific logic in `build_paths` (`scan/mod.rs:349-429`).
- 8.3 vs long names: display-name preference ranks namespaces Win32(0) < POSIX(1) < Win32+DOS(2) < DOS(3); `choose()` picks the min by (namespace rank, empty-name) — `core/src/ntfs/filename.rs:74-91`. Hard links (multiple `$FILE_NAME` attributes, possibly with different parents) collapse to ONE node under the best-name's parent — all `$FILE_NAME` candidates collected, one chosen — `scan/mod.rs:196-211`, `scan/mod.rs:256`.
- Timestamps: `$STANDARD_INFORMATION` times win; fallback to chosen `$FILE_NAME` times when SI gave none — `scan/mod.rs:214-233`, `scan/mod.rs:263-267`; NTFS 100ns-since-1601 → unix millis — `ntfs/mod.rs:34-43`.
- Empty folders: directory nodes are always emitted (no `$DATA` required) — `scan/mod.rs:260-262` — and appear in the path tree with `fileCount 0`; DTO `child_count` is hardcoded `Some(0)` for directories — `results.rs:89`.
- Path separator in reconstructed paths is `/`; path tree splits on `/` and aggregates (childCount, fileCount, sizeBytes) per level; tree nodes carry id `dir:<base>`, `origin: "existing"` hardcoded and `special: None` (the contract's `special: 'deleted' | 'lost-path' | 'raw-found' | 'unsaved'` values are never produced) — `results.rs:363-432`, `contract.ts:266-269`.
- "Reconstructed"/"lost files" grouping: `Lost Files` is a plain top-level directory label in the path tree (from the `Lost Files/<name>` prefix); the tree tab labeled `Reconstructed` is the `raw` tree mode, which returns an empty page — `results.rs:341-361` + `ui/src/i18n/en.ts:264-266` (`rawFound: 'Reconstructed'`), `ui/src/features/results-explorer/results-explorer.tsx:189-193`.
- Bridge attaches reconstructed paths to DTOs after the walk (zip iteration of parallel node/dto vectors) — `state.rs:916-929`.
- Extension records are not followed (attributes of `base_record != 0` records are skipped), so files whose $DATA spills into extension records lose that data — `scan/mod.rs:189-193`, `ntfs/mft.rs:9-13`.

---

## 8. RECOVERY-CHANCE / CONFIDENCE

Engine confidence (per deleted file; live files are always `Confidence::High`):

- Live (`hdr.in_use`) → `High` unconditionally — `scan/mod.rs:268-271`.
- Deleted, `confidence_for(runs, resident, sparse, bitmap)` — `scan/mod.rs:297-329`:
  - resident `$DATA` → `High` (data is inside the MFT record) — `scan/mod.rs:303-305`;
  - sparse attribute → `Low` (cannot be reconstructed from raw runs) — `scan/mod.rs:306-308`;
  - no/empty runlist → `Medium` — `scan/mod.rs:309-312`;
  - no `$Bitmap` loaded → `Medium` — `scan/mod.rs:313-314`;
  - extent viability via `$Bitmap.free_ratio(runs)` = (free clusters, total checked) — `core/src/ntfs/bitmap.rs:85-102`:
    - `None` (beyond loaded bitmap) → `Medium` — `scan/mod.rs:315-316`;
    - `free == total` (100% of extents free) → `High` — `scan/mod.rs:317-319`;
    - `free × 2 >= total` (≥50% free) → `Medium` — `scan/mod.rs:320-322`;
    - otherwise (<50% free) → `Low` — `scan/mod.rs:323-325`.

Bridge grade mapping (`confidence_grade`): `size_bytes == 0` → `"poor"` FIRST (even for live/High files); then `High→"good"`, `Medium→"fair"`, `Low→"poor"` — `results.rs:31-40`. Consequence: the real backend NEVER produces `excellent` or `unknown` (no code path does) — `results.rs:31-40` is the only producer of `ResultNode.confidence` (`results.rs:87`); `contract.ts:26` declares all five grades.

Display contract (UI):

- Grades rendered exactly as returned, never re-graded — `contract.ts:25`, `ui/src/components/ui/confidence-badge.tsx:11-13`.
- Badge tone: excellent=success(green), good=primary(blue), fair=warning, poor=danger, unknown=neutral; icon per grade (BadgeCheck/ThumbsUp/CircleAlert/CircleAlert/CircleHelp); label from i18n `results.confidence.*` = Excellent/Good/Fair/Poor/Unknown — `confidence-badge.tsx:15-30`, `ui/src/i18n/en.ts:254-260`.
- Preview pane shows the badge with an optional tooltip carrying the connector's `confidenceReason` — `confidence-badge.tsx:49-65`, `ui/src/features/preview/preview-pane.tsx:146`.
- `confidenceReason` strings from the bridge: `"MFT record {n} with {k} data run(s); extents checked against $Bitmap"` (non-resident) or `"resident data ({bytes} bytes) inside MFT record {n}"` (resident) — `results.rs:316-327`.
- `bad_sectors_overlap` is constant `false` — `results.rs:334`.
- Smart-select ("best files" wand) in the UI ranks: score = (origin!=='existing' ? 1_000_000 : 0) + CONFIDENCE_RANK with `excellent=4, good=3, fair=2, poor=1, unknown=0`, best-per-name over the LOADED window (200-row pages) — `ui/src/features/results-explorer/results-explorer.tsx:55-60`, `results-explorer.tsx:163-181`. Note this rank is inverted relative to the bridge's sort rank — `results.rs:204-212`.
- Results table column header "Recovery Chances" sorts by grade — `ui/src/i18n/en.ts:253`, `results.rs:230-231`.

---

## 9. BITLOCKER

- The Rust product has ZERO BitLocker code: no detection, no state query, no unlock command, no manage-bde / ADSI / `FVEAPI` / `DeviceEncryptionStatus` call — grep for `bitlocker` (case-insensitive) over `crates/` and `src-tauri/` returns no Rust hits; the 37 registered Tauri commands contain no BitLocker op — `src-tauri/src/lib.rs:59-97`.
- Contract surface (UI types only): `Volume.bitlocker?: boolean | 'unlocked' | 'locked'` — `ui/src/connector/contract.ts:122-124`; `DeviceStatus` includes `'locked'` — `contract.ts:41`. The bridge DTO `Volume` has no bitlocker field and always reports `status: "ok"` — `ipc/src/dto.rs:23-33`, `state.rs:312`, `state.rs:331`.
- Real-bridge behavior on a BitLocker-locked volume: the NTFS boot probe (OEM `NTFS    ` + 0x55AA) fails, so the volume is simply ABSENT from the device's volume list — no locked state, no message — `core/src/partitions.rs:174-183` (probe) + `state.rs:170-187` (only `p.ntfs` entries become volumes). Whole-disk NTFS probe likewise — `state.rs:158-169`.
- UI rendering of the contract field: 3D drive icon draws an open/closed padlock when `bitlocker` is set — `ui/src/components/ui/brand-icons.tsx:296-305,355-371`; device card resolves `bitlockerState` from the first volume with the field or from a `locked` status — `ui/src/features/device-selection/home-page.tsx:520-524,573`; health page does the same — `ui/src/features/health/health-page.tsx:146,183`. With the real bridge this is always undefined → no padlock.
- Mock fixtures simulate BitLocker states (`bitlocker: 'unlocked'` / `'locked'`) — `ui/src/connector/mock/fixtures.ts:311,535`; the lost-partition page shows static lock icons on its (hardcoded) partition segments — `ui/src/features/lost-partition/lost-partition-page.tsx:443-446`.
- No unlock flow, no password/recovery-key prompt, no "locked volume" refusal or raw-read refusal for encrypted volumes exists anywhere — there is no code path to refuse because encrypted volumes never reach the scan list (see above).

---

## 10. DELETED-RECORD DETECTION

- `deleted` is exactly `!(MFT record flags & FLAG_IN_USE(0x0001))` — `core/src/ntfs/record.rs:14,67-68`, `scan/mod.rs:281`; the same flag decides `live` — `scan/mod.rs:164-168,273`.
- Record classification classes actually produced by the walk: `live`, `deleted`, `corrupt`, `unused`, `torn` (per `ScanSummary`) — `scan/mod.rs:70-80`:
  - `corrupt`: record read fails (I/O / straddling extents / beyond $MFT) — `scan/mod.rs:127-133`; or an in-use record that parses but yields no node (incl. extension records, see §1.1) — `scan/mod.rs:153-161`;
  - `unused`: first 16 bytes of the record are all zero (never-used MFT slot) — `scan/mod.rs:135-141`; or a freed record with nothing recoverable to show — `scan/mod.rs:158-163`;
  - `torn`: USA fixup USN mismatch (checked per sector tail; `usa_count` must equal sectors+1) — `scan/mod.rs:142-146`, `record.rs:79-103`;
  - a freed record that still parses with a name + directory/$DATA description counts as `deleted` and IS streamed — `scan/mod.rs:153-169`.
- Record magic must be `FILE`; header sanity checks (usa_offset ≥ 48, used ≤ allocated, allocated ≤ record) reject garbage — `record.rs:31-61`.
- $Bitmap use: loaded once before the walk (`ClusterBitmap::load(volume).ok()`) — `scan/mod.rs:110`; used ONLY for deleted-extent viability in confidence grading — `scan/mod.rs:271` + `bitmap.rs:85-102` — and separately for volume used-bytes display in the device list — `state.rs:137-145`. It is NOT used to filter or skip records, and NOT used for bad-sector mapping.
- ADS (named $DATA streams): ignored — only unnamed `$DATA` is captured for size/runs/resident — `scan/mod.rs:235`; attribute iteration tracks the name but the scan matches `a.is_unnamed()` only — `attribute.rs:55-59`, `scan/mod.rs:235`.
- Hard links: one node per MFT record; multiple `$FILE_NAME` attributes are collected and the Win32-preferred one is chosen (§7) — `scan/mod.rs:196-211,256`.
- Sparse: detected from the non-resident flags (0x8000) — `attribute.rs:15,155`; sparse runs decode with `lcn: None` — `runlist.rs:108-113`; sparse files grade `Low` — `scan/mod.rs:306-308`; recovery writes zero-filled buffers for sparse runs — `recover/mod.rs:131-137`.
- Compressed (0x0001) and encrypted (0x4000) flags are decoded — `attribute.rs:13-14,153-154` — but no decompression/decryption exists; such files are recovered raw.
- $MFTMirr fallback: records 0..4 re-read from `mftmirr_lcn` when the primary read fails — `mft.rs:168-181`; the MFT bootstrap itself falls back to $MFTMirr when record 0 is torn/unparsable — `mft.rs:101-117`.
- Deleted-record recovery specifics: extraction budget is `real_size` because Windows zeroes `initialized_size` on deleted records (documented with device-e2e evidence) — `recover/mod.rs:78-86`, `scan/mod.rs:33-41`; resident data is re-read from the record at recovery time — `recover/mod.rs:87-111`.
- DTO exposes `deleted` and `resident` and `dataRuns` count as string attributes, and `origin: 'deleted'|'existing'` — `results.rs:51-68`, `results.rs:88`.

---

## 11. DOES NOT EXIST IN PRODUCT (critical for the parity diff)

Behaviors from the 10 topics that are absent at HEAD 30c0943 (real bridge/engine, not mock):

1. Deep / advanced / complete scan: no `deep-walk`, no `carve`, no deep-walk/carve stage transitions, no quick→deep escalation. `Stage::Deep` is dead enum space — `scan/mod.rs:56-60`; contract stages `deep-walk`/`carve` are produced only by the mock — `mock-connector.ts:142-149`.
2. RAW/signature carving, lost-partition search engine, `raw` tree mode content: `get_result_tree` mode `raw` returns an empty page — `results.rs:355-360`; the lost-partition page is static UI with hardcoded volumes (no backend op) — `lost-partition-page.tsx:83,111`.
3. Any SQLite/persistent results store or SQL filter pushdown: results live in memory on the job handle; filters are a linear scan over a cloned Vec — `results.rs:246-280`; no rusqlite dependency anywhere.
4. Engine-level filter pushdown (category/extension/text/date/size): nothing in `crates/diskwizard-core` consumes filters; all filtering is post-scan in the bridge — §6.
5. BitLocker: no detection, no unlock command, no locked-state reporting, no raw-read refusal for encrypted volumes; locked volumes are silently absent from the device list — §9.
6. Confidence grades `excellent` and `unknown`: never produced by the real backend — `results.rs:31-40` (mapping is High→good, Medium→fair, Low→poor, size 0→poor).
7. Confidence/grade filter: not in `ResultsFilter`, not in the filter bar — `contract.ts:279-292`, `filter-bar.tsx:26-70`.
8. Folder-scoped scan: `pathScope` is accepted in the contract/DTO but completely ignored by `run_scan` (always whole volume); the `scan-scope-invalid` error code is never produced by the bridge — `contract.ts:174-179`, `dto.rs:55`, `state.rs:811-932`.
9. Bad-sector map: `bad_sector_map` is always empty; the "unreadable area" badge in the HUD actually shows corrupt+torn record counts — `state.rs:666`, `state.rs:899-901`.
10. Pause during tree-build and cancel during tree-build: neither is interruptible; cancel only takes effect during the MFT walk — `state.rs:904-931`.
11. Recovery pause/resume: only cancel exists — `commands.rs:255-259`.
12. Per-file recovery progress: `current_file`, `current_file_progress`, `eta_seconds`, `failed_count`, `skipped_count`, `verifying` are never populated in recovery progress events — `results.rs:901-925`.
13. `keep_empty_folders` recovery option: parsed in the DTO but ignored by the engine — `dto.rs:249`, `results.rs:641-702` (no reference). `verify_on_write` is likewise ignored as an option — verification is unconditional — `recover/mod.rs:167-181`. `file_repair: true` is a typed refusal — `results.rs:563-566`.
14. Thumbnails: `get_thumbnail` returns honest null; `thumbnail_available` always false — `commands.rs:178-186`, `results.rs:90`.
15. Image/pdf/av/office preview kinds: only `hex` and `text` payloads are ever produced — `results.rs:514-531` vs `contract.ts:334-375`.
16. SMART/health data: `get_health` always returns the typed error `health-unavailable` — `commands.rs:306-317`.
17. Repair write path: `apply_repair`/`undo_repairs` are typed `not-implemented` refusals (engine is read-only on sources); `get_undo_log` always empty — `commands.rs:328-361`.
18. Kernel driver: none (userspace raw access); `get_driver_status` reports installed=false with a note — `commands.rs:371-381`.
19. Native directory picker: `pick_directory` returns None (rfd/tauri conflict) — `commands.rs:443-451`.
20. Device disconnect detection mid-scan: `device_connected` is constant true; the reconnect modal is mock-only — `state.rs:670`, `scan-progress-page.tsx:78`.
21. Extension-record / $ATTRIBUTE_LIST following: parse support exists, following does not (fragmented large-file attributes lost) — `mft.rs:9-13,22-66`.
22. Non-NTFS filesystems (FAT32/exFAT/ext4/btrfs/refs/hfsplus/zfs): no scan support; such partitions fail the boot probe and never appear as volumes — `partitions.rs:174-183`, `state.rs:170-187`.
23. `Lost Files/Cycle` grouping: claimed by a comment, not implemented — `scan/mod.rs:346-348` vs `scan/mod.rs:379-382` (both orphans and cycles land in `Lost Files/<name>`).
24. `TreeNode.special` values (`deleted`, `lost-path`, `raw-found`, `unsaved`) and `ResultOrigin` values `raw`/`lost-path`/`unsaved`: never produced by the bridge (tree nodes hardcode `origin: "existing"`, `special: None`) — `results.rs:424-425,456-457`, `contract.ts:237,268`.
25. Device serials and volume drive letters: serial is always `""` and letter always `None` in the real bridge — `state.rs:303,321`.
26. Node-level streaming to the UI / node batching at the IPC boundary: nodes accumulate in job state only; the UI sees them via re-queried result pages (200/page) — §4.
27. Live `paused`-holding during tree-build or `pausing`/`resuming`/`stopping`/`idle` scan statuses: never set by the bridge — §1.2.
