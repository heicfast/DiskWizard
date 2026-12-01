# BASELINE — versioning + regression-gate strategy for the benchmark suite (agent F, Phase 0)

Sheet owner: the benchmarking session (worklog/session-benchmarking-prompt.md, Task 6). This
sheet specifies (1) the exact shape of the committed performance baseline
`tests/bench/baseline.json`, (2) how that file is produced and reviewed, (3) the comparison
algorithm that turns it into a pass/fail gate, (4) the noise policy for GitHub-hosted
runners, (5) the update/changelog procedure, (6) baseline versioning, (7) anti-gaming rules,
and (8) how the three new bench workflows divide labor against the four existing ones.

- **Tree audited:** `b27fb7e` (local HEAD, branch `main`). All `file:line` citations are
  against this tree unless the source doc pins its own older tree (PERF-BASELINE.md pins
  `f2df3d5` at PERF-BASELINE.md:4-5; CORE-STATE.md pins `49d18b4+845139c` at
  CORE-STATE.md:1) — where the two disagree I cite the line I re-verified at `b27fb7e`.
- **Date:** 2026-12-01.
- **Relation to prior art:** PERF-BASELINE.md is the *audit snapshot* — one-time measured
  numbers on the audit sandbox (PERF-BASELINE.md:399: "the harness lives outside the
  repository"). `tests/bench/baseline.json` is the *living artifact* the CI gate consumes.
  This sheet is the spec PRODUCTION-PLAN.md item 23 calls for ("regression gate in CI with
  a committed baseline + tolerance for runner variance", PRODUCTION-PLAN.md:72; W4 repeats
  it at PRODUCTION-PLAN.md:91). The production session explicitly defers benchmarking to
  this session (PRODUCTION-PLAN.md:100-101), and the core-support session keeps off this
  plate ("anything on the concurrent benchmarking session's plates (benchmarks, VHDX
  scenarios, reference-tool comparison) — coordinate via fetch+rebase, never force-push",
  CORE-SUPPORT-PLAN.md:55).

## 0. What exists today vs. what this sheet specifies (honest status)

Exists at `b27fb7e` (all verified):

- Four workflows only: `ci.yml` (fmt/clippy/test/build/deny on Linux + Windows,
  ci.yml:9-36), `e2e.yml` (full-workspace Windows build + UI, e2e.yml:10-54), `device-e2e.yml`
  (real-VHD phases 1–3, device-e2e.yml:9-52), `fuzz.yml` (60 s parser smoke, fuzz.yml:9-25).
  **No bench-*.yml exists yet** — the three workflows named in §8 are to be built by this
  session on the existing job skeletons.
- The measurement binary `dw-e2e` (test-only, "never shipped", dw-e2e.rs:1) with a stable
  result-JSON shape (§1.4) and a meaningful exit-code contract (dw-e2e.rs:18).
