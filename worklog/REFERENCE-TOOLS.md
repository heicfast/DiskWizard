# REFERENCE-TOOLS.md — Phase-0 audit: reference NTFS-recovery tools

Agent B audit, 2026-12-01. Question: can three reference NTFS-recovery tools be invoked
**non-interactively** against a fixed NTFS disk image on a GitHub Actions ubuntu runner,
and how is their output parsed into the common metric shape
`{path, size, mtime, deleted?, extracted-bytes → sha256}`?

Local clones audited (tip commits):

| Tool | Clone | Commit | Language | License | Verdict |
|---|---|---|---|---|---|
| ntfs-recover | `ref/ntfs-recover` | 5072bbc729b293efc0b2070b38ad30c3b7e043cf | Rust | 0BSD | **COMPARABLE** (partition-only image; scan/list/extract only) |
| mft-rescue | `ref/mft-rescue` | 9b0e5ecc9d24ae9918f83e3a81e4a8616f610a22 | Python 3.10+ | MIT | **COMPARABLE, weak** (partition-only image; no deleted marker) |
| Sleuth Kit | `ref/sleuthkit` | 3dcb43668d811548206fbeaf5e0c9753202f672f | C/C++ | CPL 1.0 / IBM PL (CLI tools) | **COMPARABLE — gold standard** (whole-disk via mmls, or partition-only) |

Method note (honesty): the sandbox has no Rust/C toolchain, so all build and invocation
conclusions are **derived from source reading** unless explicitly marked "executed
locally". Executed locally: mft-rescue import / `--help` / unit tests (see §2.2), grep /
file reads in all three clones, and WebFetch of the three upstream GitHub READMEs
(github.com/mjgil-rust/ntfs-recover, github.com/hasithahaththella/mft-rescue,
github.com/sleuthkit/sleuthkit) which match the local clones. All citations are
`file:line` against the local clones under `/home/z/my-project/ref/`.

---

## 1. ntfs-recover (mjgil-rust/ntfs-recover)

### 1.1 What it is

Rust NTFS data-recovery tool ("rust-ntfs-recover", `ref/ntfs-recover/Cargo.toml:2`) that
brute-force scans a raw disk or image for MFT `FILE` records at every 1024-byte boundary,
reconstructs the directory tree from `$FILE_NAME` parent references, extracts file
content via decoded data runs, and can patch `$MFT` record 0 to make a corrupted volume
mountable again — four phases: scan / rebuild / extract / repair
(`ref/ntfs-recover/README.md:3-19`). ~3,500 lines of Rust, custom NTFS parser, no
`unsafe`, no `ntfs` crate (`ref/ntfs-recover/README.md:158-191`). Language: Rust,
edition 2021 (`ref/ntfs-recover/Cargo.toml:4`). **License: BSD Zero Clause (0BSD)**
(`ref/ntfs-recover/LICENSE:1-11`) — the most permissive license possible; zero CI/redistribution
concerns. Latest local commit is "add license" (5072bbc).

### 1.2 Build

```
cargo build --release          # binary: target/release/rust-ntfs-recover
```
(from `ref/ntfs-recover/README.md:25-29`). Pure Cargo project, no system libraries, no
FFI (`ref/ntfs-recover/Cargo.toml:7-18`). Locked deps
(`ref/ntfs-recover/Cargo.lock`): clap 4.5.57, rayon 1.11.0, memmap2 0.9.9,
indicatif 0.17.11, serde 1 / serde_json 1 / bincode 1, glob 0.3, anyhow 1, log 0.4,
env_logger 0.11.8. Release profile: opt-level 3 + LTO (`Cargo.toml:20-22`).

* **ubuntu-24.04 GitHub runner: yes (not executed locally — derived from source).**
  No OS-specific deps; needs only a recent stable Rust (edition 2021 + clap 4.5 ⇒
  Rust ≥ 1.74; use `dtolnay/rust-toolchain@stable`, which is the runner's preinstalled
  rustup toolchain anyway). The repo has **no CI of its own** (no `.github/` dir) — no
  upstream build evidence, only source analysis.
* **Windows: should build (not executed locally — derived from source).** All deps
  (memmap2, rayon, indicatif, clap) are cross-platform; no Unix-only API appears in
  `src/` (plain `std::fs`/`std::io` usage, e.g. `ref/ntfs-recover/src/extractor.rs:1-3`).
  Image-file paths work identically; only raw-device naming (`/dev/...` in examples,
  `README.md:37-43`) differs.
* The repo's own integration test creates a **partition-only** image:
  `mkfs.ntfs -F -Q -s 512 -c 4096` on a 32 MB file (`ref/ntfs-recover/tests/create_test_image.sh:15-20`)
  — note `-Q` is quick-format, matching one benchmark scenario.

### 1.3 Invocation (exact, non-interactive)

CLI shape: `rust-ntfs-recover [OPTIONS] <COMMAND>` with global args + subcommands
(`ref/ntfs-recover/src/main.rs:24-149`). Subcommands: `scan`, `list`, `extract`,
`repair` (`main.rs:55-149`).

