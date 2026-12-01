# METRICS — measurement-methodology sheet for the DiskWizard benchmark suite

- **Date:** 2026-12-01. **Repo:** /home/z/my-project/DiskWizard, HEAD `b27fb7e` ("fix(device-e2e): deleted-extent trims + case-insensitive recycle paths"). Every `file:line` citation below was re-verified against this HEAD with grep/sed (prior audits CORE-STATE.md and PERF-BASELINE.md were written at older HEADs `49d18b4`/`f2df3d5`; their line numbers are indicative, mine are current).
- **Purpose:** this sheet governs the whole benchmark suite (Phase-0 product side). It defines every metric the suite will report, the exact formula, WHO records it, WHERE in the pipeline, FROM WHICH concrete emitted field (or an explicit "NOT EMITTED TODAY — must be added to `<file>`" marker), the regression tolerance, and the units/resolution.
- **Grounding rules (binding):**
  1. A metric may only cite a field that exists in source today; the citation `file:line` is mandatory. If the field does not exist, the sheet says so and names the file that would need the addition. No invented product fields.
  2. Product fields known to be synthetic or mislabeled are banned from use as measurements and are only recorded as "product-reported (UI fidelity)" — the prime example is IPC `bytesScanned` (see M12, CORE-STATE gap G8).
  3. Two runners exist for DiskWizard: **dw-e2e** (device-level CLI, test-only, `crates/diskwizard-testkit/src/bin/dw-e2e.rs:1-9`) and the **IPC bridge** (`crates/diskwizard-ipc/src/`), reached through `src-tauri` commands. Metric procedures state which runner records each value. Reference tools (ntfs-recover, mft-rescue, TSK) are normalized through the common schema (§2) by their own adapters.
  4. Every run's raw JSON goes under a versioned results directory (PERF-BASELINE precedent: `perf-bench/results/`); no number is reported without the command that produced it (PERF-BASELINE §6.4).

Metric IDs (M1…M34) are stable references used by the runner implementations and the regression gates.

---

## 1. Ground truth and the scenario model

**Manifest = ground truth.** The benchmark scenario is a seeded NTFS image (local: `diskwizard_testkit::seed::write_seed`, `crates/diskwizard-testkit/src/seed.rs:133-157`; Windows CI: PowerShell seeding, `crates/diskwizard-testkit/windows-e2e/*.ps1`) plus a manifest JSON of what must be proven. Manifest shape (the only ground truth that exists today):

```rust
// crates/diskwizard-testkit/src/seed.rs:18-26
pub struct E2eManifestEntry {
    pub path: String,       // volume-root-relative, forward slashes
    pub size: u64,
    pub sha256: String,
    pub expect: &'static str,  // `live` | `deleted` | `recycle` | `gone`
}
```

`expect` semantics (dw-e2e enforces exactly these, `crates/diskwizard-testkit/src/bin/dw-e2e.rs:485` gone, `:493` live|deleted, `:546` recycle):

- `deleted` — file was deleted (MFT record freed, extents preserved): **the measurement target**.
- `recycle` — deleted via the Recycle Bin: original path gone, data intact under `$Recycle.Bin\<SID>\$RXXXXXX.ext` (matched case-insensitively, `dw-e2e.rs:557-565`): **also a measurement target** (mapped into the deleted set, see M1).
- `live` — still on the volume: **context only**. Live files populate the MFT, exercise the in-use/freed record split, and verify the tool does not need a file to be deleted to see it. They are never counted in headline recall/precision (explicit rule: the benchmark measures recovery of **DELETED** files; live files are context and are scored only in the live-sanity check M9.7).
- `gone` — content overwritten/record reused: **anti-target**. Reporting it as recoverable is a false positive of a known origin (counted in M9 class (iv)).

Scenario corpus (phases): the seeded local set (`seed.rs:49-129`: resident tinies, small docs, images, multi-MB media, a 2-fragment file, deleted entries), the Windows phase-1 real-device VHD (deleted/recycle/folder deletions, `windows-e2e/phase1.ps1:104-110`), the big images A/B (20k/200k records, PERF-BASELINE §1.4), a 1M-node filter scenario (M22), and cross-tool comparative scenarios (manifest identical for every tool).

---

## 2. Common result schema (the normalizer contract)

Every runner (DiskWizard CLI `dw-e2e`, DiskWizard IPC, ntfs-recover, mft-rescue, TSK) is normalized into ONE JSON shape so the comparison logic is uniform. TypeScript-style definition (JSON-serializable; all integers ≤ 2^53 serialized as `number`, larger as decimal string):

```ts
// ---- per-file record: the unit of all detection-quality metrics ------------
type Category =
  | 'images' | 'video' | 'documents' | 'archives' | 'audio'
  | 'code' | 'sqlite' | 'system' | 'other' | 'no-extension';

interface PerFileRecord {
  scenario:   string;            // scenario id, shared by all tools
  tool:       ToolId;            // 'diskwizard-cli' | 'diskwizard-ipc' |
                                // 'ntfs-recover' | 'mft-rescue' | 'tsk'
  path:       string;            // normalized reported path (rules in M6)
  size:       number;            // bytes as the tool reported it
  sha256:     string | null;     // lowercase hex of recovered bytes;
                                // null = not recovered / not attempted
  mtime:      string | null;     // ISO-8601 (ms) of the REPORTED modified
                                // time; null if the tool reports none
  category:   Category;          // derived by the normalizer's extension
                                // map (§3.5), never trusted from the tool
  deleted:    boolean;           // tool believes the file was deleted
  recovered:  boolean;           // sha256 == manifest sha256 (ground-truth
                                // join), i.e. hash-verified recovery
  note:       string | null;     // tool-specific detail, e.g. dw-e2e
                                // outcome strings ('ok' | 'not-found' |
                                // 'wrong-state' | 'sha-mismatch' |
                                // 'still-present' | 'is-directory' |
                                // 'error' | 'not-found-in-recycle' |
                                // 'unknown-expect'), errors, grade
}

// ---- per-run record: one per tool per scenario per repetition -------------
interface RunRecord {
  runId:         string;         // uuid, printed in every artifact
  scenario:      string;
  tool:          ToolId;
  path:          string;         // executable / entry point actually run
  toolVersion:   string;         // --version or git sha of the tool
  startedAt:     string;         // ISO-8601 UTC wall clock (metadata only —
                                // durations NEVER derive from wall clocks)
  repetition:    RepetitionRecord;   // see below
  environment:   Environment;
}

interface RepetitionRecord {
  index:         number;         // 0-based; -1 marks warmup (discarded)
  timings: {
    scanMs:          number | null;   // wall, MFT-walk incl. $Bitmap load
    engineMs:        number | null;   // engine-internal elapsed (excl. bitmap)
    firstResultMs:   number | null;   // start -> first streamed node/item
    completeMs:      number | null;   // start -> terminal status
    recoverMs:       number | null;   // per-scenario recovery total
    cancelMs:        number | null;   // cancel request -> stopped
  };
  resource: {
    peakMemoryBytes:    number | null;  // VmHWM / PeakWorkingSetSize
    steadyMemoryBytes:  number | null;  // RSS after scan completes
    cpuTimeSeconds:     number | null;  // utime+stime / process times
    cpuCoresAvg:        number | null;  // cpuTime / wall
    threadCount:        number | null;
  };
  counters: {
    recordsScanned:   number | null;
    filesFound:       number | null;   // nodes with kind == file
    mftBytesRead:     number | null;   // recordsScanned * recordSize
    volumeBytesRead:  number | null;   // device-layer census only (M12)
    eventsCount:      number | null;
  };
  cadence: {                            // from recorded event arrivals (M18)
    eventsPerSecond:  number | null;
    intervalMedianMs: number | null;
    intervalP95Ms:    number | null;
    intervalMaxMs:    number | null;
  } | null;
  query: {                              // filter scenario only (§6)
    filterLatencyMsMedian: number | null;
    filterLatencyMsP95:    number | null;
    countLatencyMsMedian:  number | null;
    pageLatencyMsByOffset: Record<string, number> | null;
  } | null;
  session: {                            // session scenario only (§7)
    saveMs:            number | null;
    loadMs:            number | null;
    roundTripEqual:    boolean | null;  // (M26) set equality on save/load
    resumeCorrect:     boolean | null;  // (M27)
  } | null;
  files:        PerFileRecord[];        // full reported set (for FPR, precision)
  events?:      Array<{ atMs: number;   // optional raw event trace (arrival
                     overall: number;   // time since scan start, monotonic)
                     filesFound: number }>;
  raw:          string;                 // path to the tool's own raw output
                                    // (scan.json / results.json / TSK output)
}

interface Environment {
  runner:   string;   // e.g. 'linux-sandbox-2core' | 'gh-windows-latest-4core'
  cpu:      string;   // model + core count (lscpu / [Environment]::ProcessorCount)
  ram:      string;   // total visible memory (free -m / GlobalMemoryStatusEx)
  disk:     string | null;  // class when it matters ('ssd-ci', 'overlayfs')
  os:       string;   // kernel / Windows build
}

interface BenchmarkRun {                 // top-level artifact per scenario+tool
  runId:       string;
  scenario:    string;
  tool:        ToolId;
  toolVersion: string;
  startedAt:   string;
  repetitions: RepetitionRecord[];       // warmups carry index -1
  summary:     MetricsSummary;           // M1..M34 computed from repetitions
  environment: Environment;
  notes:       string[];                 // anomalies, honest caveats
}
```

