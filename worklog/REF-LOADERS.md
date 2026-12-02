# REF-LOADERS — How the reference (EaseUS DRW) loads, dispatches, and services its engines

Phase-0 study, **extraction agent D**. Purpose: ground truth for the DiskWizard clean-room Rust
port on (1) the MOM module system, (2) engine selection/dispatch, (3) parser→UI chaining,
(4) parse-boundary validation philosophy, (5) the utility layer, (6) pending-ops/RawFixer
boundary, (7) loader protections. Corpus root: `/home/z/my-project/repos/DiskWizard_research`
(read-only). Citation key: `artifact-path (FUN_NAME @ 0xADDR)` = verified in the named
decompile; `artifact-path §section` = doc claim; "doc-only, unverified in code" = no code cite
found; UNRESOLVED = corpus does not document. **CORRECTIONS.md was read first; every erratum
touching a claim below is marked [CORRECTED].**
Corpus re-verified 2026-12-02 against heicfast/DiskWizard_research @ 0a2f26a (re-upload of easeus-drw-research, same content; the re-upload de-brands file names — EU*→DW*, EaseUS-x64→DiskWizard-x64 — content identical, checksums verified); 59/60 corpus citations resolve (58 by cited path + 1 via that de-branding rename: EUUserData→DWUserData; 1 unresolved: re-workspace/artifacts/CORRECTIONS.md, absent from the re-upload); checksums verified.

---

## 1. The MOM module system (Module Object Model)

### 1.1 The loading contract (DECODED, re-verified this session)

`.mo` files are x64 PE DLLs (machine 0x8664 ×37 binaries) — "Module Object" — loaded by name.
Exact sequence, verified line-by-line in `ghidra-partition/PartitionRecovery_decompiled.c`:

```
FUN_1800017f0("DeviceManager")            // @0x1800017f0, lines 345ff: get module INTERFACE
  → FUN_180001d50("DeviceManager")         // @0x180001d50, lines 586ff: name → filename
      appends '.', 'm', 'o'  → "DeviceManager.mo" (literal char appends, 0x103 bound check,
      __report_rangecheckfailure() on overflow)
  → FUN_180001cd0("DeviceManager.mo")       // @0x180001cd0, lines 559ff:
      h = LoadLibraryA(name)
      p = GetProcAddress(h, "GetModule")    // line 571 — the ONLY export check
      if (!p) { FreeLibrary(h); return 0; } // fail = library freed, module never registered
      else return p(h)                      // GetModule(HMODULE) → module object
  back in FUN_1800017f0: builds "I" + name + "Module" into a stack buffer
  and calls (*(module_obj->vt[0]))(obj, "I<Name>Module")   // interface QI by NAME STRING
```
(evidence: `PartitionRecovery_decompiled.c` lines 345–700, re-read this session; identical
copy in the runtime module itself — `ghidra-mo/Mom_decompiled.c` `FUN_180004270` @0x180004270
with `GetProcAddress(hModule,"GetModule")` at line 3175, `FUN_180003890(p, hModule)` invoke).
`PartitionRecovery/mom-module-system--architecture.md` §1.1 is CONFIRMED by code.

### 1.2 Module entry exports and self-registration

- **`GetModule(HMODULE)`** is the required entry: Mom.mo's export (@`Mom_decompiled.c` line
  4453, symbol comment `0x57e0 10 GetModule`) stores the HMODULE into its global slot
  (`DAT_180010af8 = param_1`) then runs the module's **class registration** `FUN_180003e80()`.
  PartitionRecovery.dll's own case: registration = `FUN_180023130` @0x180023130 (called at
  decompile lines 17807/17904). (`mom-module-system--architecture.md` §1.1, code-confirmed.)
- **`CreateObject()`**: the per-class/root-object factory. Host example (RecoveryModule host
  load, `FUN_180010d60` @0x180010d60, `PartitionRecovery_decompiled.c` lines 11112–11235 —
  re-verified): builds `<exe_dir>\RecoveryModule.dll`, checks `PathFileExistsA`, on miss
  falls back to `<exe_dir>\PartitionRecovery\RecoveryModule.dll`, `LoadLibraryA`,
  `GetProcAddress(h,"CreateObject")` (line 11162), `root = CreateObject()`, then:
  `CCallBackOperate::__autoclassinit2(local_38, 8)` → register callback list via engine
  vtable+8 (`(**(code**)(*root+8))(root, cb_list, engine)`) → iterate the list
  (`FUN_1800116e0` begin / `FUN_1800116b0` end) and register each callback on the engine via
  vtable+0x38 loop (lines 11170–11190). This is the **callback/operator registration model**
  the whole engine line uses (CallbackOperator.mo = the plumbing; see §3.4).
- **Lazy + cached**: requests appear at call sites as `FUN_1800017f0("DeviceManager") /
  ("LdmManager") / ("Device") / ("Thread") / ("FileSystemAnalyser") / ("FileSystem") /
  ("PartitionRecoveryD")` (grep census: lines 156, 8481, 14554, 15252, 15929, 21729, 25155,
  30461 of `PartitionRecovery_decompiled.c`), singleton-cached in DAT_ globals
  (`DAT_1800cf698 = FUN_180001d50("Thread")` @21729; `DAT_1800cf670 = ("Error")` @21858).

