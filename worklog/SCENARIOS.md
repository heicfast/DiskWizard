# SCENARIOS — realistic benchmark scenario matrix for DiskWizard NTFS recovery (Phase-0 audit, agent D, 2026-12-01, tip b27fb7e)

Purpose: define the FULL scenario matrix the benchmark harness will construct and
measure. Every construction step is grounded in machinery that already exists and
has run on the `windows-latest` runner (`crates/diskwizard-testkit/windows-e2e/*.ps1`,
driven by `.github/workflows/device-e2e.yml`), or is explicitly marked
**[to verify in first CI run]**. Every expected outcome is defined by the *disk
state*, never by what the engine currently does; the engine's actual behavior is
*measured* against it.

Honesty anchors (see §2.4, §5):
- Known engine reality at this tip: on real VHDs, **deleted-file recovery yields
  correct sizes with 100% zero content; live and recycle-bin recovery are
  byte-identical** (same signature as the pre-fix TRIM artifact documented at
  `common.ps1:41-49`, run 46529066159). The scenario set is designed so this
  defect is *measured* (outcome class `zero-filled`), not hidden and not faked.
- The device-e2e workflow is currently red at HEAD for an unrelated engine bug
  (`worklog/AUDIT-WINDOWS-API.md:14`, D1, `raw.rs:202-242` read_at chunk bug) —
  so "proven on runner" below means *proven by the phase design and past runs*,
  not "green at this commit".

---

## 0. Machinery baseline — what already works on the runner (all citations verified)

| Capability | Evidence |
|---|---|
| FIXED-size VHD via diskpart (`create vdisk type=fixed`), attach/detach, MBR or GPT, real NTFS format, drive letter | `common.ps1:33-69` (`New-DwVhd`), `common.ps1:79-87` (`Mount-DwVhd`); exercised at 768 MB MBR (`device-e2e.yml:33`) and 512 MB GPT (`device-e2e.yml:38,43`) |
| TRIM disabled for the VHD lifecycle (`fsutil behavior set disabledeletenotify 1`) | `common.ps1:50-52`; without it every deleted non-resident file read back as zeros (run 46529066159, `common.ps1:41-49`) |
| Seeded deterministic file content (seeded PRNG, 1 MiB chunks) + SHA-256 measured after write (never assumed) | `common.ps1:89-120` (`New-DwSeedFile`) |
| Deterministic multi-run fragmentation via round-robin 1 MiB appends | `common.ps1:122-163` (`New-DwFragSet`), used at `phase1.ps1:35`, `phase2.ps1:33` |
| Permanent delete = Shift+Delete semantics | `phase1.ps1:75` (`Remove-Item -Force`) |
| Recycle-bin delete via the real shell API (with recorded-reason fallback) | `phase1.ps1:54-65` (`Microsoft.VisualBasic.FileIO.FileSystem::DeleteFile` + `RecycleOption::SendToRecycleBin`), fallback `phase1.ps1:66-72` |
| Folder delete with contents | `phase1.ps1:79` (`Remove-Item -Recurse -Force`) |
| Volume-cache flush before every raw-device read | `phase1.ps1:91-98`, `phase3.ps1:33-36` (run 46524023960) |
| Engine scan → learn a file's MFT record number → corrupt exactly that record through the detached VHD file at `partition_offset + mft_offset + record*record_size` (fixed VHD = linear disk bytes) | `phase2.ps1:47-67` (0xEE fill of one record, survivors byte-identical, target `gone`) |
| Quick format (Format-Volume without `-Full`) + "no phantom user files" assertion | `phase3.ps1:22-30` (format), `phase3.ps1:41-55` (phantom check — PROVEN on this runner that quick format resets the MFT-visible user file set) |
| Manifest ground truth `{path,size,sha256,expect}` with `expect ∈ live|deleted|recycle|gone`, enforced by dw-e2e exit code; additive JSON keys are safe (parser reads keys individually) | `common.ps1:114-119`, `common.ps1:165-186`, `seed.rs:14-26`, `dw-e2e.rs:394`, `dw-e2e.rs:454`, semantics `dw-e2e.rs:484-608`, exit codes `dw-e2e.rs:18` |
| MFT record reuse is real and must be ordered around (recycle $R/$I creation steals freed records) | `phase1.ps1:44-50` (run 46526525092) |
| Current VHD sizes in CI: 768 MB (17 entries, ~29 MB data) and 512 MB (8 entries, ~13 MB); job `windows-latest`, `timeout-minutes: 45` incl. build | `phase1.ps1:27-40`, `phase2.ps1:27-34`, `device-e2e.yml:19-20` |
| Engine scan emits per-node `record/name/path/deleted/size/confidence/category/parent_record` (NO runlist in scan.json) | `dw-e2e.rs:88-99` (`NodeOut`) — runlists exist only in the in-memory `FileNode` (`scan/mod.rs:42`, CORE-STATE.md:33) |
| Engine is an MFT walk only: no deep scan, no carve, no named-$DATA (ADS), no decompression; deleted confidence from resident/sparse/$Bitmap-free-ratio; recovery bounded by `initialized.min(size)`; orphans flatten into `Lost Files/<name>` | CORE-STATE.md:9, CORE-STATE.md:24, G20 (`CORE-STATE.md:157`), G26 (`CORE-STATE.md:165`), §6 (`CORE-STATE.md:70`) |

Scaling notes (same code path, size only — **[to verify in first CI run]**):
2048 MB VHD, 233-file / 908 MB corpus, `-AllocationUnitSize 4096` (today `Format-Volume`
is called without it, `common.ps1:66`; documented NTFS default on a 2 GiB volume is
4 KiB — the harness will pass it explicitly and assert `fsutil fsinfo ntfsinfo Y:`
"Bytes Per Cluster: 4096" in pre-flight).

---

## 1. Shared seed corpus (identical for every seeded scenario)

Written by a new `windows-e2e/seed-corpus.ps1` that reuses `New-DwSeedFile` /
`New-DwFragSet` / `Write-DwManifest` (`common.ps1:89-186`) unchanged.

### 1.1 File mix and size distribution (exact; totals computed, not estimated)

4 size tiers, 233 primary files, 908.2 MB (0.89 GiB) of file data:

| Tier | Count | Bytes | Contents |
|---|---|---|---|
| ≥50 MB ("a few") | 4 | 420 MB | `media/drone_4k.mp4` 150 MB; `media/vacation_full.mov` 120 MB; `scans/family_archive.tif` 90 MB; `audio/studio_session.wav` 60 MB |
| 1–50 MB ("fewer") | 26 | 443 MB | RAW `photos/raw/IMG_4021.CR2` 24, `DSC_0815.NEF` 26, `A7III0123.ARW` 28; video `clip_beach.mp4` 40, `timelapse.mkv` 33, `clip_city.mp4` 25, `graduation.mov` 18, `old_camera_1998.avi` 12; audio `concert.flac` 38, `album.flac` 32, `podcast_ep142.mp3` 12, `demo_track.mp3` 9, `voice_memo_2026-03-25.wav` 8; archives `photos_2025.zip` 22, `incremental.zip` 11, `bundle.7z` 15, `installers.rar` 19; docs `annual_report.pdf` 6, `manual_2025.pdf` 4, `thesis_draft.docx` 2, `tax_2025.xlsx` 2, `keynote_2026.pptx` 5; SQLite `Lightroom Catalog/Catalog 2026.lrcat` 20, `db/app_data.db` 14; `photos/panorama.png` 15; (`hero_banner.jpg` 3) |
| 4 KB–1 MB ("many") | 125 | 45.1 MB | 48 JPEG (~300 KB), 26 PNG (~500 KB), 12 HEIC (~700 KB), 12 DOCX (~120 KB), 8 XLSX (~200 KB), 6 PPTX (~400 KB), 6 PDF (~500 KB), 2 small ZIP (~600 KB), 4 `Thumbs.db` (24 KB), 1 small `.db` (600 KB) |
| <4 KB ("many") | 78 | 123 KB | 18 `.py`, 16 `.rs`, 14 `.ts`, 12 json/md/txt, 6 `.log`, 6 `desktop.ini`, 2 `~$lock.docx` (162 B), 4 zero-byte sentinels |

Plus: **12 hard-link alias entries** (extra paths to existing files, no new data)
and **6 empty-folder sentinel entries** → **251 manifest entries** total.
On the 2048 MB VHD: ~916 MB used (44.7% of capacity, incl. ~8 MB NTFS metadata),
~1132 MB free — headroom for the overwrite scenarios (§3.8-3.10).

Content realism: `New-DwSeedFile` writes PRNG bytes (`common.ps1:101-111`). The
corpus seeder prepends real format magic before the PRNG payload (JPEG `FF D8 FF`,
PNG `89 50 4E 47`, PDF `%PDF-1.7`, ZIP `PK\x03\x04`, 7z `7z\xBC\xAF`, RAR `Rar!\x1A`,
MP4/MOV/MKV ftyp box, MP3 ID3, FLAC `fLaC`, WAV/AVI RIFF, SQLite `SQLite format 3\x00`,
DOCX/XLSX/PPTX = ZIP container) and writes plausible internal structure for the
first 4 KB of media formats. Rationale: the benchmark's later comparative leg
(reference tools) includes signature carvers; a quick format's value (§3.4) is
carve-grade. Hashes remain measured post-write (`common.ps1:117`), so realism
never weakens ground truth. **[to verify in first CI run]** none — this is a pure
harness change.

### 1.2 Fragmentation plan (deterministic by write pattern)

- `New-DwFragSet` round-robin 1 MiB appends (`common.ps1:122-163`) — proven to
  produce real multi-run extents (phase1/phase2 recover frag sets byte-identical).