**Normalization per tool** (each adapter documents what it maps; the normalizer owns `category` derivation, path normalization, and the ground-truth join):

| Tool | `files[]` source | `deleted` | `sha256` | `mtime` |
|---|---|---|---|---|
| diskwizard-cli | `scan.json` `nodes[]` (`dw-e2e.rs:89-99`) joined with `results.json` `entries[]` (`dw-e2e.rs:392-402`) on normalized path | `NodeOut.deleted` (`dw-e2e.rs:94`) | `EntryResult.sha256_match` carried as the join verdict (`dw-e2e.rs:397`, computed `:528`,`:588` from `RecoveryOutcome.sha256`, `recover/mod.rs:19`) | **NOT EMITTED — must be added to `dw-e2e.rs` `NodeOut`** (engine has `FileNode.times`, `scan/mod.rs:44`) |
| diskwizard-ipc | `query_results` pages over the full result set (`ResultsPage.nodes`, `dto.rs:186`; `ResultNode`, `dto.rs:114-130`) + harness re-hash of `RecoveryItem.saved_as` (`dto.rs:273`) | `ResultNode.origin == 'deleted'` (`dto.rs:125`, set `results.rs:88`) | harness sha256 over the file at `saved_as` (IPC carries no per-file hash; `RecoveryReport.verified` is hardcoded `true`, `results.rs:795` — banned as a signal) | `ResultNode.modified_at` (`dto.rs:121`, ms-precision ISO, `results.rs:76`, `lib.rs:130-152`) |
| ntfs-recover | its listing/recovery output parsed by the adapter | per tool semantics | harness sha256 over recovered outputs | per tool listing, if any |
| mft-rescue | same pattern | same | same | same |
| tsk (fls/icat) | `fls -r -p` listing + `icat` outputs | TSK metadata flags | harness sha256 over `icat` outputs | TSK time fields (second precision → tolerance tier, M7) |

`MetricsSummary` carries exactly the M-IDs defined below (recall, precision, F1, per-category table, name/path/timestamp rates, integrity, FPR classes, calibration bins, throughput, latencies, memory, CPU, cadence, filter/session blocks), each with `value`, `unit`, `tolerance`, `gate`.

---

## 3. Detection quality

Live vs deleted, stated once and binding: **the benchmark measures recovery of DELETED files (`expect` ∈ {`deleted`, `recycle`}); live files are context** — they are present in every scenario, join-able in reports, and scored only by the live-sanity check M9.7. Every rate below is computed over the deleted target set unless its text says otherwise.

### 3.1 M1 — Recall (deleted-file recovery rate)

- **(a) Definition:** fraction of manifest deleted targets (deleted + recycle) whose bytes the tool recovered and hash-verified.
- **(b) Formula:** `recall = |{m ∈ M_del : sha256(recovered(m)) = m.sha256}| / |M_del|`, where `M_del = {manifest entries : expect ∈ {"deleted","recycle"}}`.
- **(c) Procedure:** recorded by the **benchmark analyzer** from the runner outputs, not by the product. dw-e2e already computes the per-entry verdict: `EntryResult.sha256_match` (`dw-e2e.rs:397`), set from the engine's post-recovery hash (`dw-e2e.rs:528`, engine `RecoveryOutcome.sha256` at `crates/diskwizard-core/src/recover/mod.rs:19`; recycle variant at `dw-e2e.rs:588`). Outcome "ok" additionally requires size match and engine self-verification (`dw-e2e.rs:529-533`). Denominator = count of `expect ∈ {deleted, recycle}` entries in `manifest.json` (`seed.rs:24-25`). For IPC runs the harness re-hashes files at `RecoveryItem.saved_as` (`dto.rs:273`) against the manifest sha256 (the IPC report has no per-file hash — gap, §10).
- **(d) Tolerance:** correctness gate, not a noise gate: **1.000 required** on every seeded canonical scenario (all deleted targets are recoverable by construction — extents preserved). Any drop is a blocking regression. On decay scenarios (phase 3, real overwrite chains) recall is reported, first-baseline then gated at −2 percentage points.
- **(e) Units/resolution:** ratio ∈ [0,1]; resolution `1/|M_del|` (per-file granularity, currently 2/11 on the local set: `deleted_doc.docx`, `deleted_note.txt`, `seed.rs:115-127`).

### 3.2 M2 — Precision

- **(a) Definition:** fraction of the files the tool **reports as recoverable** that are true deleted manifest members (hash-matched). "Reported" is tool-specific and MUST be declared by each adapter:
  - **diskwizard-cli:** file-kind nodes with `deleted == true` in `scan.json` (`NodeOut.deleted`, `dw-e2e.rs:94`; `is_directory` false, `dw-e2e.rs:93`) — the scan-level claim — cross-checked against actually-recovered outputs.
  - **diskwizard-ipc:** `ResultNode` with `origin == "deleted"` and `kind == "file"` (`dto.rs:117,125`; set at `results.rs:88,72`).
  - **ntfs-recover / mft-rescue:** every file the tool lists as recoverable/deleted in its non-interactive listing output (adapter documents the exact output line class).
  - **tsk:** `fls -r -p` entries flagged deleted (adapter documents the flag mapping).
- **(b) Formula:** `precision = |reported ∩ verified(M_del)| / |reported|` where the intersection is by sha256 (content), not by name, so renamed-but-recovered files count and wrong-content reports do not.
- **(c) Procedure:** analyzer joins `files[]` (normalized, §2) with the manifest by sha256. dw-e2e provides the full reported set in `scan.json` `nodes[]` (`dw-e2e.rs:107`); IPC via paged `query_results` with filter `origins: ["deleted"]` (`ResultsFilter.origins`, `dto.rs:165`, honored `results.rs:176-180`).
- **(d) Tolerance:** informational in Phase 0 (first cross-tool baseline); afterwards gate = drop > 2 percentage points vs baseline on the same scenario.
- **(e) Units/resolution:** ratio ∈ [0,1]; resolution `1/|reported|`.

### 3.3 M3 — F1

- **(a) Definition:** harmonic mean of M1 and M2 on the same reference set `M_del`.
- **(b) Formula:** `F1 = 2·recall·precision / (recall + precision)`; undefined (reported `null`) if `|reported| = 0` or `|M_del| = 0`.
- **(c) Procedure:** analyzer-derived from M1/M2 (no new source fields).
- **(d) Tolerance:** follows M1's gate (F1 < 1.0 on canonical scenarios is a regression).
- **(e) Units/resolution:** ratio ∈ [0,1]; 4 decimal places reported.

### 3.4 M4 — Per-category recall

