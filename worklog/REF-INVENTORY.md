# REF-INVENTORY — Exhaustive component inventory of the easeus-drw-research corpus

> Phase-0 reference for the clean-room Rust NTFS-recovery port (DiskWizard).
> Source corpus: `/home/z/my-project/repos/DiskWizard_research` (read-only).
> Method: enumerated from `re-workspace/inventory.{json,csv}` (1,470 rows = 565 PE binaries + 905 data files), cross-checked against `architecture/00-INDEX.md`, the 114 per-binary artifacts, and the family deep-dives. `re-workspace/artifacts/CORRECTIONS.md` was read first; every affected claim below is marked "**corrected by errata #N**" with the corrected version stated.
> Corpus re-verified 2026-12-02 against heicfast/DiskWizard_research @ 0a2f26a (re-upload of easeus-drw-research, same content; the re-upload de-brands file names — EU*→DW*, EaseUS-x64→DiskWizard-x64 — content identical, checksums verified); 213/214 corpus citations resolve (180 by cited path + 33 via that de-branding rename; 1 unresolved: re-workspace/artifacts/CORRECTIONS.md, absent from the re-upload); checksums verified.

**Scope tags** (for the port-matrix triage session):
- **[PORT]** — in current port scope: NTFS engine + loaders/utilities + signatures + grading.
- **[ADJ]** — related/adjacent: reference value for the port but not scheduled (decision for matrix session).
- **[OUT]** — out of scope: repair, cloud, NAS, drivers, imaging, telemetry, i18n, installer.

**Path conventions**: `artifacts/` = `re-workspace/artifacts/`; `reversed/` = `re-workspace/reversed/`; `og/` = `og-codebase/`.

---

## Table of contents

