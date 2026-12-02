> HISTORICAL — archived by the wiring-stable-release session (2026-12-02) from `worklog/BUILD-PLAN.md`.
> Engine-foundation gate plan (commit 3d74769) — EXECUTED. The living build doc is BUILD.md; the CI default-members split it documented survives in Cargo.toml comments.
> Content below is the point-in-time record, unmodified; file:line citations pin the tree of that day.

# DiskWizard — BUILD-PLAN (Phase-0 gate document)

Consolidates agents A–F (worklog/UI-SURFACE.md, REF-NTFS-DEEP.md, REF-FORENSIC.md,
REF-UX-STREAMING.md, RUST-CRATES.md, PLATFORM-DOCS.md). Written after all six sheets
existed and were pushed (commit d054894). This is the gate: no product code is written
before this plan is committed and pushed. Every decision below cites its source sheet.

## 0. Ground truth corrections (from this session, 2026-11-30)

- Rust current stable is **1.100.1 (2026-11-25)**, not 1.99.1 as the kickoff assumed
  (observed via rustup in-session; the kickoff itself mandates "verify at scaffold,
  pin exact"). `rust-toolchain.toml` pins `1.100.1`.
- `heicfast/DiskWizard` **already exists** with a prior UI effort ("Milestones 1–4",
  mock core at repo root: `src/`, `src-tauri/src/commands/*.rs` mocks). We adopt that
  history (never force-push) and supersede its root UI (see §2).
- Windows 7: current stable Rust cannot target it (tier-1 floor raised to Win10 in
  Rust 1.78; `x86_64-win7-windows-msvc` is tier-3 without prebuilt std — PLATFORM-DOCS §5,
  blog.rust-lang.org/2024/05/02/Rust-1.78.0/). Documented as CI-limited; not claimed.
- Sandbox is Linux, non-root, no FUSE: NTFS seeding on Linux = deterministic synthetic
  images from `diskwizard-testkit` (structures written per documented layouts);
  real-filesystem deletions happen on the Windows runner (§6, T17 scope).

## 1. What is being built (scope fence)

Pure-Rust, dependency-light NTFS recovery engine (`crates/diskwizard-core`) behind the
existing Tauri 2 + React 19 UI (`ui/`, merged from recovery-wizard-ui-new v0.3.4).
NTFS only. No other filesystem, no carving, no SMART/imaging/VSS/LDM this phase
(docs/ROADMAP.md tracks each deferral with precise scope).

## 2. Repository restructure (T4)

The repo already contains a full UI effort at root with a **mock core**. The merge
target UI is recovery-wizard-ui-new (newer, contract-driven). Plan:

1. Relocate the entire recovery-wizard-ui-new tree into `ui/` (git mv, one prep
   commit in its local clone; **full history preserved** — every commit stays
   reachable; no force-push anywhere).
2. Merge that branch into DiskWizard `main` with `--allow-unrelated-histories`.
   No path collisions (everything lands under `ui/`, including its own `src-tauri`,
   `.github`, `docs`, `worklog`).
3. Delete the superseded root demo UI + its mock shell: root `src/`, `index.html`,
   `package.json`, `package-lock.json`, `public/`, `scripts/`, `packaging/`,
   `src-tauri/` (mock commands — UI-SURFACE §"existing root UI"), and the three
   root CI workflows that target the old layout (`ci.yml`, `msix-build.yml`,
   `ui-screenshots.yml`). Root `src-tauri/icons/` is salvaged for the new shell.
   `roadmap.md` → `docs/ROADMAP.md` (rewritten in T19). Root `AGENTS.md` is kept
   untouched (repo instructions).
4. New truth-first root: `README.md`, `rust-toolchain.toml`, workspace `Cargo.toml`,
   `crates/diskwizard-core`, `crates/diskwizard-testkit`, `src-tauri/` (real Tauri 2
   shell wired to `ui/` via `frontendDist: ../ui/dist`).

Why supersede rather than keep both UIs: the kickoff structure has exactly one `ui/`;
recovery-wizard-ui-new is the successor (v0.3.4, connector-contract designed for a
real backend, arch-lint forbids raw invoke()); the root UI has no path to wire a
real backend without duplicating the connector work. History is preserved; nothing
is lost, and "no mock remains in the product" becomes achievable.

## 3. Crate choices (from RUST-CRATES.md, all verified via crates.io API 2026-11-30)

| Crate | Pin | Why | Sheet ref |
| --- | --- | --- | --- |
| thiserror | 2.0.21 | typed error enum | E |
| serde / serde_json | 1.0.229 / 1.0.154 | IPC + manifest types | E |
| sha2 + hex | 0.11.3 + 0.4.3 | recovery verification (SHA-256) | E |
| rusqlite (bundled) | 0.43.0 | session store; WAL via pragma | E |
| tracing | 0.1.44 | structured engine logs | E |
| uuid | 1.29.3 | session ids | E |
| windows | 0.62.2 | raw device layer; features `Win32_Storage_FileSystem`, `Win32_System_IO`, `Win32_System_Ioctl` (note: `Win32_Storage_Ioctl` no longer exists) | E |
| tauri / tauri-build / tauri-plugin-dialog | 2.13.0 / 2.8.0 / 2.8.4 | app shell; `tauri::ipc::Channel` confirmed for streaming | E, F |
| bincode | REJECTED | 3.0.0 is an unmaintained tombstone | E |

All five surveyed NTFS crates (ntfs-ng, ntfs-core, ntfs-reader, atlas-ntfs, exhume_ntfs)
are young or GPL-encumbered → **reference-only, parser re-implemented from documented
layouts** with per-module citations (see §5).

## 4. IPC contract (from UI-SURFACE.md — the UI is the contract)

The UI's `RecoveryConnector` (`ui/src/connector/contract.ts:631`, 35 ops + 4 mock-only)
is implemented as typed Tauri 2 commands. Mapping:

| Contract area | Engine backing this session | Notes |
| --- | --- | --- |
| devices: listDevices, getDeviceInfo, refreshDevices | device layer (Windows raw enumeration; images on Linux) | real enumeration |
| scan: startScan/pause/resume/cancel/getScanState + onScanProgress (subscribe) | quick scan (MFT walk) + deep scan (record-stride raw scan) | Channels for progress |
| results: getResultTree, queryResults, getNodeDetail, countResults | in-memory tree + SQLite session store | paged, server-side filters |
| sessions: saveSession, listSessions, loadSession, getSessionMeta | session store (rusqlite, WAL) | checkpoints, resume |
| recovery: startRecovery/cancel/getState/getItems + onRecoveryProgress, getRecoveryReport | extent reader + writer + SHA-256 verify | destination validation |
| system: getAppInfo, validateDestination, listMountPoints, pickDirectory/openPath | app state + destination guard, dialog plugin | real |
| health: getHealth | derived from scan evidence ($Bitmap overwrite ratio per file) — real numbers only | honest, no mock |
| preview: requestPreview, getThumbnail | bounded reads (first N KB) of recoverable file data through the engine — real bytes only | thumbnails deferred if budget ends (typed NotImplemented, never fake) |
| repair: dryRunRepair, applyRepair, getUndoLog, undoRepairs | **deferred** — returns typed NotAvailable; the $MFT run-reconstruction algorithm (REF-NTFS-DEEP, repairer.rs:179-290) is documented and cited for the next phase | no mock |

Mock-only ops (4, listed in UI-SURFACE) are not implemented by the backend at all.
Old root-UI concerns (licensing gates, BitLocker unlock, UAC) have no connector home
in v0.3.4 (UI-SURFACE "surprises") → tracked in docs/ROADMAP.md, not silently dropped.

## 5. Engine module boundaries (crates/diskwizard-core)

```
device/  trait Device (size, sector sizes, read_at aligned) · ImageDevice (any OS)
         · RawDevice + overlapped sliding window (cfg(windows), Windows-CI-verified)
ntfs/    boot.rs (BPB, signed cluster/record encodings)
         record.rs (FILE header, USA fixup — reject torn, never swallow)
         attribute.rs (resident/non-resident headers, $ATTRIBUTE_LIST following)
         runlist.rs (signed LCN deltas, sparse, bounds — REF-NTFS-DEEP data_runs fix list)
         mft.rs (extent-addressed record reads, no cross-extent stitching; $MFTMirr fallback)
         filename.rs ($FILE_NAME, parent refs, namespaces, timestamps)
         bitmap.rs ($Bitmap cluster state)
scan/    quick.rs (MFT walk), deep.rs (record-stride raw scan), tree.rs (parent-chain
         reconstruction, orphan/cycle-safe), progress (monotonic, weighted), cancellation
recover/ extent reader (fragmented + resident), writer (collision naming, atomic,
         SHA-256 verify, dest≠source), never writes to source
session/ rusqlite WAL store: nodes, scan_state (checkpoints), session metadata
classify/ extension + magic-byte category (no carving)
```

Algorithms re-implemented from documented layouts (PLATFORM-DOCS offsets) and reference
implementations with citations: USA fixup + bounds discipline (TSK `ntfs_dinode_load`,
ntfs.c:144-468), fixup-as-corruption-test (TSK `#if 0`-ed magic check), stride scan
with fixup+header validation (ntfs-recover scanner.rs:314-358 + mft-rescue fixup-required
filter), delta-grouping $MFT reconstruction (REF-NTFS-DEEP), orphan/cycle tree
(`__ORPHANED__`/`__orphans__` handling), streaming cadence (200 ms throttle / 2000-row
or 80 ms batches — REF-UX-STREAMING). Fixes we apply over the references: never swallow
FixupMismatch (ntfs-recover mft_record.rs:104-109 bug), validate parent sequence
numbers, sort extension records by start_vcn, use initialized_size as extraction budget.

## 6. Validation plan (gates 2–9)

1. Unit tests per parser module against synthetic records (built in-test bytes).
2. `diskwizard-testkit`: deterministic synthetic NTFS image writer (boot, $MFT records
   0/1/5/6+files, attributes, runlists, $Bitmap) + JSON manifest (path, size, SHA-256).
   Linux integration: quick scan → tree comparison; recovery → byte-for-byte SHA-256
   match; deletion scenarios = real on-disk state surgery (in-use bit clear, clusters
   freed) — recorded as simulated-deletion with the reason (no FUSE in sandbox).
3. Windows CI (e2e.yml): windows-latest, seeded VHDX via diskpart attach → `\\.\PhysicalDriveN`
   → same engine tests through the raw device layer; real deletions via the filesystem.
   Win7: documented CI-limited (§0). If not green within session budget, the run URL +
   status are recorded in worklog/VALIDATION/ with the failure log — never claimed green.
4. fuzz targets (cargo-fuzz 0.13.2): mft record, attribute, runlist parsers.
5. CI split, documented: Linux runs default members (core + testkit) — src-tauri needs
   webkit2gtk system libs unavailable in the Linux container (recorded reason);
   Windows CI covers the full workspace including src-tauri.

## 7. Phase ordering (this session, budget-aware)

T3 (this doc) → T4 merge+scaffold → T8–T11 parser+device with unit tests → T12 quick
scan/tree → T16 testkit + Linux integration → T14 recovery → T13 session → T15 IPC
surface (src-tauri commands + connector bridge) → CI files (ci.yml, e2e.yml, fuzz.yml)
→ T19 docs → T20 handoff. Whatever the session cannot finish is pushed in its last
green state with a precise remaining-scope entry in worklog.md (never faked).
