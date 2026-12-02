# DiskWizard — Scope

What the product does and does not do TODAY (2026-12-02). Every claim cites
code read for this document; the underlying inventories are
`worklog/PRODUCT-STATE.md` (per-surface completeness) and
`docs/ROADMAP.md` (deferral rationale and exact scopes). Architecture and
layering: `ARCHITECTURE.md`. The short version: the quick-scan → results →
recover slice is real, engine-backed, and validated end-to-end; everything
beyond it either returns an honest empty/unsupported state or refuses with
a typed `not-implemented` error.

## In scope & working

| Capability | What it really does | Evidence |
| --- | --- | --- |
| NTFS quick scan (MFT walk) | Walks every MFT record (extent-addressed reads, $MFTMirr fallback), streams file nodes, monotonic progress every 128 records, orphan/cycle-safe path rebuild, deleted detection + confidence via $Bitmap/ClaimMap, corrupt/torn/unused accounting in `ScanSummary`. | `crates/diskwizard-core/src/scan/mod.rs:133` (`quick_scan`), progress cadence `mod.rs:26` |
| Scan control (pause/resume/cancel) | Cooperative `ScanControl` atomics: pause holds the walk in 25 ms polls, cancellation always wins over pause; cancel re-checked before tree build; cancelled scans keep partial results + auto-save. | `crates/diskwizard-core/src/scan/mod.rs:111-123,152-159`; `crates/diskwizard-ipc/src/state.rs:391-427` |
| Deleted-file recovery, SHA-256-verified | Extent reader for fragmented/resident/sparse/LZNT1-compressed data; collision-free naming + atomic rename; post-write re-read and hash comparison set `verified`. Job-level collision policy (skip/overwrite/rename) against real destination state. | `crates/diskwizard-core/src/recover/mod.rs:210-252` (verify at `:231-245`); collision policy `crates/diskwizard-ipc/src/results.rs:734-753` |
| Recycle-bin flow | $I stream parse (v1/v2), $I/$R twin pairing, original-name restore onto the $R twin, consumed-$I drop from results. | `crates/diskwizard-core/src/scan/recycle.rs:241` (`apply_recycle_flow`) |
| Partition layer | MBR + EBR extended chains (capped) + GPT (header CRC, backup-GPT detection); NTFS boot probe is the authoritative detector; partitions become volumes via `OffsetDevice`. | `crates/diskwizard-core/src/partitions.rs:75` (`parse_partitions`), probe `:448-457` |
| SMART (Windows, hybrid) | IOCTL (NVMe health log + ATA attribute table) + WMI reliability counters, merged with per-field provenance; deliberately no synthesized health score. | dispatch `crates/diskwizard-core/src/smart/query.rs:314`; providers `crates/diskwizard-ipc/src/health.rs:14-105` |
| Repair dry-run verdicts | Read-only volume checks (strict DBR, MFT assessment, bitmap/root-dir) reported as findings; `canApply` is always `false`. | `crates/diskwizard-ipc/src/state.rs:1143` (`dry_run_repair`, `can_apply:false` at `:1170` etc.) |
| Sessions (`.rsf`) | JSON v1 session files in `app_data_dir/sessions`, auto-saved on every scan finish, restorable as a completed result set. No database anywhere. | save `crates/diskwizard-ipc/src/state.rs:450-484`; auto-save `:1010-1012`; load `:486-551` |
| Hex/text preview | Reads real volume data, bounded: files > 256 KiB refused typed, hex capped at 64 KiB, text for 15 plain-text extensions (truncated at 64 KiB). | `crates/diskwizard-ipc/src/results.rs:506` (`request_preview`), `PREVIEW_MAX_BYTES` `:16` |
| Result queries/trees | Server-side filter (search/categories/size/date, junk suppression), priority-tiered sort, paginated results, path/type trees, node detail. | `crates/diskwizard-ipc/src/results.rs:132` (`filter_matches`), `:280` (`query_results`) |
| Device enumeration + elevation honesty | Windows `\\.\PhysicalDrive0..31` probe with access-denied classification → typed `device-permission` error when every probe is denied (never a silent empty list). | `crates/diskwizard-ipc/src/state.rs:66-120` |
| Destination validation | Real create-dir + probe-write + free-space checks before a recovery starts; overlap with the source device refused typed. | `src-tauri/src/commands.rs:472-518`; `crates/diskwizard-ipc/src/results.rs:664-673` |
| Windows system surface | Free space (`GetDiskFreeSpaceExW`), logical-drive mount points, open-in-explorer — real on Windows, honest `None`/empty/typed error elsewhere. | `crates/diskwizard-ipc/src/state.rs:1019-1134` |
| The wired app | 39-command Tauri 2 shell over the bridge, Channel-based progress streaming, React 19 UI; the real connector adapter is complete and CI ships it (`VITE_CONNECTOR=tauri`). | `src-tauri/src/lib.rs:59-99`; `ui/src/connector/tauri/tauri-connector.ts:1-10` |

