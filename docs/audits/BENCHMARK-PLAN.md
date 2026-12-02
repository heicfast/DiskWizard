> HISTORICAL — archived by the wiring-stable-release session (2026-12-02) from `worklog/BENCHMARK-PLAN.md`.
> Benchmarking session gate plan — EXECUTED (bench-* workflows live); the living benchmark doc is docs/BENCHMARKS.md.
> Content below is the point-in-time record, unmodified; file:line citations pin the tree of that day.

# BENCHMARK-PLAN — the benchmarking session's gate document (T3 consolidation)

Consolidates the six Phase-0 sheets written at b27fb7e by agents A–F
(PRODUCT-SURFACE.md, REFERENCE-TOOLS.md, METRICS.md, SCENARIOS.md,
CI-ENVIRONMENT.md, BASELINE.md — every claim cited file:line there).
This is the single scope document for the bench build. Naming note: the
session prompt's "CORE-SUPPORT-PLAN.md" slot is already taken by the core-
support session's plan; this plan is the benchmark equivalent and lives here.

## 0. Current reality the benchmark must be honest about

1. **Scan modes**: the engine has exactly ONE scan (MFT walk, `quick_scan`).
   There is NO deep scan, no carving (PRODUCT-SURFACE §5; scan/mod.rs:59
   declares `Stage::Deep`, never constructed). The benchmark measures the
   quick scan and marks deep-scan metrics N/A.
2. **TRIM/UNMAP environment defect**: on real VHDs, deleted files recover at
   correct size but 100% ZERO bytes. Root cause per PRODUCT-SURFACE §1 and run
   46529066159: Windows unmaps freed clusters in the fixed-VHD backing file.
   b27fb7e added `fsutil behavior set disabledeletenotify 1`, but run
   46531558524 on that very commit still recovered 7/7 deleted files as zeros —
   the setting does NOT stop VHD unmap on the hosted runner. Consequences:
   - the harness records a **trim-invalidated** self-check (reads a known
     victim cluster through the detached VHD file; if zeroed, the run is
     flagged `environment: trim_unmap` and deleted-content metrics are marked
     environment-invalid — never silently scored as engine failures);
   - detection metrics (found/reported/size) remain valid; content-integrity
     on deleted files is reported per analysis class (`intact` vs
     `zero-filled`, SCENARIOS §2.3.8) so the number is honest either way.
3. **IPC path boundary**: the bench drives `crates/diskwizard-ipc`
   (`AppState`, the same code path src-tauri commands call) through a new
   `ipc-bench` binary with `RecordingScanSink`/`RecordingRecoverySink`
   capturing every event + timestamp. The Tauri webview transport itself is
   exercised by the existing e2e UI tests; the bench documents this boundary
   instead of faking a webview.
4. **Banned as measurement**: IPC `bytesScanned` (records×1024, synthetic),
   `RecoveryReport.verified` (hardcoded true) — METRICS §4. Throughput is
   computed from MFT bytes (records × record_size) and wall time.
5. **Pre-existing reds at session open**: e2e (YAML quote bug — fixed by this
   session), device-e2e (the TRIM issue above, engine-adjacent, owned by the
   prior session; this session measures it honestly and does not mask it).

## 1. What gets built (tests/bench/)

| Piece | File | Source of truth |
| --- | --- | --- |
| VHD orchestration + seed + scenarios | scripts/bench_lib.ps1, scripts/run_bench.ps1 | SCENARIOS.md (13 scenarios, 2 controls), CI-ENVIRONMENT.md (diskpart fixed VHD, clean-detach contract) |
| IPC-path runner | crates/diskwizard-ipc/src/bin/ipc-bench.rs | PRODUCT-SURFACE §2 (AppState API) |
| CLI-path runner | run_bench.ps1 → `dw-e2e plan/scan/recover` | PRODUCT-SURFACE §1 |
| Reference runners (Linux) | scripts/run_references.sh (+ parse_*.py) | REFERENCE-TOOLS.md (TSK mmls/fls/icat; ntfs-recover scan/list/extract; mft-rescue python -m) |
| Normalization → common shape | scripts/normalize.py | METRICS.md §2 (PerFileRecord/RunRecord) |
| Metrics + comparison + gate | scripts/compute_metrics.py, scripts/compare_baseline.py | METRICS.md M1–M27, BASELINE.md §3 |
| Baseline + changelog | baseline.json, BASELINE-CHANGELOG.md | BASELINE.md §1 |
| Workflows | .github/workflows/bench-{smoke,full,regression,release}.yml | CI-ENVIRONMENT.md §9 topology |
| Published results | worklog/COMPARISON.md, docs/BENCHMARKS.md, tests/bench/results/ | real run artifacts only |

## 2. Decisions (D1–D10)

- D1 **VHD mechanism**: diskpart `create vdisk type=fixed` + attach/detach;
  New-VHD/Mount-VHD (Hyper-V) is IMPOSSIBLE on hosted runners — documented,
  not silently substituted (CI-ENVIRONMENT §2).
- D2 **Fixed, not dynamic**: linear byte mapping is required for MFT-record
  damage through the detached VHD file (phase2.ps1 proof).
- D3 **Clean-detach contract**: detach in `finally`; job FAILS if any
  File-Backed-Virtual disk remains.
- D4 **TRIM**: `fsutil behavior set disabledeletenotify 1` attempted AND the
  post-hoc victim-cluster self-check decides validity (§0.2).
- D5 **Reference tools run on Linux** from the same uploaded VHD (qemu-img
  vpc→raw; TSK reads the partition table; ntfs-recover/mft-rescue get a
  partition-only dd extract — REFERENCE-TOOLS §5 volume-relative seeks).
- D6 **Windows job measures** DiskWizard CLI + IPC only (apples-to-apples
  needs same-OS; references on the same image bytes, different OS, recorded).
- D7 **1M-node filter benchmark**: synthetic `.rsf` session via
  `load_session` (METRICS §8.9) — quick smoke excludes it, full includes it.
- D8 **Baseline bootstrap**: baseline.json starts schema-only (values null,
  provenance states "no completed full run"); the gate treats
  missing-baseline as record-not-fail (BASELINE.md §3 asymmetric rule);
  first green bench-full populates it via a reviewed commit.
- D9 **bench-smoke triggers**: `pull_request` + `workflow_dispatch`
  (dispatch = bootstrap/verification path; documented, not a mask).
- D10 **Repetitions**: smoke N=1; full N=3 medians on Windows (runner time
  cost), tolerances per METRICS §9 gate table.

## 3. Order

T4 seed generator → T5/T6/T7 orchestration+corpus+scenarios (one library) →
T8/T9 runners → T10 references → T11 metrics → T12–T15 workflows →
T16/T17 real-run results → T18 docs → T19 CI sweep → T20 handoff.

## 4. Out of scope (honest)

Engine changes (the TRIM zero-fill class belongs to the production session;
this session measures it). Deep scan / carving metrics (no engine support).
Hardware-SSD decay (impossible on hosted runners). Any baseline value not
produced by a real, green, recorded CI run.
