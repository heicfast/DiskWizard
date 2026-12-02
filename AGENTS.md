# AGENTS.md

Working agreements for coding agents on DiskWizard.

## Before you start

1. Read `worklog.md` (the shared multi-agent log) — the current state lives
   there. Read `docs/audits/PRODUCTION-PLAN.md` for the production-hardening plan
   and `docs/ROADMAP.md` for precise deferred scopes.
2. Read `CONTRIBUTING.md` — it codifies the naming convention and the quality
   gates. Follow it; it exists because an audit found 21 naming findings.
3. Architecture in one paragraph: the UI is `ui/` (React + TS, mock-connector
   driven in tests) and talks ONLY to the connector contract
   (`ui/src/connector/contract.ts`). The product shell is `src-tauri`
   (`cargo tauri dev` from the repo root; it serves the UI on the Vite port).
   `crates/diskwizard-ipc` is the Tauri-free bridge (device registry, scan and
   recovery jobs, sessions, results) — fully testable on Linux against seeded
   NTFS images. `crates/diskwizard-core` is the pure-Rust NTFS engine
   (device/parse/scan/recover/classify). `crates/diskwizard-testkit` builds
   deterministic seeded images + the `dw-e2e` device-level runner.
   Never talk to the mock directly from product components; `invoke()` appears
   only under `ui/src/connector/**` (lint-enforced).

## Non-negotiables

- **No mock in release**: the mock connector is DEV-gated
  (`VITE_CONNECTOR=mock`, the default for tests). CI builds the shipped bundle
  with `VITE_CONNECTOR=tauri` (e2e.yml).
- **No TODO/FIXME/stub markers** in shipped source. Ops the engine cannot
  truthfully back return typed errors (`not-implemented`,
  `health-unavailable`, `preview-unsupported`) — never simulated data.
- **Error fidelity**: machine codes come from the TS `ConnectorErrorCode`
  union; never collapse a typed engine variant to `unknown`; failure messages
  reach the UI (`FailureInfo.message`), they are never dropped at a boundary.
- **Theme tokens only** — never hardcode colors in components; use
  `var(--ink)`, `var(--panel)`… from `ui/src/styles/tokens.css`.
- **Strict TS**: `pnpm --dir ui typecheck` must pass with zero errors.
- **One shell**: `src-tauri` is the only Tauri shell. The old `ui/src-tauri`
  mock-era shell was removed (dead code, evidence in
  `docs/audits/AUDIT-DEAD-CODE.md`); do not resurrect it.
- **Windows-only code is linted for the Windows target before push**
  (`scripts/dev/check-windows.sh`) — Linux clippy cannot see `cfg(windows)`
  blocks.
- **Every Windows API the engine uses is documented in
  `docs/WINDOWS-API.md`** — new API, new docs row, same commit.

## Quality gates (run before push)

```bash
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo deny check
bash scripts/dev/check-windows.sh
pnpm --dir ui typecheck && pnpm --dir ui test && pnpm --dir ui build
```

## Verification

- `?tour=1` drives the full UI with `tNN-name` title markers (mock connector).
- The engine suite runs on Linux against seeded images; the Windows runner
  (`device-e2e.yml`) additionally proves the raw-device path
  (`\\.\PhysicalDriveN` through real VHDs, seeded + deleted on-Volume) and
  self-checks the `\\?\` file-backed raw path on every run.
- Every claim in worklog entries carries a captured measurement (with its
  command or CI run id) or a source citation. No hallucinated numbers.

## Worklog protocol

Append to `worklog.md` (never rewrite): task id, agent, work log bullets,
stage summary. Push early, push often; never force-push; on push races,
fetch + rebase (parallel sessions share this repository — check
`git log origin/main` before you start and after any CI run).
Session prompts are archived token-redacted under `worklog/`; token material
never lands in the repository.
