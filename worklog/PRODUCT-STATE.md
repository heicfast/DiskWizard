# PRODUCT-STATE — DiskWizard current product state (Phase-0, Task-13 port session)

Extraction agent A, 2026-12-01. Tree read at HEAD b4f03b1 ("worklog: Task-13 session open",
product baseline 30c0943, corpus baseline be0cfe9 — worklog.md:259-270). Every claim is
`path:line` against the current tree; nothing is copied from older worklog sheets (they are
superseded — this sheet re-verified everything). Purpose: the exact inventory a clean-room
port session needs to decide where reference algorithms plug in.

---

## 1. Workspace layout

Root `Cargo.toml` (workspace, resolver 2):

| Member | Purpose |
| --- | --- |
| `crates/diskwizard-core` | Pure-Rust NTFS recovery engine — no Tauri, no FFI parsers (crates/diskwizard-core/Cargo.toml:1-4) |
| `crates/diskwizard-ipc` | Connector-contract bridge: DTOs, scan/recovery job machinery, result queries, sessions; Tauri-free, tested on Linux (crates/diskwizard-ipc/Cargo.toml:1-5) |
| `crates/diskwizard-testkit` | Deterministic seeded NTFS image builder + ground-truth manifest + dw-e2e runner (test-only, never shipped) (crates/diskwizard-testkit/Cargo.toml:1-5) |
| `src-tauri` | Tauri 2 shell (`diskwizard-app`), thin typed commands over diskwizard-ipc only — diskwizard-core is deliberately NOT a direct dep (src-tauri/Cargo.toml:16-24) |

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
  WINDOWS-API.md (Win32 surface inventory), BENCHMARKS.md (placeholder), LICENSING-ARCHITECTURE.md
  (mock-era licensing posture, product-intent only).
- `worklog/` — prior session sheets (superseded by this file where they overlap).

Engine modules exported by core: `classify, device, error, ntfs, partitions, recover, scan`
(crates/diskwizard-core/src/lib.rs:8-16). NTFS submodules: `attribute, bitmap, boot, filename,
mft, record, runlist` (crates/diskwizard-core/src/ntfs/mod.rs:7-14).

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

### 2.2 src/ntfs/record.rs — MFT record header + USA fixup

- Constants: `RECORD_MAGIC = "FILE"` (record.rs:13), `FLAG_IN_USE = 0x0001` (record.rs:14),
  `FLAG_DIRECTORY = 0x0002` (record.rs:15).
- `parse_header(buf) -> RecordHeader { usa_offset, usa_count, sequence, attributes_offset,
  in_use, is_directory, used_size, allocated_size, base_record, next_attr_id }`
  (record.rs:18-29, parse at 31-74). Validations: len>=48, magic, usa_offset>=48, usa_count>=1,
  attributes_offset within record, used_size<=allocated_size, allocated within record.
- **USA fixup semantics (quote for port diffing)** — `apply_fixup(buf, sector_size)`
  (record.rs:79-103): USA[0] is the USN; the last u16 of every sector must equal the USN —
  `if read_u16(buf, tail)? != usn { return Err(Error::TornRecord); }` (record.rs:94-97) —
  a mismatched USN rejects the record as torn, never swallows it (the module doc explicitly
  names ntfs-recover's swallowed-FixupMismatch bug as the thing NOT to reproduce,
  record.rs:3-8). usa_count must equal sectors+1 (record.rs:88-91). Original tail values are
  restored from USA[1+i] (record.rs:98-100). Record size must be a sector multiple (record.rs:85-87).

### 2.3 src/ntfs/attribute.rs — attribute headers

- Type constants: `ATTR_STANDARD_INFORMATION=0x10, ATTR_FILE_NAME=0x30, ATTR_DATA=0x80,
  ATTR_BITMAP=0xB0` (attribute.rs:8-11); flags `COMPRESSED=0x0001, ENCRYPTED=0x4000,
  SPARSE=0x8000` (attribute.rs:13-15); `MAX_ATTRIBUTES = 1024` (attribute.rs:17).
- `pub fn iterate(buf, start, end) -> Result<Vec<Attribute>>` (attribute.rs:76-170): walks
  from the record's attributes offset to used_size, stops at 0xFFFFFFFF end marker
  (attribute.rs:87-89), enforces minimum attribute length 0x18 (attribute.rs:93-96), decodes
  non-resident header (>=0x40: start_vcn@+16, last_vcn@+24, runlist offset@+32,
  allocated@+40, real@+48, initialized@+56 — attribute.rs:127-157). Produces
  `Attribute { attr_type, id, name: Option<String>, data: AttrData::{Resident,NonResident} }`.
  `NonResident` carries `compressed/encrypted/sparse` bools from the flags (attribute.rs:153-155).
- Does NOT interpret $ATTRIBUTE_LIST content (that is mft.rs; following is deferred — see §9).

### 2.4 src/ntfs/runlist.rs — runlist decode

- `pub const MAX_RUNS: usize = 16_384` (runlist.rs:24). `DataRun { vcn, lcn: Option<u64>
  (None = sparse), clusters }` (runlist.rs:25-31).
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

### 2.5 src/ntfs/mft.rs — $MFT bootstrap + record addressing + $ATTRIBUTE_LIST entries

