# PRODUCT-STATE — DiskWizard current product state (Phase-0 + Task-13/15 port sessions)

Refresh agent P, 2026-12-02. Tree read at HEAD fc80187 ("fix(ntfs/phase3): recycle twin
grammar + the quick-format phantom contract" — the clean-room port line T5-T16,
95af35b..fc80187, over product baseline 30c0943; the pre-port sheet read b4f03b1 is
superseded). Corpus = heicfast/DiskWizard_research @ 0a2f26a — the user's re-upload of
the former easeus-drw-research corpus (be0cfe9), same content and layout (worklog.md:351;
the original session baselines at worklog.md:259-270). Every claim is `path:line` against
the current tree: the port-era modules (ntfs/*, scan, classify, testkit, ipc/results) were
re-read in full at fc80187, and the untouched surfaces were re-verified to still hold
(git diff b4f03b1..fc80187 touches only the port line + tests/bench/scripts/run_bench.ps1).
Purpose: the exact inventory a clean-room port session needs to decide where reference
algorithms plug in.

---

## 1. Workspace layout

Root `Cargo.toml` (workspace, resolver 2):

| Member | Purpose |
| --- | --- |
| `crates/diskwizard-core` | Pure-Rust NTFS recovery engine — no Tauri, no FFI parsers (crates/diskwizard-core/Cargo.toml:1-4) |
| `crates/diskwizard-ipc` | Connector-contract bridge: DTOs, scan/recovery job machinery, result queries, sessions; Tauri-free, tested on Linux (crates/diskwizard-ipc/Cargo.toml:1-5) |
| `crates/diskwizard-testkit` | Deterministic seeded NTFS image builder + ground-truth manifest + dw-e2e runner (test-only, never shipped) (crates/diskwizard-testkit/Cargo.toml:1-5) |
| `src-tauri` | Tauri 2 shell (`diskwizard-app`), thin typed commands over diskwizard-ipc only — diskwizard-core is deliberately NOT a direct dep (src-tauri/Cargo.toml:15-22) |

- Workspace `members` at Cargo.toml:6; `default-members` = the three pure-Rust crates, because
  Linux CI cannot build src-tauri (webkit2gtk) — Cargo.toml:8-12.
- `crates/diskwizard-core/fuzz` is excluded from the workspace (nightly + sanitizers;
  Cargo.toml:3-5) and is its own workspace root (crates/diskwizard-core/fuzz/Cargo.toml:30-31).
- `ui/` — "recovery-wizard-ui" v0.3.4 (ui/package.json:2-4): React 19 + TS + Vite +
  Zustand + TanStack Query/Router + Radix + i18next; 11 feature dirs
  (ui/src/features/{backup,dev-panel,device-selection,health,lost-partition,preview,
  recovery-queue,repair,results-explorer,scan-progress,settings-about}); connector contract
  + mock + tauri adapters (ui/src/connector/); ast-grep rules ban raw invoke and connector
  imports outside queries (ui/rules/). Playwright e2e (ui/e2e/*.spec.ts) + vitest (ui/tests/).
- `tests/bench/` — benchmark harness: 13 scenarios via `run_bench.ps1`, `compute_metrics.py`
  gate, bootstrap `baseline.json` (tests/bench/README.md:1-24).
- `scripts/dev/check-windows.sh` — type-check + clippy the cfg(windows) code for
  x86_64-pc-windows-msvc from Linux before every push (scripts/dev/check-windows.sh:1-26).
- `docs/` — ROADMAP.md, ADR/0001 (engine foundation), ADR/0002 (privilege model),
  ADR/0003 (clean-room port discipline, new this port line), WINDOWS-API.md (Win32 surface
  inventory), BENCHMARKS.md (placeholder), LICENSING-ARCHITECTURE.md (mock-era licensing
  posture, product-intent only), PARITY-DELTAS.md (new: the D1-D19 divergence/preserve
  ledger for every port).
- `worklog/` — prior session sheets plus two new port-line documents:
  worklog/PORT-MATRIX.md (the T5-T20 port gate: every decision cited to corpus
  artifacts, PORT-MATRIX.md:1-34) and worklog/VALIDATION/p0/ (the per-port test matrix,
  worklog/VALIDATION/p0/README.md:1-23).

Engine modules exported by core: `classify, device, error, ntfs, partitions, recover, scan`
(crates/diskwizard-core/src/lib.rs:8-16). NTFS submodules: `attribute, bitmap, boot,
filename, metafiles (new this port line), mft, record, runlist`
(crates/diskwizard-core/src/ntfs/mod.rs:7-14).

---

## 2. diskwizard-core in depth

### 2.1 src/ntfs/boot.rs — boot sector / BPB

- `pub const OEM_ID: [u8; 8] = *b"NTFS    "` (boot.rs:8).
- `pub struct BootSector { bytes_per_sector, sectors_per_cluster, cluster_size, total_sectors,
  mft_lcn, mftmirr_lcn, record_size, index_block_size, volume_serial }` (boot.rs:10-21).
- `pub fn parse(sector: &[u8]) -> Result<Self>` (boot.rs:45): rejects <512 bytes; requires
  0x55AA at 510/511 (boot.rs:49-51); OEM at 0x03 (boot.rs:52-54); bytes/sector must be
  pow2 in 256..=4096 (boot.rs:56-58); sectors/cluster pow2 (boot.rs:60-62);
  total_sectors = u64@0x28 else u32@0x20, must be non-zero (boot.rs:64-69); MFT LCN@0x30,
  MFTMirr LCN@0x38 (boot.rs:70-71); record size = signed byte@0x40 (see below) must be pow2
  in 512..=65_536 (boot.rs:75-79); index block size signed byte@0x44 (boot.rs:80-81);
  volume serial u64@0x48 (boot.rs:82).
- Key encoding — `signed_size(v: u8, cluster_size)` (boot.rs:23-38): 0x00-0x7F = v clusters
  per unit (0 invalid); 0x80-0xFF = `1u64 << (256 - v)` bytes; shift > 16 rejected.
  (The bench harness had this exact decode wrong until 8e76fa1 — see §7.)

### 2.2 src/ntfs/record.rs — MFT record header + USA fixup (T6 port: the reference tolerance model)

- Constants: `RECORD_MAGIC = "FILE"` (record.rs:26), `FLAG_IN_USE = 0x0001` (record.rs:27),
  `FLAG_DIRECTORY = 0x0002` (record.rs:28).
- `parse_header(buf) -> RecordHeader { usa_offset, usa_count, sequence, attributes_offset,
  in_use, is_directory, used_size, allocated_size, base_record, next_attr_id }`
  (record.rs:30-42, parse at 44-87). Validations: len>=48, magic, usa_offset>=48, usa_count>=1,
  attributes_offset within record, used_size<=allocated_size, allocated within record.
- **USA fixup semantics (quote for port diffing)** — `validate_and_fixup(buf, sector_size)
  -> Result<Fixup>` (record.rs:112-173; module doc 1-21 cites the chain). The pre-port
  strict model (any tail mismatch → `Error::TornRecord`, the ntfs-recover bug class) is
  superseded by the reference's bounded tolerance — PARITY-DELTAS D1:
  - Header-plausibility gates precede the fixup (reference FUN_180046160 @ :55187-55227):
    usa_count < 0x11, allocated_size a 0x400 multiple and <= 0x1000,
    allocated/0x200 >= usa_count-1, usa_offset <= 0x100 (record.rs:122-140); record size
    must be a sector multiple (record.rs:118-120).
  - The USN is compared on **only the first two covered sector tails**
    (FUN_1800411f0 @ :52129-52134; record.rs:143-151).
  - Apply replaces every covered sector tail with USA[1+i] — but only when the check
    passed (FUN_180041a20 @ :52442-52468; record.rs:152-160).
  - **The attribute walk is the acceptance gate** (FUN_180041bb0 @ :52513-52543;
    record.rs:161-167): valid iff the walk validates. A USN mismatch with a valid walk
    returns `Fixup::ToleratedRaw` (record.rs:90-102) — the record is accepted in its
    on-disk form, tails still carrying the USN bytes (salvage-over-purity). A failed walk
    rejects the record regardless of its USNs.
  - Partial-USA coverage is reference-tolerated: apply is bounded by usa_count-1, not by
    the buffer (FUN_180041a20 @ :52457-52463; test record.rs:277-297).

### 2.3 src/ntfs/attribute.rs — attribute headers + the $FILE_NAME gate

- Type constants: `ATTR_STANDARD_INFORMATION=0x10, ATTR_ATTRIBUTE_LIST=0x20 (new this port
  line), ATTR_FILE_NAME=0x30, ATTR_DATA=0x80, ATTR_BITMAP=0xB0` (attribute.rs:8-12); flags
  `COMPRESSED=0x0001, ENCRYPTED=0x4000, SPARSE=0x8000` (attribute.rs:14-16);
  `MAX_ATTRIBUTES = 1024` (attribute.rs:18).
- `Resident { content_offset (absolute in-record), content_len }` (attribute.rs:20-25);
  `NonResident { start_vcn, last_vcn, runlist_offset (absolute), runlist_len,
  allocated_size, real_size, initialized_size, compressed, encrypted, sparse }`
  (attribute.rs:27-40); `Attribute::is_unnamed()` (attribute.rs:56-60).
- `pub fn iterate(buf, start, end) -> Result<Vec<Attribute>>` (attribute.rs:77-196): walks
  from the record's attributes offset to used_size, stops at 0xFFFFFFFF end marker
  (attribute.rs:84-90), enforces minimum attribute length 0x18 (attribute.rs:91-97),
  decodes non-resident header (>=0x40: start_vcn@+16, last_vcn@+24, runlist offset@+32,
  allocated@+40, real@+48, initialized@+56 — attribute.rs:127-157). `NonResident` carries
  `compressed/encrypted/sparse` bools from the flags (attribute.rs:153-156). The walk
  bound is the record's used_size, NOT the reference's 0x3F7 cap (1-KiB-record-shaped;
  PARITY-DELTAS D2).
- **$FILE_NAME gate inside the walk (T7 port, quote for port diffing)** — every resident
  $FILE_NAME must parse and carry none of the invalid filename characters
  `" * / : < > ? \ |`; a violation fails the WHOLE walk, taking the record with it
  (rejected, never listed under a corrupt name) — attribute.rs:159-183 (validator
  FUN_1800433a0 @ :53355-53381, gated per attribute by FUN_1800434f0 @ :53397-53423 into
  every walk via FUN_180041370 @ :52190-52192; PARITY-DELTAS D14).
- Does NOT interpret $ATTRIBUTE_LIST content — the $MFT-bootstrap chain lives in mft.rs
  (§2.5); per-file following is deferred (§9).

### 2.4 src/ntfs/runlist.rs — runlist decode

- `pub const MAX_RUNS: usize = 16_384` (runlist.rs:23). `DataRun { vcn, lcn: Option<u64>
  (None = sparse), clusters }` (runlist.rs:26-31).
- `pub fn decode(buf) -> Result<Vec<DataRun>>` (runlist.rs:45-124): header nibbles
  (low=length-field size 1..=8, high=offset-field size 0..=8); **both fields little-endian**
  (module doc records that the original decoder read big-endian and passed every synthetic
  round-trip while failing on a real Windows-formatted VHD — runlist.rs:11-18); offset field
  sign-extended from the top bit of the field's last byte (runlist.rs:84-93) and applied as a
  delta to the running LCN; negative absolute LCN or overflow is an error (runlist.rs:96-102);
  zero-length runs rejected (runlist.rs:76); missing terminator rejected (runlist.rs:51-53);
  offset-field-size 0 = sparse run (runlist.rs:79-81).
- `physical_offset(runs, cluster_size, byte_offset) -> Result<Option<u64>>` (runlist.rs:133-164):
  byte→VCN→run mapping; None for sparse; errors beyond the mapped size.

### 2.5 src/ntfs/mft.rs — $MFT bootstrap + $ATTRIBUTE_LIST chain + record addressing (T5 port)

- `AttrListEntry { attr_type, vcn, base_reference, attr_id }` and
  `parse_attr_list(content) -> Result<Vec<AttrListEntry>>` (mft.rs:49-91): 0x1A-byte
  entries, entry/name bounds validated, bounded at 4096 entries (mft.rs:82-87).
- `parse_record0(buf, sector_size) -> Record0 { runs, attr_list }` (mft.rs:100-138):
  fixup + header + attribute walk, then the **record-0 $MFT name sanity gate** — the
  record must BE $MFT: hidden+system $STANDARD_INFORMATION AND a $FILE_NAME "$MFT"
  (`metafiles::is_named_metafile`, mft.rs:112-117; [SD] FUN_1800411d0 @ :52109,
  FUN_180040d70 @ :51895-51940) — a buffer that parses but is not $MFT never bootstraps
  the MFT. Takes the unnamed non-resident $DATA runlist; resident $MFT $DATA rejected
  outright (mft.rs:131-133).
- **Fragmented-$MFT $ATTRIBUTE_LIST chain following — implemented this port line**
  (mft.rs:212-308; previously entries were parsed only): `attr_list_content` reads the
  $ATTRIBUTE_LIST content — resident from the record, non-resident through the
  attribute's OWN runlist, bounded at `MAX_ATTR_LIST_BYTES` = 1 MiB (mft.rs:45, 144-182);
  `install_runs` drops runs whose VCN range is already covered (dedupe-on-install) and
  rebases the rest to the segment's start VCN, keeping the map sorted by VCN
  (mft.rs:187-203); `follow_mft_attribute_list` reads every $DATA entry referencing an
  extension record (base reference != 0) through the extent map built so far, re-validates
  (fixup + header + walk, base must be record 0), installs the segment, and repeats until a
  full pass installs nothing new — merge-until-stable, bounded at
  `MAX_EXTENSION_FOLLOWS` = 1024 (mft.rs:39, 240-307). Reference FUN_18001a540 @
  :20769-20870; general per-file $ATTRIBUTE_LIST following stays deferred (§9).
- `MftReader { runs, record_size, cluster_size, total_records, mirr_lcn, mirr_records }`
  (mft.rs:345-352).
- `from_boot(dev, boot)` (mft.rs:355-397): reads record 0 at `mft_lcn * cluster_size`;
  **any primary failure (read, fixup, name gate, no $DATA) falls back to the same record
  read from `mftmirr_lcn`** — the mirror twin rescues e.g. a name-corrupted primary
  (mft.rs:363-375); the chain follow runs on the surviving record's map (mft.rs:377-380);
  **total_records derives from the summed run lengths × cluster_size / record_size, not
  the $DATA real size** (mft.rs:381-388; reference [SD] :17906-17908 — the runs are what
  is actually addressable).
- `read_record` (mft.rs:400-411) delegates to `read_through_map` (mft.rs:312-343):
  extent-addressed; a record straddling two $MFT extents is REFUSED, not stitched
  (mft.rs:332-337); a record mapped onto a sparse run refused (mft.rs:338-340).
- `read_record_with_mirr` (mft.rs:414-427): $MFTMirr fallback only for records 0..4
  (`mirr_records = 4`, mft.rs:395).

### 2.6 src/ntfs/metafiles.rs — metafile identification (new module, T5/T7)

- `METAFILE_NAMES` — the 16 documented literals ($MFT, $MFTMirr, $LogFile, $Volume,
  $AttrDef, $Bitmap, $Boot, $BadClus, $Secure, $UpCase, $Extend, $UsnJrnl, $TxfLog,
  $RmMetadata, $Repair, "$Tops" — the last byte-exact oddity of the decompile, preserved;
  metafiles.rs:23-40). The reference additionally drops any record whose chosen name
  starts with `$` (FUN_18001acc0 @ :21186) — the catch-all beyond the table.
- `SI_FLAG_SYSTEM = 0x4, SI_FLAG_HIDDEN = 0x2, SI_FLAG_METAFILE = 0x2|0x4`
  (metafiles.rs:43-48; DOS permission flags at +0x20 of the resident $STANDARD_INFORMATION
  content, FUN_180040d70 @ :51914-51918).
- `standard_information_flags(buf, attrs) -> Option<u32>` (metafiles.rs:52-68);
  `is_named_metafile(buf, attrs, name)` — the reference's TWO-SIGNAL test: hidden+system
  flags AND a $FILE_NAME equal to `name` (metafiles.rs:73-79; FUN_180040e40 wrapping
  FUN_180040d70 @ :51945-51955); `has_file_name` (metafiles.rs:83-101); `is_metafile_name`
  (metafiles.rs:105-107). Used by the record-0 $MFT gate (§2.5), the $Bitmap name
  location (§2.8), and the scan's listing filters (§2.10).

### 2.7 src/ntfs/filename.rs — $FILE_NAME + the reference picker (T7 port)

- Namespaces: `POSIX=0, WIN32=1, DOS=2, WIN32_AND_DOS=3` (filename.rs:10-13).
- `parse(content) -> FileName { parent_reference, times: FileTimes{created,modified,
  mft_modified,accessed}, allocated_size, real_size, flags, name, namespace }`
  (filename.rs:38-72); layout: parent@0, 4×timestamps@8/0x10/0x18/0x20, allocated@0x28,
  real@0x30, flags@0x38, name-length@0x40, namespace@0x41, UTF-16LE name@0x42.
- **Display-name choice (quote for port diffing)** — `choose(candidates)` (filename.rs:74-108)
  is now the reference picker (FUN_1800448b0 @ :54124-54162; the old min-by-namespace-rank
  model is superseded): only the FIRST TWO $FILE_NAME attributes are considered; a WIN32
  second name wins outright; two POSIX names → the LONGER name wins; DOS first + POSIX
  second → the POSIX name; everything else keeps the first; a single candidate is
  returned as-is; the namespace byte is clamped to 4 when >= 4 (FUN_180043330 @
  :53338-53350). Third-and-later names never influence the choice.
- **Invalid-char gate** — `INVALID_NAME_CHARS = " * / : < > ? \ |` (filename.rs:113) +
  `has_invalid_name_char(name)` (filename.rs:116-118) (FUN_1800433a0 @ :53355-53381);
  enforced inside the attribute walk (§2.3).
- `ntfs_to_unix_millis`: 100ns since 1601-01-01; `t/10_000 - 116_444_736_000`
  (ntfs/mod.rs:36-44).

### 2.8 src/ntfs/bitmap.rs — $Bitmap (T9 port + the real-volume carrier fix + structural fallback)

- `MAX_BITMAP_BYTES = 256 MiB` (bitmap.rs:11). `ClusterBitmap::load(volume)`
  (bitmap.rs:39-43) — **three-stage location, most-cited first**:
  1. record 6 passing the two-signal name test (`from_record`, bitmap.rs:94-122 —
     `is_named_metafile "$Bitmap"`) — the fast path on every healthy volume;
  2. the bounded MFT name scan (`scan_for_named_bitmap`, bitmap.rs:45-58) — survives a
     renumbered or swapped MFT;
  3. record 6 STRUCTURALLY (`from_record_structural`, bitmap.rs:64-92): a bitmap-sized
     unnamed non-resident carrier (real_size within ceil(clusters/8) .. + two clusters of
     formatter slack), name signals not required — the pre-T9 record-6-by-number surface,
     preserved as the last resort (PARITY-DELTAS D18).
- **Carrier shape (quote for port diffing; D15)** — `carriers_bits` (bitmap.rs:137-197):
  real NTFS stores the cluster bits in the record's UNNAMED non-resident **$DATA (0x80)**
  — the shape every real Windows volume carries (proven by device-e2e run 46596436834 on
  the real 768 MB VHD; carrier fix d788437 confirmed on hardware by run 46796720820; TSK
  `ntfs_load_bmap` @ ntfs.c:3287-3303; mkntfs's record-6 builder and the kernel ntfs3
  reader agree); a typed **0xB0** attribute is accepted as the legacy/alternate
  ($I30-style typed) form; first matching unnamed non-resident carrier wins; sparse runs
  leave bits zero = free (bitmap.rs:183). Bits sized from total_sectors /
  sectors_per_cluster.
- `data_locations()` — volume-absolute (offset, byte-length) of every non-sparse segment
  actually read (bitmap.rs:202-204) — the surgical-delete tooling's map into the VHD;
  `allocated_count()` (bitmap.rs:208-210); `is_allocated(cluster) -> Option<bool>` (None =
  beyond bitmap, bitmap.rs:212-218); `free_ratio(runs) -> Option<(free, total)>`
  (bitmap.rs:221-238).
- **`ClaimMap`** (bitmap.rs:246-288) — the secondary live-extent claim layer
  (FUN_18001acc0 @ :21224-21229 — claimed = $Bitmap bit OR the secondary map; the
  cross-record extent checks FUN_18001bf30 @ :22233-22252): `new(total_clusters)` returns
  None beyond the engine bound (claim layer skipped, $Bitmap decides alone,
  bitmap.rs:255-263); `mark_runs` marks live records' runs during the walk
  (bitmap.rs:267-274); `is_claimed(cluster)` feeds the viability gate (bitmap.rs:284-287).
  On a healthy volume $Bitmap already covers every live extent — this layer only adds
  claims when $Bitmap is stale or damaged.

### 2.9 src/ntfs/mod.rs — volume facade

- `ROOT_RECORD = 5`, `BITMAP_RECORD = 6` (ntfs/mod.rs:26-27).
- `record_number(reference) = reference & 0x0000_FFFF_FFFF_FFFF` — low 48 bits record,
  high 16 sequence (ntfs/mod.rs:29-33).
- `NtfsVolume::open(device)` (ntfs/mod.rs:81-87): read sector 0 → BootSector::parse →
  MftReader::from_boot. `read_record` delegates to MftReader (ntfs/mod.rs:93-95);
  `cluster_size()` helper (ntfs/mod.rs:89-91) used by the bitmap loaders.

### 2.10 src/scan/mod.rs — quick scan, listing filters, viability, confidence, tree build

- `PROGRESS_INTERVAL_RECORDS = 128` (scan/mod.rs:24).
- `FileNode { record, sequence, parent_record, name, is_directory, deleted, size,
  initialized, runs: Option<Vec<DataRun>>, resident: Option<(usize,u32)>, times,
  confidence: Confidence, category: String }` (scan/mod.rs:26-48). `initialized` is
  informational only — NOT the extraction budget; Windows zeroes it on deleted records
  (device-e2e run 46526525092 evidence, scan/mod.rs:34-41).
- `Confidence::{High,Medium,Low}` (scan/mod.rs:50-55); `Stage::{Quick,Deep}` — only Quick
  is ever produced today (scan/mod.rs:57-61, quick_scan emits `Stage::Quick` at
  scan/mod.rs:200-205).
- `ScanSummary { total_records, live, deleted, corrupt, unused, skipped, destroyed, torn,
  cancelled, elapsed_ms }` (scan/mod.rs:71-95): **`skipped`** = structurally valid records
  carrying nothing listable/recoverable on their own ($Bitmap-style typed-attribute
  metadata, extension records, nameless records) — NOT corruption (scan/mod.rs:78-85; the
  healthy-volume "corrupt 8" observation that motivated the split); **`destroyed`** =
  deleted non-directory records whose every run's first cluster is claimed — destroyed by
  the reference viability model, not listed (scan/mod.rs:86-91).
- `ScanControl { cancel, pause }` (scan/mod.rs:99-103; pause holds the loop, cancellation
  always wins).
- **quick_scan** (scan/mod.rs:119-210): loads $Bitmap best-effort
  (`ClusterBitmap::load(volume).ok()`, scan/mod.rs:125) and builds the `ClaimMap`
  (scan/mod.rs:126-134); loops n in 0..total: pause spins in 25 ms sleeps while cancel
  doesn't win (scan/mod.rs:140-142); cancel sets `summary.cancelled` and breaks
  (scan/mod.rs:143-146); read failure → `corrupt` (scan/mod.rs:147-154); all-zero first
  16 bytes → `unused` (real volumes carry thousands of never-used slots,
  scan/mod.rs:155-161); fixup failure → `torn` (scan/mod.rs:162-169 — with the T6 model a
  USN mismatch alone no longer tears: the walk is the gate, §2.2); record_outcome dispatch
  (scan/mod.rs:170-198): live nodes claim their runs into the map (173-175), deleted nodes
  pass the viability gate (179-189); Contentless → skipped (195), Uninterpretable →
  corrupt (197). Progress every 128 records + the final record (scan/mod.rs:199-206).
- **`RECYCLE_FOLDER_NAMES`** (scan/mod.rs:217-218): `["Recycler", "Recycled",
  "$Recycle.Bin", "$RECYCLE.BI0"]` — byte-exact and case-insensitive, directories only
  ("$RECYCLE.BI0" is the reference's corrupted-name variant, preserved like "$Tops";
  FUN_18002e5b0 @ :37388-37403).
- **`is_recycle_family_name(name, is_directory)`** (scan/mod.rs:242-258) — the
  recycle-family exemption from the listing filters (PARITY-DELTAS D19): a recycle-folder
  directory, an `S-`-prefixed name >= 4 bytes (FUN_180044490 @ :53987), or a `$R`/`$I`
  twin FILE carrying the **observed twin name grammar** — an extension dot and/or >= 8
  total bytes (`$RRGKMVX.jpg` shape; $R/$I + 6-char random segment + original extension).
  Without the grammar the twin branch over-matched the `$RmMetadata/$Repair` metafile FILE
  and surfaced it as a quick-format phantom (device-e2e run 46798738685, phase 3;
  scan/mod.rs:224-235).
- **Deleted-record viability walk (quote for port diffing)** — `viability(node, bitmap,
  claims)` (scan/mod.rs:279-312; FUN_18001acc0 @ :21190-21263, errata #1/#2/#7): applies
  to deleted NON-DIRECTORY files with runs; directories and files `size <= 0x3FF` are
  listed unconditionally (the STRICT gate — erratum #7); resident / no-runs listed (no
  extents to lose); sparse runs excluded from BOTH counters; every remaining run counts
  toward `total` and toward `claimed` when its first cluster is allocated in $Bitmap OR
  claimed by a live extent (the secondary map); DESTROYED (not listed) only when
  `0 < total && claimed == total` — partially overwritten files stay listed.
- `record_outcome` (scan/mod.rs:329-468): `hdr.base_record != 0` → Contentless (extension
  records dropped; per-file $ATTRIBUTE_LIST following is a documented roadmap item,
  scan/mod.rs:334-337); collects resident $FILE_NAMEs (353-361), $STANDARD_INFORMATION
  times (362-382), unnamed $DATA resident offset/len or runs+real_size+initialized+sparse
  (383-400); no usable name → Contentless (404-410); **the listing filters**
  (scan/mod.rs:411-432): the recycle family is exempt (is_recycle_family_name), then
  `$`-prefix OR (metafile name-table match AND hidden+system) OR (record != ROOT_RECORD
  AND system flag) → Contentless — metafiles, system-flagged records, and nameless
  records never appear in results ([SD] FUN_18001acc0 @ :21186, name-table test
  FUN_180040f20 @ :52006-52011); the volume-root record (5, ".") is exempt from the
  system-flag filter — it IS hidden+system on every real volume and stays as the tree's
  structural root (corpus silent on its fate — PORT-MATRIX §5.11, PARITY-DELTAS D13);
  a non-directory with neither runs nor resident data → Contentless ("metadata records
  like $Bitmap keep their data in typed attributes (0xB0) — no $DATA, nothing to list or
  recover", scan/mod.rs:433-438); $STANDARD_INFORMATION times win over $FILE_NAME times
  (439-442); `filename::choose` picks the display name; deleted = `!hdr.in_use`
  (scan/mod.rs:457); live nodes are `Confidence::High` (444-446); category =
  classify::category(name) (464).
- **Confidence (T11 verified rules)** — `confidence_for(runs, resident, sparse, bitmap,
  size)` (scan/mod.rs:481-520; DRWUI FUN_14038ac90 @ :605686, FUN_14038b0e0 @
  :605920-605925): `size < 1 → Low` (nothing to recover); resident → High (data in the
  record); `size < 0x400 → High` (the small-file fast path — verified input); sparse →
  Low; no runs → Medium; no bitmap / beyond-bitmap → Medium; else (free,total):
  `free==total → High`, `free*2 >= total → Medium`, else Low. The middle bands are the
  product's bitmap-verified stand-in — the reference's deep-pass probes behind them are
  UNRESOLVED (PORT-MATRIX §5.5, PARITY-DELTAS D7); grade placement is engine-side here,
  UI-side in the reference (D8).
- **build_paths(nodes) -> (Vec<PathEntry>, TreeStats { orphans, cycles, resolved })**
  (scan/mod.rs:541-579): memoized parent-chain resolution; `MAX_DEPTH = 128`
  (scan/mod.rs:542); root record resolves to "" and is not emitted (scan/mod.rs:565-569);
  orphans (missing parent) AND cycles both land in **`File Path Lost/<name>`** — the
  reference engine's lost-file root (FUN_180037ea0 @ :44708-44713; scan/mod.rs:571-575),
  the T13 port of the label. Output sorted by path (scan/mod.rs:577).

### 2.11 src/recover/mod.rs — extent reader + writer

- `RecoveryOutcome { path, bytes, sha256, verified }` (recover/mod.rs:15-21).
- `assert_no_overlap(dest, source)` — canonical-path equality only; volume-level check is
  a roadmap deferral (recover/mod.rs:22-35).
- `sanitize_name` — replaces `< > : " / \ | ? *`, control chars <0x20, 0x7F with `_`;
  empty → "_" (recover/mod.rs:38-54).
- `collision_free_path` — `name (2).ext`, `name (3).ext` … up to 10_000 then
  `Error::Limit` (recover/mod.rs:56-69).
- `read_data(volume, node, sink) -> (bytes, sha256)` (recover/mod.rs:72-142):
  **extraction budget = `node.size` (real_size), NOT initialized_size** — module doc quotes
  device-e2e run 46526525092 (every deleted file recovered as 0 bytes when budget was
  initialized_size; the references budget real_size only — recover/mod.rs:79-86). Resident:
  re-reads the record, `validate_and_fixup`, extracts resident $DATA (recover/mod.rs:91).
  Non-resident: walks runs, reads `want = min(run.clusters*cs, remaining)` per run, sparse
  runs write zeros (recover/mod.rs:131-137). SHA-256 computed over the streamed bytes.
  (Note: compressed files are flagged at scan time but NOT decompressed — raw extents are
  copied as-is; see §9.)
- `recover_file(volume, node, dest_dir, source)` (recover/mod.rs:146-188): refuses
  directories; temp file `.dwtmp-5-<record>` → atomic rename (recover/mod.rs:159-166) →
  re-reads the written file, verifies SHA-256 + byte count (`verified`)
  (recover/mod.rs:167-181).

### 2.12 src/classify/mod.rs — the reference's classification/filtering layer (T15+T16 ports)

Four ported tables + a corpus-fidelity test — functional data derived from the corpus
config per ADR 0003 (classify/mod.rs:1-17; REF-SIGNATURES §5-§6):
- **FileFilter.xml membership** — `category(name) -> &'static str` (classify/mod.rs:75-389):
  1,481 unique extensions across the 8 reference categories (graphics 319, document 432,
  email 19, audio 281, video 216, archive 213, bookmarks 1; "other" lists zero extensions
  by design — the reference's catch-all; per-category counts at the table's section
  comments, e.g. classify/mod.rs:87, 154, 263, 268, 308, 344, 385). Lowercased name,
  last-dot split; empty stem or extension → the product's "no-extension" bucket
  (".gitignore"-style lead-dot names have no extension — classify/mod.rs:76-85;
  PARITY-DELTAS D16). Cross-category duplicates (.ari, .md) resolve to the FIRST category
  in config document order (classify/mod.rs:527-534). `classify/filefilter_pairs.rs` (373
  lines) carries the mechanically generated census — 1,481 (extension, category) pairs —
  `include!`d by the fidelity test `membership_matches_the_corpus_census`
  (classify/mod.rs:604-643, census at 618-628).
- **FilterFolder.ini junk lists** — `JUNK_FOLDERS` (Config.Msi, $Windows.~BT/WS/TMP;
  classify/mod.rs:20-25), `JUNK_FILES` (desktop.ini, .DS_Store, $UsnJrnl,
  IndexerVolumeGuid, WPSettings.dat, MountPointManagerRemoteDatabase; classify/mod.rs:28-36),
  `JUNK_FOLDER_NAMES` (the localized "New Folder" set + System Volume Information +
  BitLocker artifacts; classify/mod.rs:41-56); `is_junk_folder` / `is_junk_file`
  (classify/mod.rs:61-68): **EQUALITY matching, never substring** (D10); junk folders are
  suppressed as nodes, children keep their own paths (D17).
- **PriorityDisplayType.xml ordering** — `priority_rank(ext) -> (tier, key)`
  (classify/mod.rs:417-461): Picture 0 / Video 1 / Document 2 / Audio 3 / Archive 4 with
  the 2-digit within-tier keys over the 35 alias extensions; everything else tier 5 /
  key 0 — outside every display tier (D16 records the tier-5 tie-break as a divergence).
- **SumaryFileType unification** — `summary_group(ext) -> Option<&'static str>`
  (classify/mod.rs:394-409): families the summary view counts as ONE type (jpeg/jpg,
  docx/pptx/xlsx/zip, …), member order preserving the config's listing order.
- `sniff(head)` — magic bytes for png/jpeg/pdf/zip only, None otherwise ("never a guess";
  classify/mod.rs:465-479) — still the 4-signature placeholder; the raw_signs.json
  139-entry registry + 8 grammar validators (T17) are deferred (§8, §9).
- Category is classification, NOT carving — no recovery decision derives from it; the
  surfaces that consume it: results filtering/type tree (§4), junk + priority (§4).

### 2.13 src/device/ — device abstraction

- `trait Device: Send + Sync { size, sector_size, physical_sector_size, read_at, descriptor }`
  (device/mod.rs:67-75). `read_at` "Never zero-fills silently" (device/mod.rs:72-73).
- `ACCESS_DENIED_HRESULT = 0x8007_0005` + `is_access_denied()` — platform-independent
  elevation signature (device/mod.rs:34-39). `DeviceEnumeration { descriptors, denied,
  failed }` + `fully_denied()` = nothing opened and ≥1 denial (device/mod.rs:43-58).
- `ImageDevice` — read-only file-backed device, 512-byte geometry, bounds-enforced
  (device/mod.rs:80-136). `AlignedBuf` — no-unsafe power-of-two alignment (device/mod.rs:140-173).
  `OffsetDevice` — clamped partition view (device/mod.rs:178-228).
- `list_devices()` (device/mod.rs:235-244): Windows → `enumerate_physical_drives()`;
  elsewhere → empty (honest platform state).
- `clamped_read(offset, buf, sector, scratch, read_aligned)` (device/mod.rs:265-307):
  platform-independent sector-aligned tiling through a scratch buffer; every byte of buf
  written exactly once across scratch spans (regression-tested for the >1 MiB zero-fill/
  panic bug class, device/mod.rs:416-441).

### 2.14 src/device/raw.rs — Windows raw layer (cfg(windows))

- `PHYSICAL_DRIVE_PROBE_COUNT = 32` (raw.rs:58); `SCRATCH_TRANSFER_BYTES = 1 MiB` (raw.rs:65).
- `RawDevice::open` (raw.rs:94-166): CreateFileW GENERIC_READ only, share read|write,
  buffered handle; geometry via IOCTL_DISK_GET_DRIVE_GEOMETRY_EX +
  IOCTL_STORAGE_QUERY_PROPERTY(StorageAccessAlignmentProperty) (raw.rs:213-298), with
  GetFileSizeEx fallback for `\\?\` plain files (raw.rs:302-314); implausible sector size
  rejected (raw.rs:142-154).
- `aligned_read` (raw.rs:168-208): **absolute seek (SetFilePointerEx) before EVERY ReadFile**
  — the file-pointer bug found on real-device run 46498702569 (raw.rs:177-183); short reads
  error (raw.rs:199-205).
- `enumerate_physical_drives()` (raw.rs:377-393): probes PhysicalDrive0..=31, classifying
  access-denied separately — never a silent empty list (AUDIT-PRIVILEGE §1, raw.rs:372-376).

### 2.15 src/partitions.rs — MBR + GPT

- `MBR_SIGNATURE = 0xAA55` (partitions.rs:15), `MBR_NTFS_OR_IFS = 0x07` (partitions.rs:18),
  `MBR_GPT_PROTECTIVE = 0xEE` (partitions.rs:20), `GPT_BASIC_DATA` GUID string
  (partitions.rs:23). GPT bounds: ≤1024 entries, entry size 92..=1024 (partitions.rs:26-28).
- `parse_partitions(device)` (partitions.rs:55-71): sector 0 must carry 0x55AA; protective
  MBR → GPT path, else 4 primary MBR entries (partitions.rs:73-106). **Extended/EBR chains
  (types 0x05/0x0F) are SKIPPED — recorded v1 scope** (partitions.rs:89-93, module doc 1-9).
- `parse_gpt` (partitions.rs:108-158): header at LBA1 "EFI PART", entries LBA@72,
  count@80, entry size@84; mixed-endian GUID formatting via `guid_le` (partitions.rs:187-204).
- `probe_ntfs(device, offset)` — authoritative NTFS detection: OEM "NTFS    " + 0x55AA at
  the partition start (partitions.rs:173-183); invoked per entry by `with_ntfs_probes`
  (partitions.rs:163-171); MBR 0x07 alone is NOT authoritative (also IFS/exFAT —
  partitions.rs:160-166, 16-18).

### 2.16 src/error.rs

- `Error::{Io, Cancelled, Parse{context,offset}, Runlist{context,offset}, TornRecord,
  Device{context,offset}, DestinationOverlapsSource, PermissionDenied, Windows{code,message},
  Limit}` (error.rs:14-44). Variant discipline documented at error.rs:1-11 (Parse =
  on-disk structure wrong; Device = substrate failure; Runlist carries the violating byte
  offset; Limit = documented engine bound).

---

## 3. Scan pipeline end-to-end (who calls whom)

1. **UI invoke** `start_scan` (src-tauri/src/commands.rs:65-72) → `AppState::start_scan`
   (ipc/src/state.rs:355-381): `find_volume` resolves the target to
   `(Arc<dyn Device>, RegisteredVolume{offset,size,...})` (state.rs:247-282); spawns a
   worker thread running `run_scan` (state.rs:377-379).
2. **run_scan** (state.rs:811-932): wraps the device in `OffsetDevice` (state.rs:828-829) →
   `NtfsVolume::open` (ntfs/mod.rs:81-87: sector-0 read → `BootSector::parse` →
   `MftReader::from_boot` with the record-0 $MFT name gate, the $MFTMirr bootstrap
   fallback, and the fragmented-$MFT $ATTRIBUTE_LIST chain, mft.rs:355-397). The open
   volume is kept on the job for preview + recovery (state.rs:837-841).
3. **Stages/weights** (state.rs:845-853): `volume-analysis` 0.04 → `quick-index` 0.80 (the
   MFT walk) → `tree-build` 0.16; `overall = 0.04 + 0.80 * fraction` (state.rs:876);
   `bytes_total` from boot (state.rs:846); `bytes_scanned = records_done * 1024`
   (record_size_hint, state.rs:818-819, 877 — a synthetic estimate, on the METRICS.md ban
   list; ipc-bench records it raw, ipc-bench.rs:159-162). ETA when elapsed>0.05s and
   fraction>0.02 (state.rs:879-882).
4. **MFT walk** — `quick_scan` (core, scan/mod.rs:119-210) with `ScanCallbacks{on_node,
   on_progress}` (scan/mod.rs:111-114). Core cadence: a progress event every 128 records
   (scan/mod.rs:24, 199-206); the library streams EVERY node; there is no node-batching op in
   the contract (the CORE-SUPPORT-PLAN W2 `onScanNodes` op is NOT implemented — §9).
   IPC `on_node` (state.rs:856-872) appends node+DTO to parallel vectors, bumps
   files_found/data_found_bytes/current_path/throughput; `on_progress` (state.rs:873-885)
   updates stage/overall/bytes/ETA then `broadcast_progress()` to all live sinks
   (weak-refs pruned, send outside the lock — state.rs:734-747).
5. **Classification** happens inside `record_outcome` per record (scan/mod.rs:464) — the
   FileFilter.xml port (§2.12) — not as a separate pass.
6. **Tree build** — after the walk, `build_paths(nodes)` (core scan/mod.rs:541; called at
   state.rs:911-915) → record→path map attached to DTOs (state.rs:916-930); orphan/cycle
   roots are `File Path Lost/<name>` (scan/mod.rs:571-575).
7. **Session persistence** — `finish_scan` (state.rs:954-977) sets stage done/1.0, then
   **auto-saves the session** via `save_session` (state.rs:974-976; save writes a
   version-1 `.rsf` JSON document `{version, meta, params, nodes: Vec<FileNode>,
   paths: BTreeMap<u64,String>}` — state.rs:617-625, 450-484 — mixed serde casing is
   frozen format, state.rs:610-616).
8. **Pause/resume/cancel**: `pause_scan` sets `control.pause` (state.rs:391-401);
   `cancel_scan` sets cancel AND clears pause so a paused scan can stop (state.rs:414-427);
   core loop honors both (scan/mod.rs:140-146). Cancelled scans still auto-save partial
   results (state.rs:973-976; test seeded_image.rs:329-349).
9. **Failure path**: any engine error → `scan_failed` (state.rs:934-952) with the mapped
   machine code + full human message in `FailureInfo` (code/reason_key/message,
   dto.rs:99-107).
10. **Recovery flow** (separate): `start_recovery` (ipc/src/results.rs:588-662) resolves
    `RecoverySelection::{Nodes,All}` against the DTO index, validates the destination by
    writing a probe file (`validate_destination_real`, results.rs:664-673), then
    `run_recovery` (results.rs:675-836): per node → collision policy check against the
    real destination (skip/overwrite/rename, results.rs:735-753) → `recover_file` (core)
    → items streamed at REPORT_ITEM_CAP=500 (results.rs:17); final status
    completed/completed-partial/cancelled (results.rs:806-816).

---

## 4. diskwizard-ipc

**Error model**: `IpcError { code, message, reason_key }` (ipc/src/lib.rs:28-55);
`From<diskwizard_core::Error>` maps every engine variant to a distinct machine code —
destination-overlap, engine-io, engine-cancelled, engine-parse (Parse+Runlist),
engine-torn-record, engine-device (Device+Windows), engine-limit, device-permission
(lib.rs:57-85). `not_available()` = code "not-implemented" (lib.rs:51-55).

**Ops the bridge serves (the connector's 36 ops — ui/src/connector/contract.ts:637-645;
the 36 dev-panel ops setScenario/getScenario/setSeed/reset at contract.ts:650-655 are
mock-only). 37 Tauri commands exist because onScanProgress/onRecoveryProgress are
subscribe/unsubscribe pairs (src-tauri/src/commands.rs:1-3):**

| Domain | Op / bridge function (ipc) |
| --- | --- |
| devices | `list_devices` AppState::list_devices (state.rs:286-338; refreshes physical set first, state.rs:347-351); `get_device_info` (state.rs:340-345); `refresh_devices` (state.rs:238-245 — keeps registered images, replaces physical set) |
| scan | `start_scan` (state.rs:355-381); `pause_scan`/`resume_scan`/`cancel_scan` (state.rs:391-427); `get_scan_state` (state.rs:429-432); `onScanProgress` = `subscribe_scan`/`unsubscribe_scan` (state.rs:434-446, primes new subscribers with a snapshot) |
| results | `get_result_tree` (results.rs:375-396 — modes "path"/"type"; any other mode → empty page, the "raw" deep-scan branch results.rs:386-393); `query_results` (results.rs:280-314); `get_node_detail` (results.rs:328-373); `count_results` (results.rs:316-326) |
| preview | `request_preview` (results.rs:506-585); `get_thumbnail` — honest null, no renderer (commands.rs:177-189) |
| sessions | `save_session`/`load_session`/`list_sessions`/`get_session_meta` (state.rs:450-486; 486-551; 553-574; 576-586) |
| recovery | `start_recovery` (results.rs:588-662); `cancel_recovery` (AtomicBool, commands.rs:255-260); `get_recovery_state` (commands.rs:262-269); `get_recovery_items` (commands.rs:271-280 → `RecoveryJobHandle::items`, results.rs:874-884); `onRecoveryProgress` = `subscribe_recovery_progress` (commands.rs:282-294); `get_recovery_report` (commands.rs:296-305 → `RecoveryJobHandle::report`, results.rs:886-893) |
| health | `get_health` — typed `health-unavailable` (SMART deferred; commands.rs:306-318); `dry_run_repair` — REAL boot + backup-DBR checks (state.rs:1102-1142); `apply_repair`/`undo_repairs` — typed `not-implemented` (engine is read-only on sources; commands.rs:327-362); `get_undo_log` — empty (commands.rs:347-351) |
| system | `get_driver_status` (no kernel driver, userspace raw access; commands.rs:371-382); `get_app_info` (commands.rs:383-393); `validate_destination` (real create+probe+free-space check; commands.rs:394-447); `pick_directory` — honest null (rfd/tauri conflict; commands.rs:443-451); `list_mount_points` (state.rs:1020-1077, GetLogicalDrives + GetDiskFreeSpaceExW, Windows-only); `open_path` (explorer; state.rs:1081-1097) |

**Results storage**: **in-RAM, not SQLite** — `ScanJobHandle` keeps parallel
`nodes: Vec<FileNode>` / `dtos: Vec<ResultNode>` / `paths` / `index` under mutexes
(state.rs:639-643); queries clone + filter + sort each time (results.rs:280-314). The
core-side SQLite SessionStore was removed as dead code; the shipped persistence is the
bridge's `.rsf` JSON (docs/ROADMAP.md:21-24). Sessions dir = Tauri app_data_dir/sessions
(src-tauri/src/lib.rs:49-57).

**Filter/sort model** — `ResultsFilter { node_id (dir:/cat: scopes), tree_mode, search
(name+path substring, case-insensitive), categories, date_from/to (day-granularity,
approximate millis — results.rs:117-129), size_min/max, extensions, origins,
hide_empty_files }` (dto.rs:153-167; matching at results.rs:132-222). **Junk suppression
(T15 port)** is wired into `filter_matches` (results.rs:159-172): junk FOLDER/FILE nodes
never appear in results (FilterFolder.ini equality port; children of junk folders keep
their own paths — PARITY-DELTAS D17). Sort fields name/modified/type/size/confidence
(+id tiebreak; results.rs:243-278); the "type" sort is category-major, then
**priority-minor** — `priority_of` (results.rs:236-241) applies PriorityDisplayType
tier+key (Picture 0 … Archive 4, 5 = outside every tier), extension name as the stable
tie-break (results.rs:255-266; D16). Page: offset + limit clamped 1..=10_000
(results.rs:300). Trees: path tree caps at 500 children (results.rs:436-441); node ids
`mft-<record>` (results.rs:76), `dir:<path>` (results.rs:401-451), `cat:<category>`
(results.rs:482). `category_id` now maps the FileFilter port's output directly to the 8
contract ids; "no-extension" carries no category in the DTO (results.rs:19-35).
Confidence grade: size==0 → "poor"; High→good, Medium→fair, Low→poor (results.rs:37-46)
— contract names excellent/good/fair/poor/unknown (dto.rs:124) but only good/fair/poor
are produced.

**Preview**: bounded at `PREVIEW_MAX_BYTES = 256 KiB` (results.rs:16); text extension list
`TEXT_EXTENSIONS` (results.rs:501-504) → Text payload, others → Hex; both truncated at
64 KiB (results.rs:547-568); directories → `preview-unsupported` (results.rs:516-519).
**`ipc-bench`** (ipc/src/bin/ipc-bench.rs): drives the real AppState with a timed sink —
first-event latency, complete latency, cadence median/p95/max, session save/load/resume
correctness, cancellation responsiveness (report blocks at ipc-bench.rs:42-99).

---

## 5. src-tauri command surface

37 `#[tauri::command]`s registered in `generate_handler!` (src-tauri/src/lib.rs:59-97),
bodies in commands.rs:45-461. All delegate to diskwizard-ipc; `src-tauri` has no engine
logic and no direct diskwizard-core dependency (src-tauri/Cargo.toml:15-22).
`AppError` serializes `{kind:"ipc", code, message, reasonKey}` — reasonKey must survive for
i18n (src-tauri/src/lib.rs:21-44). High-frequency streams use `tauri::ipc::Channel<T>`
adapted into `ChannelScanSink`/`ChannelRecoverySink` (commands.rs:27-41); the TS side maps
`onScanProgress` to invoke('subscribe_scan_progress', {channel}) (ui/src/connector/tauri/
tauri-connector.ts:214-219). Elevation: `requireAdministrator` manifest
(src-tauri/windows-app-manifest.xml:23), asserted embedded in the built exe by e2e.yml.
Config: frameless window 1280×800, NSIS bundle (src-tauri/tauri.conf.json:10-31).

---

## 6. Tests, fixtures, runners

### Rust (85 tests counted statically with `#[test]`)

| File | # | What it asserts |
| --- | --- | --- |
| core src/ntfs/boot.rs tests (97-151) | 4 | boot parse round-trip, OEM reject, bogus record size reject, positive clusters-per-record path |
| core src/ntfs/record.rs tests (175-298) | 7 | fixup restores originals, **torn tail + valid walk → ToleratedRaw (the T6 salvage rule)**, torn + broken walk rejected, clean-USN broken walk rejected, header fields/magic, plausibility bounds, partial-USA tolerance |
| core src/ntfs/attribute.rs tests (198-342) | 6 | resident/non-resident decode, length-overrun rejected, **$FILE_NAME gate: valid names pass, all 9 invalid chars fail the walk, unparsable content fails** |
| core src/ntfs/runlist.rs tests (166-254) | 8 | single run, **multi-byte LE fields (the real-volume failure shape)**, negative delta rejection (2), sign-extension, sparse, physical_offset mapping, bad field sizes/terminator |
| core src/ntfs/filename.rs tests (120-218) | 5 | name/parent/namespace parse, Win32-over-DOS choose, **the reference picker matrix (first-two rules, longer-POSIX, DOS+POSIX, third-never-counts)**, invalid-char detector, truncated name rejected |
| core src/ntfs/mft.rs tests (430-559) | 3 | $ATTRIBUTE_LIST entry decode + bounds, **install_runs dedupe/rebase**, read_through_map straddling/sparse refusal |
| core src/partitions.rs tests (219-341) | 3 | MBR entry + NTFS boot probe, GPT entry + probe, non-MBR rejected not guessed |
| core src/classify/mod.rs tests (481-643) | 7 | FileFilter membership spot checks per category + cross-category duplicates, junk lists (equality, never substring), priority tiers + 2-digit keys, summary groups, magic sniff — plus the **fidelity mod (604-643): membership_matches_the_corpus_census — ALL 1,481 extensions against the generated census pairs** |
| core src/scan/mod.rs tests (623-658) | 1 | **recycle_family_name_matrix** — the recycle-folder/SID/twin-grammar vs metafile-phantom matrix (the $Repair phantom) |
| core src/recover/mod.rs tests (190-197) | 1 | name sanitization |
| core src/device/mod.rs tests (309-464) | 6 | AlignedBuf, access-denied classification, fully_denied signature, image bounds, **clamped_read regression over scratch spans (the >1 MiB zero-fill bug class)**, bad geometry/error propagation |
| **core tests/fragmented_mft.rs (integration, NEW, 165 lines)** | 4 | the $ATTRIBUTE_LIST chain walks BOTH fragments (total_records from the merged map; every seed found incl. fragment-2 records; extension record skipped not corrupt), fragment-2 recovery byte-identical (SHA-256 verified), **record-0 $MFT name gate falls back to the $MFTMirr twin**, gate rejects when both copies fail |
| **core tests/seeded_image.rs (integration, 727 lines)** | 16 | live+deleted found w/ sizes/parent/confidence + **metafiles-with-$DATA never listed ($-prefix + name-table filters) + volume root kept + skipped-not-corrupt (corrupt==0, skipped>=1)**, monotonic progress, tree paths, **torn-but-valid-walk salvaged (listed, torn==0), torn+broken-walk rejected (torn==1)**, **fully-reallocated deleted destroyed (destroyed==1, not listed), partially-overwritten stays listed, size-1023/resident fast path**, cancellation preserves partials, recovery roundtrip byte-identical vs manifest + collision "(2)", **deleted file with zeroed initialized_size recovers fully (real-Windows regression)**, deleted-with-intact-extents recovery, **$Bitmap located by name when record 6 is swapped with a file record, $Bitmap loads from the real unnamed-$DATA carrier (data_locations non-empty, allocated_count>0), the legacy typed-0xB0 form via reverse patch, the structural fallback when record 6's name is corrupt, the recycle-bin subtree stays in results ($RECYCLE.BIN/SID/$R+$I/desktop.ini with the $R twin byte-identically recoverable; "System Volume Information" stays filtered)** |
| ipc src/lib.rs tests (163-183) | 1 | iso8601 known instants incl. negative time |
| **ipc tests/bridge.rs (integration, 580 lines)** | 9 | monotonic streamed progress + completion, honest pause/resume/cancel state machine, filter/sort/tree/detail, text/hex preview + bounds, session save/list/load roundtrip + corrupt-file rejection, **wire shapes pinned exactly (nodeIds/nodeIds casing)**, recover-all byte-identical vs manifest, skip/overwrite collision policies, **junk_filter_and_priority_ordering (NEW: junk names never appear; priority tier+key monotonic within a category)** |
| testkit src/lib.rs classify_tests (812-853) | 4 | classify_recovered: identical / exactly-sized zero buffer (TrimmedZero) / wrong-size zeros / garbage |

Totals: core unit 51, core integration 20, ipc 1+9, testkit 4 = **85** (was 54 at the
pre-port sheet). No tests in src-tauri (shell is thin by design). `cargo test` on Linux
runs the three default members; `cargo test --workspace` (e2e.yml) adds the shell
compile. worklog/VALIDATION/p0/README.md records the per-port matrix (T5-T13 rows) and
the 73-test green state at the Task-13 close.

### Fixture generation (testkit)

- `build(files: &[SeedFile]) -> SeededImage` (testkit/src/lib.rs:332-334) delegates to
  `build_impl(files, None, false)` (lib.rs:361-776): writes REAL NTFS structures — boot
  sector, $MFT records 0-6 ($MFT/$MFTMirr/$LogFile/$Volume/$AttrDef/root/$Bitmap) + the
  extension record (fragmented images), 1024-byte records with USA fixup applied
  (build_record/build_record_with_base, lib.rs:276-313), little-endian runlists with
  sign-bit reservation (encode_runs, lib.rs:121-145 — the encoder was rewritten to LE
  after the endianness divergence, lib.rs:110-119), 8-cluster $Bitmap marked for
  live+metadata clusters (marking incl. the reclaim modes, lib.rs:708-766), deleted
  files = in-use bit cleared + clusters freed (bit-level surgery; the FS's own
  bookkeeping is not replayed — documented limitation lib.rs:8-11). Deterministic
  content via xorshift64* per record number (content_bytes, lib.rs:92-108). Manifest
  carries name/size/sha256/deleted/resident (lib.rs:71-78).
- **$STANDARD_INFORMATION flags are real now** — metafiles carry hidden|system (0x06),
  regular files archive (0x20) — the flags the engine's metafile tests read
  (attr_standard_information, lib.rs:207-217).
- **Record 6 is built in the REAL shape NATIVELY** — $Bitmap's cluster data as the
  record's unnamed non-resident $DATA (0x80), the shape Windows/mkntfs/ntfs3 write; the
  typed 0xB0 encoding is a legacy alternate covered by byte-patching (lib.rs:527-549;
  PARITY-DELTAS D18).
- **`build_with_recycle_bin(files)`** (lib.rs:343-345) — NEW: models the post-recycle
  state of a real Windows volume — a hidden+system "$RECYCLE.BIN" directory, an
  "S-1-5-21-100-200-300-1000" SID subfolder, the "$RKRNLBY1.jpg" restore twin (1 KiB of
  real, recoverable non-resident content) + the "$IKRNLBY1.jpg" resident info twin (the
  544-byte Vista+ $I shape, not parsed by the engine) + desktop.ini, and a hidden+system
  "System Volume Information" directory as the non-recycle control group (records
  built at lib.rs:621-692; twin runs allocated lib.rs:428-432).
- **`build_fragmented_mft(files, fragment1_records)`** (lib.rs:347-359) — NEW: splits the
  $MFT across two fragments; record 0's own $DATA runlist covers fragment 1 only, an
  $ATTRIBUTE_LIST entry points at a nameless extension record (base record 0, carrying
  fragment 2's $DATA segment continuing at the fragment-2 start VCN —
  attr_attribute_list lib.rs:221-234, attr_nonres_data_at lib.rs:243-271, extension
  record lib.rs:553-571). This is the fragmented-$MFT bootstrap shape the engine
  follows (reference FUN_18001a540 @ :20769).
- `SeedFile` builders: `.deleted() .fragmented() .reclaimed() .reclaimed_first_run()`
  (lib.rs:49-68) — the `Reclaim::{Freed, All, FirstRunOnly}` matrix for the viability
  fixture classes (lib.rs:21-27).
- `seed.rs`: `wrap_mbr` (single 0x07 partition at LBA 1, seed.rs:30-44), the 11-file e2e
  seed set (resident tinies → 5 MB video, fragmented, 2 deleted — seed.rs:49-137, now
  carrying the reclaim field), `write_seed(dir)` → image.raw + manifest.json with
  `expect: live|deleted` (seed.rs:140-168).
- `RecoveredClass::{Identical, TrimmedZero, Mismatch}` + `classify_recovered`
  (lib.rs:779-810) — the honest physics classifier for trim-enabled runners
  (runs 46529066159/46531558524 evidence, lib.rs:781-790).

### dw-e2e runner (crates/diskwizard-testkit/src/bin/dw-e2e.rs)

4 subcommands: `plan` (geometry + LBA0 hexdump + partition JSON, 303-347), `scan`
(volume info + summary + nodes JSON, 349-461), `recover` (manifest-driven validation,
466-760), `seed` (writes the local seed, 294-301). Exit: 0 success / 1 failed
expectations / 2 usage (dw-e2e.rs:18, 229-231, 247-302). Works against ImageDevice
locally or RawDevice on Windows (\\.\ and \\?\ paths, dw-e2e.rs:36-43).
- **NEW JSON surface for the surgical-delete scenario**: `volume_info` emits
  `bitmap_data` — the volume-absolute (offset, bytes) of every loaded $Bitmap data
  segment (dw-e2e.rs:84-95, 140-166) — and `node_out` emits each node's non-resident
  $DATA runs (dw-e2e.rs:108-116, 206-216); together they let the Windows phase-1 script
  simulate a REAL deletion through the detached VHD.
- Expectation classes: `live`, `deleted` (byte-identical), `recycle` ($R twin located
  case-insensitively — run 46529066159 lesson, dw-e2e.rs:668-733), `gone` (529),
  `deleted-or-trimmed` (identical OR exactly-sized all-zero — 590-667).
- Windows staging lives in `crates/diskwizard-testkit/windows-e2e/`:
  common.ps1, phase1.ps1 (MBR VHD + permanent/recycle/folder deletions; **the surgical
  delete now clears the in-use bit AND frees the victim's clusters in $Bitmap through
  the VHD — the exact on-disk state a real deletion leaves, and required since the
  viability model destroys fully-claimed deleted records — phase1.ps1:103-172, the
  bitmap_data guard at 128-129, the free-loop at 142-166**), phase2.ps1 (GPT +
  engine-located MFT record corruption), phase3.ps1 (quick format rescan; **the phantom
  contract now knows the ported-filters semantics: SVI itself is filtered so its
  post-format mount artifacts (WPSettings.dat) surface as "File Path Lost/*" orphans —
  excluded with the full run-46798738685 rationale, phase3.ps1:46-66**), selfcheck.ps1.

### UI tests

22 vitest files in ui/tests/, **140 `test()/it()` cases counted statically** (largest:
connector-mock 28, stores 12, node-space 11, format 10, components 9); worklog cites
"145/145" at the bridge landing (worklog.md:162, ROADMAP.md:44) — treat 140 as the
current grep count. Playwright e2e: ui/e2e/smoke.spec.ts (6 cases) +
responsive.spec.ts (4 cases). UI tests run against the mock connector (e2e.yml:24-30);
`VITE_CONNECTOR=tauri` is build-time only.

### Fuzz (3 targets, 60 s each in CI)

fuzz_mft_record (validate_and_fixup + parse_header on 1024-byte inputs — the T6
tolerance path renamed from apply_fixup, fuzz_targets/fuzz_mft_record.rs:10),
fuzz_attribute (iterate), fuzz_runlist (decode) —
crates/diskwizard-core/fuzz/fuzz_targets/*.rs:1-12.

---

## 7. CI workflows (.github/workflows/)

| Workflow | Trigger | What runs |
| --- | --- | --- |
| ci.yml | push(main)/PR | linux + windows jobs: fmt --check, clippy -D warnings, cargo test (default members), release build; linux adds cargo-deny licenses/advisories |
| e2e.yml | push(main)/PR | windows-latest: pnpm UI install/typecheck/vitest (mock connector), UI build with VITE_CONNECTOR=tauri, `cargo test --workspace`, release build, **elevation-manifest assertion** (UTF-16 + Latin-1 decode of diskwizard-app.exe must contain requireAdministrator — runs 46549761483/46550629393 history), artifact upload |
| device-e2e.yml | push(main)/dispatch | windows-latest, 45 min: build dw-e2e → selfcheck.ps1 (raw-device read path through \\?\ + RawDevice + partitions) → phase1 (MBR VHD 768 MB) → phase2 (GPT VHD 512 MB) → phase3 (quick format) — real formatting, real deletions, engine-located MFT corruption; artifacts always uploaded |
| fuzz.yml | push(main)/dispatch | ubuntu: nightly + cargo-fuzz 0.13.2, RUSTUP_TOOLCHAIN=nightly, 60 s per target × 3 |
| bench-smoke.yml | **PR** + dispatch | windows: 3 scenarios (recent_permanent_delete, delete_folder_with_contents, mft_record_damage) via run_bench.ps1 (CLI + IPC), clean-detach contract check, linux reference pass (records honest deferral when smoke keeps no VHD), metrics job computes + gates |
| bench-regression.yml | push(main) | smoke subset vs tests/bench/baseline.json — **still a bootstrap baseline: schema-only, all values null by design (tests/bench/baseline.json:1-9, BASELINE-CHANGELOG.md:3-5); the gate records every metric as a record-candidate, never silent pass/fail (bench-smoke.yml metrics step name says "bootstrap — record, never silent-pass")**; the gate itself has run green on four consecutive commits since the Task-14 session (46579905699/46579465525/46582847053/46586641170 — worklog.md:313) |
| bench-full.yml | nightly + dispatch | 13 scenarios in 2 groups (g1: 7 decay/control, g2: 6 incl. overwrites) with -KeepVhd; linux reference runs (TSK/ntfs-recover/mft-rescue against the same image bytes); metrics merge + gate; 90-day artifacts |
| bench-release.yml | tags v* | full 13-scenario matrix against the tagged tree; metrics for docs/BENCHMARKS.md |

Bench harness detail: run_bench.ps1 builds a realistic corpus (233 files/~908 MB, 4 size
tiers, fragmentation, ADS/hard-links/sparse/compressed, CJK + long paths —
tests/bench/README.md:5-7), takes engine-independent cluster-level ground truth through
the detached VHD, and since 8e76fa1 sets manifest expectations post-decay from that
ground truth (live/'recycle'/'deleted'/'deleted-or-trimmed') and decodes the boot 0x40
record-size byte as signed (the old decode computed 2^118 for 0xF6 — run 46578209564,
git show 8e76fa1). Task-14's follow-ups are in the current script: a TRUE full format is
impossible on thinly-provisioned VHDs (Format-Volume -Full "Not Supported",
format.com /P:1 not allowed) so 'full_format' = quick format + zero-fill of every free
cluster (run_bench.ps1:214-247), and overwrite_100 treats a disk-full on the final fill
write as target-REACHED, never a crash (run_bench.ps1:287-299).

**Device-e2e status through the port line (the failure chain the worklog records)**:
T9's run 46596436834 failed at phase 1 — the real record 6 carries $Bitmap as unnamed
$DATA, not typed 0xB0 (root cause: PARITY-DELTAS D15; fix d788437 CONFIRMED on hardware
by run 46796720820 — the surgical delete freed 75 clusters, bitmap_data populated,
worklog.md:338-345); the recycle-expectation failure that run exposed was the T7
listing filters dropping $RECYCLE.BIN (first red run 46594623153 on 143f466; fix =
the D19 exemption, confirmed on hardware by 6591e64 with phases 1+2 green, run
46796720820's follow-up, worklog.md:346-357); the phase-3 quick-format layer fixed the
$Repair twin-grammar phantom and the "File Path Lost/*" orphan contract at fc80187
(device-e2e run 46798738685 evidence, worklog.md:358-367 — the fc80187 device-e2e run
was in flight at the parallel session's close; its result is the next session's first
input). Known-open gates per worklog.md: bench-regression baseline bootstrap (no green
bench-full yet → baseline.json values null; bench-full 46586651874's conclusion is the
recorded next input for baseline population — worklog.md:313); Task 11 recorded
ci/e2e/device-e2e/fuzz all green at 46552365948-46552366128 (worklog.md:227-243);
Task-15's session-open CI reality: ci/e2e/fuzz/bench-regression green (worklog.md:322).

---

## 8. docs/ROADMAP.md + ADRs + PARITY-DELTAS

### ROADMAP.md (state as of 2026-12-02)

**Implemented today (do not re-scope)** (ROADMAP.md:11-50): core engine list (matches §2
exactly — verified line by line), partition layer, Windows device layer, the full 36-op
connector bridge, testkit. Notes the core SQLite SessionStore removal (ROADMAP.md:21-24).

**Next, in dependency order** (ROADMAP.md:52-75) — each checked against code reality:
1. **Deep scan** (54-61): raw-sector scan for orphaned FILE records (record-size stride +
   fixup+header validation; ntfs-recover scanner.rs:314-358 + mft-rescue filter cited),
   merged with quick scan via weighted monotonic progress, streamed, cancellable,
   checkpointed in .rsf; fills the `raw` tree branch and raw-origin nodes the connector
   models. **Code reality: nothing exists — `Stage::Deep` is an empty enum variant
   (scan/mod.rs:57-61); the "raw" tree mode returns an empty page (results.rs:386-393).**
2. **$ATTRIBUTE_LIST following** (62-66): **partially landed — the $MFT-bootstrap chain
   IS implemented + unit/integration-tested (mft.rs:212-308; tests/fragmented_mft.rs);
   the deferred remainder is per-file following (extension records' $DATA runs with
   depth limit 4 + visited-set + start_vcn sort). Code reality: extension records are
   dropped (base_record != 0 → Contentless, scan/mod.rs:334-337) — the deferral matches
   code.**
3. **Native folder picker** (67-71): pickDirectory honestly null (commands.rs:443-451) —
   rfd conflicts with tauri 2.13 webkit2gtk on Linux.
4. **Overlapped sliding-window reader + unbuffered sweep** (72-75): FILE_FLAG_NO_BUFFERING
   + N-slot OVERLAPPED reads; the current handle is deliberately buffered-but-aligned
   (raw.rs:30-38) so this is a flag change, not a semantics change.

**Deferred explicitly** (ROADMAP.md:77-105): other filesystems (FAT/exFAT/ext*/HFS+/Btrfs/
ZFS/ReFS — partition enumeration first, then one at a time behind the same Device traits);
carving (only classify::sniff exists); repair ops (algorithm studied + cited, connector
carries dryRun/apply/undo — typed not-available; photo/document/video "repair" is product
intent only, no code); VSS/LVM-LDM/SMART/imaging/preview-thumbnails/licensing-BitLocker-UAC
(the v0.3.4 contract has no home for them — decision needed); Windows 7 SP1 target
(stable Rust tier-1 floor is Win10 — CI-limited, documented); MSIX/NSIS bundling + UI
screenshot tours (removed with the old layout).

