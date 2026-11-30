#!/usr/bin/env bash
# gen-meta.sh — emits workspace metadata: toolchain pin, root Cargo.toml, README,
# CI workflows (ci/e2e/fuzz), src-tauri real Tauri 2 shell, fuzz project.
# Run from repo root. Idempotent (overwrites).
set -euo pipefail
cd "$(dirname "$0")/../.."

# ---------- rust-toolchain.toml ----------
cat > rust-toolchain.toml <<'EOF'
# Verified in-session via rustup on 2026-11-30: rustc 1.100.1 (20ddd0171 2026-11-25)
# is current stable (the session kickoff assumed 1.99.1; reality observed and pinned).
[toolchain]
channel = "1.100.1"
EOF

# ---------- workspace Cargo.toml ----------
cat > Cargo.toml <<'EOF'
[workspace]
resolver = "2"
members = ["crates/diskwizard-core", "crates/diskwizard-testkit", "src-tauri"]
# Linux containers in CI cannot build src-tauri (needs webkit2gtk system libs);
# default members are the pure-Rust engine + testkit. Windows CI (e2e.yml) builds
# the full workspace. Documented in worklog/BUILD-PLAN.md §6.
default-members = ["crates/diskwizard-core", "crates/diskwizard-testkit"]

[workspace.package]
version = "0.1.0"
edition = "2021"
license = "MIT"
repository = "https://github.com/heicfast/DiskWizard"

[workspace.dependencies]
diskwizard-core = { path = "crates/diskwizard-core" }
thiserror = "2.0.21"
serde = { version = "1.0.229", features = ["derive"] }
serde_json = "1.0.154"
sha2 = "0.11.3"
hex = "0.4.3"
rusqlite = { version = "0.43.0", default-features = false, features = ["bundled"] }
tracing = "0.1.44"
uuid = { version = "1.29.3", features = ["v4", "serde"] }
EOF

# ---------- README ----------
cat > README.md <<'EOF'
# DiskWizard — Windows NTFS recovery engine

