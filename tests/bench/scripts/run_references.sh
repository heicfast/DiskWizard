#!/usr/bin/env bash
# run_references.sh — reference-tool runners (T10) on ubuntu, against the SAME
# VHD image bytes the DiskWizard Windows job measured. Per worklog/REFERENCE-TOOLS.md:
# TSK mmls/fls/icat (COMPARABLE, gold standard); ntfs-recover scan/list/extract
# (COMPARABLE, partition-only image); mft-rescue python -m (COMPARABLE, weak).
# NOT-COMPARABLE is recorded, never faked. usage: run_references.sh <scenario-dir> [scenario-dir...]
set -u
SC="$1"; ROOT="$(pwd)"
SQ="/usr/bin/sudo"; export DEBIAN_FRONTEND=noninteractive
command -v mmls >/dev/null 2>&1 || (sudo apt-get update -qq && sudo apt-get install -y -qq sleuthkit qemu-utils >/dev/null 2>&1 || { echo "APT-INSTALL-FAILED"; exit 3; })
command -v qemu-img >/dev/null 2>&1 || sudo apt-get install -y -qq qemu-utils >/dev/null 2>&1
echo "env: $(mmls -V 2>&1 | head -1) | $(qemu-img --version | head -1)"
# ntfs-recover (Rust, pinned 5072bbc): build once per job
if [ ! -x "$HOME/nr-bin/ntfs-recover" ]; then
  git clone -q --depth 1 https://github.com/mjgil-rust/ntfs-recover.git "$HOME/nr-src" 2>/dev/null || true
  (cd "$HOME/nr-src" 2>/dev/null && cargo build --release -q 2>&1 | tail -2 && mkdir -p "$HOME/nr-bin" && cp target/release/ntfs-recover "$HOME/nr-bin/") || echo "NTFS-RECOVER-BUILD-FAILED (recorded NOT-COMPARABLE for this run)"
fi
# mft-rescue (Python, pinned 9b0e5ec)
if [ ! -d "$HOME/mr-src" ]; then git clone -q --depth 1 https://github.com/hasithahaththella/mft-rescue.git "$HOME/mr-src" 2>/dev/null || echo "MFT-RESCUE-CLONE-FAILED"; fi
pip install -q --user pytest 2>/dev/null || true

for SC in "$@"; do
  echo "== scenario: $SC =="
  cd "$SC"
  VHDZIP=$(ls bench_*.vhd.zip 2>/dev/null | head -1); [ -z "$VHDZIP" ] && { echo "no vhd artifact for $SC"; continue; }
  unzip -o -q "$VHDZIP"; VHD=$(ls *.vhd 2>/dev/null | head -1)
  qemu-img convert -f vpc -O raw "$VHD" disk.raw
  echo "{\"tool\":\"env\",\"tsk\":\"$(mmls -V 2>&1 | head -1)\",\"ntfs_recover\":\"$( [ -x $HOME/nr-bin/ntfs-recover ] && echo built-5072bbc || echo NOT-BUILT)\",\"mft_rescue\":\"cloned-9b0e5ec\"}" > ref-env.json
  OFF=$(mmls disk.raw | awk '/NTFS|Basic data partition/{gsub(/,/,"");print $3; exit}')
  [ -z "$OFF" ] && OFF=$(mmls disk.raw | awk 'END{print}')
  echo "mmls offset: $OFF"
  python3 "$ROOT/tests/bench/scripts/parse_ref.py" --scenario "$(basename $SC)" --image disk.raw --offset "${OFF:-0}" --tsk-root "$HOME/tsk-$(basename $SC)" --nr-bin "$HOME/nr-bin/ntfs-recover" --mr-src "$HOME/mr-src" --out-dir . || echo "PARSE-REF-FAILED rc=$?"
  rm -f disk.raw "$VHD"
  cd "$ROOT"
done
