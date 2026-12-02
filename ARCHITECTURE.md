# DiskWizard — Architecture

State as of 2026-12-02. Every load-bearing claim cites `file:line` from the
working tree (verified for this document; the underlying surveys are
`worklog/PRODUCT-STATE.md` and `worklog/CORE-SURFACE.md`). Companion docs:
`SCOPE.md` (what exists vs deferred), `docs/ROADMAP.md` (precise deferred
scopes), `docs/ADR/0001-engine-foundation.md` (the original layering
decision).

## 1. The four layers

```
ui/                     React 19 + TypeScript — renders, requests, never parses
  │   talks ONLY to the RecoveryConnector interface (via src/queries)
src-tauri/              Tauri 2 shell — 39 thin commands, Channel streaming
  │   depends ONLY on diskwizard-ipc (never core directly)
crates/diskwizard-ipc   Tauri-free typed bridge — AppState, DTOs, error mapping
  │
crates/diskwizard-core  pure-Rust NTFS engine — no Tauri, no FFI parsers
```

| Layer | What it is | Key facts |
| --- | --- | --- |
| `ui/` | React 19.3.1 + TS SPA (`recovery-wizard-ui` v0.3.4, `ui/package.json:2-4,48`); TanStack Query hooks (`ui/src/queries/`, 11 files), 4 zustand stores, hash router with 12 routes. | The UI never touches the filesystem or the engine; all backend access goes through the connector contract (`ui/src/connector/contract.ts:1-9`). |
| `src-tauri/` | Tauri 2.13 shell (`src-tauri/Cargo.toml:16`): 39 `#[tauri::command]`s in `src-tauri/src/commands.rs`, registered 1:1 in `src-tauri/src/lib.rs:59-99`. Each is one line deep into the bridge. | Owns the single `Arc<AppState>` (setup, `src-tauri/src/lib.rs:49-57`). No business logic. |
| `crates/diskwizard-ipc` | The typed bridge: `AppState` (devices + scans + recoveries BTreeMaps, `crates/diskwizard-ipc/src/state.rs:192-201`), all wire DTOs (`src/dto.rs`), job orchestration, sessions, results queries. | No Tauri dependency (`crates/diskwizard-ipc/Cargo.toml` deps: core/serde/serde_json/tracing/uuid) — fully built and tested on Linux against seeded images. |
| `crates/diskwizard-core` | The NTFS engine: device abstraction, partitions, NTFS parse, quick scan, recovery, classify, signatures, SMART. | Pure Rust by rule — crate description: "Pure-Rust NTFS recovery engine — no Tauri, no FFI parsers" (`crates/diskwizard-core/Cargo.toml:3`); deps are thiserror/serde/sha2/hex/tracing plus `windows`/`wmi` behind `cfg(windows)` only. |

`crates/diskwizard-testkit` (seeded NTFS image builder + `dw-e2e` runner) is
a dev-dependency of core and ipc only; it never appears in a shipped binary.

## 2. Layering rules (enforced, not aspirational)

1. **UI → connector contract only.** Components and features import the
   `RecoveryConnector` interface through `src/queries`; the connector
   factory and its implementations may be imported only from
   `src/queries/**` and `src/connector/**` (rule A1), and `invoke()`
   appears nowhere outside `src/connector/**` (rule A2) —
   `ui/scripts/arch-lint.mjs:8-19`, run as `arch:lint`
   (`ui/package.json:23`), belt-and-braces with eslint
   `import-x/no-restricted-paths` (`ui/eslint.config.js:55`). Type-only
   imports of `@/connector/contract` are legal everywhere — the contract is
   the shared vocabulary.
2. **The shell never touches the engine.** `src-tauri/Cargo.toml:20-22`:
   "diskwizard-core intentionally NOT a direct dependency: the shell talks
   only to diskwizard-ipc (the typed bridge); the engine never leaks past
   it." Commands delegate one line deep (`src-tauri/src/commands.rs:24-26`).
3. **The engine has no framework deps.** `diskwizard-core` compiles without
   Tauri (see §1); the bridge likewise. Everything below `src-tauri` is
   CI-testable on Linux (default workspace members exclude only the shell,
   `Cargo.toml:6,10`).
4. **One shell.** `src-tauri` is the only Tauri app; the old mock-era
   `ui/src-tauri` shell was removed as dead code (AGENTS.md,
   "Non-negotiables").

## 3. The connector architecture