DiskWizard is a Windows NTFS file-recovery engine and desktop app: a pure-Rust NTFS
core (`crates/diskwizard-core`) behind the merged Tauri 2 + React UI (`ui/`,
from [recovery-wizard-ui-new](https://github.com/heicfast/recovery-wizard-ui-new),
history preserved).

**Current state (honest):** engine foundation complete and tested on Linux against
deterministic synthetic NTFS images — boot/BPB parse, USA fixup (torn records
rejected), attribute iteration (resident + non-resident), runlist decode (signed LCN
deltas, sparse), $FILE_NAME (parent refs, namespaces), $Bitmap, MFT walk with
extent-addressed record reads + $MFTMirr fallback, quick scan with tree
reconstruction (orphans/cycles), deletion detection + confidence, recovery with
byte-identical SHA-256 verification, SQLite session persistence (WAL, checkpoints).
Windows raw-device layer (`crates/diskwizard-core/src/device/raw.rs`) is written and
cited but is compile-verified only on Windows CI — see `worklog.md` for exactly what
is and is not validated.

Scope discipline: NTFS only, no carving/SMART/imaging/VSS (docs/ROADMAP.md).
Phase-0 research with per-claim citations lives in `worklog/`; the plan is
`worklog/BUILD-PLAN.md`. Reference projects (TestDisk, Sleuth Kit, ntfs-recover,
mft-rescue, halim-recovery, sectorforge) were studied with agents and re-implemented
from understanding with citations — no code copied.

## Build

```bash
rustup show          # installs the pinned toolchain from rust-toolchain.toml
cargo test           # engine + testkit (default members)
cargo test --workspace  # full workspace incl. src-tauri (Windows: full app shell)
```

The UI (pnpm + Node 24): `cd ui && pnpm install && pnpm build`.
The Tauri shell: `cargo build -p diskwizard-app` (frontend build config in
`src-tauri/tauri.conf.json`).
EOF

mkdir -p .github/workflows

# ---------- ci.yml ----------
cat > .github/workflows/ci.yml <<'EOF'
name: ci
on:
  push:
    branches: [main]
  pull_request:
permissions:
  contents: read
jobs:
  linux:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      # Toolchain auto-installs from rust-toolchain.toml (pinned 1.100.1)
      - run: cargo fmt --all -- --check
      - run: cargo clippy --all-targets -- -D warnings
      - run: cargo test
      - run: cargo build --release
  windows:
    # src-tauri (Tauri) needs webkit2gtk system libs unavailable in the Linux
    # container, so the full-workspace build is exercised on Windows (e2e.yml
    # builds the whole workspace; this job mirrors the engine gates on Windows).
    runs-on: windows-latest
    steps:
      - uses: actions/checkout@v4
      - run: cargo fmt --all -- --check
      - run: cargo clippy --all-targets -- -D warnings
      - run: cargo test
      - run: cargo build --release
EOF

# ---------- e2e.yml ----------
cat > .github/workflows/e2e.yml <<'EOF'
name: e2e
on:
  push:
    branches: [main]
  pull_request:
  workflow_dispatch:
permissions:
  contents: read
jobs:
  windows-e2e:
    # Full-workspace end-to-end on Windows: engine tests + the real Tauri shell
    # compile + the UI build, exercised against the engine integration suite
    # (deterministic seeded NTFS images; see crates/diskwizard-testkit).
    runs-on: windows-latest
    steps:
      - uses: actions/checkout@v4
      - uses: pnpm/action-setup@v4
        with:
          version: 10
      - uses: actions/setup-node@v4
        with:
          node-version: 24
      - name: Build UI
        run: pnpm --dir ui install --frozen-lockfile && pnpm --dir ui build
      - name: Test full workspace (engine + testkit + src-tauri)
        run: cargo test --workspace
      - name: Build full workspace release
        run: cargo build --release --workspace
      - name: Upload test artifacts
        if: always()
        uses: actions/upload-artifact@v4
        with:
          name: e2e-logs
          path: |
            target/release/*.exe
          if-no-files-found: ignore
EOF

# ---------- fuzz.yml ----------
cat > .github/workflows/fuzz.yml <<'EOF'
name: fuzz
on:
  push:
    branches: [main]
  workflow_dispatch:
permissions:
  contents: read
jobs:
  smoke:
    # 60s smoke per parser target: no crash, no panic, no unbounded loop.
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      - run: rustup toolchain install nightly --profile minimal
      - run: cargo +nightly install cargo-fuzz --version 0.13.2
      - run: |
          cd crates/diskwizard-core/fuzz
          cargo +nightly fuzz run fuzz_mft_record -- -max_total_time=60
          cargo +nightly fuzz run fuzz_attribute -- -max_total_time=60
          cargo +nightly fuzz run fuzz_runlist -- -max_total_time=60
EOF

# ---------- src-tauri (real Tauri 2 shell; no mocks) ----------
mkdir -p src-tauri/src src-tauri/capabilities
cp -r /home/z/my-project/icons-salvage src-tauri/icons 2>/dev/null || {
  mkdir -p src-tauri/icons
  echo "(icons salvage dir absent; icons to be restored from git history before release bundling)" > src-tauri/icons/README.txt
}

cat > src-tauri/Cargo.toml <<'EOF'
[package]
name = "diskwizard-app"
version.workspace = true
edition.workspace = true
license.workspace = true
description = "DiskWizard desktop app — Tauri 2 shell over the real NTFS engine"

[lib]
name = "diskwizard_lib"
crate-type = ["staticlib", "cdylib", "rlib"]

[build-dependencies]
tauri-build = { version = "2.8.0", features = [] }

[dependencies]
tauri = { version = "2.13.0", features = [] }
serde = { workspace = true }
serde_json = { workspace = true }
thiserror = { workspace = true }
diskwizard-core = { workspace = true }
EOF

cat > src-tauri/build.rs <<'EOF'
fn main() {
    tauri_build::build();
}
EOF

cat > src-tauri/src/main.rs <<'EOF'
// DiskWizard desktop entry point. The UI (ui/) speaks to this shell via the
// typed command surface in lib.rs; every command maps to the real engine —
// there is no mocked data anywhere in this shell.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    diskwizard_lib::run();
}
EOF

cat > src-tauri/src/lib.rs <<'EOF'
//! Tauri 2 shell: thin, typed IPC surface over diskwizard-core.
//!
//! Contract source of truth: ui/src/connector/contract.ts (the UI's
//! RecoveryConnector; see worklog/UI-SURFACE.md). Commands here are the
//! request/response surface; high-frequency streaming (scan progress, result
//! batches) belongs on `tauri::ipc::Channel<T>` (Tauri 2 docs: events are not
//! for high throughput — Channels are). The full connector bridge is tracked
//! in worklog.md remaining-scope; what exists here is real and typed — no
//! mock, no simulated data.

use serde::Serialize;

#[derive(Serialize)]
pub struct AppInfo {
    name: &'static str,
    version: &'static str,
    engine: &'static str,
}

/// Deterministic error surface mapped from the engine's error type
/// (worklog/BUILD-PLAN.md §4). Serialized as {kind, message}.
#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("{0}")]
    Engine(String),
    #[error("not available on this platform: {0}")]
    NotAvailable(String),
}

impl From<diskwizard_core::Error> for AppError {
    fn from(e: diskwizard_core::Error) -> Self {
        AppError::Engine(e.to_string())
    }
}

impl Serialize for AppError {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeStruct;
        let kind = match self {
            AppError::Engine(_) => "engine",
            AppError::NotAvailable(_) => "not-available",
        };
        let mut st = s.serialize_struct("AppError", 2)?;
        st.serialize_field("kind", kind)?;
        st.serialize_field("message", &self.to_string())?;
        st.end()
    }
}

#[tauri::command]
fn get_app_info() -> AppInfo {
    AppInfo {
        name: "DiskWizard",
        version: env!("CARGO_PKG_VERSION"),
        engine: "diskwizard-core (ntfs, pure rust)",
    }
}

/// Real device enumeration through the engine device layer. On Windows this
/// probes `\\.\PhysicalDriveN`; on non-Windows it returns an empty list (the
/// honest platform state — no simulated devices ever).
#[tauri::command]
fn list_devices() -> Result<Vec<diskwizard_core::device::DeviceDescriptor>, AppError> {
    diskwizard_core::device::list_devices().map_err(AppError::from)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![get_app_info, list_devices])
        .run(tauri::generate_context!())
        .expect("tauri runtime failed to start");
}
EOF

cat > src-tauri/tauri.conf.json <<'EOF'
{
  "$schema": "https://schema.tauri.app/config/2",
  "productName": "DiskWizard",
  "version": "0.1.0",
  "identifier": "com.heicfast.diskwizard",
  "build": {
    "beforeDevCommand": "pnpm --dir ../ui dev",
    "devUrl": "http://localhost:5173",
    "beforeBuildCommand": "pnpm --dir ../ui install && pnpm --dir ../ui build",
    "frontendDist": "../ui/dist"
  },
  "app": {
    "windows": [
      {
        "title": "DiskWizard",
        "width": 1280,
        "height": 800,
        "minWidth": 960,
        "minHeight": 600
      }
    ],
    "security": {
      "csp": null
    }
  },
  "bundle": {
    "active": true,
    "targets": ["nsis"],
    "icon": ["icons/icon.ico", "icons/icon.png"]
  }
}
EOF

cat > src-tauri/capabilities/default.json <<'EOF'
{
  "$schema": "../gen/schemas/desktop-schema.json",
  "identifier": "default",
  "description": "Default window capability for the DiskWizard shell",
  "windows": ["main"],
  "permissions": ["core:default"]
}
EOF

echo "gen-meta done"