## Verification status (what backs the "working" column)

- 153 unit tests inside `crates/diskwizard-core/src/` (counted), plus
  integration suites `core/tests/seeded_image.rs` (recovered bytes verified
  against SHA-256 ground truth), `core/tests/fragmented_mft.rs`, and
  `ipc/tests/bridge.rs` (the full connector contract through the real
  `AppState` against a seeded image).
- UI: 22 vitest files, ~141 cases (mock connector — the real adapter
  honestly throws outside the Tauri runtime), 2 Playwright e2e specs
  (golden path + responsive invariants).
- CI (`.github/workflows/`, 10 workflows): `ci.yml` fmt/clippy/test/deny on
  Linux + Windows; `e2e.yml` full workspace + UI built with the real
  connector; `device-e2e.yml` real-VHD device validation on
  `windows-latest`; `smart-e2e.yml` real-hardware SMART; `fuzz.yml` and the
  four `bench-*` workflows cover the parsers and the benchmark matrix.
- Bench regression gate is still a bootstrap placeholder
  (`tests/bench/baseline.json`) — recorded, not claimed.

## Out of scope / deferred

Each row is what the surface does TODAY (honestly) and where the precise
scope of the deferral lives.

| Surface | Today's honest behavior | Deferred scope |
| --- | --- | --- |
| Deep scan / carving | No deep pass exists. The signature layer (raw_signs registry, magic dispatch, 8 validators) is built but no scan stage consumes it. | `docs/ROADMAP.md` "Next" item 1 (evidence-pinned deep-pass scope) + "Carving" deferral |
| Raw tree mode | `get_result_tree` with mode other than path/type → empty `TreePage`, never fabricated entries (`crates/diskwizard-ipc/src/results.rs:388-394`). | Filled by deep scan (ROADMAP item 1) |
| Thumbnails | `get_thumbnail` always `None` — "no thumbnail renderer in the engine yet" (`src-tauri/src/commands.rs:181-189`). | `docs/ROADMAP.md` "preview/thumbnails" deferral |
| Image/PDF/AV/Office previews | `PreviewPayload` is `Hex \| Text` only (`crates/diskwizard-ipc/src/dto.rs:209-227`). | ROADMAP "preview/thumbnails" deferral |
| Repair apply/undo write path | `apply_repair`/`undo_repairs` → typed `not-implemented` ("the engine is read-only on sources"); undo log always empty (`src-tauri/src/commands.rs:404-438`). | ROADMAP "Repair ops" deferral (algorithm studied, cited) |
| Native folder picker | `pick_directory` → `None`; rfd conflicts with tauri 2.13 webkit2gtk on Linux (`src-tauri/src/commands.rs:520-528`). | ROADMAP "Next" item 3 |
| Non-NTFS filesystems | None. NTFS-only by design; FAT/exFAT/ext* etc. are enumerated as partitions but not scannable volumes. | ROADMAP "Other filesystems" deferral |
| Licensing/activation | Activation dialog is UI-only; no backend command exists. `docs/LICENSING-ARCHITECTURE.md` self-declares its content mocked. | Posture decision + wiring (ROADMAP "licensing" deferral) |
| Per-byte recovery progress | Progress is per-item: `currentFile`/`currentFileProgress`/`verifying`/`etaSeconds` are `None`/0 placeholders in every event (`crates/diskwizard-ipc/src/results.rs:894-913`). | Engine budget accounting (ROADMAP wiring) |
| Bad-sector map | Fixed empty `Vec` in every scan progress event; no bad-sector detection. | Deep-scan/reader work (ROADMAP item 4 adjacent) |
| Kernel driver | None — userspace raw-volume access; `get_driver_status` reports `installed:false` (`src-tauri/src/commands.rs:448-458`). | Not planned as a dependency (ADR 0002) |

## Scope discipline

The rules this repo holds itself to (from `docs/ROADMAP.md:7-9` and
`AGENTS.md` "Non-negotiables"):

- **Honest typed refusals instead of fake surfaces.** What the engine cannot
  truthfully back returns `not-implemented` / typed errors, empty lists, or
  honest nulls — never simulated data. There are zero `TODO`/`FIXME`/stub
  markers in shipped source (grep-verified, `worklog/PRODUCT-STATE.md` §9).
- **Every deferral is precise-scoped.** ROADMAP items carry their exact
  scope so a future session can pick one up without re-discovery; this file
  points at those items rather than restating them.
- **Error codes come from one place.** Machine codes are the TS
  `ConnectorErrorCode` union (`ui/src/connector/contract.ts:56-86`); Rust
  emits a subset and never invents codes outside it (CONTRIBUTING.md rule 6).
- **NTFS-first discipline.** NTFS done well beats six filesystems done
  badly (`docs/ROADMAP.md:9`) — non-NTFS support is a deliberate deferral,
  not a gap.
