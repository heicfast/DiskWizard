# CORE-SURFACE — the real Rust core's public API surface (as it exists TODAY)

Agent C, Phase-0 read-only survey. Repo state observed 2026-12-02.
Every claim cites `file:line` from the working tree at `/home/z/my-project/DiskWizard`.
This sheet is the reference for Phase 4 wiring — precision over prose.

---

## 1. `crates/diskwizard-core/src/lib.rs` — the crate root

The root is a facade, nothing more (lib.rs:1-19):

- `pub mod` declarations, in file order: `classify`, `device`, `error`, `ntfs`, `partitions`, `recover`, `scan`, `signatures`, `smart` (lib.rs:8-16).
- Sole re-export: `pub use error::{Error, Result}` (lib.rs:18).
- No `session` module, no DB, no Tauri types. The crate is pure Rust: deps are only `thiserror/serde/sha2/hex/tracing` + `wmi` and `windows` behind `[target.'cfg(windows)'.dependencies]` (crates/diskwizard-core/Cargo.toml:12-38).

Crate description pins the design rule: "Pure-Rust NTFS recovery engine — no Tauri, no FFI parsers" (Cargo.toml:3).

## 2. Per-module public surface

### 2.1 `error.rs` — 10-variant typed error

`Error` (error.rs:14-44), thiserror-derived:

