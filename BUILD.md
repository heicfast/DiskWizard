# BUILD.md — how to build DiskWizard

How to build everything in this repository: the pure-Rust NTFS engine and the
testkit build on any host (Linux included); the Tauri 2 desktop shell
(`src-tauri`) builds on Windows. Every claim cites the file it was read from.

## Prerequisites

- **Rust 1.100.1** — pinned by `rust-toolchain.toml:3-4` (`channel = "1.100.1"`).
  `rustup show` installs it automatically in the repo root; the pin's in-repo
  verification comment is at `rust-toolchain.toml:1-2`.
- **Node >= 24** — `ui/package.json:8-10` (`engines.node`).
- **pnpm** — `ui/package.json:7` pins `packageManager: pnpm@12.15.0`; the CI
  workflows install pnpm 10 with Node 24 (`e2e.yml:17-24`, `release.yml:19-24`).
  The lockfile (`ui/pnpm-lock.yaml`) is committed; CI installs with
  `--frozen-lockfile` (`e2e.yml:24`).
- **Windows** for the desktop shell only. `src-tauri` needs webkit2gtk system
  libraries on Linux and llvm-rc for manifest resource embedding on the Windows
  target; it is compiled by the Windows CI runner (`scripts/dev/check-windows.sh:15-21`).

## Workspace layout

`Cargo.toml` defines the split (`Cargo.toml:3-10`):

- `members`: `crates/diskwizard-core` (engine), `crates/diskwizard-ipc`
  (connector bridge), `crates/diskwizard-testkit` (test-only image builder),
  `src-tauri` (Tauri shell).
- `default-members` **excludes `src-tauri`**: Linux containers cannot build it
  (webkit2gtk), so plain `cargo` commands on Linux build and test the engine +
  bridge + testkit (`Cargo.toml:7-10`).
- `crates/diskwizard-core/fuzz` is **excluded** from the workspace: cargo-fuzz
  builds with a nightly toolchain and sanitizer flags (`Cargo.toml:3-5`).
- The full workspace (including the shell) builds on Windows:
  `cargo test --workspace` / `cargo build --release --workspace`
  (`README.md:28-31`, `e2e.yml:35-38`).

## Rust commands (run from the repo root)

```bash
rustup show                            # installs the pinned 1.100.1 toolchain
cargo fmt --all -- --check             # formatting gate (ci.yml:16)
cargo clippy --all-targets -- -D warnings   # lint gate (ci.yml:17)
cargo test                             # engine + bridge + testkit (default members)
cargo build --release                  # release build of the same set
cargo test --workspace                 # Windows only: adds src-tauri
```

These are the same gates CI runs: `ci.yml` runs fmt/clippy/test/build on both
ubuntu-latest and windows-latest for the default members (`ci.yml:9-36`), plus
`cargo deny check` (licenses + advisories) on Linux (`ci.yml:20-24`).

### Cross-checking Windows-only code from Linux

`scripts/dev/check-windows.sh` installs the pinned toolchain and the
`x86_64-pc-windows-msvc` target, then runs `cargo check` and `cargo clippy
-D warnings` for core + ipc + testkit against that target
(`scripts/dev/check-windows.sh:28-37`). This is how every `cfg(windows)` block
is linted from Linux before push — Linux clippy alone never sees it. If
`llvm-rc` is available it also checks `src-tauri`; otherwise it says so loudly
and the shell's compile is left to the Windows runner
(`scripts/dev/check-windows.sh:39-46`).

## UI build (ui/ — React 19 + Vite)

```bash
pnpm --dir ui install            # deps from the committed lockfile
pnpm --dir ui typecheck          # tsc --noEmit
pnpm --dir ui lint               # eslint .
pnpm --dir ui test               # vitest run (mock connector; see TESTING.md)
pnpm --dir ui build              # vite build
pnpm --dir ui e2e                # Playwright against vite preview
```

Script names from `ui/package.json:11-27`.

### VITE_CONNECTOR semantics

The connector factory is the single decision point (`ui/src/connector/index.ts:17-20`):

