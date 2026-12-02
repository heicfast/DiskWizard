> HISTORICAL — archived by the wiring-stable-release session (2026-12-02) from `worklog/AUDIT-NAMING.md`.
> Point-in-time naming audit (tree f2df3d5); all 21 findings fixed per CONTRIBUTING.md.
> Content below is the point-in-time record, unmodified; file:line citations pin the tree of that day.

# AUDIT-NAMING — Naming & Consistency Audit (Phase 0, Session 7)

- **Date:** 2026-12-01
- **HEAD:** `f2df3d5` (branch `main`, clean tree)
- **Auditor:** Audit Agent A (naming & consistency), production-hardening session
- **Scope read end-to-end:** `crates/diskwizard-core/src/**` (17 files), `crates/diskwizard-ipc/src/**` (4 files), `crates/diskwizard-testkit/src/**` incl. `bin/dw-e2e.rs` (3 files), `src-tauri/src/**` (3 files), `ui/src-tauri/src/**` (4 files), all `Cargo.toml` (6) + `rust-toolchain.toml`, both `tauri.conf.json`, both `capabilities/default.json`; IPC surface = 37 `#[tauri::command]`s, 33 DTO types in `dto.rs` + 5 shell DTOs, `ScanProgressEvent`/`RecoveryProgressEvent`, `ui/src/connector/contract.ts` (36 ops), `ui/src/connector/tauri/tauri-connector.ts`; TS side = `ui/src/connector/**`, `queries/**`, `stores/**`, `features/**`, `components/ui/**`, `lib/**`, `hooks/**`, `workers/**`, `i18n/**`, `app/**`.
- **Method:** every file in scope read in full; every cross-boundary claim verified with `rg` (set-compare of command names, error-code inventories, rename_all inventory); two serde behaviors **proven with a scratch crate outside the repo** (serde 1.0.229, the exact lockfile version): (a) enum-level `rename_all` renames variants but **not** struct-variant fields, (b) a struct without `rename_all` nested inside a camelCase parent serializes snake_case. No product code was modified (scratch crate lived in `/tmp`).

---

## Convention findings (summary)

| Severity | Count | IDs |
|---|---|---|
| [BLOCKER] breaks/misleads across a boundary | 4 | N-01, N-02*, N-03, N-04 |
| [MAJOR] clear convention violation in product code | 6 | N-05, N-06, N-07, N-08, N-09, N-10 |
| [MINOR] cosmetic / consistency | 11 | N-11…N-21 |
| **Total** | **21** | |

\* N-02 is latent (the array is always empty today) but the wire shape is already wrong vs. the TS contract.

Verified-clean areas (no findings): IPC command names (all 37 snake_case, verb-first; zero invocation mismatches — see §1), Rust constants (all SCREAMING_SNAKE), Rust type/variant PascalCase, module layout conventions, TS interface/hook/component naming, TS test file naming, `dto.rs` rename coverage (30/31 structs + 2/2 enums carry `rename_all = "camelCase"`), `where_` keyword-escape fields (serialize correctly to `where`).

---

## 1. IPC command surface (37 Rust commands ↔ 36 TS ops ↔ adapter)

**Command-name renaming question (resolved):** Tauri 2 does **not** rename command names. The adapter invokes every command by its exact snake_case Rust name (`tauri-connector.ts:145,160,162,166,169–171,173,189,191,197,203–205,209,229,230,232,235,244,253,261,272,281,284,287,290,292,296,299,304,305,307–310`). Set-compare of `#[tauri::command] pub fn` names vs. adapter string literals: **36 of 37 invoked, 0 invoked-but-unregistered, 0 name mismatches.** What Tauri *does* convert is argument keys: the adapter passes camelCase keys (`{ deviceId }`, `{ scanId }`, `{ sourceDeviceId }`) against snake_case Rust params (`device_id`, `scan_id`, `source_device_id`) — per-command verified, all correct.

The 37th command, `onScanProgress`, correctly maps to **two** commands (`subscribe_scan_progress` + `unsubscribe_scan_progress`, `tauri-connector.ts:189–191`) — hence 36 ops → 37 commands. The count is coherent; the doc comments claiming "35-op" are stale (N-12).

