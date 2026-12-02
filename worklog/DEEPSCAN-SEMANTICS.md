# DEEPSCAN-SEMANTICS — What the corpus actually documents about the reference's DEEP/COMPLETE NTFS scan

Date: 2026-12-02. Evidence agent, clean-room port scoping session. Corpus:
`/home/z/my-project/repos/DiskWizard_research` (read-only). Purpose: establish, cite-backed,
WHAT IS DOCUMENTED about the reference product's COMPLETE/deep scan mode for NTFS, so a
"deep scan" port (raw-sector scan for orphaned FILE records merged with the MFT-walking
quick scan) can be scoped against real evidence. Factual evidence only; no design proposals.
Every claim carries `file + function + address/line`. "UNRESOLVED — corpus does not document"
marks genuine gaps.

**Citation conventions** (paths relative to the corpus root unless absolute):
- **[SD]** = `re-workspace/reversed/ghidra-searchdll/NTFSSearchDLL_decompiled.c` (1,931 fns / 62,394 ln; Ghidra address `0x1800xxxxxx` = `FUN_1800xxxxxx`)
- **[HD]** = `re-workspace/reversed/ghidra-searchdll/HFSPlusSearchDLL_decompiled.c`
- **[DU]** = `re-workspace/reversed/ghidra-drwui/DRWUI_decompiled.c` (119,182 fns / 2.38M ln)
- **[GT-LOG]** = `og-codebase/log/DRWUI.log` (vendor QA session log, shipped in corpus)
- Corpus docs: `architecture/…`, `re-workspace/artifacts/…` (cited §section and, where the
  artifact has line-stable content, quoted string IDs)
- Port-repo sheets (accumulated prior knowledge, NOT corpus): `worklog/REF-SCAN.md`,
  `REF-NTFS.md`, `REF-NTFS-DEEP.md`, `REF-INVENTORY.md`, `REF-PARAMETERS.md` — cited as
  "sheet REF-…". REF-NTFS-DEEP cites the two EXTERNAL OSS repos under
  `/home/z/my-project/refs/` (ntfs-recover, mft-rescue), which are prior-art references,
  not vendor code.

**Naming note (verified this session)**: the corpus decompile exports are named
`DWCreateNTFSSearcher` / `DWCreateNTFSQuickSearcher` ([SD] :33/:52 — de-branded re-upload;
some corpus docs and sheets use the pre-rename `EUCreate*` spelling; same functions).

---

## Q1. What does COMPLETE (deep) do for NTFS that QUICK does not?

### 1.1 Object identity and vtable layout (code-verified this session)

- **Factories** [SD]: `DWCreateNTFSSearcher` @ :33-45 — `FUN_18002be40(0x940)` (2,368 B) →
  ctor `FUN_180007ba0` @ :5914-5995+. `DWCreateNTFSQuickSearcher` @ :52-61 —
  `FUN_1800014a0` @ :339-396 (0x4E0 B = 1,248 B). Doc: `re-workspace/artifacts/SearchDLL/
  ntfs-engine--deep-dive.md` §1; family doc `searchdll-family--architecture.md` §1/§5.
- **Complete controller** `CNTFSSearchController` (ctor `FUN_180007ba0`): primary vtable
  `ICompleteFileSystemSearchController::vftable` → `CNTFSSearchController::vftable`
  @ :5926-5929; **secondary base `IBuildVolumeBitmap::vftable` →
  `CNTFSBuildVolumeBitmap::vftable` installed at +0x37/+0x38** @ :5992-5995 — the complete
  controller multiply-inherits the volume-bitmap builder [SD; doc: ntfs-engine--deep-dive
  §1, verification ledger "DWCreateNTFSSearcher (line 39) + ctor FUN_180007ba0 (5928-5995)"].
- **Quick object** `CNTFSQuickSearch` (factory `FUN_1800014a0`): installs ONLY
  `IQuickFileSystemSearchController::vftable` → `CNTFSQuickSearch::vftable` (@ :354-361);
  **no IBuildVolumeBitmap secondary vtable** — the volume-bitmap build is complete-scan
  only [SD :339-396; doc: ntfs-engine--deep-dive §5; sheet REF-NTFS §1.4].
- Object sizes: complete 0x940 / quick 0x4E0 [SD :37 vs :343; doc: ntfs-engine--deep-dive §5
  table; sheet REF-NTFS constants table "0x940 / 0x4E0"].

### 1.2 Behavioral deltas (documented)

- **Quick** (`CNTFSQuickSearch(Base)`): "direct $MFT record enumeration including deleted
  records (fixup-aware), reconstructs paths from parent-reference chains" [doc:
  ntfs-engine--deep-dive §5 table; searchdll-family--architecture.md §5 "Quick scan vs deep
  scan (class structure)"]. Quick scan reads the boot sector first (to locate $MFT), then
  MFT records, cluster-strided aligned reads [doc: ntfs-engine--deep-dive §8; sheet
  REF-NTFS §1.3].
- **Complete** (`CNTFSSearchController`) adds, per the same §5 table: **full walk +
  $Bitmap volume bitmap build (IBuildVolumeBitmap secondary vftable) + USN journal
  cross-check (`$UsnJrnl` strcmp sites 9070/19761/19868/20282) + orphaned-record sweep +
  attribute-stream assembly (CResidentNTFSDataRunList / CNoneResidentNTFSDataRunList)**;
  plus **$MFTMirr cross-reference — "the first 4 MFT records' backup at volume mid-point —
  as a repair/verification source when primary records fail fixup"** (sites 52032/52102)
  [doc: ntfs-engine--deep-dive §5 + ledger rows "$MFTMirr cross-reference | 52032/52102"].