- **(a) Definition:** M1 restricted to each category of the **benchmark extension map** below. Categories are assigned by the **normalizer from the file name**, identically for every tool — never trusted from the tool (the product's own classifier differs, see the honesty note).
- **(b) Formula:** `recall_c = |{m ∈ M_del : category(m.path) = c ∧ hash-match}| / |{m ∈ M_del : category(m.path) = c}|`.
- **(c) Procedure:** analyzer-side; category function is implemented in the normalizer with EXACTLY this extension map (lowercased extension = text after the last `.`; no dot → `no-extension`; the product's runtime map, for contrast, is `crates/diskwizard-core/src/classify/mod.rs:11-22`):

```
images    : jpg jpeg png gif bmp webp heic tiff raw cr2 nef
video     : mp4 mov avi mkv wmv m4v mpg mpeg
audio     : mp3 wav flac aac ogg wma m4a
documents : pdf doc docx xls xlsx ppt pptx odt ods txt md csv
archives  : zip rar 7z tar gz bz2 xz
code      : rs ts js py c cpp h hpp java go rb php sh ps1 html css json xml yaml yml toml ini
sqlite    : sqlite sqlite3 db db3
system    : name starts with '$' (NTFS metadata: $MFT, $MFTMirr, $LogFile,
            $Volume, $AttrDef, $Bitmap, $Secure, $UpCase, $Extend, …)
            or extension in {sys, dll}
other     : everything else with an extension
no-extension : no '.' in the name (e.g. Makefile, LICENSE)
```

  Honesty note: the product's `classify::category` (`classify/mod.rs:5-23`) emits `images|video|audio|documents|archives|applications|no-extension|other` — it has **no `code`, `sqlite`, or `system` categories** (`code`→`other`, `sqlite`→`other`, `$MFT`→`other`/`no-extension`; `sys`/`dll`→`applications`). The IPC layer further collapses `applications`/`no-extension` into `other` (`results.rs:20-29`). The benchmark map above is therefore **benchmark-side only** and deliberately superset-extends the product's; per-category recall is computed by the normalizer, and the product's `NodeOut.category` (`dw-e2e.rs:97`) / `ResultNode.category` (`dto.rs:123`) are recorded in `note` for drift detection, not used for scoring.
- **(d) Tolerance:** gate = recall 1.000 per category present in a canonical scenario (each category needs ≥ 3 manifest entries to be gated; fewer → report-only).
- **(e) Units/resolution:** ratio per category; resolution `1/|M_del,c|`; a table over the 10 categories + `n/a` for absent ones.

### 3.5 M5 — Name preservation rate

- **(a) Definition:** fraction of hash-matched recovered files whose reported file name equals the manifest name under the name-normalization rules.
- **(b) Formula:** `name_rate = |{m ∈ hash-matched : norm_name(reported(m)) = norm_name(m)}| / |hash-matched|`.
- **(c) Procedure:** analyzer compares the last path segment. For dw-e2e the recovered name is the last segment of `EntryResult.node_path` (`dw-e2e.rs:396`) and the on-disk output name is `sanitize_name(node.name)` (`recover/mod.rs:158`, sanitizer at `:38-54`) with collision suffixes `"{stem} ({n}){ext}"` (`recover/mod.rs:56-68`). Name normalization: Unicode NFC, lowercase (NTFS names are case-insensitive — the same lesson as the recycle matcher, `dw-e2e.rs:558-565`), strip a trailing collision suffix ` (n)` before extension only when the scenario is the dedicated collision scenario (otherwise a rename is a name-preservation failure). DOS 8.3 aliases (`PHOTO~1.JPG`, namespace rank 3, `ntfs/filename.rs:77-84`) count as name loss, reported in `note`.
- **(d) Tolerance:** 1.000 on scenarios with collision-free names; ≥ 0.95 on the collision scenario, with every renamed output still required to hash-match.
- **(e) Units/resolution:** ratio; resolution `1/|hash-matched|`.

### 3.6 M6 — Path preservation rate

- **(a) Definition:** fraction of hash-matched recovered files whose reported path (after normalization) equals the manifest path.
- **(b) Formula:** `path_rate = |{m ∈ hash-matched : norm_path(reported(m)) = norm_path(m.path)}| / |hash-matched|`.
- **(c) Procedure:** analyzer applies these **path normalization rules** (in order):
  1. Replace `\` with `/`; strip leading `/` and drive letters — identical to dw-e2e's own `normalize_path` (`dw-e2e.rs:417-420`).
  2. Compare case-insensitively (lowercase both sides; NTFS case-insensitivity precedent `dw-e2e.rs:558-565`).
  3. **$Recycle.Bin mapping:** a reported path matching `(?i)^\$recycle\.bin/<sid>/\$r[a-z0-9]+\.[^.]+$` is mapped to the ORIGINAL manifest path when (and only when) the content sha256 matches that manifest entry — this is the `expect: "recycle"` contract (`dw-e2e.rs:546-605`). `$I` twins are metadata, not data; only `$R` files count.
  4. **Orphan roots:** the engine places unresolvable parents under `Lost Files/<name>` (`scan/mod.rs:380`); a reported path under `Lost Files/` is rewritten by dropping the prefix; the remainder is the effective path. Orphan-derived paths score path-preservation only if the remainder matches; every `Lost Files/` hit is additionally counted in the orphan-rate diagnostic (the engine computes `TreeStats {orphans, cycles, resolved}` at `scan/mod.rs:339-344`, but **dw-e2e discards it** — `dw-e2e.rs:147` binds `_stats`; NOT EMITTED TODAY — add a `tree_stats` field to `ScanOut` in `crates/diskwizard-testkit/src/bin/dw-e2e.rs` if orphan-rate is wanted from the CLI runner).
  5. Directory-recovery tools that flatten folders (no `rebuild_folders`) score path loss but name preservation (recorded per file in `note`).
  6. DOS-alias path segments count as path loss.
- **(d) Tolerance:** 1.000 on non-orphan canonical scenarios; report + first-baseline on orphan/decay scenarios.
- **(e) Units/resolution:** ratio; resolution `1/|hash-matched|`.

### 3.7 M7 — Timestamp preservation rate

- **(a) Definition:** fraction of hash-matched recovered files whose reported modified time matches the manifest time within tolerance. NTFS stores 100ns ticks; the product truncates to **milliseconds at parse time** (`ntfs_to_unix_millis`, `crates/diskwizard-core/src/ntfs/mod.rs:35-43`, `t/10_000`), so ms is the finest comparable resolution DiskWizard can ever report today.
- **(b) Formula:** two tiers, both reported:
  `ts_exact = |{m : |mtime_r − mtime_m| = 0}| / |hash-matched|` (ms-exact),
  `ts_1s    = |{m : |mtime_r − mtime_m| ≤ 1000}| / |hash-matched|` (±1s, the tier for tools that truncate to whole seconds, e.g. TSK's standard time fields).
- **(c) Procedure:** **NOT MEASURABLE TODAY — ground truth missing.** Two gaps:
  1. The manifest has no time field (`E2eManifestEntry`, `seed.rs:19-26`) — **must be added to `crates/diskwizard-testkit/src/seed.rs`** (`mtime: String`).
  2. The local image builder writes ALL four $FILE_NAME times as the constant 1164447360000000 (1970-01-01, `crates/diskwizard-testkit/src/lib.rs:141-143`) and no per-file $STANDARD_INFORMATION — **must be given distinct per-file values in `crates/diskwizard-testkit/src/lib.rs`**, and the Windows seeding must pin `LastWriteTime` explicitly (it does not today: `windows-e2e/common.ps1` has no Set-ItemProperty/LastWriteTime usage).
  3. dw-e2e's report carries no times even though the engine parses them (`FileNode.times` at `scan/mod.rs:44`; SI-preferred at `scan/mod.rs:214-233`, FN fallback `:264-267`) — **`NodeOut` must gain a `modified_ms` field in `crates/diskwizard-testkit/src/bin/dw-e2e.rs:89-99`** (function `node_out` at `:162-174`). The IPC path already emits `ResultNode.modified_at` (`dto.rs:121`, `results.rs:76`) and `NodeDetail.created_at`/`accessed_at` (`dto.rs:199-200`, `results.rs:331-332`), ms-precision ISO-8601 (`lib.rs:130-152`) — the IPC leg is measurable as soon as the manifest+seeding gaps close.
  Until the ground truth exists, M7 is **N/A** and reported as such (never estimated).
- **(d) Tolerance:** once measurable: gate `ts_1s ≥ 0.95` on Windows-seeded scenarios; DiskWizard additionally reports `ts_exact` with a 1.000 target (both sides are ms). Local seeded images stay N/A (all timestamps identical → degenerate metric).
- **(e) Units/resolution:** ratio; time resolution 1 ms (DiskWizard), 1 s for tools that truncate (their exact-tier is then structurally < 1).

### 3.8 M8 — Content integrity (sha256 match count/rate)

- **(a) Definition:** how many recovered files are byte-identical to ground truth.
- **(b) Formula:** `integrity_count = |{m ∈ attempted : sha256(recovered(m)) = m.sha256}|`; `integrity_rate = integrity_count / |attempted|` (attempted = every recovery the tool tried, including failures — the honest denominator).
- **(c) Procedure:** dw-e2e emits it per entry (`EntryResult.sha256_match`, `dw-e2e.rs:397`) and the engine itself verifies post-write by re-reading and re-hashing the written file (`recover/mod.rs:168-181`, `RecoveryOutcome.verified` at `:20`, used in the ok-verdict `dw-e2e.rs:529-533`). IPC runs: harness re-hash at `saved_as` (the IPC `RecoveryReport.verified` is hardcoded `true` at `results.rs:795` — CORE-STATE G17 — and is **banned** as an integrity signal). Zero-byte recoveries of non-empty files count as mismatches (the initialized_size trap is already budgeted around: extraction budget is `real_size`, `recover/mod.rs:86`, after device-e2e run 46526525092 proved the alternative zeroes deleted files).
- **(d) Tolerance:** `integrity_rate = 1.000` on canonical scenarios (gate).
- **(e) Units/resolution:** count (integer) + ratio; resolution `1/|attempted|`.

### 3.9 M9 — False-positive rate (with plausibility classes)

- **(a) Definition:** fraction of reported-recoverable files that are NOT in the manifest, broken down by plausibility class.
- **(b) Formula:** `FPR = |reported \ manifest| / |reported|` with `reported \ manifest` split into:
  - **(i) other-user files:** not in manifest, but a plausible user file — recognized by: normal name, non-zero size, and content magic of a user format (`classify::sniff` covers png/jpeg/pdf/zip, `classify/mod.rs:27-41`; the normalizer extends the magic table for the benchmark corpus) or a user-category extension. (In shared/second-deletion scenarios this class is expected to be non-zero for deep tools; in seeded scenarios it should be 0.)
  - **(ii) $MFT/$Bitmap system internals:** NTFS metadata — name begins with `$` (`$MFT`, `$MFTMirr`, `$LogFile`, `$Volume`, `$AttrDef`, `$Bitmap`, `$Secure`, `$UpCase`, `$Extend`). Note the product itself emits these as live nodes (PERF-BASELINE seed-sanity: 6 metadata records among live; `$Bitmap` counts corrupt because it carries no unnamed $DATA, `scan/mod.rs:260-262`), so for DiskWizard they appear only if a tool surface reports live files as "recoverable"; for TSK-style tools they are a classic FP class.
  - **(iii) garbage:** neither of the above — phantom names, zero-size entries, unrecoverable fragments.
  - **(iv) known-overwritten (anti-target):** a manifest `expect: "gone"` entry reported as recoverable (dw-e2e's `still-present` outcome is exactly this signal, `dw-e2e.rs:486-491`).
- **(c) Procedure:** analyzer set-difference on normalized paths, then classification by the rules above; per-file class stored in `note`. Reported set from `scan.json nodes[]` (`dw-e2e.rs:107`) / IPC paged query / adapter listing.
- **(d) Tolerance:** canonical seeded scenarios: class (iii) and (iv) = **0 required** (gate); class (ii) ≤ 1% of reported; class (i) = 0 (nothing unmanifested exists on a freshly seeded image — any hit means the tool hallucinates). Comparative/decay scenarios: report-only.
- **(e) Units/resolution:** ratio ∈ [0,1] + absolute counts per class (integers).

### 3.10 M9.7 — Live-context sanity (secondary)

- **(a) Definition:** on the same run, live manifest entries must be seen as live (not deleted) and, when recovered, hash-match — proving the tool's in-use/freed classification, not just its carving.
- **(b) Formula:** `live_sane = |{m ∈ M_live : reported(m) ∧ ¬deleted ∧ hash-match}| / |M_live|`; misclassification counted when a live entry is reported `deleted` (dw-e2e's `wrong-state` outcome, `dw-e2e.rs:506-511`).
- **(c) Procedure:** same join as M1 over `expect: "live"` entries; `NodeOut.deleted` (`dw-e2e.rs:94`) / `ResultNode.origin` (`dto.rs:125`) supply the tool's belief.
- **(d) Tolerance:** gate 1.000 on canonical scenarios.
- **(e) Units/resolution:** ratio; resolution `1/|M_live|`.

---

## 4. Confidence calibration

**What the product actually emits (verified):**

- Engine grades: enum `Confidence {High, Medium, Low}` (`crates/diskwizard-core/src/scan/mod.rs:50-54`). Assignment: live → High (`scan/mod.rs:268-270`); deleted: resident → High, sparse → Low, else $Bitmap free-ratio of the data runs (all free → High, ≥ half free → Medium, else → Low; bitmap unavailable → Medium) in `confidence_for` (`scan/mod.rs:297-329`).
- dw-e2e report: `NodeOut.confidence` = the engine grade lowercased (`"high"|"medium"|"low"`), `dw-e2e.rs:96`, formatted at `:170`.
- IPC report: contract grade strings mapped by `confidence_grade` (`results.rs:31-40`): High→`good`, Medium→`fair`, Low→`poor`, and **size==0 → `poor` unconditionally** (even live zero-byte files; CORE-STATE G19). The contract's full union is `'excellent'|'good'|'fair'|'poor'|'unknown'` (`dto.rs:124` comment, `ui/src/connector/contract.ts:26`) but **`excellent` and `unknown` are never emitted by any code path today** (nothing produces them; CORE-STATE G19). Bins for calibration are therefore the **3 emitted engine grades** (from scan.json) — the 5-value contract union would have two structurally-empty bins.

### 4.1 M10 — Per-grade actual-recoverability rate

- **(a) Definition:** for each emitted grade, the empirical probability that a deleted file with that grade actually recovers hash-clean — the calibration table.
- **(b) Formula:** `rate_g = |{f : grade(f) = g ∧ sha256_match}| / |{f ∈ M_del : grade(f) = g}|`, g ∈ {high, medium, low}.
- **(c) Procedure:** analyzer joins `scan.json` nodes (grade from `NodeOut.confidence`, `dw-e2e.rs:96`) with `results.json` entries (verdict `EntryResult.sha256_match`, `dw-e2e.rs:397`). Join key = normalized `node_path` (`dw-e2e.rs:396`; for recycle entries the matched `$R` path, set at `dw-e2e.rs:589`) — **`EntryResult` carries no MFT record number**, so path is the join key (gap noted, §10). Wilson 95% interval reported per bin; bins with n < 30 are flagged low-confidence. IPC leg: grade from `ResultNode.confidence` (`dto.rs:124`).
- **(d) Tolerance:** diagnostic, no hard gate; the expected ordering `rate_low ≤ rate_medium ≤ rate_high` is asserted as a **flagged finding** when violated (not a build blocker). Persistent inversion is a calibration defect to file against `confidence_for` (`scan/mod.rs:297-329`).
- **(e) Units/resolution:** ratio per grade; n per grade; Wilson interval.

### 4.2 M11 — Calibration curve + Brier-like score

- **(a) Definition:** (curve) plot of per-grade actual rate (y) against the grade's ordinal rank (x = 1,2,3 for low,medium,high); (score) a Brier-style penalty treating each grade as a probability prediction.
- **(b) Formula:** because grades are ordinal with **no emitted probability**, the score uses a declared benchmark proxy (convention, not a product field): `p(low)=1/6, p(medium)=1/2, p(high)=5/6` (midpoints of an equal-width 3-bin scale). `brier = (1/|M_del|) Σ_f (p(grade(f)) − y(f))²` with `y(f) = 1` if hash-match else `0`. Range [0,1]; 0 = perfectly calibrated prediction, ≈0.25 = no-skill.
- **(c) Procedure:** analyzer, same join as M10. The proxy mapping is printed in every report so the number is never mistaken for a product-emitted probability.
- **(d) Tolerance:** report-only; tracked across releases (a rising Brier-like score with stable recall means degrading discrimination).
- **(e) Units/resolution:** score ∈ [0,1], 4 decimals; curve = 3 points + intervals.

---

## 5. Performance

### 5.0 M12 — Scan throughput (MB/s and files/s) — byte-semantics rule

- **(a) Definition:** two throughput measures, with the bytes defined precisely:
  - **MFT-mib/s:** MFT bytes processed per second, where MFT bytes = `total_records × record_size` (`VolumeInfo.total_records`, `dw-e2e.rs:85`; `VolumeInfo.record_size`, `dw-e2e.rs:82`). The quick scan reads the MFT once (plus boot + $Bitmap) — it does **not** read the volume.
  - **files/s:** streamed file nodes per second = `(summary.live + summary.deleted) / scan_s` (`ScanSummary.live/deleted`, `scan/mod.rs:73-74`).
  - **volume-mib/s is NOT computed from product fields.** The IPC `ScanProgressEvent.bytes_scanned` is **synthetic**: `records_done × 1024` with a hardcoded `record_size_hint` (`state.rs:818`, applied `:877`), then snapped to `bytes_total` at walk end (`state.rs:902`), while `bytes_total` is the volume size (`state.rs:846`, initially guessed as `volume.size`, `state.rs:819-822`) — CORE-STATE gap **G8**, the "bytesScanned mislabeled" finding. Rule: `bytes_scanned` and `throughput_bytes_per_second` (`dto.rs:73,80`, computed at `state.rs:869-870`) are recorded verbatim as *product-reported (synthetic)* for UI-fidelity comparison only and are **banned** from benchmark math. If true bytes-read is needed, the device-layer census counts `read_at` calls/bytes (PERF-BASELINE §2.1 protocol) and is stored as `volumeBytesRead` in the run record.
- **(b) Formula:** `mft_mib_s = (total_records × record_size) / scan_ms / 1048576 × 1000`; `files_s = (live + deleted) / (scan_ms/1000)`.
- **(c) Procedure:** dw-e2e scan report: `ScanOut.scan_ms` (`dw-e2e.rs:105`, wall around `quick_scan` incl. $Bitmap load, `:138-146`), `ScanOut.summary` (`:104`, engine `ScanSummary.elapsed_ms` at `scan/mod.rs:79` excludes the bitmap load — started at `scan/mod.rs:115`, load at `:110`), and `ScanOut.records_per_sec` (`dw-e2e.rs:106`, computed `:327-331`) is emitted directly. Windows CI also prints the `scan: … ms (rec/s)` stdout line (`dw-e2e.rs:353-364`) extracted from run logs (PERF-BASELINE §4 protocol). IPC leg: no equivalent honest field (progress event throughput is synthetic, above) — use engine `summary` via the job handle in a test harness, or run dw-e2e. PERF-BASELINE reference values: fresh-process size-B median 1,224,621 rec/s / 1,196 MiB/s (§3.2); gate metrics 1-2 defined at §5.
- **(d) Tolerance (regression gating):** same-machine Linux sandbox: ±10% on medians (observed fresh-run spread was −0.4%/+0.7%, PERF-BASELINE §3.2 — the 10% band covers the in-process series' larger artifacts). GitHub shared runners (windows-latest, 4-core/16 GB public-repo class, PERF-BASELINE §1.2): **±30% on throughput**; a regression is only called when medians differ beyond the band AND raw runs do not overlap (PERF-BASELINE §6.4).
- **(e) Units/resolution:** MiB/s (1 MiB = 1,048,576 B) and files/s; timing resolution 1 ms (`as_millis`, `dw-e2e.rs:146`); rec/s as f64.

### 5.1 M13 — Latency to first result

- **(a) Definition:** time from scan start to the first usable result — the first streamed file node (streaming engines) or first listed recoverable (batch tools).
- **(b) Formula:** `first_result_ms = t(first on_node) − t(scan start)`.
- **(c) Procedure:** **NOT EMITTED TODAY — measured harness-side** (PERF-BASELINE already does exactly this: "first-node ms", §3.1/§3.2). Two probes: (i) core level — a harness `ScanCallbacks` wrapper timestamps the first `on_node` invocation (`scan/mod.rs:96-99`); (ii) IPC level — a sink wrapping `RecordingScanSink` (`lib.rs:108-113`) timestamps the arrival of the first event with `files_found ≥ 1` (`dto.rs:75`, incremented per node at `state.rs:864`). Reference values: 0.018 ms (A) / 0.050–0.056 ms (B fresh), PERF-BASELINE §5. If the product should ever emit it, it belongs in `ScanSummary` (`scan/mod.rs:70-80`) — optional, not required for Phase 0.
- **(d) Tolerance:** gate ≤ 100 ms on 200k-record images (headroom ≈ 2000× over baseline); regression gate ±50% vs median.
- **(e) Units/resolution:** ms; 0.1 ms reporting resolution (harness uses `Instant::now()` f64).

### 5.2 M14 — Latency to complete

- **(a) Definition:** wall time from operation start to terminal state (scan completed; recovery job finished).
- **(b) Formula:** scan: `scan_ms` (dw-e2e) — `Instant` around `quick_scan` (`dw-e2e.rs:138-146`, value at `:105`); recovery: `recovery_ms` (`dw-e2e.rs:614`, value `:413`). IPC: harness polls `get_scan_state` (`state.rs:429`) to terminal `status` (`"completed"`, set `state.rs:931`; recovery statuses at `results.rs:772-782`).
- **(c) Procedure:** dw-e2e emits both directly (`dw-e2e.rs:105,413`); engine also self-reports `ScanSummary.elapsed_ms` (`scan/mod.rs:79`) — record both wall and engine (they differ by the bitmap load, see M12). IPC terminal timestamps exist only as ISO strings (`ScanState.started_at/completed_at`, `dto.rs:93-95`) at **millisecond** truncation — these are display fields; durations must come from the harness's monotonic clock, never from string subtraction.
- **(d) Tolerance:** ±25% median (Linux), ±30% (GitHub runners) — latency on shared hardware is noisier than throughput.
- **(e) Units/resolution:** ms (integer, `as_millis`).

### 5.3 M15 — Peak memory

- **(a) Definition:** maximum resident set of the measurement process during the run.
- **(b) Formula:** value of `VmHWM` (Linux) / `PeakWorkingSetSize` (Windows) at process end.
- **(c) Procedure:** **NOT EMITTED — product has no memory instrumentation (by design; the engine must not grow a metrics surface for this).** Harness-side, two-process pattern per PERF-BASELINE §1.3: the child performs only the measured work and reads `VmHWM` from `/proc/self/status`; Windows: `GetProcessMemoryInfo` in a wrapper process around the dw-e2e child. Reference: VmHWM 224,872 kB in-process / 206,620–208,268 kB fresh at 200k records (PERF-BASELINE §3.2).
- **(d) Tolerance:** ±15% (GitHub shared runners; allocator timing variance) — a median increase beyond 15% at equal record count is a regression.
- **(e) Units/resolution:** bytes (reported MiB with 1 decimal); resolution = kernel page accounting granularity (4 KiB).

### 5.4 M16 — Steady-state memory

- **(a) Definition:** resident set after the scan completes and results are materialized, before teardown — the "browse 200k results" footprint.
- **(b) Formula:** `VmRSS` sampled at scan-complete + 500 ms.
- **(c) Procedure:** NOT EMITTED — same harness probe as M15 (`/proc/self/status` VmRSS; PERF-BASELINE recorded VmRSS 127,576 kB alongside VmHWM §3.2). Windows: `WorkingSetSize` at the same point.
- **(d) Tolerance:** ±10% same-machine; ±15% cross-runner.
- **(e) Units/resolution:** bytes/MiB, page granularity.

### 5.5 M17 — CPU time

- **(a) Definition:** total CPU consumed (user+system) by the measured process, and its ratio to wall time.
- **(b) Formula:** `cpu_s = (utime + stime) / CLK_TCK`; `cores_avg = cpu_s / wall_s`.
- **(c) Procedure:** NOT EMITTED — harness samples `/proc/<pid>/stat` utime+stime at 100 ms (PERF-BASELINE §1.3; `CLK_TCK=100` on this sandbox, §1.3) or `GetProcessTimes` on Windows. Note the engine is single-threaded today (`quick_scan` is one `for` loop, `scan/mod.rs:117`; PERF-BASELINE measured thread count 1 and cores_avg ≈ 1.0, §3.2) — `cores_avg` is the detector for accidental parallelism or spin.
- **(d) Tolerance:** ±20%; `thread_count` must stay 1 until a deliberate threading change (regression gate on thread count = exact).
- **(e) Units/resolution:** CPU-seconds (0.01 s resolution at CLK_TCK=100); cores_avg 2 decimals.

### 5.6 M18 — Cancellation responsiveness

- **(a) Definition:** latency from a cancel request to a fully stopped scan with partial results preserved.
- **(b) Formula:** `cancel_ms = t(status == "cancelled") − t(cancel call)`; pass requires `files_found > 0` at stop and a saved partial session.
- **(c) Procedure:** IPC leg (the user-facing surface): harness starts a scan (`start_scan`, `state.rs:355`), subscribes a sink, waits for `overall_progress ≥ 0.30` (`dto.rs:72`), calls `cancel_scan` (`state.rs:414-427` — note it also clears pause so a paused scan stops, `:424-425`), then timestamps the arrival of the terminal event / poll of `get_scan_state` (`state.rs:429`) returning `status == "cancelled"` (set via `finish_scan`, `state.rs:904-906,954-977`). Partial results: final `ScanProgressEvent.files_found > 0` (`dto.rs:75`, incremented per node `state.rs:864`) and the auto-saved partial `.rsf` (`finish_scan` auto-saves on cancel, `state.rs:973-976`) with non-empty `nodes` (`SessionFile.nodes`, `state.rs:622`). Core leg: `quick_scan` checks cancel every iteration (`scan/mod.rs:123-126`), returns `ScanSummary.cancelled = true` (`scan/mod.rs:78`); PERF-BASELINE §3.3 measured **2.19 µs / 2.09 µs** (A/B) with 6,020 / 60,038 partial nodes — the existing protocol is the template.
- **(d) Tolerance:** gate `cancel_ms ≤ 5 ms` at 30% progress on any bench image (multithreaded rework must keep the property; PERF-BASELINE §3.3 sets "≤ a few ms"); partials preserved = mandatory.
- **(e) Units/resolution:** ms with µs sub-resolution reported (baseline is µs-scale); booleans for cancelled/partial.

### 5.7 M19 — Streaming cadence

- **(a) Definition:** rate and regularity of progress events during the quick-index stage.
- **(b) Formula:** `events_per_second = N / (t_last − t_first)`; inter-event intervals `Δ_i = t_i − t_{i−1}`; report median, p95, max of `{Δ_i}`.
- **(c) Procedure:** harness attaches a **timestamping sink** — a wrapper around `RecordingScanSink` (`lib.rs:108-113`, the existing in-memory Vec sink) that stamps `Instant::now()` on every `send`. **The events themselves carry no timestamp field** (`ScanProgressEvent`, `dto.rs:67-84` — NOT EMITTED TODAY; default is harness arrival timestamps, which is a valid cadence proxy; optionally add an `emitted_at` field to `ScanProgressEvent` in `crates/diskwizard-ipc/src/dto.rs` if emission-time fidelity is ever needed). Cadence physics to document in every report: ticks fire every 128 node-emitting records (`PROGRESS_INTERVAL_RECORDS = 128`, `scan/mod.rs:23`, emit `:170-177`) and are **skipped across corrupt/unused stretches** (CORE-STATE G7 — long silent periods on real volumes are expected, not a regression); extra broadcasts at stage transitions and pause/resume/subscribe (`state.rs:826,849,884,911`). Expected event count ≈ `total_records/128 + ~6`.
- **(d) Tolerance:** during quick-index on node-dense images: p95 interval ≤ 250 ms (the streaming reference's 200 ms engine throttle, `scan/mod.rs:4-6`); max interval is report-only (G7 makes it unbounded on unused-slot stretches by design).
- **(e) Units/resolution:** events/s (0.1); intervals in ms (0.1 ms harness resolution).

---

## 6. Filter / query at 1M nodes

Context: the current implementation clones the whole DTO vector and filters linearly on **every** call — `query_results` (`results.rs:246-280`; full clone `:253-257`, linear `filter_matches` `:258-261`, full sort `:262`, paginate `:267-271`) and `count_results` (`results.rs:282-292`, full clone + linear scan). CORE-STATE G32.

### 6.1 How the 1M-node scenario is built (stated method)

- **Primary method — synthetic `.rsf` session (no image needed):** the harness generates a `SessionFile` JSON (version 1: `{version, meta, params, nodes: Vec<FileNode>, paths: BTreeMap<u64,String>}`, `state.rs:617-624`) containing exactly 1,000,000 `FileNode`s (record 7..1_000_006, name `file_%08d.<ext>`, sizes spread 1 B–1 MiB, every 10th deleted, extensions distributed over the §3.5 category map, parents mixed root/deep for `dir:` scoping) and loads it via `load_session` (`state.rs:486-551`), which rebuilds `dtos` + id index + paths (`state.rs:514-536`). This is the exact query surface a real 1M-file scan would produce, with deterministic content, and it dodges the image-size ceiling. Constraint: a loaded session has no open volume (`load_session` never restores `job.volume`, CORE-STATE G4) — irrelevant for filter/count/page/tree, which only touch `dtos`/`paths` (`results.rs:246-292,341-361`).
- **Secondary method — 1M-record image (needed only when scan+filter are measured end-to-end):** the repo builder CANNOT produce it: `n_records = 7 + files.len()` (`crates/diskwizard-testkit/src/lib.rs:257`) and the assert `total_clusters <= bitmap_clusters * CS * 8` with `bitmap_clusters = 8` (`lib.rs:265`, assert `:301-304`) caps volumes at 16 MiB (PERF-BASELINE §1.3, empirically n=8171 panics). 1M records ≈ 977 MiB of MFT + ~2 GiB image, ~16 s build extrapolated from size B (1.573 s @ 200k, PERF-BASELINE §1.4). Use the harness-local parity-proven builder (PERF-BASELINE §1.3 `src/bigseed.rs`, sha256-fidelity-verified) — the repo builder must NOT be modified for the benchmark.

### 6.2 M20 — Filter latency at 1M nodes (median, p95)

- **(a) Definition:** time to answer a `query_results` call (filter + sort + first page) over 1,000,000 nodes.
- **(b) Formula:** median and p95 over ≥ 20 measured calls of the per-call latency.
- **(c) Procedure:** two timings per call, both recorded:
  - **in-call:** `ResultsPage.elapsed_ms` — **emitted today** (`dto.rs:191`, set `results.rs:278` from `Instant::now()` at `results.rs:252`) — covers clone + filter + sort + paginate only.
  - **end-to-end:** harness wall-clock around the `query_results` invocation (adds lock acquisition, `ResultsPage` serialization) — the number a UI user experiences.
  Standard filters per the filter model: (1) `search` substring (`results.rs:153-158`), (2) `categories` + `origins: ["deleted"]` (`:159-180`), (3) `size_min/max` (`:181-190`), (4) `date_from/to` (`:191-200`, day granularity, `date_millis` `:111-119`). Warm-up: 3 calls discarded (page-in of the loaded session); then 20 measured, alternating filters to avoid branch-cache flattering.
- **(d) Tolerance:** Phase 0 records the first baseline (expected: hundreds of ms — O(N) clone + O(M log M) sort per call). Gate afterwards: median ≤ 500 ms absolute and no regression > ±40% (shared-runner noise; clone-heavy paths have allocation variance).
- **(e) Units/resolution:** ms; median/p95 over 20 calls; both in-call and end-to-end reported.

### 6.3 M21 — Paging latency

- **(a) Definition:** cost of fetching page k+1 after page k with the same filter.
- **(b) Formula:** per-offset latency `L(offset)` for offsets {0, 100_000, 500_000, 900_000} with `limit` ∈ {100, 1000} (`PageSpec`, `dto.rs:178-181`; `limit.clamp(1,10_000)` at `results.rs:266`); report the curve, and `page_ms_median` = median over 20 same-offset repeats.
- **(c) Procedure:** same as M20; note honestly that the implementation re-clones, re-filters and re-sorts per call (`results.rs:253-262`), so paging latency is expected ≈ filter latency + skip/take cost (`:267-271`) — the metric exists precisely to quantify that and to catch any future paging optimization.
- **(d) Tolerance:** report-only in Phase 0; later gate = no per-page growth with offset (curve flatness) beyond ±40%.
- **(e) Units/resolution:** ms per offset; curve of 4 points × 2 limits.

### 6.4 M22 — Count-only latency

- **(a) Definition:** cost of `count_results` — the no-serialization count path.
- **(b) Formula:** median wall time over 20 calls.
- **(c) Procedure:** **NOT EMITTED — `count_results` returns bare `u64` with no elapsed field** (`results.rs:282-292`); the harness wall-clocks the call (IPC end-to-end timing includes the bridge; add an `elapsed_ms` to a `CountResult` DTO in `crates/diskwizard-ipc/src/` only if in-call breakdown is ever needed — optional). The call still performs the full clone + linear scan (`results.rs:283-291`), so it is expected to track M20 minus sort/serialize.
- **(d) Tolerance:** same as M20 (±40%, report-first).
- **(e) Units/resolution:** ms, median over 20.

---

## 7. Session metrics (.rsf)

Format under test: `SessionFile {version: 1, meta, params, nodes: Vec<FileNode>, paths: BTreeMap<u64,String>}` written as **pretty JSON** (`serde_json::to_vec_pretty`, `state.rs:479`) by `save_session` (`state.rs:450-484`), auto-saved at every scan finish/cancel (`state.rs:973-976`); loaded by `load_session` (`state.rs:486-551`). Caveats that shape the metrics: `list_sessions` re-parses every `.rsf` per call (CORE-STATE G5); a loaded session cannot preview/recover (no volume, CORE-STATE G4); **there is no scan-resume-from-session** — `load_session` marks the job `completed` immediately (`state.rs:537-539`) and the core SQLite `SessionStore` with checkpoints is unwired (CORE-STATE G3).

### 7.1 M23 — Save time

- **(a) Definition:** wall time of `save_session` for a live scan result set.
- **(b) Formula:** `save_ms = t(return of save_session) − t(call)` at node counts {10k, 100k, 1M}.
- **(c) Procedure:** **NOT EMITTED — `save_session` records no timing** (`state.rs:450-484`); the harness wall-clocks the call (direct call in the IPC test harness, or around the Tauri command `save_session`, `src-tauri/src/commands.rs:189`). Components for the report: pretty-JSON serialization (`state.rs:479`) + file write (`:481`) — measured as one number, plus file size on disk (`SessionMeta` has no size field; the harness stats the file).
- **(d) Tolerance:** no absolute gate in Phase 0 (first baseline at each node count); afterwards regression gate ±25%.
- **(e) Units/resolution:** ms; also bytes (file size) as a secondary output.

### 7.2 M24 — Load time

- **(a) Definition:** wall time of `load_session` until the job is queryable.
- **(b) Formula:** `load_ms = t(load_session returns) − t(call)`; plus `first_query_ms` = time to the first successful `query_results` after load (captures dto/index rebuild laziness if any).
- **(c) Procedure:** **NOT EMITTED — `load_session` records no timing** (`state.rs:486-551`); harness wall-clock. The path includes file read (`:494`), parse (`:496`), dto rebuild (`:517-527`), index rebuild (`:528-533`), paths (`:534-535`).
- **(d) Tolerance:** first-baseline then ±25% regression gate; `first_query_ms` report-only.
- **(e) Units/resolution:** ms.

### 7.3 M25 — Resume time (two honest definitions)

- **(a) Definition:**
  1. **pause→resume latency (exists today):** time for a paused scan to continue streaming after `resume_scan` (`state.rs:403-412`).
  2. **session-continue resume (NOT IMPLEMENTED):** stopping mid-scan, loading the session, and continuing the scan to completion — **N/A today**: `load_session` produces a terminal `completed` job (`state.rs:537-539`) and nothing in the product resumes a walk from `scan_state` (CORE-STATE G3; the SQLite checkpoint store is dead code). The metric is defined but marked N/A until the feature exists; the sheet does not pretend.
- **(b) Formula:** (1) `resume_ms = t(first progress event after resume call) − t(resume call)`; (2) N/A.
- **(c) Procedure:** (1) harness pauses at fraction 0.3 (event `overall_progress ≥ 0.3`, `dto.rs:72`), calls `resume_scan` (`state.rs:403`), timestamps the next sink event (pause/resume broadcast at `state.rs:399,410`; engine parks in 25 ms sleeps, `scan/mod.rs:120-122` — so expect ≤ ~25–50 ms).
- **(d) Tolerance:** (1) gate ≤ 100 ms; (2) N/A.
- **(e) Units/resolution:** ms.

### 7.4 M26 — Save/load round-trip correctness (session fidelity)

- **(a) Definition:** a saved-then-loaded session must present exactly the same result set as the in-memory original.
- **(b) Formula:** round-trip passes iff set equality on TWO keys:
  - **primary (node identity):** `{(record, name, size, deleted, category, confidence) : node ∈ FileNode}` pre-save == post-load (the .rsf round-trips `FileNode` verbatim — serde round-trip of the frozen v1 format, `state.rs:616-624`);
  - **secondary (query surface):** `{(path, size_bytes, origin) : dto ∈ query_results(all)}` pre-save == post-load (paths from the `paths` map, `state.rs:623`, re-attached `:517-527`).
- **(c) Procedure:** IPC test harness: complete a scan, snapshot `query_results` (unpaged, filter-none) + the job's `nodes`/`paths`, `save_session`, drop the job, `load_session`, re-query, compare sets. Any diff prints the exact differing records (never just a boolean).
- **(d) Tolerance:** exact equality — gate = 100% (any mismatch is a data-loss regression).
- **(e) Units/resolution:** boolean + counts of differing records (integer).

### 7.5 M27 — Resume correctness (paused-resumed scan vs uninterrupted scan)

- **(a) Definition:** a scan that was paused mid-walk and resumed must produce the identical result set as an uninterrupted scan of the same image. (Session-continue resume: N/A per M25(2).)
- **(b) Formula:** pass iff **set equality on (path, sha256)** pairs of recovered outputs (the recovery-level key the suite uses for cross-tool comparisons) AND set equality on node identity — `{(record, name, size, deleted, category, confidence)}` from the two `scan.json` node lists (dw-e2e `NodeOut`, `dw-e2e.rs:90-98`). Node id = MFT record number (the IPC node id is literally `mft-{record}`, `results.rs:70`), which is stable across runs on the same image; (path, sha256) additionally catches recovery-path divergence. Both keys must pass.
- **(c) Procedure:** harness runs dw-e2e scan twice on the same image: (run A) uninterrupted; (run B) via the IPC harness with pause at 0.3 and resume (or via a core-level harness toggling `ScanControl.pause`, `scan/mod.rs:85-88`); compare both key sets. For recovery-level, run recover on both scan states and compare `(normalized_path, sha256)` sets.
- **(d) Tolerance:** exact equality (gate); any drift = dropped-node regression.
- **(e) Units/resolution:** boolean + diff counts.

---

## 8. Statistical protocol (cross-cutting)

### 8.1 Repetitions (N per scenario-metric)

| Metric class | N | Why |
|---|---|---|
| Content metrics (M1–M9: recall, precision, F1, categories, name/path/timestamp, integrity, FPR) | **1 scored run + 1 verification repeat** | Content comparisons are deterministic (same image bytes, same code); the second run exists only to catch nondeterminism — if the two differ, the scenario is flagged and re-run, never averaged. |
| Time metrics, Linux sandbox (M12–M19) | **5** (median-of-5, both in-process and fresh-process series) | Matches PERF-BASELINE §6.3, the binding precedent; 5 separates median from outliers at ~µs–ms scales. |
| Time metrics, Windows CI runners (M12–M19) | **3** | Real-device scenarios cost minutes each (partition/format/seed/delete, `windows-e2e/phase1.ps1`); 3 gives a defensible median at CI-budget cost. |
| Scenarios with setup > 10 min | **1, flagged** | Documented as single-shot in `notes`; no median claimed. |
| Memory (M15–M16) | **3** | VmHWM/VmRSS vary with allocator timing; 3 catches the shape. |
| Streaming cadence (M19) | **3 scans, events pooled** | Event traces are plentiful (thousands); pooling across 3 scans gives a stable p95. |
| Filter/query (M20–M22) | **3 warmup + 20 measured calls** per scenario | Calls are cheap; 20 supports p95. |
| Session (M23–M27) | **3** for timings, **1** for correctness (deterministic) | Timing needs a median; set equality does not. |
| Confidence calibration (M10–M11) | **1** (deterministic join), n per bin reported | It is a join of two deterministic artifacts. |

### 8.2 Warmup policy

- One **full discarded scan** per image before any timed series (page-cache + allocator warmup; justified by PERF-BASELINE §3.2's observed artifacts: in-process runs 2–5 carry a 74–118 ms bitmap-load stall after a ~220 MB heap churn, and run 1 of a fresh process is the fastest). Warmups are recorded in `repetitions` with `index: -1` — kept, never silently dropped.
- Fresh-process series keep the cold first run and report it **separately** (it is the honest cold number, not an outlier to discard).
- Filter scenarios: 3 discarded calls after `load_session` (page-in of the parsed session).

### 8.3 Median vs mean; variance handling

- **Median** is the reported central value for every time/throughput/latency/memory metric (robust on shared hardware). **Mean** is reported only for count-based rates when N ≥ 3 and CV < 5%, and always next to the median, never instead of it.
- p95 is only computed where N ≥ 20 (filter calls) or from pooled event traces (M19); otherwise "p95: n/a (N too small)" — never a p95 from 3 points.
- **All raw runs are printed** in the artifact (PERF-BASELINE §6.4: every number with the exact command; no cherry-picking). Spread = min/median/max per metric; CV% when mean is shown.
- A regression/gain is only called when the medians differ by more than the metric tolerance **and** the raw run ranges do not overlap (PERF-BASELINE §6.4 rule).

### 8.4 Machine-noise honesty note (binding)

GitHub-hosted runners are **shared, variable hardware** (public-repo windows-latest class: 4 vCPU / 16 GB RAM / 14 GB SSD, PERF-BASELINE §1.2, docs fetched 2026-11-30; the 2-core figure is the private-repo class and does not apply). Consequently:

- Throughput and memory comparisons across CI runs get **wide tolerances**: throughput ±30%, latency median ±25%, latency p95 ±50%, memory ±15%, CPU time ±20%.
- **Cross-tool comparisons are valid only within one CI job** — DiskWizard, ntfs-recover, mft-rescue and TSK must run in the same runner instance on the same image files; never compare a tool's Tuesday run against another tool's Thursday run.
- The Linux sandbox numbers are **engine-efficiency ceilings** (warm page cache, buffered overlayfs I/O — PERF-BASELINE §7): tighter tolerances (±10%) apply there, and they must never be presented as disk throughput.
- Every run records `environment {runner, cpu, ram, os, disk}` (§2) so any later re-analysis can re-bucket by hardware class. Windows run-to-run variance is not yet quantifiable (all device-e2e runs to date failed before phase 1 — PERF-BASELINE §4); the first green phase-1 run establishes the Windows baseline.

### 8.5 Clock discipline

Durations come from monotonic clocks only (Rust `Instant`, PowerShell `Stopwatch`). ISO-8601 strings (`ScanState.started_at/completed_at`, `dto.rs:93-95`; `RecoveryReport.started_at/finished_at`, `dto.rs:298-299`) are metadata for correlation, at millisecond truncation — **never** subtract them to derive a duration.

---

## 9. Consolidated tolerance table

| ID | Metric | Tolerance (gate) | Basis |
|---|---|---|---|
| M1 | recall (deleted) | 1.000 canonical; −2pp comparative | deterministic content |
| M2 | precision | report → −2pp after baseline | content |
| M3 | F1 | follows M1 | derived |
| M4 | per-category recall | 1.000 per category with n ≥ 3 | content |
| M5 | name preservation | 1.000; 0.95 collision scenario | content |
| M6 | path preservation | 1.000 non-orphan | content |
| M7 | timestamp | N/A until ground truth; then ts_1s ≥ 0.95, ts_exact 1.000 (DW) | content |
| M8 | integrity | 1.000 canonical | content |
| M9 | FPR | garbage/anti-target = 0; system ≤ 1%; other-user = 0 seeded | content |
| M9.7 | live sanity | 1.000 | content |
| M10–11 | calibration | report-only; ordering violation flagged | diagnostic |
| M12 | scan throughput | Linux ±10%; runners ±30% | PERF-BASELINE §3.2 spread / shared HW |
| M13 | first result | ≤ 100 ms; ±50% | baseline 0.05 ms, §5 PERF-BASELINE |
| M14 | complete latency | ±25% Linux / ±30% runners | shared HW |
| M15 | peak memory | ±15% | allocator + runner variance |
| M16 | steady memory | ±10% / ±15% | same |
| M17 | CPU time | ±20%; thread count exact (1) | PERF-BASELINE §3.2 |
| M18 | cancel | ≤ 5 ms at 30%; partials > 0 | PERF-BASELINE §3.3 (2.19 µs) |
| M19 | cadence | p95 ≤ 250 ms in quick-index; max report-only | G7 gap; streaming ref 200 ms |
| M20 | filter latency 1M | first baseline, then median ≤ 500 ms, ±40% | clone+filter architecture |
| M21 | paging | report-only → curve flatness ±40% | same |
| M22 | count latency | ±40% after baseline | same |
| M23 | save time | ±25% after baseline | I/O bound |
| M24 | load time | ±25% after baseline | parse bound |
| M25 | resume | ≤ 100 ms (pause-resume); session-continue N/A | engine parks 25 ms |
| M26 | round-trip | exact equality | correctness |
| M27 | resume correctness | exact equality (both keys) | correctness |

---

## 10. Gap register (every NOT-EMITTED item, with the file to change)

| # | Missing | File to add it to | Workaround until added |
|---|---|---|---|
| G-M7a | Manifest ground-truth mtime | `crates/diskwizard-testkit/src/seed.rs` (`E2eManifestEntry`, :19-26) + `windows-e2e` seeding (pin LastWriteTime) | M7 = N/A |
| G-M7b | Distinct per-file NTFS times in local images | `crates/diskwizard-testkit/src/lib.rs` (`attr_file_name` fixed 1970 times, :141-143; add $STANDARD_INFORMATION) | M7 = N/A locally |
| G-M7c | Times in the dw-e2e report | `crates/diskwizard-testkit/src/bin/dw-e2e.rs` (`NodeOut`, :89-99; `node_out`, :162-174 — engine already parses `FileNode.times`, `scan/mod.rs:44`) | use IPC `ResultNode.modified_at` (`dto.rs:121`) |
| G-M6 | `TreeStats` (orphans/cycles) discarded by dw-e2e | `crates/diskwizard-testkit/src/bin/dw-e2e.rs:147` (bind + emit `tree_stats` in `ScanOut`) | derive orphan count from `Lost Files/` prefixes |
| G-M8 | Per-file hash in the IPC recovery report | `crates/diskwizard-ipc/src/results.rs` (`RecoveryItem`, `dto.rs:267-274`) — add sha256; also fix hardcoded `verified: true` (`results.rs:795`, CORE-STATE G17) | harness re-hashes `saved_as` |
| G-M10 | `EntryResult` lacks MFT record (join key) | `crates/diskwizard-testkit/src/bin/dw-e2e.rs` (`EntryResult`, :392-402 — add `record: u64`) | join on normalized `node_path` |
| G-M12 | True volume bytes scanned (IPC `bytes_scanned` synthetic: `state.rs:818,877,902`; CORE-STATE G8) | `crates/diskwizard-ipc/src/state.rs` (count real `read_at` bytes via the device layer) — optional | MFT-bytes definition + device census (harness) |
| G-M13 | First-result latency field | optional in `crates/diskwizard-core/src/scan/mod.rs` (`ScanSummary`) | harness timestamps first `on_node` / first event |
| G-M19 | Event timestamps | optional `emitted_at` in `ScanProgressEvent`, `crates/diskwizard-ipc/src/dto.rs:67-84` | harness arrival timestamps (default, adequate) |
| G-M22 | Count-only elapsed | optional DTO in `crates/diskwizard-ipc/src/results.rs:282-292` | harness wall-clock |
| G-M23/24 | Session save/load timing | `crates/diskwizard-ipc/src/state.rs:450-484,486-551` (or leave to harness) | harness wall-clock (default) |
| G-M25(2) | Scan resume from session (mid-walk continue) | product feature (CORE-STATE G3; SQLite `SessionStore` exists unwired) | N/A — honestly reported |
| — | IPC grades `excellent`/`unknown` never emitted (CORE-STATE G19; `results.rs:31-40`) | `crates/diskwizard-ipc/src/results.rs` if ever needed | calibration bins = 3 engine grades |
| — | `RecoveryProgressEvent.failed_count/skipped_count` hardcoded 0 (`results.rs:873-874,914-915`; CORE-STATE G13) | `crates/diskwizard-ipc/src/results.rs` | do not use for recovery metrics |
| — | 1M-node image impossible with repo builder (16 MiB cap, `lib.rs:265` + assert `:301-304`) | do NOT change the product builder; use the harness parity builder (PERF-BASELINE §1.3) or the synthetic `.rsf` (§6.1) | synthetic `.rsf` is the primary method |

---

## Sources

- `crates/diskwizard-testkit/src/bin/dw-e2e.rs` (report shapes `ScanOut`/`NodeOut`/`EntryResult`/`RecoverResults`, timing, outcome strings, recycle matching).
- `crates/diskwizard-ipc/src/dto.rs` (wire DTOs incl. `ScanProgressEvent`, `ResultNode`, `ResultsPage.elapsed_ms`, `RecoveryReport`), `src/state.rs` (scan job machinery, synthetic `bytes_scanned`, sessions `.rsf`, pause/resume/cancel), `src/results.rs` (clone+filter queries, confidence grading, recovery jobs), `src/lib.rs` (ISO-8601, recording sinks).
- `crates/diskwizard-core/src/scan/mod.rs` (`FileNode`, `Confidence`, `ScanSummary`, `quick_scan`, progress interval, `build_paths`), `src/classify/mod.rs` (category map, magic sniff), `src/recover/mod.rs` (`RecoveryOutcome`, verify loop, sanitize/collision naming), `src/ntfs/filename.rs` + `src/ntfs/mod.rs` (FileTimes, 100ns→ms truncation).
- `crates/diskwizard-testkit/src/seed.rs` (manifest ground truth), `src/lib.rs` (image builder caps, fixed timestamps), `windows-e2e/phase1.ps1` (real-device runner).
- Prior audits: `worklog/CORE-STATE.md` (gaps G3/G4/G5/G7/G8/G13/G17/G19/G32/G33), `worklog/PERF-BASELINE.md` (harness protocol, baselines, runner hardware, §6 binding protocol), `worklog/AUDIT-QUALITY.md` (error-surface findings B-1/B-2, class 10).