| ID | Sev | Location | Current | Deviation | Proposed | Blast radius |
|---|---|---|---|---|---|---|
| N-01 | **BLOCKER** | `crates/diskwizard-ipc/src/dto.rs:250–253` (enum) vs `ui/src/connector/contract.ts:471` vs `ui/src/features/recovery-queue/recovery-page.tsx:483` | `RecoverySelection::Nodes { node_ids }` — enum-level `rename_all = "camelCase"` renames the *tag* (`nodes`) but **not** the variant field | Wire key is `node_ids`; TS sends `{ kind: 'nodes', nodeIds: [...] }`. **Proven:** serde 1.0.229 rejects `{"kind":"nodes","nodeIds":["a"]}` with `missing field node_ids`. Every "recover selected files" call over the real bridge (`start_recovery` arg `selection`, passed through unchanged at `tauri-connector.ts:244–249`) fails to deserialize. Recover-All works (`filter` has no underscore). | Add `#[serde(rename_all = "camelCase")]` on the `Nodes` variant (mirroring the existing attribute on `All` at dto.rs:255), or `rename_all_fields = "camelCase"` on the enum | 1 attribute line in `dto.rs`; **0** TS changes; 5 Rust construction sites (`results.rs:570`, `bridge.rs:416,443` + pattern sites) construct in Rust and are unaffected |
| N-02 | **BLOCKER (latent)** | `crates/diskwizard-ipc/src/dto.rs:58–62` nested in `ScanProgressEvent` (`dto.rs:64–83`) vs `contract.ts:198–201` | `BadSectorRange { start_byte, size_bytes }` — the **only** DTO crossing IPC without `rename_all = "camelCase"` | **Proven:** serializes as `{"badSectorMap":[{"start_byte":…,"size_bytes":…}]}` inside an otherwise camelCase event; TS type says `startByte`/`sizeBytes`. Latent only because `bad_sector_map` is always `Vec::new()` today (`state.rs:618,717`) — the first real bad-sector report breaks the UI silently (`undefined` fields) | Add `#[serde(rename_all = "camelCase")]` to `BadSectorRange` | 1 line in `dto.rs`; 0 TS changes (contract + mock at `mock-connector.ts:475` already camelCase); 0 Rust constructor sites |
| N-03 | **BLOCKER** | `src-tauri/src/lib.rs:19–43` + `crates/diskwizard-ipc/src/lib.rs:24–29,54–65` vs `tauri-connector.ts:85–91` | `AppError::Ipc(String, String)` carries only `(code, message)`; `From<IpcError>` (lib.rs:25–29) **drops `reason_key`**; `Serialize` (lib.rs:31–43) emits only `{kind, code, message}` | Rust sets `reason_key` on `destination-overlap` (`ipc lib.rs:57–61`), `preview-too-large` (`results.rs:488–495`), `preview-missing-data` (`results.rs:502–508`); none survive the shell. TS `wrapError` reads `raw.reasonKey` → always `undefined` on the real bridge. UI translates it for i18n at `home-page.tsx:95–97`, `preview-pane.tsx:221–227`, `lost-partition-page.tsx:165–166`, `recovery-page.tsx:743` — all silently fall back to English text. (In-band `FailureInfo`/`ScanState.failure.reasonKey` *do* serialize camelCase — the omission is only on thrown command errors.) | Carry `Option<String>` reason_key into `AppError::Ipc` and serialize it as `"reasonKey"` | `src-tauri/src/lib.rs` (variant, `From`, `serialize` ≈ 3 edits) + 3 construction sites `commands.rs:312–315,334–337,356–359`; **0** TS changes |
| N-11 | MINOR | `src-tauri/src/commands.rs:176–185`, registered `src-tauri/src/lib.rs:74`; adapter `tauri-connector.ts:226` | `get_thumbnail` command returns honest `None` | Registered but **never invoked** — adapter's `getThumbnail` short-circuits to `null` without calling the engine command. Dead surface (mock's `getThumbnail` also returns null, `mock-connector.ts:815`) | Either delete the command (+ registration) or make `getThumbnail` invoke it so the null answer comes from one place | 2 Rust lines across 2 files; 0 TS changes |
| N-12 | MINOR | `dto.rs:1`, `ipc/src/lib.rs:3`, `src-tauri/src/commands.rs:1`, `docs/ROADMAP.md:39`, `worklog/BUILD-PLAN.md:78`, `worklog.md:99` | "35-op `RecoveryConnector`" | Stale count: the contract declares **36** ops (counted per domain: devices 3, scan 6, results 4, preview 2, sessions 4, recovery 6, health 1, repair 4, system 6) and Rust registers **37** commands (see §1 header) | Update to "36-op" (and optionally "37 commands") | 6 comment/doc lines across 6 files |