- Deleted-file scoring in the complete path: per-run `bitmap->Test(sector)` +
  cached-node lookup → per-file readable-extent ratio, decided at scan time
  (`FUN_18002c2e0` bit test; walk at [SD] :21196-21215) [doc: ntfs-engine--deep-dive §4;
  sheet REF-NTFS §6 viability model].
- Engine-internal extras decoded for the complete/deep controller (sheet REF-NTFS §11,
  all [SD]): USN chain (`FUN_180018a80`/`FUN_180018d80`/`FUN_1800190d0`/`FUN_1800193c0`/
  `FUN_180019570`/`FUN_1800196d0`/`FUN_1800198a0`, orchestrated by `FUN_180018740` at
  controller open :757); raw-sector $LogFile/RSTR-anchored MFT search `FUN_18000c890`
  @ :9452+ (see Q2); MFT-candidate run walker `FUN_18001a980` @ :20957 feeding the
  deleted-batch loop `FUN_18001acc0` @ :21095-21302 with the full viability model;
  fragmented-$MFT $ATTRIBUTE_LIST chain (`FUN_18001a540` @ :20769-20870).
- **Which of these deep extras run in the quick phase vs the deep phase vs always at
  controller open: UNRESOLVED — corpus does not document** a per-phase dispatch table for
  these functions (sheet REF-NTFS "Confidence & gaps" item 4; sheet REF-SCAN open question 10
  "Advanced-scan stage ordering/concurrency … per-stage weights unmapped").

### 1.3 The "fastsearch" default (code-verified this session)

- `GetPrivateProfileIntW(L"search", L"fastsearch", 1, <exe-dir>Config.dat)` read inside
  controller init `FUN_180009350` @ [SD] :7163, stored as UINT at controller **+0x124**
  @ :7164; ctor default `*(u32*)(this+0x124) = 1` @ :5963 — **default ON** [SD; doc:
  ntfs-engine--deep-dive §5 table ("Config gate" row) + §10 ledger "fastsearch config
  default ON … line 7163"; sheets REF-SCAN §1.6, REF-NTFS §11, REF-PARAMETERS §A row
  "Quick-scan config default"].
- **What the flag actually gates: UNRESOLVED — corpus does not document.** In [SD] the
  value is only written (:5963 default, :7164 config override); no read-site/branch was
  decoded (verified by grep over the whole decompile this session: all `0x124` hits are
  writes, or slot-indexed members of other objects). The corpus presents it as "the
  engine-side quick config gate" (sheet REF-SCAN §1.6/§3.7) without naming the toggled code
  path.

### 1.4 Host-side mode dispatch (DRWUI — code-verified this session)

- Quick: FS-code → factory map `FUN_140577d40` (FS code 3 = NTFS →
  `GetProcAddress(h, "DWCreateNTFSQuickSearcher")`) [doc: `architecture/04-recovery-workflow.md`
  §3.2; `re-workspace/artifacts/DRWUI-exe--main-ui-architecture.md` §9.2 table].
- Advanced/complete set builder — **address note**: corpus docs cite `FUN_140580720`
  (04-recovery-workflow §3.3; DRWUI artifact §9.2; rawsearch-carving--deep-dive §4); in the
  current corpus decompile, `FUN_140580720` @ [DU] :916443 is a different (caller-level)
  function, and the factory-sequence body is **`FUN_140581500` @ [DU] :917020-917327**
  (verified this session; the doc's address is from an earlier decompile revision). Body:
  NTFS (:917068) → FAT (:917101) → exFAT → ZFS (gated on `config/version.ini` presence,
  `FUN_14057f9b0` @ :917180) → HFS → ReFS (:917236) appended to a `std::list`; then
  `lVar8 = FUN_1400b1f30(); if (*(int*)(lVar8+0x60) != 0)` @ :917268-917269 gates
  `DWCreateRAWSearcher` (:917273) — **RAW registered LAST** — with the
  `std::function<string(string,string)>` naming/filter callback (`FUN_140161fb0`)
  registered via vtable+0x48 @ :917296; final `(*(vtable+0x20))(searcher,
  *(u32*)(param_1+0xe8))` @ :917312 passes the scan mode. "Advanced scan = ALL FS
  engines in full mode + RAW carving engine, in parallel" [doc: 04-recovery-workflow §3.3].
  The advanced set is only built behind a pre-gate (`FUN_140308240(param_1+0x170)` @
  :917048 + ini key `bAddSpecifyDirFilter` (default 1) @ :917062 + field +0x1a1 @
  :917064).
- The scan-mode value enumeration passed at vtable+0x20: **UNRESOLVED — corpus does not
  document** (sheet REF-SCAN §3.8: `ScanThread type` 0=quick / 1=deep / 5=whole-device
  observed in [GT-LOG]; values 2/3/4 and the m_iScanType/nStatus enums not decoded).

---

## Q2. Is a raw-SECTOR scan for orphaned FILE records ("FILE" + fixup at MFT-record-size
stride across the volume) documented ANYWHERE as the reference's behavior?

### 2.1 Verdict

**NO — UNRESOLVED as reference behavior: the corpus does not document any whole-volume
scan at MFT-record-size stride for the "FILE" signature with fixup validation as the
reference product's behavior.** What the vendor engine actually contains (all verified in
[SD] this session):

