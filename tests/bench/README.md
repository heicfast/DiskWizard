# DiskWizard benchmark suite (tests/bench)

Real NTFS-on-VHD benchmark: realistic corpus (233 files/~908 MB, 4 size tiers,
fragmentation, ADS/hard-links/sparse/compressed, CJK + long paths), 11 decay
scenarios + 2 controls (worklog/SCENARIOS.md), ground truth = seed manifest +
engine-independent cluster checks through the detached VHD. Never the engine's
own output.

## Layout
- `scripts/run_bench.ps1` — one scenario end-to-end on Windows (VHD lifecycle,
  corpus, decay, ground truth, dw-e2e CLI + ipc-bench capture, env, clean-detach contract).
- `crates/diskwizard-ipc/src/bin/ipc-bench.rs` — IPC-path runner (AppState +
  timed event sink; session save/load/resume; cancellation responsiveness).
- `scripts/run_references.sh` + `scripts/parse_ref.py` — Linux reference runs
  (TSK, ntfs-recover, mft-rescue) against the same image bytes; NOT-COMPARABLE
  is recorded, never faked.
- `scripts/compute_metrics.py` — metrics (recall/precision/F1, per-category,
  preservation rates, content classes, calibration inputs, perf, session) +
  regression gate vs `baseline.json`.
- `baseline.json` + `BASELINE-CHANGELOG.md` — versioned baseline (D8 bootstrap).
- `results/` — committed milestone-run outputs.

## Run locally (Windows, admin)
powershell -File scripts/run_bench.ps1 -Scenario recent_permanent_delete -WorkDir C:\b -OutDir C:\b\out -DwExe <dw-e2e.exe> -IpcExe <ipc-bench.exe>

## Metrics
See worklog/METRICS.md (M1–M27, formulas, tolerances) and worklog/BENCHMARK-PLAN.md (D1–D10).

## Baseline updates
Only from a green full-matrix run, via reviewed commit pairing baseline.json +
BASELINE-CHANGELOG.md (worklog/BASELINE.md §2/§5).
