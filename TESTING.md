# TESTING.md — the DiskWizard test pyramid

Real counts, real paths, and an honest statement of what each layer can and
cannot prove. Counts were taken on 2026-12-02 by grep (`grep -r '#\[test\]'`)
and by executing both suites in this sandbox: the UI vitest suite ran green
(145 cases), and the Linux-runnable Rust suite (default workspace members)
ran green at the same tree — 153 core + 17 + 4 integration + 12 bridge + 1
ipc unit, matching the grep counts and worklog/PRODUCT-STATE.md §6.

## Pyramid at a glance

| Layer | Count | Where | Runs on |
| --- | --- | --- | --- |
| Core unit tests | 153 `#[test]` | `crates/diskwizard-core/src/**` | Linux + Windows |
| IPC / testkit unit tests | 1 + 4 `#[test]` | `crates/diskwizard-ipc/src`, `crates/diskwizard-testkit/src` | Linux + Windows |
| Engine integration | 17 tests (802 lines) | `crates/diskwizard-core/tests/seeded_image.rs` | Linux + Windows |
| MFT fragmentation suite | 4 tests (165 lines) | `crates/diskwizard-core/tests/fragmented_mft.rs` | Linux + Windows |
| Bridge integration | 12 tests (774 lines) | `crates/diskwizard-ipc/tests/bridge.rs` | Linux + Windows |
| UI vitest | 145 cases, 22 files | `ui/tests/` | any |
| Playwright e2e | 10 tests | `ui/e2e/` | any (mock mode) |
| Fuzz smoke | 3 targets, 60 s each | `crates/diskwizard-core/fuzz/` | Linux CI (nightly) |
| Bench harness | 13 scenarios | `tests/bench/` | Windows + Linux refs |
| Real-device validation | selfcheck + 3 phases | `device-e2e.yml`, `smart-e2e.yml` | Windows CI only |

## 1. Core unit tests (Linux-runnable)

153 `#[test]` in `crates/diskwizard-core/src/`: parsers (boot, record/fixup,
attributes, runlists, filenames), partitions (16), scan, recycle, classify,
signatures (30 across `signatures/*`), SMART (29 across `src/smart/*` — 10
`ata`, 6 `mod`, 4 `nvme_log`, 9 `query`; the synthetic SMART providers run on
Linux, `smart/query.rs:552+`).

```bash
cargo test                                     # default members: core + ipc + testkit
cargo test -p diskwizard-core --lib smart      # SMART subset, as smart-e2e.yml:32 does
```

## 2. Integration suites (Linux-runnable, seeded images)

All three run against deterministic seeded NTFS images from `diskwizard-testkit`
— no mocks of the engine itself.

- `crates/diskwizard-core/tests/seeded_image.rs` (802 lines, 17 tests):
  resident / non-resident / fragmented / deleted (freed, reclaimed, partial) /
  LZNT1-compressed / recycle-bin twins; recovered bytes verified against
  SHA-256 ground truth.
- `crates/diskwizard-core/tests/fragmented_mft.rs` (165 lines, 4 tests):
  `$ATTRIBUTE_LIST` chains and fragmented `$MFT` bootstrap.
- `crates/diskwizard-ipc/tests/bridge.rs` (774 lines, 12 tests): the full
  connector contract through the real `AppState` — scans, queries, previews,
  sessions, recovery — with DTO wire-shape pinning (CONTRIBUTING.md:48-50).

`cargo test` covers all of them; `cargo test --workspace` (shell included) is
Windows-only (`e2e.yml:35-36`).

## 3. Testkit (crates/diskwizard-testkit)

- `lib.rs`: seeded-image builder writing real NTFS structures (boot sector,
  USA fixups, runlists, $Bitmap); `build` / `build_with_recycle_bin` /
  `build_fragmented_mft` at `lib.rs:395-420`; deletion is on-disk surgery.
  Test-only, never shipped.
- `seed.rs`: MBR-wrapped device-e2e seed + `E2eManifest` ground truth (path,
  size, SHA-256, expected live/deleted/recycle/gone).
- `bin/dw-e2e.rs`: the device-level runner. Locally, against an image
  (`dw-e2e.rs:11-16`; exit codes 0/1/2 at `dw-e2e.rs:18`):

```bash
cargo build --release -p diskwizard-testkit
target/release/dw-e2e plan    --device image.raw
target/release/dw-e2e scan    --device image.raw --out scan.json
target/release/dw-e2e recover --device image.raw --manifest manifest.json \
                              --out-dir out --results results.json
```

On Windows the same binary accepts `\\.\PhysicalDriveN` — identical validation
logic, only the `Device` underneath changes (`dw-e2e.rs:3-9`).

## 4. UI vitest (145 cases, mock connector)