**NEW: "Clean-room port session deferrals" (ROADMAP.md:108-154)** — the Task-13/15
follow-up scope, each a coherent unit for a follow-up session: T14 result groups
("Reconstructed" + "File Path Lost" grouping semantics; needs deep scan + the USN
backfill chain, ROADMAP.md:113-119); **T15 DONE @ 5857c2d** (junk filter + priority
ordering, ROADMAP.md:120-123); **T16 DONE @ 5857c2d** (the 1,481-extension classifier,
ROADMAP.md:124-127); **T17** signature registry + grammar validators (raw_signs.json 139
entries, dual magic registries, the 8 validators — ROADMAP.md:128-132); the T11
middle-band probes (UNRESOLVED) + preview-time up-only re-grade + parent propagation
(ROADMAP.md:133-136); **a dedicated recycle-bin flow** (recycle result group + $I-record
parsing to restore ORIGINAL paths — the Vista+ 544-byte $I format: version, file size,
deletion time, original path UTF-16 — ROADMAP.md:137-151); USN backfill / deep scan /
other filesystems / carving / imaging unchanged deferrals.

### ADR/0001-engine-foundation.md

Pure-Rust NTFS engine, no FFI parsers/libfsntfs; layering ui→contract / src-tauri thin
shell / diskwizard-ipc Tauri-free bridge / diskwizard-core — "the engine never leaks past
the bridge; the bridge never leaks into the shell" (ADR-0001:20-26); one shell (mock-era
ui/src-tauri removed); honest typed errors over simulated data; NTFS-first discipline.