Global args (from the clap derive in `main.rs:30-53`):
* `device` — "Path to raw device (/dev/nvme1n1p1) or disk image" (`main.rs:34-36`, global).
* `-s, --scan-file <FILE>` — "Path to save/load scan results", default `./scan.rntfs`
  (`main.rs:39-40`). Persistent binary index (resumable).
* `--cluster-size <BYTES>` — "Override cluster size auto-detection" (`main.rs:42-44`).
* `--threads <N>` — "Number of threads for scanning", default `available_parallelism`
  (`main.rs:46-48`, `main.rs:151-155`).
* `-v, --verbose` — debug-level logging (`main.rs:50-52`, `main.rs:161-164`).

`(a) Partition-only image` (recommended; the only mode whose content extraction is
correct — see caveat below):

```bash
# one-shot: auto-scans if no scan file exists, then extracts (main.rs:233-245)
rust-ntfs-recover extract part.img -s work/scan.rntfs -o out/recovered --include-deleted

# or phased (identical effect, lets you time each phase)
rust-ntfs-recover scan  part.img -s work/scan.rntfs
rust-ntfs-recover list  part.img -s work/scan.rntfs --include-deleted   # listing
rust-ntfs-recover extract part.img -s work/scan.rntfs -o out/recovered --include-deleted
```

Per-subcommand flags (from `main.rs:55-149`):
* `scan { device }` — "Scan disk for MFT records" (`main.rs:57-62`).
* `list { device?, -p/--pattern <GLOB> (repeatable), --min-size <1K|1M|1G>,
  --max-size, --include-deleted }` — "List found files (requires prior scan)"
  (`main.rs:64-85`).
* `extract { device, -o/--output <DIR> default ./recovered, -p/--pattern (repeatable),
  --min-size, --max-size, --list-only, --no-dirs (flatten), --include-deleted,
  --dry-run }` — "Extract files to output directory" (`main.rs:87-124`).
* `repair { device, --dry-run, --backup <PATH>, --fix-mirror, --reconstruct }`
  (`main.rs:126-148`).

`(b) Whole-disk raw image`: **not correctly supported.**
* Boot-sector/geometry detection reads the first 512 bytes of whatever file you pass
  (`ref/ntfs-recover/src/scanner.rs:180-198`); on a partitioned image that is the MBR,
  parsing fails and it silently falls back to defaults 512/4096/1024 with
  `mft_start=0` (`scanner.rs:219-222`).
* The raw scan itself still finds MFT records anywhere in the file (it steps
  `pos += record_size` over the whole image, `scanner.rs:314-358`), so `scan`/`list`
  mostly work on a whole-disk image (as long as the partition start is 1024-divisible,
  which 1 MiB-aligned VHD partitions are).
* But extraction seeks to `run.cluster_offset * cluster_size` — **volume-relative
  cluster offsets, with no partition base added** (`ref/ntfs-recover/src/extractor.rs:182-183`).
  On a whole-disk image every extracted file's content is read from the wrong offset.
  => In CI, carve the partition out first (e.g. `dd if=disk.img of=part.img skip=<sector> ...`
  using the mmls-derived sector) and run all three subcommands on `part.img`.
* `repair` is **interactive** — it prints "Type 'yes' to continue" and reads stdin
  (`main.rs:358-374`), and it **writes to the image** (patches MFT record 0). Never use
  it in the benchmark. `scan`, `list`, `extract` are fully non-interactive.

### 1.4 Output (from the formatting code)

`scan`: progress bar (indicatif, stderr) while running; on stdout exactly one line:
`Scan complete: {N} MFT records found. Saved to {path}` (`main.rs:178-182`), plus
`.rntfs` binary index (custom v4 format, header + fragment table + bincode batches,
documented at `ref/ntfs-recover/src/scanner.rs:21-40`).

`list` (also `extract --list-only`, `--dry-run`): line format from
`ref/ntfs-recover/src/extractor.rs:213-226`:

```
{} {:>12}  {}
flags  right-aligned size(bytes)  path        — then a blank line and "Total: {N} files"
```
* `flags` is 4 chars at fixed positions: `D`=deleted, `C`=compressed, `E`=encrypted,
  `S`=sparse, space otherwise (`extractor.rs:216-222`). Example derived from that code:
  `"D    1048576  Photos/cat.jpg"` / `"      23  readme.txt"`.
* Path is the reconstructed relative path, `/`-separated; files with unresolvable
  parents land under `__ORPHANED__/`, cycles under `__CYCLE__/`
  (`ref/ntfs-recover/src/rebuilder.rs:321,326`).
* Deleted files are **excluded by default**; `--include-deleted` adds them
  (`extractor.rs:38-40`). `--dry-run` prints `[dry-run] {path} ({N} bytes)`
  (`extractor.rs:73-77`).

`extract`: writes recovered files under `-o` preserving structure. Names are sanitized
(`/ \ : * ? " < > | NUL` → `_`, trailing dots/spaces trimmed, `extractor.rs:259-264`);
name conflicts get `_1.._9999` suffixes (`extractor.rs:276-302`); flattened with
`--no-dirs`. Progress bar ends with `Extracted: {X}, Failed: {Y}`
(`extractor.rs:113-116`); per-file failures go to stderr as `warn!` log lines
(`extractor.rs:103-109`).

