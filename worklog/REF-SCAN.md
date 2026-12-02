# REF-SCAN — EaseUS Data Recovery Wizard: scan architecture extraction (reference ground truth)

Date: 2026-12-01. Agent B, reference-parity session. Corpus: `/home/z/my-project/repos/DiskWizard_research`
(read-only, HEAD be0cfe9). Extraction only. Evidence classes: **[DECODED]** (decompiled code w/
FUN_ address or verbatim UI string), **[DOC]** (artifact prose), **[GT]** (raw-evidence ground
truth: dynamic captures, shipped vendor QA logs). `[UNRESOLVED]` = corpus does not document.
CORRECTIONS.md read first; corrected claims marked **[CORRECTED]** and supersede the original line.
Observed build: DRWUI `21.0.0.0_free easeus`, Oct 13 2026, commit `40504ccb…` [GT:
og-codebase/log/DRWUI.log :2; qa-logs--session-forensics.md §1].
Corpus re-verified 2026-12-02 against heicfast/DiskWizard_research @ 0a2f26a (re-upload of easeus-drw-research, same content, new HEAD; the re-upload de-brands file names — EUUserData now ships as DWUserData, content identical); 31/32 corpus citations resolve (30 by cited path + 1 via that rename; 1 unresolved: re-workspace/artifacts/CORRECTIONS.md, absent from the re-upload); checksums verified.

---

## 1. QUICK SCAN (reference calls it quick scan / quick search / "Quick Scanning")

1.1 Naming. UI status verbatim: `"Quick Scanning %1, Files Found:"` (0001d7d6,
qt_strings_english.txt:898); `"Quick Scan Completed"` dialog title (0001d52b, :894)
[DECODED: re-workspace/reversed/DRWUI.exe/qt_strings_english.txt]. Engine export pair per FS:
`EUCreate<FS>QuickSearcher` / `EUCreate<FS>Searcher` [DOC: artifacts/SearchDLL/engine-matrix--factory-contract-verification.md §1 — 9/9 engines verified].

1.2 How it is created. DRWUI loads all 10 engine DLLs (FUN_14056c0d0), then the selected
volume's FS code indexes a factory map (FUN_140577d40): 0-2=FAT, 3=NTFS, 4-5=EXT2, 7=exFAT,
8=HFS, 9=EXT4, 10=ReFS, 13=ZFS (+Btrfs via 3rd dispatcher) → `GetProcAddress(h,
"EUCreate<FS>QuickSearcher")(&p)` returns `IQuickFileSystemSearchController*`; FS type comes
from partition-table / boot-sector probing by PartitionRecovery analysers [DECODED:
architecture/04-recovery-workflow.md §3.2; artifacts/DRWUI-exe--main-ui-architecture.md §9.2].

1.3 What it reads (NTFS). `CNTFSQuickSearch(Base)` — a leaner object than the 0x940-byte
complete controller — does a **direct $MFT record enumeration including deleted records
(fixup-aware), reconstructs paths from parent-reference chains** [DECODED:
artifacts/SearchDLL/ntfs-engine--deep-dive.md §5, factory FUN_1800014a0]. MFT bootstrap
(FUN_18001a3c0): reads the first MFT record region into a 64 KB buffer, validates via
USA/fixup (FUN_180041bb0) + "FILE" magic 0x454c4946 (FUN_1800411d0), parses record 0's $DATA
runlist (FUN_180041cf0); fragmented-MFT fork via $ATTRIBUTE_LIST type 0x20 → FUN_18001a540
[DECODED: ntfs-engine--deep-dive.md §2]. So quick scan reads the **boot sector first (to
locate $MFT), then MFT records** — cluster-strided aligned reads, not per-record
[DECODED: ntfs-engine--deep-dive.md §8]. Per-record filters: skip flags&4, name==NULL,
`$`-metafiles; **deleted branch when in-use flag bit is 0** (line 21186) [DECODED: §3];
record-size clamp ≥ 0x400 (1024 B) [DECODED: §3, line 21138].

1.4 What quick scan does NOT read (NTFS): the **volume bitmap build is complete-scan only**
(CNTFSSearchController multiply-inherits IBuildVolumeBitmap at +0x37/+0x38; the quick object
does not) [DECODED: ntfs-engine--deep-dive.md §1, §5]. The quick pass therefore scores
deleted-file viability without the full $Bitmap cross-check that the complete controller runs
(bitmap->Test per data run, FUN_18002c2e0) [DECODED: ntfs-engine--deep-dive.md §4].