- **Contract.** `ui/src/connector/contract.ts` is the single source of
  truth: `RecoveryConnector` = 9 domains (devices, scan, results, preview,
  sessions, recovery, health, repair, system — `contract.ts:751-761`),
  36 ops, all DTO types, and the 30-value `ConnectorErrorCode` union
  (`contract.ts:56-86`). Swapping the backend must require zero changes
  above this layer (`contract.ts:1-9`).
- **Factory.** `ui/src/connector/index.ts` selects at RUNTIME: inside the
  Tauri shell the real engine is used unconditionally (the
  `VITE_CONNECTOR=mock` env var is a dev-only escape hatch); outside the
  shell (browser dev, preview, tests) the deterministic simulator runs.
  `scenarioControl()` exists only in mock mode.
- **Real adapter.** `ui/src/connector/tauri/tauri-connector.ts`: every op
  is a typed `invoke('command', args)`; progress streams use
  `new Channel()` + `onmessage` wired to `subscribe_scan_progress` /
  `subscribe_recovery_progress`. Outside the Tauri runtime every call
  throws typed `not-implemented` — never simulated data
  (`tauri-connector.ts:113-128`).
- **Mock adapter.** `ui/src/connector/mock/mock-connector.ts` — a
  deterministic simulator (11 scenarios, seeded PRNG, tick-driven scan and
  recovery). Dev/test only — and build-excluded from the shipped product:
  production builds alias the module to a throwing stub
  (vite.config.ts mock-exclusion; `mock-connector-stub.ts`), so the release
  bundle carries no simulator code. Dev preview and the Playwright e2e
  server build with `pnpm build:mock` (`--mode mock` + `.env.mock`). The
  UI test suite runs the simulator because the real adapter honestly
  fails outside the Tauri runtime.

## 4. IPC surface and streaming

39 commands, all thin delegates (`src-tauri/src/commands.rs`; registration
`src-tauri/src/lib.rs:59-99`). The IPC surface mirrors the 36 contract ops —
`onScanProgress`/`onRecoveryProgress` map to subscribe/unsubscribe pairs.

Streaming is **Tauri 2 IPC channels, not events**: there is no
`app.emit()`/`Emitter` call site anywhere in the shell or the crates. The
shell adapts `tauri::ipc::Channel<T>` into the bridge's sink traits —
`ChannelScanSink` / `ChannelRecoverySink` (`src-tauri/src/commands.rs:30-44`).
Channel send failures drop events for that subscriber only; `get_scan_state`
polling stays authoritative. Errors cross the boundary as
`{kind:"ipc", code, message, reasonKey}` (`src-tauri/src/lib.rs:32-44`),
with one machine code per engine variant from the bridge's `From<core::Error>`
map (`crates/diskwizard-ipc/src/lib.rs:64-92`) — the codeset deliberately
matches the TS `ConnectorErrorCode` union.

## 5. Threading model

- **One `std::thread` per job.** Scans: `AppState::start_scan` spawns
  `run_scan` (`state.rs:377-379`); recoveries: `start_recovery` spawns
  `run_recovery` (`results.rs:650-660`). No rayon, no async runtime.
- **Cooperative control.** `ScanControl { cancel, pause }` atomics
  (`crates/diskwizard-core/src/scan/mod.rs:111-117`): the MFT-walk loop
  holds in 25 ms sleeps while paused; cancellation always wins over pause
  (`scan/mod.rs:152-159`). Pause/resume/cancel commands map to the atomics
  with status guards (`state.rs:391-427`). Recovery cancel is an
  `AtomicBool` checked per item (`results.rs:641,693-695`).
- **Mutex-per-field job handles.** Every mutable field of `ScanJobHandle`
  is its own `Mutex` (status, stage, progress, failure, nodes, dtos, paths,
  index, volume, source_path, sinks, summary — `state.rs:633-648`); no big
  lock. Writers use poison-recovering `lock_writer`, readers fail typed.
- **Progress broadcast outside the locks.** `broadcast_progress` snapshots
  the `Weak<dyn ScanProgressSink>` list under the sink lock, prunes dead
  subscribers, then sends outside any lock — a wedged subscriber can never
  stall scan control (`state.rs:734-747`). Recovery twin:
  `RecoveryJobHandle::broadcast` per processed item.

## 6. Persistence — `.rsf` JSON sessions, no database

There is no SQLite (or any embedded DB) anywhere: the core-side
`SessionStore` was removed as dead code (`docs/ROADMAP.md:21-24`), and no
`rusqlite` entry exists in any Cargo.toml or the lockfile. Sessions are
whole-file JSON documents:

