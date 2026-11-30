#!/usr/bin/env bash
# check-windows.sh — type-check the cfg(windows) engine code for the
# x86_64-pc-windows-msvc target from this Linux host.
#
# Why a scratch crate: `cargo check --target x86_64-pc-windows-msvc` on the
# real workspace fails at rusqlite's `bundled` feature (cross-compiling the
# SQLite C sources needs an MSVC C compiler). The Windows-specific code the
# check must validate — device/raw.rs + its module context — does not depend
# on rusqlite, so this script assembles a scratch crate from the REAL sources
# (error.rs with the one rusqlite variant stubbed, device/mod.rs, device/raw.rs
# verbatim) and runs cargo check against the target. It is a dev verification
# harness only; nothing here is shipped.
set -euo pipefail
cd "$(dirname "$0")/../.."

export RUSTUP_HOME="${RUSTUP_HOME:-/home/z/my-project/.rustup}"
export CARGO_HOME="${CARGO_HOME:-/home/z/my-project/.cargo}"
export PATH="$CARGO_HOME/bin:$PATH"
TARGET=x86_64-pc-windows-msvc

PINNED=$(grep -m1 'channel = ' rust-toolchain.toml | cut -d'"' -f2)
rustup toolchain install "$PINNED" --profile minimal --no-self-update >/dev/null 2>&1 || true
rustup target add --toolchain "$PINNED" "$TARGET"

SCRATCH=/home/z/my-project/windows-check-scratch
rm -rf "$SCRATCH"
mkdir -p "$SCRATCH/src/device"

# Real sources, verbatim — except the one rusqlite-bound error variant.
cp crates/diskwizard-core/src/error.rs "$SCRATCH/src/error.rs"
cp crates/diskwizard-core/src/device/mod.rs "$SCRATCH/src/device/mod.rs"
cp crates/diskwizard-core/src/device/raw.rs "$SCRATCH/src/device/raw.rs"
perl -0pi -e 's/    #\[error\("session store error: \{0\}"\)\]\n    Session\(#\[from\] rusqlite::Error\),/    #[error("session store error: {0}")]\n    Session(String),/' "$SCRATCH/src/error.rs"

cat > "$SCRATCH/Cargo.toml" <<'CARGO'
[package]
name = "windows-check"
version = "0.0.0"
edition = "2021"
publish = false

[lib]
path = "src/lib.rs"

[dependencies]
thiserror = "2.0.21"
serde = { version = "1.0.229", features = ["derive"] }
tracing = "0.1.44"

[target.'cfg(windows)'.dependencies]
windows = { version = "0.62.2", features = [
  "Win32_Storage_FileSystem",
  "Win32_System_IO",
  "Win32_System_Ioctl",
  "Win32_System_Threading",
  "Win32_Foundation",
  "Win32_Security",
] }
CARGO

cat > "$SCRATCH/src/lib.rs" <<'RS'
pub mod device;
pub mod error;
RS

# Same toolchain pin as the repo, so `cargo check` uses the toolchain the
# windows-msvc target was just added to.
printf '[toolchain]\nchannel = "%s"\n' "$PINNED" > "$SCRATCH/rust-toolchain.toml"

cd "$SCRATCH"
echo "=== cargo check --target $TARGET (scratch: real device sources) ==="
cargo check --target "$TARGET"
cargo clippy --target "$TARGET" -- -D warnings
echo "=== WINDOWS TARGET CHECK: OK ==="