1.5 Per-FS quick variants. FAT: `CFATQuickSearch` (new(0x1C0), 448 B) with nested
`CFATQuickSearch::CFATQuickSearchWorker` (vftable @26931; 13+ ctor params incl. thread control
+0x38, progress flags, 512-default sector size) — **the quick scan is threaded per-worker**
[DECODED: artifacts/SearchDLL/fat-engine--deep-dive.md §1]. exFAT:
`CExFatQuickSearch` (new(0x8E0)) on shared base `CQuickSearchAndBuildBitmap` — **builds the
volume allocation bitmap while the quick scan walks directory entries** (exFAT exception to
the NTFS no-bitmap rule) [DECODED: artifacts/SearchDLL/exfat-engine--deep-dive.md §1-§2].

1.6 Config gate. `GetPrivateProfileIntW(L"search", L"fastsearch", 1, ini)` — the engine-side
`fastsearch` ini key **defaults ON** (decompiled line 7163) [DECODED: ntfs-engine--deep-dive.md
§5 + §10 ledger; searchdll-family--architecture.md §5].

1.7 Volume access. Engine opens the volume via `CPartitionVirtualVolumeDevice` ("Virtual" =
works for lost/unmounted partitions): normal file API when healthy, raw IOCTL
`\\.\EPRDTDRV\<d>\<p>` (EPMNtDrv, 512-B sectors) when damaged/locked; read cache
(CStorageDeviceWithCache) in front [DECODED: architecture/05-scan-engine-architecture.md §4,
§8; ntfs-engine--deep-dive.md §8]. HFS+ quick flow: open/analyse volume → attach reader to
embedded tree → unwrap DetourDirectoryTree → invoke build (vtable[9]) [DECODED:
architecture/05-scan-engine-architecture.md §4].

1.8 What it emits. Each engine controller IS the directory-tree builder (multiple
inheritance I(Quick|Complete)FileSystemSearchController + IDirecotryTreeBuilder[RTTI sic] →
DetourDirectoryTree decorator intercepts node insertion for progress + dedup + raw/structured
merge) [DECODED: architecture/05-scan-engine-architecture.md §3]. Nodes carry path chain,
name, size, timestamps, attributes, deletion state, extents/datarun [DOC: same §7]. Deleted
files = records present but unlinked; engine keeps them, marks deletion state
[DOC: architecture/04-recovery-workflow.md §4a].

1.9 When it ends. Vendor QA log: quick thread ran 22:57:58→22:58:23 (~21 s on a 500 GB
Seagate NTFS partition) then `CDoScanPartition::UpdateScanFinishedInfo:498` [GT:
og-codebase/log/DRWUI.log :55-59; qa-logs--session-forensics.md §2]. Dynamic run: quick
pass ≈21 s (1.11 M files) before "Advanced Scanning, 9%" [GT:
artifacts/UIUX/dynamic-ground-truth--scan-phase-captured.md §8].