| Variant | Line | Meaning |
| --- | --- | --- |
| `Io(std::io::Error)` | :16 | wrapped I/O (#[from]) |
| `Cancelled` | :18 | cancelled by caller — **defined but never constructed anywhere in core** (grep: only ipc's `From` maps it, ipc/src/lib.rs:78) |
| `Parse { context: &'static str, offset: usize }` | :20-23 | on-disk structure not what the format says |
| `Runlist { context, offset }` | :25-28 | runlist encoding violation, byte offset carried |
| `TornRecord` | :30 | MFT USA fixup mismatch |
| `Device { context, offset: u64 }` | :32 | storage substrate failure (bounds/alignment/short read) |
| `DestinationOverlapsSource` | :34 | recovery dest == source |
| `PermissionDenied` | :36 | raw access denied (elevation needed) |
| `Windows { code: i32, message: String }` | :41 | HRESULT from a Win32 call, captured immediately |
| `Limit(&'static str)` | :43 | documented engine refusal |

Constructors: `Error::parse(ctx, off)` (:50), `Error::runlist(ctx, off)` (:55), `Error::device(ctx, off)` (:60); `pub type Result<T>` (:46).

### 2.2 `device` — the raw-device abstraction

`device/mod.rs`:

- `DeviceDescriptor { id, path, size, sector_size, physical_sector_size, kind: &'static str }` — Serialize (mod.rs:18-26).
- `const ACCESS_DENIED_HRESULT: i32 = 0x8007_0005` (mod.rs:34) + `pub fn is_access_denied(hresult)` (mod.rs:37) — platform-independent privilege test.
- `DeviceEnumeration { descriptors, denied: Vec<String>, failed: Vec<(String,String)> }` (mod.rs:43-50) + `fully_denied()` — the elevation signature (mod.rs:55).
- `pub mod raw` is **cfg(windows)** (mod.rs:9-10); a non-Windows stub re-exports `DeviceEnumeration` only (mod.rs:62-65).
- `trait Device: Send + Sync` — `size / sector_size / physical_sector_size / read_at(offset, buf) / descriptor` (mod.rs:67-75). `read_at` must fill exactly or error; never silent zero-fill (doc comment, mod.rs:71-73).
- `ImageDevice` — read-only file-backed device, any OS (mod.rs:80-136). `open(path)` rejects empty files (mod.rs:91); `read_at` bounds-checks end > size (mod.rs:111-117), serializes via `Mutex<File>` (mod.rs:121).
- `AlignedBuf` — safe aligned heap buffer (mod.rs:140-173).
- `OffsetDevice::new(inner: Arc<dyn Device>, base, len)` — partition view clamping reads to `[base, base+len)` (mod.rs:178-228).
- `pub fn list_devices() -> DeviceEnumeration` — Windows: `raw::enumerate_physical_drives()`; else **empty enumeration** (mod.rs:235-244).
- `clamped_read(...)` — sector-aligned tiling algorithm; `cfg(any(windows, test))` + `pub(crate)` (mod.rs:265-307). Unit-tested on every platform because the >1 MiB transfer bug class lives here (comment, mod.rs:248-260).

`device/raw.rs` (Windows-only):

- `const PHYSICAL_DRIVE_PROBE_COUNT: u32 = 32` — probes `\\.\PhysicalDrive0..31` (raw.rs:56-58).
- `RawDevice::open(path)` — CreateFileW GENERIC_READ + FILE_SHARE_READ|WRITE, OPEN_EXISTING (raw.rs:94-166). Geometry via `IOCTL_DISK_GET_DRIVE_GEOMETRY_EX` + `IOCTL_STORAGE_QUERY_PROPERTY` (raw.rs:213-308) with GetFileSizeEx fallback for `\\?\` plain files (raw.rs:311-324). Sector size must be a power of two in 512..=65536 (raw.rs:142).
- `Device for RawDevice` — `read_at` goes through `clamped_read` with a 1 MiB scratch `AlignedBuf` under a Mutex (raw.rs:336-358, scratch at :65). `unsafe impl Send/Sync` with SAFETY rationale (raw.rs:86-87).
- `enumerate_physical_drives()` — classifies each probe into descriptors/denied/failed (raw.rs:387-403). Every failure is a `tracing::warn!`, never swallowed (raw.rs:397).

### 2.3 `scan` — quick scan, streaming, tree build, recycle

`scan/mod.rs`:

- `const PROGRESS_INTERVAL_RECORDS: u64 = 128` (mod.rs:26) — the library-layer progress cadence.
- `FileNode` (mod.rs:29-62): record, sequence, parent_record, name, is_directory, deleted, size, `initialized` (informational only — Windows zeroes it on deleted records, comment at :37-44), runs, resident, compressed, compression_unit, times, confidence, category, recycled. Serialize+Deserialize.
- `enum Confidence { High, Medium, Low }` (mod.rs:64-69); `enum Stage { Quick, Deep }` (mod.rs:71-75).
- `ScanProgress { stage, records_done, records_total, fraction }` (mod.rs:77-83).
- `ScanSummary` (mod.rs:85-109): total_records, live, deleted, corrupt, unused, skipped (contentless), destroyed (fully-reallocated deleted), torn, cancelled, elapsed_ms.
- `ScanControl { cancel: AtomicBool, pause: AtomicBool }` (mod.rs:113-123) — cooperative control.
- `ScanCallbacks { on_node: &mut dyn FnMut(FileNode), on_progress: &mut dyn FnMut(ScanProgress) }` (mod.rs:125-128).
- `quick_scan(volume, control, cb) -> Result<ScanSummary>` (mod.rs:133-224): walks MFT records 0..total; per record — `read_record_with_mirr` fail → corrupt; zeroed 16-byte head → unused; fixup fail → torn; then `record_outcome` (mod.rs:343-489) produces Node/Contentless/Uninterpretable. Live nodes claim extents into `ClaimMap` (mod.rs:186-190); deleted nodes pass the reference viability gate `viability()` (mod.rs:293-326) — destroyed only when every non-sparse run's first cluster is claimed. Progress every 128 records (mod.rs:213-220).
- `is_recycle_family_name(name, is_directory)` (mod.rs:256-272) + `RECYCLE_FOLDER_NAMES` (mod.rs:231-232).
- `build_paths(nodes) -> (Vec<PathEntry>, TreeStats)` (mod.rs:562-600) — parent-chain reconstruction, MAX_DEPTH 128, orphans → `File Path Lost/…`, memoized.
- `confidence_for(...)` (mod.rs:502-541) — size<1 Low; resident High; <0x400 High; sparse Low; else bitmap free-ratio bands.

`scan/recycle.rs` — the recycle-bin post-pass:

- `const I_READ_LIMIT: u64 = 0x400` (recycle.rs:45); `RecycleInfo { name }` (recycle.rs:51-55); `RecycleError` enum (recycle.rs:58-68).
- `parse_i(window) -> Result<RecycleInfo, RecycleError>` (recycle.rs:80-125) — $I stream: version {1,2}, forward `:'+'\\'` drive gate, backward last-backslash scan.
- `is_twin_pair(restore_name, info_name)` (recycle.rs:131-145) — char[1] flipped I↔R, remainder equal case-insensitively.
- `is_recycle_descendant(path)` (recycle.rs:156-163).
- `apply_recycle_flow(volume, entries) -> (Vec<PathEntry>, RecycleStats, HashSet<u64> /*consumed*/)` (recycle.rs:240-322) — pairs $R/$I first-match-wins consuming; restored name lands on the $R twin; the consumed $I leaves the result set.

### 2.4 `classify` — category/junk/priority/sniff

classify/mod.rs (functional constants ported from the reference's configs):

- `JUNK_FOLDERS` (:22-27), `JUNK_FILES` (:30-38), `JUNK_FOLDER_NAMES` (:43-58).
- `is_junk_folder(name)` (:63-65) / `is_junk_file(name)` (:68-70) — equality only.
- `category(name) -> &'static str` (:77-391) — the FileFilter.xml membership table: 8 categories + `no-extension` + `other` fallback.
- `summary_group(ext) -> Option<&'static str>` (:396-411).
- `priority_rank(ext) -> (u8, u8)` (:419-463) — tier Picture 0…Archive 4, others (5,0).
- `sniff(head) -> Option<&'static str>` (:473-483) — dispatches through `signatures::magic::dispatch_u32` and returns png/jpeg/pdf/zip or None.

### 2.5 `ntfs` — on-disk types + volume facade

`ntfs/mod.rs`: submodules attribute, bitmap, boot, filename, lznt1, metafiles, mft, record, runlist, volume_check (mod.rs:7-16); re-exports `AttrData, Attribute, Resident, BootSector, FileName, FileTimes, MftReader, DataRun` (mod.rs:18-22); consts `ROOT_RECORD = 5`, `BITMAP_RECORD = 6` (mod.rs:28-29); helpers `record_number` (:33), `ntfs_to_unix_millis` (:38), `read_u16/u32/u64` (:48-63).

Key types:

- `BootSector` + `BootSector::parse(sector)` (boot.rs:11-95): validates 0x55AA, OEM `NTFS    `, plausible geometry; fields cluster_size, total_sectors, mft_lcn, mftmirr_lcn, record_size, volume_serial.
- `NtfsVolume::open(device: Arc<dyn Device>)` (mod.rs:83-89) — boot probe at 0, then `MftReader::from_boot`. `cluster_size()` (:91), `read_record(record, buf)` (:95).
- `MftReader { runs, record_size, total_records … }` (mft.rs:345-352): `from_boot` bootstraps record 0 at `mft_lcn * cluster_size` with $MFTMirr fallback (mft.rs:355-398), follows $ATTRIBUTE_LIST for a fragmented $MFT (`follow_mft_attribute_list`, bounded by MAX_EXTENSION_FOLLOWS 1024 / MAX_ATTR_LIST_BYTES 1 MiB, mft.rs:39-45); `read_record(dev, n, buf)` (mft.rs:400) and `read_record_with_mirr` for records 0..4 (mft.rs:414-427). `parse_attr_list` (mft.rs:56-91), `AttrListEntry` (mft.rs:49-54).
- `record.rs`: `RecordHeader` (record.rs:31-42), `parse_header` (:44), `enum Fixup` incl. `ToleratedRaw` (:91-99), `validate_and_fixup(buf, sector_size)` (:112).
- `attribute.rs`: ATTR type consts (:8-12), flag consts (:14-16), `MAX_ATTRIBUTES = 1024` (:18), `Resident`/`NonResident`/`AttrData`/`Attribute` (:20-61), `iterate(buf, start, end)` (:84).
- `runlist.rs`: `DataRun { vcn, lcn: Option<u64>, clusters }` (:26-33) — `None` = sparse; `MAX_RUNS = 16_384` (:23); `decode(buf)` (:45), `total_clusters` (:126), `physical_offset` (:133).
- `bitmap.rs`: `ClusterBitmap::load(volume)` (:39), `allocated_count()` (:208), `is_allocated(cluster) -> Option<bool>` (:212), `free_ratio(runs)` (:221); `ClaimMap::new(total_clusters) -> Option<Self>` (:255, None when > MAX_BITMAP_BYTES), `mark_runs` (:267), `is_claimed` (:284).
- `filename.rs`: `FileTimes` (:16), `FileName` (:24-35: parent_reference, times, allocated/real size, flags, name, namespace), `parse` (:38), `choose(candidates)` (:81), `has_invalid_name_char` (:116).
- `lznt1.rs`: `decompress_chunk` (:51), `decompress_stream(src, unit, dst)` (:167); fixture encoders `encode_chunk_for_fixtures` (:234), `encode_stream_for_fixtures` (:320).
- `metafiles.rs`: `METAFILE_NAMES` (:23-41), `SI_FLAG_SYSTEM/HIDDEN/METAFILE` (:43-48), `standard_information_flags(buf, attrs)` (:52), `is_named_metafile` (:73), `is_metafile_name(name)` (:105).
- `volume_check.rs`: `StrictDbrError` (:44), `strict_dbr_validate(boot)` (:82), `loose_ntfs_recognize(boot)` (:124), `VolumeCheckCode { SizeMismatch, MftRecord, MftMirror, Bitmap }` + `reference_code()` mapping to 0x1001/0x1008/0x1009/0x100B (:147-171), `is_valid_root_dir(buf)` (:202), `MftAssessment` + `check_mft_assessment(volume)` (:234-250), `total_sectors_from_bitmap(volume, partition_sectors)` (:332), `check_volume(volume, partition_sectors) -> Vec<VolumeCheckCode>` (:380).

### 2.6 `partitions`

partitions.rs:

- Consts: `MBR_SIGNATURE 0xAA55` (:25), `MBR_NTFS_OR_IFS 0x07` (:28), `MBR_GPT_PROTECTIVE 0xEE` (:30), `GPT_BASIC_DATA` GUID string (:33), caps `GPT_MAX_ENTRIES 0x80` (:37), `GPT_ENTRY_SIZE 0x80` (:39), `GPT_HEADER_SIZE 0x5C` (:41), `EBR_CHAIN_CAP 0x31` (:44).
- `PartitionStyle { Mbr, Gpt }` (:46-51) and `PartitionEntry` (camelCase Serialize, :53-66: index, style, type_id, start_lba, size_lba, offset_bytes, size_bytes, ntfs).
- `parse_partitions(device) -> Result<Vec<PartitionEntry>>` (:75-103): bad MBR signature → **empty table not error**; protective 0xEE → GPT with hybrid-MBR check (`is_hybrid_not_gpt`, :111-123); GPT header validate primary then backup (`parse_gpt` :266-322, `validate_gpt_header` :338-406, CRC32 poly 0xEDB88320 :410-432); MBR path with the EBR chain walk (`parse_mbr` :160-246, ≤1 used extended entry, chain-base-relative links, self-loop guard, iteration cap).
- `with_ntfs_probes(device, entries)` (:437-445) and `probe_ntfs(device, offset_bytes) -> bool` (:448-457) — OEM `NTFS    ` + 0x55AA is authoritative.

### 2.7 `recover`

recover/mod.rs:

- `RecoveryOutcome { path, bytes, sha256, verified }` (:15-21).
- `sanitize_name(name)` (:38-54) — Windows-invalid chars → `_`.
- `read_data(volume, node, sink: &mut dyn Write) -> Result<(u64, String)>` (:73-149) — budget is **real_size (`node.size`)**, never initialized_size (comment :79-86); resident path re-reads the record; non-resident walks runs (sparse → zeros); compressed delegates to `read_compressed` (:159-206) which stages the stream in VCN order and LZNT1-decodes per compression unit `2^field × cluster_size` (implausible unit field rejected :191-196).
- `recover_file(volume, node, dest_dir, source: Option<&Path>) -> Result<RecoveryOutcome>` (:210-252) — overlap guard (`assert_no_overlap` :26-35, canonical-path equality), temp file `.dwtmp-…` + atomic rename (`collision_free_path` :56-69), post-write SHA-256 re-read verification (:231-245).

### 2.8 `signatures`

signatures/mod.rs:

- Submodules + re-exports: `magic::{dispatch_u16, dispatch_u32, Magic16, Magic32}`, `raw_signs::{identify as identify_by_signs, RawSign, RawSignEntry, SignMatch}`, and the 8 validators + carve/check structs (mod.rs:39-49).
- `Source { Magic16, Magic32, RawSigns }` (:52-60); `Candidate { name, source, confidence: Option<f32>, chain }` (:63-78).
- `identify(head, tail, size) -> Vec<Candidate>` (:88-117) — consult order: u32 4CC key → u16 key → raw_signs entries; every layer's hit reported (overlap by design).
- `magic.rs`: `Magic32` (:28), `Magic16` (:556), `dispatch_u32(first4)` (:844), `dispatch_u16([u8;2])` (:807) — static LE-u32/u16 key registries.
- `raw_signs.rs`: `RawSign` (:43), `RawSignEntry` (:54), `MAX_SIGN_REACH = 64` (:81), `SignMatch` (:162), `identify(head, tail, size)` (:200) — JSON-derived extension signature registry (raw_signs_data.rs, 981 lines of functional data).
- `validate.rs`: `ZipKind` (:24), `ZipCarve` (:47), `validate_zip(buf, sector_size)` (:166), `PstCarve`/`validate_pst` (:333/:342), `Rar4Carve`/`validate_rar4` (:374/:388), `EbmlCheck`/`validate_ebml` (:406/:427), `MkvCarve`/`validate_mkv` (:454/:472), `HeicCarve`/`validate_heic` (:509/:522), `PdfCheck`/`validate_pdf` (:547/:552), `JpegCheck`/`validate_jpeg` (:573/:596), `WpgCarve`/`validate_wpg` (:646/:650).

### 2.9 `smart`

smart/mod.rs — the unified honesty model:

- Submodules: `ata`, `nvme_log`, `query` (pure, all platforms); `win`, `wmi` **cfg(windows)** (mod.rs:20-30).
- `BusType { Nvme, Sata, Sas, Ata, Usb, Sd, Raid, Virtual, Unknown }` (:40-50); `HealthStatus { Healthy, Warning, Critical, Unknown }` (:57-62); `SmartSource { IoctlNvme, IoctlAta, Wmi, Composite }` (:69-74) — all camelCase serde.
- `AtaAttribute` (:82-100), `NvmeHealthLog` (:107-132), `WmiCounters` (:140-158), `SmartData` (:165-212 — every field Option; `provenance: BTreeMap<String, SmartSource>`; `unsupported_reason`), `SmartData::unsupported(device_id, reason)` (:219-248), `kelvin_to_celsius` (:254), `counter_u128_to_u64` (:262), `KNOWN_ATA_ATTRIBUTES` (:278-291), `known_ata_name(id)` (:294).

smart/query.rs — pure dispatch/merge:

- `DirectProbe` (:20-35: bus_type, nvme_log, ata_attributes, identity, device_number, failures), `WmiProbe` (:41-52).
- `trait SmartProviders { physical_drive_paths / probe_direct / probe_wmi }` (:57-66) — the seam Windows implements, tests fake.
- `assemble(device_id, direct, wmi) -> SmartData` (:119) — direct wins conflicts, WMI fills None, per-field provenance recorded; health derivations `health_from_nvme` (:74) / `health_from_ata` (:89).
- `dispatch_all(p: &dyn SmartProviders) -> Result<Vec<SmartData>>` (:314-323) — every physical drive appears, enumerate-only included.

smart/ata.rs: `parse_ata_smart_table(table)` (:46), `derived_media_errors` (:102), `raw_power_on_hours` (:113), `raw_temperature` (:120), `sendcmd_in_params_smart_read_data(drive_number) -> [u8;33]` (:157), SMART protocol consts (:179-190). smart/nvme_log.rs: `parse_nvme_health_log(page)` (:85), `decode_critical_warning(bits) -> [bool;5]` (:154).

smart/win.rs (cfg(windows)): `probe_opens` (:101), `query_bus_type` (:137), `query_device_number` (:201), `query_device_descriptor` (:226), `query_nvme_health_log` (:275), `query_ata_smart_table(path, drive_number)` (:355). smart/wmi.rs (cfg(windows)): `STORAGE_NAMESPACE` (:29), `WmiDeviceData` (:110), `query_storage_wmi() -> Result<BTreeMap<u32, WmiDeviceData>>` (:183).

## 3. Threading / concurrency model

- **Scan**: `AppState::start_scan` spawns ONE `std::thread` per scan (`std::thread::spawn(move || run_scan(...))`, state.rs:377-379). No rayon, no async, no channel — the thread owns the walk; the handle is `Arc<ScanJobHandle>` in `Inner.scans: BTreeMap<String, Arc<ScanJobHandle>>` (state.rs:199).
- **Control**: `Arc<ScanControl>` shared between handle and worker (state.rs:632; created state.rs:675). `cancel`/`pause` are `AtomicBool`s read with `Ordering::Relaxed` in the record loop (scan/mod.rs:154-159): pause busy-waits in 25 ms sleeps while not cancelled; cancel breaks the loop immediately (cancellation always wins over pause — comment scan/mod.rs:152-153). Post-walk, cancel is re-checked before tree build (state.rs:904-907) and produces status `"cancelled"` with partial results + auto-save (finish_scan state.rs:991-1014).
- **State sharing**: every mutable field of `ScanJobHandle` is its own `Mutex` (status, stage, progress, failure, nodes, dtos, paths, index, volume, source_path, sinks, summary — state.rs:633-648). Writers use `lock_writer` — poison-recovering `into_inner()` justified by single-writer discipline (state.rs:26-39); readers use fallible `lock()` returning `IpcError("unknown", "job lock poisoned")` (state.rs:21-24).
- **Progress**: the worker pushes `ScanProgressEvent` into `job.progress` and calls `broadcast_progress` (state.rs:873-885 → :734-747) which snapshots the sinks and sends OUTSIDE the lock (a wedged subscriber never stalls control — AUDIT-QUALITY class 10, comment :736-738). Subscribers are `Weak<dyn ScanProgressSink>`; dead ones are pruned on retain (state.rs:741-743).
- **Recovery**: one thread per job (`std::thread::spawn`, results.rs:650-660) driving `run_recovery` (results.rs:675-836); progress via `AtomicU64` `bytes_written`/`processed` + `broadcast_recovery` per item (results.rs:802-804).
- **Device sharing**: `RawDevice`/`ImageDevice` serialize reads behind a `Mutex<File>`/`Mutex<AlignedBuf>` (device/mod.rs:121; device/raw.rs:347-355); `OffsetDevice` wraps `Arc<dyn Device>` (mod.rs:179).
- **No cancellation tokens/channels anywhere**: control is purely the two atomics + the per-item recovery `AtomicBool`. `Error::Cancelled` is never produced by the engine (defined error.rs:18; only consumed by ipc's From map, ipc/src/lib.rs:78).

## 4. Persistence — there is NO embedded database

- The SQLite `SessionStore` described in worklog/DB-SURVEY.md §1.1 **no longer exists**: `crates/diskwizard-core/src/session/` is gone (find over the tree returns nothing), `rusqlite` appears in no Cargo.toml and no Cargo.lock entry (grep over /home/z/my-project/DiskWizard returns nothing; lockfile has 410 packages, none rusqlite). The production-hardening session removed it — scripts/dev/check-windows.sh:8-13 documents "removed the dead core SessionStore (dropping rusqlite/uuid/serde_json from the engine — docs/audits/AUDIT-DEAD-CODE.md)". **No SQLite, no sled, no redb, no custom DB — no tables, no schema, no WAL/pragmas/checkpoints exist today.**
- What persistence exists: **JSON session files**, `.rsf`, written by `AppState::save_session` (state.rs:450-484) into `sessions_dir` (set at app setup, src-tauri/src/lib.rs:51-56 → `app_data_dir/sessions`). Format: `SessionFile { version: u32 (=1), meta: SessionMeta, params: ScanParams, nodes: Vec<FileNode>, paths: BTreeMap<u64,String> }` (state.rs:617-624), serialized `serde_json::to_vec_pretty` (state.rs:479). Intentional mixed casing (DTO camelCase + engine FileNode snake_case) — frozen v1 format (comment state.rs:609-616).
- `load_session` (state.rs:486-551): bare names resolve against sessions_dir; version != 1 → `session-corrupt`; rebuilds `dtos`/`index` from nodes+paths and registers the job as `completed`/`done`. `list_sessions` scans `*.rsf` sorted by saved_at DESC (state.rs:553-574); `get_session_meta` (state.rs:576-586).
- Resume semantics: **a session loads results, not a scan** — loading creates a completed job handle (state.rs:537-550); a cancelled quick scan still auto-saves its partial node set (finish_scan → save_session, state.rs:1010-1013), but there is no mid-scan resumable checkpoint (scan restarts from record 0; the old `scan_state` checkpoint table is gone with SessionStore).
- Auto-save on completion: every finish (completed/cancelled) calls `save_session(scan_id, None)` with default filename `auto_<target>_<timestamp>.rsf` (state.rs:452-457, :1010-1013).

## 5. `crates/diskwizard-ipc` — the typed bridge

lib.rs (Tauri-free): modules `dto`, `health`, `results`, `state` (:12-15); re-exports `dto::*`, health's `get_smart_data/list_health_devices/HealthDeviceDto`, core's `BusType/HealthStatus/SmartData`, `RecoveryJobHandle`, state's `dry_run_repair/list_mount_points/open_path/system_free_bytes/AppState/ScanJobHandle` (:17-27).

- `IpcError { code, message, reason_key }` (:35-39) with `new`/`with_reason_key`/`not_available` (:42-61); `From<core::Error>` mapping each variant to a distinct machine code (:64-92): DestinationOverlapsSource→`destination-overlap`(+reasonKey), Io→`engine-io`, Cancelled→`engine-cancelled`, Parse→`engine-parse`, Runlist→`engine-parse`, TornRecord→`engine-torn-record`, Device→`engine-device`, Limit→`engine-limit`, PermissionDenied→`device-permission`(+reasonKey), Windows→`engine-device`.
- `IpcResult<T>` (:94).
- Sink traits `ScanProgressSink` / `RecoveryProgressSink` (:104-111), `RecordingScanSink`/`RecordingRecoverySink` (:115-128), `SharedScanSink`/`SharedRecoverySink` Arc aliases (:131-132).
- `iso8601(unix_millis)` (:137-159), `now_iso8601()` (:162-168) — chrono-free.

**dto.rs** (all camelCase; Serialize unless noted): `Capacity` (:15), `Volume` (:23), `Device` (:37), `ScanParams` (:53, Ser+De), `BadSectorRange` (:60), `ScanProgressEvent` (:67, 17 fields incl. badSectorMap/etaSeconds/throughput), `ScanState` (:88), `FailureInfo { code, reason_key, message: Option }` (:101-108), `ResultNode` (:114-130, attributes BTreeMap), `TreeNode` (:134), `TreePage` (:148), `ResultsFilter` (:155-167, De), `SortSpec` (:171), `PageSpec` (:177), `ResultsPage` (:185), `NodeDetail` (:196), `PreviewPayload` enum tagged `kind` → `Hex { bytes, total_size, base_offset }` / `Text { text, encoding, total_size, truncated }` (:214-226), `SessionMeta` (:232), `RecoveryOptions` (:246-252, De), `RecoverySelection` tagged `Nodes { node_ids }` / `All { filter }` (:260-263, De), `RecoveryItem` (:267), `RecoveryProgressEvent` (:278), `RecoveryReport` (:295), `SmartAttribute` (:313), `DiskHealth` (:325), `SmartDataDto = core SmartData` type alias (:342), `RepairFinding` (:346, field `where_` renamed to wire key `where` :351-352), `RepairDryRun` (:360), `RepairUndoEntry` (:368), `DriverStatus` (:381), `AppInfo` (:390), `MountPoint` (:400), `DestinationValidation` (:410), `RecoveryJobInfo` (:420).

**health.rs**: `list_health_devices(state) -> IpcResult<Vec<HealthDeviceDto>>` (:122-145) — runs the SMART dispatch (Windows: real `WindowsSmartProviders` :24-100; non-Windows: empty vec, honest, :115-117), joins with the device registry, missing SMART rows become `SmartDataDto::unsupported(...)`. `get_smart_data(state, device_id)` (:149-161, `device-gone` when absent). `HealthDeviceDto { device, smart }` (:170-173).

**state.rs**: `AppState::new(sessions_dir)` (:204), `register_image(path)` (:217-236, the Linux dev vehicle), `refresh_devices()` (:238-245), `find_volume` (:247-282), `list_devices` (:286-338), `get_device_info` (:340-345); scan control: `start_scan(params, extra_sink) -> scan_id` (:355-381), `pause_scan`/`resume_scan`/`cancel_scan` (:391-427 — cancel clears pause so a paused scan still stops, :424-425), `get_scan_state` (:429), `subscribe_scan`/`unsubscribe_scan` (:434-446); sessions (see §4); `get_recovery_job`/`insert_recovery` (:590-603). System surface: `system_free_bytes(path)` — GetDiskFreeSpaceExW on Windows, None elsewhere (:1019-1053); `list_mount_points()` — GetLogicalDrives, empty elsewhere, mask==0 = failure logged (:1057-1114); `open_path` — explorer spawn, honest not-available elsewhere (:1118-1134); `dry_run_repair` (:1143-1301) — the read-only volume-check findings port (strict DBR → loose recognize → open → check_volume codes → root-dir → backup-DBR at $Bitmap-derived last sector), always `can_apply: false`. Device enumeration `enumerate_physical` (:66-120): Windows-only loop over `\\.\PhysicalDrive0..31` via `RawDevice::open` (:80-107); **all-denied → typed `device-permission` IpcError** (:108-118), never a silent empty list.

**results.rs**: `node_dto(scan_id, node, path)` (:56-104), `query_results(job, filter, sort, page)` (:280-314, page limit clamped 1..=10_000), `count_results` (:316), `get_node_detail` (:328-371), `get_result_tree(job, parent, mode)` — `path`/`type` modes, anything else (raw-origin) → honest empty TreePage (:375-395), `path_tree` (500-node cap, :397-466), `type_tree` (:468-497), `request_preview(job, node_id)` (:506-566, PREVIEW_MAX_BYTES 256 KiB :16; text exts truncated at 64 KiB), `start_recovery(state, scan_id, selection, destination, options, sink) -> job_id` (:588-662, destination probe-written :664-673, file_repair option → not-implemented :597-601), `RecoveryJobHandle` (:570-586) with `cancel: AtomicBool`, `status/snapshot_job/items(offset,limit)/report/snapshot_progress/add_sink/broadcast` (:856-933), `run_recovery` (:675-836: per-node cancel check :693-695, collision policy skip/overwrite/rename :734-753, `recover_file` per item, report caps at REPORT_ITEM_CAP 500 :17, statuses completed/completed-partial/cancelled :806-816). Junk filtering (classify::is_junk_folder/is_junk_file) is applied at query time (:167-171), not at scan time.

## 6. `src-tauri` — the Tauri 2 shell

- `main.rs` (8 lines): `diskwizard_lib::run()` (main.rs:7), `windows_subsystem = "windows"` attr (:4).
- `lib.rs`: `mod commands` (:12); `AppError` wraps `IpcError` and serializes as `{kind: "ipc", code, message, reasonKey}` (:22-44 — reason key survives the boundary, audit N-03). `run()` (lib.rs:46-102): `setup` creates `app_data_dir`, makes `Arc<AppState>(dir.join("sessions"))` (:49-57). **No tray, no window config beyond the default context, no lifecycle hooks other than setup; state is exactly the one `Arc<AppState>`.**
- **invoke_handler registers 39 commands** (lib.rs:59-99; commands.rs has exactly 39 `#[tauri::command]`s — verified 1:1 by set comparison): `list_devices, get_device_info, refresh_devices, start_scan, pause_scan, resume_scan, cancel_scan, get_scan_state, subscribe_scan_progress, unsubscribe_scan_progress, get_result_tree, query_results, get_node_detail, count_results, request_preview, get_thumbnail, save_session, list_sessions, load_session, get_session_meta, start_recovery, cancel_recovery, get_recovery_state, get_recovery_items, subscribe_recovery_progress, get_recovery_report, get_health, get_smart_data, list_health_devices, dry_run_repair, apply_repair, get_undo_log, undo_repairs, get_driver_status, get_app_info, validate_destination, pick_directory, list_mount_points, open_path`.
- **Event emissions: none.** There is no `app_handle.emit` / `Emitter` usage anywhere in src-tauri (grep returns nothing). All streaming is `tauri::ipc::Channel<T>` adapted into the ipc crate's sink traits: `ChannelScanSink(pub Channel<ScanProgressEvent>)` (commands.rs:30-37) and `ChannelRecoverySink(pub Channel<RecoveryProgressEvent>)` (commands.rs:39-44) — channel send errors are dropped for that subscriber, `getScanState` polling stays authoritative (comment :33-34).
- Command mapping (commands.rs): every command delegates to diskwizard-ipc one line deep (`ipr(...)` helper :24-26). Notable non-delegating ones: `get_thumbnail` returns `Option<Value>` = None, honest no-renderer (:181-189); `apply_repair`/`undo_repairs` return typed `not-implemented` (:405-438); `get_undo_log` returns empty Vec (:425-427); `get_driver_status` honest "no kernel driver" (:449-458); `get_app_info` embeds CARGO_PKG_VERSION (:461-469); `validate_destination` does real create-dir/probe/free-space checks in the shell (:472-518); `pick_directory` → None (rfd conflicts with tauri 2.13 webkit2gtk on Linux, comment :520-524); `get_health` is a legacy-shape adapter mapping SmartData → DiskHealth fields incl. per-attribute status derived only from ids 5/197/198 (:330-394).
- Architecture rule enforced by Cargo.toml: src-tauri depends ONLY on diskwizard-ipc — "diskwizard-core intentionally NOT a direct dependency" (src-tauri/Cargo.toml:16-18).

## 7. Error model end-to-end

core `Error` (error.rs:14-44) → `IpcError` via `From` (ipc/src/lib.rs:64-92), one machine code per variant, engine message preserved verbatim → `AppError` in the shell (src-tauri/src/lib.rs:22-44) → serde-serialized `{kind, code, message, reasonKey}` to the UI. Scan failures carry `FailureInfo { code, reason_key, message }` (dto.rs:101-108; state.rs:971-989 keeps the context + message, AUDIT-QUALITY B-1); recovery item failures carry the same shape per item (results.rs:786-800). The codeset (`device-permission`, `engine-*`, `destination-overlap`, `device-gone`, `scan-not-found`, `scan-not-running`, `session-corrupt`, `session-not-found`, `not-implemented`, `preview-unsupported`, `preview-too-large`, `preview-missing-data`, `destination-invalid`, `destination-unwritable`, `unknown`) matches the TS `ConnectorErrorCode` union by design (comment ipc/src/lib.rs:66-70).

## 8. Cancellation inventory — where it is real, where it is missing

| Surface | Mechanism | Verdict |
| --- | --- | --- |
| Quick scan (core loop) | `ScanControl.cancel: AtomicBool`, checked per record (scan/mod.rs:157-159) | REAL, cooperative; latency bounded by one record read |
| Paused scan + cancel | cancel clears pause atomically (state.rs:424-425; loop condition scan/mod.rs:154) | REAL — pause never traps a cancel |
| Scan between phases | cancel re-checked after walk, before tree build (state.rs:904-907) | REAL |
| Scan sink stall | snapshot-then-send outside lock (state.rs:734-747) | REAL (control immune to slow subscribers) |
| Recovery job | `RecoveryJobHandle.cancel: AtomicBool` checked per item (results.rs:579, :693-695); `cancel_recovery` command stores it (commands.rs:258-262) | REAL, but **per-file granularity only** — a single large file's `read_data` cannot be interrupted mid-stream (no check inside recover/mod.rs:73-149) |
| Preview / queries / sessions | none | N/A (synchronous, fast) |
| Engine `Error::Cancelled` | never constructed by any core path (only defined, error.rs:18; mapped ipc/src/lib.rs:78) | DEAD VARIANT — kept for the boundary contract |
| Volume open / MFT bootstrap / partition walk | no cancellation | MISSING (bounded work, but a slow raw device read cannot be aborted) |

## 9. Windows-API dependence and non-Windows behavior

cfg(windows)-gated core code: `device/raw.rs` (whole file, device/mod.rs:9-10), `smart/win.rs` and `smart/wmi.rs` (smart/mod.rs:26-30). `device/mod.rs` `list_devices()` returns an empty enumeration on non-Windows (mod.rs:240-243). IPC-level Windows paths: `enumerate_physical`'s probe loop (state.rs:79-107), `system_free_bytes`/`list_mount_points`/`open_path` (state.rs:1019-1134), health's `WindowsSmartProviders` (health.rs:13-105 vs the honest empty `run()` :107-118). Everything else — NTFS parsing, scan, classify, signatures, recovery, results/queries, session JSON — is platform-independent and compiled+tested on Linux (default workspace members exclude only src-tauri, Cargo.toml:11). On non-Windows: no physical devices enumerate (honest empty, state.rs:65-66 comment), SMART returns an empty list (health.rs:115-117), mount points empty (state.rs:1110-1113), open_path → not-implemented (state.rs:127-133). The Windows-gated surface is linted for msvc from Linux before push (scripts/dev/check-windows.sh:1-18) and compiled by the Windows CI runners. src-tauri itself cannot build on this Linux host (webkit2gtk; Cargo.toml:7-11) — it is CI-checked only.

## 10. `diskwizard-testkit`

Provides: deterministic seeded NTFS image building — `SeedFile` builder DSL (lib.rs:29-98), `build(files)`/`build_with_recycle_bin`/`build_fragmented_mft` (lib.rs:395-420), `content_bytes(seed, len)` (:120), `ManifestEntry`/`SeededImage` (:100-118), recovered-file classification `RecoveredClass`/`classify_recovered` (:900-917); seed.rs adds `wrap_mbr` (:30), `e2e_specs` (:49), `write_seed(dir)` (:155). Plus the `dw-e2e` binary (src/bin/dw-e2e.rs) — the device-level e2e runner used by Windows CI against real PhysicalDrives (device-e2e.yml:17-29).

**Dependency status: dev-only for product code.** It appears as a dev-dependency of diskwizard-core (crates/diskwizard-core/Cargo.toml:39) and of diskwizard-ipc (crates/diskwizard-ipc/Cargo.toml:24-25). It is a normal dependency ONLY of its own `dw-e2e` bin (dw-e2e.rs imports core, not the reverse) and it depends on core (testkit Cargo.toml). **src-tauri does NOT depend on it** (src-tauri/Cargo.toml deps: tauri/serde/serde_json/thiserror/diskwizard-ipc only). It is a workspace member (built in CI), but no non-test product code path imports it — grep for `diskwizard_testkit` outside tests/dev-deps/bin returns nothing.

## 11. Known gaps / broken things (for Phase 4 wiring)

1. `Error::Cancelled` is dead — no core path emits it (error.rs:18). If Phase 4 wants mid-read cancellation it must add checks.
2. Recovery cancellation is per-file only; `read_data`'s run loop has no cancel hook (recover/mod.rs:125-148).
3. No DB at all — sessions are whole-file JSON `.rsf` reloaded into memory; no incremental checkpoint exists (state.rs:617-624). DB-SURVEY.md's chosen store was never landed.
4. `RecoveryProgressEvent.current_file`/`current_file_progress`/failed_count/skipped_count/verifying/eta are populated as `None`/0 by the bridge (results.rs:894-913, :935-959) — the DTO promises more than the machinery fills.
5. `get_thumbnail` → None, `pick_directory` → None, `apply_repair`/`undo_repairs` → not-implemented, raw-origin tree mode → empty page (commands.rs:181-189, :526-528, :405-438; results.rs:388-394).
6. `scan_id`/`job_id` are `scan-<uuid4>`/`job-<uuid4>` strings (state.rs:361, results.rs:628); node ids are `mft-<record>` (results.rs:76) — no cross-scan uniqueness.
7. Device serial is always `""` in the Device DTO (state.rs:302) — real serials only flow through SMART's model.

## 12. `run_scan` stage machine + progress internals (merged from the archived CORE-STATE sheet, re-verified 2026-12-02 at current line numbers)

`run_scan` (state.rs:808+) implements a four-stage string machine with fixed weights (comment state.rs:851-853):

| Stage | Weight | Entry | What it actually does |
|---|---|---|---|
| `volume-analysis` | 0.04 | thread start (state.rs:825) | wraps device in `OffsetDevice`, `NtfsVolume::open`, stores the open volume on the job for preview/recovery (state.rs:839-848); `bytes_total` set from the real boot sector |
| `quick-index` | 0.80 | state.rs:848 | the real MFT walk via `quick_scan`; every node appended to the job's in-memory structures; progress: `stage_progress = fraction`, `overall = (0.04 + 0.80*fraction).clamp(0, 0.84)`, `bytes_scanned = records_done * 1024` (`record_size_hint` const, state.rs:818/877 — **synthetic, not measured**; snapped to `bytes_total` at walk end), ETA = `(elapsed/fraction)*(1-fraction)` after `elapsed>0.05 && fraction>0.02` |
| `tree-build` | 0.16 | state.rs:910 | `build_paths` + recycle flow + junk-suppressed index rebuild; **no intermediate progress — overall jumps 0.84 → 1.0 at finish** |
| `done` | — | `finish_scan` (state.rs:991+) | sets `completed_at`, final broadcast, auto-saves the `.rsf` session |

Other progress facts (current tree): `badSectorMap` always empty (dto.rs:78; init state.rs:666); `currentPath` = the node's **name**, not a path (state.rs:820 area — the on_node closure); `recoverableDuringScan`/`deviceConnected` hardcoded `true` in defaults; emission cadence = every 128-record engine tick + stage transitions + pause/resume/subscribe + finish. Engine `Stage::Deep`/`deep-walk`/`carve` contract stages are never emitted. `files_found` counts directories too; `data_found_bytes` sums real_size for non-directories. Loaded sessions keep default zeroed progress counters with status `completed` (load_session state.rs:537-547 overwrites status/stage only).

The full 2026-11-30 gap assessment (G1–G22, several since fixed — e.g. the skipped-classification fix landed at 734b0ba, the SMART subsystem landed since) is preserved at **docs/audits/CORE-STATE.md** (historical).