1. **The only sector-strided raw scan in the NTFS engine is `FUN_18000c890`
   @ [SD] :9452-9880, and it anchors on $LogFile restart pages, not FILE records.**
   Byte-exact checks inside the per-sector loop: magic `*p == 0x52545352` ("RSTR") at
   offset 0 AND wide "NTFS" `p[0x12] == 0x5300460054004e` at +0x90 @ :9582-9583; an
   8-sector USN pattern — tails at `p+0x1FE` compared against the USN at `p+0x1E`, stride
   0x100, loop `< 8` @ :9584-9590. Sectors already claimed by a volume bitmap are skipped
   (`FUN_18002c2e0(param_4, sector)` bit test + secondary-map claim check @ :9685-9692).
   Hits are collected into a candidate list capped at 500,000 entries @ :9623-9637 and into
   0x28-byte {start,end} range records at controller+0x7f8/+0x800 @ :9596-9621. Purpose
   (sheet
   REF-NTFS §7c, the only place this function is documented — the corpus artifacts
   themselves are silent on it): **locate the MFT region on damaged volumes ($LogFile
   physically follows $MFT)** — i.e. it is an MFT-LOCATOR, not an orphaned-record sweep.
   It has no direct call-site in the decompile (invoked virtually; single definition at
   :9452, no other reference found by grep — dispatch table not decoded:
   UNRESOLVED).
2. **The complete-scan "orphaned-record sweep" reads records out of candidate FILES' data
   runs, not by striding the volume.** `FUN_18001a980` @ [SD] :20957-21046 walks a linked
   list of `CNTFSFileProperties` candidates (vftable test @ :20989; runlist via
   `FUN_180033aa0` @ :20995), and for each **non-sparse run** (`*run != -1 && 0 < run[1]`
   @ :21004) reads the run's extent in ≤0x8000-unit chunks (device vtable+8 @
   :21021-21024) feeding the record batch loop `FUN_18001acc0` @ :21024, which validates
   each record-slot: magic `0x454c4946` @ :21152, fixup `FUN_180041bb0` @ :21153,
   corruption/metafile/base-record tests @ :21154-21155 (sheet REF-NTFS §6). Driver: called
   from `FUN_180016750` @ :17984 (the chunked MFT-read function, :17843+, which first
   processes the candidate properties list then invokes the run walker on the +0x65
   sub-object).
3. A third record-ingestion site, `FUN_18002a780` @ [SD] :34079-34200, parses buffers that
   EMBED records and checks the **"FILE0"** variant (`*_Src != 0x454c4946` with
   `*(char*)(param_2+0x5c) != '0'` probe @ :34153-34154; acceptance window `0x70 < len <
   0x400` with `*_Src == 0x454c4946 && *(char*)(_Src+4) == '0'` @ :34160-34161), wrapping
   accepted records via `FUN_1800431d0` @ :34163 and building properties via
   `FUN_180006db0` @ :34171 — again parsing supplied buffers, not striding the volume.
   ('FILE0'/BAAD discrimination doc: sheet REF-NTFS §2; corpus doc-only in
   `ntfs-engine-algorithms-v2--deleted-viability.md` §5.)
4. Fixup semantics of the reference (contrast for any port): the validator
   `FUN_180041bb0` @ [SD] :52513-52543 accepts a record **iff the attribute walk
   (`FUN_180041370`) passes — a USN mismatch is SWALLOWED** (sheet REF-NTFS §2; apply chain
   `FUN_180041a20` :52442-52468 restores all sector tails; USN check `FUN_1800411f0`
   :52119-52139 covers only the first two sector tails).

### 2.2 Where the whole-volume "FILE"-stride scan IS documented — external OSS prior art only

The raw-sector orphaned-FILE-record scan (signature + fixup at record-size stride across
the volume) is documented **only in the two EXTERNAL OSS reference repos** collected as
prior art in the port-repo sheet `worklog/REF-NTFS-DEEP.md` — these are NOT the vendor's
code and NOT part of the vendor corpus:

- **ntfs-recover** (mjgil-rust/ntfs-recover, local checkout `/home/z/my-project/refs/
  ntfs-recover`): `scan_chunk` at `src/scanner.rs:314-358` — quoted verbatim in
  REF-NTFS-DEEP.md §1.1 (sheet lines 90-117): `has_file_signature(slice) &&
  validate_mft_record(slice)`, `pos += record_size` stride at scanner.rs:355; driven by
  `scan_device` `src/scanner.rs:263-296` (64 MiB chunks, rayon 1 MiB sub-chunks, whole
  device from offset 0). Candidate validation `validate_mft_record`
  `src/parser/mft_record.rs:115-134` (magic + allocated-size + first-attribute-offset
  bounds; sheet lines 123-145) — **no fixup in the gate**; the USA fixup is applied
  post-acceptance with the error swallowed (`let _ = apply_fixup_array(...)`,
  mft_record.rs:99-112, sheet §2.1 lines 254-264).
- **mft-rescue** (hasithahaththella/mft-rescue, local checkout `/home/z/my-project/refs/
  mft-rescue`): `scan_mft` at `recovery/ntfs_recover.py:420-481` — quoted verbatim in
  REF-NTFS-DEEP.md §1.2 (sheet lines 166-196): record-size-aligned positions only
  (`for local in range(0, len(buf) - record_size + 1, record_size)`, line 445),
  `parse_record` at ntfs_recover.py:180-292 requires the fixup to SUCCEED for a record to
  count (line 184 → `_apply_fixup` returns False → None → dropped). The
  **fixup-required filter** is `_apply_fixup` at `recovery/ntfs_recover.py:66-88`, quoted
  verbatim in REF-NTFS-DEEP.md §2.2 (sheet lines 280-304); the coverage-matrix row "USA
  fixup … YES (mandatory — rejects torn)" is REF-NTFS-DEEP.md §0 table row 2 (sheet line 67).