## 2. Serde field-casing consistency (mixed-casing structs)

Inventory of every type that crosses a serialization boundary: `dto.rs` — 31 structs + 2 enums; **30 structs + both enums** carry `rename_all = "camelCase"` (34 rename-family attrs incl. `rename_all_fields` on `PreviewPayload` and the per-variant attr on `RecoverySelection::All`); the single exception is `BadSectorRange` (N-02). `src-tauri/src/commands.rs` — 5 wrapper DTOs (`ScanStarted`, `SessionLoaded`, `RecoveryStarted`, `RepairedCount`, `RolledBack`), all camelCase. Core types (`DeviceDescriptor`, `PartitionEntry`, `FileNode`, `ScanSummary`, `DataRun`, `FileTimes`) never cross the Tauri IPC — they cross the **testkit/dw-e2e JSON** and **.rsf session file** boundaries instead:

| ID | Sev | Location | Current | Deviation | Proposed | Blast radius |
|---|---|---|---|---|---|---|
| N-06 | MAJOR | `crates/diskwizard-core/src/partitions.rs:37–51` | `PartitionEntry` with `#[serde(rename = "offsetBytes")]` (l.45) / `#[serde(rename = "sizeBytes")]` (l.47) while `index`, `type_id`, `start_lba`, `size_lba`, `ntfs` stay snake_case | One struct serializes **both** `start_lba` and `offsetBytes` — mixed casing inside a single JSON object. Serialized form escapes via `dw-e2e plan` (`dw-e2e.rs:297`, `"partitions": parts`). TS never consumes it (partition hints are `LostPartitionHint`, contract.ts:120–126, unimplemented Rust-side) | `#[serde(rename_all = "camelCase")]` on the struct; delete the two per-field renames; Rust field names unchanged (`startLba`, `sizeLba`, `typeId` on the wire) | 3 attribute lines in `partitions.rs`; JSON consumers: `phase1.ps1:84` runs `plan` but checks only the exit code — **0** field-level parsers of the partition block |
| N-07 | MAJOR | `crates/diskwizard-testkit/src/bin/dw-e2e.rs:287–298` (camelCase hand-written device keys `sizeBytes`/`sectorSize`/`physicalSectorSize`) vs `VolumeInfo` (75–86), `NodeOut` (88–99), `ScanOut` (101–108), `EntryResult` (355–366), `RecoverResults` (368–379), all snake_case | `dw-e2e` JSON output mixes camelCase (device block + N-06's `offsetBytes`), and snake_case (`mft_byte_offset`, `scan_ms`, `records_per_sec`, `sha256_match`, `throughput_bytes_per_sec`) | Inconsistent casing **within one file's outputs**; e2e evidence JSONs (`scan.json`, `results.json`) are snake_case but the plan's device block is camelCase | Decide one casing for all dw-e2e JSON. Snake_case is the smaller change: rename 3 hand-written keys at `dw-e2e.rs:291–293` to `size_bytes`/`sector_size`/`physical_sector_size` (and fold in N-06 for partitions) | 3 keys in 1 file if snake wins; PowerShell consumers (`phase2.ps1:45,49–50`, `phase3.ps1:38`) already read snake_case fields — **0** breaks; if camelCase wins: 5 structs + 3 `.ps1` field reads |
| N-13 | MINOR | `crates/diskwizard-ipc/src/state.rs:569–576` (`SessionFile`) | `.rsf` persistence mixes camelCase DTOs (`meta`, `params`) with snake_case core `FileNode` fields (`parent_record`, `is_directory`, `initialized`…) | Internal file format only; TS never reads it; but a "one casing per JSON document" rule would flag it | Document the .rsf format as intentionally mixed (Rust-native core types), or wrap `FileNode` in a camelCase DTO before persisting | 0 code changes if documented; if normalized: `save_nodes`/`load_nodes`/`SessionFile` ≈ 4 sites in `state.rs` |
| N-14 | MINOR | `crates/diskwizard-ipc/src/dto.rs:339, 358` (`where_` in `RepairFinding`, `RepairUndoEntry`) | Rust keyword-escape field name | Serializes (via container camelCase) to `where`, matching `contract.ts:539,554` — **correct on the wire** but subtle: a reader can't tell the wire key is `where` without knowing serde's trailing-underscore rule | Keep (correct), add a one-line comment at each site, or rename the Rust field `location` with explicit `#[serde(rename = "where")]` | 2 fields, 2 constructors (`state.rs:1045,1063`), 0 TS changes |

## 3. Error naming & code-string sets

Cross-boundary inventory (each side verified by rg):

- **`diskwizard_core::Error`** (`error.rs:5–25`), one enum, 8 variants: `Io`, `Cancelled`, `Parse`, `Runlist`, `TornRecord`, `DestinationOverlapsSource`, `Session`, `Limit` — PascalCase, convention-conformant.
- **`diskwizard_ipc::IpcError`** (`ipc/src/lib.rs:24–52`): a **struct** `{code: String, message, reason_key}` — codes emitted by product code (15 distinct): `unknown`, `device-gone`, `scan-not-found`, `scan-not-running`, `scan-not-paused`, `session-corrupt`, `session-not-found`, `destination-overlap`, `destination-invalid`, `destination-unwritable`, `preview-unsupported`, `preview-too-large`, `preview-missing-data`, `not-implemented`, `health-unavailable`.
- **`src-tauri AppError`** (`lib.rs:19–23`): enum, single variant `Ipc(String, String)` — code passthrough, **reason_key dropped** (N-03).
- **TS `ConnectorErrorCode`** (`contract.ts:56–80`): 24 codes = the 15 Rust-emitted + 9 mock-only: `device-permission`, `scan-scope-invalid`, `out-of-space`, `preview-damaged`, `preview-encrypted`, `preview-timeout`, `recovery-item-failed`, `repair-consent-required`, `repair-failed` (produced only by `mock-connector.ts`, 8 sites).

| ID | Sev | Location | Current | Deviation | Proposed | Blast radius |
|---|---|---|---|---|---|---|
| N-05 | MAJOR | `crates/diskwizard-ipc/src/lib.rs:54–65` and `state.rs:888–902` | `From<core::Error>` maps everything except `DestinationOverlapsSource` → code `"unknown"`; `scan_failed` hardcodes `FailureInfo { code: "unknown" }` | The engine's 8-variant typed surface collapses to one code at the boundary; `Io`/`Parse`/`TornRecord`/`Limit` failures are indistinguishable to the UI, and the TS union has **no code** for any of them (no `io`, `parse`, `torn-record`, `limit`) | Convention decision + fix: either (a) extend `ConnectorErrorCode` with engine codes (e.g. `engine-io`, `engine-parse`, `engine-limit`) and map each variant, or (b) keep `unknown` but always attach a `reasonKey`. (a) recommended — the union is already a superset pattern | `ipc/src/lib.rs:62` (1 match arm → 8), `state.rs:893` (1); TS: `contract.ts` union (+≤4 lines), `tauri-connector.ts:46–71` `ERROR_CODES` list (+≤4); mock optional; UI error handling switches on `code` at `preview-pane.tsx`, `home-page.tsx` etc. (≤4 new cases) |
| N-10 | MAJOR | `crates/diskwizard-ipc/src/lib.rs:24–52` (type); ~35 constructor sites (`state.rs` ×14, `results.rs` ×18, `lib.rs` ×3) | `IpcError` is a struct with `code: String` — codes are unchecked strings | Deviates from the stated convention "`<Domain>Error` variants in **one enum per domain**" (core `Error` conforms; `IpcError` doesn't). A typo'd code compiles and ships; nothing on the Rust side enforces the 15-string vocabulary | Model `IpcError` as an enum (`IpcError::DeviceGone`, `ScanNotFound(String)`…) with `fn code(&self) -> &'static str`, or keep the struct and introduce a `pub mod codes` of `&'static str` consts used at every site | Full fix: ~35 constructor sites across 3 files (mechanical); minimal fix: named consts at 35 sites. **0** TS changes either way (wire strings unchanged) |

## 4. Product identity & Tauri config keys

| ID | Sev | Location | Current | Deviation | Proposed | Blast radius |
|---|---|---|---|---|---|---|
| N-04 | **BLOCKER** (identity — decision explicitly deferred per audit charter) | Three names, two identifiers, one third-party trademark: (1) **"DiskWizard"** — `src-tauri/tauri.conf.json:3–4` (`productName`, `identifier: com.heicfast.diskwizard`), `commands.rs:385` `AppInfo.name`; (2) **"Recovery Wizard"** — `ui/src-tauri/tauri.conf.json:3–4` (`identifier: com.heicfast.recoverywizard`), `ui/package.json:2` (`recovery-wizard-ui`), `ui/src-tauri/Cargo.toml` (`recovery-wizard-ui` / `recovery_wizard_ui_lib`), `mock-connector.ts:1473`; (3) **"EaseUS Data Recovery Wizard Free"** — user-facing strings `ui/src/i18n/en.ts:5,23`, `zh-CN.ts:7,25`, comments `shell.tsx:157`, `activation-dialog.tsx:14`, and the path string `repair-page.tsx:79` (`EaseUSRepair`) | The shipped app names itself differently at every layer, and the UI-visible name is a third party's trademarked product name | Documented as an identity inconsistency; **no decision made here** (audit charter). Fix will need: one name, one identifier, one `productName`, aligned i18n strings, aligned package names | Identity sites counted: 2 tauri.conf.json + 4 i18n string sites + 1 mock string + 3 package/lib names + 1 title comment ≈ **11–13 sites** across 7 files |
| N-08 | MAJOR | Two parallel Tauri shells: root `src-tauri` (37 commands, real engine) vs `ui/src-tauri` (mock-era: `reveal_in_explorer`, `path_exists`, `app_environment` — `system.rs:15,45,51`, registered `ui/src-tauri/src/lib.rs:18–20`; **0 references anywhere in `ui/src`**) | Config drift between the shells: root `devUrl: http://localhost:5173` (`src-tauri/tauri.conf.json:7`) vs Vite's fixed default port **1420** (`ui/vite.config.ts:23`) which `ui/src-tauri` uses (`devUrl 1420`) — running the product shell's `tauri dev` starts Vite on 1420 and loads 5173. Root shell: no plugins, native decorations, `core:default` only. ui/src-tauri shell: `decorations:false` (custom title bar), dialog+opener plugins, 8 window permissions (`capabilities/default.json`) — the UI's custom window chrome depends on permissions the product shell doesn't grant | Two divergent "main window" definitions; the product shell is misconfigured to serve the UI (window chrome + devUrl), while the mock-era shell is dead code | Decision: retire `ui/src-tauri/**` and port its needed bits (window config, capabilities, dialog plugin) into root `src-tauri`; fix `devUrl` to 1420 (or set `PORT=5173` in `beforeDevCommand`) | Retirement: 6 `.rs`/config files + `ui/package.json` scripts `tauri`/`icons` + `ui/e2e` shell expectations; realignment: root `tauri.conf.json` (devUrl, window block) + root `capabilities/default.json` (+7 permissions) + root `lib.rs` (+2 plugins) — ≈ **5 files** |
| N-15 | MINOR | `ui/src-tauri/src/commands/system.rs:5–11` | `AppEnvironment { webview_version }` — no `rename_all` | Same missing-camelCase class as N-02, inside the dead shell (N-08); also `path_exists`/`app_environment` are noun-first, violating the verb-first command rule (`reveal_in_explorer` conforms) | Fold into N-08's decision; if the shell survives, add `rename_all` and rename to `check_path_exists`/`get_app_environment` | 1 attribute line + 2 fn names + 3 registration sites; 0 TS callers exist today |

Config-key checks that came back **clean**: both configs share the schema, `frontendDist` resolves to the same `ui/dist`, `bundle.targets: ["nsis"]` on both, icons consistent per shell; `rust-toolchain.toml` comment documents its verification.

## 5. Rust workspace naming (crates, types, traits, functions, constants, modules, files)

**Crates:** `diskwizard-core`, `diskwizard-ipc`, `diskwizard-testkit` ✓; app package `diskwizard-app` (lib `diskwizard_lib` — underscore lib name is idiomatic) ✓; fuzz `diskwizard-core-fuzz` ✓; **offender:** `recovery-wizard-ui` / `recovery_wizard_ui_lib` (N-04). **Modules:** multi-file modules use `<dir>/mod.rs` (`classify/`, `scan/`, `session/`, `recover/`, `device/`, `ntfs/`), single-file modules use `<name>.rs` (`error.rs`, `partitions.rs`); ipc is flat (`dto.rs`, `state.rs`, `results.rs`) — consistent per level. **Constants:** all SCREAMING_SNAKE (`MBR_SIGNATURE`, `GPT_BASIC_DATA`, `ROOT_RECORD`, `ATTR_*`, `MAX_RUNS`, `PROGRESS_INTERVAL_RECORDS`, `PREVIEW_MAX_BYTES`, `REPORT_ITEM_CAP`); function-local `const CS/RS` in `testkit/src/lib.rs:256–257` are acceptable but noted. **Types:** PascalCase throughout, enum variants PascalCase (`Confidence::High`, `Stage::Quick`, `PartitionStyle::Mbr`). **Commands:** all 37 verb-first snake_case — zero violations.

| ID | Sev | Location | Current | Deviation | Proposed | Blast radius |
|---|---|---|---|---|---|---|
| N-09 | MAJOR | trait `Device` at `crates/diskwizard-core/src/device/mod.rs:28–36` vs struct `Device` at `crates/diskwizard-ipc/src/dto.rs:35–47` | Core capability trait named `Device` (bare noun — not adverb/-er per the trait rule) **collides** with the IPC DTO struct `Device`; both are in scope in `src-tauri/src/commands.rs` where `use diskwizard_ipc::dto::*` makes the struct win silently | Same name, different kinds, across crates that are imported together — misleading at every boundary site | Rename the core trait to a capability noun with the -er/-or shape: `BlockReader` (or `SectorReader`). The trait is `size/sector_size/physical_sector_size/read_at/descriptor` — a reader | ~**34 references in 6 files** (`state.rs` 10, `device/mod.rs` 6, `dw-e2e.rs` 6, `partitions.rs` 5, `mft.rs` 4, `ntfs/mod.rs` 3); `dto::Device` (4 refs, 2 files) unchanged; sink traits `ScanProgressSink`/`RecoveryProgressSink` are acceptable domain capability nouns — codify rather than rename |
| N-16 | MINOR | `classify/mod.rs:5` `fn category`; `ntfs/mod.rs:35,39,43` `record_number`/`sequence_of`/`make_reference`; `partitions.rs:166` `with_ntfs_probes`; `state.rs:101–112` `friendly`/`kind_of`; `results.rs:50` `node_dto` | Non-verb-first public functions | Not uniform: `category` (noun), `record_number` (converter), `with_ntfs_probes` (prepositional). Most are conventional Rust converters; **`ntfs::sequence_of` has zero callers (dead public API)** | Codify "verb-first, except pure converters (`noun_to_noun`) and getters"; delete dead `sequence_of` (or mark `#[allow(dead_code)]` with a roadmap note) | `category` 1 caller (`scan/mod.rs:290`); `with_ntfs_probes` 4 callers (`state.rs` ×2, `dw-e2e.rs` ×2, + tests); `sequence_of` deletion = 1 fn, 0 callers |

## 6. TS side — de-facto convention (established first) and deviations

**De-facto conventions observed (consistent across 100+ files):** files kebab-case (`mock-connector.ts`, `scan-progress-page.tsx`, `filter-store.ts`, `use-physical-devices.ts`); interfaces/types/classes PascalCase (`RecoveryConnector`, `ScanProgressEvent`, `MockConnector`, `NodeSpace`); components PascalCase named-function exports (`HomePage`, `WizardShell`, `ResultsExplorer`); functions camelCase verb-first or `nounOf`/`nounFor` accessors (`listDevices`, `formatBytes`, `scanPhaseOf`, `deviceFor`, `fixturesFor`); hooks `useX`; module-level constant data SCREAMING_SNAKE (`ERROR_CODES`, `DEFAULT_RECOVERY_OPTIONS`, `IMAGE_EXTS`, `CATEGORY_BY_EXT`, `EXT_WEIGHTS`, `NAME_STEMS`, `DIR_NAMES`, `NULL_SNAPSHOT`, `STORAGE_KEY`); i18n keys nested dot-camelCase. Judged against these:

| ID | Sev | Location | Current | Deviation | Proposed | Blast radius |
|---|---|---|---|---|---|---|
| N-17 | MINOR | `ui/src/i18n/zh-CN.ts` | Locale-tag-mirroring filename (mixed case) | Only non-kebab source file | Either codify "locale-tag files mirror the BCP-47 tag" as the sanctioned exception, or rename to `zh-cn.ts` (export `zhCN` already camelCase) | 1 file + 1 import (`i18n/index.ts:4`) |
| N-18 | MINOR | `ui/src/workers/hex.worker.ts` vs sibling `hex-worker-client.ts` | Dot-separated worker filename next to a kebab sibling | Inconsistent within one directory; `.worker.ts` is a common Vite worker idiom though | Codify `.worker.ts` as the worker-file suffix (recommended; Vite-visible) or rename to `hex-worker.ts` | 1 file + 1 Worker URL reference (`hex-worker-client.ts:14`) |
| N-19 | MINOR | root `AGENTS.md:10–11,15,18,23,43` | References `src/lib/ipc.ts`, `src/mock/`, `src-tauri/src/commands/*`, `src/components/Icon.tsx`, `window.__dwMock` | Doc names files from the pre-restructure tree that no longer exist (real paths are `ui/src/connector/**`, root `src-tauri/src/commands.rs`); misleads agents to the wrong seams | Rewrite path references to the current tree | 1 doc file, ~6 statements |

Everything else on the TS side checked clean: `queries/**` (all `use*` exports), `stores/**` (`use*Store`, PascalCase state types, SCREAMING preset consts), `features/**` and `components/ui/**` (kebab files, PascalCase components), `connector/tauri/**` + `connector/mock/**` (kebab files, camelCase fns, SCREAMING consts), the eslint boundary rules (`ui/rules/no-raw-invoke.yml` — correctly permits `invoke()` only under `src/connector/**`; `tauri-connector.ts` is the sole raw-invoke site, conforming).

## 7. IPC events

No named Tauri events exist anywhere in product code (rg for `emit(`/`listen(` over the repo: only reference docs). Progress streams are `tauri::ipc::Channel<T>` adapted into the sink traits (`commands.rs:26–40`) — the two "event" types `ScanProgressEvent`/`RecoveryProgressEvent` are PascalCase DTOs with camelCase fields, both conforming. The "events: snake_case past/present participle" rule has **no current applicability**; it should be recorded for any future named events (e.g. `scan_progress_updated`).

---

## Proposed single convention (for CONTRIBUTING.md to codify)

One line per category, matching the session's stated convention:

1. **Crates:** `diskwizard-*` prefix for every workspace member (incl. any future UI shell crate; the current `recovery-wizard-ui` is a legacy deviation — pending the identity decision).
2. **Rust types/traits/enums/structs:** PascalCase; enum variants PascalCase; traits named for the capability they grant, preferring `-er`/`-or` nouns (`BlockReader`), with established domain capability nouns (`Sink`) allowed.
3. **Rust functions/methods:** snake_case, verb-first; pure converters may be `noun_to_noun`; getters `get_*`; private helper nouns allowed.
4. **Rust constants:** SCREAMING_SNAKE_CASE (function-local constants exempt).
5. **Errors:** one enum per domain named `<Domain>Error` with typed variants; engine/bridge error codes map deterministically to distinct string codes at the boundary — never collapse a typed variant to `unknown`.
6. **IPC commands:** snake_case, verb-first, named identically on both sides of the wire (Rust fn name = `invoke('…')` string; Tauri 2 does not rename commands — only camelCase→snake_case argument keys).
7. **IPC events:** snake_case, past/present participle when event-like (currently none; Channels carry progress DTOs).
8. **IPC DTO serde:** every type that crosses the Tauri boundary carries `#[serde(rename_all = "camelCase")]` — including nested structs and enum variant fields (`rename_all_fields` / per-variant attribute); the TS contract (`contract.ts`) is the camelCase source of truth; no exceptions.
9. **Error code strings:** kebab-case, drawn from the `ConnectorErrorCode` union; the union is the shared vocabulary; Rust may emit a subset, may not invent codes outside it.
10. **Tauri config keys:** one schema, one product identity, one shell; `devUrl`/ports must match the Vite config; one capability set.
11. **File names:** Rust snake_case modules (`<mod>.rs` / `<dir>/mod.rs`); TS kebab-case, with two sanctioned exceptions: `.worker.ts` worker suffix and BCP-47 locale-tag i18n files (`zh-CN.ts`).
12. **TS:** interfaces/types/classes/components PascalCase; functions camelCase verb-first (accessors `nounOf`/`nounFor` allowed); hooks `use*`; module-level constant data SCREAMING_SNAKE_CASE; `invoke()` appears only under `src/connector/**` (already lint-enforced).
13. **Stale-name hygiene:** doc comments and prompts that cite counts/paths (`"35-op"`, `src/mock/`) are updated in the same commit that changes them.

## Fix list in priority order

1. **N-01** `RecoverySelection::Nodes` wire-key fix — 1 attribute line in `dto.rs:252`; 0 TS changes; 5 Rust sites unaffected; add one wire-shape regression test in `bridge.rs`.
2. **N-02** `BadSectorRange` `rename_all = "camelCase"` — 1 line in `dto.rs:58`; 0 other sites.
3. **N-03** `AppError` carry + serialize `reasonKey` — 2 files (`src-tauri/src/lib.rs` ×3 edits, `commands.rs` ×3 sites); 0 TS changes.
4. **N-05** engine-error code mapping (decision + map) — 2 Rust sites + 2 TS lists (+≤4 union codes); ≤4 UI switch cases.
5. **N-04** product identity decision (name/identifier/trademark string) — decision deferred; ≈11–13 sites across 7 files when made.
6. **N-06** `PartitionEntry` uniform camelCase serde — 3 attribute lines in `partitions.rs:37–51`; 0 field parsers depend on the plan JSON partition block.
7. **N-08** retire/align the twin `ui/src-tauri` shell + `devUrl` port fix — ≈5 files to realign root shell, or 6 files retired.
8. **N-09** rename core trait `Device` → `BlockReader` — ~34 refs in 6 files (mechanical).
9. **N-10** `IpcError` enum-ification (or named code consts) — ~35 constructor sites across 3 ipc files; 0 wire changes.
10. **N-12** fix "35-op" → "36-op (37 commands)" — 6 doc/comment lines.
11. **N-11** delete or wire `get_thumbnail` — 2 Rust lines.
12. **N-07** dw-e2e JSON casing decision (drop 3 hand camelCase keys) — 1 file, 3 keys; `phase2.ps1`/`phase3.ps1` unaffected.
13. **N-16** delete dead `ntfs::sequence_of` — 1 fn, 0 callers; codify converter-noun allowance.
14. **N-17** codify `zh-CN.ts` locale-tag exception (or rename — 1 file + 1 import).
15. **N-18** codify `.worker.ts` suffix (or rename — 1 file + 1 Worker URL ref).
16. **N-14** comment the two `where_` fields — 2 lines.
17. **N-13** document `.rsf` mixed-casing as intentional — 1 doc note.
18. **N-19** refresh `AGENTS.md` path/name references — 1 doc file.
19. **N-15** fold `AppEnvironment` casing + command verb fixes into the N-08 shell decision.

---

No product code was changed during this audit.