- Frag set 1: the 4 tier-A files (150/120/90/60 MB interleaved).
- Frag set 2: the 3 RAW files (24/26/28 MB interleaved).
- Result: 7 fragmented files (~3% of files, ~60% of bytes — matches "large media
  files are the fragmented ones" reality). Manifest field `fragmented: true` for
  exactly these 7, `false` elsewhere (additive key, safe per `dw-e2e.rs:454`).
- Honesty note: interleaving forces extents to interleave on a filling volume
  (`common.ps1:122-126` comment); the harness does NOT assert an exact run count
  (NTFS placement is its own choice) — `fragmented` means "written interleaved",
  and the per-file run count is *measured* via `fsutil file layout` (§2.1).

### 1.3 Attribute plan (~5–10% each, disjoint sets over the 233 primary files)

| Attribute | Files (share) | Exact command | Verifiable ground truth |
|---|---|---|---|
| read-only | 16 (6.9%) | `Set-ItemProperty -LiteralPath $p -Name IsReadOnly -Value $true` | manifest `attributes` string (measured via `Get-ItemProperty`); recovered file content unaffected |
| hidden | 12 (5.2%) | `Set-ItemProperty -LiteralPath $p -Name IsHidden -Value $true` (equivalently `attrib +h`) | same; also tests that the walker does not skip hidden files |
| ADS (alternate data stream) | 14 (6.0%) | `Set-Content -LiteralPath $p -Stream 'Zone.Identifier' -Value '[ZoneTransfer]...'` on 8 files (realistic: mark-of-the-web) and `Set-Content -LiteralPath $p -Stream 'dw_notes' -Value <64-512 B>` on 6 files | **ADS content hash IS realistic to verify**: hash stream bytes via .NET `[IO.FileStream]` on `"$p:$stream"` (Get-FileHash has no `-Stream`; **[to verify in first CI run]** that `Get-FileHash -LiteralPath "$p:$stream"` also works — .NET stream path is the fallback). Manifest carries `ads: {name, size, sha256}`. Current engine decodes only unnamed `$DATA` (CORE-STATE.md:24) → ADS content expected-lost *for the current engine*; recorded in a separate capability counter, not the headline rate |
| hard links | 12 (5.2%) | `New-Item -ItemType HardLink -Path "Y:\Backup_2026-11\alias_k.jpg" -Target "Y:\DCIM\100CANON\IMG_00xx.jpg"` | **Hard-link shared clusters ARE realistic to verify**: both manifest entries carry the same `sha256` and the same cluster extents (fsutil layout shows both names mapping to one record). NTFS semantics used as ground truth: deleting ONE name leaves the record in-use under the surviving name and the clusters allocated — hard-link files are therefore EXCLUDED from all victim sets (§1.5); in every scenario both entries are expected `live`-equivalent with identical bytes |
| sparse | 12 (5.2%) | `fsutil sparse setflag $p` BEFORE writing; then write bytes [0, 25%) and [75%, 100%) of the logical size via `[IO.FileStream]` seeks, leaving the middle a hole | logical size + sha over LOGICAL bytes (reading materializes zeros); extents from fsutil layout show the hole. Current engine reads clusters only and bounds recovery by `initialized` (G20, CORE-STATE.md:157) → hole materialization is engine-dependent; sparse deleted files grade Low by design (CORE-STATE.md:24). Recorded in the capability counter |
| compressed | 16 (6.9%) | `compact /c /f $file` (classic NTFS compression; NOT `/exe` LZX) after the content write; cluster size must be ≤4 KiB (satisfied, §0) | manifest sha is over the UNCOMPRESSED bytes. Clusters hold compressed data, so byte-identical recovery requires decompression the engine does not have (CORE-STATE.md:24) → expected-lost-content *for the current engine*, separate capability counter; a full engine must decompress and hash-match |

Attribute files are excluded from victim sets EXCEPT read-only/hidden/ADS owners
(their deletion semantics are ordinary). Hard-link and sparse files are never
victims; compressed files are victims only in recent_permanent_delete (§3.1) so
the capability counter has a deleted-leg measurement too.

### 1.4 Directory tree plan (concrete skeleton)

```
Y:\                                    (label DWDATA)
├── DCIM\
│   ├── 100CANON\          IMG_0001..IMG_0026.JPG  (+ 1 CR2)
│   ├── 101NIKON\          DSC_0150..DSC_0163.JPG, DSC_0815.NEF
│   ├── 102SONY\           8 JPEG + A7III0123.ARW
│   └── MISC\              12 HEIC (IMG_1001.HEIC.., iPhone dump)
├── Lightroom Catalog\     ("Catalog 2026.lrcat" = SQLite; space in dir name)
│   ├── Previews.lrdata\   6 cached JPEG
│   └── backups\           1 small ZIP
├── 项目_2026_春\                  (CJK; levels 2-6 below)
│   ├── 拍摄_0325\
│   │   ├── 成品\         final JPEGs
│   │   └── RAW\
│   ├── 客户_交付\
│   │   ├── 📦 交付包_0325.zip   (emoji + CJK)
│   │   ├── 发票_2026年3月.xlsx
│   │   └── Отчёт_клиенту.docx   (Cyrillic)
│   └── 报告\最終版\      (mixed CJK/Japanese, depth 5-6)
├── Backup_2026-11\        photos_2025.zip, incremental.zip, hard-link aliases
├── media\                 drone_4k.mp4, vacation_full.mov, graduation.mov,
│   ├── clip_beach.mp4, clip_city.mp4, timelapse.mkv, old_camera_1998.avi
│   └── audio\             FLAC/MP3/WAV
├── scans\                 family_archive.tif
├── docs\
│   ├── annual_report.pdf, manual_2025.pdf, thesis_draft.docx, tax_2025.xlsx,
│   │   keynote_2026.pptx, café_menu.docx, naïve_notes.md   (Latin-1 accents)
│   └── "report (final) #3.docx", "a & b [1] v2!.txt"      (spaces, #, &, [ ], !)
├── db\                    app_data.db, small.db
├── dev\diskwizard\
│   ├── src\scan\mod.rs, src\ntfs\*.rs …   (16 .rs)
│   ├── tools\, tests\                     (18 .py, 14 .ts)
│   └── logs\                              (6 .log)
├── misc\
│   ├── screenshots\       (EMPTY)
│   ├── tmp\               (EMPTY)
│   └── 空フォルダ\        (EMPTY, CJK name)
├── config\                json/md/txt (12), desktop.ini (6)
└── deep\nest\d01_…\d02_…\ … \d10_…\archived_sensor_log_1998-06.bin
```

- Depth: 5–8 levels (root=1; `项目_2026_春\报告\最終版\…` and `deep\nest\…` hit 7–8).
- Long path: `deep\nest\` + 10 directories of 25 chars (`d01_abcdefghijklmnopqrstu`,
  `d02_…`, …) + 28-char file name = **304 chars total** (measured), > 260.
  Creation: `[IO.Directory]::CreateDirectory('\\?\Y:\deep\nest\d01_…')` and
  `[IO.FileStream]::new('\\?\Y:\deep\…\archived_sensor_log_1998-06.bin', …)` —
  the `\\?\` prefix bypasses MAX_PATH at the Win32 layer; the .NET FileStream
  pattern is exactly `common.ps1:103` (proven, minus the prefix). Hashing these
  files uses .NET `SHA256` over the same FileStream, NOT `Get-FileHash`
  (pwsh provider handling of `\\?\` — **[to verify in first CI run]**; .NET path
  is the safe default). The seeder asserts `[path].Length -gt 260` and throws
  otherwise, so the long-path property can never silently regress.
- Special/Unicode names: CJK (dirs+files), Cyrillic, é/ï accents, emoji (📦),
  spaces, `#`, `&`, `[ ]`, `!`, `~$` office lock files. Excluded by design:
  trailing dots/spaces and reserved names (CON, NUL) — Win32 path normalization
  makes them unreproducible, so they are not realistic corpus content.
- Empty folders (6): manifest entries with `kind: "dir"` and `size: 0`;
  expected only as *nodes* in scan.json (dw-e2e recover has no directory outcome
  other than `is-directory`, `dw-e2e.rs:512-513` — dir expectations are checked
  by the analysis layer against scan.json, not by the recover gate).

### 1.5 Deterministic victim selection (default, per scenario)

Sort the 251 manifest entries by path (ordinal); a file is a **victim** iff its
rank in that sorted list satisfies `rank % 3 == 0`. Result: ~77 files, ~303 MB
freed (computed: 233/3 files, 908/3 MB). Always spread across every directory,
tier and category by construction. Exclusions applied before the rule: hard-link
aliases and their targets, sparse files (§1.3). Scenarios may override the victim
set (stated per scenario); the override is a filter on the same sorted list, so
it stays deterministic. Nothing is ever "chosen at runtime".

---

## 2. Ground-truth mechanics

### 2.1 Manifest (written BEFORE any deletion — the harness's own measurements)

Extension of the existing entry (`common.ps1:114-119`, `seed.rs:19-25`) — additive
keys only, so dw-e2e's per-key parsing (`dw-e2e.rs:454`) is unaffected:

```json
{
  "path": "DCIM/100CANON/IMG_0003.JPG",   // volume-root-relative, forward slashes
  "size": 307200,                          // logical size
  "sha256": "<measured after write>",      // common.ps1:117 pattern — never assumed
  "expect": "live",                        // live|deleted|recycle|gone (unchanged)
  "kind": "file",                          // file | dir (dir only for the 6 sentinels)
  "parent": "DCIM/100CANON",               // derived from path
  "timestamps": { "created": "…", "modified": "…" },   // measured via Get-Item
  "attributes": "ReadOnly, Hidden, …",                 // measured via Get-ItemProperty
  "fragmented": false,                       // §1.2
  "extents": [ { "vcn": 0, "lcn": 12345, "clusters": 75 } ],  // fsutil file layout (§2.3)
  "resident": null,                          // set for files whose data is in-record
  "ads": [ { "name": "Zone.Identifier", "size": 184, "sha256": "…" } ],
  "hardlink_alias": null,                    // path of the twin entry, if any
  "sparse": false, "compressed": false
}
```

`resident` detection: size < ~700 B AND fsutil layout reports no data extents —
measured, not guessed (phase1's 100 B trash file survived as resident data,
`common.ps1:46`). `extents` for every non-resident file come from
`fsutil file layout <path>` (runner is elevated — diskpart already runs,
`common.ps1:12-19`), parsed into VCN/LCN/cluster-count triples.
**[to verify in first CI run]**: fsutil layout output parsing (English-locale
Windows Server runner; parser validated against `New-DwFragSet` files whose
multi-run shape is known from construction).

### 2.2 Expected-outcome file (written AFTER the scenario's decay step)

Same `Set-DwExpect` mechanism (`common.ps1:176-186`), extended into
`expected-outcome.json`: one line per manifest entry with the enforcement value
(`expect`) plus the reason:

```json
{ "scenario": "overwrite_50",
  "entries": [
    { "path": "DCIM/100CANON/IMG_0003.JPG", "expect": "deleted",
      "class": "recoverable", "reason": "record intact; clusters free; no overlap with decay extents" },
    { "path": "media/clip_beach.mp4", "expect": "gone",
      "class": "lost", "reason": "cluster overlap 24/40 MiB with decay\\new\\d0003..d0006 (lcn 81920-90112)" },
    { "path": "docs/notes.md", "expect": "gone",
      "class": "lost", "reason": "mft record reused (in-use flag set; name mismatch)" } ] }
```

Classes map onto dw-e2e's enforced values (`dw-e2e.rs:484-608`):
`recoverable → 'deleted'|'live'`, `recycle → 'recycle'`, `lost → 'gone'`.
`damaged` (§3.11) maps to `'deleted'` but is scored by the analysis layer, since
dw-e2e marks any sha-mismatch as failure (`dw-e2e.rs:529-536`) — a
`--allow-damaged` runner flag is a listed to-build if we ever want it CI-enforced.

### 2.3 How `expected-lost` is decided per scenario (deterministic where possible)

Four mechanisms, in this precedence:

1. **By construction** (no measurement needed): full_format (every cluster
   zeroed), mft_record_damage (the corrupted records are enumerated by the
   corruption loop itself), overwrite_100 (volume filled ⇒ every free cluster
   consumed ⇒ every victim cluster overwritten — verified, not assumed, by (2)).
2. **Cluster-overlap analysis** (overwrite_50/80, partial_overwrite): the decay
   step records the cluster set it touched — (a) for decay *files*: `fsutil file
   layout` of each decay file captured BEFORE those files are deleted;
   (b) for decay *byte writes* (partial_overwrite): the exact VHD byte range
   converted to LCN clusters. A victim is `lost` iff
   `extents(victim) ∩ decay_clusters ≠ ∅`; in partial_overwrite the overlap is
   by construction only the first N bytes of the first extent → `damaged`.
   This is engine-independent ground truth (Windows' own allocator view).
3. **MFT record reuse** (not deterministic — measured post-decay): after decay
   and before the engine scan, the harness reads each victim's record through
   the detached VHD file at `partition_offset + mft_offset + record*record_size`
   (the read-side of the proven phase2 offset formula, `phase2.ps1:58`) and
   checks the 4-byte `FILE` signature, the in-use flag, and that the record's
   filename still matches the manifest name. Reused/overwritten records →
   `lost (mft-record-reused)` with the observed state as the reason.
   **[to verify in first CI run]**: exact header flag offsets (validated against
   the engine's own parser in `crates/diskwizard-core/src/ntfs/mft.rs`).
4. **Scenario rule** (quick_format): the measured phase3 fact that the
   MFT-visible user set resets (`phase3.ps1:41-55`) makes every pre-format entry
   `lost` for an MFT-tier engine, with the carve potential recorded separately
   (data extents known from §2.1, trim disabled per `common.ps1:50`).

**Trim self-check (harness validity guard, every decay scenario):** after the
deletes + flush, the harness reads ONE known victim data cluster through the
detached VHD (phase2 byte-offset mechanism) and asserts the manifest bytes are
still there. If they read as zeros, the scenario is *invalid for hash-grade
scoring*: the harness marks the whole run `trim-invalidated` in results and
reports it — it never rewrites expectations to match zeroed disks. This makes
the current zeros-reality distinguishable from a TRIM regression.

### 2.4 Measured outcome classes (how the benchmark scores honestly)

dw-e2e's `results.json` already carries per-entry `outcome`, `sha256_match`,
`size_match`, `recovered_bytes` (`dw-e2e.rs:477-481`, `:525-536`). The analysis
step (post-run, on the recovered artifacts in the out-dir) classifies each
expected-recoverable entry into:

| Class | Definition | Meaning |
|---|---|---|
| `intact` | sha256_match && size_match | real recovery |
| `zero-filled` | size_match && !sha256 && artifact bytes are all 0x00 | **the current engine-reality class** (correct size, 100% zeros) |
| `corrupt` | size_match && !sha256 && non-zero content | partial overwrite / wrong clusters |
| `missing` | not-found / wrong-state / error | MFT-level loss |
| `phantom` | engine reports a file the expected-outcome marks lost | false positive |

`zero-filled` detection reads the recovered artifact (dw-e2e writes recovered
files to `--out-dir`, `phase1.ps1:109`) and tests the all-zero pattern plus
`recovered_bytes == size`. The headline scorecard is per-scenario
intact/zero-filled/corrupt/missing/phantom rates. Ground truth never changes
when the engine does: when the zeros defect is fixed, entries simply flip from
`zero-filled` to `intact` with zero ground-truth edits.

### 2.5 Circularity guards

- Cluster overlap and extents: from `fsutil file layout` (Windows), not the
  engine; scan.json does not even carry runlists today (`dw-e2e.rs:88-99`), so
  engine-as-oracle is impossible for this data.
- Record numbers for mft_record_damage: from the engine scan (the proven
  phase2 oracle pattern, `phase2.ps1:47-54`) — but only the *offset* is taken
  from it; the verdict (`gone`) is enforced by byte comparison of everything
  else, exactly as phase2 already does.
- A 20-file fsutil-vs-engine cross-check per run; any mismatch fails the
  harness (not the engine).

---

## 3. The scenario matrix

Common construction for every scenario (all grounded in §0):
`New-DwVhd -SizeMB 2048 -PartitionStyle MBR -DriveLetter 'Y'` (512 MB for
`empty`), cluster size pinned to 4096 (§0 scaling note), corpus per §1, manifest
per §2.1, `Write-VolumeCache` before every raw-device read (`phase1.ps1:98`),
engine driven as `plan`/`scan`/`recover` with exit-code gates (`phase1.ps1:101-110`).
Victim = §1.5 rule unless the scenario overrides. All deletes happen LAST in
construction order (no post-delete record churn unless the scenario is the
churn — the phase1 ordering lesson, `phase1.ps1:44-50`).

### 3.1 `recent_permanent_delete` — SMOKE

- **Story**: a photographer Shift-Deleted the `DCIM\100CANON` shoot folder plus
  the default victim set right after last Tuesday's shoot, immediately ejected
  the card, and ran a recovery tool the same day. Nothing else was written.
- **Construction**: default victims (~77 files, ~303 MB) deleted with
  `Remove-Item -LiteralPath <p> -Force` (`phase1.ps1:75`, proven), in
  path-sorted order, files before their parent folders. NO decay writes. Flush,
  scan, recover.
- **Ground truth**: all victims `recoverable` (freed MFT records intact, no
  post-delete MFT activity — nothing creates records after the deletes,
  `phase1.ps1:44-50`); all live files + aliases + compressed/sparse/ADS owners
  `live` byte-identical (live recovery is the proven class, `common.ps1:43-45`).
- **Difficulty / good-vs-bad**: baseline precision. Good: 100% of victims in
  class `intact`, full path tree (CJK, emoji, 304-char paths), correct
  live/deleted split, resident tinies recovered from in-record data. Bad:
  `zero-filled` (the current reality), missed records, `Lost Files/` flattened
  paths (CORE-STATE.md:70), live files misreported deleted.
- **Honest risk**: the zeros reality makes the likely *measured* headline
  "`zero-filled` 100% of victims" — recorded, not faked (§2.4). NTFS background
  activity (USN/$LogFile) allocates no new records after our deletes; if the
  record-reuse check (§2.3.3) ever finds reuse here, the entry is marked
  `lost (record reused)` — measured, with reason. Compressed victims will
  measure `corrupt`-or-`missing` until decompression exists (capability counter).

### 3.2 `recycle_bin_delete`

- **Story**: the same photographer pressed plain Delete (to Recycle Bin) on 26
  JPEGs of one shoot, kept shooting nothing, and removed the card before
  emptying the bin. The bin still holds the files.
- **Construction**: victim override = the 26 `DCIM\100CANON\IMG_*.jpg` files;
  each deleted via
  `[Microsoft.VisualBasic.FileIO.FileSystem]::DeleteFile($p, [UIOption]::OnlyErrorDialogs, [RecycleOption]::SendToRecycleBin)`
  (proven `phase1.ps1:54-65`, with the honest fallback `phase1.ps1:66-72` if the
  shell API is unavailable — the fallback records the reason and switches the
  class to `deleted`, it never fakes `recycle`). No decay. Flush, scan, recover.
- **Ground truth**: victims `recycle` — original path gone, some `$RXXXXXX.jpg`
  twin in `$Recycle.Bin\<SID>\` carries the exact bytes (dw-e2e's proven
  recycle semantics incl. case-insensitive `$recycle.bin` matching,
  `dw-e2e.rs:546-604`); live set byte-identical. Recycle is a *move*, not a
  free — the proven-fine class in the zeros reality.
- **Difficulty / good-vs-bad**: metadata fidelity. Good: recovers the `$R` twin
  AND surfaces original path/deletion time from the `$I` twin; keeps victims
  out of the "deleted-lost" bucket. Bad: recovers `\$R6XK931.jpg` with no
  original metadata, or double-counts `$I` metadata files as user files.
- **Honest risk**: $R/$I creation writes 2 new MFT records per victim — do
  recycle deletes with NO prior frees in this scenario (default construction),
  so record stealing cannot hit (the phase1 run 46526525092 lesson). `$I`-twin
  metadata matching is scored by the analysis layer (path/timestamp fields),
  not by dw-e2e's sha gate.

### 3.3 `delete_folder_with_contents` — SMOKE

- **Story**: a studio admin "cleaned up" the whole `项目_2026_春` client
  project and the `dev\diskwizard` tree with `rd /s /q` (60+ files across 5–6
  levels, CJK names, the 304-char path inside), then noticed the deliverables
  were still needed.
- **Construction**: victim override = every entry under `Y:\项目_2026_春\` and
  `Y:\dev\` (mechanically derived from the manifest by path prefix — counts are
  harness-computed at run time, never hardcoded); delete via
  `Remove-Item -LiteralPath 'Y:\项目_2026_春' -Recurse -Force` and the same for
  `Y:\dev` (`phase1.ps1:79`, proven). No decay. Flush, scan, recover.
- **Ground truth**: all files under the two roots `recoverable` (child records
  freed intact with $FILE_NAME → parent refs intact; recursive delete frees
  records but creates none — `Remove-Item -Recurse` deletes children first,
  parent last, no new records); live files byte-identical; the 3 empty-folder
  sentinels under the roots expected only as *deleted dir nodes* in scan.json
  (§1.4).
- **Difficulty / good-vs-bad**: tree reconstruction through deleted parents
  (the engine supports this — deleted parents are nodes, CORE-STATE.md:70).
  Good: full nested paths including CJK segments and the >260 path; empty dirs
  listed as deleted dirs. Bad: orphan-flattening into `Lost Files/<name>`
  siblings (CORE-STATE.md:70, G27 `CORE-STATE.md:166`), losing depth, or name
  mojibake (UTF-16 decode bugs).
- **Honest risk**: NTFS directory-index tombstone cleanup can remove child
  references from the parent index — records still hold $FILE_NAME with parent
  record numbers, so path reconstruction survives; where a parent record IS
  missing, measured outcome legitimately lands in `Lost Files/` and the
  analysis layer scores path fidelity, not just bytes. Long-path deletion by
  `Remove-Item -Recurse` on `\\?\`-created paths — **[to verify in first CI
  run]** (fallback: delete deepest-first with .NET `[IO.File]::Delete('\\?\…')`).

### 3.4 `quick_format`

- **Story**: the card showed a (spurious) "needs formatting" prompt; the user
  clicked Format with **Quick Format** checked (the Explorer default), then
  remembered a year of photos was on it and stopped.
- **Construction**: seed; manifest; NO file-level deletes (every entry is a
  victim); `Format-Volume -DriveLetter Y -FileSystem NTFS -NewFileSystemLabel
  'DWDATA2' -Force -Confirm:$false` (quick = no `-Full`; proven
  `phase3.ps1:29-30`); flush (`phase3.ps1:36`); scan.
- **Ground truth**: every entry `lost` for an MFT-tier engine — PROVEN on this
  exact runner: phase3's phantom check (`phase3.ps1:41-55`) shows the quick
  format resets the MFT-visible user file set. Data clusters are NOT zeroed and
  trim is disabled (`common.ps1:50`), so the outcome file also records the
  carve potential: `lost (mft) / carveable (data extents intact: lcn ranges …)`
  from §2.1 extents. The phantom check itself is reused as a gate: any user
  file found = `phantom`.
- **Difficulty / good-vs-bad**: this is the MFT-tier vs deep-scan separator.
  Good today: honest near-empty result, zero phantoms, no crash (already the
  phase3 gate). Good eventually: deep scan/carve recovers content (the engine's
  `Deep` stage exists but is never produced — CORE-STATE.md:9). Bad: fabricated
  phantom files or a crash on the fresh volume.
- **Honest risk**: low for the MFT claim (measured by phase3). Any future
  "carve-grade recoverability" expectation is bounded by the §2.1 extents and
  the format's metadata rewrite footprint (new $MFT/$Bitmap/etc. consume some
  old clusters) — until a carver exists, `carveable` is recorded, never scored.

### 3.5 `full_format`

- **Story**: the user prepared the drive for resale with a FULL format (Quick
  Format unchecked), then had second thoughts and unplugged mid-life — too
  late, the format completed.
- **Construction**: seed; manifest; `Format-Volume -DriveLetter Y -FileSystem
  NTFS -NewFileSystemLabel 'X' -Full -Force -Confirm:$false` (full format
  zero-fills the volume on Vista+ — documented Windows behavior; the flag is
  NOT exercised by the current phases — **[to verify in first CI run]**, incl.
  the ~2 GiB zeroing wall time); flush; scan.
- **Ground truth**: every entry `lost` **by construction** (§2.3.1): clusters
  zeroed, MFT reset. No overlap analysis needed; the trim self-check (§2.3)
  reads zeros *by design* here and skips its invalidation rule (full format is
  the one scenario where zeroed clusters are the expectation).
- **Difficulty / good-vs-bad**: the false-positive stress test under total data
  destruction. Good: zero recoveries, zero phantoms, clean summary counters, no
  crash. Bad: any recovered "file" (phantom) or a hang on the zeroed volume.
- **Honest risk**: whether `Format-Volume -Full` on a diskpart fixed VHD
  zero-fills 100% of clusters (vs. skipping the reserved MFT zone) — verified
  in the first CI run by reading sample victim clusters through the VHD; if any
  region survives, the surviving entries are re-marked by measurement, with the
  reason recorded.

### 3.6 `delete_partition`

- **Story**: the user opened Disk Management to extend C:, selected the wrong
  partition (the photo volume), clicked Delete Volume — the partition entry is
  gone, the space is unallocated — and stopped before creating anything.
- **Construction**: seed; manifest; NO file deletes (the whole volume is the
  victim); remove the partition entry: primary attempt `Remove-Partition
  -DiskNumber N -PartitionNumber P` (Storage cmdlet — **[to verify in first CI
  run]** that it leaves the partition-start bytes intact); guaranteed fallback,
  fully grounded: detach the VHD and zero exactly the 16-byte MBR partition
  entry at file offset 446 using the proven phase2 byte-write mechanism
  (`phase2.ps1:58-67`, 16 bytes instead of one record). The harness then
  verifies through the VHD file that the NTFS boot sector at the old partition
  offset is still intact (magic `NTFS    `) — if the removal tool zeroed it,
  the harness FAILS ITSELF rather than shipping a fake scenario. Re-attach,
  flush, scan `\\.\PhysicalDriveN`.
- **Ground truth**: data 100% intact including $MFT → every entry
  `recoverable` — *conditional on the tool locating the NTFS volume without a
  partition entry* (boot-sector signature search; `New-Partition` places the
  volume at the default 1 MiB alignment). The expected-outcome file records
  the condition explicitly: `recoverable (volume findable by signature)`. The
  current engine's parser needs the partition entry (device-e2e.yml:14-16
  describes the plan step as partition-parser-based), so the measured result
  is expected to be "volume not located" — recorded as the engine's score.
- **Difficulty / good-vs-bad**: the volume-location tier. Good: finds the boot
  sector by signature at candidate offsets, then recovers like
  recent_permanent_delete (nothing was even deleted). Bad: empty result with a
  crash, or silently scanning garbage.
- **Honest risk**: whether `plan`/`scan` fail cleanly (exit 2, `dw-e2e.rs:18`)
  on a partitionless disk — the harness treats nonzero plan/scan exit here as
  the *measured* outcome `volume-not-located`, not a harness error. Also GPT
  variant differences (protective MBR + GPT entry) — matrix keeps MBR only;
  a GPT variant is a listed extension.

### 3.7 `mft_record_damage` — SMOKE

- **Story**: the laptop crashed mid-write; on reboot chkdsk ran and "fixed" the
  volume — afterwards a set of files was simply gone. A bad-sector run had
  hit the MFT region and destroyed a documented subset of records.
- **Construction**: seed; default victims deleted (§1.5); flush; engine scan #1
  while attached to learn victim record numbers from scan.json (`record` field,
  `dw-e2e.rs:90` — the proven phase2 oracle pattern, `phase2.ps1:47-54`);
  detach; corrupt a DETERMINED SUBSET with 0xEE over exactly `record_size`
  bytes each at `partition_offset_bytes + mft_byte_offset + record*record_size`
  (proven `phase2.ps1:58-67`; all three values are scan.json volume fields,
  `dw-e2e.rs:126-128`): every 3rd victim in path-sorted order (26 of ~77) PLUS
  4 live records (one per size tier, chosen by the same rank rule). Re-attach
  (`Mount-DwVhd`, `common.ps1:79-87`), scan #2, recover.
- **Ground truth**: the 26 corrupted victims + 4 corrupted live files `lost`
  by construction (§2.3.1 — record destroyed: no name, no runlist; resident
  tinies lose their in-record data with the record); the remaining ~51 victims
  `recoverable`; all other live files byte-identical (phase2's proven
  "survivors byte-identical" property).
- **Difficulty / good-vs-bad**: damage isolation. Good: survives 30 corrupted
  records without aborting, counts them in the summary's `corrupt`/`torn`
  counters (CORE-STATE.md:9), recovers every untouched victim, and does not
  hallucinate files out of 0xEE soup. Bad: crash/abort, or records parsed from
  garbage appear as phantom files.
- **Honest risk**: 0xEE records may coincidentally parse (attribute walk is
  bounded at 1024 attributes — CORE-STATE.md:24 — so no runaway); the harness
  enforces outcomes, not counter values (counters are *measured*, honest even
  if inflated per G18, CORE-STATE.md:155). Record numbers come from the engine
  oracle — cross-checked per §2.5. $MFTMirr covers only records 0–3
  (CORE-STATE.md:9), so no rescue is expected (and none is assumed).

### 3.8 `overwrite_50`

- **Story**: the photographer Shift-Deleted the shoot folder **and kept
  shooting**: ~400 MB of new photos and clips landed on the card before they
  plugged in a recovery tool. (The classic "delete then reuse" case.)
- **Construction**: seed; default victims deleted (Remove-Item -Force); then
  DECAY: write new files `decay\new\d0001.jpg`, `d0002.mp4`, … of 16 MB each
  (PRNG content, magic bytes per §1.1) until `(Get-Volume -DriveLetter
  Y).Size*0.5` is reached — used ≥ 50% of capacity (post-delete used ≈ 613 MB
  → ≈ 411 MB of new data; computed, §1.1) — recording each decay file's
  `fsutil file layout` extents BEFORE deleting them; then delete the decay
  files (`Remove-Item -LiteralPath 'Y:\decay' -Recurse -Force`), flush, scan,
  recover.
- **Ground truth** per §2.3.2/§2.3.3: victims with NO cluster overlap and
  intact records → `recoverable`; any cluster overlap → `lost (cluster
  reused by decay write dXXXX, lcn range)`; reused records → `lost (record
  reused)` (~26 decay files allocate ~26+ new records from the freed pool of
  ~77 — some reuse WILL happen, run 46526525092 is the precedent). Live files
  unaffected → byte-identical.
- **Difficulty / good-vs-bad**: the honest partial-recovery test. Good:
  recovers exactly the non-overlapped subset as `intact`, and grades the
  overlapped-but-still-listed files LOW (the $Bitmap free-ratio check,
  CORE-STATE.md:24) — or drops them. Bad: claims recovery of overwritten
  files (the sha check exposes it), or misses the survivors.
- **Honest risk**: the NTFS allocator's placement order is NOT under harness
  control — "50%" fixes only the AMOUNT of new data, never WHICH victims die;
  the per-file verdict comes solely from measured overlap (§2.3.2). Note the
  deeper trap this scenario is built to expose: after the decay files are
  deleted, their clusters are FREE again, so $Bitmap-based confidence
  over-reports (bitmap cannot see reuse-then-free) — only content hashing
  (the harness's) reveals the truth. Expectation is never derived from the
  bitmap.

### 3.9 `overwrite_80`

- **Story**: same user, worse week: they deleted the shoot folder and filled
  the card to ~80% with a full day of 4K footage before trying recovery.
- **Construction**: identical to overwrite_50 except the fill target is used
  ≥ 80% of capacity (≈ 1025 MB of new data; computed §1.1). Same extent
  capture, delete decay files, flush, scan, recover.
- **Ground truth**: same mechanism; expected mix: the large majority of victims
  `lost` (≥1 GiB of new data over ~303 MB of freed victim clusters + ~1.1 GiB
  free space), a tail of high-cluster-region or recently-freed survivors
  `recoverable`. The exact split is measured, never predicted.
- **Difficulty / good-vs-bad**: honest near-zero with a small true-positive
  tail. Good: high precision on the survivors, low-confidence or absence for
  the lost. Bad: fabricating "recoveries" (phantom/intact-claims on overwritten
  data), or giving up entirely (missing the true survivors).
- **Honest risk**: same allocator-order caveat as §3.8; additionally, near-full
  volumes can trigger MFT growth into new records — all measured by §2.3.3.

### 3.10 `overwrite_100`

- **Story**: the card was deleted, then completely refilled (a full wedding
  shoot) — only then did anyone try recovery.
- **Construction**: identical, but the fill loop runs until the volume is FULL
  — 16 MB files then 256 KB files then a 1-byte file until the write throws
  (disk full, caught and recorded), ≈ 1435 MB of new data; record extents;
  delete decay files; flush; scan, recover.
- **Ground truth**: ALL victims `lost` **by construction** (§2.3.1): the fill
  consumed every free cluster, and every victim cluster was free after
  deletion. The construction is then VERIFIED by overlap analysis (§2.3.2):
  if any victim cluster survives (allocator skipping it), the entry is
  re-marked `recoverable` by measurement — the deterministic claim is the
  default, the measurement is the truth.
- **Difficulty / good-vs-bad**: the total-loss floor. Good: zero intact
  claims, zero phantoms, clean summary. Bad: any "recovered" file (only the
  sha check can prove fabrication — which it does), or a crash on a
  100%-full-then-emptied volume.
- **Honest risk**: the MFT zone is reserved (~12.5% default) and user data
  cannot occupy it at full — but victim *data* clusters are ordinary data-area
  clusters, so full coverage holds; a fragmented victim tail inside the MFT
  zone would be caught by the overlap verification and re-marked. Victim
  *records* may also be consumed by MFT growth — irrelevant (they are lost
  either way, reason recorded).

### 3.11 `partial_overwrite`

- **Story**: a half-failed restore: a clone-back job (or a bad-sector patch on
  the card) trashed the FIRST 32 KiB of a documented set of deleted files'
  extents — the tails are still on disk.
- **Construction**: seed; default victims deleted; flush; scan #1 (attached,
  phase2 oracle pattern) NOT needed for extents — extents come from the
  manifest (§2.1). Choose the damaged set deterministically: path-sorted
  victim list, every 7th index (0, 7, 14, …), skipping resident files (data
  in-record — partial overwrite of those is record damage, a different
  mechanism), hard-link/sparse files (§1.3), until 10 files with the tier mix
  {≥2 small-tier, ≥4 mid-tier, ≥2 tier-A}; if the walk misses the mix, continue
  to the next 7th index until it is satisfied (deterministic walk, no runtime
  choice). Detach; for each chosen file write 0xA5 (distinct from mft-damage's
  0xEE) over exactly **N = 64 sectors = 32 KiB = 8 clusters** at the START of
  its FIRST data run, via the VHD byte-offset mechanism
  (`partition_offset + lcn*4096`, the proven phase2 write path
  `phase2.ps1:58-67`); re-attach; flush; scan, recover.
- **Ground truth**: the 10 chosen files → class `damaged`: size must be
  correct, sha256 must NOT match, first 32 KiB = 0xA5, and the TAIL must be
  byte-intact — the harness re-derives the expected tail sha from the seeded
  PRNG (deterministic content, `common.ps1:101`) and checks the recovered
  artifact's bytes[32768:] (analysis layer; dw-e2e cannot enforce `damaged`
  today, §2.2). All other victims `recoverable`; live files byte-identical.
- **Difficulty / good-vs-bad**: damage honesty. Good: recovers the file at
  correct size and either flags low confidence / damaged, or (content-aware)
  validates the header region and reports a damaged file. Bad: reports a clean
  success — only content verification catches the lie, which is precisely why
  the manifest is hash-grade.
- **Honest risk**: the clusters are still FREE in $Bitmap (the write bypassed
  NTFS), so the engine has NO metadata signal — this scenario measures content
  validation, and for the current engine the expected measured outcome is
  `corrupt` (size-correct, sha-mismatch, 0xA5 prefix). That is stated, not
  hidden. Also: writing through the VHD requires the volume cache flushed and
  the disk detached (both proven in phase2's flow).

### 3.12 `healthy_live` — CONTROL (sanity/precision)

- **Story**: a healthy card, nothing deleted: the tool is run "just to see"
  what it finds (the most common real-world first contact).
- **Construction**: seed; manifest; NO deletion, NO decay; flush; scan,
  recover everything.
- **Ground truth**: all 233 files + 12 hard-link aliases `live` and
  byte-identical (dw-e2e enforces `!node.deleted` + sha, `dw-e2e.rs:493-536` —
  the proven-fine class); the 6 empty dirs present as dir nodes in scan.json;
  zero entries marked deleted; capability counters recorded (not headline):
  ADS streams, sparse hole materialization, compressed-content decompression,
  attribute/timestamp fidelity of recovered output.
- **Difficulty / good-vs-bad**: the precision ceiling and false-deleted rate.
  Good: 100% intact, 0 false "deleted" markings, full tree, correct
  categories. Bad: any live file marked deleted (origin precision), zero-byte
  live files graded `poor` (G19, CORE-STATE.md:156) — measured as a grade
  distribution.
- **Honest risk**: compressed/sparse live files will likely NOT hash-match
  with the current engine (no decompression; cluster-only reads vs logical
  size, G20 CORE-STATE.md:157) — they are recorded in the capability counter
  and explicitly NOT part of the headline live-recovery rate, with the reason
  documented in the outcome file. This is a measured engine gap, not a
  ground-truth change.

### 3.13 `empty` — CONTROL (false-positive)

- **Story**: a brand-new card, formatted once, never used — the tool is run on
  it before anything was ever written.
- **Construction**: `New-DwVhd -SizeMB 512 -PartitionStyle MBR -DriveLetter 'Y'`
  (`common.ps1:33-69`, proven), NO seeding; one dismount/remount cycle for
  realism; flush; scan. (No recover step — nothing to recover.)
- **Ground truth**: the volume is locatable and scannable; ZERO non-system
  user nodes. The phase3 phantom assertion is reused verbatim as the gate
  (`phase3.ps1:47-55`: no node that is not a directory, not `$*`-pathed, not
  `System Volume Information`).
- **Difficulty / good-vs-bad**: the false-positive denominator. Good: clean
  empty scan, summary counters consistent, no crash. Bad: ANY user file
  reported (phantom), or the scan failing on a healthy fresh volume.
- **Honest risk**: none material — phase3 proves the exact assertion shape on
  this runner; the only difference is a never-seeded volume (fewer records).

---

## 4. Runtime budget and SMOKE vs FULL

Per-scenario budget (VHD size, seed files, target wall time on `windows-latest`;
seed = 233 files / 251 entries / 908 MB everywhere except `empty`):

| Scenario | VHD | Seed | Target wall time |
|---|---|---|---|
| healthy_live | 2048 MB | 233 | ~3 min |
| empty | 512 MB | 0 | ~1 min |
| recent_permanent_delete (SMOKE) | 2048 MB | 233 | ~4 min |
| recycle_bin_delete | 2048 MB | 233 | ~4 min |
| delete_folder_with_contents (SMOKE) | 2048 MB | 233 | ~4 min |
| quick_format | 2048 MB | 233 | ~5 min |
| full_format | 2048 MB | 233 | ~6 min (incl. ~2 GiB zeroing) |
| delete_partition | 2048 MB | 233 | ~4 min |
| mft_record_damage (SMOKE) | 2048 MB | 233 | ~6 min (two scans + detach/reattach) |
| partial_overwrite | 2048 MB | 233 | ~5 min |
| overwrite_50 | 2048 MB | 233 | ~5 min (+~411 MB decay writes) |
| overwrite_80 | 2048 MB | 233 | ~7 min (+~1025 MB) |
| overwrite_100 | 2048 MB | 233 | ~8 min (+~1435 MB) |

- **SMOKE** (per this task's mandate): `recent_permanent_delete`,
  `delete_folder_with_contents`, `mft_record_damage` (~14 min) — plus the
  existing `selfcheck.ps1` raw-device guard (`selfcheck.ps1:15-28`). These can
  extend `device-e2e.yml` (current `timeout-minutes: 45`, `device-e2e.yml:20`,
  has headroom at the current 768/512 MB phase sizes; the 2048 MB scaling is
  **[to verify in first CI run]**).
- **FULL**: all 13 scenarios, ~62 min of scenario time + ~8–10 min build
  (cargo release build of dw-e2e, `device-e2e.yml:26-27`) → a separate
  `workflow_dispatch` workflow with `timeout-minutes: 120`, or a matrix of
  ~7 jobs (2 scenarios each, separate runners → no drive-letter conflicts)
  at ~20 min wall. Artifacts (scan.json, results.json, expected-outcome.json,
  scorecard.json) uploaded `if: always()` per the existing pattern
  (`device-e2e.yml:45-52`).
- SMOKE gate policy (honesty): exit-code enforcement ONLY for expectation
  classes the engine provably meets on the runner today — `live`
  (byte-identical, `common.ps1:43-45`), `recycle` ($R twins, `dw-e2e.rs:546-563`),
  `gone` (`phase2.ps1:70-82`), and zero-phantom (`phase3.ps1:47-55`).
  Deleted-content sha is *scored* from results.json (§2.4) — a CI gate on it
  would be permanently red until the zeros defect is fixed, which would make
  the gate meaningless. Gate flips to sha-strict when the defect is fixed.
  (Note: at tip b27fb7e the whole device-e2e job is red anyway from D1,
  `worklog/AUDIT-WINDOWS-API.md:14` — these budgets assume D1 fixed.)

---

## 5. Honesty ledger

Grounded in existing scripts/runs (no verification needed): §0 table — VHD
lifecycle, TRIM disable, seeded writes + measured hashes, fragmentation,
permanent/recycle/folder deletes, cache flush, engine-located record corruption
through the VHD file, quick-format phantom gate, manifest/expect semantics,
record-reuse ordering lesson, recycle $R matching, current CI sizes/timeout.

**[to verify in first CI run]** (each is a harness validation step, not a
design assumption):
1. 2048 MB VHD + 233-file/908 MB corpus wall times (§4) — same code path as the
   proven 768/512 MB phases.
2. `-AllocationUnitSize 4096` + `fsutil fsinfo ntfsinfo` assertion (§0).
3. `fsutil file layout` parsing into extents (§2.1) — validated against the
   known-shape `New-DwFragSet` files.
4. `Format-Volume -Full` zero-fill completeness + time (§3.5).
5. `Remove-Partition` leaving partition-start bytes intact (§3.6; VHD byte-write
   fallback is fully grounded).
6. `\\?\` long-path create + .NET hashing of 304-char paths (§1.4).
7. ADS stream hashing via `"$p:$stream"` .NET reads; optional Get-FileHash form
   (§1.3).
8. `compact /c` and `fsutil sparse setflag` on the VHD volume (§1.3).
9. MFT record-header flag offsets for the record-reuse byte check (§2.3.3) —
   validated against `ntfs/mft.rs`.
10. `Remove-Item -Recurse` deleting `\\?\`-created deep trees (§3.3; .NET
    deepest-first fallback).

Engine-reality notes (cited, not assumed fixed): MFT-walk only, no
carve/deep stage (CORE-STATE.md:9, G26 `CORE-STATE.md:165`); deleted-file
confidence from resident/sparse/$Bitmap-free-ratio (CORE-STATE.md:24);
recovery bounded by initialized size (G20, CORE-STATE.md:157); orphans flatten
to `Lost Files/<name>` (CORE-STATE.md:70, G27 `CORE-STATE.md:166`); ADS/named
$DATA unsupported (CORE-STATE.md:24); the zeros-on-real-VHD reality is
measured as class `zero-filled` (§2.4) and never baked into ground truth.

Sources: `crates/diskwizard-testkit/windows-e2e/{common,phase1,phase2,phase3,
selfcheck}.ps1`, `crates/diskwizard-testkit/src/{seed.rs,bin/dw-e2e.rs}`,
`crates/diskwizard-core/src/scan/mod.rs`, `.github/workflows/device-e2e.yml`,
`worklog/CORE-STATE.md`, `worklog/AUDIT-WINDOWS-API.md` (D1). Arithmetic
verified by `/home/z/my-project/scripts/scenarios_corpus_math.py` (tier
counts/bytes, capacity percentages, decay volumes, attribute shares, 304-char
long-path length).