- Alignment caveat for both (REF-NTFS-DEEP.md §1.1 "Shared weakness (alignment)", sheet
  lines 203-208): both scanners assume records are `record_size`-aligned from device
  offset 0 (`scanner.rs:326/355`; `ntfs_recover.py:445`).

So: a deep-scan port's "raw-sector scan for orphaned FILE records merged with the
MFT-walking quick scan" has **no vendor-behavior precedent in the corpus for the
stride-scan half**; its documented precedents are (a) the vendor's RSTR-anchored
MFT-locator + candidate-run walker (Q2.1) and (b) the external ntfs-recover/mft-rescue
scanners (this section).

---

## Q3. Advanced/deep pipeline order: how structured engines and the carving engine combine;
the documented merge/classify/filter stages

### 3.1 Engine list and order (code-verified, see §1.4)

- Full searcher set appended to a `std::list` in `FUN_140581500` @ [DU] :917020-917327:
  NTFS, FAT, exFAT, ZFS (version.ini-gated), HFS, ReFS, then **RAW LAST** behind the
  settings gate `FUN_1400b1f30()+0x60` @ :917268-917269 [SD-side doc: rawsearch-carving
  --deep-dive.md §4 "The RAW searcher is registered LAST in the advanced-scan engine list
  (DRWUI FUN_140580720) when the settings gate at +0x60 is enabled"; 04-recovery-workflow
  §3.3]. "Advanced scan = ALL FS engines in full mode + RAW carving engine, in parallel"
  [doc: 04-recovery-workflow.md §3.3]. RAW receives the naming/filter callback via
  vtable+0x48 (carved-file naming policy, e.g. "File0001.jpg", lives in the UI) [doc:
  rawsearch-carving--deep-dive §4; 05-scan-engine-architecture.md §6].
- **Parallelism/stage ordering between the structured re-scan and RAW carving:
  UNRESOLVED — corpus does not document** whether the engines run concurrently across the
  range or phased per region (sheet REF-SCAN open question 10). The 04-recovery-workflow
  §4 heading says "Two complementary mechanisms run concurrently", the §3.3 doc says "in
  parallel" — but no scheduler/sequencing decode exists.
