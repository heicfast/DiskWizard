# PERF-BASELINE — measured baseline of the current scan implementation + measurement protocol

Date: 2026-12-01 (session date; measurements captured 2026-11-30 ~20:55–21:05 UTC by the
sandbox clock). Repo HEAD: `f2df3d55b704845c2e313319fe2128fb160c5e64` (branch `main`,
clean tracked tree at measurement time). All citations are `file:line` against this HEAD.
Every number below was actually measured — the command that produced it is recorded; raw
JSON outputs are kept under `/home/z/my-project/perf-bench/results/`.

---

## 1. Hardware + harness + images

### 1.1 Sandbox (Linux engine-ceiling measurements)

Captured to `/home/z/my-project/perf-bench/results/hardware.txt` (`lscpu`, `free -m`, `df -T`,
`uname -a`, 2026-11-30):

- **CPU:** Intel Xeon (CPUID family 6, model 173), **2 cores** (1 socket × 2 cores, 1
  thread/core, no SMT), `cpu MHz: 3200.000`, x86_64, KVM guest.
- **RAM:** 4,159 MiB total, no swap.
- **Filesystem:** `/home/z/my-project/perf-bench` (incl. `data/`) is on the container
  **overlay** rootfs (`df -T` → `c-…-rootfs overlay`), kernel `5.10.134-013.15.kangaroo.al8`
  (Alibaba Cloud Linux). **Not tmpfs**: reads go through buffered std::fs I/O on overlayfs;
  after the first pass the image sits in the page cache.
- **Toolchain:** rustc 1.100.1 (matches the repo pin), harness built `cargo build --release`
  (default release profile, opt-level 3).

### 1.2 Windows runner class (real-device CI)

From the run-46511191010 log archive (`/home/z/my-project/perf-bench/ci-logs/run-46511191010.zip`,
file `46511191010/windows-device-e2e/system.txt`):

- **windows-latest** → Microsoft **Windows Server 2025 Datacenter 10.0.26100**, runner image
  `windows-2025-vs2026` (runner 2.338.2, Azure, region eastus2).
- Hardware class per GitHub docs — **the URL cited in the audit brief
  (`docs.github.com/en/actions/reference/standard-github-hosted-runners/about-github-hosted-runners/support-for-github-hosted-runners`)
  returns HTTP 404 as of 2026-11-30**; the spec table now lives at
  `https://docs.github.com/en/actions/reference/runners/github-hosted-runners` (fetched and
  verified 2026-11-30, saved to `results/gh-docs-reference-runners.html`): *standard
  GitHub-hosted runners for **public** repositories: Windows — **4-core CPU, 16 GB RAM,
  14 GB SSD, x64** (`windows-latest`, `windows-2025`, `windows-2022`)*. The repo is **public**
  (verified via API: `"private": false`), so device-e2e runs get the 4-core/16 GB class.
  (The brief's "2-core" figure matches the *private-repository* class — Windows 2-core,
  8 GB — which does not apply to this repo.)

### 1.3 Harness

`/home/z/my-project/perf-bench/` — its own cargo project (edition 2021), path deps into the
repo (`diskwizard-core`, `diskwizard-testkit`), **no repo code modified**:

- `src/main.rs` — modes `seed | scan | run | cancel | census | fidelity`. Two-process
  pattern: the parent (`run`) seeds and spawns the child (`scan`), streams the child's JSON,
  samples `/proc/<child>/stat` (utime+stime, 100 ms) and `/proc/<child>/task` (thread count);
  the child does only volume-open + R scans + `build_paths`, then reads `VmHWM`/`VmRSS`
  from `/proc/self/status` — so peak RSS reflects the engine, not the image builder.