1. [CORRECTIONS.md errata map (read this first)](#1-correctionsmd-errata-map)
2. [Section 1 — The 9 FS scan engines (SearchDLL family)](#2-section-1--the-9-fs-scan-engines)
3. [Section 2 — MOM system + PartitionRecovery .mo modules and DLLs](#3-section-2--mom-system--partitionrecovery-layer)
4. [Section 3 — Main apps + services](#4-section-3--main-apps--services)
5. [Section 4 — Kernel drivers](#5-section-4--kernel-drivers)
6. [Section 5 — Repair chain (Fixo + DRW-native)](#6-section-5--repair-chain)
7. [Section 6 — Config/data formats decoded in the corpus](#7-section-6--configdata-formats)
8. [Section 7 — Viewers, cloud, NAS, telemetry, installer, misc](#8-section-7--viewers-misc)
9. [Section 8 — External runtime families](#9-section-8--external-runtime-families)
10. [Inventory completeness statement](#10-inventory-completeness-statement)

---

## 1. CORRECTIONS.md errata map

`artifacts/CORRECTIONS.md` holds 9 errata (rows 1–8 in the table + row 9 appended after the footer note). Each correction supersedes the original artifact text. Affected inventory entries:

| Erratum | Corrected claim | Affects (inventory entries) |
|---|---|---|
| **#1** | NTFS "resident $DATA cap 0xFFF" is NOT a resident-size cap — the constant belongs to an MSVC `std::string` destructor sequence. **No 0xFFF resident gate exists in the engine.** | NTFSSearchDLL — `artifacts/SearchDLL/ntfs-engine--deep-dive.md` §6 (the "clamp to ≤ 0xFFF at 450-474 region" sentence) |
| **#2** | `FUN_180041970` is the **BASE-RECORD test** (`base_record != 0`), not the in-use bit test. Extension-record skip logic keys on it. | NTFSSearchDLL — `ntfs-engine--deep-dive.md` §3 step 4 and `ntfs-engine-algorithms-v2--deleted-viability.md` §1 (both label it in-use/record_in_use) |
| **#3** | Og follows FAT12 BAD cluster **4087 RAW** (garbage-tolerant continuation) — no canonicalization at the 12-bit boundary. Core canonicalizes deliberately; registered delta, not og behavior. | FATSearchDLL — `fat-engine--deep-dive.md` §3 (chain-walker BAD-cluster parity implied) |
| **#4** | **No** backup-superblock constants (8193, 32768, …) exist in the EXT4SearchDLL decompile — backup-SB claim is kernel-knowledge overreach. Treat as **UNVERIFIED for the engine**. | EXT4SearchDLL — `ext4-engine--deep-dive.md` §2 |
| **#5** | Recount: FileFilter.xml = 8 categories / **1,481** extensions (not 1,489); RawConfig.ini ships **34** toggles (not 37). | FileFilter.xml, RawConfig.ini — `config-files/config-data-reference.md`, `config-files/filtering-priority--config-layer.md` (§2 "1489"), `SearchDLL/rawsearch-carving--deep-dive.md` §4 ("37 toggles"), `DRWUI-exe--main-ui-architecture.md` §4.5 ("1489") |
| **#6** | EXT4 journal salvage gates ONLY on jsb magic `0xC03B3998` + blocktype {3,4}; every block in `[s_first, s_maxlen)` feeds the directory parser — **no commit/revoke handling engine-side**. | EXT4SearchDLL — `ext4-engine--deep-dive.md` §4 (journal-salvage semantics) |
| **#7** | Og viability gate is **strict `0x3ff < size`** (Dec 21208) — files of exactly 1023 bytes take the fast-path with no bitmap check. Any `>=` reading (incl. "size >= 0x3FF" in algorithms-v2 §1) is wrong. | NTFSSearchDLL — `ntfs-engine-algorithms-v2--deleted-viability.md` §1 |
| **#8** | Og does **NO chunk-tree-uuid validation** (name memcmps only); the kernel SB field at +0x60 is `log_root`-adjacent, not a uuid source. | BtrfsSearchDLL — `btrfs-engine--deep-dive.md` §3 |
| **#9** | **EUUserData never reaches the RAW carving engine** (RAWSearchDLL has zero EUUserData references). Sole consumer: DRWUI's `CHKRepairFileSign` (CHK repair chain; read at `%s/EUUserData`, parsed :1005497+, consulted by MatchedFile/NotMatchedFile checker :721520-721680 for repair). Also: `GetRawUserInfoMap` = per-scan **carve-statistics map** (insert-or-increment from ~70 analyser detection paths; cleared at searcher init; read post-scan by DRWUI's report builder) — scan OUTPUT, never scan input. | EUUserData, RAWSearchDLL, DRWUI repair classes — `config-files/userdata-remoteconfig--signature-and-flags.md` §1, `SearchDLL/rawsearch-carving--deep-dive.md` §3 layer 2, `SearchDLL/searchdll-family--architecture.md` §4.3 layer 2, `config-files/config-data-reference.md` (EUUserData "RAW signature DB #2") |

---

## 2. Section 1 — The 9 FS scan engines

Family doc (plugin contract + shared interfaces + dispatch): `artifacts/SearchDLL/searchdll-family--architecture.md`; factory-contract matrix: `artifacts/SearchDLL/engine-matrix--factory-contract-verification.md`; function/class census: `artifacts/SearchDLL/per-engine-function-map.md`. Decompilations: `reversed/ghidra-searchdll/*_decompiled.c` (349K lines total). Binaries at `og/` root (x64), duplicated in `og/BUILDPE/EaseUS-x64/`. PDB family: `E:\DRW\_drw_main\DRWIntelligentScan\bin\Release\x64`.

**Shared plugin contract** (all 9): every engine exports `EUCreate<FS>Searcher` (complete) + `EUCreate<FS>QuickSearcher` (quick); C-style factory fills an interface pointer (`ICompleteFileSystemSearchController` / `IQuickFileSystemSearchController`). Btrfs adds `EUCreateBtrfsComplateSearcher` (vendor typo "Complate" preserved). RAW adds 5 more (below). DRWUI loads all 10 DLLs (incl. legacy `Ext2SearchDLL.dll` string, not shipped) via `FUN_14056c0d0`; FS-code dispatch: 0-2=FAT, 3=NTFS, 4-5=EXT2, 7=exFAT, 8=HFS+, 9=EXT4, 10=ReFS, 13=ZFS, plus a 3rd dispatcher for Btrfs; advanced scan = all full searchers + RAW in parallel (`artifacts/DRWUI-exe--main-ui-architecture.md` §9.2).

### 2.1 NTFSSearchDLL.dll — **[PORT] the flagship engine**

- Binaries: `og/NTFSSearchDLL.dll` (577,256 B, x64; 99 imports, 2 exports). PE copy: `og/BUILDPE/EaseUS-x64/NTFSSearchDLL.dll`.
- Decompilation: `reversed/ghidra-searchdll/NTFSSearchDLL_decompiled.c` (1,931 functions / 62,394 lines).
- Deep-dives: `artifacts/SearchDLL/ntfs-engine--deep-dive.md`, `ntfs-engine-internals.md`, `ntfs-engine-algorithms-v2--deleted-viability.md`; per-binary census `artifacts/per-binary/NTFSSearchDLL.md`; IFileProperties/.rsf tie-in `artifacts/SaveScan/ifileproperties-part1--ntfs-fat-exfat.md`.
- Purpose: complete NTFS structured scan — MFT bootstrap, record walk, deleted-file recovery with bitmap viability scoring; feeds DRWUI's result tree and the .rsf session files.

Behavior surface (a port could target each):
- **Exports/factories**: `EUCreateNTFSSearcher` → `CNTFSSearchController` (0x940 B = 2,368 B, dual vtable: `ICompleteFileSystemSearchController` primary + `IBuildVolumeBitmap` at +0x37 → controller IS the bitmap builder, multiple inheritance); `EUCreateNTFSQuickSearcher` → `CNTFSQuickSearch(Base)`.
- **DBR/geometry parse**: bytes/sector, sectors/cluster, MFT LCN, MFTMirr LCN, record size via clusters-per-record or 10^negative-exponent.
- **$MFT bootstrap** (`FUN_18001a3c0`): first MFT region read into 64 KB buffer; USA/fixup application at every record boundary; `FILE` magic 0x454C4946; **$ATTRIBUTE_LIST (type 0x20) fork** → fragmented-MFT handler `FUN_18001a540` (log string "MFT file record has 0x20 attribute, MFT start sector is %I64d"; source file `mftwith0x20.cpp` in NTFSLib.mo lineage); else `FUN_180041cf0` parses $DATA runlist of MFT record 0.
- **MFT walk** (batch loop `FUN_18001acc0` + walk at ~21120): record size clamp ≥ 0x400; per record: magic → fixup (`FUN_180041bb0` chain: `FUN_180046160` fixup-offset, `FUN_180041a20` apply, `FUN_180041370` USN validate, `FUN_180041290` restore; copy-on-wrap wrapper `FUN_180041cf0`) → corruption check `FUN_180034b20` → base-record test `FUN_180041970` (**corrected by errata #2**: base-record != 0 test, NOT in-use test; extension-record skip keys on it) → `FUN_1800431d0`/`FUN_180006db0` build `CNTFSFileProperties`.
- **Filters**: `flags & 4` skip; `name == NULL` skip; `name[0] == '$'` skip (NTFS metafiles $MFT/$Bitmap/$UsnJrnl…); `flags & 0x10` == 0 → has-data-runs branch (in-use bit maps to props bit 4).
- **Deleted-viability scoring**: for deleted files with `0x3ff < size` (strict — **corrected by errata #7**; 1023-byte files fast-path with no bitmap check), iterate data runs (`FUN_1800340b0` iterator): `sector = cluster × sectorsPerCluster`; `bitmap->Test(sector)` (`FUN_18002c2e0`, plain bit-array with base re-basing at +0x50) or secondary map check (controller +0x40/+0x48 bitmaps, +0x60 virtual); `intact == total` → destroy candidate (all clusters re-allocated); partially-intact kept; per-file readable-extent ratio = the recovery-quality input.
- **Attribute layer**: 0x10 $STANDARD_INFORMATION, 0x20 $ATTRIBUTE_LIST detector (`FUN_1800419e0`), 0x30 $FILE_NAME (`CNTFSFileRecordFileNameAttribute`: names, parent refs, timestamps, DOS+Win32 namespaces), 0x40 $OBJECT_ID, 0x80 $DATA → resident `CResidentNTFSDataRunList` vs non-resident `CNoneResidentNTFSDataRunList` (**no 0xFFF resident cap — corrected by errata #1**).
- **Runlist nibble math** (`FUN_180003440`): header high nibble = length-field width, low nibble = offset-field width; runlists kept/serialized in hex-text form (same model in DRWUI `FUN_1405f5150` .rsf restore — the shared engine↔UI "hex datarun" interface); serializer writes the exact IFileProperties field map consumed by .rsf record 4.
- **Quick vs Complete**: Quick = direct MFT enumeration incl. deleted (fixup-aware), path reconstruction from parent chains, `fastsearch` config gate `GetPrivateProfileIntW(L"search",L"fastsearch",1,…)` (default ON, line 7163); Complete = + `CNTFSBuildVolumeBitmap` volume-bitmap build, $UsnJrnl cross-check (strcmp sites 9070/19761/19868/20282), orphaned-record sweep, attribute-stream assembly, $MFTMirr cross-reference (first-4-records backup at volume midpoint, sites 52032/52102).
- **Robustness/IO**: `CStorageDeviceWithCache` read cache over `IStorageDevice` (file API or `\\.\EPRDTDRV\d\p` EPMNtDrv raw path); cluster-strided MFT reads; 4 KB pages unpacked into record slots; responsive cancel callback per record; interlocked AddRef/Release refcounting (thread-safe for UI async workers); BAAD/'FILE0' corrupted-record family discrimination (`FUN_18002a780`); memory-adaptive batch sizes (GlobalMemoryStatus); Vista+ condition variables via GetProcAddress with pre-Vista fallback.
- RTTI class family (27): CNTFSSearchController, CNTFSQuickSearch(Base), CNTFSBuildVolumeBitmap, CNTFSFileRecordAttribute/-DataRunsAttribute/-FileNameAttribute, CResidentNTFSDataRunList, CNoneResidentNTFSDataRunList, CNTFSFileProperties (×233 vftable refs — dominant class), CMFTInfo (shared_ptr), CSearchedNTFSPartitionInfo, CFileNode/CFileSystemNode, CStorageDeviceWithCache, IStorageDevice.

### 2.2 FATSearchDLL.dll — FAT12/16/32 engine **[ADJ]**

- `og/FATSearchDLL.dll` (x64); `reversed/ghidra-searchdll/FATSearchDLL_decompiled.c` (1,265 fns / 64,658 lines). Deep-dive: `artifacts/SearchDLL/fat-engine--deep-dive.md` (+`fat-exfat-engine-internals.md`, `fat-exfat-engine-algorithms-v2.md`).
- Exports: `EUCreateFATSearcher` / `EUCreateFATQuickSearcher`.
- Behavior surface: `CFATQuickSearch` (0x1C0 B, 0x200 sector staging buffer) + nested threaded `CFATQuickSearchWorker` (13-param ctor; per-worker threading); polymorphic FAT-table chain readers `CFAT12Table`/`CFAT16Table`/`CFAT32Table` (+`IRealFATTable`); type detection via OEM label `_strnicmp(bootsector+0x36, "FAT16   ")` (0x36 FAT12/16, 0x52 FAT32); tolerant EOC masks (0x0FFFFFF8 family incl. 0x0FFFFFF0 BIOS forms, 0x07FFFFF8 secondary); deleted 8.3 entries first byte 0xE5 kept at 6 sites with 64 KB (`< 0x10000` clusters) chain-length guard; LFN 0x40 last-entry flag + 0x0F attribute reassembly, checksum-verified vs 8.3 alias; directory recursion `FUN_18000b430`/`FUN_180008d50`; `Fat32CalcPartition` geometry/capacity validator (×39 refs); two-FAT-table handling; stackstring obfuscation + runtime function linking (capa). **Errata #3**: og follows FAT12 BAD cluster 4087 RAW — no canonicalization at the 12-bit boundary (core canonicalizes deliberately; registered port delta, not og behavior).

### 2.3 exFATSearchDLL.dll — exFAT engine **[ADJ]**

- `og/exFATSearchDLL.dll` (x64); `reversed/ghidra-searchdll/exFATSearchDLL_decompiled.c` (1,299 fns / 58,043 lines). Deep-dive: `artifacts/SearchDLL/exfat-engine--deep-dive.md`.
- Exports: `EUCreateEXFATSearcher` / `EUCreateEXFATQuickSearcher` (→ `CExFatQuickSearch`, 0x8E0 B — largest quick-searcher; embeds allocation-bitmap builder).
- Behavior surface: dentry model — Volume Label 0x83, Allocation Bitmap 0x81/0x82, Up-case Table, File 0x85 + Stream Extension 0xC0 + File Name 0xC1 triplets (parser state machine pairs Stream+Name, computes runs from `CExFatDataRunList`); `NoFatChain` contiguous-run support; deleted = invalid-flag dentries still paired when both fragments survive; `CQuickSearchAndBuildBitmap` shared base (builds volume bitmap while walking dentries); **NTFS-class reuse**: `CNTFSFileProperties`/`CNTFSFileRecordDataRunsAttribute` (extent model shared with NTFS engine — direct port-relevant precedent); `CExFatVolumeAnalyer` [sic]; embedded tinyxml2 (only engine with XML parser — TiXml ×25 refs); capa: XOR encode, FNV-1a hash, "parse credit card information" (capa false positive on carving-scan loop).

### 2.4 EXT4SearchDLL.dll — ext2/3/4 engine **[ADJ]**

- `og/EXT4SearchDLL.dll` (x64); `reversed/ghidra-searchdll/EXT4SearchDLL_decompiled.c` (475 fns / 18,071 lines). Deep-dive: `artifacts/SearchDLL/ext4-engine--deep-dive.md` (+`ext4-hfs-engine-algorithms-v2.md`, `remaining-engines--ext4-hfs-refs-btrfs-zfs.md`).
- Exports: `EUCreateEXT2Searcher`/`EUCreateEXT2QuickSearcher` + `EUCreateEXT4Searcher`/`EUCreateEXT4QuickSearcher` (one family covers ext2/3/4; DRWUI FS codes 4-5 and 9).
- Behavior surface: superblock magic 0xEF53 at 0x438 (line 3222); group descriptors → inode tables → **extents** (`CExt4DataRunList` extent-header/idx/leaf; ext3 fallback = indirect blocks) → dir entries (linear + htree); **`CEXT4CatchBufferDeviceProxy`** bad-sector resilience (geometry-strided reads; on failure fresh 0xE00 buffer, retry with 0x400 = 1 KB-backtrack shifted window — the "skip bad sectors to salvage" behavior); reused `CResidentNTFSDataRunList`/`CNoneResidentNTFSDataRunList`; `CEXT4QuickSearch`/`CEXT4CompleteSearch`. **Errata #4**: backup-SB positions (8193, 32768…) NOT in the decompile — UNVERIFIED for the engine. **Errata #6**: journal handling gates ONLY on jsb magic 0xC03B3998 + blocktype {3,4}; every block in [s_first, s_maxlen) feeds the directory parser; no commit/revoke semantics engine-side (journal commit/descriptor claims corrected).

### 2.5 HFSPlusSearchDLL.dll — HFS+/HFSX engine **[ADJ]**

- `og/HFSPlusSearchDLL.dll` (x64); `reversed/ghidra-searchdll/HFSPlusSearchDLL_decompiled.c` (665 fns / 22,304 lines). Deep-dive: `artifacts/SearchDLL/hfsplus-engine--deep-dive.md`.
- Exports: `EUCreateHFSSearcher` / `EUCreateHFSQuickSearcher`.
- Behavior surface: volume-signature validation (FUN @9990-10020, byte-exact): sig ∈ {0x482B "H+", 0x4858 "HX" HFSX} AND blockSize % 512 == 0 AND version < 0x11 AND allocFile/extentsFile block counts ≤ totalBlocks; B-tree machinery = in-binary `hfspluslib` port (source tree recoverable: volume/btree/btnode/btreeoption/catalog/extents/attribute/journal/rawfile): `CHFSPlusCatalog` (Catalog B-tree, cnid parent chains), `CHFSPlusExtents` (Extents Overflow B-tree, >8-extent forks), `CHFSPlusAttribute` (Attributes B-tree, decmpfs), `CHFSPlusFileCache` + `CHFSPlusRawfile` (journal-aware fork reader); deleted-HFS+ handling: catalog records overwritten on delete → orphaned-cnid sweeps + RAW carving; dual-fork model (resource+data forks); `CPartitionVirtualVolumeDevice` (lost-partition virtual volume — most exercised here); controller dual-vtable with `IDirecotryTreeBuilder` [sic]/DetourDirectoryTree; error family 0x5017900000002-style; reused `CResidentNTFSDataRunList`. Parallel hfspluslib copy statically linked in DRWUI (§9.1 of DRWUI artifact).

### 2.6 ReFSSearchDLL.dll — ReFS engine **[ADJ]**

- `og/ReFSSearchDLL.dll` (x64); `reversed/ghidra-searchdll/ReFSSearchDLL_decompiled.c` (629 fns / 20,270 lines). Deep-dive: `artifacts/SearchDLL/refs-engine--deep-dive.md` (+`refs-btrfs-zfs-engine-algorithms-v2.md`).
- Exports: `EUCreateReFSSearcher` / `EUCreateReFSQuickSearcher` (quick class itself function-named `RefsQuickSearchFiles`, vftable installed at @72).
- Behavior surface: ReFS 1.x/2.x metadata = system identity dirs (0x0-0x5) + MSB self-describing B-trees; 32-byte object IDs (2×16-byte hash halves) → directory/parent resolution; block-interval runlists via `CReFSDataRunList`; **`CRefsResidentDataRunList`** — the only per-FS runlist class DRWUI re-materializes by name in the .rsf deserializer (ReFS sessions carry resident dataruns); OS-version gating (ReFS read-gated on client Windows; version → metadata layout); class census 39 classes (Refs* dominant: RefsFileProperties, RefsBaseDataImpl, RefsNodeRecord, RefsCheckPoint). Pairs with `RefsFileSystemAnalyser.mo` (42K lines — partition-side ReFS code is 2× the engine; shared parsing model, see §3).

### 2.7 BtrfsSearchDLL.dll — Btrfs engine **[ADJ]**

- `og/BtrfsSearchDLL.dll` (x64); `reversed/ghidra-searchdll/BtrfsSearchDLL_decompiled.c` (452 fns / 18,626 lines). Deep-dive: `artifacts/SearchDLL/btrfs-engine--deep-dive.md`.
- Exports: `EUCreateBtrfsSearcher`, `EUCreateBtrfsQuickSearcher`, `EUCreateBtrfsComplateSearcher` [sic].
- Behavior surface: superblock at 0x10000 (magic `_BHRfS_M`) + mirror probing (0x40000/0x4000000/…); chunk tree logical↔physical mapping (must translate through chunk map); root tree → per-**subvolume** FS trees (DRWUI `CBtrfsQuickTreeBuilder` renders subvolume roots); CoW leaf walking (inode_item, dir_item, dir_index, extent_item refs); zlib inflate/deflate + adler32 + crc32c capabilities (compressed extents; csum tree; deflate for repair/rewrite paths); RC4 PRGA capability (flagged "?" — proprietary container extension or anti-tamper); reused NTFS runlist classes; `CBtrfsFileProerties` [sic], `CBtrfsNoResidentDataRunList`, `CSearchedBtrfsPartitionInfo`. **Errata #8**: NO chunk-tree-uuid validation (name memcmps only; kernel SB field +0x60 is log_root-adjacent, not a uuid source).

### 2.8 ZfsSearchDLL.dll — ZFS engine **[ADJ]**

- `og/ZfsSearchDLL.dll` (x64, CONSOLE subsystem); `reversed/ghidra-searchdll/ZfsSearchDLL_decompiled.c` (981 fns / 45,364 lines). Deep-dive: `artifacts/SearchDLL/zfs-engine--deep-dive.md` (+`zfs-vdev--mftmirr--calcpartition.md`).
- Exports: `EUCreateZFSSearcher` / `EUCreateZFSQuickSearcher` (DRWUI FS code 13).
- Behavior surface: **vdev label scan** (4 labels × 128 KB front/back per vdev); **uberblock magic 0x00BAB10C** at 4 verified sites (15049/32321/32365/35244), 0x80-byte uberblock ring stride; **txg ordering** — selects highest-transaction-g valid uberblock (dead-pool import logic); uberblock → MOS → DMU object walk (DSL dirs/child maps, ZAP objects); `CStreamBase` stream abstraction (block-pointer following, gang blocks, indirect blocks, checksum-aware reads; lzjb/gzip decompression); per-dataset snapshot roots surfaced from the DSL tree; pool probing with retries/backoff (capa delay-execution polling); `CZfsQuickSearch`/`CZfsSearchController`, `ZfsDataRunlist`.

### 2.9 RAWSearchDLL.dll — signature carving engine **[PORT — signatures]**

- `og/RAWSearchDLL.dll` (x64); `reversed/ghidra-searchdll/RAWSearchDLL_decompiled.c` (1,921 fns / 80,614 lines). Deep-dives: `artifacts/SearchDLL/rawsearch-carving--deep-dive.md`, `rawsearchdll--analyser-registry-census.md`, `raw-dual-registry--u16-magic-keys.md`, `analyser-granular-batch1--pst-rar-mkv-heic.md`, `rawsearchdll--zip-analyser-carving.md`, six family docs (`rawsearchdll--family-{bruteforce,rawspeed,xjq,brance,filegen,special}.md`).
- Exports (6): `EUCreateRAWSearcher` (→ `CRAWSearchController`, 0x160 B lean controller), `EUCreateRAWSearcherForCellTest` (static once-init construction + `CRawFileCellTestStorageDevice` test harness — in-house unit-test scaffolding shipped in product), `EUGetAnalyserList`, `EUGetAnalyserMap`, `EUGetAnalyserMultimap`, `GetRawUserInfoMap`.
- Behavior surface:
  - **Registry**: `std::map<u32 fourcc, Analyser*>` RB-tree (insert `FUN_18000acf0`, rebalance `FUN_18000ad50`, construction at 1560-1700 + 1690-4195 static initializer); verified keys incl. JPEG 0xFFD8FFE0/E1/DB/EE, %PDF 0x46445025, TIFF byte-order family (0x2a004d4d/0x2a4949/0x554949/0x4f524949), PNG 0x474e5089, Rar! 0x21726152, ZIP PK\x03\x04 0x04034b50, BZh1 (DMG), FUJI/IIRO/IIRS/MMOR (ORF), FOVb (X3F), OggS, .RMF, MXF 0x342b0e06, ASF 0x75b22630, SQLi (SQLite), AC10 (DWG), CPT7/8/9, MSCF/mscf, EBML, ITSF (CHM), D0CF11E0 (OLE), FORM, RIFF — 70 u32 keys total + **second u16 first-2-bytes registry (39 keys**: BM, MM, %!, FL, 1F8B, <h/<H/<!, MPEG sync families 0xFFF1-0xFFFF/0xFFE2-0xFFE7, MS, ID…).
  - **Analyser census**: 106 instantiated classes / 182 RTTI types / 488 vftable refs, in generations: first-gen `File*Analyser` (46 — JPG, PNG, ZIP, PST, PSD, PDF, SWF, TTF, WPD, WMF, EMF, ICO, HLP, CHM, CAB, OLE, MDB, MNY, SIT, 3DS, 3GP, AU, BMP, CRW, DMG, FCPEVENT, FLV, GZ, HTM, LZH, MKV, MID, MP3, MPG, MRW, ONE, PSP, RAR, RIFF, RM_RMVB, RTF, SVG, TAR, TIF…), `BruteForce::*` (24 — frame-sync walkers to EOF: JpegAnalyzer, PdfAnalyzer, TiffAnalyzer, CAsfAnalyser, CAPEAnalyser, CDWGAnalyser, CGifAnalyser, CADTS…), `RawSpeed::*` (20 — naming homage to the open-source RawSpeed; includes non-RawSpeed formats: HTML, OneNote, MDB, Dbx, New3DS, TAR), `xjq::*` (8 — HEIC/JP2/M1V/MOBI; developer initials), `Brance::*` (22 — DMG, X3F, OGG, RM_RMVB, MXF, RIFF, SVG, FLV, CRW, LZH, OfficeTagFromXML; another developer handle), standalone modern (AEP, CHFP, CHIK, COSP, CPOS, CGPX, CVCF, C7ZIP, AAC, AIF, Ogg), infrastructure (`IRawFileAnalyser`, `ISpecialRawFileAnalyser`, `CRawFileInfo`, `CZeroEndRawFileInfo`, `CNeedRawMgr`, `CRAWSearchController`, `CJsonObject`/neb JSON, tinyxml2).
  - **Two-generation fallback chains**: node (0x18 B) → modern analyser → legacy `File*Analyser` fallback (two independent validators must both fail before discarding a candidate); multimap projection resolves magic collisions (4 JPG magics; TIFF II* claimed by TIFF + camera-RAW chains).
  - **Signature data source**: `raw_signs.json` (139 extensions; 46 with tail signs) loaded at init via `std::ifstream` + **hand-rolled istream JSON tokenizer** (`FUN_180021460/21380` — NOT tinyxml2/CJsonObject, which serve other configs; correction recorded in the carving doc itself); per-ext `{header: signs[off,hex,confidence], tail, min, max}`; header+tail+size-gate confidence combination ranks overlapping carves (e.g. ifo "0,44564456,0.96"); JSON drives formats WITHOUT dedicated C++ analysers (itc2, prproj, nes, rpgmvo, apk, blp, resw…).
  - **Per-extension runtime gate**: `config/RawConfig.ini` — **34 toggles (corrected by errata #5)** — loaded at 13133; maps 1:1 onto standalone analyser classes (HFP/DRP/HIK/OSP/WFP = video-editor project files).
  - **Structural end-of-file computation** (the difference between a signature hit and a recoverable file with size): PDF `%PDF-x.y` version grammar; JPEG marker walk + SOF0 0xC0 dimension checks with 8-bit precision; ZIP central-directory walk (index-first carving, PK0304/0102/0506 anchors, sector-aligned zero-padding extension, 5.24 MB cap, 0xd indexless marker); PST node b-tree; brute-force namespace walks to EOF.
  - **Scan integration**: registered LAST in advanced-scan engine list (gated by DRWUI setting +0x60); receives `std::function<string(string,string)>` naming/filter callback via vtable+0x48 (carved-file naming policy lives in the UI); results → `IRawDirectoryTreeBuilder` → LostTreeModel/LostTableModel "Other deleted files" views; reads via the same `CStorageDeviceWithCache` volume IO as FS engines.
  - **`GetRawUserInfoMap`**: per-extension user-preference table **+ per-scan carve-statistics map (insert-or-increment from ~70 analyser detection paths, FUN_18000ed00 :11376-11525; cleared at every searcher init FUN_18000beb0 :9044-9051; read one-way post-scan by DRWUI's "Trigger_Raw"/"FileSystem" report builder)** — scan OUTPUT, never scan input. **EUUserData is NOT consumed by this engine at all (corrected by errata #9)** — RAWSearchDLL has zero EUUserData references.

---

## 3. Section 2 — MOM system + PartitionRecovery layer

Master docs: `artifacts/PartitionRecovery/mom-module-system--architecture.md` (runtime + loading contract, decoded line-cited), `mo-module-map.md` (all 30 .mo roles), `pending-operation-engine.md` (EPM-shared op engine), `mom-modules--ui-bridge-and-dependency-matrix.md` (bridge + imports + coupling). Per-module docs: `artifacts/MOM-modules/<Name>.md` ×30 + `module-internals-wave2--ldm-reglib-ctbfile.md`. Decompilations: `reversed/ghidra-mo/` (30 modules, 689K lines) + `reversed/ghidra-partition/` (19 DLLs, 1.17M lines) + ci-multitool partition batch. Binaries: `og/PartitionRecovery/` (54 PEs: 30 .mo + 19 product DLLs/EXEs + eprdtdrv.sys + eprdtdrv_win7older.sys + external Qt5Core/zlib×2). PDB family: `I:\_drw_main\PartitionRecovery\Output\Release_x64`; shared lineage with EPM (`T:/source/repos/_EPM_main/…`).

### 3.0 The MOM module system (architecture — how modules load) **[PORT-relevant: loader semantics]**

- `.mo` files are PE DLLs (renamed extension) loaded by name: `FUN_1800017f0("DeviceManager")` → `FUN_180001d50` appends '.', 'm', 'o' → `LoadLibraryA("Device.mo")` → `GetProcAddress(h, "GetModule")` (REQUIRED export, line 571) → `GetModule(HMODULE)` self-registers; failure → FreeLibrary. `CreateObject` (GetProcAddress @11162) = per-class factory. Lazy, singleton-cached, on-demand.
- Object model: `CModuleImpl<TModule>`, `CMomObject`/IObject (AddRef/Release/QueryInterface), `CMomEventObject`, `CMomStackObject`, `CMomAggObject` (aggregation/XPCOM-style tearoffs), `CMomCloneObject`, ConstructFunction/FunctorObject/FunctorBindObject (late binding), `CErrorObject(+Impl)` — an in-house COM/XPCOM.
- **Two coupling styles**: 26 of 31 modules are factory plugins (export `GetModule`; hosts also export `CreateObject`/`FreeModule`/`CanUnloadNow`); 5 are link-time shared libs with NO factory — CallbackOperator.mo (29 mangled exports), DeviceAdapter.mo (76), Log.mo (37), Fixup.mo (36), **NTFSLib.mo (310 exports — the entire NTFS format library surface as a plain C++ DLL in .mo clothing)**; Mom.mo/Common.mo export only the IObject family (10). Import-graph DAG rooted at Log.mo (15+ importers) + CallbackOperator.mo (8); NTFSLib.mo imported by 5.
- **Engine→UI bridge**: `CMessageProxy` singleton (MI: QObject + INotifyObserver, thread-safe lazy init) ← engine threads call observer slot (int msg, void* data, int& ret) → static shim constructs stack `CMessageSend` envelope (24 B) → thread-affinity probe (`QThread::currentThread() == app thread`) selects direct vs queued marshaling `connect(..., "2dispatch(int,void*,int&)", ..., "2doDispatchMessage(...)")` → hub slot → 15 UI subscriber classes. Symmetric disconnect before destruction.
- Host DLLs are modules too: PartitionRecovery.dll (59 IObject-family exports), MainModule.dll (268 mangled operation symbols), RecoveryModule (path resolution tries exe_dir then exe_dir\PartitionRecovery), ToolsModule, UILogic, CloneModule.
- Note: inventory has exactly **30 .mo files**; the ui-bridge matrix counts "31 .mo + 6 hosts = 37 binaries" — the 31st MOM module is `GetDriverInfo.dll` (a TB-MOM module in .dll clothing, see §3.2), which reconciles 30 .mo + GetDriverInfo + 6 hosts = 37.

### 3.1 The 30 .mo modules (role table; decompilation + per-module doc paths)

| Module | Fns / lines | Role + behavior surface | Scope |
|---|---|---|---|
| Mom.mo | 331 | MOM runtime core: CMomModule, IAggObject/IModule/IErrorObject aggregation, functors, error objects | [ADJ] |
| Common.mo | 617 | shared config: CConfig/CConfigSection INI-style, ICommonModule | [ADJ] |
| Config.mo | 605 | config service (IConfig) | [ADJ] |
| Thread.mo | 342 | threading kit: CThread, CMutex, CEvent, CCriticalSection, CTimer, CSyncObjectImpl | [ADJ] |
| Error.mo | 282 | error objects/propagation | [ADJ] |
| Log.mo | 139 | logging service (15+ importers — universal layer, link-time) | [ADJ] |
| RegLib.mo | 302 | **Windows registry HIVE parser**: Hive/Key/Node/BigData/FastLeaf/HashLeaf/Indirect/IndxLeaf — offline SYSTEM/SOFTWARE hives (FVE keys, installed-OS detection, profile locations); wave2 doc: hive read **+ WRITE engine** | [ADJ] |
| CallbackOperator.mo | 110 | event/callback plumbing (the event contract, 8 importers, link-time) | [ADJ] |
| CheckVersion.mo | 539 | CheckVersion, DiskContainer, FindPartitionPredicatorI, **IsWindowsServerInstalled** — locates Windows installs across partitions (OS-aware recovery) | [ADJ] |
| Device.mo | 3,474 / 68,987 | device layer: CDiskEnumerator, CDiskDriveLayoutReadWriter (raw layout R/W), CDiskStorageDeviceBuilder, CStorageDisk(Object), CStorageJob, BitLockerManager; opens `\\.\EPRDTDRV\...` raw path | [ADJ] |
| DeviceManager.mo | 3,428 / 70,679 | enumeration, hot-plug notify, WMI queries; CPartitionManager(+GPT), CPartitionBootInfo, CUpdateGptSystemBootPartition, **CTbFile** (TB-scale disk-image file abstraction), CBaseReg | [ADJ] |
| DeviceAdapter.mo | 126 | adapter layer: CDiskDevice/CPartitionDevice bridging IBlockDevice/IDiskGeometry/IDiskDeviceType (link-time, 76 exports) | [ADJ] |
| Partition.mo | 2,179 / 38,246 | partition tables: CMBR, CExtendMBR (extended chains), CPartitionEntry{,GPT}+iterators, CFileSystemPartition, CRangeDevice, CDiskDeviceType | [ADJ] |
| LdmManager.mo | 3,622 / 91,475 | **Windows dynamic disks (LDM)**: DmrpDisk/Module/Notify/Volume, Disk_EP_Cache, EditLdm2* (MoveResizeVol/UpdateLdmData — LDM database editing), DummyVolume; spanned/striped/mirrored/RAID-5; wave2 doc: **VMDB/TOCBLOCK parser** | [ADJ] |
| PartitionRecoveryD.mo | 1,571 / 28,463 | **deep-scan block parsers**: CBlockParseWin32/CBlockParserLinux/CExFatBlockParser/CExtXBlockParser/**CFatxBlockParser (Xbox FATX)**/CFAT12/16/32Table, BitlockerParser, CGeneratorSetCompleteSearch | [ADJ] |
| FileSystem.mo | 547 / 17,658 | FS abstraction: CFATFS+CFATDBR, CExFatFs/Partition, CExt2FS/CExt4FS + File/Partition | [ADJ] |
| FileSystemCheck.mo | 419 / 9,964 | FS validation: CCheckFAT, **CCheckNTFSVolume**, CFatChain, CFileAllocationTable, CNtfsVolume (pairs with RawFixer.dll) | [ADJ] |
| FileSystemAnalyser.mo | 265 | analyser base: CFileSystemAnalyser + module factory | [ADJ] |
| **NTFSFileSystemAnalyser.mo** | 325 / 6,698 | `CNTFSVolumeAnalyser` ×5 — NTFS volume recognition/assessment (IFSAnalyser impl for NTFS; scans a found partition, reconstructs file tree for partition-recovery verdicts) | [ADJ — NTFS-relevant] |
| FATFileSystemAnalyser.mo | 322 | FAT volume analyser | [ADJ] |
| ExFatFileSystemAnalyser.mo | 310 | exFAT volume analyser | [ADJ] |
| ExtFileSystemAnalyser.mo | 297 | ext2/3/4 volume analyser | [ADJ] |
| RefsFileSystemAnalyser.mo | 1,752 / 42,013 | **ReFS internals** (54 classes): CRefsAnalyze, CRefsAllocatorMgr, CRefsBasicMsbProc/CRefsChildMsbProc/CRefsChildMsbDupProc (MSB metadata switch blocks), CRefsBitmapProc, CRefsBlockRefTableProc, CRefsCheckPointBlock, CRefsAppDataRunItem, CDiskIoProc, RefsMSTreeHeaderDesc | [ADJ] |
| **NTFSLib.mo** | 832 / 25,791 | **NTFS on-disk structure library** (PartitionRecovery monorepo copy — separate from NTFSSearchDLL's engine copy): CNtfsMFT, CNtfsMultiFileRecord, CMultiRecordWrapper, CAttributeBase/I, CNoresidentAttribute, CExtendMFT, CHardDriveIO(Setting), ChunkCacheImplPiece; sources: extendmft.cpp, mftwith0x20.cpp, ntfslib.cpp, ntfsmft.cpp, recordattributerw.cpp; **310 link-time exports**; device path `\\?\GLOBALROOT\Device\Harddisk%d\Partition%d` | [ADJ — NTFS-relevant] |
| **NTFSUtil.mo** | 2,871 / 132,414 | **NTFS utility layer over NTFSLib** (file paths, attribute walking): CClusterAllocator, CFatTableProc, CFatVirtual{View,BaseItem,DirItem,FileItem} (virtual FS views over damaged disks), CFirstVolumeMergeDeal, NTFS resize/merge machinery (CNTFS2FATWorkFlow, CResizeMoveAlgorithm, resizemovebyrebuildingbitmap.cpp, new/oldvolumeresizemovedeal, ntfscopy.cpp, ntfsmenu…, decompress.cpp, attributeparser.cpp, ntfsalign.cpp) — the EPM format/resize engine shared into DRW | [ADJ — NTFS-relevant] |
| FatLib.mo | 311 | FAT library: CFileAllocateTable, CDirectoryEntry (+interfaces) | [ADJ] |
| FatFormat.mo | 238 | CFatFormat — FAT formatting (WinPE media prep) | [OUT] |
| EFIBoot.mo | 189 / 6,018 | CEFIBoot(+I) — EFI System Partition handling | [OUT] |
| Fixup.mo | 243 | boot fixup: CBcd, CEFIFirstBcd — BCD repair/editing post-recovery (link-time, 36 exports) | [OUT] |
| bitlockerhelp.mo | 1,239 / 34,879 | CBitlockerHelpModule(+I) — BitLocker structures + FVEK parsing (pairs with BitLockerLib.dll) | [OUT] |

### 3.2 PartitionRecovery host DLLs + helpers

| Binary | Role + behavior surface | Scope |
|---|---|---|
| PartitionRecovery.dll | engine host + device model (59 IObject-family exports: CPartitionDevice, IDiskDevice, IObject, IPartitionDevice, IStorageDevice, CCallBackOperate, CLogWriter, CLogInBootICE); loads .mo modules on demand | [ADJ] |
| MainModule.dll | **partition-editing engine (EPM-shared)**, 153 RTTI classes: CBaseOperation→CCreate/ CDeletePartitionPendingOperation/CMergePartition/ CMoveResize/CGPTToMBR(+Composite,+Pending)/CMBRToGPT/CConvertPrimaryLogical/CBitlockerTurnOff/CCopyDisk(CopyPartition)Pending/CRepartitionPending; COperationManager(+Iterator) transaction queue (apply/undo); CPendingOperationCommon(Ex)/Composition; CCreatePendingOperationDynamic/CMoveResizePendingOperationDynamic; BCD surgery CBcdAccess/CBcdBootProc/CBcdEditProc/CMBRGPTBcdProc/CGenUEFISystemFile/CGenBIOSSystemFile; CAccessControlList/CAccessEntry/CFileDaclProc (NTFS ACL preservation); CDevNotifyManager/Wnd (WM_DEVICECHANGE) | [ADJ] (see pending-operation-engine.md for the full 40+ op vocabulary: create/delete/layout/attributes/FS-convert/MBR↔GPT/copy-clone/wipe/RAID-5 repair/CRepairRaid5/boot) |
| RecoveryModule.dll | recovery-scenario driver / scan orchestration for lost partitions (same object model; loads at exe_dir or exe_dir\PartitionRecovery) | [ADJ] |
| ToolsModule.dll | toolbox host (2.5 MB, 17,876 fns): WinPE media building, burning, imaging; links PE_Tools, Burn.dll, libvmdk | [OUT — imaging] |
| UILogic.dll | partition-list presentation + operation confirmations for the UI | [ADJ] |
| CloneModule.dll | disk-clone host (epmlogic: devio.cpp, iso9660.cpp, peandbcdproc, peandiniproc, preospeandbcdproc) | [OUT — imaging] |
| **RawFixer.dll** | **pre-scan transactional FS repair** (3,446 fns / 86,575 lines; `i:\_drw_main\partitionrecovery\rawfixer\`; rawfixer/ntfsfixer/fatfixer/exfatfixer/rawfixerlog/rawinfocollector). Complete method inventory: **NTFSFixer**: CheckDBR, CheckMFT, CheckSector, FixByScanSector, FixDBR, FixFromDBR, IsValidRootDir, UpdateDBR, Undo; **FATFixer**: CheckBackupDBR, CheckCluster, CheckDBR, CheckFatTable, CheckRootDir, CheckSector, FixByScanSector, FixFromDBR, IsValidDBR, UpdateDBR, Undo; **ExFATFixer**: CheckDBR, CheckMustBeZero, CheckRoot, CheckSector, ChecksumDBR (exFAT CRC32 boot-sector self-checksum — only fixer with one), CopySectors, FixByScanSector, FixDBR, FixFromDBR, ReadCluster, TryFixFromSectorsPerCluster, UpdateDBR. RawInfoCollector gathers geometry + candidate boot sectors. Async progress via Concurrency::message<uint64>. Every fixer implements Undo (transactional). Repairs FS metadata enough for the structured scan (NTFS engine) to proceed — the component that keeps volumes out of pure-RAW-carving fallback. Docs: `rawfixer-fs-repair.md`, `rawfixer-v2--method-inventory.md` | [ADJ — feeds the NTFS engine] |
| **BitLockerLib.dll** | full BitLocker stack (2,320 fns / 83,772 lines, namespace bitlocker::): GetBitLockerStatus/fve_status_t, ParserBitLocker ("-FVE-FS-" OEM signature), GetVolumeIdentifier, GetProtectors(type)/Count, GetAutoUnlockKey (pairs w/ DRWService pipe), PSUnlockBitLocker (`Unlock-BitLocker -MountPoint`), legacy manage-bde fallback, GetFullVolumeEncryptionKey/SetProcessProtectorKey(FromBEK), GenerateKeys/Encryption/Decryption/CancelEncryption, BuildMetadataEOWInformation (×20 — authors FVE metadata), WriteRawData/ReadRawData, UnlockVolumeAndRefresh/Lock/IsLocked/IsEncrypted; custom 8-round word-mixing stretch in the recovery-password KDF; OpenSSL EVP aes_{128,256}_xts for content | [OUT — BitLocker] |
| Boot.dll | boot module: boot-sector handling (843 fns; EFIBoot entries, BCD lineage) | [OUT] |
| BootDriver.dll | **misleading name — user-mode MOM module** CBootDriver: builds bootable WinPE media (BootType/nDriver, CBurnBootCD IMAPI2 chain, urls.ini/UIConfig.ini; `.iso`/`.ini` assets) | [OUT — imaging] |
| Win32Bcd.dll | BCD editor (996 fns) — Windows Boot Configuration Data editing | [OUT] |
| GetDriverInfo.dll | TB-MOM module (naming trap: drive-LETTER topology, not kernel drivers; user-mode side of EPMNtDrv contract, 207 fns) — the "31st" MOM module | [ADJ] |
| libvmdk.dll | VMware VMDK disk access (libvmdk-derived, customized; capa Luhn false-positive on VMDK checksum loop documented) | [OUT — imaging] |
| peformat.dll | partition/format helpers (207 fns) | [ADJ] |
| Logger.dll | PR logging (498 fns) | [ADJ] |
| Burn.dll | IMAPI2 disc writer + real-time streaming burn mode, multi-session append (`burn--imapi2-disc-writer.md`) | [OUT — imaging] |
| WinChkdsk.exe | chkdsk launcher/monitor wrapper (legacy_mod winchkdsk) | [OUT] |
| AutoUpdate.dll | update checker (forwarder-aware api-ms resolution) | [OUT] |
| setupdrvx64.exe | installs EPMNtDrv drivers (x64) | [OUT — installer] |

---

## 4. Section 3 — Main apps + services

| Component | Corpus | Purpose + behavior surface | Scope |
|---|---|---|---|
| **DRW.exe** (DRWLoader) | `og/DRW.exe`; `artifacts/DRW-exe--launcher.md`; `reversed/ghidra-core/DRW_decompiled.c` (174 fns) | Thin crash-supervisor (NOT the app): 2 MB named file-mapping shared log `DRW_{1E956C11-…}` + mutex `DRWLOG_{1BFCF65F-…}`; 5 s log-flusher duty; crash events `DRW_Crash_{FC1A0E29-…}` / `DRW_Memory_Crash_{c3d61a40-…}`; supervises DRWUI (restart loop with `1 < restartCount` guard); telemetry JSON `{"Elapsed":"%I64d","Error":"%d","Result":"%s"}`; on crash launches DRWReport with 3-element vector {"Loader","Loader_Exit",JSON}; language via HKLM\SOFTWARE\EASEUS\DRW\Language + Chinese/Deutsch/Japanese.dll fallbacks; version.ini channelName; startTS env var | [ADJ — process model] |
| **DRWUI.exe** | `og/DRWUI.exe` (30.2 MB Qt5); `artifacts/DRWUI-exe--main-ui-architecture.md`, `DRWUI-exe--thread-architecture.md` (45 threads), `DRWUI-subsystems--assistant-grading-preview.md`, UIUX/ 34 docs, `25-connect-wiring-graph.md` (722 connect sites); `reversed/ghidra-drwui/DRWUI_decompiled.c` (119,182 fns / 2.38M lines) | THE product. 1,073 RTTI classes, 126 windows, 28 controllers. **Port-relevant behavior surface**: (1) **engine loader** `FUN_14056c0d0` (10 engine DLLs) + **FS-code→factory dispatch** `FUN_140577d40` (quick) and `FUN_140580720` (complete set incl. RAW + naming callback via vtable+0x48 + RAW gate at +0x60); (2) **grading engine**: `CRecoverability` per-file recovery-chances grading (background `_LaunchPad` threads; grade 0=poor/2=high; type==0xC ZFS special-case; types {3,10,0xB}=NTFS/ReFS/Btrfs take the deep validation path (device+fixer-aware); device.kind ∈ {1,4} → grade offset −2; ICheckRecoverable pluggable checker) + `RecoveryAssistant` post-scan category statistics (TotalFileCount, rawCount, lost/quick exist+delete counts, DeepScanFileCount; category IDs 5-0xB = same type-ID space persisted in IFileProperties +0x60); (3) results tree/classify/filter pipeline (CClassifyLeftTreeView, CAdvanceFileFilterMgr + FileFilter.xml, CSortNodeThread/CCheckNodeThread async workers, LostTreeModel for carved); (4) recovery orchestration (IRecoveryController family: CGeneric/CDeleted/CComplete/CRecycleBin/CCloud; CRecoveryMgr initDataSource/ExportThread/doCancelRecovery; destination validation); (5) session persistence (.rsf zlib-chunked, writer CSaveAndRestoreResult::SaveResult); (6) DRWCfg.bin AES cache, LM-hash, MD5/SHA-256, libcurl-Schannel, zlib port, xxhash; (7) preview subsystem incl. VAPreviewListener TCP 127.0.0.1:20171/20172 + zmq control + 602-byte media-info header protocol. Full UI census in UIUX/ docs (view-manager, 118-slot palette, 195 telemetry events, 41 preview classes) | **[PORT — loader + grading]** (rest [ADJ]) |
| **DRWService.exe** ("Read FVE Server") | `og/DRWService.exe`; `artifacts/DRWService-exe--bitlocker-service.md`; `reversed/ghidra-core/DRWService_decompiled.c` (118 fns) | LocalSystem service (SERVICE_AUTO_START, OWN_PROCESS): enumerates HKLM\SYSTEM\CCS\Control\FVEAutoUnlock subkeys, reads "Data" external-key blobs, pushes the whole table over named pipe `\\.\Pipe\DRWBitlocker` as ONE message — service is pipe CLIENT; wire format: u32 count; Record[count] ≤ 100 = char GUID[50] + pad[10] + u8 keyBlob[256] (0x138 stride, 50 KB buffer, ≤ 0xC7FF bytes); WaitNamedPipe 10 s; then idles until stop | [OUT — BitLocker] |
| **DRWReport.exe** | `og/DRWReport.exe`; `artifacts/DRWReport-exe--crash-reporter.md`; `reversed/ghidra-core/DRWReport_*` (19,008 fns / 612K lines) | Customized **XCrashReport** (CodeProject, Hans Dietrich): receives {"module","reason",telemetry-JSON} from DRWLoader, collects crash info, rotating dumps DRWDump0/1.DMP, MFC report UI ("Serial Number: %s"), upload via send_dmp_with_aliyun.exe → Aliyun OSS; MAPISendMail legacy option; DRWReport.ini config | [OUT — telemetry] |
| EuRepairHost.exe | thin licensing bridge (50 fns) — activation.easeus.com / AWS Global Accelerator; repair = paid-feature gate | [OUT] |
| SetupUE.exe + InfoForSetup.exe | installer pair (16-OS gate, Inno lineage unins000 trio, /SendInfo telemetry, DRW_Installer window); `artifacts/Installer/setupue-infoforsetup--bootstrap-pair.md` | [OUT — installer] |
| unins000.exe | Inno Setup uninstaller | [OUT] |

---

## 5. Section 4 — Kernel drivers

All out of port scope **[OUT]** but inventoried per instructions. Master doc: `architecture/02-kernel-driver-architecture.md`. Decompilations: `reversed/ghidra-drivers/` (7 drivers, 42K lines).

| Driver | Corpus | One-paragraph internals |
|---|---|---|
| **eprdtdrv.sys** (EPMNtDrv) | `og/PartitionRecovery/eprdtdrv.sys`; `artifacts/PartitionRecovery/eprdtdrv-sys--driver-internals.md` + `epmntdrv-internals-v2--completion-engine-identity-ioctls.md` + `epmntdrv-trio--naming-pid-handshake.md` | The raw-IO engine under every scan: device namespace `\\.\EPRDTDRV\{d}\{p}` (+ `\Volume\{N}` branch); DriverEntry builds \Device\EPMNTDRV + symlink; DO_DIRECT_IO MDL async sector IO (len<<9); IRP_MJ_CREATE path parser resolves whole-disk device (`\Device\Harddisk{D}\Partition0`, legacy `DR{P}` fallback, walks down the stack past partition-manager filters); IOCTLs 0x60002400/04/08 + completion engine `FltReadWriteSectorsCompletion` (MDL chain walk/free, {status,info} writeback slot) + process-identity IOCTLs + runtime device naming/PID-token handshake (byte-exact both sides); pool tag "esdr"; pass-through proxy semantics. Identical logic in ebrntdrv.sys and epmdkdrv.sys — the trio is the SAME driver family in three compilations (`epmntdrv-trio--byte-diff-verification.md`, exact diff numbers). |
| eprdtdrv_win7older.sys | `og/PartitionRecovery/eprdtdrv_win7older.sys`; `per-binary/eprdtdrv_win7older.md` | Win7-and-older build of the same EPMNtDrv family (39 fns each, byte-similar). |
| ebrntdrv.sys | `og/BUILDPE/x64/Windows/system32/ebrntdrv.sys`; `per-binary/ebrntdrv.md` | EPMNtDrv trio compilation #2 (PE environment deployment). |
| epmdkdrv.sys | `og/BUILDPE/x64/Windows/system32/epmdkdrv.sys`; `per-binary/epmdkdrv.md` | EPMNtDrv trio compilation #3 (PE environment deployment). |
| **EUDCPEPM.sys** ("EuBackup") | `og/BUILDPE/.../drivers/EUDCPEPM.sys`; `artifacts/PartitionRecovery/eudcpepm-euedkepm--hook-drivers.md` + `eudcpepm-euedkepm--hook-framework-urgent-cache.md` | WinPE disk-copy/backup filter, disk-class UpperFilter Start=0 (BOOT_START) in regdrv.reg: `DrvHookNextAddDevice` hooks the NEXT driver's AddDevice (interposes on future device-object creation); self-attach modes With/NoHookVersion; filter DO + IoAttachDeviceToDeviceStack; sector-size probe IOCTL_DISK_GET_DRIVE_GEOMETRY_EX; writes handshake magic 0xD2C8E4C5 + callback pointer at +0x38 into target device extension (EaseUS-hooked-device recognition + fast-path); urgent COW cache; all-28-slots generic IRP hook + VolSnap attach (semantics RESOLVED per 00-INDEX). |
| EUEDKEPM.sys ("EuDskAcs") | `og/BUILDPE/.../drivers/EUEDKEPM.sys` | Disk-access companion (control device) of the hook pair; dispatch fully decoded (00-INDEX checklist; residual from doc-2 resolved by 10d9bfd). |
| **EuMrx.sys** | `og/EuShare/EuMrx.sys`; `artifacts/EuShare/eumrx-nas-architecture.md` + `eumrx-rdbss-internals--minirdr-dispatch.md`; `reversed/ghidra-drivers/EuMrx_decompiled.c` (405 fns / 24K lines) | Self-contained RDBSS mini-redirector (RDBSS statically linked; imports NTOSKRNL only, no WSK): device \Device\EuRdr, user symlink `\??\EuRdrDN`; 8 session slots (0x180 B each) + 26-byte drive-letter state; namespace root `\EuShare.com`; **FileNameInformation answers `\127.0.0.1\…` — every file open is really a loopback open** (SSH tunnel to the NAS agent terminates on localhost, kernel never networks); full LowIo dispatch inventory; MINIRDR_DISPATCH decoded; origin project "tb镜像mount" (TB-image-mount — kin of CTbFile). |

---

## 6. Section 5 — Repair chain

All **[OUT — repair]**. Master docs: `architecture/06-repair-chain.md`, `artifacts/FileRepair/repair-architecture.md` (+ decompiled update: internal source trees, 4.02M lines / 17 binaries in `reversed/ghidra-repair/`), `image-repair--format-grammar.md` (37-file source tree, 29 C<Format>Info classes, 20 RAW formats), `image-repair--state-machines.md`, `image-repair--gif-bmp-svg-tiff-walks.md`, `deepening-batch2--pdf-office-repair.md`, `archive-repair--7z-engine.md`, `x3f-repair--section-checkers-walk.md`, `hwp-pathchecker--module-decode.md`.

| Component | Corpus path | Repairs | Key algorithms |
|---|---|---|---|
| EUVideoRepair.dll | `og/EUVideoRepair.dll` (x64, DRWIntelligentScan\videorepair, in-proc in DRWUI) | MP4/MOV/AVI/MTS/MXF | weighted atom grammar (14 top-level 4CCs w/ float weights 1.0); two-scan architecture; moov triage + sample-file moov transplant; self-built sector bitmap of fragments; mdat matching + HD rollback alg; per-format regroup (AVI idx1, MTS raw finder on device offset, MXF KLV); useOrgFsDatarun-vs-regrouped datarun choice (engine results consumed by repair!) |
| VideoViewer/VideoFileRepairer.exe + EaseUS_MediaGraph.dll + EaseUS_VideoViewer.exe | `og/VideoViewer/` | video repair UI + media pipeline (ffmpeg stack) | out-of-proc viewer host; ffmpeg.exe + avcodec-62/avformat-62/etc. |
| EUImgRepair.exe / EUFileRepair/EUImgRepairFile.exe | `og/EUImgRepair.exe`, `og/EUFileRepair/EUImgRepairFile.exe` (x86 Fixo) | JPG/PNG/WebP/HEIC/JXL/AVIF + 21 RAW camera formats | IImageInfo 5-slot contract; corruption-tolerant parallel chunk scans; BasisRepair/SampleRepair two-tier pipelines; JPEG FFD8/FF01/FFD9 marker state machine; PNG/WebP/HEIC state machines (WebP decode-as-validation, HEIC ipco/ipma dispatch); TIFF 4-tier repair + endian arbitration by valid-IFD count; GIF extent RB-tree re-chain (3 trees, 64-bit pair keys); BMP DIB taxonomy 12/40/108/124; SVG envelope-injection + render-validate; AVIF ffmpeg shell-out; LibRaw 560-export static link |
| EuPDFRepairFile.exe | `og/EUFileRepair/EuPDFRepairFile.exe` | PDF | xref/trailer synthesis byte-exact ("%010lld 00000 n"), conditional /Encrypt /ID preservation, startxref surgery, PDF-1.x-2.0 header rewrite, encrypted-PDF decrypt flow |
| EuOfficeRepairFile.exe | `og/EUFileRepair/EuOfficeRepairFile.exe` (biggest repair engine: 42,215 fns / 1.64M lines) | **HWP/HWPX** Korean Hangul | HWPX ZIP+OPF container rebuild (contentsHeader/metaContainer/metaManifest/mimetype); **opensslHwpx = OpenSSL CFB decryption of password-protected HWPX + Dict brute-force**; legacy HWP 3.x-5.x record repair; **corrected claim**: "Office protobuf" = Apple iWork IWA engine (iwk::ZipFile + TSP/TST/TN archives = Numbers/Pages/Key); spreadsheet formula AST parser (ABNF_* family) |
| EuOfficeRepairWin32.exe | `og/EuOfficeRepairWin32.exe` (x64 MFC OLE, Azure DevOps build) | MS Office DOC/XLS/PPT + OOXML | full [Content_Types].xml template synthesis around salvaged parts; COleStreamFile OLE stream repair |
| EuOfficeTools.exe | `og/EuOfficeTools.exe` | OOXML + BIFF surgery | XPath OOXML surgery (dcterms, w:numPr/w:ilvl); BIFF record parser w/ strict validation |
| EUAdobeRepair.exe | `og/EUAdobeRepair.exe` (x86 Fixo) | PSD/PSB | parse + ConvertPsdbToJpeg, cloud-assisted (NETCLIENT::CClient::ConnectServer) |
| EUArchiveRepair.exe | `og/EUArchiveRepair.exe` (x86 Fixo) | ZIP/7Z/RAR | CArchive7zInfo + C7zNextHeaderInfo footer repair (7z header at END — re-derive by scanning), bit7z/7z.dll pinned SDK, password-aware + Dict |
| EURawImg.exe | `og/EURawImg.exe` (x64) | RAW container ops (784 fns) | RAW image processing utility |
| EUImageEnhance.dll | `og/EUImageEnhance.dll` | repaired-photo enhancement | statically linked OpenCV 2.4 (9,841 fns) |
| EUUnZip.exe | `og/EUUnZip.exe` | archive-extraction verification | repair → extract → user confirms |
| EUHwpViewer.exe + EUHwpFilePathCheckerModule.dll | `og/…` | HWP out-of-proc preview | IsAccessiblePath security gate (window-station checks) |
| DRWUI CHK classes (CHKPERepair/CHKRepair/CHKRepairAdapterMgr/**CHKRepairFileSign**) | inside DRWUI.exe | repair dispatch | CHKRepairFileSign validates file signatures — **the sole consumer of EUUserData (corrected by errata #9)** |
| Support runtimes | `og/EUFileRepair/` (7z.dll, CORE_RL_* ImageMagick 24 DLLs, IM_MOD_RL_* 7 delegates, libcrypto/ssl-3, libcurl, postproc) | repair substrate | external, family-documented |

---

## 7. Section 6 — Config/data formats

Docs: `artifacts/config-files/config-data-reference.md` (master), `filtering-priority--config-layer.md`, `drwcfg-bin--aes-config-cache.md`, `userdata-remoteconfig--signature-and-flags.md`, `qa-logs--session-forensics.md`, `vendor-logs--qa-session-forensics.md`. Files under `og/` (PE duplicates in `og/BUILDPE/EaseUS-x64/`).

| File (corpus path) | What it configures | Consumer | Scope |
|---|---|---|---|
| **raw_signs.json** (`og/raw_signs.json`, 34 KB) | **RAW signature DB**: 139 extensions; per-ext `{header: signs["off,HEX,confidence"], tail: signs, min, max}`; 139/139 header signs, 46 tail signs; confidence 0.50-1.00; size bounds prune candidates (e.g. `"ifo": "0,44564456,0.96"`) | RAWSearchDLL (istream tokenizer at engine init) — drives signature carving for formats without C++ analysers | **[PORT — signatures]** |
| **EUUserData** (`og/EUUserData`, 16,891 B) | 111 per-extension entries `{ext: {signs:["offset,HEX"], mime}}` — libmagic-style magic+MIME (sharper defaults: MXF SMPTE KLVP + `<CTransTimeline>`; DOC OLE GUID; legacy Lotus/Palm/binhex/pcap) | **DRWUI CHKRepairFileSign only (corrected by errata #9 — NEVER the RAW carving engine); read at `%s/EUUserData`, parsed :1005497+ ("signs" :1005818), consulted by MatchedFile/NotMatchedFile checker :721520-721680** | [ADJ — repair-side] |
| **FileFilter.xml** (`og/FileFilter.xml`, 54 KB) | result-category tree: 8 FileCategories (Graphic, Document, Email, Audio, Video, Other, Archive, Bookmarks), **1,481 `<Extention>` entries (corrected by errata #5; prior count 1,489 — typo "Extention" is in the tag)**, 40+ camera RAW under Graphic/TIFF, Selected=2 tri-state per node | DRWUI CAdvanceFileFilterMgr + CClassify* tree controllers (Type view) | **[PORT — classification]** |
| **config/FilterFolder.ini** | noise filter: FolderName blocklist ($Windows.~BT/WS/TMP, Config.Msi); FileName blocklist (desktop.ini, $UsnJrnl, MountPointManagerRemoteDatabase); **FatFilterName = localized "New Folder" filter in 10 locales** + System Volume Information + BitLocker recovery artifacts; TxtViewFiles (119 text-preview extensions); SumaryFileType extension-unification groups (m4p_m4a_m4v_mp4, zip_docx_pptx_xlsx) | DRWUI result-tree builder (hides OS junk) | [PORT-adjacent — filtering] |
| **config/RawConfig.ini** | per-extension RAW carve on/off — **34 toggles (corrected by errata #5; prior count 37)**; =1 HEIC/WEBM/WEBP/M1V/M2T/M2TS/JP2/M4P/XMIND/RVT/MOBI/MMAP/POS/EDDX/WFP/OSP/HFP/DRP/HIK/ODP/ODT…; =0 STL/VPJ…; maps 1:1 onto standalone analyser classes | RAWSearchDLL (loaded at :13133) | **[PORT — signatures]** |
| config/PriorityDisplayType.xml | Type-tree ordering: 5 categories, 35 extensions, `alias` 2-digit sort keys (00jpg, 01png…) — presentation order | DRWUI Type tree | [ADJ] |
| config/usefullostfiles.xml | 27 "valuable formats" (12 photos incl. cr2/cr3/nef/arw/dng/heic, 9 video, 6 documents) — result emphasis + home-screen pitch | DRWUI results | [ADJ] |
| config/config.ini | global UI config: 22 language IDs + per-locale font stacks; window 1240×840 min 800×600; showRaw/UserRated/FileRepairSavePath; ENS buy-button coordinates; RecoveryChances/Introduction toggles; BadSectorTip string | DRWUI | [ADJ] |
| **DRWCfg.bin** (`<install>\DRWCfg.bin`) | DRWUI persistent settings cache: 0x80-byte records (0x14-byte key + 0x32 value), **AES-256-CBC with hardcoded key XZJE151628AED2A6ABF7158809CF4F3C / IV XZJ2030405060708** (`AES_CBC256` class FUN_1404f4a90) — obfuscation not security | DRWUI | [ADJ] |
| remote_config_data (`og/remote_config_data`, 62,579 B) | shipped Firebase Remote-Config snapshot: ~600 feature flags, 1-byte-length-prefixed values; enable_* gates with market/edition suffixes (__abroad, __free, __abroad__easeus); e.g. enable_chronosnap=false, enable_docrepair=true | DRWUI (fallback when fetch fails) | [OUT] |
| google-services.json | Firebase project config | DRWUI/firebaseonlineconfig | [OUT] |
| **Dict** (`og/Dict`, 2,742 B) | password brute-force dictionary: 228 comma-terminated passwords (numeric-first, common words, corporate/celebrity) | BitLockerLib manage-bde -Password, encrypted HWPX aesOperate, protected archives | [OUT — repair/BitLocker] |
| **dlconfig.xml** (`og/dlconfig.xml`) | WAIK download manifest: OBJECTs with byte ranges + MD5 into waik_supplement ISO; winpe3/4/5/win10pe; GRAPHICS/PROGRESS/TRY=3 | EuDownloader.exe (resumable range downloader, MD5-verified) | [OUT — WinPE] |
| PEtools.xml | WAIK tools deployment manifest (bcdboot, wimmount, oscdimg, imagex, DISM stack) into `\Windows AIK\Tools\{x86,amd64}` | PE_Tools.dll (WinPE media builder) | [OUT — WinPE] |
| **NasConfig/NasModel.xml** + NasConfig/ssh_config.ini | NAS connection defaults + Synology model DB (device model enumeration for the NAS flow) | DRWUI CNas*/EuShare stack | [OUT — NAS] |
| config/nasconfig.ini, config/shellexe.ini (UTF-16, 25-locale shell taglines — "Recover any deleted data with EaseUS"), config/version.ini, config/themdark.ini, DataFile.ini, Upgrade.ini, recoveryFree.ini, DRWReport.ini, AliyunConfig.ini, PE_Tools-adjacent urls.ini/UIConfig.ini, setupdrv.ini, Resource/ImageResource.xml (+ResourceDark), License/ (19), style.css, log/* runtime logs, reglog/EPMLOG/Eaolog/strutureReg logs | product/install/telemetry state & resources — per-file entries in `config-data-reference.md` | various | [OUT] |
| **.rsf samples** (`og/SaveScan/*.rsf` ×3) | scan-session persistence format — magic 0xEAF4B31B, 36-byte record headers w/ session GUIDs, zlib-chunked (2-byte chunk headers, 4 KB blocks, level 5), records 1-4 (state/volume/partition-context/tree); record-4 tree grammar fully validated (1.99M nodes); parsers `scripts/rsf_parser.py` + `rsf_record4_grammar.py`; NOT encrypted (correction registered in the artifact) | DRWUI CSaveAndRestoreResult | [ADJ — session format] |

---

## 8. Section 7 — Viewers, misc

| Component | Corpus | One-line role | Scope |
|---|---|---|---|
| PDFViewer.exe | `og/PDFViewer.exe`, `per-binary/PDFViewer.md` | PDFium-based out-of-proc PDF preview host (9,206 fns; pdfium.dll runtime) | [OUT] |
| EUOfficeViewer.exe | `og/EUOfficeViewer.exe` (also BUILDPE) | Office out-of-proc preview host — **UNRESOLVED: per-binary stub records identity only ("Component. Analyzed; see reversed evidence"); no role decoded in corpus** | [OUT] |
| EUHwpViewer.exe | `og/EUHwpViewer.exe` | Korean Hangul word-processor viewer (out-of-proc preview; pairs with EUHwpFilePathCheckerModule.dll) | [OUT] |
| EaseUS_VideoViewer.exe / EaseUS_MediaGraph.dll / VideoFileRepairer.exe | `og/VideoViewer/` | ffmpeg-based media preview player / media pipeline / video-repair UI entry | [OUT] |
| cloud_session.dll | `og/cloud_session.dll`, `artifacts/Cloud/cloud-recovery-architecture.md` | cpprestsdk OAuth2 loopback sessions for Dropbox/Google Drive/OneDrive (authorization-code + loopback listener, ranged download streams, ItemInfo async enumeration) | [OUT — cloud] |
| EuICloudRecovery.dll | `og/EuICloudRecovery.dll` | full iCloud client (esicloud namespace): idmsa.apple.com SRP-6a Grand Slam auth (instruction-level verified), setup/ws endpoints, requestPCS (Advanced Data Protection), Drive/Photos/Contacts/Mail/Messages/Notes/Keychain/Health/HomeKitSecureVideo, upload tasks; statically linked OpenSSL + libsrp | [OUT — cloud] |
| firebasefetch.exe / firebaseonlineconfig.dll | `og/…` | remote-config downloader (update.easeus.com.cn …/Yiwo_remote_config_data.data) / Firebase Remote Config wrapper (~600 feature flags) | [OUT] |
| cpprest141_2_10.dll | `og/` | C++ REST SDK (Casablanca) runtime for cloud_session | [OUT] |
| AliyunWrap.dll / AliyunWrapExe.exe / send_dmp_with_aliyun.exe | `og/…`, `per-binary/deepening-batch3…` | Aliyun OSS telemetry stack: upload wrapper DLL / out-of-proc host (AES payload, ACCESSKEYSECRET, AllowSendUrl) / crash-dump packer-uploader (zlib+base64, drives Aliyun session API) | [OUT — telemetry] |
| PubLog.dll | `og/PubLog.dll` | multi-process shared-memory log bus (mapped ./log/DefaultLog.txt, DRWLOG_/DRW_ GUID namespaces, condition variables) — the other end of DRWLoader's 2 MB flush loop | [ADJ] |
| EuUserRate.dll | `og/EuUserRate.dll` | user rating + telemetry (4,731 fns) | [OUT] |
| EUinApp.exe | `og/EUinApp.exe`, `artifacts/Licensing/euinapp--ie-bootstrapper.md`, `UIUX/23-…` | **role-corrected: orphaned IE-emulation bootstrapper** (not the in-app purchase engine proper); licensing surfaces in `Licensing/licensing-activation-chain.md` (activation.easeus.com[.cn], free-tier gating) | [OUT] |
| EuDownloader.exe | `og/EuDownloader.exe` | component/file downloader (4,646 fns): PE tools, NAS agent zips, WAIK ISO ranges w/ MD5 | [OUT] |
| EuSendMessage.exe | `og/BUILDPE/…/EuSendMessage.exe`, `artifacts/WinPE/eusendmessage--wm-copydata-messenger.md` | WM_COPYDATA messenger to 'DRW_Installer' window (cmd 999) — PE-only scripted builder helper | [OUT — WinPE] |
| DiskHealth.exe | `og/diskhealth/`, `artifacts/DiskHealth/diskhealth--smart-companion.md` | SMART companion (CrystalDiskInfo lineage): CAtaSmart multi-transport (SAT/CSMI/NVMe-Realtek), USB bridge tables, DiskInfoMgr, tray icon, QML dashboard | [OUT] |
| 7za.exe / archive.dll / legacy.dll / Japanese.dll / PE_Tools.dll | `og/` | 7-Zip CLI / archive-handling DLL (1,353 fns) / legacy support DLL (275 fns) / Japanese resource DLL / PE+tool library (3,286 fns, WinPE builder helper) | [OUT]/[ADJ] |
| language/*.qm ×37 | `og/language/`, `artifacts/Languages/language-packs--family-census.md` | i18n: 25 product locales + 4 Mainland OEM variants + 8 qtbase-internal; Foxit=NAS+BitLocker-forward catalog split | [OUT] |
| WinPE boot configs (winpeshl.ini, auto.bat, regdrv.reg, Unattend.xml) | `og/BUILDPE/x64/…`, `artifacts/WinPE/boot-config--winpeshl-autobat-regdrv.md`, `pe-payload-census--buildpe-easeus-x64.md` | boot chain: winpeshl launch list, 6-phase shell build (OEM Mainland branch, GetDriver USB tools, Chrome-as-viewer, PENetwork), driver start-types incl. EUDCPEPM BOOT_START; PE census: 180 files, **0 .mo / 0 .rsf in PE** (no partition search/NAS/licensing in the bootable edition) | [OUT — WinPE] |

---

## 9. Section 8 — External runtime families

**[OUT]** — 218 binaries, family-level docs in `artifacts/runtime-families/` (10 files): `qt5-core-stack.md` (Qt5 core + widgets, DRWUI/DiskHealth/VideoViewer stacks), `qt5-quick-qml-stack.md` (DiskHealth-only QML distribution — 105-PE tree), `openssl-crypto-trio.md` (3 generations: 0.9.x libeay32/ssleay32, 1.1 libcrypto/libssl, 3.x), `ucrt-forwarders.md` (205 api-ms-win-*/ucrtbase forwarders duplicated across 6 trees), `vc-runtime-generations.md` (msvcr90→vcruntime140), `d3d-graphics-shims.md` (PE-only d3d11/d3d9/dxgi shims), `media-codecs.md` (de265, libx265, heif, postproc, ffmpeg family), `imagemagick-modules.md` (CORE_RL_* 24 + IM_MOD_RL_* 7 delegates — repair substrate), `network-libraries.md` (libssh2 1.11.0 NAS transport, libzmq-mt-4_3_5 preview IPC, libcurl, cpprest), `misc-windows-shims.md`. These carry no recovery logic; a Rust port replaces them with native crates.

---

## 10. Inventory completeness statement

- `re-workspace/inventory.{json,csv}` lists **1,470 entries: 565 PE binaries + 905 data files** (the 00-INDEX's "565 PE binaries catalogued" matches). PE split: 275 easeus + 160 external outside BUILDPE; BUILDPE carries 130 more (86 easeus + 44 external) — 12 BUILDPE-only basenames: EUDCPEPM.sys, EUEDKEPM.sys, ebrntdrv.sys, epmdkdrv.sys, EuSendMessage.exe, PE-only D3D shims (d3d11/d3d8thk/d3d9/dxgi), mfc90u.dll, and OS carriage (SysWOW64 msi.dll/oledlg.dll). 205 of the 565 PEs are api-ms-win-*/ucrtbase forwarders. **Unique easeus-codenamed PE binaries: 203 basenames.**
- Coverage: **all 9 FS engines** (algorithm-level deep-dives + decompilations), **all 30 .mo MOM modules** (+ GetDriverInfo.dll TB-MOM module = the ui-bridge matrix's "31st"), **all 19 PartitionRecovery host/helper DLLs** (RawFixer + BitLockerLib + pending-op engine deep-dived), **all 7 kernel drivers** (3 = one EPMNtDrv trio in three compilations), **all 4 main apps/services + installer pair**, **the complete repair chain** (17 decompiled binaries), **all engines' config/signature data formats** (raw_signs.json, FileFilter.xml, RawConfig.ini, EUUserData, FilterFolder.ini, DRWCfg.bin, dlconfig/PEtools/NasModel/.rsf…), cloud/NAS/telemetry/viewer components (per-binary stubs or deep-dives), and the 218-binary external runtime set at family level. Every claim above is tagged with its corpus path; CORRECTIONS.md errata #1-#9 are mapped to their affected entries in §1.
- Could NOT be individually characterized (with reason):
  - **EUOfficeViewer.exe** — per-binary artifact records identity/census only ("Component. Analyzed; see reversed evidence"); no role decoded anywhere in the corpus. UNRESOLVED — corpus does not document behavior.
  - **diskhealth QML plugin DLLs** (≈90 of the 105 PEs in `og/diskhealth/`) — covered only at family level (`runtime-families/qt5-quick-qml-stack.md`); individual plugin behavior is Qt-standard, not product logic.
  - **BUILDPE OS-carriage files** (msi.dll, oledlg.dll, mfc90u, api-ms shims) — external Windows files carried for the boot environment, not product code.
  - **archive.dll / legacy.dll / Japanese.dll / peformat.dll / Logger.dll** — thin one-line roles only in per-binary stubs (sizes/exports known, algorithms not walked); no deep-dive exists. UNRESOLVED at algorithm level — corpus does not document further.
  - EXT4 backup-superblock positions: **UNVERIFIED for the engine** (errata #4) — do not port from the artifact text.
