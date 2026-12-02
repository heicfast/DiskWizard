# REF-PARAMETERS — numeric constants of the EaseUS DRW reference (scan/recovery path)

> Sheet owner: extraction Agent C (reference-parity session).
> Corpus: `/home/z/my-project/repos/DiskWizard_research` (read-only, HEAD `be0cfe9`).
> Scope: every numeric parameter / threshold / limit / buffer / retry / queue /
> alignment / cluster assumption / file-count bound / time bound the reference uses
> in its scan/recovery path, as evidenced by the corpus.
> Evidence classes: [DECODED] = decompiled (file + line), [DOC] = artifact claim,
> [GT] = ground-truth file/observation, [INFERRED] = unavoidable reading (justified
> inline), [UNRESOLVED] = no corpus evidence. `CORRECTIONS.md` rows supersede the
> original artifact text; corrected values are marked **[CORRECTED]**.
> Decompile paths: `re-workspace/reversed/ghidra-searchdll/NTFSSearchDLL_decompiled.c`
> (62,394 lines), `re-workspace/reversed/ghidra-drwui/DRWUI_decompiled.c` (2.38M lines),
> `re-workspace/reversed/ghidra-drivers/eprdtdrv_decompiled.c` (2,192 lines),
> `re-workspace/reversed/ghidra-core/DRW_decompiled.c`.
> Corpus re-verified 2026-12-02 against heicfast/DiskWizard_research @ 0a2f26a (re-upload of easeus-drw-research, same content, new HEAD; the re-upload de-brands file names — EUUserData now ships as DWUserData, content identical); 23/24 corpus citations resolve (22 by cited path + 1 via that rename; 1 unresolved: re-workspace/artifacts/CORRECTIONS.md, absent from the re-upload); checksums verified.

## PARAMETER TABLE

### A. NTFS engine — $MFT bootstrap and record walk (NTFSSearchDLL)