### 1.3 Module identity — names, not GUIDs

- Identity = the **module name string** (`"Device"`, `"Thread"`, …) mapped to `<Name>.mo`,
  plus **interface name strings**. QI is string-based: `Mom_decompiled.c` `FUN_180004390`
  (@0x180004390) compares the requested name against `"IErrorObject"`-style literals;
  `PartitionRecovery_decompiled.c` `FUN_180001ef0` demangles MSVC type names
  (`class X::Y` → `X.Y`) for the `IObject::GetInterfaceEx` lookup; `FUN_180001a50` implements
  AddRef/Release-style refcounting on the returned interface (vtable+8 = Release, +0x10 =
  AddRef seen in `FUN_180001a50`). **No GUIDs anywhere in the MOM contract** (code census of
  all loader sites) — UNRESOLVED whether any secondary identity exists (none documented).
- Every module exports the `IObject` family (`??0IObject@@…`, `??_7IObject@@6B@` = vtable
  symbol) — the one universal COM-like contract (AddRef/Release/QueryInterface) —
  `mom-modules--ui-bridge-and-dependency-matrix.md` §3 (export-table census).

### 1.4 Two coupling styles + dependency model

`mom-modules--ui-bridge-and-dependency-matrix.md` §2–3 (evidence:
`raw-evidence/mom-modules/module_import_matrix.json`, pefile census — re-read this session):
- **Factory/plugin style**: matrix shows **24 of 30 `.mo`** export `GetModule`
  (CheckVersion, Common, Config, Device, DeviceManager, EFIBoot, Error, all 5
  FileSystemAnalysers, FileSystem(.Check), FatFormat, FatLib, LdmManager, Mom, NTFSUtil,
  Partition, PartitionRecoveryD, Thread, bitlockerhelp). NOTE: the doc's prose says
  "26 of 31" and lists RegLib/`NTFSLib*` — the mechanical matrix shows **RegLib.mo and
  NTFSLib.mo have NO factory export** (discrepancy recorded; matrix treated as ground truth).
- **Link-time style**: CallbackOperator.mo (29 mangled C++ exports), DeviceAdapter.mo (76),
  Log.mo (37), Fixup.mo (36), NTFSLib.mo (310 — the whole NTFS format-library surface:
  `CNtfsFileRecord…`, `MyTemplate::CSimpleArray<…>`) are consumed via PE import tables —
  same object model, different binding. Mom.mo/Common.mo export only the IObject family.
- Import graph is a **DAG rooted at Log.mo (imported by 15+) and CallbackOperator.mo (8)**;
  NTFSLib.mo = 5, DeviceAdapter/Fixup/FatLib = 4–5, Partition = 3, leaves ≤1. No cycles.
  Host DLLs (ToolsModule 7, PartitionRecovery.dll 7, CloneModule 7, MainModule 6,
  RecoveryModule 5, UILogic 5) import both styles.

### 1.5 Base object model + teardown

Skeleton (RTTI-verified across all 31 modules, `mom-module-system--architecture.md` §1):
`CModuleImpl<T>`, `CMomObject` (IObject base), `CEventObject`, `CStackObject`, `CAggObject`
(XPCOM-style aggregation/tearoffs), `CCloneObject`, `ConstructFunction`/`FunctorObject`/
`FunctorBindObject` (late-binding functors — visible live in `Thread_decompiled.c`
`CMomAggObject<class_CThread>` + `FunctorBindObject<…dnc::Functor…>` chains), `CErrorObject`.
**Teardown**: `FreeLibrary` is only called on the *failed GetModule probe* path
(`FUN_180001cd0`); no module-unload / teardown path is documented in code. The doc's claim
that hosts export `FreeModule`/`CanUnloadNow` is **doc-only, unverified in code** (absent
from the import matrix and from grep over the decompiles). UNRESOLVED — corpus does not
document .mo unload/teardown.

### 1.6 Threading kit (Thread.mo, 342 fns)

`CThread` ctor takes an **IRunObject functor**, calls its vtable+0x10, then
`_beginthreadex(NULL, 0, FUN_1800051a0, this, 4, &tid)` (`Thread_decompiled.c` @line 3570),
throws C++ exceptions with trace strings (`"CThread::CThread()"`, `"Create thread."`,
`"Create WaitExit Event."`). Sync kit: `CSyncObjectImpl` ×12, `CCriticalSection` ×5,
`CMutex` ×3, `CEvent`, `CTimer` (`Thread_decompiled.c` vftable census + `CMomObject<class_CMutex>`
chain). Engine-side workers additionally use Vista+ condition variables resolved dynamically
via GetProcAddress (`ntfs-engine-internals.md` §Record processing). UI side keeps a shared
work-stealing pool `CommonThreadPoolMgr` (`DRWUI-exe--thread-architecture.md`, 45 thread
classes; doc-level census).

---

## 2. Engine dispatch (SearchDLL factory contract)

### 2.1 The factory contract — 9/9 uniform