There is **no JSON output** from the CLI: `save_tree`/`load_tree` (JSON of the
`DirectoryTree`) exist in `ref/ntfs-recover/src/rebuilder.rs:374-390` but are never
called from `main.rs` (dead library code). `FileEntry` does carry `created`/`modified`
(NTFS 100 ns since 1601, `ref/ntfs-recover/src/types.rs:36-37`) — but they are only
serialized into the bincode `.rntfs`, never printed, and extraction does not set file
mtimes (`extractor.rs` has no utime call), so **mtime is unobtainable from this tool's
output**.

### 1.5 Metric-shape mapping

* **path**: last whitespace-separated column of each `list` line; or relative path
  under `out/recovered` (note sanitization + `_N` conflict suffixes may rename files
  relative to the MFT name).
* **size**: the `{:>12}` integer in `list` output; or `stat().st_size` of the
  extracted file (they should agree; extracted file is written to exactly
  `file_size`/`real_size` bytes, `extractor.rs:160-204`).
* **deleted?**: `list` line flag column, char 0 == `D` (`extractor.rs:217`). Requires
  running with `--include-deleted`; join by path against the default (live-only) run
  if you want both in one pass — simpler: one `--include-deleted` run, `D` marks deleted.
* **mtime**: **NOT AVAILABLE** (not printed; not restored on extracted files).
  Report as null.
* **extracted-bytes → sha256**: after `extract`, walk `out/recovered` recursively and
  `sha256sum` each file.
* Parsing plan (concrete): `re.match(r'^([DCES ]{4})\s+(\d+)\s\s(.+)$', line)` per line
  of `list --include-deleted` stdout (skip the trailing `Total:` line); fields:
  flags/size/path. For hashing: pair the listing with a filesystem walk of
  `out/recovered` (paths map 1:1 modulo sanitization rules cited above).
* Resident (small) files come out byte-exact from the MFT record (`extractor.rs:153-157`);
  sparse regions are zero-filled (`extractor.rs:169-179`); compressed/encrypted files are
  written **raw, not decompressed** (README limitation, `README.md:223-227`).

### 1.6 Capabilities vs DiskWizard comparison points

* **Content recovery**: yes — resident + non-resident via data runs, sorted by first
  cluster to minimize seeking (`extractor.rs:47-53`).
* **Deleted files**: yes, opt-in via `--include-deleted`; deleted = MFT in-use bit
  clear (`ref/ntfs-recover/src/rebuilder.rs:247`).
* **$Recycle.Bin**: no special handling — `grep -ri recycle src/` finds nothing; it
  appears as ordinary folders/files (`$I…` metadata + `$R…` content recovered as files,
  no recycle-restore semantics).
* **Quick-format remnants**: partial. The brute-force scan finds stale MFT records
  independent of the current $MFT chain (`README.md:209-221`, edge-case list), but
  there is no $INDEX/INDX parsing (`README.md:225-227`), so deleted-directory entries
  are only reachable through parent refs in surviving records.
* **Partition tables**: none. No mmls equivalent; boot-sector-only, and even that is
  best-effort with silent 4096/1024 defaults (`scanner.rs:219-222`).
* Duplicate MFT records are deduped preferring in-use, then highest sequence
  (`README.md:211`); extension records for fragmented files merged
  (`scanner.rs` fragment map + `main.rs:294-304` comments).

### 1.7 Verdict

**COMPARABLE**, with exact invocation: partition-only image, `scan` + `list
--include-deleted` + `extract --include-deleted -o DIR`. Non-interactive, read-only
against the image, 0BSD license, builds with plain cargo on the ubuntu runner (build
not executed locally — invocation derived from source). Caveats that must be in the
benchmark notes: whole-disk images produce wrong content (volume-relative data-run
seeks, `extractor.rs:182`); `repair` is interactive and writes to the image; mtime is
not emitted; deleted files are excluded unless `--include-deleted`; no decompression.

### 1.8 Run cost (estimates, from algorithm design; not executed locally)

Scan reads the entire image once in 64 MB chunks with rayon parallelism over 1 MB
sub-chunks (`scanner.rs:16,275-279`) and targets ~500 MB/s (`README.md:203-207`) ⇒ a
2 GB image scans in ~5-20 s on a GH Actions SSD; rebuild is in-memory over found
records; extraction is I/O-bound on the recovered bytes (2 GB worst case ⇒ ~1-2 min
including writing). Total well under 5 min plus a ~2-4 min one-off release build.
**Estimate only.**

---

## 2. mft-rescue (hasithahaththella/mft-rescue)

### 2.1 What it is