### ADR/0002-privilege-model.md

Blanket "run as admin" was reviewed and rejected as philosophy; the product ships
`requireAdministrator` at launch because 7 of 37 commands (device enumeration/scan/
preview/recovery-read/dry-run-repair) all funnel into CreateFileW on \\.\PhysicalDriveN
and the first screen IS enumeration (ADR-0002:62-77, 91). Access-denied is a typed
`device-permission` state, never a silent empty list (ADR-0002:96-100). Evolution triggers
for an out-of-process elevated helper are explicit (ADR-0002:132-140).

### ADR/0003-clean-room-port.md (NEW this port line)

The port discipline the T5-T16 commits follow: the corpus (heicfast/DiskWizard_research,
re-upload of easeus-drw-research — no open license, never a build input) is ground truth
for BEHAVIOR only; algorithms/semantics/functional constants cross over as fresh
idiomatic Rust, every port cites the corpus artifact in its commit, every port is proven
by a test pinning the reference's observable behavior; decompiled text and
vendor-copyrightable expression never ported (ADR-0003:37-99). Divergence policy:
docs/PARITY-DELTAS.md, one entry per divergence or preserve-where-undocumented
(ADR-0003:92-99).

### docs/PARITY-DELTAS.md (NEW this port line)

The D1-D19 ledger (PARITY-DELTAS.md:1-269): D1 the torn-tolerance port decision; D2 the
0x3F7 attribute-walk cap divergence (product walks to used_size); D3-D6/D9 preserves
(chunked MFT reads, sparse-hole semantics, compressed-$DATA, tree cycles, sparse
representation); D7/D8 the recovery-chance middle band + grading placement; D10
junk-name equality scope; D11 data-provenance note; D12 boot-geometry strictness; D13
the volume-root record; D14 the $FILE_NAME gate; D15 the $Bitmap unnamed-$DATA carrier;
D16/D17 priority tie-break + junk suppression granularity; D18 the structural record-6
fallback + native-shape fixture; D19 the recycle-family exemption + twin grammar.