Every engine exports exactly two factories (both export-table and symbol census;
`SearchDLL/engine-matrix--factory-contract-verification.md` §1 + `searchdll-family--architecture.md`
§1): `HRESULT EUCreate<FS>Searcher(ICompleteFileSystemSearchController**)` and
`HRESULT EUCreate<FS>QuickSearcher(IQuickFileSystemSearchController**)` for NTFS/FAT/exFAT/
EXT4/HFS+/ReFS/Btrfs/ZFS. Exceptions: Btrfs spells `EUCreateBtrfsComplateSearcher` (vendor
typo preserved); RAW adds `EUCreateRAWSearcherForCellTest` + registry views
`EUGetAnalyserList/Map/Multimap`, `GetRawUserInfoMap` (NOTE: `GetRawUserInfoMap` is scan
*output* statistics, never input — CORRECTIONS.md #9). NTFS factory: `operator new(0x940)`
for CNTFSSearchController (2,368 B), ctor `FUN_180007ba0` (`ntfs-engine--deep-dive.md` §1).

### 2.2 Selection order at DRWUI

- **All 10 engine DLLs are preloaded** into globals `DAT_1425e6d30..78` by `FUN_14056c0d0`
  (LoadLibraryW; RAW/FAT/exFAT/Ext2/EXT4/NTFS/HFSPlus/ReFS/Btrfs/Zfs)
  (`DRWUI-exe--main-ui-architecture.md` §9.2; `architecture/04-recovery-workflow.md` §3).
- **Quick scan** — FS-type code of the volume indexes the factory map via `FUN_140577d40`
  switch: **0–2=FAT, 3=NTFS, 4–5=EXT2, 7=exFAT, 8=HFS, 9=EXT4, 10=ReFS, 13=ZFS** (+third
  dispatcher branch → Btrfs), then `GetProcAddress(h, "EUCreate<FS>QuickSearcher")(&p)`.
- **Advanced/deep scan** — `FUN_140580720` creates the FULL searcher set
  (`EUCreate{NTFS,FAT,EXFAT,ZFS,HFS,ReFS}Searcher`), appends each to a `std::list`, and adds
  `EUCreateRAWSearcher` only when settings flag +0x60 (deep-scan RAW gate `FUN_1400b1f30`)
  is set; a `std::function<string(string,string)>` naming/filter callback (FUN_140161fb0)
  is registered into RAW via vtable+0x48. Advanced = all engines in full mode + carving.
- **Lost partitions** are inserted as extra scan targets by `CGenericRecoveryController`
  ("Insert lost partition %s, %d, StartSector=%I64d, TotalSector=%I64d", sector size default
  512/0x200; `DRWUI-exe--main-ui-architecture.md` §9.2).
- **Where the FS code comes from**: the volume's partition-table entry / boot-sector probe
  by the MOM analyser layer — `PartitionRecovery_decompiled.c` `FUN_180019110` @0x180019110
  loads module "FileSystemAnalyser", `IObject::GetInterfaceEx` to the analyser interface, and
  calls analyser-vtable+0x38(analyser, device, 0, &out) to get the FS-name string stored at
  partition-info+0x40. Per-FS analysers: `{NTFS,CNTFSVolumeAnalyser}`, `{FAT,Ext,ExFat,Refs}`
  variants (RTTI, `MOM-modules/NTFSFileSystemAnalyser.md` etc.). **The probe ORDER (which
  analyser is tried first, what makes a probe succeed/fail at the boot-sector level) is
  UNRESOLVED — corpus does not document the analyser chain order or per-analyser probe
  criteria** (the per-module docs are RTTI stubs; no boot-sector magic table for the
  analyser layer exists in the corpus). Engine-side probes ARE documented: FAT flavor
  dispatch 0/1/2=FAT12/16/32 with "UNKNOWN" fallback (`fat-exfat-engine-internals.md` §FAT
  flow); RAW carve dispatch tries the **u16 first-2-magic-bytes key table first** (39
  entries, builder `FUN_180004320`), then the u32 4CC table, then raw_signs.json —
  "dispatch order INFERRED" per `SearchDLL/raw-dual-registry--u16-magic-keys.md` §1.
- **Pre-scan repair gate**: volumes whose FS metadata is damaged go to RawFixer FIRST; only
  volumes that resist RawFixer fall through to pure RAW carving
  (`PartitionRecovery/rawfixer-fs-repair.md` §Why-this-matters).

### 2.3 UI drives engines through the module bridge

The UI never talks to engine threads directly; all events flow the CMessageProxy pipe
(§3.4). Engine invocation itself is LoadLibrary/GetProcAddress + interface-pointer out
("C-style, no registry"), and progress/cancel flow back through `INotifyObserver`
(`mom-modules--ui-bridge-and-dependency-matrix.md` §1/§4).

---

## 3. Parser chaining: module → engine → result callbacks

### 3.1 Scan flow entry points (function + address set)

`CScanMgr` (IScanMgr) drives strategies `CDoScanPartition` / `CDoScanLostPartition` /
`CDoScanDeviceBase` → `CGenericRecoveryController` builds the FS→searcher map
(`FUN_140588760`) (`searchdll-family--architecture.md` §6; `05-scan-engine-architecture.md`
§2). Engine-side generic flow (HFS+ decoded, representative for all):
`QuickSearchFiles` → 1) open/analyse volume → partition context `FUN_18000b410`; 2)
`CPartitionVirtualVolumeDevice` (geometry from partition context — "Virtual" = works for
volumes the OS can't see); volume reader `FUN_18000af90(device, 0, totalSectors, …)`;
3) attach reader to embedded tree `tree->vtable[0x18](reader, 0)`; 4) unwrap
DetourDirectoryTree → build via `vtable[9]`; on error prints
`"Return Error:0x…" File:… Line:… Fuction:…` [sic] (`05-scan-engine-architecture.md` §4).