| parameter | value | unit | where used (function/class) | evidence class | citation |
|---|---|---|---|---|---|
| MFT bootstrap read buffer | 65,536 (0x10000) | bytes | FUN_18001a3c0 ($MFT bootstrap); `aiStack_10038[16388]` = 65,552 B stack frame, memset 0x10000 | DECODED | NTFSSearchDLL_decompiled.c:20735; ntfs-engine--deep-dive.md §2 |
| MFT batch/assembly buffer | 1,048,576 (0x100000) | bytes | MFT record-batch loader (FUN_18002be40(0x100000) alloc; memset 0x100000 at obj+0x58; `plVar11[8]=0x100000`) | DECODED | NTFSSearchDLL_decompiled.c:19376, 20036, 21435 |
| Per-record parse floor | 1,024 (0x400) | bytes | record-size clamp `max(0x400, record_size)`; also fixup reject `size < 0x400` | DECODED | NTFSSearchDLL_decompiled.c:21137-21140, 3264; ntfs-engine--deep-dive.md §3 |
| Record size fallback | 512 (0x200) | bytes | `device.vt[0x28]()` < 1 → 0x200 (from $MFT itself) | DECODED | NTFSSearchDLL_decompiled.c:21132-21135; ntfs-engine-algorithms-v2 §1 |
| Sector size assumption | 512 (0x200) | bytes | FUN_180006db0(record#, props, cluster*recsize, &out, 0x200) — run→sector resolution | DECODED | NTFSSearchDLL_decompiled.c:3576, 4285; ntfs-engine--deep-dive.md §3 step 6 |
| 4 KiB page-granular MFT reads | 4,096 (0x1000) | bytes | batch loader `device.vt[0x08](dev, off, buf, 0x1000, 0)`, `buf += 0x1000`, re-validate per 0x400 slot | DECODED | NTFSSearchDLL_decompiled.c:5658, 5663, 5675, 5678; ntfs-engine-algorithms-v2 §5 |
| FILE magic | 0x454C4946 | u32 | record walk accept test (+ 'FILE0'/BAAD discrimination at FUN_18002a780, rec+0x5C) | DECODED | NTFSSearchDLL_decompiled.c:21152, 34153, 55194; ntfs-engine-internals.md |
| Fixup gate: min size | 1,024 (0x400) | bytes | FUN_180041bb0 `if (size < 0x400) return 0` | DECODED | NTFSSearchDLL_decompiled.c (FUN_180041bb0 body); ntfs-engine-algorithms-v2 §2 |
| Fixup gate: USN offset | (fixoff & 0xFF) == 0 → reject | mask | FUN_180041bb0 via FUN_180046160 | DECODED | NTFSSearchDLL_decompiled.c (FUN_180041bb0); ntfs-engine-algorithms-v2 §2 |
| Fixup sectors per 4 KB record | 8 | sectors | USN at rec+0x1E vs slot +0x1FE..+0x1FF per 512 B sector | DOC | ntfs-engine-internals.md §MFT acquisition (4) |
| $ATTRIBUTE_LIST probe | 0x20 | attribute type | FUN_180041850(buf, 0x20, 0); present → FUN_18001a540 fragmented-MFT handler, log "MFT file record has 0x20 attribute, MFT start sector is %I64d" | DECODED | NTFSSearchDLL_decompiled.c:20745-20758; ntfs-engine--deep-dive.md §2 |
| Base-record skip test | FUN_180041970 != 0 → skip | test | base_record != 0 (extension records skipped) — **[CORRECTED]**: NOT the in-use bit test | DECODED + CORRECTED | NTFSSearchDLL_decompiled.c:21168; CORRECTIONS.md #2 |
| System-file filter: flags bit 2 (0x4) | skip if set | bitmask | props flags (+0x23 or vt slot 7) & 4 | DECODED | NTFSSearchDLL_decompiled.c:21177; ntfs-engine--deep-dive.md §3 step 7 |
| Metafile name filter | name[0] == '$' → skip | char test | props name (+0x11 or vt slot 2) | DECODED | NTFSSearchDLL_decompiled.c:21177-21180; ntfs-engine--deep-dive.md §3 |
| Non-folder / data-run branch | flags & 0x10 == 0 | bitmask | NTFS in-use flag per ntfs-engine--deep-dive §3 (deleted branch); v2 artifact reads the same bit as "not a folder → has data runs" — semantics conflict, see Corrections section | DECODED (bit), DOC (semantics diverge) | NTFSSearchDLL_decompiled.c:21186; ntfs-engine--deep-dive.md §3 step 8 vs ntfs-engine-algorithms-v2 §1 |
| Deleted-viability size gate | strict `0x3FF < size` (i.e. ≥ 1024 B) | bytes | files > 1023 B get the $Bitmap viability walk; exactly-1023 B files take the fast path — **[CORRECTED]** (v2 artifact's `size >= 0x3FF` reading is wrong) | DECODED + CORRECTED | NTFSSearchDLL_decompiled.c:21208; CORRECTIONS.md #7 |
| Bitmap test bit math | `buf[pos>>3] & (1<<(pos&7))` | bit index | FUN_18002c2e0, base at +0x50, limit at +0x10 | DECODED | ntfs-engine-algorithms-v2 §3 |
| Destroy-if-fully-reallocated rule | intact == total → drop node | rule | only fully-reused deleted files are destroyed; partial-overwrite files survive | DECODED mechanics / INFERRED semantics (explained by $Bitmap behavior, stated as such in artifact) | ntfs-engine-algorithms-v2 §1 |
| Runlist terminator / iterator | run ends when header byte == 0x00; `total += (b>>4)+1+(b&0xF)` | nibble math | FUN_180003440 (engine serializer) and FUN_14051e3a0 (DRWUI .rsf) | DECODED | NTFSSearchDLL_decompiled.c:2378-2384; rsf-format--scan-session.md §5.4.5 |
| Resident $DATA cap 0xFFF | N/A — claim withdrawn | — | the 0xFFF constant is an MSVC `std::string` destructor artifact, not a resident gate — **[CORRECTED]**: no 0xFFF resident cap exists | CORRECTED | CORRECTIONS.md #1 |
| $MFTMirr cross-check | first 4 MFT records mirrored at volume mid-point | record count | controller repair/verification source when primary records fail fixup | DOC | ntfs-engine--deep-dive.md §5 (sites 52032/52102) |
| Quick-scan config default | `fastsearch` = 1 (default ON) | ini value | GetPrivateProfileIntW(L"search", L"fastsearch", 1, …) read from `Config.dat`, stored obj+0x124 | DECODED | NTFSSearchDLL_decompiled.c:7160-7164; ntfs-engine--deep-dive.md §5 |
| Controller object size | 2,368 (0x940) | bytes | CNTFSSearchController (dual vftable, IBuildVolumeBitmap at +0x37/+0x38) | DECODED | EUCreateNTFSSearcher, ntfs-engine--deep-dive.md §1 |
| Default cluster/sector config | 0x100 (256) | count | controller +0x83 embedded default | DOC | searchdll-family--architecture.md §5 |
| Refcount Release vtable slot | +0x138 | vtable offset | `(**vt)(obj,1)` Release on skip paths (shared_ptr _Ref_count_base) — explains pervasive 0x138 call sites | DECODED | NTFSSearchDLL_decompiled.c:21170 and 40+ sites (grep 0x138) |
| Engine error code family | 0x5002xxxx | HRESULT | controller plumbing (open-fail class) | DOC | ntfs-engine--deep-dive.md §9 |

### B. RAW carving engine (RAWSearchDLL)

| parameter | value | unit | where used (function/class) | evidence class | citation |
|---|---|---|---|---|---|
| Controller object size | 352 (0x160) | bytes | CRAWSearchController (EUCreateRAWSearcher) | DECODED | rawsearch-carving--deep-dive.md §1 |
| Registry map node alloc | 24 (0x18) | bytes | std::map<u32 magic, Analyser*> RB-tree nodes; 190+ analysers, 488 vftable refs | DECODED | rawsearch-carving--deep-dive.md §2 |
| JPEG registry keys | 0xFFD8FFE0 / 0xFFD8FFE1 / 0xFFD8FFDB / 0xFFD8FFEE | u32 | SOI+APP0/APP1/DQT/APP14 variants → JpegAnalyzer | DECODED | searchdll-family §4.2; rawsearch-carving §2 |
| Other verified keys | 0x46445025 (`%PDF`), 0x474E5089 (PNG), 0x21726152 (`Rar!`), 0x04034B50 (ZIP), TIFF family 0x2A004D4D / 0x2A4949 / 0x554949 / 0x4F524949 | u32 | registry keys | DECODED | rawsearch-carving--deep-dive.md §2 |
| ZIP anchor magics | 0x04034B50 (LFH), 0x02014B50 (CD, preferred), 0x06054B50 (EOCD) | u32 | FileZIPAnalyser entry points (FUN_1800176e0 / FUN_1800176b0 / FUN_180045690) | DECODED | rawsearchdll--zip-analyser-carving.md §1 |
| ZIP LFH sanity | version_needed ≤ 10 (+8, u16); extra/flags at +0x1A in [1, 0x102] | bounds | LFH acceptance checks | DECODED | rawsearchdll--zip-analyser-carving.md §1 |
| ZIP initial size estimate | sector_size << 7 (128 sectors; 64 KB at 512 B/sector) | bytes | initial guess only; final size = sum of parsed entries | DECODED | rawsearchdll--zip-analyser-carving.md §2 |
| ZIP zero-padding extension cap | 5,242,881 (0x500001) ≈ 5.24 MB | bytes | forward scan through sector-aligned zero padding after last entry | DECODED | rawsearchdll--zip-analyser-carving.md §3 |
| ZIP padding sector rule | trailing 16 bytes ([s-4],[s-8],[s-12],[s-16]) all zero → continue | 4 dwords | padding-extension validator per sector | DECODED | rawsearchdll--zip-analyser-carving.md §3 |
| ZIP result status codes | 0xD (indexless/no CD) vs 0x48 (full carve with CD) | status | result contract `*(param_2+3)` | DECODED | rawsearchdll--zip-analyser-carving.md §4 |
| Sector-size query | device vtable slot 5 (real sector size, 4Kn-correct); CellTest injects via +0xC | slot | all analysers | DECODED | rawsearchdll--zip-analyser-carving.md §4-5 |
| PST validator | ver 0x0E (ANSI, size @+0xA8) / 0x17 (Unicode, size @+0xB8); unknown ver → size floor 0x100000 (1 MiB); type_id 0x38 | bytes / id | FilePSTAnalyser (FUN_180041eb0) | DECODED | analyser-granular-batch1--pst-rar-mkv-heic.md §1 |
| RAR4 validator | magic 0x21726152 + marker u16 0x071A @+4 + ver byte 0 @+6; RARRawFileInfo alloc 0x128; entry-name buffer 272 B; type_id 0x3A | constants | RawSpeed::RARAnalyser (FUN_180012bb0 / FUN_180012d00) | DECODED | analyser-granular-batch1 §2 |
| MKV/EBML bounds | vint ≤ 8 bytes (mask 0x80 walk); element header ≤ 0x200; DocType 0x6D626577 ("webm") / 0x67805318 | bytes / u32 | FileMKVAnalyser (FUN_180016c70) | DECODED | analyser-granular-batch1 §3 |
| HEIC validator | brand 0x68656963 ("heic"); type 0x7C; HEICRawFileInfo alloc 0x128 | constants | FileHEICAnalyser | DECODED | analyser-granular-batch1 §4 |
| JPEG SOF check | marker 0xC0 with precision byte == 8 | bytes | JpegAnalyzer dimension check | DECODED | rawsearch-carving--deep-dive.md §6 (line 39653) |
| PDF grammar | `%PDF-` then `param_2[1]=='-'` version parse | string | PDF analyser | DECODED | rawsearch-carving--deep-dive.md §3 (lines 41230-41233) |

### C. Signature / config data (og-codebase text configs)

| parameter | value | unit | where used | evidence class | citation |
|---|---|---|---|---|---|
| raw_signs.json extensions | 139 (139/139 have `min`+`max`; 46 have tail signs; 199 header sign entries, 62 tail sign entries) | count | RAWSearchDLL signature DB (loaded at engine init, line 23836; hand-rolled istream tokenizer) | GT + DECODED | raw_signs.json (script recount); rawsearch-carving--deep-dive.md §3 |
| raw_signs.json min bound range | 1 … 10,240 | bytes | per-extension `min` (e.g. ifo=10240; prproj/vob/wpl=10240) | GT | raw_signs.json (sampled via script) |
| raw_signs.json max bound range | 51,200 … 204,800 | bytes | per-extension `max` (e.g. ifo max=204800) — artifact states bytes; unit for large formats (VOB max 200 KB) UNRESOLVED (may be sectors/KB — corpus does not disambiguate) | GT + DOC + UNRESOLVED-unit | config-data-reference.md §raw_signs; raw_signs.json |
| raw_signs.json confidence range | 0.50 … 1.00 (199 entries; mode-ish cluster 0.5-1.0, 14 entries at 1.00) | score | header+tail confidence combination ranks overlapping carves | GT | raw_signs.json (script histogram) |
| raw_signs.json example (ifo) | header "0,44564456,0.96" / "0,445644564944454f2d,0.90" / "0,445644564944454f2d56,0.84" | offset,hex,conf | DVD-Video IFO detection | GT | raw_signs.json; config-data-reference.md |
| FileFilter.xml category tree | 8 FileCategories / **1,481** `<Extention>` elements (**[CORRECTED]** from 1,489) | count | DRWUI CAdvanceFileFilterMgr + CClassify* Type view | GT + CORRECTED | CORRECTIONS.md #5; config-data-reference.md (§independent verification holds 1489 — superseded) |
| RawConfig.ini toggles | **34** (32 =1, 2 =0: STL, VPJ) (**[CORRECTED]** from 37) | count | per-format RAW carve on/off, loaded by RAWSearchDLL at line 13133 | GT + CORRECTED | CORRECTIONS.md #5; RawConfig.ini recount |
| usefullostfiles.xml | 27 `<ext>` entries (photos 12, video 9, documents 6 per artifact grouping) | count | "worth recovering" whitelist for lost-partition ranking | GT | filtering-priority--config-layer.md §1 |
| PriorityDisplayType.xml | 5 categories, 35 extensions, 2-digit `alias` sort keys (`00jpg`, `01png`, …) | count | Type-tree ordering | GT | filtering-priority--config-layer.md §2 |
| FilterFolder.ini noise lists | FolderName blocklist 4 entries + FileName blocklist 7 + FatFilterName ~16 (localized "New Folder" in 10 locales) + TxtViewFiles 119 extensions + SumaryFileType 10 groups | count | results-tree noise suppression | GT | filtering-priority--config-layer.md §3; FilterFolder.ini |
| EUUserData | 16,891 B magic/MIME DB; `doc` signs at offsets 0, 0, 512 | bytes | file-type ID for preview/repair routing — **[CORRECTED]**: NOT consulted by the RAW carving engine (sole consumer: DRWUI CHKRepairFileSign) | GT + CORRECTED | config-data-reference.md; CORRECTIONS.md #9 |
| Dict | 2,742 B / 228 password entries | count | password brute-force dictionary (BitLocker/encrypted recovery) | GT | config-data-reference.md §Dict |
| config.ini window | 1240x840 default, 800x600 min | px | UI main window | GT | config-data-reference.md §config.ini |
| config.ini languages | 22 | count | locale table | GT | config-data-reference.md §config.ini |

### D. SaveScan .rsf session format (DRWUI writer/reader)

| parameter | value | unit | where used | evidence class | citation |
|---|---|---|---|---|---|
| File magic | EA F4 B3 1B 05 43 B6 4A B4 B8 24 4A 33 D9 13 BB | 16 bytes | header + every record header | DECODED | rsf-format--scan-session.md §2 |
| Header constants | +0x10: 0x1F43 (8003); +0x14: 0xD739 (55097); +0x18: version 1; +0x84: 0x200 (512 unit size); +0x88: record count 4 | dwords | file header | DECODED | rsf-format--scan-session.md §2 |
| Record header size | 36 (0x24) | bytes | writer FUN_14051af90 / reader FUN_14051b0b0; records start at 0x8C | DECODED | rsf-format--scan-session.md §2.1 |
| Chunk payload max | 4,096 (0x1000) | bytes | chunk framing: u16 hdr, bit15 = compressed, bits 0-11 = payload_size−1 (payload ≤ 4096); total chunk = 2 + payload | DECODED | rsf-format--scan-session.md §3.1 |
| zlib level | 5 | level | CZlibCompressor init(5, 0x800000) per record | DECODED | rsf-format--scan-session.md §3.2 |
| Write staging buffer | 512 KB (0x80000) at obj+0x120; 4 KB input blocks | bytes | write-path chunk pump FUN_14051a190 | DECODED | rsf-format--scan-session.md §3.2 |
| Compress output buffer | 8,190 (0x1FFE) | bytes | write path; emit compressed only if smaller than raw | DECODED | rsf-format--scan-session.md §3.2 |
| Decompressor constants | state alloc 0x2548 (9,544 B); wbits 15; window 32 KB; 4 KB output | bytes | czlibdecompressor (0x58-byte state) | DECODED | rsf-format--scan-session.md §3.2 |
| CRSDataEx object size | 528,632 (0x81178) | bytes | session object | DECODED | rsf-format--scan-session.md header |
| Record 1 entry stride | 0xA8 (168) | bytes | "special partitions" list entries (FUN_140281e80 copies) | DECODED | rsf-format--scan-session.md §5.1 |
| Record 2 layout | signature 0x7F; volumeName[100] (strncpy 99); 147 B total | bytes | volume/session info | DECODED | rsf-format--scan-session.md §5.2 |
| Record 3 struct sizes | partition struct 0x6F5 (1,781 B) raw memcpy; volume-device blob 0x1518 (5,400 B) incl. 512-byte boot-sector snapshot | bytes | partition/volume context | DECODED | rsf-format--scan-session.md §5.3 |
| Record 3 sample arithmetic | 4 + 1781 + 5400 = 7,185 B | bytes | validated against sample | DECODED | rsf-format--scan-session.md §5.3 |
| Tree node sizes | CFileNode 0x93 (147 B); CFileSystemNode 0x290 (656 B) | bytes | record-4 tree serialization | DECODED | rsf-format--scan-session.md §5.4.1 |
| End-of-children sentinel | 0xFFFFFFFF | u32 | BFS child-list terminator | DECODED | rsf-format--scan-session.md §5.4.4 |
| Persisted type codes | 0 NTFS, 1 FAT, 3 RAW, 4 exFAT, 5 HFS+×2, 6 ReFS, 7 Btrfs, 8 EXT4, 9 Generic, 0xC ZFS; 0xB never persisted | u32 | content-object factory | DECODED | rsf-format--scan-session.md §5.4.5 |
| Has-children flag bit | 0x10 | bitmask | FLAGS u16 per class → drives BFS queue | DECODED | rsf-format--scan-session.md §5.4.5 |
| Save progress mapping | 40% + 50·processed/(2·total) → climbs 40%→~65% | percent | CFileNodeRS::SaveFileTree progress callback | DECODED | rsf-format--scan-session.md §5.4.4; rsf-record4--tree-node-grammar.md §5 |
| Restore progress mapping | 40 + 50·done/(total+done) | percent | reader mirror @186965 | DECODED | rsf-format--scan-session.md §5.4.4 |
| File-name sanitizer charset | `/ * : ? " < > \|` → `_` | char set | FUN_140286930 | DECODED | rsf-format--scan-session.md §5.5 |
| Empirical session bounds | record-4 sizes 36,001,842 / 29,894,861 / 226,686,612 B; 1,986,806 nodes total (267,886 / 218,513 / 1,500,407) | bytes / nodes | 3 shipped auto-save samples (no file-count cap hit) | GT | rsf-format--scan-session.md §5.4.6 |
| Record 2 elapsed stats | stat1 239,480 ms ≈ 4 min; stat2/stat1 ≈ 3.431 GHz tick ratio | ms / ticks | scan-session +0x30/+0x38 | GT + INFERRED (tick-counter reading, artifact flags it) | rsf-format--scan-session.md §5.2 |
| 5th record constant (variant path) | [552-byte struct] + [5400-byte blob] via FUN_1403f1180 | bytes | not in shipped auto-save samples | DECODED | rsf-format--scan-session.md §2.2 |
| DRWCfg.bin crypto (adjacent) | AES-256-CBC, key `XZJE151628AED2A6ABF7158809CF4F3C` (32), IV `XZJ2030405060708` (16), 0x80-byte blocks padded to 16-byte alignment | bytes | config cache (not scan path, listed for completeness) | DECODED | rsf-format--scan-session.md §6 |

### E. DRWUI orchestration, IPC, polling

| parameter | value | unit | where used | evidence class | citation |
|---|---|---|---|---|---|
| Engines loaded | 10 (incl. legacy Ext2SearchDLL reference) | count | FUN_14056c0d0 LoadLibraryW table at DAT_1425e6d30..78 | DECODED | DRWUI-exe--main-ui-architecture.md §9.2 |
| FS-code → quick factory | 0,1,2→FAT; 3→NTFS; 4,5→EXT2; 7→exFAT; 8→HFS; 9→EXT4; 10→ReFS; 13→ZFS; 3rd dispatcher→Btrfs | code map | FUN_140577d40 | DECODED | DRWUI-exe--main-ui-architecture.md §9.2 |
| Complete-scan engine set | NTFS+FAT+exFAT+ZFS+HFS+ReFS (all full mode) + RAW gated on settings field +0x60 | engines | FUN_140580720; RAW registered LAST; naming callback via vtable+0x48 | DECODED | DRWUI-exe--main-ui-architecture.md §9.2; rawsearch-carving §4 |
| Default sector size | 512 (0x200) | bytes | CGenericRecoveryController scan setup | DECODED | DRWUI-exe--main-ui-architecture.md §9.2 |
| FS type code (volume identity) | 3 = NTFS (code table across product; observed in rsf record 3) | code | partition struct +0x14 | DECODED | rsf-format--scan-session.md §5.3 |
| EuRdr IOCTL buffer sizes | 0x140320: 0x308B→8B; 0x140324: 0→0x1844B; 0x140328: 0x308B→0; 0x1404b0: 4B→var; 0x1404b4: 0x18B→4B; 0x140640/0x140644: 0→0 | bytes | CEuShare mrxioctl protocol (CTL_CODE device 0x14); driver slot table 0x180×8 | DECODED | DRWUI-exe--main-ui-architecture.md §9.3 |
| Preview TCP ports | 20171 (0x4ECB), or 20172 for second concurrent instance | port | VAPreviewListener (FUN_1403da0a0); WSAStartup(0x202); listen backlog = 1; 4 KB buffers | DECODED | DRWUI-exe--main-ui-architecture.md §9.5 |
| ZMQ control frames | 0x28-byte command frames; ZMQ_REP = 4; EINTR-class error 0x9523dfb triggers rebind | bytes | preview control channel | DECODED | DRWUI-exe--main-ui-architecture.md §9.5 |
| Child-process poll | STILL_ACTIVE 0x103 exit-code polling | status | preview helper supervision | DECODED | DRWUI-exe--main-ui-architecture.md §9.5 |
| Polling-timer census | 38 named `timeout()` consumers (repair progress ×8, add/save progress ×4+×4, doNextRepair ×2, slotTimerUpdateProgress ×2, slotTimerCheckConnectState ×2, …) | count | progress is pull-polled; only progress-push signal is sigPercentChange | DECODED | UIUX/25-connect-wiring-graph.md §3.3, §6 |
| Free-tier video preview cap | 15 s | seconds | QTimer on VideoPreviewWnd | DECODED | UIUX/18-preview-architecture.md |
| Thread census | 45 named thread classes / 45 creation sites (earlier census 44); CommonThreadPoolMgr shared pool (size undocumented) | count | whole app | DOC/DECODED | DRWUI-exe--thread-architecture.md §1-2 |
| Wiring census | 741 raw connect sites / 722 resolved / 444 unique pairs; clicked ×174, timeout ×38, finished ×33; doDispatchMessage ×15 subscribers | count | Qt signal wiring | DECODED | UIUX/25-connect-wiring-graph.md §1 |
| Live scan-phase observation | quick pass ≈ 21 s; deep/advanced pass entered at 9% observed; full session 14.7 min; 1,139,286 files / 147.12 GB found | seconds / percent | captured run (Ground truth) | GT | UIUX/dynamic-ground-truth--scan-phase-captured.md |
| config.ini scan defaults | showRaw toggle; BadSectorTip skip messaging | flags | scan settings | GT | config-data-reference.md §config.ini |

### F. Loader (DRW.exe / DRWLoader) and crash supervision

| parameter | value | unit | where used | evidence class | citation |
|---|---|---|---|---|---|
| Shared log mapping | 2 MB (0x200000) | bytes | CreateFileMappingA "DRW_{1E956C11-…}" | DECODED | DRW-exe--launcher.md §1-2 |
| Supervisor wait / log flush interval | 5,000 ms | ms | WaitForMultipleObjects([proc, crash, OOM], 5000); WAIT_TIMEOUT 0x102 → flush 2 MB mapping under DRWLOG mutex | DECODED | DRW-exe--launcher.md §2 |
| Auto-restart guard | bail after > 1 restart attempt (`1 < uVar17` break) | restarts | crash-loop protection | DECODED | DRW-exe--launcher.md §2 |
| STARTUPINFOA cb | 0x68 | bytes | CreateProcessA(DRWUI) | DECODED | DRW-exe--launcher.md §2 |

### G. Kernel driver EPMNtDrv (eprdtdrv.sys family)

| parameter | value | unit | where used | evidence class | citation |
|---|---|---|---|---|---|
| Sector size | 512 bytes hardcoded (`IoStatus.Information = Length << 9`); read length expressed in sectors; offset = absolute byte LBA | bytes / sectors | IRP_MJ_READ/WRITE sector passthrough (FUN_00011fd8 / FUN_00011de4); 4Kn normalization happens user-mode | DECODED | eprdtdrv-sys--driver-internals.md §3 |
| Pool tag | 0x72647365 ("esdr") | tag | all allocations (16-byte context, 0x400 name buffers) | DECODED | eprdtdrv-sys--driver-internals.md §1; epmntdrv-internals-v2 §2.1 |
| Device type / IO mode | FILE_DEVICE_UNKNOWN 0x22; DO_DIRECT_IO 0x10 (MDL direct IO) | flags | DriverEntry | DECODED | eprdtdrv-sys--driver-internals.md §1 |
| Disk number bound | DiskNum < 200 | disks | CREATE branch B path parse | DECODED | eprdtdrv-sys--driver-internals.md §2 |
| Open retry | fallback `\Device\Harddisk{D}\DR{P}` — retry once, then give up | retries | CREATE branch B | DECODED | eprdtdrv-sys--driver-internals.md §2 |
| Per-open context | 0x10 (16) bytes {PDEVICE_OBJECT top, LONG mode} | bytes | CREATE path allocation | DECODED | epmntdrv-internals-v2 §3 |
| IOCTL codes | 0x60002400 (GetProcName: PID in → image path; 0x400 esdr buffer; ZwQueryInformationProcess 0x1B), 0x60002404 (GetFileObjName: out ≥ 0x208 = 260 WCHARs; path ≤ 0x3F0 wchars), 0x60002408 (GetDiskContextMode 4 B); all other → passthrough | codes / bytes | IRP_MJ_DEVICE_CONTROL (FUN_00011bcc) | DECODED | eprdtdrv-sys--driver-internals.md §4; epmntdrv-internals-v2 §2, §6 |
| Completion contract | free MDL chain, KeSetEvent(event, 1), IoFreeIrp, return 0xC0000016 (STATUS_MORE_PROCESSING_REQUIRED); io_info = sector count << 9; STATUS_INVALID_PARAMETER 0xC000000D on volume-open failure | constants | FltReadWriteSectorsCompletion (FUN_00011844) | DECODED | epmntdrv-internals-v2 §1, §3 |
| Volume path prefix | "\Volume" (7-wchar literal compare), min 2 wchars | wchars | CREATE branch A | DECODED | epmntdrv-internals-v2 §3 |
| Function count per driver | 39 functions (4 identical builds: eprdtdrv, eprdtdrv_win7older, ebrntdrv, epmdkdrv) | count | identity | DECODED | eprdtdrv-sys--driver-internals.md §8 |

### H. Family-level engine constants (cross-engine, for parity completeness)

| parameter | value | unit | where used | evidence class | citation |
|---|---|---|---|---|---|
| Plugin contract | exactly 2 factory exports per FS DLL (EUCreate<FS>Searcher / EUCreate<FS>QuickSearcher); 9 FS DLLs + RAW extras (6 exports) | count | all engines | DECODED | searchdll-family--architecture.md §1 |
| exFAT quick-search object | 0x8E0 | bytes | exFAT QuickSearch controller | DOC | searchdll-family--architecture.md §7 checklist |
| Btrfs superblock location | 0x10000 (64 KB) | offset | BtrfsSearchDLL | DOC | searchdll-family--architecture.md §3 |
| ZFS uberblock magic | 0xBAB10C | u32 | uberblock ring / txg selection | DOC | searchdll-family--architecture.md §7 checklist |
| ext4 superblock magic | 0xEF53 | u16 | EXT4SearchDLL | DOC | searchdll-family--architecture.md §7 checklist |
| ext4 journal gate | jsb magic 0xC03B3998 + blocktype ∈ {3,4}; blocks in [s_first, s_maxlen) feed directory parser — no commit/revoke handling **[CORRECTED]** | constants | FUN_18000e5b0 + FUN_18000e890 (:12159-12368) | DECODED + CORRECTED | CORRECTIONS.md #6 |
| FAT12 BAD-cluster handling | BAD cluster 4087 followed RAW (garbage-tolerant continuation), no canonicalization at 12-bit boundary **[CORRECTED]** (og behavior; core canonicalizes — registered delta) | cluster code | IFATTable decompile sites | DECODED + CORRECTED | CORRECTIONS.md #3 |
| ext4 backup-superblock positions | 8193, 32768, … — UNVERIFIED for the engine (kernel-knowledge overreach, no such constants in EXT4SearchDLL) | sectors | — | UNRESOLVED | CORRECTIONS.md #4 |
| FAT deleted-entry marker | 0xE5 (six sites in FAT engine) | byte | FAT dir-entry filters | DOC | searchdll-family--architecture.md §7 checklist |
| Engine sizes (funcs/lines) | NTFS 1,931/62,394; RAW 1,921/80,614; FAT 1,265/64,658; exFAT 1,299/58,043; ZFS 981/45,364; HFS+ 665/22,304; ReFS 629/20,270; EXT4 475/18,071; Btrfs 452/18,626 | count | engine census | DECODED | per-engine-function-map.md §1 |

## CORRECTIONS APPLIED (summary)

Rows from `re-workspace/artifacts/CORRECTIONS.md` that touch numeric parameters in this sheet:
#1 no 0xFFF resident $DATA cap (std::string destructor artifact); #2 FUN_180041970 is the
base-record test, not in-use; #5 FileFilter 8/1,481 and RawConfig 34 (recounted here by
script: 34 toggles = 32 on / 2 off — STL, VPJ); #6 ext4 journal gate constants; #7 viability
gate is strict `0x3FF < size`; #9 EUUserData never reaches RAW carving (GetRawUserInfoMap is
scan-output statistics, cleared per searcher init). Additionally the rsf artifact's own
corrections register (not CryptoAPI-encrypted; zlib-chunked) is folded into section D.

