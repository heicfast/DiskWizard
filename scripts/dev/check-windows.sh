#!/usr/bin/env bash
# check-windows.sh — type-check + clippy the cfg(windows) engine code for the
# x86_64-pc-windows-msvc target from this Linux host.
#
# Why: Linux clippy never sees cfg(windows) code, and the first version of
# this script worked around rusqlite's bundled-C dependency with a scratch
# crate covering only the device sources. The production-hardening session
# removed the dead core SessionStore (dropping rusqlite/uuid/serde_json from
# the engine — worklog/AUDIT-DEAD-CODE.md), so the whole engine + bridge +
# testkit are now pure Rust and check/clippy DIRECTLY for the Windows target:
# every cfg(windows) block in every crate is linted before push. This kills
# the "Windows-only clippy failure after push" class (ci run 46513579909,
# ipc/state.rs:93 needless_borrow — found only on the Windows runner).
#
# src-tauri (the Tauri shell) is excluded: its webview stack needs the
# platform UI toolchain; Windows CI (e2e.yml) compiles it on a real runner.
set -euo pipefail
cd "$(dirname "$0")/../.."

export RUSTUP_HOME="${RUSTUP_HOME:-$HOME/.rustup}"
export CARGO_HOME="${CARGO_HOME:-$HOME/.cargo}"
export PATH="$CARGO_HOME/bin:$PATH"
TARGET=x86_64-pc-windows-msvc

PINNED=$(grep -m1 'channel = ' rust-toolchain.toml | cut -d'"' -f2)
rustup toolchain install "$PINNED" --profile minimal --no-self-update >/dev/null 2>&1 || true
rustup target add --toolchain "$PINNED" "$TARGET"

echo "=== cargo check --target $TARGET (core + ipc + testkit) ==="
cargo check -p diskwizard-core -p diskwizard-ipc -p diskwizard-testkit --target "$TARGET"
echo "=== cargo clippy --target $TARGET (core + ipc + testkit) ==="
cargo clippy -p diskwizard-core -p diskwizard-ipc -p diskwizard-testkit --target "$TARGET" -- -D warnings
echo "=== WINDOWS TARGET CHECK: OK ==="