1.10 Scope limits. Quick scan is bounded to the selected volume's sector range — vendor log
registers `Quick scan StartSector=705794048, TotalSector=270977023` (same range as the deep
scan, same session) [GT: og-codebase/log/DRWUI.log :48-49]. Shipped copy sets expectations:
"Quick Scanning will take a few minutes to find deleted files and lost partitions." /
"Quick Scanning may take more time to find lost files due to larger volumes." (:897-898)
[DECODED: qt_strings_english.txt]. Lost partitions enter as additional scan targets via
CGenericRecoveryController ("Insert lost partition %s, %d, StartSector=%I64d,
TotalSector=%I64d", sector size default 512) [DECODED: 04-recovery-workflow.md §3.4].

## 2. COMPLETE / ADVANCED / DEEP SCAN ("Advanced Scanning", "sector by sector")

2.1 Composition (DRWUI FUN_140580720 — decompiled): creates the **FULL searcher set** —
`EUCreate{NTFS,FAT,EXFAT,ZFS,HFS,ReFS}Searcher` — appends each to a `std::list`, plus
`EUCreateRAWSearcher` when settings flag (+0x60) enables carving (RAW registered LAST);
registers a `std::function<string(string,string)>` naming/filter callback into the RAW
engine (vtable+0x48); final vtable+0x20 call passes scan mode → **Advanced scan = ALL FS
engines in full mode + RAW carving engine, in parallel** [DECODED: 04-recovery-workflow.md
§3.3; DRWUI-exe--main-ui-architecture.md §9.2; rawsearch-carving--deep-dive.md §4].

2.2 Stage A — structured re-scan (per FS, full semantics). NTFS complete adds: full MFT walk
+ **$Bitmap volume bitmap build** (IBuildVolumeBitmap secondary vftable) + USN journal
cross-check ($UsnJrnl strcmp sites 9070/19761/19868/20282) + orphaned-record sweep +
attribute-stream assembly (CResident/CNoneResidentNTFSDataRunList) + $MFTMirr
cross-reference (first-4-records backup at volume midpoint) [DECODED:
ntfs-engine--deep-dive.md §5 + §10]. Deleted-file scoring: per-run bitmap->Test(sector) +
cached-node lookup → readable-extent ratio per file, decided at scan time
[DECODED: ntfs-engine--deep-dive.md §4].

2.3 Stage B — lost-partition / partition search. Whole-disk targets run a partition
recovery scan first ("Start partition recovery scan...." → "Partition recovery scan
finished.", ~2.5 min on an SD card) [GT: og-codebase/log/DRWUI.log :631-632].
PartitionRecovery .mo modules (DeviceManager/Partition/LdmManager + {NTFS,FAT,ExFat,Ext,
Refs,FileSystem}Analyser.mo) enumerate candidates in unallocated space, validated by the
FileSystemAnalyser family (boot sector, superblock, MFT sanity) [DOC:
artifacts/PartitionRecovery/mom-module-system--architecture.md §3]. Real candidate output:
15+ overlapping NTFS candidates w/ per-candidate file counts → `AdjustPartitionInfoOrder`
picks the fileCount-ranked final set [GT: log/CalcPartition.log; qa-logs--session-forensics.md §3].
Lost partitions are re-added at deep-scan start from three sources ("add lost partition
from mbr / from filesystem / from register") then "Insert lost partition …
genericrecoverycontroller.cpp" [GT: og-codebase/log/DRWUI.log :637-646]; on partition scans
the deep pass itself inserted a whole-disk ghost partition (StartSector=0) [GT: :70]. The
deep scan fronts "Smart Partition Scanning" UI (CPartitionScanFrame: "Scanning disk
sectors: %1", "We found partition(s):") [DECODED: artifacts/UIUX/08-scan-phase-deep-dive.md §2].

2.4 Stage C — RAW carving (the "sector by sector" pass). UI copy verbatim: "Tips: Advanced
Scan is searching files sector by sector to ensure data recovery as much as possible."
(:1320) [DECODED: qt_strings_english.txt]. RAWSearchDLL: 190+ `IRawFileAnalyser` handlers +
signature DB raw_signs.json (139 extensions; per-ext header/tail hex + offset + confidence +
min/max size) [DOC: architecture/04-recovery-workflow.md §4b; searchdll-family--architecture.md §4].
Carving scope: "across unallocated clusters (volume bitmap from FS engine) + free space"
[DOC: searchdll-family--architecture.md §6.4]. Carvers compute file END by walking structure
(PDF `%PDF-x.y`, JPEG marker walk w/ SOF checks, ZIP central directory, PST node b-tree) —
header+tail+size-gate confidence ranks overlapping candidates [DECODED:
rawsearch-carving--deep-dive.md §3]. Carved files feed IRawDirectoryTreeBuilder → "Lost"/flat
views [DOC: architecture/05-scan-engine-architecture.md §6]. **[CORRECTED]** the family doc
§4.3 lists EUUserData as a third RAW signature source — CORRECTIONS.md row 9: **EUUserData
never reaches the RAW carving engine** (sole consumer = DRWUI CHKRepairFileSign; the
GetRawUserInfoMap singleton is scan OUTPUT statistics, never input) [DOC: CORRECTIONS.md row 9].

2.5 Deep-scan RAW gate. `FUN_1400b1f30()` returns a settings object; field +0x60 != 0 gates
RAWSearcher creation — a user/config toggle ("Enable RAW/deep carving") consulted at
complete-scan build time [DECODED: artifacts/DRWUI-exe--main-ui-architecture.md §9.4].

2.6 Merge of stages. Structured nodes win; carved nodes attach as "File Path Lost" /
"Reconstructed" / "Other deleted files" branches (LostTreeModel/LostTableModel)
[DOC: architecture/05-scan-engine-architecture.md §7]. Ground truth: the results tree has 3
roots — `Windows (C:)` (existing structure), `File Path Lost` (deleted, paths not
reconstructable, warning icon), `Reconstructed` (RAW-carved regrouped) — identical to the
.rsf record-4 root names decoded statically and to DefaultLog's "prepare to create 3 new
file system tree" [GT: dynamic-ground-truth--scan-phase-captured.md §3; qa-logs--session-forensics.md §4].

## 3. THE QUICK→DEEP TRANSITION TRIGGER (highest-priority question)

**Verdict: AUTOMATIC, engine-driven, on quick-scan completion. Not user-driven, not
threshold-based.** Evidence chain:

3.1 Both phases are registered at scan START. `CScanMgr::doScan` → `CDoScanPartition::DoScan`
logs BOTH `Quick scan StartSector=…, TotalSector=…` AND `Deep scan StartSector=…,
TotalSector=…` (same range, seconds apart, before any scan thread runs) — three independent
scans in the shipped log, all with the paired registration [GT: og-codebase/log/DRWUI.log :35-49].

3.2 The transition sequence, verbatim from the vendor's own run (no user input between
steps; timestamps contiguous):
```
22:58:01  CScanMgr::doStartLogic:950 → CDoScanPartition::ScanThread:364 → ScanThread type=0   (quick)
22:58:22  CDoScanPartition::ScanThread:483 → UpdateScanFinishedInfo:498                        (quick done)
22:58:24  bottomarea.cpp:838 nStatus=2, m_iScanType=1 → :856 nStatus=2, m_iScanType=2          (UI phase switch)
22:58:24  CScanMgr::doStartLogic:950 (again) → bottomarea.cpp:477 m_iScanType=2
22:58:25  CDoScanPartition::ScanThread:364 → ScanThread type=1                                  (deep starts)
```
[GT: og-codebase/log/DRWUI.log :55-69; identical pattern at 23:17:58→23:18:23 (2nd scan) and
23:58:05→23:58:15 (3rd scan) — :214-224, :377-388]. The deep thread follows quick completion
~1-7 s later, with no dialog click, in every observed session.

3.3 Runtime proof with a single injected click. Dynamic capture: one user32 click on
"Search for Lost Data", then 75 s wait → progress circle already reads **"Advanced
Scanning, 9%"** with 1.11 M files (quick pass results) in the tree — the deep phase began
without any further user action [GT: dynamic-ground-truth--scan-phase-captured.md §3.1, §8].

3.4 UI wiring of the gate. `sigQuickScanFinished(int) --×2--> onQuickScanCompleted(int)`
(decompiled connect sites L1106543/575) — labeled "the two-phase gate" in the wiring-graph
artifact [DECODED: artifacts/UIUX/25-connect-wiring-graph.md §3.1; raw-evidence
ui-wiring/connect_wiring_graph.json :586/:635; DRWUI_decompiled.c:1106545/1106577].

3.5 The user-visible surface at the transition. `CQuickScanCompleteWnd` (4 tr strings) —
"Quick Scan Completed" / "You may now" / primary CTA **"Recover Found Deleted %1 files %2"**
(:927) + coaching "Tips: Advanced Scan is trying to find more other lost files for you
while recovering." (:1321) — i.e. the dialog informs the user that **Advanced Scan
continues in the background while they may already recover** [DECODED:
qt_strings_english.txt:894/:927/:1321; artifacts/UIUX/08-scan-phase-deep-dive.md §4].
Related upsell: "Advanced Scan can find more files - many users recover their data after a
full scan." (:169); result-state alternative "Good news - some files are recoverable, you
can try recovery or scan deeper." (:558) [DECODED: qt_strings_english.txt].

3.6 What the user CAN do (but does not have to): stop the advanced scan (Stop button, §5),
recover immediately ("Recover All …" live during scanning; "Recover Found Deleted" CTA at
quick-complete) [GT: dynamic-ground-truth--scan-phase-captured.md §7; 35-redesign-reference-atlas.md
§6]; "Set Auto-Recover After Advanced Scan Completed" automates the recover step
[DECODED: qt_strings_english.txt:1170; UIUX 08 §4].

3.7 NOT a threshold. No artifact in the corpus documents a file-count / corruption /
emptiness threshold gating the transition; in the vendor log the transition fired with
quick counters at `matched=36, total=9423` (and at matched=0/total=0 in the SD-card run it
still entered the lost-partition deep path) [GT: og-codebase/log/DRWUI.log :62, :651].
Only gates documented on the deep scan: settings+0x60 RAW-carving toggle [DECODED:
DRWUI-exe--main-ui-architecture.md §9.4] and the engine-side `fastsearch` ini default-ON
quick config [DECODED: ntfs-engine--deep-dive.md §5]. Whether a quick-scan failure (volume
corrupt) changes the sequence is [UNRESOLVED].

3.8 ScanThread type values observed in GT: 0 = quick pass, 1 = deep/advanced pass,
5 = whole-device lost-partition path; completion transitions the bottom-area state machine
to m_iScanType=3/4, nStatus=4 [GT: og-codebase/log/DRWUI.log :57/:69/:212/:636/:142-143 —
type semantics inferred from trace sequence, not a decoded enum]. Values 2/3/4 and the full
m_iScanType/nStatus enumerations are [UNRESOLVED].

## 4. PROGRESS COMPUTATION

4.1 Phase structure (user-visible). Bottom bar = circular % gauge (RadiusProgressBar, blue
ring) + status line + sector ticker + remaining time. Status strings per phase: `"Quick
Scanning %1, Files Found:"` (:898), `"Advanced Scanning %1, Files Found:"` (:172), `"Cloud
Scanning %1, Files Found:"` (:296), `"Scan Paused %1, Files found:"` (:1098), `"Scan
Stopped, Files Found:"` (:1101), `"Scan Completed, Files Found:"` (:1095), `"Estimated Time
for Advanced Scan:"` (:204) [DECODED: qt_strings_english.txt]. Rotation/milestone line:
`"%1 file chunks scanned..."` (:30) + "Don't remind me again" coaching toggle [DECODED:
UIUX/08-scan-phase-deep-dive.md §1].

4.2 Sub-phase indicators (all live during scan): (a) file counter — "Advanced Scanning,
Files Found: 1139157 (143.74 GB)"; (b) sector ticker — `Reading sector: 134316032/31413598`
(:913); (c) current-path display — full-width light-blue "Searching: <file path>" strip;
(d) disk-map painting via AnalysisGridWidget (54 v-methods) + UnllocateProgressLabel/
RotateLabel chrome [DECODED: UIUX/08 §1]; (e) "Scanning disk sectors: %1" during the
partition-search stage [DECODED: UIUX/08 §2] [GT+DECODED:
dynamic-ground-truth--scan-phase-captured.md §2, §7 addendum].

4.3 Remaining-time model. `Remaining time: 07m43s` shown at 34% — the GT artifact infers a
**linear sector-throughput model** ("matches the sector-based progress decoded in the
engines") [GT: dynamic-ground-truth--scan-phase-captured.md §7 addendum]. Exact formula [UNRESOLVED].

4.4 Progress is PER-PHASE, not cumulative: the gauge read 9% at t+75 s while the quick pass
was already finished — the % tracks the current (advanced) phase; quick results are already
in the tree when the gauge is near zero; 21%/34% observed mid-advanced-scan [GT:
dynamic-ground-truth--scan-phase-captured.md §3.1, §7; ui-screenshots/03-scan-phase README].

4.5 What 100% / completion means. End state = completion modal ("Congratulations! Scan
Completed!") + bottom status "Scan Completed, Files Found: 1139286 (147.12 GB)" (98.5% of
disk capacity enumerated on the runner disk) [GT: dynamic-ground-truth--scan-phase-captured.md §8].
Completion stats grid fields: "Files found · Files scanned · Used Time · Size · Organized ·
Completed · Video Repaired · Video to be repaired" [DECODED: UIUX/08 §3; GT:
35-redesign-reference-atlas.md §7]. After engines finish, an "Organizing found files..."
phase (tree building) runs before results are final [DECODED: UIUX/08 §3].

4.6 The 40–65% progress mapping (rsf record-4 grammar — SAVE/RESTORE session progress, not
scan progress). Full phase→progress contract, decompiled:
- **Save** (`CFileNodeRS::SaveFileTree` = FUN_1400d40c0, 186446-186717): progress callback
  inside the BFS node loop = `40% + 50·processed/(2·total)` (start 0x28=40; climbs
  **40% → ~65%** across record 4) @186575; i.e. save-progress spends **40% on records 1-3
  (session state/volume info/partition context) + 25% on the tree walk + remainder (~35%)
  on compression/finalize** [DECODED: rsf-record4--tree-node-grammar.md §5;
  rsf-format--scan-session.md §5.4.4].
- **Restore mirror** (FUN_1400d4870, 186756-187150): reports `40 + 50·done/(total+done)`
  @186965 [DECODED: rsf-format--scan-session.md §5.4.4]. Progress objects:
  `CSaveAndRestoreProgressInfo`/`IUIProgressInfo` vftable-stamped, emitted per node batch
  [DECODED: rsf-record4--tree-node-grammar.md §5]; restore-with-progress path traces
  "Start restore result." (caller 442626) [DECODED: rsf-format--scan-session.md §4].
- Cancel check after every child: `param_4->vtable+0x20()` (IsCancelled) @186644; on cancel
  the writer tears down all 3 lists and returns 0 [DECODED: rsf-format--scan-session.md §5.4.4].

4.7 Engine-side progress channel: FAT CFATQuickSearchWorker ctor carries "progress flags"
(+ thread control) [DECODED: fat-engine--deep-dive.md §1]; the CUISink bus relays "engine
messages (progress, file counts, tree updates)" into the UI through one signal family
[DOC: UIUX/25-connect-wiring-graph.md §2]. The specific engine→UI progress % grammar is
[UNRESOLVED] beyond the GT inference in 4.3.

## 5. CANCELLATION (stop, pause, preserve, resume)

5.1 Stop. Stop button (■, bottom bar, next to Pause ‖) opens `CScanCommonPopDlg` in
stop-confirm mode: title "Stop Searching for Lost Data?" (:1231), stat tiles (files found +
used time 00:02:38), coaching "Remaining data can be rescanned and recovered anytime later,
but continuing now save you time.", buttons **Stop (pink/red) + Continue (blue)** [GT:
35-redesign-reference-atlas.md §6; ui-screenshots/03-scan-phase README; DECODED: UIUX/08 §3].
Mechanism: `CStopScanThread` — cooperative cancel of the engine chain [DECODED:
DRWUI-exe--thread-architecture.md; UIUX/08 §6]. Teardown: `CScanMgr::doExit:1117` →
`CDoScanDeviceBase::DoStop:135/140` → ClearResource → thumbnail/datasource/preview caches
cleared + OfficePreviewStub kill [GT: og-codebase/log/DRWUI.log :657-691].

5.2 Pause / resume. Pause (❚❚) freezes the gauge at the pause %; state shows "Scan Paused"
(:1097) + red "Scanning Paused." (:1120) strip + resume/stop buttons; resumed state captured
after the pause toggle [GT: ui-screenshots/03-scan-phase README (scan-paused/scan-resumed.png);
qt_strings_english.txt:1097/:1120].

5.3 What is preserved after stop. Found results remain: "Scan Stopped, Files Found:" status
(:1101) — the tree built so far stays browsable/recoverable (results page = same page as
scan, §6) [DECODED: qt_strings_english.txt:1101; UIUX/04-userflow-state-machine.md §design
conclusion]. A mid-scan "Recover All …" is offered while scanning, so stopped-state results
are recoverable [GT: dynamic-ground-truth--scan-phase-captured.md §7]. Whether an explicit
stop mid-deep-scan auto-writes an .rsf is [UNRESOLVED] (auto-save observed only at
completion, 5.4).

5.4 Session save / resume (.rsf = the session format). "Save Scan Session" → `.rsf` (magic
EA F4 B3 1B…, 36-byte record headers chaining zlib-chunked data; records 1-4 = session
state / volume identity+timestamps / partition+device context incl. 512-B boot-sector
snapshot / FULL found-file tree) — **zlib-chunked, NOT CryptoAPI-encrypted [CORRECTED:
rsf-format--scan-session.md §1 corrections register supersedes the old "encrypted" claim]**
[DECODED: rsf-format--scan-session.md §2-§3; 04-recovery-workflow.md §8].
- Auto-saves `auto_<volume>_<MM>_<DD>_<HH>_<MM>_<SS>.rsf` (FUN_140273940 enumerates
  auto_* + .rsf in the SaveScan folder) [DECODED: rsf-format--scan-session.md §5.5].
- Load: "Load Scan Session" / "Load Scan Session Successful, Files Found:" (:692) /
  home banner "Continue last scanning · Scan time: · Scan files: · Scan disk: · Load"
  (telemetry Result_Loadsession) — re-materializes the full tree WITHOUT rescanning;
  import-from-file exists ("(1-Import Scan Result") [DECODED: qt_strings_english.txt:692;
  UIUX/07-home-phase-deep-dive.md §session-resume-banner; 04-recovery-workflow.md §8].
- Restore runs off-thread with progress: SaveRestoreThread + "Start restore result."
  [DECODED: DRWUI-exe--thread-architecture.md; rsf-format--scan-session.md §4 callers].
- Resume semantics: record 3 = the "device identity card" (disk model/serial +
  boot-sector snapshot) — **verifies on restore that the same volume is re-attached and
  re-materializes the partition context without re-enumerating the disk**; record 2
  stores elapsed ms + tick counter + scan SYSTEMTIME [DECODED: rsf-format--scan-session.md §5.2-§5.3].
- **Resume = results-restore, not scan-continuation**: nothing documents resuming a
  partially-scanned sector range from an .rsf; the artifact says "resume/recover later
  without rescanning" [DOC: 04-recovery-workflow.md §8]. Partial-scan continuation [UNRESOLVED].
- Auto-Recover pipeline fires under the completion modal: **Freeze → auto-*.rsf →
  Unfreeze** [GT: 35-redesign-reference-atlas.md §7]; Freeze/Unfreeze is a first-class
  7-signal method protocol (sigBeforeFreeze → OnSinkDoBeforeFreeze 4-stage logged prep →
  sigFreezeDone) [DECODED: UIUX/20-moc-surface-sink-architecture.md §2-§3].

## 6. STREAMING CADENCE (results during scan)

6.1 Results appear BEFORE scan end — runtime-proven: at advanced 9% the 3-branch tree
already held 1.11 M files; the UI was fully interactive (tree browsable, list sortable,
preview pane live) — "browse-while-scanning" [GT: dynamic-ground-truth--scan-phase-captured.md §3].
The Reconstructed (RAW-carved) branch grew 1→16 during 6 minutes of advanced scanning —
**live carving feed into the tree** [GT: same §7]. Scan and results are the SAME page: the
stack flips to CDetailPage (idx 3) and the tree fills progressively [DECODED:
UIUX/04-userflow-state-machine.md §4 design conclusion].

6.2 Node delivery batching. Engine → `CUISink` (app-lifetime QObject singleton event hub) →
`sigInsertNode(CFileNode*,CFileNode*)` → tree slot `OnSinkInsertNode` (FUN_140a9c2b0) with
**QTimer coalescing**; expand-root disconnects rowsInserted first; scroll-expand debounces
1 s — "the tree defends itself against the scan engine's high-frequency model mutations"
[DECODED: UIUX/20-moc-surface-sink-architecture.md §3-§4]. All organize workers (CSetClassify/
CSetFilter/CSort/CCheckNode/CSelNode/CGetListThumbnail threads) run off-thread so the Qt
event loop never blocks [DECODED: DRWUI-exe--thread-architecture.md §conclusions; UIUX/09 §7].

6.3 Engine-side batch size. The tree builder processes nodes in **incremental batches of
~1000 items** — DefaultLog BuildTree cycles "show file system node" ⇄ "build raw file node"
(223 M cumulative items on the stress-scale QA disk) [GT: log/DefaultLog.txt;
qa-logs--session-forensics.md §4].

6.4 Tree rebuild triggers. Scan events stream in as Qt signals: `sigQuickScanFinished(int)`
(quick gate), `sigScanFinished()` ×3 (completion re-broadcast + freeze + refresh +
auto-recover), `sigLoadFinished(bool)` (session import) → CDirectoryTreeManager rebuilds
progressively [DECODED: UIUX/09 §7; 25-connect-wiring-graph.md §3.1]. A 48×48
Qt5QWindowToolSaveBits auxiliary window appears during scan [GT:
dynamic-ground-truth--scan-phase-captured.md §1].

## 7. SCAN MODES EXPOSED TO THE USER

7.1 Selection surface. The user does NOT pick quick-vs-complete from a menu: every normal
entry starts the automatic quick→advanced two-phase pipeline (§3). Mode is chosen by WHICH
TARGET/SCENARIO the user picks [DOC: 07-user-flow-uiux.md §3; UIUX/08 §4].

7.2 Mode inventory:
- **Default scan of a selected location** (device tile → "Search for Lost Data" CTA): quick
  then advanced, same page, browse-while-scanning [GT: dynamic-ground-truth--scan-phase-captured.md;
  35-redesign-reference-atlas.md §5-§6].
- **Specify-a-location trio** (home, under "Specify a location" header): **Recycle Bin /
  Desktop / Select Folder** tiles — targeted-location scans (CDoScanRecycleBin-family) [GT:
  dynamic-ground-truth--landing-page-windows.md §4; 35-redesign-reference-atlas.md §5].
- **Lost Partition Rescue** (DrwLostDiskPage; 3 scenario cards: Partition Missing / Cannot
  Be Opened / BitLocker Missing/Damaged) → CDoScanLostPartition = deep + partition analysis
  [GT: 35-redesign-reference-atlas.md §5; DECODED: 04-recovery-workflow.md §2 table];
  "whole lost disk → deep scan" [DOC: 07-user-flow-uiux.md §2]. **Smart Partition
  Scanning** on whole devices (CPartitionScanFrame fronts the .mo analysers) [DECODED:
  UIUX/08 §2]; raw-device path = ScanThread type=5 [GT: og-codebase/log/DRWUI.log :636-646].
- **BitLocker** (CBitlockerStartWnd → unlock; keys via DRWService FVE pipe); **NAS / Linux /
  Cloud** (CDoScanRemoteDevice / CDoScanCloudDevice + CloudSearchController; "Cloud Scanning
  %1, Files Found:") [DECODED: 04-recovery-workflow.md §2; qt_strings_english.txt:296];
  **Recycle Bin direct scan** (RecycleBinScanNoRltWnd if empty); **SD/camera**
  (CSDCardDeviceListPage) [DOC: 07-user-flow-uiux.md §2].
- **Options layered on the pipeline**: RAW/deep carving toggle (settings +0x60 gate)
  [DECODED: DRWUI-exe--main-ui-architecture.md §9.4]; "Set Auto-Recover After Advanced Scan
  Completed" (CAutoRecoverMgr, state 5 "Auto_Trigger_Recover") [DECODED:
  qt_strings_english.txt:1170; 04-recovery-workflow.md §5.6]; "More recovery options" /
  "Changing Scan Location" / "Scan the entire disk." [DOC: 07-user-flow-uiux.md §3].
- Orchestration: CScanMgr (IScanMgr) singleton drives CDoScan{Partition,LostPartition,
  DeviceBase,CloudDevice,RemoteDevice} strategies (44 v-methods each) [DECODED:
  04-recovery-workflow.md §2; searchdll-family--architecture.md §6.1].

---

## OPEN QUESTIONS — corpus does not document

1. **Scan % gauge formula**: the exact engine→UI progress grammar (9%→34% circle value; only
   the GT inference "linear sector-throughput model" exists); sector-ticker denominator
   (134316032/31413598) vs total sectors undecoded.
2. **Meaning of "file chunks"** in "%1 file chunks scanned..." — chunk unit/milestone cadence.
3. **Any conditional variant of the quick→deep transition** (quick finds nothing / volume
   corrupted / FS undetected): no threshold, failure branch, or skip condition documented.
4. **CQuickScanCompleteWnd display policy**: whether it always appears at the boundary or is
   suppressed in some states (GT dynamic run captured no modal there).
5. **Stop-time session persistence**: whether an explicit Stop mid-advanced-scan writes an
   .rsf (auto-save documented only under the completion modal's Auto-Recover pipeline).
6. **Partial-scan resume semantics**: whether any path continues an interrupted scan from its
   last sector instead of rescanning.
7. **"Quick scan matched=N, total=M" counter semantics** (vendor log; likely filter/telemetry
   counters, not decoded).
8. **ScanThread type / m_iScanType / nStatus enumerations**: 0/1/5 observed; values 2/3/4 and
   the full bottom-area state machine not decoded.
9. **Quick-scan $Bitmap usage on NTFS**: bitmap build is complete-only per artifact, but
   whether the quick deleted-file branch consults a bitmap cache is not decoded.
10. **Advanced-scan stage ordering/concurrency**: structured re-scan vs RAW carving — parallel
    across the range or phased per region; per-stage weights unmapped.
11. **Progress weighting between quick and advanced phases** (gauge appears per-phase, 4.4,
    but phase-boundary mapping is not decoded).
12. **PAUSE mechanism**: cooperative engine-IO suspension (like CStopScanThread) or UI-only
    freeze; no dedicated decode.
