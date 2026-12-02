#!/usr/bin/env bash
# check-windows.sh — type-check + clippy the cfg(windows) engine code for the
# x86_64-pc-windows-msvc target from this Linux host.
#
# Why: Linux clippy never sees cfg(windows) code, and the first version of
# this script worked around rusqlite's bundled-C dependency with a scratch
# crate covering only the device sources. The production-hardening session
# removed the dead core SessionStore (dropping rusqlite/uuid/serde_json from
# the engine — docs/audits/AUDIT-DEAD-CODE.md), so the whole engine + bridge +
# testkit are now pure Rust and check/clippy DIRECTLY for the Windows target:
# every cfg(windows) block in every crate is linted before push. This kills
# the "Windows-only clippy failure after push" class (ci run 46513579909,
# ipc/state.rs:93 needless_borrow — found only on the Windows runner).
#
# src-tauri (the Tauri shell) is Linux-blocked by webkit2gtk system libs for
# the host target and by llvm-rc (resource embedding in tauri-build) for the
# Windows target — it is type-checked by the Windows CI runner (e2e.yml).
# When llvm-rc IS available, this script checks it too; otherwise it says so
# loudly, because a src-tauri-only compile error then ships to CI
# (that exact gap shipped AppError::Ipc breakage at 62b682b, caught only by
# the Windows runner).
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

if command -v llvm-rc >/dev/null 2>&1; then
  echo "=== cargo check --target $TARGET (src-tauri) ==="
  cargo check -p diskwizard-app --target "$TARGET"
else
  echo "=== src-tauri: SKIPPED on this host (llvm-rc unavailable for resource"
  echo "    embedding) — the Windows CI runner (e2e.yml) compiles it; do not"
  echo "    push src-tauri changes without a green e2e run on the prior push. ==="
fi
echo "=== WINDOWS TARGET CHECK: OK ==="
