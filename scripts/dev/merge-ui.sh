#!/usr/bin/env bash
# Phase-1 (T4): history-preserving merge of recovery-wizard-ui-new into DiskWizard/ui/
# and removal of the superseded root demo UI. Idempotent-ish; run from anywhere.
# Never force-push. Full UI history stays reachable.
set -euo pipefail

UI=/home/z/my-project/refs/recovery-wizard-ui-new
DW=/home/z/my-project/DiskWizard

# --- 1. Prep branch in the UI clone: relocate the whole tree into ui/ (one prep commit)
cd "$UI"
git checkout -q -B diskwizard-merge-prep
if [ ! -d ui ]; then
  mkdir ui
  shopt -s dotglob
  for f in *; do
    [ "$f" = "ui" ] || [ "$f" = ".git" ] || mv "$f" ui/
  done
  shopt -u dotglob
  git add -A
  git commit -q -m "chore: relocate tree into ui/ for history-preserving merge into DiskWizard (no content change)"
fi

# --- 2. Merge into DiskWizard main (unrelated histories)
cd "$DW"
git remote remove ui-src 2>/dev/null || true
git remote add ui-src "$UI"
git fetch -q ui-src diskwizard-merge-prep
git merge -q --no-edit --allow-unrelated-histories \
  -m "merge: recovery-wizard-ui-new v0.3.4 into ui/ (history preserved)

History-preserving merge of https://github.com/heicfast/recovery-wizard-ui-new.git
(relocated to ui/ in branch diskwizard-merge-prep; every commit stays reachable).
This UI's RecoveryConnector contract (src/connector/contract.ts) becomes the IPC
contract the Rust core implements — see worklog/UI-SURFACE.md and worklog/BUILD-PLAN.md." \
  ui-src/diskwizard-merge-prep
git remote remove ui-src

# --- 3. Remove the superseded root demo UI + mock shell (history keeps them)
cp -r src-tauri/icons /home/z/my-project/icons-salvage
git rm -rq src index.html package.json package-lock.json public scripts packaging src-tauri
git rm -q .github/workflows/ci.yml .github/workflows/msix-build.yml .github/workflows/ui-screenshots.yml
mkdir -p docs
git mv roadmap.md docs/ROADMAP.md
git add -A
git commit -q -m "remove: superseded root demo UI + mock src-tauri shell (T4)

The root UI effort (milestones 1-4) is superseded by the merged recovery-wizard-ui-new
at ui/ (connector-contract driven; see worklog/UI-SURFACE.md). Mock command shell
(src-tauri/src/commands/*.rs) removed — no mock remains in the product tree.
icons salvaged to be reused by the new real shell. All removed files remain
reachable in git history. Old CI workflows (ci.yml, msix-build.yml,
ui-screenshots.yml) removed with the old layout; baseline CI added separately."
echo "MERGE-SCRIPT-DONE"
git log --oneline | head -5