---

## 9. Open surfaces / known gaps (own reading, cross-checked with ROADMAP + PARITY-DELTAS)

1. **Deep scan does not exist** — no raw-sector orphan-record scan, no "raw"-origin
   nodes; `Stage::Deep` unused; the connector's raw tree mode returns an empty page
   (results.rs:386-393). ROADMAP item 1. The USN-journal backfill chain (REF-NTFS §7)
   belongs to this line and is likewise absent.
2. **Per-file $ATTRIBUTE_LIST following not implemented** — entries parsed only; the
   $MFT-BOOTSTRAP chain is implemented (mft.rs:212-308; proven by
   tests/fragmented_mft.rs), but regular files' extension records (base_record != 0)
   are still dropped from the scan entirely (scan/mod.rs:334-337) — large/fragmented
   files whose runs live in extension records recover no data runs. ROADMAP item 2.
3. **Results storage is unbounded in-RAM with full clone+filter+sort per query**
   (state.rs:639-643, results.rs:280-314); the CORE-SUPPORT-PLAN workstreams (SQLite
   results DB, SQL-pushed filters, 250-node/200 ms node streaming via an onScanNodes op,
   mid-scan tree building) are planned-not-built — the contract has no onScanNodes op and
   the UI receives progress events only, not streamed nodes.