## PARAMETERS THE CORPUS DOES NOT DOCUMENT

Parameter categories from the parity task with NO corpus evidence — mark UNRESOLVED in the
parity plan rather than inventing values:

1. **Engine read-retry counts / bad-sector retry budgets** — behavior ("skip bad sectors",
   Fixup failure → record skipped, never aborts; EXT4 CatchBuffer proxy exists) is documented,
   but no numeric retry count, timeout, or skip budget appears anywhere. Only documented
   retry: the driver CREATE fallback (1 retry) and DRWLoader restart guard (1).
2. **Queue depths / thread-pool sizes** — CommonThreadPoolMgr exists; no worker count,
   queue capacity, or backpressure value is decoded. No engine-side work-queue depth.
3. **Time bounds on scans** — no overall scan timeout, no per-phase timeout, no NAS/scan
   connect timeout *value* (connect-cancel threads exist; "server response timeout" appears
   only as a merged string literal). Only time values: 5,000 ms loader flush, 15 s preview cap.
4. **Polling intervals for the 38 timeout() consumers** — the census lists consumers, but
   QTimer intervals (except the 15 s video-preview timer) are not decoded.
5. **File-count bounds / result caps** — no cap constant; the shipped sessions prove ≥1.99 M
   nodes serialize fine, but no documented limit or pagination threshold.