- Real-VHD scenario scripts: selfcheck.ps1 (raw-path guard, selfcheck.ps1:1-5), phase1.ps1
  (MBR, deletions, manifest ground truth, phase1.ps1:1-4), phase2.ps1 (GPT + record
  corruption, phase2.ps1:1-4), phase3.ps1 (quick format, "no phantom files, an honest
  near-empty result", phase3.ps1:1-4).
- Measured prior numbers: PERF-BASELINE.md §3 (Linux engine ceiling, e.g. 745,659 rec/s
  in-process / 1,224,621 fresh on size B, PERF-BASELINE.md:316-321) and §4 (Windows: "no
  real-VHD scan metric exists yet", PERF-BASELINE.md:273-275, 325-330).

Does **not** exist yet (each verified absent at `b27fb7e`):

- `tests/bench/` (no `tests/` directory at the repo root at all).
- `worklog/METRICS.md` — therefore §3's thresholds are stated as **defaults** that must be
  reconciled with METRICS.md tolerances when that sheet lands at consolidation (§3.2).
- `docs/BENCHMARKS.md` (docs/ holds only ADR/, LICENSING-ARCHITECTURE.md, ROADMAP.md,
  WINDOWS-API.md today).
- Any IPC-level benchmark harness: CORE-STATE.md documents what the IPC layer does
  (four-stage machine, CORE-STATE.md:11-18) but nothing measures it; the `diskwizard_ipc`
  subject in the schema below is a slot this session fills.

Two known blockers that shape the first baseline, both already on the production plan:
the testkit builder caps volumes at 16 MiB (8-cluster `$Bitmap`, asserted at
`crates/diskwizard-testkit/src/lib.rs:302-305`, PERF-BASELINE.md:64-74) — fixed as D-K
before the large-image scenarios (PRODUCTION-PLAN.md:73-74); and the Windows device leg
becomes measurable only when device-e2e is green (PERF-BASELINE.md:325-330; HEAD b27fb7e
is the "last two phase-1 failure classes root-caused" commit, git log b27fb7e).

---

## 1. The baseline file — `tests/bench/baseline.json`

### 1.1 Exact schema (normative)

```json
{
  "schema_version": 1,
  "baseline_id": "v1.0.0",
  "created_at": "2026-12-08T03:12:44Z",
  "commit": "<full 40-hex sha of the commit the numbers were measured on>",
  "provenance": {
    "workflow": "bench-full.yml",
    "run_id": 46530123456,
    "run_url": "https://github.com/heicfast/DiskWizard/actions/runs/46530123456",
    "artifacts": [
      "bench-raw-ci.windows-vhd-mbr-768",
      "bench-raw-full.linux-image-b-200k",
      "bench-env-capture"
    ],
    "review_pr": 118,
    "reviewer": "<github login of the approving human>"
  },
  "runner_env": {
    "github_runner": "windows-latest",
    "runner_image": "windows-2025-vs2026",
    "os": "Windows Server 2025 Datacenter 10.0.26100",
    "cpu_model": "<captured CPU model string, e.g. from Win32_Processor / /proc/cpuinfo>",
    "cores": 4,
    "ram_gb": 16,
    "storage_class": "ssd",
    "toolchain": "rustc 1.100.1 (repo pin, rust-toolchain.toml)"
  },
  "scenarios": {
    "<scenario-id>": {
      "diskwizard_cli": {
        "<metric>": { "value": 97.1, "unit": "percent", "n_runs": 5, "date": "2026-12-08" }
      },
      "diskwizard_ipc": { "<metric>": { "value": 0, "unit": "ms", "n_runs": 5, "date": "2026-12-08" } },
      "references": {
        "<tool>": { "<metric>": { "value": 0, "unit": "rec/s", "n_runs": 5, "date": "2026-12-08" } }
      }
    }
  }
}
```

The example values above are **illustrative only** — no number in this sheet is a
measurement; every real value is written by a run (§2). The shape is the required audit-brief
skeleton (`schema_version`, `baseline_id`, `created_at`, `commit`, `runner_env`,
`scenarios`) **plus one added top-level object `provenance`**, because the brief itself
requires "run URL + artifact names recorded in the JSON" (§2 of the brief) and the skeleton
has nowhere else to put them. `provenance` is therefore normative, not optional.

### 1.2 Field definitions and why each exists (reproducibility)

| Field | Type | Why it exists |
|---|---|---|
| `schema_version` | int, `1` | Version of the *file layout* itself. Bumped only when this JSON's shape changes (a field added/renamed at the top level or in a metric node). Distinct from `baseline_id`: layout vs. content. A gate that sees an unknown `schema_version` exits 2 (harness error, §3.6), never silently mis-compares. |
| `baseline_id` | string `"v{major}.{{minor}}.{patch}"` | The baseline **version** of §6 — this one string is what `BASELINE-CHANGELOG.md` keys entries by and what the commit message `bench(baseline): v<version> — …` names. Identity and version are the same object: every change to the file bumps it (§6), so every id is unique in history. |
| `created_at` | ISO-8601 UTC timestamp | When the producing run finished. Together with `commit` and `run_url`, any number can be traced to a moment, a tree, and a log. |
| `commit` | full 40-hex sha | **Which commit produced the numbers.** The single most important reproducibility field: `git checkout <commit>` + the recorded scenario scripts must reproduce the measurement protocol. Short shas are forbidden (PERF-BASELINE.md:290-292 documents exactly the ambiguity that parallel pushes cause with 7-hex prefixes). |
| `provenance.run_url` / `run_id` | URL / int | The GitHub Actions run that measured it — the run log is the primary evidence (PERF-BASELINE.md's own §4 procedure pulls per-run log archives, PERF-BASELINE.md:269-274; the baseline bakes the link in so nobody has to reconstruct it). |
| `provenance.artifacts` | array of artifact names | The run's uploaded raw artifacts (§2.3). The baseline file holds medians; the artifacts hold every repetition. Anyone auditing a number downloads the artifact, not just the summary. |
| `provenance.review_pr` / `reviewer` | int / string | The PR that landed this baseline and the human who approved it (§5: never a direct push). Makes "who signed off on this number" a queryable field, not a git-archaeology exercise. |
| `runner_env.*` | object | **On what runner generation the numbers were produced.** `cpu_model` + `cores` are the anti-gaming keys (§7: a degraded runner generation is detected by exactly this pair). `runner_image` records the moving `windows-latest` alias resolution — GitHub re-points it (the audit recorded `windows-2025-vs2026`, runner 2.338.2, Azure eastus2, PERF-BASELINE.md:33-34), so the alias alone is not a stable identity. `github_runner`+`runner_image`+`cpu_model`+`cores` together answer "same machine class?" (PERF-BASELINE.md §1.2: public-repo windows-latest = 4-core/16 GB/14 GB SSD, PERF-BASELINE.md:37-44; the sandbox's 2-core Xeon KVM class at PERF-BASELINE.md:18-24 is a *different* class and its numbers never enter this file). `toolchain` pins the compiler (repo pins rust-toolchain.toml; PERF-BASELINE.md:25-26 measured on the pin, rustc 1.100.1). |
| `scenarios.<id>.diskwizard_cli` | metric map | The product measured through the CLI harness (`dw-e2e` + the in-repo bench runner): the engine numbers. |
| `scenarios.<id>.diskwizard_ipc` | metric map | The product measured through the IPC/Tauri bridge (scan wall through `run_scan`, stage cadence, event latency — the surface CORE-STATE.md:11-18 documents and nothing measures today). Slot exists from schema v1 so adding it later is a *minor* bump (§6), not a schema change. |
| `scenarios.<id>.references.<tool>` | metric map | Third-party reference numbers (ntfs-recover, mft-rescue, sleuthkit, session-benchmarking-prompt.md:10-13). Comparison context for humans; **never gated** (§3.3) — DiskWizard's pass/fail is not a third party's property. |
| metric node `{value, unit, n_runs, date}` | object | `value` = **median** of the `n_runs` repetitions (median, not best-of: §7). `unit` = the exact unit string from the metric vocabulary (§1.5) — units are recorded, never implied, because rec/s vs MiB/s vs B/s confusions are how gates lie. `n_runs` = how many repetitions produced the median (PROD-protocol: five-run median, PERF-BASELINE.md:352-354). `date` = measurement date (ISO-8601, UTC). |

Deliberately **absent** from the file: thresholds/tolerances. They are gate *policy*, not
measurement, and live in the gate config (§3.2, §4) — a baseline is a pure record of what
was measured, so changing gate policy never masquerades as a baseline change (§6 note).

### 1.3 Scenario registry (initial; ids are normative)

Scenario ids carry their tier as a prefix — `ci.` runs on every push to main,
`full.` runs only in bench-full — because the brief requires both a fast regression gate
(§8) and full-matrix-only baseline updates (§7). The tier is part of the committed
baseline (the id itself), so which scenarios a gate run covers is decided in review, never
at invocation time (§7.3).

| scenario id | definition | status at b27fb7e |
|---|---|---|
| `ci.windows-vhd-mbr-768` | device-e2e phase 1: 768 MB MBR VHD, seed + permanent/recycle/folder deletions, raw-device scan + byte-identical recovery (device-e2e.yml:30-34; phase1.ps1:1-4) | runnable once device-e2e is green (PERF-BASELINE.md:325-330) |
| `ci.windows-vhd-gpt-512` | device-e2e phase 2: 512 MB GPT VHD, engine-located MFT record corruption, survivor recovery (device-e2e.yml:35-39; phase2.ps1:1-4, 20-21) | same |
| `ci.windows-vhd-quickformat` | device-e2e phase 3: quick format → clean rescan, zero phantom files (device-e2e.yml:40-44; phase3.ps1:1-4, 19) | same |
| `ci.linux-image-a-20k` | PERF-BASELINE size A spec: 20,009 spec files / 20,016 MFT records / 41 MB image (PERF-BASELINE.md:95-123), the 9-file realism prefix of `crates/diskwizard-core/tests/seeded_image.rs:15-27` + 20k generated | needs D-K (testkit 16 MiB cap, lib.rs:302-305) or the harness-local builder of PERF-BASELINE.md:48-74 |
| `full.linux-image-b-200k` | size B: 200,016 records / 195.3 MiB MFT / 409 MB image (PERF-BASELINE.md:104-123) | same, extended tier only (runtime) |
| `full.windows-reference-tools` | reference-tool runs (fls/icat, ntfs-recover, mft-rescue) on the same VHDs | to be built (session prompt, session-benchmarking-prompt.md:10-13) |

A scenario that cannot run yet is simply **absent** from `scenarios` — the first baseline
honestly contains only what a green run measured ("unmeasured — workflow blocked" is the
PERF-BASELINE.md:330 convention for the doc, and absence-from-JSON is the machine-readable
equivalent). Adding a scenario later is a **major** bump (§6) so it can never slip in
silently.

### 1.4 Metric vocabulary (names are normative; sources are the dw-e2e JSON shapes)

Every metric name below maps to a field the harness can actually produce — the JSON shapes
are already stable in `crates/diskwizard-testkit/src/bin/dw-e2e.rs`:

- Scan output `ScanOut` = `{volume: VolumeInfo, summary: ScanSummary, scan_ms,
  records_per_sec, nodes: Vec<NodeOut>}` (dw-e2e.rs:101-108); `records_per_sec` is
  `total_records / (scan_ms/1000)`, and **degenerates to 0.0 when scan_ms == 0**
  (dw-e2e.rs:327-331) — sub-millisecond images produce a 0 (the 18-record selfcheck scans
  measured "0 ms (0 rec/s)", PERF-BASELINE.md:296-299), so the gate treats `scan_ms == 0`
  as "not a throughput measurement" rather than a zero (§3.5).
- Recovery output `RecoverResults` = `{volume, scan, scan_ms, entries, ok, failed,
  recovered_bytes, recovery_ms, throughput_bytes_per_sec}` (dw-e2e.rs:404-415), per-entry
  `EntryResult {path, expect, outcome, node_path, sha256_match, size_match,
  recovered_bytes, ms, note}` (dw-e2e.rs:391-402); `ok`/`failed` counted from outcomes
  (dw-e2e.rs:615-616).
- Node confidence is the lowercase string of the engine's `Confidence`
  {High, Medium, Low} (scan/mod.rs:50-54) via dw-e2e.rs:169-171; the manifest is the
  ground truth ("SHA-256 measured after writing, never assumed", phase1.ps1:3-4).

| metric name | unit | class (§3.2) | computed from |
|---|---|---|---|
| `scan_records_per_sec` | rec/s | throughput | ScanOut.records_per_sec (dw-e2e.rs:106) |
| `scan_ms` | ms | latency | ScanOut.scan_ms (dw-e2e.rs:105) — wall around `quick_scan` incl. bitmap load, same definition as PERF-BASELINE.md:194-197 |
| `recovery_bytes_per_sec` | B/s | throughput | RecoverResults.throughput_bytes_per_sec (dw-e2e.rs:414) |
| `recovery_ms` | ms | latency | RecoverResults.recovery_ms (dw-e2e.rs:413) |
| `recall_deleted` | percent | recall | `ok / manifest entries with expect in {deleted, recycle}` (RecoverResults.ok/failed, dw-e2e.rs:411-412) |
| `precision_no_phantom` | percent | precision | `1 − phantom/total` — phase 3's zero-phantom contract (phase3.ps1:1-4) generalized to every scenario |
| `content_integrity` | percent | integrity | share of recovered entries with `sha256_match` (EntryResult.sha256_match, dw-e2e.rs:397) — byte-for-byte identity, the device-e2e standard (device-e2e.yml:13-17) |
| `grade_high_recoverability`, `grade_medium_recoverability`, `grade_low_recoverability` | percent | calibration | per grade: share of nodes in that grade (NodeOut.confidence, dw-e2e.rs:96) whose entry outcome == ok — computed by the harness from dw-e2e JSON (the product computes per-grade totals nowhere, CORE-STATE.md:80) |
| `peak_rss_bytes` / `vmhwm_bytes` | bytes | memory | harness capture of the child process (PERF-BASELINE.md:215, 248 — Linux `/proc` today; Windows capture is bench-suite work, honest slot) |
| `cancel_latency_ms` | ms | latency | reserved: measured today only by the out-of-repo harness (PERF-BASELINE.md:255-263, ≈2 µs); dw-e2e has no cancel command (dw-e2e.rs:11-16) |
| `scan_records`, `n_files` | count | sanity (not gated) | ScanSummary.total_records (scan/mod.rs:71-80) — constants of the fixture; a change means the *fixture* changed, which is a methodology event (§6), not a perf delta |

The engine's own `ScanSummary {total_records, live, deleted, corrupt, unused, torn,
cancelled, elapsed_ms}` (scan/mod.rs:71-80; CORE-STATE.md:9 recorded it at :65-75 on its
older tree) is carried through in the raw artifacts for diagnosis; only the vocabulary
above is gated.

### 1.5 Why one file, in-repo, at that path

The baseline must be **committed**, because the gate's whole point is comparing a run
against a version-controlled expectation (PRODUCTION-PLAN.md:91: "CI regression gate with
committed baseline + tolerance"). `tests/bench/` co-locates it with the bench suite this
session builds (scenario runner + gate), so the measurement, the expectation, and the
policy that binds them live in one reviewable directory. Raw repetitions never enter the
repo — they are run artifacts (§2.3), linked from `provenance`.

---

## 2. How the baseline is produced

### 2.1 Producing workflow: `bench-full.yml`, on main

`bench-full.yml` (to be built; scheduled nightly on `main` + `workflow_dispatch`) runs the
**full matrix**: every scenario in the registry (§1.3, both tiers) × **N=5 repetitions**
(five-run median is the binding protocol, PERF-BASELINE.md:352-354) × subjects
(`diskwizard_cli`, and `diskwizard_ipc` once its harness exists) × reference tools on the
`full.` tier. It runs on the same commit of `main` it will record — the workflow checks
out `main`, benches, and proposes.

Job structure inherits the existing skeletons (this is how the current four workflows
"host" the bench jobs):

- **Windows bench jobs** clone the `windows-device-e2e` job shape (device-e2e.yml:9-52):
  `runs-on: windows-latest` (:19), explicit `rustup component add` (:25, the minimal-profile
  lesson from run 46481561215, device-e2e.yml:23-25), `cargo build --release -p
  diskwizard-testkit` (:26-27), phase scripts invoked with `-ResultsDir` (:30-44), and
  `actions/upload-artifact@v4` with `if: always()` (:45-52) — the always-upload rule is
  repo doctrine ("a failed phase uploads its scan.json/results.json — the failure evidence
  is the next session's first input", device-e2e.yml:46-48) and is kept for bench runs:
  a failed measurement still uploads its partial results and its env capture.
- **Linux bench jobs** clone the `ci.linux` / `fuzz.smoke` shape (`runs-on: ubuntu-latest`,
  ci.yml:10, fuzz.yml:11) and run the image-file scenarios (§1.3) — the dw-e2e image path
  (dw-e2e.rs:36-44) is the dev vehicle and the Linux engine-efficiency leg.
- **A final `metrics` job** (`needs:` all bench jobs) downloads every artifact, captures
  the runner environment, computes medians, and assembles the candidate baseline.json —
  this job never runs benchmarks itself; it only aggregates, so a number in the file always
  traces to an upstream artifact.

### 2.2 Human review: a PR, never a direct push

The `metrics` job writes the candidate baseline as a **workflow artifact** and opens **one
pull request** against `main` containing `tests/bench/baseline.json` +
`tests/bench/BASELINE-CHANGELOG.md` (§5) in a single commit (§6). It never commits to
`main` itself. Rationale: every number the gate will enforce for weeks was produced by one
unattended run on rented hardware (§4); a human approving the diff is the only step that
distinguishes a baseline from a lucky sample. The repo's session rules already require
reviewed, evidence-carrying commits (PRODUCTION-PLAN.md:94-96: "every measurement on the
same image/harness with run IDs; push per coherent unit"), and PRODUCTION-PLAN.md's own W0
gate ("nothing else lands on a red main", PRODUCTION-PLAN.md:37, 87) presumes main is
curated — a benchmark robot auto-pushing to main would break that discipline.

Mechanics: the PR is opened with `gh pr create` from the `metrics` job using the
workflow's `GITHUB_TOKEN`; that job's `permissions` block needs `contents: write` +
`pull-requests: write` — a deliberate, documented delta from the four existing workflows,
which all pin `permissions: contents: read` (ci.yml:6-7, e2e.yml:7-8, device-e2e.yml:7-8,
fuzz.yml:7-8). The write scope is granted **only** to the PR-creating job, never to the
bench jobs.

PR body (written by the `metrics` job, machine-generated):
- the full gate-diff table (§3.6 markdown table) old → new, per metric;
- the env comparison run vs. current baseline (`runner_env` side by side);
- the run URL, artifact names, and the proposed `baseline_id` bump (§6);
- scenario coverage list (must be 100% of the registry, §7.2).

A reviewer merges ⇒ baseline vN lands in one commit; closes the PR without merging ⇒ the
candidate evaporates (nothing was written to main). A PR whose diff is empty (no metric
moved beyond thresholds) is auto-closed by the job: **no no-op baseline churn**.

### 2.3 Artifacts linked from the JSON

Each bench job uploads (always, per device-e2e.yml:48):

- `bench-raw-<scenario-id>` — every repetition's raw dw-e2e outputs verbatim
  (`scan.json`, `results.json`, `manifest.json` — phase1.ps1:20-23 names; phase2 adds
  `scan-before/after-corruption.json`, phase2.ps1:20-21; phase3 writes
  `scan-after-format.json`, phase3.ps1:19) plus the per-run metric lines the job log
  prints (the `scan: … rec/s` line, dw-e2e.rs:353-364; the `recover: … B/s` line,
  dw-e2e.rs:634-636).
- `bench-env-capture` — the runner environment as JSON (cpu model, cores, RAM, runner
  image, toolchain — the fields of `runner_env`), one file per bench job. This artifact is
  what the gate and the updater read for §7.1, and what future audits replay
  (PERF-BASELINE.md §1.2's method — pulling `system.txt` from run-log archives,
  PERF-BASELINE.md:30-34 — becomes unnecessary: the capture is first-class).
- `baseline-candidate-v<version>` — the assembled baseline.json (from the `metrics` job).

All three names are recorded in `provenance.artifacts`, and `provenance.run_url` +
`run_id` point at the run (§1.2). Retention: raw artifacts follow the repo's existing
default; the baseline file itself is the durable record — which is exactly why it must
carry the links (artifacts expire, `run_url` does not).

### 2.4 The first baseline (v1.0.0)

`v1.0.0` is written by the **first green bench-full run** and contains only scenarios that
actually ran (§1.3 status column). Two honest constraints on it:

- The Windows device scenarios enter only when device-e2e phases pass — PERF-BASELINE.md
  is explicit that "NO BASELINE EXISTS YET" for real-VHD scan throughput
  (PERF-BASELINE.md:325-330) and that all 9 runs to date failed before the phases
  (PERF-BASELINE.md:276-288); the first green phase-1 `scan: … rec/s` line is the first
  Windows baseline number (PERF-BASELINE.md:327-329).
- PERF-BASELINE.md's sandbox numbers (745,659 rec/s etc., PERF-BASELINE.md:316-321) are
  **prior reference, not baseline content**: they were measured on a 2-core Xeon KVM
  sandbox (PERF-BASELINE.md:18-24), a different machine class from GitHub's 4-core/16 GB
  runners (PERF-BASELINE.md:37-44). Mixing classes in one file is what `runner_env`
  exists to prevent. They serve as the plausibility check when v1.0.0's runner numbers
  land (same order of magnitude, single-threaded scan — PERF-BASELINE.md:248-253).

---

## 3. The regression gate

### 3.1 Where it runs

`bench-regression.yml` (to be built) triggers **on every push to `main`** (the same
trigger as all four existing workflows: ci.yml:3-4, e2e.yml:3-4, device-e2e.yml:3-4,
fuzz.yml:3-4), runs the **`ci.` tier** of scenarios × N=3 repetitions (fast feedback; the
phase VHDs are sized for CI — 768/512 MB within device-e2e.yml:20's 45-minute timeout),
then a `gate` job (`needs:` the bench jobs) downloads the artifacts, loads
`tests/bench/baseline.json` **from the repo checkout** (never from an artifact — §7.4),
compares, and enforces the exit contract (§3.6). Gate logic lives in
`scripts/bench/gate.py` (the repo already keeps dev scripts under `scripts/dev/`,
e.g. `scripts/dev/check-windows.sh` referenced at PRODUCTION-PLAN.md:21).

### 3.2 Thresholds (defaults — reconcile with METRICS.md at consolidation)

> **Cross-check: `worklog/METRICS.md` does not exist at b27fb7e (verified).** The table
> below is therefore the **default** tolerance set for this sheet, and it is a named
> consolidation TODO: when METRICS.md lands, its per-metric tolerances must be reconciled
> with this table and the surviving values recorded as a gate-config change (§5 note,
> §6). Until then these defaults are binding.

| class | metrics (§1.4) | direction | FAIL condition |
|---|---|---|---|
| recall / precision / content-integrity | `recall_deleted`, `precision_no_phantom`, `content_integrity` | higher is better | **absolute drop > 0.5 percentage points** |
| throughput | `scan_records_per_sec`, `recovery_bytes_per_sec` | higher is better | **relative degradation > 10%** |
| latency | `scan_ms`, `recovery_ms`, `cancel_latency_ms` | lower is better | **relative increase > 10%** |
| memory | `peak_rss_bytes`, `vmhwm_bytes` | lower is better | **relative increase > 5%** |
| calibration | `grade_high/medium/low_recoverability` | higher is better | **any grade whose actual-recoverability drops > 5 percentage points absolute** |
| sanity | `scan_records`, `n_files` | — | never fails the gate; a delta is reported and means the fixture changed (→ §6 methodology event) |

Rationale for the split, so the numbers are not magic: correctness metrics on seeded,
deterministic fixtures are (near-)deterministic — the manifest is ground truth
(phase1.ps1:3-4) and sha256 verification is exact (dw-e2e.rs:397, 525-536) — so 0.5 pp is
already generous noise headroom, and a real drop that size is a lost file class. Time and
memory on hosted runners are noisy (§4), hence 10%/5%. Calibration grades get 5 pp because
grading is a heuristic (bitmap free-ratio thresholds, scan/mod.rs:299-332 per
CORE-STATE.md:24) whose drift must be visible before it silently re-labels whole grades —
and note the current grade semantics are known-imperfect (live zero-byte files grade
`poor`, CORE-STATE.md:156), which is precisely why the grade→outcome join is measured
rather than trusted.

### 3.3 Comparison algorithm (exact, per metric)

For each scenario in `baseline.scenarios` whose id is in the gate's scope (tier `ci.` for
bench-regression; the full registry for bench-full's review diff), for each subject in
`{diskwizard_cli, diskwizard_ipc}`, for each metric in the baseline's metric map:

1. **Fetch the run's samples.** The run must contain `N ≥ 3` repetitions for
   bench-regression (`N = 5` for bench-full). Fewer than the declared N → the gate exits
   **2** (harness error, §3.6): an under-sampled run is not evidence.
2. **Missing-metric handling (asymmetric, on purpose):**
   - metric in run, **absent** from baseline → status `new`: **record, do not fail.** The
     value goes into the run's diff JSON and into the next baseline-update PR (a `minor`
     bump, §6). A new capability never blocks main.
   - metric in baseline, **absent** from an in-scope run → status `missing`: **FAIL.**
     That is a lost capability, not a noise event: the suite could not produce a number
     it used to produce (harness regression, scenario script broken, or the product
     dropped the path). The gate's job is to make that disappearance loud. (`scan_ms ==
     0` on a degenerate image is the documented trap here — dw-e2e.rs:327-331 — so the
     harness marks such runs `degenerate: true` and the gate reports `missing` with the
     reason instead of comparing against 0.)
3. **Aggregate: median of the N repetitions** (`n`-of-`m` rule). Median, not mean (one
   straggler — the reproducible 74–118 ms pre-first-node stall on in-process size-B runs,
   PERF-BASELINE.md:234-241 — must not drag a pass into a fail), not best-of (that is
   cherry-picking, §7.5). All N raw values stay in the artifact.
4. **Compute the delta by class:**
   - percent-unit classes (recall/precision/integrity, calibration): `delta_abs_pp =
     run − baseline` (in percentage points); fail iff `delta_abs_pp < −0.5` (or `< −5`
     for calibration grades).
   - ratio classes (throughput/latency/memory): `delta_rel = (run − baseline) /
     baseline`; fail iff `delta_rel < −0.10` (throughput) or `> +0.10` (latency) / `>
     +0.05` (memory).
   - units must match the baseline's `unit` string exactly; a unit mismatch is exit **2**
     (harness error), never an implicit conversion — rec/s vs B/s vs MiB/s confusions are
     exactly what recorded units (§1.2) exist to kill.
5. **Status per metric:** `pass` / `fail` / `new` / `missing` / `inconclusive-env` (§4.3)
   / `not-gated` (sanity class, references).
6. **Verdict:** `fail` iff any metric is `fail` or `missing` in scope; else `pass`.
   References (`references.*`) are compared for the record and rendered in the table, but
   never set the verdict: the gate enforces DiskWizard against DiskWizard.
   Scenario-skipping is impossible: the scope is the committed scenario-id set (§1.3);
   there is no CLI flag to exclude a scenario or metric from a gate run (§7.3).

### 3.4 What the gate compares against

Always the **committed** `tests/bench/baseline.json` at the pushed commit's checkout. The
gate never compares a run against a run, and never reads a baseline from an artifact or
from the workflow's own branch state (§7.4) — the expectation must be exactly what main
approved.

### 3.5 Degenerate and unmeasurable metrics

`scan_ms == 0` → `degenerate` (dw-e2e.rs:327-331; the 18-record selfcheck, PERF-BASELINE.md:296-299).
A metric the harness cannot capture on a platform (Windows memory today, §1.4) is simply
not recorded — and therefore not in the baseline — so it cannot fail the missing-rule
retroactively; recording it later is a `minor` bump. The protocol rule is PERF-BASELINE's:
"record the failure and the workaround … never estimate" (PERF-BASELINE.md:366-367).

### 3.6 Exit-code contract and outputs

The gate job exits:

- **0** — verdict `pass` (every in-scope metric `pass` or `new`; `new` metrics are listed
  but never fail a run);
- **1** — verdict `fail` (any in-scope metric `fail` or `missing`): the workflow run goes
  red, main is broken by contract — the repo already operates "nothing lands on a red
  main" (PRODUCTION-PLAN.md:37, 87, 96);
- **2** — harness error: unreadable baseline, unknown `schema_version`, unit mismatch,
   under-sampled run, missing env capture, gate-config inconsistency. A broken ruler must
   not be reported as a broken product (mirrors dw-e2e's own contract: "0 on success; 1
   on any failed expectation; 2 on usage/IO error", dw-e2e.rs:18).

Outputs, always, on every verdict:

1. **Machine-readable diff JSON** — uploaded as artifact `gate-diff.json` and printed:

```json
{
  "gate_version": 1,
  "baseline_id": "v1.0.1",
  "baseline_commit": "<sha>",
  "run_id": 46530199999,
  "run_commit": "<sha>",
  "scope": "ci",
  "attempt": 1,
  "env_match": true,
  "verdict": "pass",
  "results": [
    {
      "scenario": "ci.windows-vhd-mbr-768",
      "subject": "diskwizard_cli",
      "metric": "recall_deleted",
      "unit": "percent",
      "baseline": 97.1, "run": 96.9, "n_runs": 3,
      "delta_abs": -0.2, "delta_rel_pct": -0.21,
      "class": "recall", "direction": "higher",
      "threshold": { "kind": "abs_pp", "value": 0.5 },
      "status": "pass"
    }
  ],
  "summary": { "total": 42, "pass": 40, "fail": 0, "new": 1, "missing": 0, "inconclusive_env": 0, "not_gated": 1 }
}
```

   Every in-scope metric appears in `results` — passes included (§7.3: the diff is the
   anti-cherry-picking record). `status` ∈ {`pass`, `fail`, `new`, `missing`,
   `inconclusive-env`, `not-gated`, `degenerate`}.
2. **Human markdown table** — written to `$GITHUB_STEP_SUMMARY` and echoed in the log:

```markdown
| scenario | subject | metric | baseline | run | Δ | threshold | status |
|---|---|---|---|---|---|---|---|
| ci.windows-vhd-mbr-768 | diskwizard_cli | recall_deleted | 97.1% | 96.9% | −0.2 pp | > 0.5 pp drop | pass |
```

   Δ is rendered in the metric's own unit (pp for percent-classes, % for ratio-classes)
   so a human never re-derives it.

---

## 4. Noise policy (GitHub-hosted runner variance)

The problem is real and documented in this repo's own audit: hosted runners are a rented
machine class (windows-latest = 4-core/16 GB for public repos, PERF-BASELINE.md:37-44)
whose `latest` alias re-points over time (windows-2025-vs2026 recorded at
PERF-BASELINE.md:33-34); Windows run-to-run variance is **not yet quantifiable**
(PERF-BASELINE.md:387-390: only 3 degenerate datapoints exist; the 41.1↔49.3 MB/s spread
is 5-vs-6 ms clock quantization, PERF-BASELINE.md:301-303); the Linux sandbox spread on
fresh-process size-B scans was −0.4%/+0.7% around the median (PERF-BASELINE.md:243-245).
The policy, in order of application:

1. **Median over N runs** (§3.3 step 3): N=5 on bench-full, N=3 on bench-regression. The
   median kills single-straggler outliers without hiding a real shift (PERF-BASELINE.md's
   own protocol: "Five-run median", PERF-BASELINE.md:352-354).
2. **Wider thresholds for time/memory than correctness** (§3.2): time/memory get 10%/5%
   relative headroom; correctness gets 0.5 pp absolute — because on deterministic seeded
   fixtures there is no noise to absorb, while a 10% wall-time swing on a shared runner is
   plausible even with medians. The per-metric tolerance table is the machine-readable
   form of this (it is the gate config's `threshold` block, rendered in every diff row).
3. **Environment match before comparison** (§4.3 / §7.1): the gate reads the run's
   `bench-env-capture` and compares it to `baseline.runner_env`. Same cpu model, cores,
   and runner image → compare normally.
4. **rerun-policy (single, fresh, full):** a `fail` verdict whose failing metrics are
   **all in the time/memory classes** triggers exactly **one** automatic re-run of the
   failed scenarios' bench jobs on a fresh runner (re-dispatch; a new machine, not a
   cache-warm repeat). The gate then evaluates attempt 2 and the final verdict is
   attempt 2's. Both attempts are recorded in `gate-diff.json` (`attempt: 2`, and the
   attempt-1 rows preserved under `results` with their statuses) — the retry is visible,
   not a quiet re-roll. Rules that keep the retry honest:
   - **correctness-class failures are never retried away** — recall/integrity/calibration
     are deterministic on seeded fixtures (manifest ground truth, phase1.ps1:3-4); a
     failed recall is a bug, not weather. Retrying it until green would be gaming.
   - the re-run is the **whole scenario** (all its metrics, all repetitions), never just
     the failing metric (§7.3).
   - one retry, ever, per gate run; a second failure is the verdict.
   - humans may also trigger it manually (`workflow_dispatch` with `rerun-of: <run_id>`),
     recorded the same way.
5. **No threshold loosening inside a run:** tolerances are fixed in the committed gate
   config for the duration of a comparison; widening them mid-run would be indistinguishable
   from disabling the gate. Changes to the tolerance table are PR-reviewed and changelog-
   noted (§5).

### 4.3 Environment drift (inconclusive, not silently failed)

If `bench-env-capture` differs from `baseline.runner_env` (different cpu model, fewer
cores, different runner image):

- **Correctness metrics still gate** (recall/integrity/calibration are env-independent).
- **Time/memory metrics** for that comparison get status `inconclusive-env` — reported in
  the table, not counted as `fail` (a slower runner generation would otherwise redden
  main for no code change at all). The verdict becomes `fail` only if correctness failed;
  otherwise `pass` with the inconclusive rows flagged for follow-up.
- The resolution is a **fresh bench-full on the new environment** producing a
  baseline-update PR (same commit → `patch` bump with reason "runner environment drift",
  §6), after which comparisons are apples-to-apples again.
- **Baseline updates are refused outright from a mismatched/degraded environment run**
  (§7.1) — drift must never be laundered into the baseline via the update path.

---

## 5. Update procedure

### 5.1 `tests/bench/BASELINE-CHANGELOG.md` entry format (normative)

One entry per baseline version, newest first; every changed metric is a row. All six
required fields per row — old value, new value, delta, reason, run link, reviewer:

```markdown
## v1.0.1 — 2026-12-10 — run 46530123456 — PR #121

| scenario | subject | metric | old | new | delta | reason |
|---|---|---|---|---|---|---|
| ci.windows-vhd-mbr-768 | diskwizard_cli | scan_records_per_sec | 51234.0 | 44100.0 | −13.9% | accepted-regression: deep-scan grading re-walks freed records (PR #119); sign-off @<reviewer> |
| ci.windows-vhd-mbr-768 | diskwizard_cli | grade_medium_recoverability | 88.0 | 91.4 | +3.4 pp | same change — fewer false Medium grades (PR #119) |

- run: https://github.com/heicfast/DiskWizard/actions/runs/46530123456
- artifacts: bench-raw-ci.windows-vhd-mbr-768, bench-env-capture, baseline-candidate-v1.0.1
- kind: accepted-regression | re-measure | metric-added | structural
- baseline: v1.0.0 → v1.0.1 (patch; values only)
- reviewer: @<github-login> (the PR approval is the sign-off)
```

`delta` is stated in the metric's unit (pp for percent-classes, % for ratio-classes) and
must equal what `gate-diff.json` computed — the changelog is the human rendering of the
machine diff, not an independent source of numbers. Entries for `metric-added` /
`structural` kinds list the added/removed keys instead of old→new pairs.

### 5.2 The rule: every baseline change is a reviewed PR commit

`tests/bench/baseline.json` changes **only** through a merged PR (§2.2). No direct pushes
to `main`, no workflow committing it, no local edits riding along in unrelated commits —
enforced mechanically by a cheap consistency check in `ci.yml` (a new step in the existing
`linux` job, ci.yml:9-24): if `tests/bench/baseline.json` changed in a commit, the same
commit must also change `tests/bench/BASELINE-CHANGELOG.md` and its subject line must
match `bench(baseline): v<version> — … [run <id>]` (§6.2); otherwise the check fails the
build. A silent baseline change is structurally impossible to merge. Threshold
(gate-config) changes follow the same PR review, recorded as a changelog *note* entry
(no version bump — the baseline file itself did not change, §6 note).

### 5.3 Intentional trade-offs — the accepted-regression process

A deliberate regression (e.g. a new feature slows scan 12% on purpose) is legitimate only
through this path, never by "just update the JSON":

1. The feature PR states the trade-off in its body with the measured cost (link to its
   bench run / diff JSON).
2. After it merges, the next bench-full run measures main with the feature; its update PR
   shows the `fail`-class delta (−12% throughput) in the machine diff.
3. A maintainer reviews and merges the baseline-update PR with
   `kind: accepted-regression`, the reason naming the feature PR, and their approval as
   sign-off (§5.1 example). The regression is now *recorded debt*: the changelog row is
   the artifact a later tuning phase reads to know what to win back
   (PRODUCTION-PLAN.md:72 puts the tuning phase and this gate in the same workstream W4).
4. What is **not** acceptable: updating the baseline in the feature PR itself, updating
   it from a smoke-tier run (§7.2), or accepting a *correctness* regression this way —
   recall/integrity/calibration drops are not trade-able performance; they are defects
   (a 12% slower scan recovers the same files; a 12% worse recall does not).

---

## 6. Baseline versioning

### 6.1 Increment rules (`baseline_id` = the version)

`baseline_id` is `"v{major}.{minor}.{patch}"` (§1.2) — semver-ish over the *measurement*,
not the code:

| bump | when | changelog kind |
|---|---|---|
| **patch** (`v1.0.0` → `v1.0.1`) | values only changed — metric set, scenario set, methodology all identical. Archetype per the audit brief: the **same commit re-measured** (noise re-measure, rerun-policy outcome, environment-drift re-measure §4.3). This sheet extends patch to the values-only re-baseline at a **new** commit (the accepted-regression flow, §5.3): the measured object moved but the measurement structure did not, and the brief's three rules otherwise leave the most common update path with no version rule. Stated explicitly so the rule is total. | `re-measure` / `accepted-regression` |
| **minor** (`v1.0.0` → `v1.1.0`) | **metrics added**: a new metric under an existing scenario, a new `diskwizard_ipc` section, or a new reference tool — nothing previously recorded removed or redefined. | `metric-added` |
| **major** (`v1.0.0` → `v2.0.0`) | **scenario set changed** (any scenario added/removed/renamed — §1.3) or **methodology changed** (harness, fixture images, n_runs, aggregation, environment policy). Numbers before/after a major bump are not strictly comparable; the gate may refuse cross-major comparisons (compare only within the same major unless the changelog says otherwise). | `structural` |

Not a version bump: threshold/gate-config changes (the baseline file is untouched —
recorded as a changelog note, §5.2). `schema_version` (file layout) bumps independently of
`baseline_id` (content) and is expected to be rare — it has happened zero times at
v1.0.0 by construction.

### 6.2 Git mechanics

- **One commit, both files:** `tests/bench/baseline.json` and
  `tests/bench/BASELINE-CHANGELOG.md` always land in the **same commit** (a baseline
  change without its changelog entry, or an entry without the change, fails the ci.yml
  consistency check, §5.2). Atomicity is what makes "no silent changes" checkable.
- **Commit message format (normative):** `bench(baseline): v<version> — <reason> [run
  <id>]`, e.g. `bench(baseline): v1.1.0 — add diskwizard_ipc stage-cadence metrics [run
  46530123456]`. The version must equal the new `baseline_id`; the run id must equal
  `provenance.run_id`; the reason is the one-line form of the changelog's reason column.
  Both are checked by the ci.yml step, so `git log --grep='bench(baseline)'` is a complete,
  machine-checkable index of every baseline change ever made.
- **Merge path:** always the bench-full PR (§2.2), reviewed by a human, ordinary merge —
  no force-push, in line with the repo-wide session rule (PRODUCTION-PLAN.md:96) and the
  cross-session coordination rule (CORE-SUPPORT-PLAN.md:55).

---

## 7. Anti-gaming rules

The gate is only as honest as its inputs. Each rule below closes a specific way a
benchmark+gate system can be gamed:

1. **Environment capture is mandatory input.** Every gate run and every baseline update
   reads the run's own `bench-env-capture` artifact (§2.3) and compares it against
   `baseline.runner_env` — cpu model, cores, runner image. A run with a **degraded
   environment** (slower cpu model, fewer cores — detected via the recorded `cpu_model` /
   `cores`, §1.2) **cannot update the baseline**: the updater refuses and exits 2. The
   moving `windows-latest` alias is exactly why the model string is recorded rather than
   the alias (PERF-BASELINE.md:33-34). A missing env capture is itself a harness error
   (exit 2) — no capture, no comparison, no update.
2. **Updates only from the full matrix.** The baseline updater validates the producing
   run: 100% scenario coverage of the registry (§1.3, both tiers), `n_runs ≥ 5` per
   metric, all subjects present that exist in the current baseline. A smoke-tier
   (`ci.`-only, N=3) run *structurally cannot* write a baseline — it lacks the `full.`
   scenarios, so coverage fails. A partial matrix would let someone re-measure only the
   scenarios that got faster and freeze the slow ones.
3. **Comparisons never cherry-pick scenarios.** The gate's scope is the committed
   scenario-id set (tier prefix, §1.3) — there is no runtime flag to skip a scenario,
   subject, or metric; every in-scope metric, pass or fail, appears in `gate-diff.json`
   (§3.6). Removing an inconvenient scenario from the baseline is a `major` bump +
   changelog row + human review (§6) — the only path, and it is loud.
4. **The expectation is the committed file.** The gate loads `baseline.json` from the
   repo checkout only (§3.4) — never from an artifact, never from the run's own branch,
   never from a "candidate" — so a run can never quietly compare against a baseline it
   produced itself.
5. **Median, not best-of; raw repetitions retained.** `value` is the median of N (§3.3);
   best-of-N would cherry-pick the luckiest repetition. All raw repetitions ride in the
   `bench-raw-*` artifacts (§2.3) so the aggregation is auditable.
6. **No no-op churn, no quiet retries.** Empty-diff update PRs are auto-closed (§2.2);
   the rerun-policy is one attempt, whole-scenario, recorded in the diff JSON (§4.4);
   correctness failures are never retried away (§4.4).
7. **The gate itself is reviewed code.** `scripts/bench/gate.py` and the threshold table
   live in the repo and change only by PR (§5.2); a gate that quietly widened its own
   thresholds would defeat everything above, so the policy file is under the same
   review discipline as the baseline.

---

## 8. Interaction with the other workflows

### 8.1 The three bench workflows (to be built) and the four existing ones

| workflow | trigger | runs | consumes baseline.json | writes |
|---|---|---|---|---|
| `bench-regression.yml` | every push to `main` | `ci.` tier × N=3, then the gate | **yes** (from checkout) | `gate-diff.json` artifact + step-summary table; exit 0/1/2 (§3.6) |
| `bench-full.yml` | scheduled (nightly) on `main` + `workflow_dispatch` | full registry × N=5 + references + env capture | reads it to compute the diff | **proposes** updates: one PR (baseline + changelog, §5) with the machine diff in the body; **never auto-commits to main** |
| `bench-release.yml` | tag push `v*` | full matrix at the release commit | reads (context) | records release numbers into `docs/BENCHMARKS.md` via a reviewed docs PR; **never mutates `tests/bench/baseline.json`** |

How they sit on the existing four:

- **`ci.yml`** (fmt/clippy/test/build/deny, ci.yml:9-36) is untouched except the new
  baseline-consistency step (§5.2) in its `linux` job (ci.yml:9-24). Perf gating does not
  bloat the every-PR path; the bench runs stay on main pushes only, matching
  device-e2e/fuzz triggers (device-e2e.yml:3-4, fuzz.yml:3-4).
- **`device-e2e.yml`** remains the *correctness* gate: its phases pass/fail by dw-e2e's
  exit codes (dw-e2e.rs:18; "Every expectation is enforced by dw-e2e's exit code",
  phase1.ps1:3). The bench jobs reuse its scripts, its job skeleton (device-e2e.yml:9-52),
  and its always-upload doctrine (device-e2e.yml:45-52) — they add the numbers dimension
  on top, they do not replace it.
- **`e2e.yml`** proves the full workspace (incl. src-tauri) compiles and tests green on
  Windows (e2e.yml:35-38) — the precondition for the `diskwizard_ipc` bench subject to
  exist at all; the IPC bench jobs depend on that capability and inherit their Windows
  setup (pnpm/node, e2e.yml:17-22) where the IPC harness needs the UI build.
- **`fuzz.yml`** is orthogonal (crash-safety of parsers, fuzz.yml:9-25) and shares nothing
  with the gate beyond the ubuntu-latest runner pattern.
- `bench-full`'s PR-opening job is the only job in any workflow with `contents: write` /
  `pull-requests: write` (§2.2); everything else keeps the repo-wide `contents: read`
  floor (ci.yml:6-7, e2e.yml:7-8, device-e2e.yml:7-8, fuzz.yml:7-8).
- `docs/BENCHMARKS.md` (to be created) is the human-facing published-number record for
  releases; `bench-release.yml` writes only there, so a release can never move the gate's
  expectation — published numbers and enforced numbers are deliberately different files.

### 8.2 The honest boundary

**Benchmarks measure, gates enforce, humans approve.** The bench jobs and `dw-e2e`
produce evidence (measured, unit-labeled, artifact-linked — "every number it prints is a
measurement", dw-e2e.rs:9). The gate turns evidence into a binary verdict under committed
thresholds — it has no authority to change thresholds or expectations. Humans own every
change of expectation: baseline values, metric set, scenario set, tolerances, and
accepted regressions are all PR-merge decisions with a named reviewer recorded in the
changelog (§5). No workflow in this design writes `tests/bench/baseline.json` to `main`;
the only writer is a human merging a reviewed PR. When the gate goes red, the default
interpretation is "main regressed" (or, exit 2, "the ruler broke") — never "re-roll until
green": the single rerun policy (§4.4) exists to absorb runner noise, not verdicts.