4. **bytes_scanned is a synthetic estimate** (`records_done * 1024`, state.rs:818-819,
   877) — on the METRICS.md ban list; no real byte accounting exists yet.
5. **Compressed/encrypted $DATA is copied raw, not decoded** — flags parsed
   (attribute.rs:153-156) and sparse affects confidence, but read_data never decompresses;
   compressed files recover their raw compressed stream. (Reference-equal: no
   decompression exists in the reference engine either — PARITY-DELTAS D5.)
6. **SMART/health, repair apply/undo, thumbnails, native folder picker, BitLocker,
   licensing gate** — all typed errors or honest nulls on the real connector
   (commands.rs:177-189, 306-362, 443-451); no engine code exists behind them.
   LICENSING-ARCHITECTURE.md is mock-era product intent only.
7. **MBR extended/EBR chains skipped** (partitions.rs:89-93); GPT is primary+basic-data
   only, no backup-GPT/MBR recovery; other filesystems entirely absent.
8. **Carving is a 4-signature placeholder** (classify::sniff: png/jpeg/pdf/zip,
   classify/mod.rs:465-479); the T17 signature registry (raw_signs.json 139 entries),
   the 8 grammar validators, and the dual magic registries are deferred with precise
   scope (ROADMAP.md:128-132; PORT-MATRIX §3).