- `AttrListEntry { attr_type, vcn, base_reference, attr_id }` and
  `parse_attr_list(content) -> Vec<AttrListEntry>` (mft.rs:24-66): 0x1A-byte entries, bounded
  at 4096 entries (mft.rs:58-62). **Parse only — following/merging is NOT implemented**
  (mft.rs:10-13 and scan/mod.rs:189-192).
- `MftReader { runs, record_size, cluster_size, total_records, mirr_lcn, mirr_records }`
  (mft.rs:68-75).
- `from_boot(dev, boot)` (mft.rs:101-130): reads record 0 at `mft_lcn * cluster_size`;
  if torn/unparsable, retries the same record from `mftmirr_lcn` (mft.rs:109-117). Extracts
  the unnamed non-resident $DATA runlist of $MFT itself; `total_records = real_size /
  record_size` (mft.rs:118). Resident $MFT $DATA rejected outright (mft.rs:92-94).
- `read_record(dev, n, buf)` (mft.rs:133-165): extent-addressed; a record straddling two
  $MFT extents is REFUSED, not stitched (mft.rs:153-157); sparse $MFT run rejected (mft.rs:160).
- `read_record_with_mirr` (mft.rs:168-181): $MFTMirr fallback only for records 0..4
  (`mirr_records = 4`, mft.rs:128).

### 2.6 src/ntfs/filename.rs — $FILE_NAME

- Namespaces: `POSIX=0, WIN32=1, DOS=2, WIN32_AND_DOS=3` (filename.rs:10-13).
- `parse(content) -> FileName { parent_reference, times: FileTimes{created,modified,
  mft_modified,accessed}, allocated_size, real_size, flags, name, namespace }`
  (filename.rs:23-72); layout: parent@0, 4×timestamps@8/0x10/0x18/0x20, allocated@0x28,
  real@0x30, flags@0x38, name-length@0x40, namespace@0x41, UTF-16LE name@0x42.
- **Display-name choice (decision constant)** — `namespace_rank`: Win32=0, POSIX=1,
  Win32+DOS=2, DOS=3, unknown=4 (filename.rs:77-85); `choose` = min by
  `(namespace_rank, name.is_empty())` (filename.rs:87-91). The module doc notes mft-rescue
  uses a different ordering — this engine documents its own choice (filename.rs:74-76).
- `ntfs_to_unix_millis`: 100ns since 1601-01-01; `t/10_000 - 116_444_736_000`
  (ntfs/mod.rs:34-43).

### 2.7 src/ntfs/bitmap.rs — $Bitmap

- `MAX_BITMAP_BYTES = 256 MiB` (bitmap.rs:8). `ClusterBitmap::load(volume)` (bitmap.rs:15-68):
  reads record 6 (with $MFTMirr fallback), fixup, finds the unnamed non-resident **0xB0**
  attribute, reads its runs, sizes the bit vector from
  `total_sectors / sectors_per_cluster`, sparse bitmap runs leave bits zero (free)
  (bitmap.rs:56).
- `is_allocated(cluster) -> Option<bool>` (None = beyond bitmap) (bitmap.rs:76-82);
  `free_ratio(runs) -> Option<(free, total)>` — per-cluster walk, None if any extent is
  beyond the bitmap (bitmap.rs:85-102). Used only for deleted-file confidence today.

### 2.8 src/ntfs/mod.rs — volume facade

- `ROOT_RECORD = 5`, `BITMAP_RECORD = 6` (ntfs/mod.rs:25-26).
- `record_number(reference) = reference & 0x0000_FFFF_FFFF_FFFF` — low 48 bits record,
  high 16 sequence (ntfs/mod.rs:28-32).
- `NtfsVolume::open(device)` (ntfs/mod.rs:80-86): read sector 0 → BootSector::parse →
  MftReader::from_boot. `read_record` delegates to MftReader (ntfs/mod.rs:92-94).

### 2.9 src/scan/mod.rs — quick scan, node emission, confidence, tree build

- `PROGRESS_INTERVAL_RECORDS = 128` (scan/mod.rs:23).
- `FileNode { record, sequence, parent_record, name, is_directory, deleted, size,
  initialized, runs: Option<Vec<DataRun>>, resident: Option<(usize,u32)>, times,
  confidence: Confidence, category: String }` (scan/mod.rs:25-47). `initialized` is
  informational only — Windows zeroes it on deleted records (device-e2e run 46526525092
  evidence, scan/mod.rs:33-41).
- `Confidence::{High,Medium,Low}` (scan/mod.rs:49-54); `Stage::{Quick,Deep}` — only Quick
  is ever produced today (scan/mod.rs:56-60, quick_scan emits `Stage::Quick` at scan/mod.rs:172).
- `ScanControl { cancel: AtomicBool, pause: AtomicBool }` (scan/mod.rs:84-88).
- `quick_scan(volume, control, cb) -> ScanSummary` (scan/mod.rs:104-181): loads $Bitmap
  best-effort (`ClusterBitmap::load(volume).ok()` — scan/mod.rs:110); loops n in 0..total:
  pause spins in 25 ms sleeps while cancel doesn't win (scan/mod.rs:120-122); cancel sets
  `summary.cancelled` and breaks (scan/mod.rs:123-126); read failure → `corrupt+=1`
  (scan/mod.rs:127-134); **all-zero first 16 bytes → `unused`** (real volumes carry
  thousands of never-used slots — scan/mod.rs:135-141); fixup failure → `torn+=1`
  (scan/mod.rs:142-146); no-node outcome is corrupt if in_use, else unused (scan/mod.rs:147-163).
  Progress every 128 records + the final record (scan/mod.rs:170-177).