`ui/tests/`: 22 files, **145 cases, all green** (executed 2026-12-02, 81.5 s):
connector-mock contract (28 in `connector-mock.test.ts`), component/
press-state/reference surfaces, i18n parity + sweep, theme snapshot/persist,
stores, format, logger, node-space, toaster, dialog choreography, route fade.
Config: `ui/vite.config.ts:58-84` (jsdom; coverage thresholds 70/70/70/60).
The suite runs under the mock connector by design — the real adapter honestly
throws `not-implemented` outside a Tauri runtime (`e2e.yml:25-30`). Run with
`pnpm --dir ui test` (or `test:coverage` to enforce the thresholds).

## 5. Playwright e2e (10 tests, mock mode — stated honestly)

`ui/e2e/smoke.spec.ts` (6): golden path home→scan→results→recover, Recycle-Bin
quick target, fallback surfaces, window-chrome gating, sidebar persistence,
dialog choreography. `ui/e2e/responsive.spec.ts` (4): layout invariants
800×600→1920×1080, DPI 150%, keyboard flow. Served by `vite preview` in mock
mode (`ui/playwright.config.ts:5-8`, webServer at `:24-31`); run with
`pnpm --dir ui build && pnpm --dir ui e2e`.

Honesty note: these tests exercise the **mock-connector golden path** — UI
behavior, routing, layout — not the engine or the Tauri IPC transport (covered
by layers 1-3; the real bridge is compiled and wire-tested on Windows CI,
`e2e.yml`).

## 6. Fuzz (3 targets, 60 s CI smoke)

`crates/diskwizard-core/fuzz/fuzz_targets/`: `fuzz_mft_record`,
`fuzz_attribute`, `fuzz_runlist` — the on-disk parsers, i.e. the untrusted
input surface. CI runs each 60 s on nightly, cargo-fuzz 0.13.2
(`fuzz.yml:14-25`). Locally (nightly toolchain required):

```bash
cd crates/diskwizard-core/fuzz
cargo +nightly fuzz run fuzz_mft_record -- -max_total_time=60
```

## 7. Bench harness (tests/bench)

13 Windows VHD scenarios (7 + 6 in two groups, `bench-full.yml:27`): a
~908 MB / 233-file corpus (fragmentation, ADS, sparse, compressed, CJK, long
paths), 11 decay scenarios + 2 controls (`tests/bench/README.md:3-5`); ground
truth = seed manifest + engine-independent cluster checks, never the engine's
output. Pieces:

- `tests/bench/scripts/run_bench.ps1` — one scenario on Windows (VHD lifecycle
  via diskpart, corpus, decay, dw-e2e + `ipc-bench` capture). Local Windows
  run (admin): see `tests/bench/README.md`.
- `crates/diskwizard-ipc/src/bin/ipc-bench.rs` — IPC-path runner over the real
  `AppState` (`ipc-bench --device <image> --out ipc-results.json`,
  `ipc-bench.rs:14`); runs on Linux against an image too.
- `tests/bench/scripts/run_references.sh` + `parse_ref.py` — Linux reference
  tools (TSK, ntfs-recover, mft-rescue) on the same image bytes; a
  NOT-COMPARABLE outcome is recorded, never faked. `compute_metrics.py`
  (`tests/bench/scripts/`) — recall/precision/F1 + the regression gate vs
  `tests/bench/baseline.json`.
- **baseline.json is a BOOTSTRAP placeholder** — no full run has populated it;
  every metric is a record-candidate, never a silent pass
  (`tests/bench/baseline.json:5`).

## 8. Windows real-device validation (CI-only)

- `device-e2e.yml` (push to main / dispatch): builds `dw-e2e`, then selfcheck
  (seek-before-read), **phase 1** MBR VHD 768 MB (seed, permanent/recycle/
  folder deletions, raw-device scan + byte-identical recovery), **phase 2**
  GPT VHD 512 MB (engine-located MFT record corruption, survivor recovery),
  **phase 3** quick format (clean rescan, zero phantom files)
  (`device-e2e.yml:26-44`; "no image files, no mocks, no simulated progress"
  at `device-e2e.yml:10-18`).
- `smart-e2e.yml` (push to main / dispatch): ground truth from Windows itself
  (Get-Disk / Get-PhysicalDisk / Get-StorageReliabilityCounter), the engine's
  SMART tests on the runner's real disks, best-effort smartctl cross-check —
  failure recorded, never fabricated (`smart-e2e.yml:26-47`; evidence in
  `worklog/VALIDATION/SMART/`).

## 9. What cannot be tested from Linux (stated, not hidden)

- `src-tauri` and the 38-command shell compile and test only on Windows CI
  (`e2e.yml`; `scripts/dev/check-windows.sh:15-21`).
- The unelevated UAC path: GitHub runners cannot run unelevated; the
  access-denied classification is unit-tested instead
  (`docs/ADR/0002-privilege-model.md:143-147`).
- Real-hardware SMART (NVMe log / ATA table on physical drives) remains the
  user-side T16 runbook — the runner's Azure virtual disks carry no SMART
  capability (`worklog.md:563`, `worklog.md:575`).