9. **No dedicated recycle-bin flow** — the recycle family is REACHABLE in results via
   the D19 exemption, but there is no recycle result group, no $I-record parsing, no
   original-path restoration for recycled files (the 544-byte $I twin is listed as a
   plain resident file); the reference's recycle list partitioner + UI flow are corpus-
   documented but the collection mechanics are not (ROADMAP.md:137-151; PARITY-DELTAS
   D19 closing paragraph).
10. **T14 result groups ("Reconstructed" + "File Path Lost" grouping) not ported** —
    the lost-root LABEL is ported (File Path Lost, scan/mod.rs:571-575) but the reference's
    result-group model (type 7 "Reconstructed", type 0x18 "File Path Lost",
    "Unimportant Files" — REF-NTFS §8) has no engine-side counterpart; needs deep scan +
    the USN chain first (ROADMAP.md:113-119).
11. **Overlap guard is canonical-path equality only** (recover/mod.rs:22-35);
    recovery into a subdirectory of the source, or onto the same volume via a different
    path, is not volume-level guarded (Windows-platform-gated roadmap item).
12. **Buffered, synchronous single-read device I/O** — no overlapped reader, no
    FILE_FLAG_NO_BUFFERING sweep, no measured throughput claims (ROADMAP item 4;
    raw.rs:30-38); chunked MFT reads (the reference's ≤0x8000-unit batches) are a
    measured-performance candidate, not ported (PARITY-DELTAS D3). MFT walk reads records
    one at a time with no readahead.
13. **Bench gates**: baseline.json remains bootstrap-null (tests/bench/baseline.json:1-9)
    — the bench-regression gate has run green on four consecutive commits (worklog.md:313)
    but the first green bench-full (46586651874's conclusion) is still the recorded next
    input for baseline population; docs/BENCHMARKS.md and COMPARISON.md remain
    placeholders; the fc80187 device-e2e run was in flight at session close
    (worklog.md:366-367).
14. **Windows 7 not supported** by the pinned toolchain (ROADMAP.md:98-102); bundling
    (MSIX/NSIS) beyond tauri.conf.json's NSIS target is not rebuilt.
15. **T11 middle-band probes UNRESOLVED** — the DRWUI deep-pass device/fs probes behind
    the recovery-chance middle bands are not corpus-documented; the product's
    bitmap-verified band assignment stands in (PARITY-DELTAS D7). Preview-time up-only
    re-grade + same-type-parent propagation likewise not ported (ROADMAP.md:133-136).

---

## Delta since fc80187 (refreshed at 2c55ae4, 2026-12-02)

Refresh agent P, second pass, same day. Range = fc80187..2c55ae4 (33 commits on
main; git log fc80187..2c55ae4). Four interleaved lines landed inside that range
and are now in the tree: (1) the SMART/health line completed (215a589 → 2c55ae4:
engine providers, IPC, UI rewire, evidence workflow, release pipeline); (2) the
dedicated recycle-flow port (f0ac815); (3) the T17 signature reconciliation pair
(e78b036 code-pinned match semantics, ee3bd46 u16-table + validator
reconciliation); (4) the port-surface-extension session (25d4ce5 → 235a979:
PORT-MATRIX §8 rows 8.5 LZNT1 decompression, 8.6 EBR chain + GPT hardening,
8.7 volume validation + the dryRunRepair upgrade). Method: every changed file was
re-read in the tree at 2c55ae4; test counts are static `#[test]` greps — no cargo
was run (refresh instruction). This section APPENDS to the fc80187 body above;
the body text of §1-§9 is untouched and §D.7 below flags exactly which of its
claims these ports supersede.

### D.1 The SMART/health line — completed (closes §9.6's "no engine code")

- Engine: `crates/diskwizard-core/src/smart/` — six files, 2,367 lines: mod.rs
  (382), ata.rs (371), nvme_log.rs (267), query.rs (660), win.rs (384,
  cfg(windows)), wmi.rs (303, cfg(windows)); the five submodules declared at
  smart/mod.rs:20-30, `pub mod smart` at crates/diskwizard-core/src/lib.rs:16.
  - mod.rs — the unified model: `SmartData` (smart/mod.rs:165-205) — every field
    `Option<T>`, summary `source` (:203) + field-granular `provenance:
    BTreeMap<String, SmartSource>` (:207); `SmartSource {IoctlNvme, IoctlAta,
    Wmi, Composite}` (:69-75); `HealthStatus` with deliberately NO numeric
    health score (:57); `SmartData::unsupported` is the honest all-None shape
    (:219).
  - nvme_log.rs — `parse_nvme_health_log` (smart/nvme_log.rs:85) +
    `decode_critical_warning` (:154).
  - ata.rs — `parse_ata_smart_table` (smart/ata.rs:46), `derived_media_errors`
    (:102 — reallocated 5 + pending 197 + offline 198), and
    `sendcmd_in_params_smart_read_data` (:157 — the SENDCMDINPARAMS builder whose
    register-offset bug the Windows runner caught, 7b2ec7b).
  - query.rs — pure hybrid dispatch/merge: `assemble` (smart/query.rs:119) does
    the per-field merge with per-field provenance marks; `dispatch_all` (:314)
    enumerates every physical drive (direct probe + WMI join on device number) —
    every drive appears in the output.
  - win.rs (cfg(windows)) — the Win32 providers: `query_bus_type` (:137),
    `query_device_number` (:201), `query_device_descriptor` (:226),
    `query_nvme_health_log` (:275), `query_ata_smart_table` (:355).
  - wmi.rs (cfg(windows)) — `WMIConnection::with_namespace_path` (smart/wmi.rs:24);
    MSFT_PhysicalDisk DTO (:31), MSFT_Disk identity DTO (:52-54), the
    MSFT_PhysicalDiskToStorageReliabilityCounter association (:67) and the
    reliability-counter DTO (:79).
- Deps: core's cfg(windows) block gains `Win32_Storage_Nvme` +
  `Win32_Storage_IscsiDisc` features and `wmi = "0.18.4"`
  (crates/diskwizard-core/Cargo.toml:28-29, 36); serde_json dev-dep for the DTO
  wire-shape tests (Cargo.toml:41).
- IPC: crates/diskwizard-ipc/src/health.rs (173 lines) — `list_health_devices`
  (health.rs:122), `get_smart_data` (health.rs:149), `HealthDeviceDto` (device +
  smart, health.rs:170-173); `SmartDataDto` is a re-export alias of the core
  model (crates/diskwizard-ipc/src/dto.rs:342).
- Tauri shell: `get_smart_data` (src-tauri/src/commands.rs:310-317) and
  `list_health_devices` (:321-327) are thin passes to diskwizard-ipc; the legacy
  `get_health` is now an ADAPTER over the real subsystem — the same SmartData
  mapped into the original DiskHealth shape (:330-362). All three registered at
  src-tauri/src/lib.rs:86-88. The shell still talks only to diskwizard-ipc (the
  T18-5 rule restore, 7b27b65: imports at commands.rs:13-17); the range's last
  commit 2c55ae4 fixed the `HealthDeviceDto` import (crate-root re-export, not
  `dto::*` — commands.rs:14-17).
- UI rewired to real data: ui/src/features/health/health-page.tsx (682 lines) —
  "every value comes from the unified SmartData model via IPC" (health-page.tsx:43),
  "Real status badge — no fabricated percentage gauge" (:237), telemetry tiles
  with per-tile provenance and nulls as "—" (:372), the NVMe health-log section
  (:497). Query layer `useHealthDevices` (ui/src/queries/health.ts:21-33).
  Contract: `SmartProvenance` (ui/src/connector/contract.ts:548), `SmartData`
  (:602-629), `HealthDevice` (:631), `listHealthDevices`/`getSmartData` ops
  (:640-641). The tauri adapter invokes the real commands
  (ui/src/connector/tauri/tauri-connector.ts:318-322); the mock mirrors the same
  shapes (ui/src/connector/mock/mock-connector.ts:1437-1445).
- Evidence + release CI: .github/workflows/smart-e2e.yml (53 lines) — real-runner
  SMART validation cross-checked against Get-PhysicalDisk /
  Get-StorageReliabilityCounter and smartctl (smart-e2e.yml:9-24);
  .github/workflows/release.yml (73 lines) — the dev-release pipeline (real-connector
  UI build, NSIS installer, self-signed DEV cert, SHA-256, mandated release notes;
  release.yml:1-25). worklog/SMART-MATRIX.md (32 lines) — the OS × transport
  availability matrix. worklog/VALIDATION/SMART/README.md (11 lines, STATUS
  PENDING first run, :9-11) + T16-TEST-MACHINE-RUNBOOK.md (21 lines).
- Windows CI fixes in range: MSVC misaligned-deref aborts fixed in raw.rs —
  `read_unaligned` on DISK_GEOMETRY_EX (crates/diskwizard-core/src/device/raw.rs:257-260)
  and on STORAGE_ACCESS_ALIGNMENT_DESCRIPTOR (:291-298), `ptr::addr_of!` for
  STORAGE_PROPERTY_QUERY (:279-283); the platform-truthful honesty test (real
  disks may be Healthy, dd976fc) at bridge.rs:681+.
- Tests: `smart_wire_shapes_match_the_ts_contract_exactly`
  (crates/diskwizard-ipc/tests/bridge.rs:585) and
  `list_health_devices_is_honest_per_platform_and_reports_unknown_devices`
  (:681); UI "renders the real-data Disk Health page (unified SMART surface)"
  (ui/tests/reference-surfaces.test.tsx:76).

### D.2 The recycle flow ported (f0ac815 — closes §9.9)

- crates/diskwizard-core/src/scan/recycle.rs (431 lines): `RecycleInfo` (:51);
  `parse_i` (:80 — version ∈ {1,2} u32 gate, the drive gate, name after the last
  backslash, NUL terminator); `is_twin_pair` (:131 — the 2nd-char I↔R swap,
  case-insensitive from byte 2); `is_recycle_descendant` (:157);
  `apply_recycle_flow` (:240 — the partitioner: $R/$I pools, first-match-wins
  CONSUMING pairing, restored name set on the $R twin, consumed $I removed from
  results) + `RecycleStats` (:217). 8 tests in-module.
- The bridge tree-build consumes it: the scan pipeline calls
  `diskwizard_core::scan::recycle::apply_recycle_flow(&ntfs, entries)`
  (crates/diskwizard-ipc/src/state.rs:916-921), then recycled nodes are filtered
  into the listing with an extra "recycled" property (state.rs:930-946).
- The testkit $I twin is a REAL $I stream (version-2 DWORD, the 20-byte unread
  span, 0x18 size, 0x18 FILETIME, the wide path) inside
  `build_with_recycle_bin` (crates/diskwizard-testkit/src/lib.rs:767-782, builder
  at :406).
- Proof: `recycle_bin_subtree_stays_in_results`
  (crates/diskwizard-core/tests/seeded_image.rs:669) +
  `recycle_flow_restores_original_names_and_consumes_the_i_twin` (:738) — the
  device-e2e 'not-found-in-recycle' failure (run 46594623153) was the motivator.
- Ledger: PARITY-DELTAS D26 (docs/PARITY-DELTAS.md:499); ROADMAP's recycle entry
  now records DONE-at-engine-core with the result-group presentation contract
  still deferred.

### D.3 The signatures line — registry landed + code-pinned (e78b036, ee3bd46; closes the registry half of §9.8)

- `crates/diskwizard-core/src/signatures/` — five files, 3,765 lines: mod.rs
  (200), raw_signs.rs (505), raw_signs_data.rs (981), magic.rs (1020),
  validate.rs (1059); `pub mod signatures` at lib.rs:15.
- raw_signs_data.rs — 139 entries / 199 header signs / 62 tail signs / 46 entries
  with tails, generated from the corpus's raw_signs.json (md5 bd6aef64…c29) by
  scripts/gen_raw_signs.py (raw_signs_data.rs:1-6).
- raw_signs.rs — `parse_sign` (:141) and `identify` (:200) carry the e78b036
  code-pinned match semantics (KiB min/max gates, the (50−O) tail offset,
  tail-required entries, sign-length ranking, u32-first dispatch).
- magic.rs — the u32 4CC magic-key table (:28+) and `dispatch_u16` (:807); the
  consult order is u32 → u16 → analyser list — the dual-registry "u16 first" doc
  is an ERRATUM (signatures/mod.rs:6-14).
- validate.rs — nine `pub fn validate_*` grammar validators (zip :166, pst :342,
  rar4 :388, ebml :427, mkv :472, heic :522, pdf :552, jpeg :596, wpg :650); the
  module doc records the reference's "8 structural checks" surface
  (signatures/mod.rs:15-16). The composed `identify` is at mod.rs:88.
- `classify::sniff` is re-based on the u32 registry dispatch — PNG 0x474e5089,
  the four JPEG keys, PDF, ZIP resolved through `magic::dispatch_u32`
  (crates/diskwizard-core/src/classify/mod.rs:473-485; PARITY-DELTAS D22 at
  docs/PARITY-DELTAS.md:335).
- Reconciliation entries D24 (:406) and D25 (:442). Still deferred: the carving
  PIPELINE (raw-sector walking, fragmentation) — ROADMAP's carving bullet now
  reads "the signature layer now exists … the carving PIPELINE itself deferred".

### D.4 The port-surface-extension session's engine ports (25d4ce5 → 235a979; PORT-MATRIX §8 rows 8.5-8.7)

- **8.5 LZNT1 decompression (371f2b2)** — supersedes §9.5's "compressed $DATA is
  copied raw" (and D5's "reference-equal" note: the corpus's .mo line DOES
  document decompression, REF-NTFSLIB §1):
  - crates/diskwizard-core/src/ntfs/lznt1.rs (536 lines): `decompress_chunk`
    (:51), `decompress_stream` (:167), plus the fixture encoder mirror
    `encode_chunk_for_fixtures` (:234) / `encode_stream_for_fixtures` (:320).
    12 tests in-module; module declared at ntfs/mod.rs:11.
  - Plumbing: `NonResident.compression_unit` (ntfs/attribute.rs:46, decoded from
    the header's +0x22 at attribute.rs:164); `FileNode.compressed` +
    `FileNode.compression_unit` (scan/mod.rs:51-54, captured at :364-366/:413-415,
    carried into the node at :479-481); the recovery read-through
    `read_compressed` (recover/mod.rs:159) dispatched from `read_data` (:122),
    calling `lznt1::decompress_stream` (:199).
  - Fixtures: testkit `SeedFile::compressed` (testkit lib.rs:74-81), the
    compressible 64-byte-cycle content generator (:84-93),
    `attr_nonres_data_compressed` (:306), the LZNT1 stream built by the CORE
    encoder (lib.rs:468-471); integration specs `compressed.txt` (20000 B —
    spans 3 compression units) + `deleted_compressed.docx`
    (tests/seeded_image.rs:26-34), exercised by the round-trip tests
    (seeded_image.rs:361).
  - Ledger: PARITY-DELTAS D27 (docs/PARITY-DELTAS.md:505);
    worklog/VALIDATION/lznt1/README.md (56 lines).
- **8.6 EBR chain walk + GPT hardening (8657e52)** — supersedes §9.7's "MBR
  extended/EBR chains skipped / no backup-GPT" and §2.15's claims:
  - partitions.rs (953 lines): the EBR chain walk lives in `parse_mbr`
    (:160-246) — the single-used-extended-entry rule (:167-174), first hop
    absolute then EBR-relative against the chain base (:188-189, :236-238), the
    0x31 cap (EBR_CHAIN_CAP :44, enforced :195-198), the ≥2-entry invalid-EBR
    stop (:211-220), the self-loop guard (:240-244). `parse_partitions`
    (:75-104): a readable LBA 0 with a bad MBR signature yields an EMPTY table,
    not an error (:88-91); the hybrid-MBR not-GPT rule (:111).
  - GPT hardening: `parse_gpt` (:266) + `validate_gpt_header` (:338) — CRC32 poly
    0xEDB88320 over the header (field zeroed, :392-397) and the entry table
    (:284), entry size == 0x80 (:39), the 128-entry clamp (:37), the backup GPT
    at the last LBA (:264, :361-371); `crc32` at :410. 16 tests in-module (3 at
    fc80187).
  - Ledger: PARITY-DELTAS D28 (docs/PARITY-DELTAS.md:542);
    worklog/VALIDATION/partitions-ext/README.md (67 lines). The GUID→name table
    + LDM detection stay deferred (no consumer surface).
- **8.7 Volume validation + the dryRunRepair upgrade (235a979)**:
  - crates/diskwizard-core/src/ntfs/volume_check.rs (609 lines):
    `StrictDbrError` (:44) + `strict_dbr_validate` (:82);
    `loose_ntfs_recognize` (:124); `VolumeCheckCode` with the reference's numeric
    codes (:147); `is_valid_root_dir` (:202); `MftAssessment` (:234) +
    `check_mft_assessment` (:250); `total_sectors_from_bitmap` (:332); the 6-step
    `check_volume` (:380). 9 tests in-module; module declared at ntfs/mod.rs:16.
  - The IPC `dry_run_repair` is now reference-derived
    (crates/diskwizard-ipc/src/state.rs:1136-1143): the strict-DBR validator
    finding, the loose-recognizer gate, the 6-step check, the CheckMFT
    re-derivation, and the backup-DBR probe at the $Bitmap-re-derived last
    sector; the WRITE path (apply/undo = FixFromDBR/UpdateDBR/Undo) stays
    deferred (state.rs:1140-1142 doc). Command at commands.rs:397-401,
    registered src-tauri/src/lib.rs:89, contract op `dryRunRepair`
    (ui/src/connector/contract.ts:680); bridge test
    `repair_dry_run_is_reference_derived_on_healthy_and_damaged_volumes`
    (crates/diskwizard-ipc/tests/bridge.rs:736).
  - Ledger: PARITY-DELTAS D29 (docs/PARITY-DELTAS.md:584);
    worklog/VALIDATION/volume-check/README.md (54 lines).
- Testkit (shared by 8.5/8.7): `SeedFile::compressed` + the compressible content
  generator (testkit lib.rs:74-93); the backup boot sector written at the
  volume's LAST sector (lib.rs:525-530) — FixFromDBR's backup source at
  GetTotalSectors()−1.

### D.5 Worklog extraction sheets + gate documents (added in range)

- This session's six sheets (25d4ce5): worklog/SMART-REMAINING.md (248 lines),
  REF-RECYCLE.md (399), REF-NTFSLIB.md (558), REF-VOLUME-CHECK.md (367),
  REF-DEEP-SCAN.md (531), REF-PARTITION-EXT.md (409) — plus PORT-MATRIX.md §8,
  the port-surface extension gate (PORT-MATRIX.md:275-311: rows 8.1-8.9 with
  evidence sheets, integration points, priorities, and the UNRESOLVED ledger
  additions: $I +0x08/+0x10, $LogFile backfill, $EFS, $Max, XPRESS/LZX).
- Sibling-session sheets: worklog/PORT-MATRIX-2.md (55 lines — the second queue
  gate: USN journal, $ATTRIBUTE_LIST, FILE0, hex-datarun, RawConfig, FAT, exFAT),
  REF-USN-JOURNAL.md (322), REF-NTFS-MISC.md (228), REF-FAT.md (545),
  REF-EXFAT.md (498); plus RECYCLE-SEMANTICS.md / DEEPSCAN-SEMANTICS.md (b36cd25)
  and SMART-PLAN.md (the realized plan).
- VALIDATION additions in range: SMART/ (README 11 + T16-TEST-MACHINE-RUNBOOK 21
  lines), lznt1/ (56), partitions-ext/ (67), volume-check/ (54), signatures/
  (136).
- docs/: ROADMAP.md (186 lines) gained the deep-scan scope correction (no
  whole-volume FILE-stride scan exists in the vendor corpus — the RSTR-anchored
  MFT locator, orphan-record sweep, and $MFTMirr cross-ref are the documented
  surfaces) and the recycle DONE entry; PARITY-DELTAS.md now runs D1-D29 (622
  lines); WINDOWS-API.md gained the SMART IOCTL rows (91 lines).
- worklog.md: Task-18 / 18-close-out / 20 / 21 entries at worklog.md:474-533 —
  Task 21 (:517) is the session-OPEN entry; no close-out entry exists yet (the
  ports' record lives in the PORT-MATRIX §8 DONE marks and the commit messages).

### D.6 Test inventory (static `#[test]` counts — no cargo run, per instruction)

- 191 markers across the pure-Rust crates at 2c55ae4, up from 85 at fc80187
  (+106). New-module counts: smart 29 (mod.rs 6, nvme_log.rs 4, ata.rs 10,
  query.rs 9); signatures 30 (raw_signs.rs 7, magic.rs 6, validate.rs 14,
  mod.rs 3); scan/recycle.rs 8; ntfs/lznt1.rs 12; ntfs/volume_check.rs 9;
  partitions.rs 16 (was 3).
- Added tests in existing files: tests/seeded_image.rs 17 (was 16 — the recycle
  round-trip), bridge.rs 12 (was 9 — smart wire shapes, honest per-platform
  listing, repair dry-run); classify/mod.rs stays at 7 (the sniff test re-based
  on the registry, not added).
- UI: reference-surfaces.test.tsx now renders the real-data Disk Health page
  (ui/tests/reference-surfaces.test.tsx:76) among the pinned reference surfaces.

### D.7 §9 gap-list status after the delta (which body claims are superseded)

- CLOSED by the range: §9.6 (SMART/health — engine + IPC + UI + evidence now
  real; repair dry-run real too — apply/undo still deferred); §9.9 (recycle-flow
  core ported; result-group presentation deferred); §9.7 (EBR chains walked, GPT
  CRC/backup validated; GUID→name + LDM deferred); §9.8's registry half
  (raw_signs + dual magic + validators landed; the carving pipeline itself
  stays deferred); §9.5's LZNT1 half (compressed $DATA now decoded; encrypted
  $DATA still copied raw).
- STILL OPEN (unchanged or re-scoped): §9.1 deep scan — evidence now
  double-pinned (REF-DEEP-SCAN.md + DEEPSCAN-SEMANTICS.md) but the port stays
  deferred (PORT-MATRIX §8 row 8.8, re-scoped P3); §9.2 per-file $ATTRIBUTE_LIST
  following and the USN-journal chain — claimed by the sibling queue
  (PORT-MATRIX-2.md rows 8.2/8.1); §9.3 results-storage workstreams; §9.4
  bytes_scanned synthetic; §9.10 T14 result groups (needs deep scan + USN first);
  §9.11 overlap guard; §9.12 buffered I/O; §9.13 bench baseline still
  bootstrap-null AND SMART evidence still PENDING the first smart-e2e run
  (worklog/VALIDATION/SMART/README.md:9-11 — no release tag exists yet either);
  §9.15 T11 middle-band probes. §9.14 Windows 7: the SMART-MATRIX records the
  truthful per-cell "unsupported by toolchain/namespace" posture
  (worklog/SMART-MATRIX.md:24-27).