### 3.2 Engine controller IS the tree builder (multiple inheritance)

Constructor vtable sequence (HFS+ lines ~1240–1254): `obj[0] =
ICompleteFileSystemSearchController::vftable` → `CHFSPlusCompleteFileSystemSearchController`
→ `obj[0x1d] = IDirecotryTreeBuilder::vftable` [sic vendor typo] → `DetourDirectoryTree`
(the decorator intercepting node insertion for progress + dedup + raw/structured merge).
NTFS mirror: `EUCreateNTFSSearcher` → dual vtable `IBuildVolumeBitmap` at obj+0x37/+0x38
(`05-scan-engine-architecture.md` §3; `ntfs-engine--deep-dive.md` §1).

### 3.3 NTFS chain (the port's reference path)

- $MFT bootstrap `FUN_18001a3c0`: 64 KB read buffer; fixup `FUN_180041bb0`; header sanity
  `FUN_1800411d0` (magic 0x454C4946 "FILE"); $ATTRIBUTE_LIST fork `FUN_180041850(buf,0x20,0)`
  → fragmented-MFT handler `FUN_18001a540` (log "MFT file record has 0x20 attribute, MFT
  start sector is %I64d"); else `FUN_180041cf0` parses $DATA runlist → `FUN_180007550`
  installs the MFT stream.
- Record walk (batch loop `FUN_18001acc0`, deleted phase): magic → fixup `FUN_180041bb0` →
  secondary corruption check `FUN_180034b20` → `FUN_180041970` **base-record test
  (base_record != 0; extension-record skip keys on it — CORRECTED per CORRECTIONS.md #2:
  it is NOT the in-use bit test)** → parse `FUN_1800431d0` → validate `FUN_180043030` →
  props `FUN_180006db0(rec#, ctx, cluster*recsize, &aux, 0x200)` → filters: `flags & 4`
  skip, `name == NULL` skip, `name[0] == '$'` skip (metafiles); deleted branch
  `(flags & 0x10) == 0` → data-run viability walk (bitmap `FUN_18002c2e0`,
  iterator `FUN_1800340b0`/`FUN_1800341c0`): **gate is strict `0x3ff < size`** (Dec 21208)
  — files of exactly 1023 bytes take the fast-path with no bitmap check; the
  algorithms-v2 doc's `size >= 0x3FF` reading is wrong (CORRECTIONS.md #7). All-clusters-
  reallocated → props destroyed; partial keeps (salvage-over-purity asymmetry).
  (`ntfs-engine-algorithms-v2--deleted-viability.md` §1 with corrections applied;
  `ntfs-engine--deep-dive.md` §2–4.)
- Fixup chain `FUN_180041bb0`: `size < 0x400` → reject; `fixoff & 0xFF == 0` → reject; apply
  `FUN_180041a20`; validate USN-match-per-sector `FUN_180041370`; reapply `FUN_180041290`;
  copy-on-wrap via `FUN_180041cf0(ctx, rec, size, copy_flag)` (copy duplicates the buffer so
  fixup application cannot corrupt the shared scan buffer).
- USN at record+0x1E vs each 512-byte sector slot +0x1FE..+0x1FF (4 KB record = 8 slots);
  batch loader reads 0x1000-granular pages re-validated record-strided
  (`ntfs-engine-internals.md`; algorithms-v2 §5). $MFTMirr cross-reference sites
  52032/52102; $UsnJrnl strcmp sites 9070/19761/19868/20282.

### 3.4 Results marshalled to the UI

- **Result object**: `CNTFSFileProperties` (×233 refs — the dominant class). Serializer
  `FUN_180003440` field map: `{+0x19 u16 flags, +0x11 name, +0x1b u64 size, +0x23 u16,
  +0x25/+0x2d/+0x35 u64 times, +0x3d u8, +0x40 u64, +0x64/+0x60 u32, +0x48 hex runlist,
  +0x50 runlist-map}` = {flags, name, size, times, attributes, runlist-in-hex}; runlists
  stay in **hex-datarun text form** across engine→UI (DRWUI `FUN_1405f5150` parses the same
  form) — the shared engine↔UI datarun interface (`ntfs-engine--deep-dive.md` §6–7).
- **Trees**: engine builds `CFileNode`/`CFileSystemNode` via the DetourDirectoryTree;
  DRWUI `CDirectoryTreeManager` ingests; carved items via `IRawDirectoryTreeBuilder` →
  `LostTreeModel`/`LostTableModel` ("&Other deleted files", "&Lost data not found");
  structured nodes win in the merge.
- **Post-scan pipeline** (UI): classify `CSetClassifyThread` (FileFilter.xml 8 categories /
  **1,481 extensions** — corrected from 1,489 per CORRECTIONS.md #5), validate
  `CCheckNodeThread`/`CheckAnsyncToListThread` (extent readability, size sanity), filter
  `CAdvanceFileFilterMgr` + FilterFolder.ini, sort `CSortNodeThread`, thumbnails
  (`05-scan-engine-architecture.md` §7).
- **Progress events — the engine→UI bridge** (all functions cited in
  `mom-modules--ui-bridge-and-dependency-matrix.md` §1): engine thread → MOM service hub
  (`FUN_14026b8d0` singleton accessor → `FUN_14026bc20(hub,1)` query message service →
  `FUN_1402eeb90(svc, proxy+0x10)` register `CMessageProxy`'s `INotifyObserver` →
  `FUN_14026bce0` publish-back). `CMessageProxy` singleton `DAT_141bdc740` (thread-safe
  lazy init, MI: QObject + INotifyObserver @+0x10). Static shim `FUN_14089f970`: stack
  `CMessageSend` (24 B, ctor `FUN_14089fbb0`) → **thread-affinity probe `FUN_14089fd30`**
  (`QThread::currentThread() == QCoreApplication::instance()->thread()` — same thread →
  direct connect; cross-thread → queued marshaling; both slot strings
  `"2dispatch(int, void*,int&)"` byte-identical at RVA 0xe474d0/0xe47488) → emit
  `FUN_140b85dd0` = `CMessageSend::dispatch(int, void*, int&)` → hub slot
  `CMessageProxy::doDispatchMessage` → **15 UI subscriber classes** (CDetailPage family,
  `doReceivedEvent` device events, …), fanning to `ScaningRecoverMessage` status +
  `AnalysisGridWidget` sector map. Symmetric disconnect `FUN_14089fc90`. Architecture
  reading: engine threads never touch Qt objects; the envelope is create→connect→emit→
  destroy per message. Progress text: `CUIScanProgressInfo` ("%1 file chunks scanned...",
  "%1 files %2 have been found."); completion forces 100.0 (0x4059000000000000).

---

## 4. Input-validation philosophy

**What is validated at parse boundaries (code-cited):**

- **Magic**: MFT record "FILE" 0x454C4946 (lines 21152/34153/34159/55194); BAAD/'FILE0'
  family discriminated at `FUN_18002a780` (rec+0x5C '0' check); LDM VMDB 0x564D4442,
  TOCBLOCK 0x544F43424C4F434B, registry regf 0x66676572, hbin 0x6E696268; exFAT VHD-style
  boot CRC via `ChecksumDBR` (both boot sectors, primary 0 + backup LBA 12).
- **Structural sizes/geometry**: record size clamped ≥ 0x400 (1024 B) at walk (line 21138
  region) and inside fixup (`size < 0x400` reject); `buf_size = max(0x400, record_size)`;
  MFT record sizing rule `clusters_per_record < 0 → recsize = 1 << (-cpr)` else
  `cpr * bytes_per_sector` (RawFixer `NTFSFixer::CheckMFT`, early-out if bytes-per-sector
  == 0, sentinel 0xFFFFFFFF on failure; `rawfixer-v2--method-inventory.md` §3); LDM
  `disk_size << 9` vs `vblk_count * vblk_size` cross-check ("!!!VMDB and TOCBLOCK don't
  agree on the database size.!!!"); exFAT `CheckMustBeZero` reserved-field validation;
  `TryFixFromSectorsPerCluster` re-derives SPC from cluster-count invariants.
- **Version gates**: VMDB `u16@+0x12==4 && u16@+0x14==10` (4.10) else abort
  0xFFFFFFFC; TOCBLOCK bitmaps must be named "config"/"log"; hive header checksum vs
  regf+0x1FC else error 5 (`module-internals-wave2--ldm-reglib-ctbfile.md` §1–2).
- **Per-record integrity**: the full USN fixup chain §3.3 — applied at EVERY record
  boundary; attribute-type gates 0x20/0x30/0x40/0x80 (51006/52190/53409/54487).
- **Destructive-write safety**: RawFixer is transactional — every fixer implements `Undo`;
  `CopySectors` snapshots sectors before write; `UpdateDBR` writes the repaired sector;
  verify-after-fix (`IsValidRootDir`, `CheckMFT`, `ReadCluster`)
  (`rawfixer-fs-repair.md`, `rawfixer-v2--method-inventory.md` §1–2).

**What it trusts (cite = absence + explicit tolerances):**

- **Salvage over purity**: a failed-fixup or corrupt record is SKIPPED, never aborts the
  walk (`ntfs-engine--deep-dive.md` §9). Chain truncation tolerated (FAT partial files,
  size = min(entry size, chain walk)); one torn FAT copy tolerated
  (`CDoubleFATTable` choose-healthy; `fat-exfat-engine-internals.md`). FAT12 BAD cluster
  4087 followed RAW (garbage-tolerant continuation) — CORRECTIONS.md #3.
- It **trusts $Bitmap contents** as ground truth for overwrite detection (deleted-record
  viability §3.3; set-membership semantics INFERRED per algorithms-v2 §3/§7), and trusts
  its own read cache (`CStorageDeviceWithCache`) over re-reads. No documented bound checks
  on MFT record count vs $MFT size, or on attribute offsets within a record beyond the
  fixup/magic gates — UNRESOLVED (corpus does not document such clamps).

**Error propagation patterns:**

- Engine codes are **HRESULT-style 0x5002xxxx** (e.g. open-fail 0x5002…0004-class,
  read-fail 0x5002c…0004) surfaced through the same controller plumbing family-wide
  (`05-scan-engine-architecture.md` §4).
- Module layer uses **sentinel returns** (LDM 0xFFFFFFFE read-fail / 0xFFFFFFFD no-sig /
  0xFFFFFFFC version; RawFixer 0xFFFFFFFF abort), **CErrorObject/CMyError** objects,
  `CErrorManager`/`CErrorTrackManager` (Error.mo vftables @`Error_decompiled.c` 736–840),
  and C++ exceptions in infra (CThread throws). Diagnostic shape compiled into release:
  `"Return Error:0x%x File:%s Line:%d Fuction:%s"` [sic] + per-module `LogInfo`/cout.
- Progress/errors to UI ride `CCallBackOperate` objects (RAII `__autoclassinit2`) — the
  same machinery in RawFixer and the scan engines (`rawfixer-v2` §2).

**Corrected claims to NOT port**: there is **no 0xFFF resident-data cap** — that constant
is an MSVC `std::string` destructor artifact (CORRECTIONS.md #1; the
`ntfs-engine--deep-dive.md` §6 "clamp ≤ 0xFFF" claim is superseded). `searchdll-family--architecture.md`
§4.3's "EUUserData = engine signature source" is superseded by CORRECTIONS.md #9 (EUUserData
never reaches the RAW engine; sole consumer = DRWUI `CHKRepairFileSign` repair chain;
`GetRawUserInfoMap` is output-only scan statistics).

---

## 5. Utility-module inventory (what the NTFS engine line can adopt)

| Module (fns) | Provides | Port-relevant specifics |
|---|---|---|
| **Log.mo** (139; 37 exports, link-time) | `IEsLog`, `CFileMappingLog` — cross-process shared log ring | mapping name `"EPM_{1E956C11-4D20-49d7-B4C7-016A342A2D39}"`, size 0x10000 (64 KB), `OpenFileMappingA`→`CreateFileMappingA`→`MapViewOfFile(0xf001f)` (`FUN_180001650` @`Log_decompiled.c` 155–184), mutex-guarded writes + `WriteFile` flush, "Failed to request the permission to write to buffer!". DRW.exe loader owns the 2 MB sibling `"DRW_{…same GUID…}"` flushed every 5 s (`DRW-exe--launcher.md` :14/:39/:72). Pattern: a fixed shared-memory ring + mutex, host flushes. |
| **Thread.mo** (342) | worker-thread kit | `CThread(IRunObject functor)` + `_beginthreadex` (@`Thread_decompiled.c` 3570), `CSyncObjectImpl/CMutex/CCriticalSection/CEvent/CTimer`; MOM functor wrappers for late binding. UI side: `CommonThreadPoolMgr` work-stealing pool for short tasks. |
| **Common.mo / Config.mo** (617/605) | `CConfig`/`CConfigSection` INI-style config (`ConfigFormatError`), ICommonModule/IConfig services | the config layer the engine ini keys ride (`GetPrivateProfileIntW(L"search",L"fastsearch",1,ini)` — quick-scan gate, default ON, `ntfs-engine--deep-dive.md` §5). |
| **Error.mo** (282) | `IErrorBase/IErrorManager/IErrorModule/IErrorProc/IErrorTrackManager`, CErrorObject/CMomError | error-object + tracking model; pairs with the 0x5002xxxx engine codes. |
| **Device.mo** (3,474) | device abstraction: `CDiskEnumerator`, `CDiskDriveLayoutReadWriter` (raw layout R/W), `CStorageDevice/Job/Object/Pool/SubSystem`, `BitLockerManager`, `CWindowsStorageDevice` | opens `\\.\EPRDTDRV\{d}\{p}` / `\\.\EPRDTDRV\{d}\Volume\{n}`; imports libvmdk.dll + BitLockerLib.dll. The engine-side analogue is `CStorageDeviceWithCache` (read cache in front of raw IO) — the buffered-IO helper to port. |
| **DeviceManager.mo** (3,428) | enumeration/hot-plug/WMI, `CPartitionManager{,GPT}`, `CPartitionBootInfo`, **`CTbFile`** (backup-image-as-device: `{vftable; -1; 0; 0; 1}`, ctor `FUN_180047550`) | image files surface as storage devices so all analysers treat them like disks; geometry via `FUN_180011000`-style field copy: `size = (end-start) * sector_size`, sector math 0x200/512 defaults. |
| **DeviceAdapter.mo** (126; 76 exports, link-time) | `CDiskDevice`/`CPartitionDevice` bridging `IBlockDevice`/`IDiskGeometry`/`IDiskDeviceType`/`IVolumeDevice` | the narrow device adapter the hosts bind at link time; a good template for a Rust `BlockDevice` trait boundary. |
| **Partition.mo** (2,179) | `CMBR`, `CExtendMBR` (EBR chains), `CPartitionEntry{,GPT}` + iterators, `CRangeDevice` | partition-table structs + iteration for lost-partition detection. |
| **RegLib.mo** (302) | offline registry HIVE parser (read+write): `Hive/Key/Node/Val/BigData/FastLeaf/HashLeaf/Indirect/IndxLeaf`; export `RegAPI::OpenHiveByVolumeW` | regf magic + checksum gate, hbin allocator `((size>>12)+2)*0x1000`; consumers: CheckVersion + BitLocker FVE keys. |
| **CheckVersion.mo** (539) | Windows-install discovery: `CheckVersion`, `DiskContainer`, `FindPartitionPredicatorI`, `IsWindowsServerInstalled` | offline hives `$$$PROTO.HIV`, `CONTROLSET00`, `\SELECT\Current`, `\CONTROL\PRODUCTOPTIONS\PRODUCTTYPE`; **not** a module-version checker (name is about OS detection). |
| **FileSystemCheck.mo** (419) | chkdsk-style validation: `CCheckFAT`, `CCheckNTFSVolume`, `CFatChain`, `CFileAllocationTable`, `CNtfsVolume` | pairs with RawFixer.dll; also shells `WinChkdsk.exe`. |
| **Fixup.mo** (243; 36 exports) | `CBcd`, `CEFIFirstBcd` — BCD repair | `\\Registry\\Machine\\BCD00000000`, `\\ArcName`, `\\Device\\Harddisk%d\Partition0`, `\\.\PHYSICALDRIVE%d`. |
| **bitlockerhelp.mo** (1,239) | `CBitlockerHelpModule` — BitLocker structures + FVEK | reads `\ControlSet001\Control\FVEAutoUnlock\`; pairs with BitLockerLib.dll (XTS-AES via OpenSSL) and DRWService pipe `\\.\Pipe\DRWBitlocker`. |
| **NTFSLib.mo** (832; **310 exports**, link-time) | `CNtfsMFT`, `CNtfsMultiFileRecord`, `CMultiRecordWrapper`, `CAttributeBase/I`, `CNoresidentAttribute`, `CExtendMFT`, `CHardDriveIO` | the PartitionRecovery-side NTFS format library (EPM-shared), distinct from NTFSSearchDLL's engine copy. |
| **NTFSUtil.mo** (2,871) | `CClusterAllocator`, `CFatVirtual{View,BaseItem,DirItem,FileItem}` (virtual FS views over damaged disks), `CFirstVolumeMergeDeal`, resize/move algorithms | virtual-view pattern for consistent in-memory FS presentations over damaged content. |
| **Mom.mo** (331) | the MOM runtime core itself (loader §1.1–1.2) | port as the plugin-loader design: name→file→dlsym-style entry→registration. |
| Engine-side utilities (`NTFSSearchDLL`) | `CStorageDeviceWithCache` read cache; `CPartitionVirtualVolumeDevice`; `CMFTInfo` (shared_ptr); `GlobalMemoryStatus`-adaptive batch sizes; 64 KB MFT reads; 0x1000-granular batch loader | memory-adaptive batching + read cache + cluster-strided reads (`ntfs-engine-internals.md` §IO). |
| Kernel-side sector math | EPMNtDrv IRP read `Information = sectors << 9` (512-B sectors); device namespace `\\.\EPRDTDRV\{d}\{p}` | `02-kernel-driver-architecture.md` §2. |

---

## 6. Pending-operation engine + RawFixer boundary (know it, don't port it)

- **Pending-operation engine** (MainModule.dll/ToolsModule/RecoveryModule/CloneModule/
  UILogic; 1.17M decompiled lines in `ghidra-partition/`): transactional partition-editing
  core shared with EaseUS Partition Master. Pattern: **Controller (validate+configure) →
  Operation (plan) → PendingOperation (execute/rollback)**, queued by
  `COperationManager`(+Iterator), composed via `CPendingOperationComposition`, base
  `CPendingOperationCommon/Ex`, factories `CCreatePendingOperationDynamic`,
  `CMoveResizePendingOperationDynamic` (resize-while-applying), `CNullPendingOperation`.
  Vocabulary: create/delete/repartition, move/resize/merge/split, MBR↔GPT (`CMBRGPTBcdProc`),
  format/convert (CConvert2{Ntfs,Fat,Exfat}), copy/clone, wipe, boot repair
  (`CBcdAccess`, `CGenUEFISystemFile`/`CGenBIOSSystemFile`), RAID-5 rebuild, BitLocker
  turn-off. DRW uses it for whole-disk recovery (CDiskRepartitionPendingOperation +
  CCopyDisk*), WinPE media, and post-recovery boot rescue (`pending-operation-engine.md`).
  **Boundary for the port**: the scan/recovery product only *reads*; any write-side
  cooperation (volume lock) is this engine's, not ours.
- **RawFixer.dll** (3,446 fns / 86,575 lines, `i:\_drw_main\partitionrecovery\rawfixer\`):
  pre-scan FS repair. Facade `CRawFixer::Start` → `CheckPartition` (FS probe + damage
  assessment) → per-FS fixer. NTFSFixer: CheckDBR, CheckMFT, CheckSector, FixByScanSector,
  FixDBR, FixFromDBR, IsValidRootDir, UpdateDBR, Undo. FATFixer adds CheckBackupDBR (sector
  6), CheckFatTable/CheckCluster/CheckRootDir, IsValidDBR. ExFATFixer adds ChecksumDBR,
  CheckMustBeZero, CheckRoot, CopySectors, ReadCluster, TryFixFromSectorsPerCluster.
  Protocol: check → fix (in-place or from backup DBR or deep sector-scan) → UpdateDBR →
  verify → Undo available. Async via Concurrency::message<uint64> PPL agents +
  CCallBackOperate progress (same pipe as scan progress). **Port boundary: our product
  must DETECT the damage states RawFixer detects (same checks, read-only) but never write;
  volumes that "resist" repair in og fall to carving — in our port, irreparable metadata
  just downgrades the scan mode.**
- Repair-side correlate: FileSystemCheck.mo (CCheckNTFSVolume etc.) is the read-side
  validator paired with RawFixer (`mo-module-map.md` §Architectural insights 1).

---

## 7. Loader-level protections

- **The only load-time check is the `GetModule` export probe** (`FUN_180001cd0`: no
  GetModule → FreeLibrary + fail). No signature, hash, or version verification of `.mo`
  modules or engine DLLs is documented or present: grep over all artifacts and the
  decompiles finds **no WinVerifyTrust / CryptVerify* / module-hash code** at any loader
  site; the MOM loading contract has no version negotiation (no GetVersion export in the
  contract; module matrix `factory_exports` = GetModule/CreateObject only).
- `mom-modules--ui-bridge-and-dependency-matrix.md` §3's claim that hosts export
  `FreeModule`/`CanUnloadNow` is **doc-only, unverified in code** (absent from
  `module_import_matrix.json` and decompile grep).
- The only integrity-adjacent machinery in the product is elsewhere: Authenticode signing
  of the drivers (`02-kernel-driver-architecture.md` §1), the EUDCPEPM PID-token gate
  (driver-side, `b0|(b0+b1)<<8|…` of caller PID), and DRW.exe's crash watchdog. **Conclusion
  for the port: og has NO loader hardening; any Rust-side module integrity (hash/version
  manifest) would exceed the reference — document as a deliberate delta, not parity.**

---

## Confidence & gaps

- **High confidence (code-verified this session)**: MOM load chain FUN_1800017f0/1d50/1cd0 +
  "I<Name>Module" interface QI (PartitionRecovery_decompiled.c 345–700); Mom.mo loader copy
  FUN_180004270 + GetModule export @4453; RecoveryModule host load + CCallBackOperate
  registration loop FUN_180010d60 (11112–11235); factory export census (matrix JSON);
  NTFS engine chain, fixup chain, viability gate (with CORRECTIONS #2/#7 applied); RawFixer
  method table; LDM/RegLib parse gates and constants; DRWUI dispatch codes and loader
  globals (FUN_14056c0d0/FUN_140577d40/FUN_140580720 — doc-cited to DRWUI decompile, not
  re-opened by me); CMessageProxy/CMessageSend bridge function set.
- **Medium (doc-cited, plausible, not independently re-derived)**: 15-subscriber fanout
  counts, 42-thread census, quick-vs-complete semantic split, RAW u16→4CC→json dispatch
  order (marked INFERRED in source doc), DRWUI post-scan pipeline class behavior.
- **Corrected/superseded claims flagged**: 0xFFF resident cap (none exists), FUN_180041970
  = base-record test, viability gate strict `0x3ff < size`, FileFilter 1,481 ext / 34
  RawConfig toggles, EUUserData never feeds RAW carving, FAT12 BAD-cluster raw following.
- **UNRESOLVED (corpus does not document)**:
  1. The **FS-analyser probe order** (which of the {NTFS,FAT,exFAT,ext,ReFS} analysers is
     consulted first for a volume, and each one's boot-sector accept/reject criteria) —
     only the call shape (analyser vtable+0x38) is decoded.
  2. **MOM teardown/unload** — no FreeModule/CanUnloadNow evidence in code; FreeLibrary
     only on failed probe.
  3. **Module identity beyond name strings** — no GUIDs found; unclear if any exists.
  4. **Version/integrity checks on modules** — none exist (verified by absence), so the
     "CheckVersion" of the product is OS-detection, not module validation.
  5. **MFT record-count vs $MFT-size bound checks** and attribute-offset clamps inside a
     record beyond magic/fixup gates — not documented.
  6. Btrfs/EXT4/HFS/ReFS/ZFS engine internals beyond the family docs (only NTFS/FAT/exFAT/
     LDM/RegLib/RawFixer were deep-read for this sheet; the deep-dive artifacts exist and
     were spot-checked for corrections only).