- Carving scope: "RAW pass: RAWSearchDLL carves by signatures across unallocated clusters
  (volume bitmap from FS engine) + free space" [doc: searchdll-family--architecture.md
  §6.4]. Per-extension runtime gate: `config/RawConfig.ini` — 34 toggles (errata #5; loaded
  at [RD] :13133) [doc: rawsearch-carving--deep-dive §4; sheet REF-INVENTORY §1 errata
  map #5]. Signature DB raw_signs.json: 139 extensions, per-ext header/tail hex + offset +
  confidence + min/max size, loaded at engine init ([RD] :23836) [doc:
  rawsearch-carving--deep-dive §3 layer 1; 04-recovery-workflow §4b]. EUUserData is NOT a
  RAW input (errata #9 — sole consumer DRWUI CHKRepairFileSign; `GetRawUserInfoMap` is
  scan-OUTPUT statistics) [sheet REF-INVENTORY §1 errata map #9; rawsearch-carving §1].

### 3.2 Merge (engine-side)

- Each engine controller IS the directory-tree builder: multiple inheritance
  `I(Quick|Complete)FileSystemSearchController` + `IDirecotryTreeBuilder` [RTTI sic] →
  `DetourDirectoryTree` decorator intercepts node insertion for **progress + dedup +
  raw/structured merge** [doc: 05-scan-engine-architecture.md §3; constructor vtable
  sequence verified in HFSPlusSearchDLL decompile: `param_1[0x1d] =
  DetourDirectoryTree::vftable` [HD] :1254/:1423, unwrap check `ppuVar8 ==
  DetourDirectoryTree::vftable` [HD] :470].
- Merge rule: "**structured nodes win; carved nodes attach as 'File Path Lost' /
  'Reconstructed' / 'Other deleted files' branches (LostTreeModel/LostTableModel)**" [doc:
  05-scan-engine-architecture.md §7.3; rawsearch-carving--deep-dive §4 "carved attaches
  as 'Other deleted files'"]. Carved nodes feed `IRawDirectoryTreeBuilder` → "Lost" flat
  views [doc: 05-scan-engine-architecture §6].

### 3.3 Post-merge pipeline stages (documented order)

`05-scan-engine-architecture.md` §5-§7 + `04-recovery-workflow.md` §5 (both docs; class
names RTTI-verified):
1. Engine tree builders produce nodes: path chain, name, size, timestamps, attributes,
   deletion state, extents/datarun (for recovery IO).
2. DRWUI `CDirectoryTreeManager` ingests engine trees; `CBtrfsQuickTreeBuilder`
   special-case; `IRawDirectoryTreeBuilder` for carved items.
3. Merge (§3.2 above).
4. Classification: `CSetClassifyThread` applies FileFilter.xml — 8 categories /
   1,481 extensions (errata #5) — → `CClassifyLeftTreeView`/Type view.
5. Validation: `CCheckNodeThread(s)` / `CheckAnsyncToListThread`
   ("SearchDataSource::OnCheckNode") verify per-node recoverability (extent readability,
   size sanity).
6. Filtering: `CAdvanceFileFilterMgr` + FilterFolder.ini junk rules; advanced filter =
   extension/size/date (CAdvancedFilterBtn, CFilterGuideWnd); runs in `CSetFilterThread`.
7. Sorting/selection/thumbnails: `CSortNodeThread`, `CSelNodeThread`,
   `CGetListThumbnailThread`.
8. Progress UI through it: `CUIScanProgressInfo` ("%1 file chunks scanned...", "%1 files
   %2 have been found."); quick completion → `CQuickScanCompleteWnd`; auto-recover →
   `CAutoRecoverMgr` (state 5 "Auto_Trigger_Recover").
- Results streaming (during-scan cadence): engine → `CUISink` singleton event hub →
  `sigInsertNode(CFileNode*,CFileNode*)` → tree slot `OnSinkInsertNode`
  ([DU] FUN_140a9c2b0) with QTimer coalescing; tree-batch size ~1000 items per BuildTree
  cycle [doc: `re-workspace/artifacts/UIUX/20-moc-surface-sink-architecture.md` §3-§4;
  GT log/DefaultLog via sheet REF-SCAN §6].

---

## Q4. Scan-phase/progress contract for deep scan, and the quick→deep transition trigger

### 4.1 What the UI shows during a deep scan (phases, counters)

- Status-line strings, verbatim (Qt string table `re-workspace/reversed/DRWUI.exe/
  qt_strings_english.txt`; string IDs cited via sheet REF-SCAN §4.1): "Quick Scanning %1,
  Files Found:" (:898); **"Advanced Scanning %1, Files Found:" (:172)**; "Scan Paused %1,
  Files found:" (:1098); "Scan Stopped, Files Found:" (:1101); "Scan Completed, Files
  Found:" (:1095); "Estimated Time for Advanced Scan:" (:204); sector ticker "Reading
  sector: %1/%2" (:913); milestone "%1 file chunks scanned..." (:30) [doc + GT:
  `re-workspace/artifacts/UIUX/08-scan-phase-deep-dive.md` §1].
- Live sub-phase indicators during the advanced phase (dynamic capture + UIUX 08 §1-§2):
  circular % gauge (`RadiusProgressBar`), file counter + byte total ("Advanced Scanning,
  Files Found: 1139157 (143.74 GB)"), sector ticker ("Reading sector:
  134316032/31413598"), current-path strip ("Searching: <file path>"), disk-map
  (`AnalysisGridWidget`, 54 v-methods), and during the partition-search stage
  **"Scanning disk sectors: %1"** under the "Smart Partition Scanning" frame
  (`CPartitionScanFrame`) [GT: `re-workspace/artifacts/UIUX/dynamic-ground-truth--scan-phase
  -captured.md` §2, §7-§8 addenda; UIUX/08 §2].
- Progress is **per-phase, not cumulative**: gauge read 9% at t+75 s while the quick pass
  was already finished (1.11 M files already in tree); 21%/34% mid-advanced; completion →
  "Congratulations! Scan Completed!" modal + "Scan Completed, Files Found: 1139286
  (147.12 GB)" after an "Organizing found files..." (tree-building) phase [GT:
  dynamic-ground-truth--scan-phase-captured.md §3.1, §7-§8; UIUX/08 §3].
- Remaining-time model: "Remaining time: 07m43s" at 34% — GT artifact infers a linear
  sector-throughput model; **exact formula UNRESOLVED — corpus does not document** (sheet
  REF-SCAN §4.3 + open question 1).

### 4.2 The quick→deep transition (verified against [GT-LOG] this session)

**Verdict (sheet REF-SCAN §3, confirmed by direct log read): AUTOMATIC, engine-driven, on
quick-scan completion. Not user-driven, not threshold-based.**

- Both phases registered at scan START: `CDoScanPartition::DoScan` logs `Quick scan
  StartSector=705794048, TotalSector=270977023` AND `Deep scan StartSector=705794048,
  TotalSector=270977023` (same range, before any scan thread) — [GT-LOG] :48-49 (verified;
  three independent scans in the shipped log all paired, sheet REF-SCAN §3.1).
- Transition sequence, verbatim timestamps [GT-LOG] :55-70 (verified this session):
  `ScanThread type=0` (quick, :57) → `UpdateScanFinishedInfo:498` (quick done, :58-59) →
  `bottomarea.cpp, 838 nStatus=2, m_iScanType=1` → `:856 nStatus=2, m_iScanType=2`
  (:60-61) → `CScanMgr::doStartLogic:950` again + `bottomarea.cpp, 477 m_iScanType=2`
  (:64-65) → `ScanThread type=1` (deep starts, :69) → deep pass inserts whole-disk ghost
  partition `Insert lost partition … StartSector=0, TotalSector=270977023` (:70). Deep
  follows quick completion ~1-7 s later, no dialog click, in every observed session
  (identical pattern at :214-224 and :377-388; sheet REF-SCAN §3.2).
- Single-click runtime proof: one injected click on "Search for Lost Data" → 75 s later the
  gauge already reads "Advanced Scanning, 9%" with quick results in the tree [GT:
  dynamic-ground-truth--scan-phase-captured.md §3.1, §8].
- UI wiring of the gate: `sigQuickScanFinished(int)` --×2--> `onQuickScanCompleted(int)`
  [DU] connect sites :1106543-1106577 [doc: `re-workspace/artifacts/UIUX/
  25-connect-wiring-graph.md` §3.1 "the two-phase gate"; raw evidence
  `re-workspace/raw-evidence/ui-wiring/connect_wiring_graph.json` :586/:635].
- Boundary surface: `CQuickScanCompleteWnd` — "Quick Scan Completed" / "You may now" /
  CTA "Recover Found Deleted %1 files %2" (:927) + coaching "Tips: Advanced Scan is trying
  to find more other lost files for you while recovering." (:1321) — advanced scan
  continues in the background while the user may already recover [strings + UIUX/08 §4].
- **Not a threshold**: no file-count/corruption/emptiness threshold documented; the
  transition fired at quick counters matched=36/total=9423 [GT-LOG] :62, and in the SD-card
  whole-disk run at matched=0/total=0 it still entered the lost-partition deep path
  (sheet REF-SCAN §3.7). Any conditional variant (quick finds nothing / volume corrupt /
  FS undetected): **UNRESOLVED — corpus does not document** (sheet REF-SCAN §3.7 + open
  question 3).
- Observed `ScanThread type` semantics (inferred from trace sequence, NOT a decoded enum):
  0 = quick pass, 1 = deep/advanced pass, 5 = whole-device lost-partition path; values
  2/3/4 and full m_iScanType/nStatus enums **UNRESOLVED** [GT-LOG] :57/:69/:212/:636;
  sheet REF-SCAN §3.8.

---

## Q5. CPartitionVirtualVolumeDevice / lost-partition virtual volumes: how deep/lost scan
results are presented

### 5.1 The volume abstraction

- `CPartitionVirtualVolumeDevice` is the engine volume abstraction; **"Virtual" = works
  for volumes the OS can't see (lost/deleted partitions)** — geometry read from partition
  context, then volume reader `FUN_18000af90(device, 0, totalSectors, …)` [doc:
  `architecture/05-scan-engine-architecture.md` §4, decoded from the HFS+
  `QuickSearchFiles` flow; class is RTTI-present in HFSPlusSearchDLL (sheet REF-INVENTORY
  §2.5 "most exercised here")]. Volume IO layers under it: normal file API when healthy;
  raw IOCTL `\\.\EPRDTDRV\<d>\<p>` (EPMNtDrv, 512-B sectors) when damaged/locked; read
  cache `CStorageDeviceWithCache` in front [doc: 05-scan-engine-architecture §8;
  ntfs-engine--deep-dive §8].

### 5.2 Lost partitions as scan targets

- Lost partitions are inserted as ADDITIONAL SCAN TARGETS by
  `CGenericRecoveryController`: trace "Insert lost partition %s, %d, StartSector=%I64d,
  TotalSector=%I64d" (sector size default 512) [doc: 04-recovery-workflow.md §3.4;
  DRWUI-exe--main-ui-architecture.md §9.2]. Verified live: the deep pass inserted a
  whole-disk ghost partition (StartSector=0) on a partition scan [GT-LOG] :70. At deep-scan
  start, lost partitions are re-added from three sources — log lines "add lost partition
  from mbr / from filesystem / from register" [GT-LOG] :637-646 via sheet REF-SCAN §2.3].
- Whole-disk targets run a partition recovery scan first ("Start partition recovery
  scan...." → "Partition recovery scan finished.", ~2.5 min on an SD card) [GT-LOG]
  :631-632]; PartitionRecovery .mo modules (incl. `{NTFS,FAT,ExFat,Ext,Refs,FileSystem}
  Analyser.mo`) enumerate candidates in unallocated space, validated by the
  FileSystemAnalyser family (boot sector / superblock / MFT sanity) [doc:
  `re-workspace/artifacts/PartitionRecovery/mom-module-system--architecture.md` §3].
  Candidate output (real log): 15+ overlapping NTFS candidates with per-candidate file
  counts → `AdjustPartitionInfoOrder` picks the fileCount-ranked final set [GT:
  `og-codebase/log/CalcPartition.log`; `re-workspace/artifacts/config-files/
  qa-logs--session-forensics.md` §3 ("the real ghost partitions"; "the 2048-start with 16
  files wins over 0-file ghosts")].
- Lost-partition search UI: `CPartitionScanFrame` — "Smart Partition Scanning" → progress
  "Scanning disk sectors: %1" → "We found partition(s):" list rows with properties
  **Disk / Basic / Dynamic / MBR / GPT / File System** + "Preview for disk %1"; controls
  Recover/Stop/Home [doc: UIUX/08-scan-phase-deep-dive.md §2].

### 5.3 Results-tree presentation (node labels)

- The results tree has **three roots** (three independent evidence channels agree):
  existing structure (e.g. "Windows (C:)"), **"File Path Lost"** (deleted, paths not
  reconstructable, warning-icon folder+question-mark), **"Reconstructed"** (RAW-carved
  regrouped, folder+puzzle-pieces icon) — live capture vs static .rsf record-4 roots
  ('Local Disk(I:)', 'File Path Lost', 'Reconstructed') vs vendor DefaultLog "prepare to
  create 3 new file system tree" [GT: dynamic-ground-truth--scan-phase-captured.md §3;
  `re-workspace/artifacts/SaveScan/rsf-format--scan-session.md` §5.4; qa-logs artifact
  §4].
- Engine-side, the lost-file synthetic root is built by name: `FUN_180037ea0(lVar3,
  "File Path Lost", 0x62, …)` @ [SD] :44708-44713 (verified this session; flags byte
  +0x72 masked & 0xC2, name stored at +0x11). DRWUI-side group labels are type-ID-coded:
  "File Path Lost" marker −0xF @ [DU] :319865, type-ID 0x18 @ :321001; "Reconstructed"
  type-ID 7 @ :320992 [sheet REF-NTFS §8; doc: 04-recovery-workflow §5.1].
- RAW-carved deep views: "&Other deleted files", "&Lost data not found" (also "&Some data
  not found" empty state) [doc: 04-recovery-workflow.md §5.1; `architecture/
  07-user-flow-uiux.md` §4; `05-uiux-architecture.md`]. The Reconstructed branch grows
  LIVE during the advanced scan (1→16 in 6 min) — direct proof the carving feed streams
  into the tree [GT: dynamic-ground-truth §7].
- **How results from MULTIPLE scan targets (original + several lost partitions) are
  aggregated into one tree (per-target roots? merged?): UNRESOLVED — corpus does not
  document** the multi-target tree layout; the documented tree model is the 3-root
  per-volume structure above (observed on single-volume scans).

---

## Q6. Deep-scan cancellation / checkpointing / resume

### 6.1 Stop and cooperative cancel (code-verified)

- UI: Stop button → `CScanCommonPopDlg` in stop-confirm mode — "Stop Searching for Lost
  Data?", stat tiles (files found + used time), coaching "Remaining data can be rescanned
  and recovered anytime later, but continuing now save you time.", Stop (pink) + Continue
  (blue) [GT + doc: `re-workspace/artifacts/UIUX/35-redesign-reference-atlas.md` §6;
  UIUX/08 §3]. Mechanism: `CStopScanThread` cooperative cancel of the engine chain [doc:
  `re-workspace/artifacts/DRWUI-exe--thread-architecture.md`; UIUX/08 §6].
- Engine-side cancel checks (all [SD], verified this session):
  - per-record, in the deleted-record batch loop `FUN_18001acc0`: `if ((*(longlong**)
    (param_1+0x38) != 0) && ((**(code**)(**(longlong**)(param_1+0x38)+0x10))() == 0))
    break;` @ :21148-21150 — virtual "should-continue" probe (object at controller+0x38,
    vtable+0x10) checked before EVERY record slot (before the magic test @ :21152).
  - per-chunk, in the chunked MFT reader `FUN_180016750`: same probe on the object at
    `param_1[3]` @ :17933-17935, once per ≤0x8000-unit chunk.
  - per-candidate and per-chunk in the MFT-candidate run walker `FUN_18001a980`: probe on
    `param_1[7]` vtable+0x10 @ :20986-20987 and @ :21014-21015.
- Teardown on exit: `CScanMgr::doExit:1117` → `CDoScanDeviceBase::DoStop:135/140` →
  ClearResource → thumbnail/datasource/preview caches cleared [GT-LOG] :657-691 via sheet
  REF-SCAN §5.1].

### 6.2 Pause

- Pause (❚❚) freezes the gauge; status "Scan Paused %1, Files found:" (:1098) + red
  "Scanning Paused." (:1120) strip + resume/stop; resumed state captured [GT:
  `re-workspace/artifacts/UIUX/ui-screenshots/03-scan-phase` README; strings :1097/:1120
  via sheet REF-SCAN §5.2]. **Mechanism (cooperative engine-IO suspension vs UI-only
  freeze): UNRESOLVED — corpus does not document** (sheet REF-SCAN open question 12).

### 6.3 What is preserved after stop; checkpointing

- Found results remain browsable/recoverable: "Scan Stopped, Files Found:" (:1101); scan
  and results are the same page; mid-scan "Recover All …" is offered while scanning [GT +
  doc: `re-workspace/artifacts/UIUX/04-userflow-state-machine.md` §design conclusion;
  dynamic-ground-truth §7].
- **Engine-side mid-scan checkpointing of the deep scan: UNRESOLVED — corpus does not
  document** any (no per-region progress persistence, no sector-range checkpoint file).
  Whether an explicit Stop mid-deep-scan auto-writes an .rsf is UNRESOLVED (auto-save is
  documented only under the completion modal's Auto-Recover pipeline: Freeze →
  auto_<volume>_<date>.rsf → Unfreeze) [doc: 04-recovery-workflow.md §8; UIUX/
  35-redesign-reference-atlas.md §7; sheet REF-SCAN §5.3-5.4 + open question 5].

### 6.4 Session save / resume (.rsf)

- "Save Scan Session" → `.rsf` (magic EA F4 B3 1B…, 36-byte record headers chaining
  zlib-chunked data; records 1-4 = session state / volume identity+timestamps /
  partition+device context incl. 512-B boot-sector snapshot / FULL found-file tree) —
  zlib-chunked, NOT encrypted [doc: `re-workspace/artifacts/SaveScan/
  rsf-format--scan-session.md` §2-§3 + corrections register; 04-recovery-workflow §8].
- Auto-saves `auto_<volume>_<MM>_<DD>_<HH>_<MM>_<SS>.rsf` (enumerated by
  `FUN_140273940`) [doc: rsf-format §5.5]. Restore: "Load Scan Session Successful, Files
  Found:" (:692) — re-materializes the FULL tree without rescanning; record 3 verifies the
  same volume is re-attached (disk model/serial + boot-sector snapshot) [doc: rsf-format
  §5.2-§5.3].
- **Resume = results-restore, NOT scan-continuation**: nothing in the corpus documents
  resuming a partially-scanned sector range from an .rsf ("resume/recover later without
  rescanning") [doc: 04-recovery-workflow.md §8]. Partial-scan continuation semantics:
  UNRESOLVED — corpus does not document (sheet REF-SCAN §5.4 + open question 6).
- Save/restore progress + cancel inside the rsf writer/reader: save loop reports
  `40% + 50·processed/(2·total)` (40%→~65%) with a per-child cancel probe
  (`param_4->vtable+0x20()` IsCancelled; on cancel tears down all 3 lists and returns 0)
  @ [DU] `FUN_1400d40c0` :186446-186717 (cancel @ :186644); restore mirror `FUN_1400d4870`
  :186756-187150 (progress @ :186965) [doc: `re-workspace/artifacts/SaveScan/
  rsf-record4--tree-node-grammar.md` §5; rsf-format §5.4.4; sheet REF-SCAN §4.6].
- (External prior art only: ntfs-recover's `.rntfs` index checkpoints every 1 GiB
  (`FLUSH_INTERVAL`, `src/scanner.rs:19`, header rewrite `update_header_offset`
  scanner.rs:427-434) — documented in sheet REF-NTFS-DEEP §6.1; not vendor behavior.)

---

## Verdict

A deep-scan port CAN be evidence-based from this corpus, but only for roughly half of the
proposed design, and the evidence splits cleanly by surface:

- **Solid, code-level surfaces**: the quick-vs-complete contract (factory pair, dual-vtable
  bitmap builder, USN/MFTMirr/ATTRIBUTE_LIST cross-checks, deleted-viability bitmap
  scoring — Q1); the host-side advanced-set composition and RAW-last order with the
  settings+0x60 gate and naming callback (Q1.4/Q3.1); the merge/classify/filter pipeline
  and the 3-root results presentation with exact node labels (Q3.2-3.3/Q5.3); the
  automatic quick→deep transition with verbatim log sequences (Q4.2); and cooperative
  cancel probes + .rsf results-restore semantics (Q6).
- **NOT documented as reference behavior**: the proposed raw-sector orphaned-FILE-record
  stride scan (Q2). The vendor's only sector-strided NTFS scan is the RSTR/$LogFile
  MFT-locator (`FUN_18000c890`), and the complete-scan "orphaned-record sweep" reads
  records from candidate files' data runs. The "FILE"-signature + record-stride whole-volume
  scan exists only in the external ntfs-recover/mft-rescue prior art. A port building that
  half must cite prior art (REF-NTFS-DEEP §1-§2), not the reference.
- **Known open gaps to carry into scoping**: fastsearch's gated behavior; per-phase
  dispatch of the deep extras (USN chain / RSTR anchor scan / run-walker); structured-vs-
  RAW scheduling within the advanced phase; progress-% formula; multi-target (multiple lost
  partitions) tree aggregation; pause mechanism; partial-scan resume.

---

## Citation index (primary sites)

| Site | Where | Used in |
|---|---|---|
| `DWCreateNTFSSearcher` / `DWCreateNTFSQuickSearcher` | [SD] :33-45 / :52-61 | Q1.1 |
| complete ctor `FUN_180007ba0` (dual vtable) | [SD] :5914-5995 (vtables :5926-5929, :5992-5995) | Q1.1 |
| quick factory `FUN_1800014a0` (single vtable) | [SD] :339-396 (:354-361) | Q1.1 |
| `fastsearch` ini read → +0x124 | [SD] `FUN_180009350` :7163-7164; default :5963 | Q1.3 |
| RSTR raw-sector scan `FUN_18000c890` | [SD] :9452-9880 (RSTR @ :9582-9583; USN pattern :9584-9590; bitmap skip :9685-9692; 500000-cap list :9623-9637) | Q2.1 |
| MFT-candidate run walker `FUN_18001a980` | [SD] :20957-21046 (non-sparse runs :21004; chunk feed :21021-21024); caller `FUN_180016750` :17984 | Q2.1 |
| record batch loop `FUN_18001acc0` | [SD] :21095-21302 (magic :21152; fixup :21153; cancel :21148-21150) | Q2.1/Q6.1 |
| "FILE0" ingestion `FUN_18002a780` | [SD] :34079-34200 (checks :34153-34161) | Q2.1 |
| "File Path Lost" engine root `FUN_180037ea0` | [SD] :44708-44713 | Q5.3 |
| advanced-set builder (RAW last, mode call) | [DU] `FUN_140581500` :917020-917327 (RAW gate :917268-917273; cb vtable+0x48 :917296; vtable+0x20 :917312) — corpus docs cite this body as `FUN_140580720` (address drift) | Q1.4/Q3.1 |
| quick gate `sigQuickScanFinished` ×2 | [DU] :1106543-1106577 | Q4.2 |
| quick/deep paired registration + transition | [GT-LOG] :48-70 (type=0 :57; done :58-59; m_iScanType switch :60-61; type=1 :69; ghost partition :70) | Q4.2/Q5.2 |
| DetourDirectoryTree ctor/unwrap | [HD] :1254/:1423/:470 | Q3.2 |
| ntfs-recover stride scan + validation | `/home/z/my-project/refs/ntfs-recover` `src/scanner.rs:314-358` (stride :355), `src/parser/mft_record.rs:115-134` — collected in `worklog/REF-NTFS-DEEP.md` §1.1 (sheet lines 90-159) | Q2.2 |
| mft-rescue fixup-required scan | `/home/z/my-project/refs/mft-rescue` `recovery/ntfs_recover.py:420-481` (align :445), `:66-88 _apply_fixup` — collected in `worklog/REF-NTFS-DEEP.md` §1.2/§2.2 (sheet lines 162-205, 280-304) | Q2.2 |

— End of DEEPSCAN-SEMANTICS.
