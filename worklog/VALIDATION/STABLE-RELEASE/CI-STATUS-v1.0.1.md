# CI status for the v1.0.1 line (T17 sweep)

Merged-tree validation — every workflow GREEN for the right reason (the same
tree the v1.0.1 tag will be cut from; run IDs from the Actions API):

## 9a26cb3 — the Batch B merge (wiring line + v1.0.0 line unified)
| Workflow | Run ID | Conclusion |
|---|---|---|
| ci | 46897260381 | success |
| fuzz | 46897260374 | success |
| e2e (full Windows workspace build) | 46897260689 | success |
| device-e2e (real VHD phases) | 46897260336 | success |
| smart-e2e (real-hardware SMART) | 46897260878 | success |
| bench-regression | 46897260800 | success |

## 5d682b2 — Batch C (docs) on the same tree
| Workflow | Run ID | Conclusion |
|---|---|---|
| ci | 46897645721 | success |
| fuzz | 46897645370 | success |
| e2e | 46897645317 | success |
| device-e2e | 46897645301 | success |
| smart-e2e | 46897645287 | success |
| bench-regression | 46897645401 | success |

Local gates on the same tree: 152/152 vitest, 207 Rust tests
(153 core + 20 seeded_image + 4 fragmented + 24 bridge + 1 ipc + 5 bin/ipc-bench),
cargo fmt --check, clippy -D warnings, check-windows.sh, tsc, eslint,
arch-lint (81 files), prettier, pnpm bundle:check (main 127.2 KB gzip ≤ 200),
production-build simulator-exclusion grep (0 markers) + build:mock inclusion grep (1).

Note: the v1.0.1 tag is cut after one more commit (the version bump + this
evidence); the bump commit's own CI run is recorded below when green.