- Format: `SessionFile { version: 1, meta, params, nodes, paths }`, written
  by `AppState::save_session` (`state.rs:450-484`; struct and the frozen-v1
  casing rationale at `state.rs:609-624`).
- Location: `app_data_dir/sessions` (`src-tauri/src/lib.rs:51-57`); default
  filename `auto_<target>_<timestamp>.rsf` (`state.rs:452-457`).
- Auto-save: every scan finish — completed or cancelled-partial — writes a
  session (`state.rs:1010-1012`).
- Load: `load_session` restores dtos/paths/index as a **completed** job and
  routes to results (`state.rs:486-551`); `list_sessions` lists `*.rsf`
  sorted newest-first. A session loads results, not a scan — there is no
  mid-scan checkpoint (restart is from record 0).

## 7. Data flows

**Scan** (home → results):

```
Home / SD-card / Lost-partition page (ui/src/features/device-selection)
  └ useStartScan (ui/src/queries/scan.ts) → connector.scan.startScan
      └ invoke('start_scan') → AppState::start_scan (state.rs:355)
          ├ find_volume: RawDevice / OffsetDevice + NtfsVolume::open
          ├ job "scan-<uuid>" registered in BTreeMap
          └ std::thread::spawn(run_scan) (state.rs:377-379)
              stage volume-analysis  4%  boot + MFT bootstrap (state.rs:825-846)
              stage quick-index     80%  quick_scan MFT walk, per-node DTOs,
                                        progress every 128 records (state.rs:848-888)
              stage tree-build      16%  build_paths + recycle flow + index
                                        rebuild (state.rs:910-968)
              finish → status + summary + session auto-save (state.rs:1010-1012)
  progress: Channel<ScanProgressEvent> via subscribe_scan_progress
  authority: get_scan_state polling
  completion → route results/:scanId → query_results / get_result_tree /
               request_preview (server-side paging, 200-row pages)
```

**Recovery** (results → report):

```
Recovery page → useStartRecovery → connector.recovery.startRecovery
  └ invoke('start_recovery') → results::start_recovery (results.rs:588)
      ├ destination validated (real create + probe write, results.rs:664-673)
      ├ options.fileRepair:true → typed not-implemented (results.rs:596-600)
      └ job "job-<uuid>" + std::thread::spawn(run_recovery) (results.rs:628-660)
          per selected node: recover_file — temp file + atomic rename +
            post-write SHA-256 re-read (core/src/recover/mod.rs:210-252)
          collision policy skip/overwrite/rename vs real destination state
          per-item outcomes → RecoveryItem; report capped at 500 items
  progress: Channel<RecoveryProgressEvent> per item; cancel via AtomicBool
  finish → RecoveryReport + paginated get_recovery_items
```

**Session resume** (backup page → results):

```
scan finishes (completed or cancelled-partial)
  └ auto-save auto_<target>_<timestamp>.rsf into app_data_dir/sessions
Backup page → list_sessions (*.rsf, newest first)
  └ load_session → parse SessionFile v1 → rebuild dtos + index →
      register as a completed job → route results/:scanId (no re-scan)
```

## 8. Windows-only surface, and honesty elsewhere

`cfg(windows)` code: `device/raw.rs` (the whole `\\.\PhysicalDriveN`
CreateFileW + IOCTL layer, `crates/diskwizard-core/src/device/mod.rs:9-10`),
`smart/win.rs` (IOCTL providers) and `smart/wmi.rs` (WMI reliability
counters) (`crates/diskwizard-core/src/smart/mod.rs:26-30`). The bridge
adds Windows-only system calls (free space, logical drives, explorer open)
and the real SMART providers.

On non-Windows every one of those surfaces is honestly empty or typed, never
simulated: device enumeration returns an empty list (`device/mod.rs:235-244`
in core; `state.rs:63-69` in the bridge), SMART health returns an empty list
(`crates/diskwizard-ipc/src/health.rs:107-117`), `open_path` refuses with
`not-implemented` (`state.rs:1118-1134`). The Windows-gated code is
cross-checked from Linux by `scripts/dev/check-windows.sh` (msvc clippy) and
exercised by the Windows CI runners. Image files (`AppState::register_image`,
`state.rs:217-236`) are the Linux dev/test vehicle — the entire engine,
bridge, and result layers run against seeded images on Linux.

What the engine cannot truthfully do returns typed errors, empty lists, or
honest nulls — the inventory of those boundaries is `SCOPE.md`, and the
per-surface rationale is `docs/ROADMAP.md`.