Read-only NTFS recovery for volumes whose boot sector / metadata is destroyed but whose
MFT is intact: single-pass linear scan for `FILE` records, directory tree rebuild from
parent references, file recovery to a different drive; ships a ddrescue-style imager as
a companion (`ref/mft-rescue/README.md:1-11`). Python 3.10+ **standard library only**
("Zero third-party dependencies", `README.md:33`); two modules, ~960 lines
(`recovery/ntfs_recover.py` 655 lines, `recovery/image_disk.py` 307 lines) plus 190
lines of synthetic unit tests. **License: MIT** (`ref/mft-rescue/LICENSE:1-3`, © 2026
Hasitha Haththella). It is a **very young project: a single commit** ("Initial
commit: read-only NTFS recovery + ddrescue-style imager", git log), but the code is
real, tested, and it does recover file content — it is *not* a hollow toy.

### 2.2 Build

None: run as modules (`python -m recovery.ntfs_recover`), no pip install
(`README.md:42-49`). Requires Python 3.10+.

* **Linux: works (partially executed locally).** Verified locally on Python 3.12.16:
  `import ctypes.wintypes` succeeds on Linux; `recovery.ntfs_recover` imports;
  `--help` prints the full CLI; unit tests pass **10/11** (the single failure,
  `test_refuses_same_drive_output`, dies at `RuntimeError("Raw device paths require
  Windows")` because it exercises a `\\.\E:` path — `ref/mft-rescue/recovery/image_disk.py:95-96`).
  Note `image_disk.py:29` does an *unguarded* `import ctypes.wintypes`, which is
  harmless on CPython 3.12 Linux (verified) but is the only Windows-flavored import.
  A plain path is opened with `open(path, "rb")` (`image_disk.py:111-115`) — that is
  the Linux-compatible path. **A full recovery run against a real image was NOT
  executed locally — invocation derived from source.**
* **ubuntu-24.04 runner: yes** (python3 preinstalled; run from the repo root so
  `recovery` is importable, e.g. `PYTHONPATH=$PWD python3 -m recovery.ntfs_recover ...`).
* **Windows: yes by design** (raw `\\.\E:` / `\\.\PhysicalDriveN` via CreateFileW,
  `image_disk.py:97-109`).

### 2.3 Invocation (exact, non-interactive)

CLI defined by argparse at `ref/mft-rescue/recovery/ntfs_recover.py:626-639` (help
strings quoted from there):

* `--source` (required) — "e.g. \\.\E: or path to .img"
* `--out` (required) — "Output folder (must be on a different drive)"
* `--log` — "Log file (default: <out>/recovery.log)"
* `--cluster-size` (int, default 4096) — "NTFS cluster size in bytes"
* `--record-size` (int, default 0) — "MFT record size; 0 = auto-detect (default 1024)"
* `--ext` — "Comma list of extensions to recover, e.g. cs,csproj,sln,json,config,ts,md"
* `--name` — "Regex matched against the filename basename"
* `--max-size` (int, default 2 GiB) — "Skip files larger than this (default 2 GiB)"
* `--dry-run` — "Scan + list matches, do not write files"

`(a) Partition-only image` (the supported mode):

```bash
PYTHONPATH=ref/mft-rescue python3 -m recovery.ntfs_recover \
    --source part.img --out out/recovered --log out/mft-rescue.log
# dry run (lists first 50 matches, writes no files):
PYTHONPATH=ref/mft-rescue python3 -m recovery.ntfs_recover \
    --source part.img --out out/recovered --dry-run
```

Fully non-interactive (the same-drive safety refusal only triggers for `\\.\`
sources, `ntfs_recover.py:501-505`, so image→folder is never blocked).

`(b) Whole-disk raw image`: **not supported.** The scan assumes record-size alignment
from offset 0 (`ntfs_recover.py:445`), there is no partition-table parsing anywhere in
the repo, and data-run reads seek to `lcn * cluster_size` — volume-relative, no
partition base (`ntfs_recover.py:381`). Content would come from wrong offsets. Carve
the partition out first, exactly as for ntfs-recover.

Note: `--max-size` default 2 GiB silently **skips files larger than 2 GiB**
(`ntfs_recover.py:572-574`); pass a bigger value if the benchmark image has large files.

### 2.4 Output (from the formatting code)

There is **no structured stdout**: everything goes through Python `logging` with a
`FileHandler(log_path)` + `StreamHandler()` (stderr) and format
`"%(asctime)s %(levelname)s %(message)s"` (`ntfs_recover.py:508-512`). The machine-
interesting lines (format strings cited):

* `"Source %s size=%d (%.2f GiB)"` (`ntfs_recover.py:516`)
* `"Auto-detected MFT record size = %d bytes"` (`ntfs_recover.py:520`)
* `"Using cluster_size=%d, record_size=%d"` (`ntfs_recover.py:521`)
* `"MFT scan %.2f%%  records=%d  pos=%.2f GiB"` — every 5 s (`ntfs_recover.py:462-468`)
* `"MFT scan complete. base records=%d, extensions=%d, raw FILE hits=%d"`
  (`ntfs_recover.py:479-480`)
* `"Indexed %d directories, %d files with $DATA"` (`ntfs_recover.py:532-534`)
* dry-run: `"  [dry] %s  (%d bytes)"`, **capped at 50 entries** then
  `"... (use full run to recover)"` and `"Dry-run done. Total matching candidates not
  counted exhaustively."` (`ntfs_recover.py:536-552`)
* final: `"DONE. recovered=%d  failed=%d  skipped(size)=%d  written=%.2f GiB"`
  (`ntfs_recover.py:620-621`)

Recovered files: written under `--out` with original relative paths; sanitization via
`INVALID_NAME_CHARS = [<>:"/\\|?*\x00-\x1f]` → `_` (`ntfs_recover.py:58,61-63`); orphans
under `__orphans__/<name>` / `__orphans__/missing_N` / `__orphans__/cycle_N`
(`ntfs_recover.py:320-351`). **mtime IS restored**: `os.utime(target, (atime, mtime))`
from `$STANDARD_INFORMATION` (fallback `$FILE_NAME`) after FILETIME→Unix conversion
(`ntfs_recover.py:361-365, 596-606`) — so `stat()` on recovered files returns the
original mtime.

### 2.5 Metric-shape mapping

* **path**: relative path of each file under `out/recovered`.
* **size**: `stat().st_size` of the recovered file (written to `real_size`, resident
  truncated at `ntfs_recover.py:586`, non-resident via `_read_runs` respecting
  `real_size`, `ntfs_recover.py:368-389`).
* **mtime**: `stat().st_mtime` of the recovered file — restored by the tool itself
  (`ntfs_recover.py:596-606`). Best of the three tools on this axis after TSK.
* **deleted?**: **NOT AVAILABLE from output.** The scanner keeps not-in-use records
  (`ntfs_recover.py:454-455`: `if rec.rec_num not in records or rec.in_use`) and the
  recovery loop has no in-use filter (`ntfs_recover.py:561-612`), so live and deleted
  records are recovered together with no marker anywhere in the log or filesystem.
  Derive it by set-difference against the benchmark's known-deleted manifest, or report
  "deleted: unknown" for this tool.
* **extracted-bytes → sha256**: walk `out/recovered`, `sha256sum` each file.
* Parsing plan: no line parsing needed — walk the output tree; counts come from the
  `DONE. recovered=... failed=... skipped(size)=...` line
  (`re.match(r'DONE\. recovered=(\d+)\s+failed=(\d+)\s+skipped\(size\)=(\d+)', line)`).
* Compressed/encrypted/sparse `$DATA` is written **raw** (compressed bytes as-is) and
  only flagged in the log (`README.md:141-143`; docstring `ntfs_recover.py:17-19`); ADS
  skipped, only the unnamed default stream (`ntfs_recover.py:571`).

### 2.6 Capabilities vs DiskWizard comparison points

* **Content recovery**: yes — resident + non-resident runlists; extension-record
  $DATA runs merged into base records (`ntfs_recover.py:470-477`); sparse runs
  zero-filled (`ntfs_recover.py:377-378`); read errors zero-filled and logged
  (`ntfs_recover.py:436-439`).
* **Deleted files**: recovered by default (see above) but not distinguishable.
* **$Recycle.Bin**: no special handling (no "Recycle" string in the repo).
* **Quick-format remnants**: same model as ntfs-recover — full-volume linear scan finds
  stale records; no INDX parsing; orphans preserved under `__orphans__/`.
* **Partition tables**: none.
* Record-size auto-detection by measuring distances between FILE signatures in the
  first 64 MiB (`ntfs_recover.py:392-417`); cluster size is NOT detected — default 4096,
  override with `--cluster-size` (README limitation, `README.md:136-139`).

### 2.7 Verdict

**COMPARABLE, weak.** Non-interactive, MIT, zero build, runs on the ubuntu runner
against a partition-only image (module import, `--help` and 10/11 unit tests executed
locally on Linux; the full recovery run is not executed locally — invocation derived
from source). Precise weaknesses: no deleted/live marker at all; dry-run listing capped
at 50 rows and non-exhaustive; log-only output (no machine format); compressed data
raw; 2 GiB default size cap; single-commit hobby project (bus-factor/quality risk,
though its own tests pass). It is a genuine MFT-based recovery tool, not a stub.

### 2.8 Run cost (estimate, from algorithm design; not executed locally)

Single-threaded pure-Python: the scan walks every `record_size`-aligned slot of the
whole image (2 GB ⇒ ~2M slot checks) and runs the full attribute parser on every `FILE`
hit (`ntfs_recover.py:432-468`), 16 MiB read buffer. Expect roughly 2-10 minutes for a
2 GB image on a GH Actions CPU — dominated by Python-level parsing of ~10⁴-10⁵ records,
plus I/O for recovered bytes. **Estimate only.**

---

## 3. Sleuth Kit (sleuthkit/sleuthkit) — mmls / fls / icat

### 3.1 What it is

"The Sleuth Kit is an open source forensic toolkit for analyzing Microsoft and UNIX
file systems and disks … enables investigators to identify and recover evidence from
images" (`ref/sleuthkit/README.md:9-12`); ~30 single-task C/C++ CLI tools over the
libtsk C library, grown out of The Coroner's Toolkit (README.md:16-22). This clone is
4.15.0-dev (`ref/sleuthkit/configure.ac:8`, `AC_INIT(sleuthkit, 4.15.0)`). Relevant
tools: `mmls` (volume/partition layer, `tools/vstools/mmls.cpp:8`), `fls`
(file-name layer, `tools/fstools/fls.cpp:5-6`), `icat` (metadata→content layer,
README.md:85-89). Language: C/C++ (C++14). **License (per-file):** `fls` — Common
Public License 1.0 (`tools/fstools/fls.cpp:19`); `icat` — IBM Public License
(`tools/fstools/icat.cpp:16`); `mmls` — CPL 1.0 (`tools/vstools/mmls.cpp:10`); library
core derives from TCT under IBM PL 1.0 + CPL 1.0 (`ref/sleuthkit/licenses/README.md:1-26`,
`README.md:150-163`). CPL/IBM-PL are OSI-approved and non-viral for *invoking* the
binaries in CI; embedding libtsk into DiskWizard would need a separate license review.

### 3.2 Build

From a git clone (autotools):

```bash
sudo apt-get install -y autoconf automake g++ libtool make pkg-config zlib1g-dev
./bootstrap && ./configure --disable-java && make -j"$(nproc)"   # tools land in tools/*/
```
* Repo builds require autoconf/automake/libtool (`ref/sleuthkit/INSTALL.txt:25`);
  C++14 is mandatory (`INSTALL.txt:20`, enforced by `AX_CXX_COMPILE_STDCXX([14])`
  in `configure.ac:24-25`). `--disable-java` avoids the JDK (TSK's own dist check uses
  it, `.github/workflows/build-unix.yml:280`); cppunit is only needed for `make check`.
* **ubuntu-24.04 GitHub runner: yes — proven by TSK's own CI** (not executed locally):
  `.github/workflows/build-unix.yml:96-97` installs exactly the apt set above and the
  matrix includes `runner: "ubuntu-24.04"` (`build-unix.yml:298`). Alternative:
  `sudo apt-get install sleuthkit` (Ubuntu packages TSK; distro version not verified
  in this sandbox — the benchmark pins 3dcb436, so build from the clone for
  reproducibility).
* **Windows: yes — two documented ways** (not executed locally): Visual Studio solution
  in `win32/` (VS 2019; `Release_NoLibs` needs no third-party libs, `win32/BUILDING.txt:1-13`,
  `README_win32.txt:15-18`), or mingw cross-compile from Linux (`./configure
  --host=i586-mingw32msvc`, `README_win32.txt:25-27`). TSK's own CI builds on
  `windows-2025` with msbuild (`.github/workflows/compile-windows.yml:17,29`). With
  libvhdi (optional, `INSTALL.txt:51-54`) TSK even reads VHDs directly — not needed
  since the benchmark hands over a raw image.

### 3.3 Invocation (exact, non-interactive)

All three tools are classic single-shot CLIs; every flag below is copied from the
`usage()` blocks in the source. **Key gotcha: `-o` offsets are in 512-byte SECTORS,
not bytes** ("Offset into image file (in sectors)", `tools/fstools/fls.cpp:55`;
`icat.cpp:45`; internally `imgaddr * img->sector_size`, `fls.cpp:312`).

`(a) Whole-disk raw image` (TSK's home turf):

```bash
mmls disk.img                                  # find the NTFS partition start (sectors)
fls -o <SECTOR_OFFSET> -r -p -l -z UTC disk.img        # recursive full-path listing + times/size
icat -o <SECTOR_OFFSET> disk.img <INUM> > out.bin      # extract one file's default $DATA
```

`mmls` flags (from `tools/vstools/mmls.cpp:29-47`): `-t vstype` (volume-system type,
`-t list`); `-i imgtype` (image format, raw by default); `-b dev_sector_size`;
`-o imgoffset` ("Offset to the start of the volume that contains the partition system
(in sectors)"); `-B` ("print the rounded length in bytes"); `-r` ("recurse and look for
other partition tables in partitions (DOS Only)"); `-a/-A` show allocated/unallocated
volumes; `-m/-M` show/hide metadata volumes. Example: `mmls -B disk.img`.

`fls` flags (from `tools/fstools/fls.cpp:38-70`): `-a` display `.`/`..`; `-d` "Display
deleted entries only"; `-D` directories only; `-F` files only; `-l` "Display long
version (like ls -l)"; `-p` "Display full path for each file"; `-r` "Recurse on
directory entries"; `-u` "Display undeleted entries only"; `-o imgoffset` (sectors);
`-f fstype` (force, `-f list`); `-i imgtype`; `-b dev_sector_size`; `-m dir/` (mactime
body format); `-h` (MD5 in mactime output); `-z ZONE` (time zone, only with -l/-m);
`-s seconds` (time skew); `-v/-V`. **By default fls shows BOTH allocated and
unallocated names** — `name_flags = TSK_FS_DIR_WALK_FLAG_ALLOC |
TSK_FS_DIR_WALK_FLAG_UNALLOC` (`fls.cpp:90`), so deleted files appear without extra
flags; `-d` filters to deleted-only.

`icat` flags (from `tools/fstools/icat.cpp:39-46`): inode argument syntax is
`inum[-typ[-id]]` (`icat.cpp:37`) — e.g. `icat disk.img 36` (default unnamed $DATA),
`icat disk.img 36-128-2` (attribute type 128 = $DATA, attribute id 2 = an ADS);
`-r` "Recover deleted file" — **now a silently-ignored no-op** ("this is no longer
needed, so we silently ignore it", `icat.cpp:183-185`) because deleted content is read
directly from the still-present MFT data runs; `-R` suppress recovery errors; `-s`
"Display slack space at end of file"; `-h` "Do not display holes in sparse files";
`-o imgoffset` (sectors); `-b`, `-f`, `-i`, `-P/-B/-S` (pools/APFS), `-k password`.

`(b) Partition-only image`: identical commands with `-o 0` (or omit `-o`):
`fls -r -p -l -z UTC part.img`, `icat part.img <INUM> > out.bin`.

Timestamp determinism: times are rendered with `localtime()` (`tsk/fs/fs_name.c:339`)
— pass `-z UTC` (sets TZ, `fls.cpp:238-249`) or `TZ=UTC` in the CI env so output is
runner-independent.

### 3.4 Output (formatting-code structure)

`mmls` (from `tools/vstools/mmls.cpp:129-142` header, `:106-117` rows; not executed
locally — structure derived from the printf calls):

```
<DOS Partition Table | GUID Partition Table ...>      ← tsk_vs_type_todesc
Offset Sector: 0
Units are in 512-byte sectors
                                                      ← blank line
      Slot      Start        End          Length       Description
000:  Meta      0000000000   0000000000   0000000001   Primary Table(#0)
001:  -------   0000000000   0000002047   0000002048   Unallocated
002:  000:000   0000002048   0000206847   0000206800   NTFS / exFAT (0x07)
```
Slot column is `%.3d:` + `Meta` / `-------` / `%.3d:%.3d` (table:slot);
Start/End/Length are `%.10u` **sector** numbers (End inclusive); with `-B` an extra
`%.4d%c` size column (K/M/G/T) precedes Description. Row regex:
`^(\d+):\s+(Meta|\d+:\d+|-+)\s+(\d+)\s+(\d+)\s+(\d+)\s+(.*)$` — pick the row whose
Description matches `NTFS` and read column 3 as the `-o` value for fls/icat.

`fls` short format (one line per directory entry — and, on NTFS, one line **per $DATA
attribute** — `tsk/fs/fls_lib.c:132-194`), built field by field in
`tsk/fs/fs_name.c:405-480`:

```
<dentry-type>/<meta-type> [ * ] <inum>[-<attrtype>-<attrid>] [(realloc)]:\t<path?><name>[:<ADS-name>]
r/r 24-128-1: Documents/report.bin          ← live file, unnamed $DATA (type 128)
r/r * 24-128-1: Documents/report.bin        ← deleted (name flag UNALLOC → "* ")
r/r 36-128-2: notes.txt:secret_stream       ← alternate data stream
```
* dentry-type and meta-type letters from `tsk_fs_name_type_str` / `tsk_fs_meta_type_str`
  (`r` file, `d` directory; `fs_name.c:411-415,433-438`).
* `* ` is printed iff the name entry is unallocated (`fs_name.c:446-449`) — this is the
  deleted marker; `(realloc)` when name unallocated but MFT record allocated
  (`fs_name.c:457-460`).
* `-attrtype-attrid` only for NTFS attributes (`fs_name.c:452-455`); 128 = $DATA,
  144 = $INDEX_ROOT, 48 = $FILE_NAME (attr enum in `tsk/fs/tsk_fs.h:229-236`).
* Without `-p`, recursion depth is shown as leading `+` characters instead of the path
  (`fls_lib.c:55-68`); with `-p` the full path precedes the name (`fs_name.c:462-463`).
* Unallocated MFT records with no surviving parent entry are aggregated under the
  virtual `$OrphanFiles` directory (`tsk/fs/fs_dir.c:1056,1099`).

`fls -l` long format: the short line, then TAB-separated
`mtime TAB atime TAB ctime TAB crtime TAB size TAB gid TAB uid`
(`fs_name.c:492-549`; field order also stated in `man/fls.1:45-47`). For NTFS the size
is the **$DATA stream size** (`fs_attr->size`, `fs_name.c:541-545`). Time format is
`%.4d-%.2d-%.2d %.2d:%.2d:%.2d.%.9d (TZ)` (`fs_name.c:343-348`), e.g.
`2026-11-30 10:11:12.123456789 (UTC)`. NTFS mapping: mtime=$SI modified,
atime=accessed, ctime=MFT-record changed, crtime=created. So a full long line is:
`r/r * 24-128-1:\tDocuments/report.bin\t<mtime>\t<atime>\t<ctime>\t<crtime>\t<size>\t<gid>\t<uid>`.

`fls -m <mnt>` emits the mactime body format (`md5|mtime|atime|ctime|crtime|size|path`,
`fs_name.c:599+`) — a flat `|`-separated alternative parse target.

`icat`: writes the file's raw bytes to **stdout** (binary-safe; on Windows it sets
`_setmode(stdout, _O_BINARY)`, `tsk/fs/icat_lib.c:62-66`); redirect to a file. No
progress output; errors to stderr. It walks the default (unnamed $DATA) attribute when
no type given, or the requested `type-id` (`icat_lib.c:77-96`). NTFS-compressed
attributes are **decompressed** in the library (`tsk/fs/ntfs.c:940-990`,
`ntfs_uncompress_compunit`) — icat output is the decompressed content.

### 3.5 Metric-shape mapping

Run `fls -o OFF -r -p -l -z UTC disk.img`, then for each parsed row run icat.
Concrete parsing plan:

1. Split each output line on `\t` → 9 fields: `[prefix, path, mtime, atime, ctime,
   crtime, size, gid, uid]` (prefix = everything before the first tab; ends with `:`).
2. Parse the prefix with
   `^([a-zA-Z\-]+)/([a-zA-Z\-]+)\s*(\*)?\s*(\d+)(?:-(\d+)-(\d+))?(realloc)?:$` →
   dentry-type, meta-type, deleted-star, **inum**, attrtype, attrid, realloc.
   Keep only rows with `attrtype == 128` ($DATA) to match DiskWizard's per-file
   content metrics; keep `attrid` to disambiguate ADS (`name:stream` tail on field 1).
3. **path** = field 1 (strip a trailing `:streamname` into a separate ads-name column
   if needed); **deleted** = star present (or prefix contains `(realloc)` → treat as
   deleted-name/realocated-record); **mtime** = field 2 (`YYYY-MM-DD HH:MM:SS.nnn...`);
   **size** = field 6; live rows are those without `*`.
4. **extracted-bytes → sha256**: `icat -o OFF disk.img <inum>-128-<attrid> > out`
   (or plain `<inum>` for the default stream), then `sha256sum out`. Hash directly in
   a pipe (`icat ... | sha256sum`) if only the digest is needed.
5. Join key across tools: `path` (TSK's is the authoritative in-image path); sizes
   should equal the `-l` field 6 (slack not included; add `-s` to icat if slack matters).
6. mmls parsing feeds step 0: the NTFS row's Start column is the `-o` value (sectors).

### 3.6 Capabilities vs DiskWizard comparison points

* **Content recovery**: yes — per-inode/attribute via icat, including deleted files
  whose MFT records survive (`-r` now a no-op, `icat.cpp:183-185`), sparse holes
  (unless `-h`), slack (with `-s`), and NTFS-compressed files (decompressed,
  `ntfs.c:940-990`).
* **Deleted files**: first-class — listed by default (`fls.cpp:90`), `*` marker,
  `-d` filter, and unallocated MFT records surface under `$OrphanFiles/`
  (`fs_dir.c:1056`).
* **$Recycle.Bin**: no special handling — listed and extractable as ordinary
  files/folders ($I/$R included), no restore-semantics.
* **Quick-format remnants**: the strongest of the three — after a format the old MFT
  records are (partially) still on disk; fls's unallocated walk + $OrphanFiles
  aggregation surfaces them, and icat can pull their content; note `fls -r` does not
  recurse *into* deleted directories (`man/fls.1:58-60`: "This will not follow deleted
  directories, because it can't") — their files still appear via orphan records.
* **Partition tables**: yes — mmls is the reference implementation (MBR/GPT/APM/etc.;
  the only tool here that handles a whole-disk image natively via `-o`).
* Also: `fsstat` (volume details), `istat` (per-inode detail incl. timestamps and
  runs) as optional cross-checks — same flag grammar.

### 3.7 Verdict

**COMPARABLE — the gold standard.** Non-interactive, deterministic (with `-z UTC`),
builds on ubuntu-24.04 (TSK's own CI proves it) and on Windows (VS/mingw), licenses
fine for CLI use in CI. Exact invocations in §3.3. Only operational note: `-o` is in
sectors (512 B), and per-file extraction spawns one icat process per file.

### 3.8 Run cost (estimates, from algorithm design; not executed locally)

`mmls` reads only the table sectors — sub-second. `fls -r -p -l` walks the directory
tree and (because unallocated names are requested by default, `fls.cpp:90`) runs
orphan hunting across the MFT — a 2 GB NTFS MFT is typically ≤ ~250 MB, so seconds to
~1 min. `icat` per file: one process (~10-30 ms spawn) + seeky reads; for ~10k files
expect ~1-5 min total, dominated by process spawn and random reads. Pipeline total for
a 2 GB image: **~2-10 min, plus ~3-6 min one-off build**. Estimate only.

---

## 4. Cross-tool summary for the benchmark harness

1. **Feed all three tools a partition-only image.** Extract the NTFS partition from
   the raw VHD image once (offset from `mmls` Start column × 512, e.g.
   `dd if=disk.img of=part.img bs=512 skip=2048 count=...`) and run everything against
   `part.img`. TSK additionally handles the whole-disk image natively; the two Rust/
   Python tools do not (volume-relative run offsets: `extractor.rs:182`,
   `ntfs_recover.py:381`).
2. **Common metric shape** (path / size / mtime / deleted / sha256):
   * TSK: parse `fls -o 0 -r -p -l -z UTC part.img` (all fields incl. mtime, size,
     deleted star) + `icat part.img <inum>` per file → complete row, all five metrics.
   * ntfs-recover: parse `list --include-deleted` (path/size/deleted) + sha256 the
     `extract` output tree; **mtime unavailable**.
   * mft-rescue: walk the recovered output tree (path/size/mtime via restored
     os.utime) + sha256; **deleted unavailable**; counts from the `DONE.` log line.
3. **Determinism**: set `TZ=UTC` (TSK renders times via `localtime()`,
   `fs_name.c:339`); pin the three commits recorded above; build TSK with
   `--disable-java` to avoid a JDK dependency.
4. **Do not invoke** ntfs-recover `repair` in CI: interactive stdin prompt
   (`main.rs:358-374`) and it writes to the image.
5. Licenses are all CI-safe for binary invocation: 0BSD, MIT, CPL/IBM-PL.