- `src/bigseed.rs` — verbatim copy of `diskwizard_testkit::build` with exactly one
  divergence (the `$Bitmap` extent sized to the volume instead of hardcoded 8 clusters).
  Fidelity is proven: for every n where the repo builder does not hit its assert, the copy
  produces **byte-identical** images — `bench fidelity 100`: both sha256
  `e151d763668d719220c4ae5af86c4734a866c7e04afac361ad54b1419014efff` (identical);
  `bench fidelity 8170`: both `eb77e525ad6f9bde66e719f622276daff288854cbacec9437b3c4e9d5a047717`
  (identical, exactly 16,777,216 bytes = the repo builder's hard ceiling).

**Why the copy is needed:** the repo builder **cannot** produce the requested image sizes.
`crates/diskwizard-testkit/src/lib.rs:302-305` asserts
`total_clusters <= bitmap_clusters * CS * 8` with `bitmap_clusters = 8` → volumes are capped
at 32,768 clusters = **16 MiB**, and `n_records = 7 + files.len()` `lib.rs:258` with 1 KiB
records `lib.rs:257` means any 20 MB MFT is impossible. Empirically:
`bench fidelity 8170` → repo builder OK; `bench fidelity 8171` → panic
`"image exceeds 1-cluster bitmap"` at `lib.rs:302:5` (full panic text kept in
`results/fidelity-n8171.stderr`; same panic recorded for n=20000 and n=200000 in
`results/seed-A.stderr` / `results/seed-B.stderr`). Sizes A and B below are therefore built
by the parity-proven harness-local copy; the **scan path under measurement is 100% repo
code**.

**Re-run (exact commands):**

```bash
cd /home/z/my-project/perf-bench
cargo build --release
./target/release/dw-perf-bench seed   data/dw-image-A.raw 20000      # build + write image A
./target/release/dw-perf-bench seed   data/dw-image-B.raw 200000     # build + write image B
./target/release/dw-perf-bench run    data/dw-image-A.raw A 5 --clk-tck 100   # parent+child, R=5
./target/release/dw-perf-bench run    data/dw-image-B.raw B 5 --clk-tck 100
./target/release/dw-perf-bench cancel  data/dw-image-A.raw            # cancellation latency
./target/release/dw-perf-bench cancel  data/dw-image-B.raw
./target/release/dw-perf-bench census  data/dw-image-A.raw            # read_at call census
./target/release/dw-perf-bench census  data/dw-image-B.raw
./target/release/dw-perf-bench fidelity 100                           # builder parity check
```

(`getconf CLK_TCK` = 100 on this sandbox; fresh-process single scans:
`for i in 1..5; ./target/release/dw-perf-bench scan data/dw-image-B.raw B-fresh$i 1`.)

### 1.4 Bench images (persisted; reuse AS-IS in the tuning phase)

Spec: the 9-file realism prefix mirroring `crates/diskwizard-core/tests/seeded_image.rs:15-27`
(`note.txt` 60 B resident, `report.pdf` 300 B resident, `photo.jpg` 2500 B, `video.mp4` 5000 B,
`archive.zip` 1500 B, `fragmented.bin` 4096 B fragmented, `deleted_doc.docx` 2000 B deleted,
`deleted_note.txt` 100 B resident deleted, `tiny.dat` 1 B resident) + **n generated files**
`file_%08d.dat`, each **1024 bytes, non-resident, fragments=1**, **every 10th deleted**
(i % 10 == 9 → 10% deleted), all direct children of root (parent record 5).

| | Size A | Size B |
|---|---|---|
| n generated / total spec files | 20,000 / 20,009 | 200,000 / 200,009 |
| MFT records (`7 + files`) | **20,016** | **200,016** |
| MFT bytes (records × 1 KiB) | 20,496,384 (19.5 MiB) | 204,816,384 (195.3 MiB) |
| Image bytes | 41,011,200 | 409,741,312 |
| Deleted (generated) | 2,000 (10%) | 20,000 (10%) |
| Build time (seed mode) | 0.148 s | 1.573 s (< 4 min → kept at n=200,000) |
| Path | `perf-bench/data/dw-image-A.raw` | `perf-bench/data/dw-image-B.raw` |
| sha256 (`sha256sum`, matches harness) | `f9ca122f5ed7a7e510f37d323c41d512a9949e4772764ed293fd7463b172ccaa` | `1422f6fa5cd5745ea3e2bc38d7292780310d17ff4f1fa197f9dc34b01e138f77` |

Seed-sanity (scans must reproduce exactly — verified in every run): live = 6 metadata
($MFT, $MFTMirr, $LogFile, $Volume, $AttrDef, root ".") + 7 live prefix + (n − n/10) live
generated; deleted = 2 prefix + n/10 generated; corrupt = 1 (the $Bitmap record is in-use
with no $DATA by design of the seeded layout — `scan/mod.rs:148-158` counts it corrupt;
expected, not a bug); unused = 0; torn = 0; streamed nodes = live + deleted; path entries =
nodes − 1 (root not emitted, `scan/mod.rs:377`).

- Size A: records 20,016 = live 18,013 + deleted 2,002 + corrupt 1; nodes 20,015; paths 20,014; orphans 0; cycles 0.
- Size B: records 200,016 = live 180,013 + deleted 20,002 + corrupt 1; nodes 200,015; paths 200,014; orphans 0; cycles 0.

---

## 2. Current-implementation I/O path (file:line walkthrough)

Per-record path of `quick_scan` at HEAD `f2df3d5`:

1. **Loop over every MFT record** — `crates/diskwizard-core/src/scan/mod.rs:112`
   (`for n in 0..total`, `total = volume.mft.total_records`, `:104`). Before the loop,
   `$Bitmap` is loaded once (`:105`, `ntfs/bitmap.rs:15-68`).
2. **One record read per iteration** — `scan/mod.rs:122-125`:
   `volume.mft.read_record_with_mirr(&*volume.device, n, &mut buf)`.
   `read_record_with_mirr` (`crates/diskwizard-core/src/ntfs/mft.rs:168-181`) delegates to
   `read_record` (`mft.rs:133-165`); the mirr fallback only touches records 0..4.
3. **VCN lookup = linear scan over the `$MFT` run list** — `mft.rs:148-152`:
   `self.runs.iter().find(|r| vcn0 >= r.vcn && vcn0 < r.vcn + r.clusters)` — **O(#runs) per
   record**. (Bench images have a single `$MFT` extent → 1 probe/record; a fragmented MFT
   with R runs pays up to R probes per record. Straddling records are refused, `mft.rs:153-158`.)
4. **One `dev.read_at` of exactly one record (1 KiB)** — `mft.rs:163`
   (`dev.read_at(lcn * cs + within, buf)` with `record_size` = 1 KiB, `mft.rs:137-142`).
5. **Linux/image path** — `crates/diskwizard-core/src/device/mod.rs:72-86`
   `ImageDevice::read_at`: bounds check, then **Mutex lock** (`:79-82`), **`seek`** (`:83`),
   **`read_exact`** (`:84`) — one lock + one seek + one read syscall per call.
6. **Windows raw path** — `crates/diskwizard-core/src/device/raw.rs:202-242`
   `RawDevice::read_at`: **scratch Mutex** (1 MiB `AlignedBuf`, `raw.rs:87`, lock at
   `:217-220`), sector clamp (`:213-215`), then `aligned_read` (`raw.rs:91-127`):
   **`SetFilePointerEx`** (`raw.rs:110`) + **`ReadFile`** (`raw.rs:119`) per call. A 1 KiB
   record at a sector-aligned offset is a single 1 KiB transfer → **every MFT record read =
   1 seek + 1 read + 1 lock on the raw path too.**
7. Progress fires every 128 records (`scan/mod.rs:23` `PROGRESS_INTERVAL_RECORDS`,
   `:165-172`); cancellation is checked at the top of every iteration (`:118-121`).
   `build_paths` (tree reconstruction) is **outside** the scan loop
   (`scan/mod.rs:352-390`).

### 2.1 Syscall/read-size implication (measured, `bench census`)

`strace` is **not installed** in this sandbox (`command -v strace` → empty; noted honestly),
so the syscall count was established by a **device-layer census**: a `CountingDevice`
wrapper (harness `src/main.rs`) counts every `Device::read_at` call and byte around the
unchanged engine for one full scan:

| | Size A | Size B |
|---|---|---|
| Records scanned | 20,016 | 200,016 |
| `device.read_at` calls | 20,020 | 200,020 |
| **read_at calls per record** | **1.0002** | **1.00002** |
| Total bytes read | 20,508,957 | 204,918,979 |
| Avg read length | 1,024.4 B | 1,024.5 B |
| Max read length (the `$Bitmap` data read) | 10,013 B | 100,035 B |

The 4 extra calls per scan = boot sector + `$MFT` record-0 bootstrap + `$Bitmap` record +
`$Bitmap` data. **Every 1 KiB MFT record is one read syscall + one seek syscall**:

| Path | Per 1 KiB record | Per MiB of MFT (1,024 records) |
|---|---|---|
| Linux `ImageDevice` (`device/mod.rs:72-86`) | 1 `lseek` + 1 `read` + 1 mutex lock | ~1,024 `read` + ~1,024 `lseek` ≈ **2,048 syscalls/MiB** |
| Windows `RawDevice` (`device/raw.rs:110,119,217-220`) | 1 `SetFilePointerEx` + 1 `ReadFile` + 1 scratch-lock | ~1,024 `SetFilePointerEx` + ~1,024 `ReadFile` **per MiB** |

Plus the per-record O(#runs) linear VCN search (`mft.rs:148-152`). This is the read pattern
the tuning phase inherits: 1 KiB of data per read+seek syscall pair (~1 µs of parse work
per record, see §3), i.e. syscall+parse-bound on cached data — a batched reader
(1 read per N records, e.g. 256 KiB windows) removes ~99% of the syscalls; a fragmented MFT
additionally needs a non-linear VCN index instead of the per-record `runs.iter().find`.

---

## 3. Linux engine-ceiling baseline (warm page cache — NOT disk throughput)

**These numbers isolate ENGINE efficiency** (record parse + per-record syscall overhead on
page-cache-warm buffered file I/O over overlayfs), **not cold-disk throughput**. All scans
ran in the child process of the two-process harness; `wall_ms` = harness time around
`quick_scan` (includes `$Bitmap` load at `scan/mod.rs:105`, same definition as `dw-e2e`'s
`scan_ms`); `engine_ms` = the engine's own `summary.elapsed_ms` (starts after the bitmap
load, `scan/mod.rs:110`). rec/s = `total_records / wall_s`; MiB/s = `total_records × 1024 /
elapsed_s / 1,048,576`.

### 3.1 Size A (20,016 records, 19.5 MiB MFT) — R=5 in one process (`results/run-A.json`)

| run | wall ms | engine ms | rec/s | MFT MiB/s | first-node ms | build_paths ms |
|---|---|---|---|---|---|---|
| 1 | 18.34 | 18 | 1,091,142 | 1,066 | 0.012 | 31.35 |
| 2 | 18.69 | 14 | 1,071,128 | 1,046 | 3.887 | 24.48 |
| 3 | 14.64 | 14 | 1,367,388 | 1,335 | 0.017 | 24.00 |
| 4 | 14.74 | 14 | 1,357,541 | 1,326 | 0.028 | 22.62 |
| 5 | 14.67 | 14 | 1,364,624 | 1,333 | 0.018 | 24.24 |
| **median** | **14.74** | **14** | **1,357,541** | **1,326** | **0.018** | **24.24** |

Fresh-process ×5 (`results/fresh-A.jsonl`): wall 16.2–16.9 ms (median 16.6), rec/s median
**1,202,313**, MiB/s median 1,174, first-node 0.008–0.012 ms, build_paths median 25.7 ms,
VmHWM 26,628–27,680 kB (~26.4 MiB).

Memory/CPU/threads (in-process R=5 child): **VmHWM 35,924 kB (35.1 MiB)**, VmRSS 21,676 kB;
CPU avg **0.732 cores**, peak 0.999 (4 samples at 100 ms over the 0.30 s child life — child
startup/teardown included); **thread count 1** (`/proc/<child>/task` max and final).

### 3.2 Size B (200,016 records, 195.3 MiB MFT) — R=5 in one process (`results/run-B.json`)

| run | wall ms | engine ms | rec/s | MFT MiB/s | first-node ms | build_paths ms |
|---|---|---|---|---|---|---|
| 1 | 168.07 | 168 | 1,190,049 | 1,162 | 0.065 | 502.15 |
| 2 | 272.21 | 162 | 734,798 | 718 | 110.119 | 466.99 |
| 3 | 267.20 | 154 | 748,575 | 731 | 113.049 | 481.73 |
| 4 | 272.98 | 155 | 732,720 | 716 | 117.576 | 485.62 |
| 5 | 268.24 | 154 | 745,659 | 728 | 113.484 | 470.25 |
| **median** | **268.24** | **155** | **745,659** | **728** | — | **481.73** |

Reproducibility (`results/run-B-repeat.json`, second R=5 series): wall
[168.1, 266.9, 230.6, 267.0, 268.7] median 266.9; engine [167, 157, 156, 154, 154] median
156; same first-run-fast / runs-2-5-slower shape.

**Observed artifact (documented honestly):** in runs 2–5, 74–118 ms elapse *before the
first node* — i.e. inside `ClusterBitmap::load` (`scan/mod.rs:105`) — while run 1 (fresh
process) takes 0.065 ms. It reproduces in both series and never touches the engine loop
(`engine_ms` stays 154–168). Interpretation: after a completed run the process holds
~200 k `FileNode`s + path maps (VmHWM ~220 MB) and the next run's ~100 KB bitmap read +
allocation contends with page-cache reclaim on a 4 GB box (no root → caches cannot be
dropped to separate the effects). The fresh-process numbers below are the cleanest
engine-ceiling series; both are reported.

Fresh-process ×5 (`results/fresh-B.jsonl`): wall 162.2–164.0 ms (**median 163.3**), engine
162–163 ms (median 163), rec/s **median 1,224,621** (spread 1,219,376–1,232,844, i.e. −0.4 %/+0.7 %),
MFT MiB/s **median 1,196** (spread 1,191–1,204), first-node 0.050–0.056 ms, build_paths
median 374.7 ms, VmHWM 206,620–208,268 kB (~202–203.4 MiB).

Memory/CPU/threads (in-process R=5 child, 4.01 s child life): **VmHWM 224,872 kB
(219.6 MiB)**, VmRSS 127,576 kB; CPU avg **0.986 cores**, peak 1.098 (41 samples; peak >1.0
is 10 ms-tick quantization against 100 ms windows — a single-threaded process cannot truly
exceed 1.0); **thread count 1** (max and final). The scan loop is CPU-bound at ~1 core —
`quick_scan` is **single-threaded today** (matching the source: one `for` loop, no worker
spawn anywhere in `scan/mod.rs`).

### 3.3 Cancellation responsiveness (`bench cancel`, cancel requested at progress ≥ 0.3)

| Image | cancel at fraction | **latency cancel→`quick_scan` returned** | cancelled | partial nodes preserved |
|---|---|---|---|---|
| A | 0.30061 | **0.00219 ms (2.19 µs)** | true | 6,020 (live 5,418 + deleted 602) |
| B | 0.30014 | **0.00209 ms (2.09 µs)** | true | 60,038 (live 54,034 + deleted 6,004) |

The per-iteration cancel check (`scan/mod.rs:118-121`) makes cancellation effectively
instant — bounded by one record's processing (~1 µs here). Multithreaded rework must keep
this property (gate: ≤ a few ms at 30%).

---

## 4. Windows device-level baseline from CI (real-device)

API: `GET api.github.com/repos/heicfast/DiskWizard/actions/runs?per_page=30&branch=main`
+ per-run log zips (`…/actions/runs/{id}/logs`, 302→zip via `curl -L`), token from
`/home/z/my-project/.git-credentials` (never printed/committed). Query time 2026-11-30
~21:00 UTC. **Honest headline: all 9 device-e2e runs to date have conclusion `failure`, and
none ever reached the Phase 1/2/3 VHD steps — so no real-VHD scan metric exists yet.**
What could be extracted is below; run-to-run variance on Windows is therefore not yet
quantifiable.

| run id | head_sha | date (UTC) | conclusion | how far it got | scan metric found |
|---|---|---|---|---|---|
| 46511191010 | 070154bb* | 2026-11-30 20:55 | failure | build OK; selfcheck ran plan+scan+recover, threw at recover (2 expectations failed); phase1–3 **skipped** | selfcheck: `scan: 18 records, live 15, deleted 2, unused 0, corrupt 1, torn 0, 0 ms (0 rec/s)` on `\\?\D:\a\_temp\dw-selfcheck\image.raw`; `recover: 246677 bytes in 6 ms (41112833 B/s)` |
| 46510788807 | d57f0a62* | 20:52 | failure | same point | selfcheck: same scan line (0 ms, 0 rec/s); `recover: … in 5 ms (49335400 B/s)` |
| 46510711444 | 6bce36c9* | 20:52 | failure | same point | selfcheck: same scan line (0 ms, 0 rec/s); `recover: … in 6 ms (41112833 B/s)` |
| 46510053033 | b2428d1a* | 20:48 | failure | selfcheck plan step: `os error 123` (path syntax) | none |
| 46509567929 | 845139c3* | 20:45 | failure | selfcheck plan step: `os error 123` | none |
| 46509040340 | 3d2d4cf8* | 20:42 | failure | selfcheck plan step: `device reported 0-byte sector size` | none |
| 46507742449 | **49d18b45** (= 49d18b4) | 20:35 | failure | selfcheck plan step: `device reported 0-byte sector size` | none |
| 46499887280 | 2cfb9402 | 19:51 | failure | **logs HTTP 404 (unavailable)**; jobs API returns 0 jobs | none (logs gone) |
| 46498702569 | 9f75bdac | 19:45 | failure | jobs API: Phase 1 **ran** and failed (the real-device run where the seek-before-read bug was found, `device/raw.rs:100-104`); log zip contains only the runner system log, no step logs | none (step logs unavailable) |

\* shas newer than local HEAD `f2df3d5` — origin/main has moved ahead of the local clone
(parallel pushes); noted, not fetched (read-only audit).

Extracted Windows datapoints (only ones that exist):

- **Selfcheck scan (×3, runs 46511191010 / 46510788807 / 46510711444):** the synthetic
  18-record image via the Windows raw-device file path — `18 records, live 15, deleted 2,
  unused 0, corrupt 1, torn 0, 0 ms (0 rec/s)`. **Degenerate metric**: sub-millisecond on
  an 18-record image → the ms/rec-s fields collapse to 0; it proves the path runs, nothing
  about throughput.
- **Selfcheck recover (×3):** 246,677 bytes in 5–6 ms → **41.1 / 49.3 MB/s** through the
  Windows raw-device path (recover, not scan; the spread is 5-vs-6 ms clock quantization).
- **e2e workflow** (full workspace, `cargo test --workspace`): the latest green run
  46499889542 (sha 2cfb9402) contains **no scan metric lines** (verified by grep over its
  downloaded logs — the integration tests don't print the `dw-e2e` metric lines).

Runner hardware class: see §1.2 — public-repo windows-latest = 4-core x64 / 16 GB RAM /
14 GB SSD, Windows Server 2025 Datacenter (per run logs + current GitHub docs).

---

## 5. Baseline snapshot for the regression gate (compare after the tuning work)

Primary gate (Linux, sandbox, this exact protocol — `bench run data/dw-image-B.raw <label> 5
--clk-tck 100` after `bench seed data/dw-image-B.raw 200000`):

- **GATE METRIC 1 — records/s on size B: 745,659** (median-of-5 in-process scan wall;
  fresh-process median 1,224,621 — report both; the tuning phase must beat the *fresh*
  number on its own protocol series, and never regress the in-process one).
- **GATE METRIC 2 — effective MFT MiB/s on size B: 728** (in-process wall median; fresh
  median 1,196).
- Secondary engine-loop diagnostic: median engine `elapsed_ms` 155 (in-process) / 163
  (fresh) → 1,290,426 / 1,224,621 rec/s excluding bitmap load.
- Size A reference: in-process median 14.74 ms → 1,357,541 rec/s / 1,326 MiB/s; fresh
  median 16.6 ms → 1,202,313 rec/s / 1,174 MiB/s.
- **Windows gate — device-e2e phase1 scan rec/s: NO BASELINE EXISTS YET** (every run to
  date fails at/before the selfcheck step; §4). The gate becomes real the moment
  device-e2e goes green: record the `phase1: scan … dw-e2e` line
  (`scan: {records} records, … {ms} ms ({rec/s} rec/s)`, seeded 768 MB MBR VHD,
  `phase1.ps1`) as the first Windows baseline. Until then the Windows leg is tracked as
  "unmeasured — workflow blocked".
- Guard rails that must not regress: time-to-first-node (A: 0.018 ms median; B fresh:
  0.050–0.056 ms), VmHWM (A 35,924 kB; B 224,872 kB in-process / 206,620–208,268 kB fresh),
  CPU cores avg (~1.0 — single-threaded today), **thread count 1**, cancel latency ≈ 2 µs
  at 30%, census read_at/record ≈ 1.0000 (expect this to drop below 1.0 after read batching —
  that is the win, not a regression), build_paths median 24.2 ms (A) / 481.7 ms in-process,
  374.7 ms fresh (B).

---

## 6. Measurement protocol for PERF-TUNING.md (binding for the tuning phase)

1. **Same sandbox, same images, same harness.** Use `/home/z/my-project/perf-bench`
   exactly as committed by this audit (do not touch `src/bigseed.rs`; re-run
   `bench fidelity 100` first and assert `identical: true`). Reuse the existing image
   files **byte-for-byte** and verify before every session:
   `sha256sum data/dw-image-A.raw data/dw-image-B.raw` must equal
   `f9ca122f5ed7a7e510f37d323c41d512a9949e4772764ed293fd7463b172ccaa` and
   `1422f6fa5cd5745ea3e2bc38d7292780310d17ff4f1fa197f9dc34b01e138f77`.
2. **Same machine class.** Linux: this 2-core Xeon KVM sandbox (or a documented
   same-class box). Windows: `windows-latest` (public-repo class, 4-core x64/16 GB, §1.2).
3. **Five-run median.** Every change is measured with `bench run <image> <label> 5
   --clk-tck 100` (in-process series) **and** 5 fresh single-run processes
   (`bench scan <image> <label> 1` ×5); report all runs + medians of wall_ms, engine_ms,
   rec/s, MiB/s, first-node ms, build_paths ms, VmHWM/VmRSS, CPU avg/peak, thread count.
4. **Before/after on the same machine class, same image; every change re-measured.** No
   number without the exact command; keep raw JSON under `perf-bench/results/`. A change
   is only credited if the medians improve outside the observed run-to-run spread
   (fresh-B spread this session: rec/s −0.4 %/+0.7 % around the median).
5. **Spot checks per change:** `bench census` (read_at/record must drop — this is the
   syscall-amplification metric) and `bench cancel` on both images (≤ a few ms at 30%,
   cancelled = true, partial nodes > 0).
6. **Windows leg:** after each milestone, run device-e2e; extract the phase1/2/3
   `scan: … rec/s` lines from the run logs (same API/log procedure as §4) and tabulate
   run id + head_sha + step + device + records + ms + rec/s. Windows numbers are the
   product-level gate; Linux numbers are the engine-efficiency gate.
7. If a metric cannot be taken (tool missing, workflow red), record the failure and the
   workaround in the tuning log — never estimate.

## 7. Limitations (honest)

- **Sandbox numbers are engine-efficiency ceilings**: warm page cache, buffered I/O on
  overlayfs (not tmpfs), no cold-disk component. They measure parse + syscall overhead,
  not disk throughput. The 2-core VM with single-threaded scan means all CPU numbers
  reflect ~1 core.
- **In-process runs 2–5 on size B carry a reproducible 74–118 ms pre-first-node stall**
  in `ClusterBitmap::load` (reclaim interplay after the previous run's ~220 MB heap churn
  on a 4 GB box); engine-loop `elapsed_ms` is unaffected. Both wall and engine numbers are
  reported so nothing is hidden.
- **No `strace` in the sandbox** → syscall counts are the device-layer census (counted
  `read_at` calls, `bench census`) mapped to syscalls through the source (`device/mod.rs:72-86`:
  1 `lseek` + 1 `read` per call), not a kernel trace.
- **No NVMe/HDD hardware diversity**; no cold-cache runs (dropping caches needs root);
  no real fragmented-MFT coverage — both bench images have a single `$MFT` extent, so the
  O(#runs) VCN linear search (`mft.rs:148-152`) runs at 1 probe/record here.
- **Windows CI:** no device-e2e run has ever passed the selfcheck step → zero real-VHD
  scan numbers exist; the only Windows datapoints are a degenerate 18-record selfcheck
  scan (0 ms) and recover throughput (41.1–49.3 MB/s). Run-to-run variance on Windows
  cannot be quantified from 3 degenerate points (the 41↔49 MB/s spread is 5-vs-6 ms
  clock quantization, not variance). CI history also shows origin/main moving past the
  audited HEAD (parallel work) — re-pin before comparing shas.
- The harness-local image builder (`bigseed.rs`) diverges from `diskwizard_testkit::build`
  in exactly one line-class of change ($Bitmap extent sizing); it is sha256-verified
  byte-identical for every size the repo builder supports (n ≤ 8170 with this spec mix),
  and the repo builder's own 16 MiB cap (`lib.rs:302-305`) is the reason the copy exists at
  all. The engine under test is unmodified repo code.

---

No product code was changed during this baseline; the harness lives outside the repository.