- `node_from_record` (scan/mod.rs:183-292): **`hdr.base_record != 0` → None (extension
  records dropped; $ATTRIBUTE_LIST following deferred, scan/mod.rs:189-192)**; collects all
  resident $FILE_NAMEs, $STANDARD_INFORMATION times (wins over $FILE_NAME times,
  scan/mod.rs:264-267), unnamed $DATA resident offset/len or non-resident runs+real_size+
  initialized_size+sparse flag; `filename::choose` picks the display name;
  **a non-directory with neither runs nor resident data is dropped** ("metadata records
  like $Bitmap keep their data in typed attributes (0xB0) — no $DATA, nothing to list or
  recover" — scan/mod.rs:257-262); category = classify::category(name).
- **Deleted-detection + confidence heuristic (quote for port diffing)** —
  `confidence_for(runs, resident, sparse, bitmap)` (scan/mod.rs:297-329):
  `if resident { High }` ; `if sparse { Low }` ; no runs → `Medium` ; no bitmap or
  beyond-bitmap → `Medium` ; else with (free,total): `free==total → High`,
  `free*2 >= total → Medium`, else `Low`. Deleted = `!hdr.in_use` (scan/mod.rs:281).
- `build_paths(nodes) -> (Vec<PathEntry>, TreeStats { orphans, cycles, resolved })`
  (scan/mod.rs:333-387): memoized parent-chain resolution; `MAX_DEPTH = 128`
  (scan/mod.rs:350); root record resolves to "" and is not emitted (scan/mod.rs:374);
  orphans (missing parent) → `Lost Files/<name>` (scan/mod.rs:379-383); cycles count into
  `stats.cycles` and ALSO surface as `Lost Files/<name>` — the module doc's
  "cycles break to `Lost Files/Cycle`" (scan/mod.rs:346-348) does NOT match the code
  (both orphan shapes land in `Lost Files/<name>`; port session should diff this).
  Output sorted by path (scan/mod.rs:385).

### 2.10 src/recover/mod.rs — extent reader + writer

- `RecoveryOutcome { path, bytes, sha256, verified }` (recover/mod.rs:15-21).
- `assert_no_overlap(dest, source)` — canonical-path equality only; volume-level check is
  a roadmap deferral (recover/mod.rs:23-35).
- `sanitize_name` — replaces `< > : " / \ | ? *`, control chars <0x20, 0x7F with `_`;
  empty → "_" (recover/mod.rs:38-54).
- `collision_free_path` — `name (2).ext`, `name (3).ext` … up to 10_000 then
  `Error::Limit` (recover/mod.rs:56-69).
- `read_data(volume, node, sink) -> (bytes, sha256)` (recover/mod.rs:72-142):
  **extraction budget = `node.size` (real_size), NOT initialized_size** — module doc quotes
  device-e2e run 46526525092 (every deleted file recovered as 0 bytes when budget was
  initialized_size; the references budget real_size only — recover/mod.rs:79-86). Resident:
  re-reads the record, fixup, extracts resident $DATA. Non-resident: walks runs, reads
  `want = min(run.clusters*cs, remaining)` per run, sparse runs write zeros
  (recover/mod.rs:131-137). SHA-256 computed over the streamed bytes.
  (Note: compressed files are flagged at scan time but NOT decompressed — raw extents are
  copied as-is; see §9.)
- `recover_file(volume, node, dest_dir, source)` (recover/mod.rs:146-188): refuses
  directories; temp file `.dwtmp-5-<record>` → atomic rename (recover/mod.rs:159-166) →
  re-reads the written file, verifies SHA-256 + byte count (`verified`)
  (recover/mod.rs:167-181).

### 2.11 src/classify/mod.rs

- `category(name) -> &'static str` — extension table: images/video/audio/documents/
  archives/applications/no-extension/other (classify/mod.rs:5-23). Explicitly
  "categorization, NOT carving — no recovery decisions derive from it" (classify/mod.rs:1-3).
- `sniff(head) -> Option<&'static str>` — magic bytes for png/jpeg/pdf/zip only, None
  otherwise ("never a guess") (classify/mod.rs:27-41). This is the placeholder signature
  registry; full carving is deferred (docs/ROADMAP.md:84-86).

### 2.12 src/device/ — device abstraction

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

### 2.13 src/device/raw.rs — Windows raw layer (cfg(windows))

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

### 2.14 src/partitions.rs — MBR + GPT

- `MBR_SIGNATURE = 0xAA55` (partitions.rs:15), `MBR_NTFS_OR_IFS = 0x07` (partitions.rs:18),
  `MBR_GPT_PROTECTIVE = 0xEE` (partitions.rs:20), `GPT_BASIC_DATA` GUID string
  (partitions.rs:23). GPT bounds: ≤1024 entries, entry size 92..=1024 (partitions.rs:26-28).
- `parse_partitions(device)` (partitions.rs:55-71): sector 0 must carry 0x55AA; protective
  MBR → GPT path, else 4 primary MBR entries (partitions.rs:73-106). **Extended/EBR chains
  (types 0x05/0x0F) are SKIPPED — recorded v1 scope** (partitions.rs:89-93, module doc 1-9).
- `parse_gpt` (partitions.rs:108-158): header at LBA1 "EFI PART", entries LBA@72,
  count@80, entry size@84; mixed-endian GUID formatting via `guid_le` (partitions.rs:187-204).
- `probe_ntfs(device, offset)` — authoritative NTFS detection: OEM "NTFS    " + 0x55AA at
  the partition start (partitions.rs:163-183); MBR 0x07 alone is NOT authoritative
  (also IFS/exFAT — partitions.rs:16-18, 160-162).

### 2.15 src/error.rs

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
   `NtfsVolume::open` (ntfs/mod.rs:80-86: sector-0 read → `BootSector::parse` →
   `MftReader::from_boot` with $MFTMirr bootstrap fallback, mft.rs:101-130). The open
   volume is kept on the job for preview + recovery (state.rs:837-841).
3. **Stages/weights** (state.rs:845-853): `volume-analysis` 0.04 → `quick-index` 0.80 (the
   MFT walk) → `tree-build` 0.16; `overall = 0.04 + 0.80 * fraction` (state.rs:876);
   `bytes_total` from boot (state.rs:846); `bytes_scanned = records_done * 1024`
   (record_size_hint, state.rs:818-819, 877 — a synthetic estimate, on the METRICS.md ban
   list; ipc-bench records it raw, ipc-bench.rs:161-162). ETA when elapsed>0.05s and
   fraction>0.02 (state.rs:879-882).
4. **MFT walk** — `quick_scan` (core, scan/mod.rs:104-181) with `ScanCallbacks{on_node,
   on_progress}` (scan/mod.rs:96-99). Core cadence: a progress event every 128 records
   (scan/mod.rs:23,170); the library streams EVERY node; there is no node-batching op in
   the contract (the CORE-SUPPORT-PLAN W2 `onScanNodes` op is NOT implemented — §9).
   IPC `on_node` (state.rs:856-872) appends node+DTO to parallel vectors, bumps
   files_found/data_found_bytes/current_path/throughput; `on_progress` (state.rs:873-885)
   updates stage/overall/bytes/ETA then `broadcast_progress()` to all live sinks
   (weak-refs pruned, send outside the lock — state.rs:734-747).
5. **Classification** happens inside `node_from_record` per record (scan/mod.rs:288),
   not as a separate pass.
6. **Tree build** — after the walk, `build_paths(nodes)` (core scan/mod.rs:349; called at
   state.rs:912-915) → record→path map attached to DTOs (state.rs:916-930).
7. **Session persistence** — `finish_scan` (state.rs:954-977) sets stage done/1.0, then
   **auto-saves the session** via `save_session` (state.rs:974-976; save writes a
   version-1 `.rsf` JSON document `{version, meta, params, nodes: Vec<FileNode>,
   paths: BTreeMap<u64,String>}` — state.rs:617-624, 450-484 — mixed serde casing is
   frozen format, state.rs:609-616).
8. **Pause/resume/cancel**: `pause_scan` sets `control.pause` (state.rs:391-401);
   `cancel_scan` sets cancel AND clears pause so a paused scan can stop (state.rs:414-427);
   core loop honors both (scan/mod.rs:120-126). Cancelled scans still auto-save partial
   results (state.rs:973-976; test seeded_image.rs:146-165).
9. **Failure path**: any engine error → `scan_failed` (state.rs:934-952) with the mapped
   machine code + full human message in `FailureInfo` (code/reason_key/message,
   dto.rs:100-108).
10. **Recovery flow** (separate): `start_recovery` (ipc/src/results.rs:554-628) resolves
    `RecoverySelection::{Nodes,All}` against the DTO index, validates the destination by
    writing a probe file (results.rs:630-639), then `run_recovery` (results.rs:641-802):
    per node → collision policy check against the real destination (skip/overwrite/rename,
    results.rs:699-719) → `recover_file` (core) → items streamed at REPORT_ITEM_CAP=500
    (results.rs:17); final status completed/completed-partial/cancelled (results.rs:772-782).

---

## 4. diskwizard-ipc

**Error model**: `IpcError { code, message, reason_key }` (ipc/src/lib.rs:28-55);
`From<diskwizard_core::Error>` maps every engine variant to a distinct machine code —
destination-overlap, engine-io, engine-cancelled, engine-parse (Parse+Runlist),
engine-torn-record, engine-device (Device+Windows), engine-limit, device-permission
(lib.rs:57-85). `not_available()` = code "not-implemented" (lib.rs:51-54).

**Ops the bridge serves (the connector's 36 ops — ui/src/connector/contract.ts:637-645;
the 36 dev-panel ops setScenario/getScenario/setSeed/reset at contract.ts:650-655 are
mock-only). 37 Tauri commands exist because onScanProgress/onRecoveryProgress are
subscribe/unsubscribe pairs (src-tauri/src/commands.rs:1-3):**

| Domain | Op / bridge function (ipc) |
| --- | --- |
| devices | `list_devices` AppState::list_devices (state.rs:286-338; refreshes physical set first, state.rs:347-351); `get_device_info` (state.rs:340-345); `refresh_devices` (state.rs:238-245 — keeps registered images, replaces physical set) |
| scan | `start_scan` (state.rs:355-381); `pause_scan`/`resume_scan`/`cancel_scan` (state.rs:391-427); `get_scan_state` (state.rs:429-432); `onScanProgress` = `subscribe_scan`/`unsubscribe_scan` (state.rs:434-446, primes new subscribers with a snapshot) |
| results | `get_result_tree` (results.rs:341-361 — modes "path"/"type"; any other mode → empty page, the "raw" deep-scan branch); `query_results` (results.rs:246-280); `get_node_detail` (results.rs:294-337); `count_results` (results.rs:282-292) |
| preview | `request_preview` (results.rs:472-532); `get_thumbnail` — honest null, no renderer (commands.rs:177-186) |
| sessions | `save_session`/`load_session`/`list_sessions`/`get_session_meta` (state.rs:450-486; 486-551; 553-574; 576-586) |
| recovery | `start_recovery` (results.rs:554-628); `cancel_recovery` (AtomicBool, commands.rs:254-259); `get_recovery_state` (commands.rs:261-268); `get_recovery_items` (results.rs:840-850); `onRecoveryProgress` = `subscribe_recovery_progress` (commands.rs:281-293); `get_recovery_report` (results.rs:852-858) |
| health | `get_health` — typed `health-unavailable` (SMART deferred; commands.rs:306-317); `dry_run_repair` — REAL boot + backup-DBR checks (state.rs:1102-1142); `apply_repair`/`undo_repairs` — typed `not-implemented` (engine is read-only on sources; commands.rs:327-361); `get_undo_log` — empty (commands.rs:347-350) |
| system | `get_driver_status` (no kernel driver, userspace raw access; commands.rs:371-381); `get_app_info` (commands.rs:383-392); `validate_destination` (real create+probe+free-space check; commands.rs:394-441); `pick_directory` — honest null (rfd/tauri conflict; commands.rs:443-451); `list_mount_points` (state.rs:1020-1077, GetLogicalDrives + GetDiskFreeSpaceExW, Windows-only); `open_path` (explorer; state.rs:1081-1097) |

**Results storage**: **in-RAM, not SQLite** — `ScanJobHandle` keeps parallel
`nodes: Vec<FileNode>` / `dtos: Vec<ResultNode>` / `paths` / `index` under mutexes
(state.rs:639-643); queries clone + filter + sort each time (results.rs:252-262). The
core-side SQLite SessionStore was removed as dead code; the shipped persistence is the
bridge's `.rsf` JSON (docs/ROADMAP.md:21-24). Sessions dir = Tauri app_data_dir/sessions
(src-tauri/src/lib.rs:49-57).

**Filter/sort model** — `ResultsFilter { node_id (dir:/cat: scopes), tree_mode, search
(name+path substring, case-insensitive), categories, date_from/to (day-granularity,
approximate millis — results.rs:111-119), size_min/max, extensions, origins,
hide_empty_files }` (dto.rs:153-167; matching at results.rs:126-202). Sort fields
name/modified/type/size/confidence (+id tiebreak; results.rs:214-242). Page: offset +
limit clamped 1..=10_000 (results.rs:266). Trees: path tree caps at 500 children
(results.rs:402-408); node ids `mft-<record>`, `dir:<path>`, `cat:<category>`
(results.rs:70, 409-412, 448). Confidence grade: size==0 → "poor"; High→good,
Medium→fair, Low→poor (results.rs:31-40) — contract names excellent/good/fair/poor/unknown
(dto.rs:124) but only good/fair/poor are produced.

**Preview**: bounded at `PREVIEW_MAX_BYTES = 256 KiB` (results.rs:16); text extension list
(results.rs:467-470) → Text payload, others → Hex; both truncated at 64 KiB
(results.rs:516-531); directories → `preview-unsupported` (results.rs:481-486).
**`ipc-bench`** (ipc/src/bin/ipc-bench.rs): drives the real AppState with a timed sink —
first-event latency, complete latency, cadence median/p95/max, session save/load/resume
correctness, cancellation responsiveness (report blocks at ipc-bench.rs:42-99).

---

## 5. src-tauri command surface

37 `#[tauri::command]`s registered in `generate_handler!` (src-tauri/src/lib.rs:59-97),
bodies in commands.rs:45-461. All delegate to diskwizard-ipc; `src-tauri` has no engine
logic and no direct diskwizard-core dependency (src-tauri/Cargo.toml:16-24).
`AppError` serializes `{kind:"ipc", code, message, reasonKey}` — reasonKey must survive for
i18n (src-tauri/src/lib.rs:21-44). High-frequency streams use `tauri::ipc::Channel<T>`
adapted into `ChannelScanSink`/`ChannelRecoverySink` (commands.rs:27-41); the TS side maps
`onScanProgress` to invoke('subscribe_scan_progress', {channel}) (ui/src/connector/tauri/
tauri-connector.ts:214-219). Elevation: `requireAdministrator` manifest
(src-tauri/windows-app-manifest.xml:23), asserted embedded in the built exe by e2e.yml.
Config: frameless window 1280×800, NSIS bundle (src-tauri/tauri.conf.json:10-33).

---

## 6. Tests, fixtures, runners

### Rust (54 tests counted statically with `#[test]`)

| File | # | What it asserts |
| --- | --- | --- |
| core src/ntfs/boot.rs tests (97-151) | 4 | boot parse round-trip, OEM reject, bogus record size reject, positive clusters-per-record path |
| core src/ntfs/record.rs tests (105-164) | 4 | fixup restores originals, torn record → Error::TornRecord, header fields/magic, bad USA count rejected |
| core src/ntfs/attribute.rs tests (172-257) | 3 | resident/non-resident decode, length-overrun rejected |
| core src/ntfs/runlist.rs tests (166-254) | 8 | single run, **multi-byte LE fields (the real-volume failure shape)**, negative delta rejection (2), sign-extension, sparse, physical_offset mapping, bad field sizes/terminator |
| core src/ntfs/filename.rs tests (93-138) | 3 | name/parent/namespace parse, Win32-over-DOS choose, truncated name rejected |
| core src/ntfs/mft.rs tests (184-211) | 1 | $ATTRIBUTE_LIST entry decode + bounds |
| core src/partitions.rs tests (219-341) | 3 | MBR entry + NTFS boot probe, GPT entry + probe, non-MBR rejected not guessed |
| core src/classify/mod.rs tests (43-56) | 1 | categories + magic sniff |
| core src/recover/mod.rs tests (190-197) | 1 | name sanitization |
| core src/device/mod.rs tests (309-464) | 6 | AlignedBuf, access-denied classification, fully_denied signature, image bounds, **clamped_read regression over scratch spans (the >1 MiB zero-fill bug class)**, bad geometry/error propagation |
| **core tests/seeded_image.rs (integration, 310 lines)** | 7 | live+deleted found w/ sizes/parent/confidence, monotonic progress, tree paths, torn skipped-not-swallowed, cancellation preserves partials, recovery roundtrip byte-identical vs manifest + collision "(2)", **deleted file with zeroed initialized_size recovers fully (real-Windows regression)**, deleted-with-intact-extents recovery |
| ipc src/lib.rs tests (163-183) | 1 | iso8601 known instants incl. negative time |
| **ipc tests/bridge.rs (integration, 505 lines)** | 8 | monotonic streamed progress + completion, honest pause/resume/cancel state machine, filter/sort/tree/detail, text/hex preview + bounds, session save/list/load roundtrip + corrupt-file rejection, **wire shapes pinned exactly (nodeIds/nodeIds casing)**, recover-all byte-identical vs manifest, skip/overwrite collision policies |
| testkit src/lib.rs classify_tests (506-547) | 4 | classify_recovered: identical / exactly-sized zero buffer (TrimmedZero) / wrong-size zeros / garbage |

Totals: core unit 34, core integration 7, ipc 1+8, testkit 4 = **54**. No tests in src-tauri
(shell is thin by design). `cargo test` on Linux runs the three default members; `cargo
test --workspace` (e2e.yml) adds the shell compile.

### Fixture generation (testkit)

- `build(files: &[SeedFile]) -> SeededImage` (testkit/src/lib.rs:254-470): writes REAL
  NTFS structures — boot sector, $MFT records 0-6 ($MFT/$MFTMirr/$LogFile/$Volume/$AttrDef/
  root/$Bitmap), 1024-byte records with USA fixup applied (lib.rs:208-235), little-endian
  runlists with sign-bit reservation (lib.rs:83-118 — the encoder was rewritten to LE after
  the endianness divergence, lib.rs:84-90), 8-cluster $Bitmap marked for live+metadata
  clusters, deleted files = in-use bit cleared + clusters freed (bit-level surgery; the
  FS's own bookkeeping is not replayed — documented limitation lib.rs:8-11). Deterministic
  content via xorshift64* per record number (lib.rs:65-81). Manifest carries name/size/
  sha256/deleted/resident (lib.rs:45-52).
- `seed.rs`: `wrap_mbr` (single 0x07 partition at LBA 1, seed.rs:30-44), the 11-file e2e
  seed set (resident tinies → 5 MB video, fragmented, 2 deleted — seed.rs:49-129),
  `write_seed(dir)` → image.raw + manifest.json with `expect: live|deleted`
  (seed.rs:131-157).
- `RecoveredClass::{Identical, TrimmedZero, Mismatch}` + `classify_recovered`
  (lib.rs:473-504) — the honest physics classifier for trim-enabled runners
  (runs 46529066159/46531558524 evidence, lib.rs:479-487).

### dw-e2e runner (crates/diskwizard-testkit/src/bin/dw-e2e.rs)

4 subcommands: `plan` (geometry + LBA0 hexdump + partition JSON, lines 260-304), `scan`
(volume info + summary + nodes JSON, 306-366), `recover` (manifest-driven validation,
422-716), `seed` (writes the local seed, 251-258). Expectation classes: `live`, `deleted`
(byte-identical), `recycle` ($R twin located case-insensitively — run 46529066159 lesson,
635-683), `gone`, `deleted-or-trimmed` (identical OR exactly-sized all-zero — 546-623).
Exit: 0 success / 1 failed expectations / 2 usage (dw-e2e.rs:204-249). Works against
ImageDevice locally or RawDevice on Windows (\\.\ paths, dw-e2e.rs:36-44).
Windows staging lives in `crates/diskwizard-testkit/windows-e2e/`:
common.ps1, phase1.ps1 (MBR VHD + permanent/recycle/folder deletions), phase2.ps1 (GPT +
engine-located MFT record corruption), phase3.ps1 (quick format rescan), selfcheck.ps1.

### UI tests

22 vitest files in ui/tests/, **140 `test()/it()` cases counted statically** (largest:
connector-mock 28, stores 12, node-space 11, format 10, components 9); worklog cites
"145/145" at the bridge landing (worklog.md:162, ROADMAP.md:44) — treat 140 as the
current grep count. Playwright e2e: ui/e2e/smoke.spec.ts (6 cases) +
responsive.spec.ts (4 cases). UI tests run against the mock connector (e2e.yml:24-30);
`VITE_CONNECTOR=tauri` is build-time only.

### Fuzz (3 targets, 60 s each in CI)

fuzz_mft_record (apply_fixup + parse_header on 1024-byte inputs), fuzz_attribute
(iterate), fuzz_runlist (decode) — crates/diskwizard-core/fuzz/fuzz_targets/*.rs:1-12.

---

## 7. CI workflows (.github/workflows/)

| Workflow | Trigger | What runs |
| --- | --- | --- |
| ci.yml | push(main)/PR | linux + windows jobs: fmt --check, clippy -D warnings, cargo test (default members), release build; linux adds cargo-deny licenses/advisories |
| e2e.yml | push(main)/PR | windows-latest: pnpm UI install/typecheck/vitest (mock connector), UI build with VITE_CONNECTOR=tauri, `cargo test --workspace`, release build, **elevation-manifest assertion** (UTF-16 + Latin-1 decode of diskwizard-app.exe must contain requireAdministrator — runs 46549761483/46550629393 history), artifact upload |
| device-e2e.yml | push(main)/dispatch | windows-latest, 45 min: build dw-e2e → selfcheck.ps1 (raw-device read path through \\?\ + RawDevice + partitions) → phase1 (MBR VHD 768 MB) → phase2 (GPT VHD 512 MB) → phase3 (quick format) — real formatting, real deletions, engine-located MFT corruption; artifacts always uploaded |
| fuzz.yml | push(main)/dispatch | ubuntu: nightly + cargo-fuzz 0.13.2, RUSTUP_TOOLCHAIN=nightly, 60 s per target × 3 |
| bench-smoke.yml | **PR** + dispatch | windows: 3 scenarios (recent_permanent_delete, delete_folder_with_contents, mft_record_damage) via run_bench.ps1 (CLI + IPC), clean-detach contract check, linux reference pass (records honest deferral when smoke keeps no VHD), metrics job computes + gates |
| bench-regression.yml | push(main) | smoke subset vs tests/bench/baseline.json — **currently a bootstrap baseline: schema-only, all values null by design (tests/bench/baseline.json:1-9, BASELINE-CHANGELOG.md:3-5); the gate records every metric as a record-candidate, never silent pass/fail (bench-smoke.yml metrics step name says "bootstrap — record, never silent-pass")** |
| bench-full.yml | nightly + dispatch | 13 scenarios in 2 groups (g1: 7 decay/control, g2: 6 incl. overwrites) with -KeepVhd; linux reference runs (TSK/ntfs-recover/mft-rescue against the same image bytes); metrics merge + gate; 90-day artifacts |
| bench-release.yml | tags v* | full 13-scenario matrix against the tagged tree; metrics for docs/BENCHMARKS.md |

Bench harness detail: run_bench.ps1 builds a realistic corpus (233 files/~908 MB, 4 size
tiers, fragmentation, ADS/hard-links/sparse/compressed, CJK + long paths —
tests/bench/README.md:5-7), takes engine-independent cluster-level ground truth through
the detached VHD, and since 8e76fa1 sets manifest expectations post-decay from that
ground truth (live/'recycle'/'deleted'/'deleted-or-trimmed') and decodes the boot 0x40
record-size byte as signed (the old decode computed 2^118 for 0xF6 — run 46578209564,
git show 8e76fa1).

**Known-open gates per worklog.md**: bench-regression baseline bootstrap (Task 10 close:
no green bench-full yet → baseline.json values null, worklog/COMPARISON.md and
docs/BENCHMARKS.md committed placeholders; validation gates 8-14 open — worklog.md:213-226);
Task 11 recorded ci/e2e/device-e2e/fuzz all green at 46552365948-46552366128 and named
bench-regression as the benchmarking session's open gate (worklog.md:227-243).

---

## 8. docs/ROADMAP.md + ADRs

### ROADMAP.md (state as of 2026-11-30)

**Implemented today (do not re-scope)** (ROADMAP.md:11-50): core engine list (matches §2
exactly — verified line by line), partition layer, Windows device layer, the full 36-op
connector bridge, testkit. Notes the core SQLite SessionStore removal (ROADMAP.md:21-24).

**Next, in dependency order** (ROADMAP.md:52-75) — each checked against code reality:
1. **Deep scan** (54-61): raw-sector scan for orphaned FILE records (record-size stride +
   fixup+header validation; ntfs-recover scanner.rs:314-358 + mft-rescue filter cited),
   merged with quick scan via weighted monotonic progress, streamed, cancellable,
   checkpointed in .rsf; fills the `raw` tree branch and raw-origin nodes the connector
   models. **Code reality: nothing exists — `Stage::Deep` is an empty enum variant
   (scan/mod.rs:56-60); the "raw" tree mode returns an empty page (results.rs:355-359).**
2. **$ATTRIBUTE_LIST following** (62-66): entry parsing implemented + unit-tested
   (mft.rs:31-66); scope is following to extension records for $DATA runs with depth
   limit 4 + visited-set + start_vcn sort. **Code reality: extension records are dropped
   (base_record != 0 → None, scan/mod.rs:189-192) — deferral matches code.**
3. **Native folder picker** (67-71): pickDirectory honestly null (commands.rs:443-451) —
   rfd conflicts with tauri 2.13 webkit2gtk on Linux.
4. **Overlapped sliding-window reader + unbuffered sweep** (72-75): FILE_FLAG_NO_BUFFERING
   + N-slot OVERLAPPED reads; the current handle is deliberately buffered-but-aligned
   (raw.rs:27-34) so this is a flag change, not a semantics change.

**Deferred explicitly** (ROADMAP.md:77-105): other filesystems (FAT/exFAT/ext*/HFS+/Btrfs/
ZFS/ReFS — partition enumeration first, then one at a time behind the same Device traits);
carving (only classify::sniff exists); repair ops (algorithm studied + cited, connector
carries dryRun/apply/undo — typed not-available; photo/document/video "repair" is product
intent only, no code); VSS/LVM-LDM/SMART/imaging/preview-thumbnails/licensing-BitLocker-UAC
(the v0.3.4 contract has no home for them — decision needed); Windows 7 SP1 target
(stable Rust tier-1 floor is Win10 — CI-limited, documented); MSIX/NSIS bundling + UI
screenshot tours (removed with the old layout).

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

---

## 9. Open surfaces / known gaps (own reading, cross-checked with ROADMAP)

1. **Deep scan does not exist** — no raw-sector orphan-record scan, no "raw"-origin
   nodes; `Stage::Deep` unused; the connector's raw tree mode returns an empty page
   (results.rs:355-359). ROADMAP item 1.
2. **$ATTRIBUTE_LIST following not implemented** — entries parsed only; extension
   records (base_record != 0) are dropped from the scan entirely (scan/mod.rs:189-192);
   large/fragmented files whose runs live in extension records recover no data runs.
   ROADMAP item 2.
3. **Results storage is unbounded in-RAM with full clone+filter+sort per query**
   (state.rs:639-643, results.rs:252-262); the CORE-SUPPORT-PLAN workstreams (SQLite
   results DB, SQL-pushed filters, 250-node/200 ms node streaming via an onScanNodes op,
   mid-scan tree building) are planned-not-built — the contract has no onScanNodes op and
   the UI receives progress events only, not streamed nodes.
4. **bytes_scanned is a synthetic estimate** (`records_done * 1024`, state.rs:818-819,
   877) — on the METRICS.md ban list; no real byte accounting exists yet.
5. **Compressed/encrypted $DATA is copied raw, not decoded** — flags parsed
   (attribute.rs:153-155) and sparse affects confidence, but read_data never decompresses;
   compressed files recover their raw compressed stream. (Scan doc admits sparse/compressed
   "cannot be reconstructed from raw runs in this phase", scan/mod.rs:294-296.)
6. **SMART/health, repair apply/undo, thumbnails, native folder picker, BitLocker,
   licensing gate** — all typed errors or honest nulls on the real connector
   (commands.rs:177-186, 306-361, 443-451); no engine code exists behind them.
   LICENSING-ARCHITECTURE.md is mock-era product intent only.
7. **MBR extended/EBR chains skipped** (partitions.rs:89-93); GPT is primary+basic-data
   only, no backup-GPT/MBR recovery; other filesystems entirely absent.
8. **Carving is a 4-signature placeholder** (classify::sniff: png/jpeg/pdf/zip).
9. **Metadata records without $DATA still inflate the corrupt counter** — the Task-11
   known cosmetic item (worklog.md:242): in_use records that yield no node count as
   corrupt (scan/mod.rs:156-158); e.g. $Bitmap on a real volume ("corrupt 8" observation).
10. **Orphan/cycle naming**: both orphans and cycles land in `Lost Files/<name>`;
    the module doc's `Lost Files/Cycle` (scan/mod.rs:346-348) does not match code
    (scan/mod.rs:379-383) — resolve deliberately when porting tree logic.
11. **Overlap guard is canonical-path equality only** (recover/mod.rs:23-35);
    recovery into a subdirectory of the source, or onto the same volume via a different
    path, is not volume-level guarded (Windows-platform-gated roadmap item).
12. **Buffered, synchronous single-read device I/O** — no overlapped reader, no
    FILE_FLAG_NO_BUFFERING sweep, no measured throughput claims (ROADMAP item 4;
    raw.rs:27-34). MFT walk reads records one at a time with no readahead.
13. **Bench gates unproven**: baseline.json is bootstrap-null, bench-full has never run
    green, COMPARISON.md / docs/BENCHMARKS.md are placeholders (worklog.md:213-226);
    run_bench.ps1 itself was fixed after its first real runs (8e76fa1).
14. **Windows 7 not supported** by the pinned toolchain (ROADMAP.md:98-102); bundling
    (MSIX/NSIS) beyond tauri.conf.json's NSIS target is not rebuilt.