- Selection is RUNTIME (connector/index.ts): inside the Tauri shell the
  real engine is used unconditionally; outside it (browser dev, preview,
  tests) the deterministic mock simulator runs — an explicitly labeled
  simulator, never a silent default. `VITE_CONNECTOR=mock` forces the
  simulator even inside the shell (dev escape hatch).
- Production builds (`pnpm build`, no env or `VITE_CONNECTOR=tauri`)
  EXCLUDE the simulator from the bundle entirely (vite.config.ts
  mock-exclusion aliases the module to a throwing stub); the shipped
  installer carries no simulator code. `pnpm build:mock`
  (`vite build --mode mock`, `.env.mock`) includes it for dev preview and
  the Playwright e2e server.
- `VITE_CONNECTOR` unset or `mock` → **deterministic mock simulator** (dev;
  dev/test builds).
- `VITE_CONNECTOR=tauri` → **real IPC adapter** (`invoke()` + Tauri 2
  `Channel` progress). Outside a Tauri runtime every call throws the typed
  `not-implemented` error — honest, never silent.

CI convention: tests run under the default (mock) connector, and the shipped
UI is built with `$env:VITE_CONNECTOR='tauri'` (`e2e.yml:25-34`, `release.yml:26`).
Dev server: `cargo tauri dev` (Windows) drives `pnpm --dir ../ui dev` on port
1420 via `src-tauri/tauri.conf.json:7-9`.

## Tauri shell build

- Plain compile check (Windows): `cargo build -p diskwizard-app`
  (`README.md:34-35`); the crate deliberately depends only on `diskwizard-ipc`,
  never on `diskwizard-core` directly (`src-tauri/Cargo.toml:19-21`).
- Installer: `cargo install tauri-cli --locked; cargo tauri build` produces the
  NSIS bundle (`release.yml:27-28`; targets `["nsis"]` at
  `src-tauri/tauri.conf.json:26-30`). The build script embeds the
  `requireAdministrator` manifest via `tauri_build::WindowsAttributes`
  (`src-tauri/build.rs:7-10`).
- In practice the installer is built by the tag-triggered release workflow —
  see RELEASE.md. Note `tauri.conf.json:9` (`beforeBuildCommand`) re-runs the
  UI build inside `cargo tauri build`; set `VITE_CONNECTOR` for that step too
  if the real connector must be baked in.

## Version-sync contract

Three files carry versions that must agree before a tag:

| File | Field | Value today |
| --- | --- | --- |
| `Cargo.toml:13` | `[workspace.package] version` (all crates inherit) | `0.1.0` |
| `src-tauri/tauri.conf.json:4` | bundle/app version | `0.1.0` |
| `ui/package.json:4` | `recovery-wizard-ui` package | `0.3.4` (separate UI lineage) |

`get_app_info` reports `CARGO_PKG_VERSION` (0.1.0) — the UI package version is
deliberately independent (worklog/PRODUCT-STATE.md §8).

**There is no automated version-sync check in the tree today.** A
`check-version-sync.mjs` is mentioned at `worklog.md:44`, but it belonged to
the pre-merge Tauri scaffold that was later removed (worklog/DOC-INVENTORY.md
§1); `find` over the repo shows only `arch-lint.mjs`, `bundle-check.mjs`,
`i18n-sweep.mjs`, `visual-compare.mjs` (in `ui/scripts/` and `scripts/dev/`),
and no workflow runs a version check. Until one lands, syncing the version
fields above is a **manual pre-tag step** — see RELEASE.md.

## What builds where (CI mapping)

- Linux (`ci.yml:9-24`): fmt, clippy, test, release build, cargo-deny.
- Windows (`ci.yml:25-36`): the same gates mirrored for the engine.
- Windows (`e2e.yml`): pnpm install/typecheck/test, UI build with
  `VITE_CONNECTOR=tauri`, `cargo test --workspace`,
  `cargo build --release --workspace`, elevation-manifest assertion
  (`e2e.yml:39-57`).
- Windows (`release.yml`, tag `v*`): the NSIS installer + signing + checksums.