6. **Quick→deep transition threshold** — no numeric trigger; the two-phase model is
   UI-driven (CQuickScanCompleteWnd always offers Advanced Scan). The 9% / 21 s quick-pass
   figures are one captured run [GT], not thresholds.
7. **RAW carve stride / unallocated-cluster walk granularity** — "carves across unallocated
   clusters + free space" but no stride, cluster-batch size, or alignment constant for the
   outer walk (only per-analyser caps like the ZIP 5.24 MB padding cap and the 128-sector
   initial estimate).
8. **raw_signs.json min/max unit semantics for large formats** — file values sampled
   (max 204,800) with the artifact claiming "bytes"; whether some entries are sector/KB
   counts is unresolved (VOB max of 200 KB as bytes would be implausibly small).
9. **Memory-adaptive batch sizing formula** — GlobalMemoryStatus logging is decoded, but the
   actual adaptation thresholds/formula for batch sizes are not.
10. **MFTMirr usage bounds** — "first 4 MFT records at volume mid-point" is stated, but no
    decoded constant for how many mirror records the engine actually consumes/validates.
11. **Cancel-check cadence beyond per-record** — the deleted-batch loop checks the cancel
    callback per record (documented); cadence for other engines/phases is not.
12. **Compression chunk emission threshold beyond "smaller than raw"** — no hysteresis or
    minimum-ratio constant for the stored-vs-deflated decision.

*Generated by reference-extraction Agent C. Sheet lives at
`/home/z/my-project/DiskWizard/worklog/REF-PARAMETERS.md`; only file written this session.*
