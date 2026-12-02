# RECYCLE-SEMANTICS — What the corpus actually documents about the reference's recycle-bin recovery flow

> Evidence agent dig, 2026-12-02. Source corpus (read-only): `/home/z/my-project/repos/DiskWizard_research`.
> Scope: the reference product's RECYCLE-BIN recovery flow — $I parsing, original-path
> restoration, the recycle result group, the twin pairing, the twin name grammar, and the
> per-binary recycle surface — to scope a dedicated recycle-flow port.
> Citations are `file:line` (primary = Ghidra decompiles under `re-workspace/reversed/`;
> `retdec` = the RetDec secondary decompile under `re-workspace/reversed/ci-multitool/searchdll/NTFSSearchDLL/`).
> Every claim below was verified first-hand in the cited decompile lines this session; the
> ONLY artifact-level documentation of the $I/$R mechanism is
> `re-workspace/artifacts/SearchDLL/fat-exfat-engine-internals.md:37-40` — the binary-level
> evidence below comes from the decompiles, not from any artifact prose.
> Read after D19 (`docs/PARITY-DELTAS.md:230-252`): D19 records the walk-side filters, the
> recycle-folder recognition, the SID test, the partitioner, the UI flow names, and the
> corpus gap (the bridge from the walk's unconditional filters to the recycle surface).
> This sheet does NOT close that gap; it documents what the recycle surface itself does.

Abbreviated paths used throughout:

- `NTFS` = `re-workspace/reversed/ghidra-searchdll/NTFSSearchDLL_decompiled.c`
- `retdec` = `re-workspace/reversed/ci-multitool/searchdll/NTFSSearchDLL/retdec_decompiled.c`
- `FAT` = `re-workspace/reversed/ghidra-searchdll/FATSearchDLL_decompiled.c`
- `exFAT` = `re-workspace/reversed/ghidra-searchdll/exFATSearchDLL_decompiled.c`
- `DRWUI` = `re-workspace/reversed/ghidra-drwui/DRWUI_decompiled.c`

---

## 1. The $I file BINARY FORMAT — what is and is not pinned

### 1.1 The pinned reader (NTFS engine, first-hand, both decompilers agree)

The reference's $I content reader is `FUN_1800365f0` (`NTFS:43318-43483`; retdec twin
`function_1800365f0` `retdec:58642-58847`). Step by step, all [CODE]:

1. **Read context** — `FUN_18002be40(0x30)` allocates a 48-byte read context (`NTFS:43354`;
   retdec :58653 `function_18002be40(48, …)`). Field layout built by the code:
   `[+0x00]` container object, `[+0x08]` the $I node, `[+0x10]` read-granularity (`int`),
   `[+0x14]` param_5 (`int`, the multiplier), `[+0x18]` the $I file size (`int64`),
   `[+0x20]` param_4 (a volume field, see §1.1.5), `[+0x28]` read buffer
   (`NTFS:43357-43363`).
2. **Read-granularity formula** — `read_granularity = (container->vtable[+0x28]()) * param_5`
   (`NTFS:43364-43366`; retdec :58672 `48 * a5`). The two callers pass
   `param_4 = *(param_1[5]+0x10)` and `param_5 = *(undefined4 *)(param_1[5]+0xc)` — two
   fields of the scan-controller's volume record (`NTFS:46585-46586`, and the same shape
   in the exFAT twin, `exFAT:40576-40577`). What the +0x28 virtual returns (sector size /
   cluster size) is **UNRESOLVED — corpus does not document** the unit's identity; only
   the formula is pinned.
3. **$I node's size** — from the $I node's property object: for `CNTFSFileProperties` a
   shortcut read; polymorphic path = properties vtable slot 3 (`NTFS:43367-43374`).
   Stored into the context at `[+0x18]`.
4. **$I stream getter** — properties vtable slot 15 (`[0xf]`) returns a stream/reader
   object; the `CNTFSFileProperties` shortcut wraps the data-run list at properties+0x48
   with `FUN_180033aa0` (`NTFS:43376-43384`). The reader `FUN_180038020` re-derives the
   same slot: node+0x30 → properties → vtable+0x78 (= slot 15) (`NTFS:44785`).
5. **The read itself** — `FUN_180038020(ctx, buf, &nread)` (`NTFS:44744-44840`):
   reads at most `min(0x400, filesize)` bytes (`uVar14 = 0x400; if (size < 0x400)
   uVar14 = size` — `NTFS:44779-44782`), walking the file's data-run chain
   (`FUN_1800340b0` @ `NTFS:44792`) and memcpy-ing out chunk pieces (`NTFS:44815`).
   0x400 = 1024 bytes; both v1- and v2-shaped $I files fit under it.
6. **The destination buffer** — `memset(&local_468, 0, 0x418)` — a 1048-byte stack
   buffer (`NTFS:43391`; retdec :58728 `memset(&v19, 0, 1048)`).
7. **VERSION FIELD** — the first DWORD of the buffer is compared against **1 and 2**:
   `if ((local_468 == 1) || (local_468 == 2))` (`NTFS:43398`; retdec :58740-58743).
   Anything else ⇒ no restoration (fall through to cleanup at `NTFS:43420`).
   The meaning of 1 vs 2 (which OS generation wrote the record), and any total-size
   distinction between them, is **UNRESOLVED — corpus does not document**.
8. **The path is located dynamically, not at a fixed offset** — a backward scan over the
   buffer's UTF-16 chars from wchar index **511** (`iVar4 = 0x1ff`, `psVar12 = local_6a`
   = the buffer's tail, `NTFS:43399-43400`; retdec :58749 `uint64_t v29 = 511`) looks
   for the **last L'\\' (0x5c)** (`NTFS:43408`; retdec :58753 `while (v30 != 92)`), and a
   NUL wchar is written at the string's end (`NTFS:43411`; retdec :58775).
9. **Drive-prefix gate** — only if a `':' (0x3a)` immediately followed by `'\\' (0x5c)`
   exists within the first part of the record (forward scan from wchar 0 bounded by the
   last-backslash index) does restoration proceed (`LAB_180036810`,
   `NTFS:43437-43482`; retdec :58781-58799 — `== 58` and `== 92`).
10. **What is restored** — the substring **after the last backslash** —
    `pWVar1 = &buf[lastBackslashIndex + 1]` (`NTFS:43409` — `(longlong)&local_468 +
    iVar4*2 + 2`; retdec :58767-58770 `v37 = …(v34 >> 31) + (int64_t)&v36` which
    resolves to `buf + 2*index + 2`). Both decompilers agree; see §2.

### 1.2 Fields the corpus does NOT document as parsed

- **File-size field** (commonly at +8 in the real-world layout): never read. The size
  used everywhere comes from the $I **node's NTFS properties** (§1.1 step 3), not from
  a header field inside the $I stream.
- **Deletion FILETIME** (commonly at +0x10): never read — no `FileTimeToSystemTime` /
  timestamp conversion appears anywhere near the reader; the 0x418 buffer is consumed
  only for the version dword (step 7) and the path wchars (steps 8-9).
- **Fixed path offset** (commonly +0x18): not pinned — the reader locates the path
  content dynamically (last-backslash + drive-prefix scans), never reading a "+0x18".
- The v1/v2 → OS-generation mapping and the v1=0x140 / v2=0x220 total-size distinction:
  **UNRESOLVED — corpus does not document**. (Those constants are real-world $I
  knowledge, NOT corpus evidence, and must not be cited as such.)

### 1.3 The same reader compiled into the FAT and exFAT engines

The identical algorithm (0x30 context, unit×multiplier granularity, slot-3 size,
slot-15 stream, `min(0x400, size)` read, 0x418 buffer, version ∈ {1,2}, wchar-511
backward 0x5c scan, 0x3a/0x5c drive gate, UTF-8 conversion, properties slot-1 setter)
is present in:

- **FAT engine**: `FUN_180003c10` — 0x418 buffer @ `FAT:2291`, version gate
  (`local_458 != 1 && local_458 != 2` → bail) @ `FAT:2298`, the 0x1ff backward scan @
  `FAT:2299-2320`; and a second copy inside `FUN_180016150` (`FAT:16216`, 0x418 buffer @
  `FAT:16309`).
- **exFAT engine**: `FUN_18002ac60` (`exFAT:35810`) — byte-for-byte the same steps
  (0x30 context @ `exFAT:35833-35846`, granularity `48 * a5` @ :35852-35853, size via
  properties vtable+0x18 @ :35855, stream via vtable+0x78 @ :35858, 0x418 memset @
  :35867, version {1,2} @ :35874, 0x1ff/0x5c loop @ :35875-35889, 0x3a/0x5c gate @
  :35899-35900, `WideCharToMultiByte(0xfde9, …)` in `FUN_18000d0b0` @
  `exFAT:21296`-region — the codepage-65001 twin of NTFS `FUN_180006610`
  `NTFS:4860-4878`).

The engine-side $I reader is therefore pinned well enough to parse the record's
version and original path. The layout is documented **only behaviorally** (where the
code reads), not as a field table with offsets/widths.

---

## 2. Original-path restoration — what is restored and where it goes

All [CODE], NTFS engine first, cross-checked retdec:

1. **The restored string is the ORIGINAL FILE NAME — the substring after the last
   backslash of the $I record's UTF-16 path — not the full original path.**
   `pWVar1 = &buf[k+1]` (`NTFS:43409`, retdec :58767-58770); its length is taken
   (`NTFS:43441-43445`), converted to UTF-8 via `FUN_180006610` = `WideCharToMultiByte`
   with codepage `0xfde9` (65001, UTF-8) (`NTFS:4860-4878`, called at `NTFS:43446`),
   and `std::string::assign`ed into a local (`FUN_1800026c0`, `NTFS:1280-1340`,
   called at `NTFS:43450/:43455`).
2. **Where it is set** — the paired node's properties object, via vtable **slot 1**
   (`(vtable + 8)(props, string_data)`, `NTFS:43458-43463`). Slot 2 is GetName (used
   at `NTFS:43414`), slot 3 the size (§1.1); slot 1 is a string SETTER — its exact
   method name is **UNRESOLVED — corpus does not document** RTTI names for
   IFileProperties (the interface name itself appears only via
   `CNTFSFileProperties::vftable` checks, e.g. `NTFS:43368`).
3. **The paired node is flagged** — `*(byte *)(node + 0x74) |= 4` (`NTFS:43476`;
   retdec :58825-58826 `*v51 = *v51 | 4` with `v51 = a2 + 116`). The engine-side
   "this recycle item had its original name restored" flag.
4. **Which node receives the name** — the **$R-named twin**. Both call sites order the
   arguments so param_2 = the $R side and param_3 = the $I side (the node whose stream
   is read): `NTFS:43725-43731` (the partitioner — if the index-found twin's name
   starts with "$I", it becomes param_3) and `NTFS:46579-46586` (the post-scan drain —
   same direction test).
5. **The drive-qualified prefix ("X:\\") is a validation GATE, not itself restored**
   — the 0x3a/0x5c scan (§1.1 step 9) only decides whether restoration happens
   (`NTFS:43437-43482`: no ":\\" found ⇒ skip to cleanup without setting anything).
   The full original directory path is NOT visibly stored anywhere by the engine
   reader; only the after-backslash name is.
6. **exFAT variant extracts more** — `FUN_18002ac60` additionally copies a
   NUL-terminated wide string out of the same buffer into a caller-supplied 0x800-byte
   buffer (param_6) when one is provided (`exFAT:35810` function, copy loop at the
   `LAB_18002ae44` region ~`exFAT:35907-35915`), and the exFAT caller
   `FUN_180031b30` (`exFAT:40904`) passes such a buffer (`exFAT` region :40935ff,
   `memset(local_848,0,0x800)`) and continues processing the extracted string through
   `FUN_180031530` (`exFAT:40613`). The exact semantic of that second string (full
   original path vs name) is **UNRESOLVED** — the copy loop's source index arithmetic
   is decompiler-mangled.
7. **DRWUI-side restoration pass** — a separate UI-side pass, logged
   `"restore file name %d\n"` (`DRWUI:1029314`), inside `FUN_14062b330`
   (`DRWUI:1029210`): it drives the UI-side pairing `FUN_14062ace0`
   (`DRWUI:1029096`, see §4.3), then walks the leftover index setting the UI-node
   recycle flag `*(byte *)(node + 0x72) |= 8` and the pair index `*(node + 0x48)`
   (`DRWUI:1029325-1029326`), and re-attaching display info
   (`FUN_14062c930` `DRWUI:1029306`-region sets `*(undefined2 *)(node + 0x6c) = 1`).
8. **Display path** — when building the results-path display, nodes carrying the UI
   recycle flag (read by `FUN_140452f00` = `*(byte *)(node+0x72) >> 3 & 1`,
   `DRWUI:727250-727254`) get `"$Recycle Bin\\"` inserted into the accumulated path
   (`DRWUI:731226-731231`, inside `FUN_140459420` @ `DRWUI:731101`); an
   original-path comparison helper appends `":\\$Recycle Bin"` to both sides before
   `_stricmp` (`DRWUI:746239-746245`, inside `FUN_140471b80` @ `DRWUI:746176`).

So: the corpus documents the original path being taken **from the $I content** (not
from the parent chain), reduced to the after-last-backslash **name**, set on the $R
twin's properties, plus a separate "Recycle Bin" display-path insertion on the UI side.
Whether any corpus site stores/uses the full original directory path as a single value
after the gate: **UNRESOLVED** (the exFAT copy-out of §2.6 is the only candidate and its
semantics are mangled).

---

## 3. The recycle result group — what the UI presents

### 3.1 The dedicated UI flow (DRWUI.exe side)

- **`CRecycleBinRecoveryController`** — RTTI class of DRWUI.exe
  (`re-workspace/rtti_classes.json`, DRWUI.exe list; no other binary owns it). The
  recovery-controller factory `FUN_14056bb20(scanType, …)` constructs it at **case 4**
  with a 0x940-byte object (`DRWUI:903297-903331`); ctor `FUN_140577180`
  (`DRWUI:910598-910627`) installs the `IRecoveryController::vftable` base then the
  `CRecycleBinRecoveryController::vftable` and sets a distinguishing byte at +0x19 = 1
  (the deleted and cloud controllers set +0x1b = 0 instead — case 0
  `DRWUI:903268-903285`-region, case 6/7 `DRWUI:903336-903347`-region). Sibling cases:
  0 = CDeletedRecoveryController (0x128 bytes), 6/7 = CCloudRecoveryController (0x118)
  (`DRWUI:903265-903356`). Destructor `FUN_140577390` (`DRWUI:910694`) walks three
  member lists (param_1[0x122]/[0x124]/[0x126], built by ctor calls
  `FUN_140579350/FUN_140579300/FUN_140579260` @ `DRWUI:910611-910624`) and calls vtable
  slot +0x80 on each element (`DRWUI:910704-910712`) — a consumer/notification
  interface whose concrete class is **UNRESOLVED**.
- **`RecycleBin` + `RecycleBinScanNoRltWnd`** — two further DRWUI RTTI classes
  (`re-workspace/rtti_classes.json`). `RecycleBinScanNoRltWnd` = the empty-recycle-bin
  result state (window class #52 in
  `re-workspace/artifacts/UIUX/03-window-class-map.md:68`): its ctor builds a title via
  the resource key `"RecycleBinScanNoRltTitle"` (`DRWUI:1650347`), an image via
  `"RecycleBinScanNoRltIcon"` (`DRWUI:1650390`), and a button `"SearchNltPopBtnRight"`
  (`DRWUI:1650400`); the message body is the tr-string "Can't find the data in the
  Recycle Bin? Please scan the lost data partition directly" with a "Got it" button
  (`DRWUI:1650516-1650520`, verbatim in
  `re-workspace/reversed/DRWUI.exe/qt_strings_english.txt:244`).
- **`Recycle::RecycleBin`** — a fourth, namespaced DRWUI class, used via
  `__RTDynamicCast(…, &Recycle::RecycleBin::RTTI_Type_Descriptor, …)` then a
  vtable+0x10 call producing a ~100-byte string triple (`DRWUI:152510-152560`). Its
  role beyond the cast site is **UNRESOLVED — corpus does not document**.
- **Entry points**: the home "Recycle Bin" tile (≈(310,474)–(490,560), click point
  (371,510) — `re-workspace/artifacts/UIUX/35-redesign-reference-atlas.md:158`; the
  landing-page trio Recycle Bin / Desktop / Select Folder =
  `re-workspace/artifacts/UIUX/dynamic-ground-truth--landing-page-windows.md:37,45,64`);
  `DRW.exe` accepts a `-recycle` command-line pass-through for shell-integrated
  launch (`re-workspace/artifacts/DRW-exe--launcher.md:88`); the scan-strategy table
  maps "Recycle Bin → CRecycleBinRecoveryController"
  (`architecture/04-recovery-workflow.md:48`) and "Recycle Bin → direct scan
  (RecycleBinScanNoRltWnd if empty results)" (`architecture/07-user-flow-uiux.md:32`).

### 3.2 Labels and grouping

- **Label "Recycle Bin"** — verbatim UI string (`qt_strings_english.txt:965`,
  0x1f5df; used through `QObject::tr` at `DRWUI:1210056`, `:1315054`, `:1666355`).
  The scan-target label chooser emits `L"Recycle Bin"` for recycle-type scans
  (`DRWUI:364269-364272`, the branch chosen when `FUN_1401bb9e0` (a recycle-scan-mode
  test) returns 0; sibling labels `L"Desktop"`, `L"Cloud"`, `L"CloudLocal"`,
  `L"Lostpartition"`+letter at `DRWUI:364232-364268`). The scan-parameter logger prints
  `"Scan Recyclebin:%d\n"` for the recycle-mode byte at params+0x31 vs
  `"Scan drive:%c \nPartition type:%d\nstrFolder:%s\nScan Desktop:%d\n"` otherwise
  (`FUN_1401ad740`, `DRWUI:314003-314008,314013`). The scan-tree builder logs
  `"buildScanTree scan folder=%1, desktop=%2, recyclebin=%3 device is null=%4"`
  (`FUN_140834130`, `DRWUI:1314162`). Saved sessions carry deviceType 3 whose label
  resolves to "Recycle Bin" (`FUN_14039ff20`,
  `re-workspace/artifacts/SaveScan/rsf-format--scan-session.md:169`).
- **Grouping machinery** — the UI node carries the recycle flag (byte +0x72 bit 3,
  `DRWUI:727250-727254`) and the pair index (qword +0x48, set at `DRWUI:1029325-1029326`
  and `:1030489`-region), set by the pairing pass of §2.7; `FUN_14062c930`
  (`DRWUI:1029306`-region) maps the pair index through a map and flags the node's
  properties (owner-bit via properties vtable +0x68/+0x70) and sets
  `*(undefined2 *)(node+0x6c) = 1`.
- **The exact result-tree group contract** (which node becomes the group root, its
  label source, whether the group replaces or augments the directory path, any
  "original location" column): **UNRESOLVED — corpus does not document** beyond the
  sites above. No "Original Path"/"Original Location" UI string exists in
  `qt_strings_english.txt` or `strings_ascii.txt` (grep negative, this session); the
  closest documented presentation is the `"$Recycle Bin\\"` display-path insertion
  (§2.8) plus the icon families below.

### 3.3 Icons (shipped `og-codebase/Resource/ImageResource.xml`)

- Home/device list: `<item type="33" normal="/DriveTypes/drivetype_ico_recyclebin.png">`
  (`ImageResource.xml:37`; catalogued at
  `re-workspace/artifacts/UIUX/01-visual-inventory.md:83`).
- Results left-tree root + breadcrumb: types 24/25
  `normal="/LeftTree/leftree_ico_root_recyclebin.png" path="/Path/path_ico_recycle_bin.png"`
  (`ImageResource.xml:78-79`) and variant types 124/125
  `leftree_ico_root_recyclebin0.png` (`ImageResource.xml:154-155`).
- The recycle bin's own system-node icon family, `<SystemNodeId>` id 20210705:
  report `filetype_ico_recyclebin_24.png`, icon/detail
  `filetype_ico_recyclebin_72.png`, preview `filetype_ico_recyclebin_160.png`
  (`ImageResource.xml:294-297`) — sibling system nodes are the lost-files folders
  (20190619/20190710) and the "Unimportant" bucket (20231211), i.e. the recycle bin is
  one of the special system tree nodes.

### 3.4 `IRecycleBinNode2UI` — engine-side bridge class

- RTTI `.?AVIRecycleBinNode2UI@@` exists ONLY in FATSearchDLL.dll, at 0x18006c410
  (`re-workspace/reversed/ci-multitool/searchdll/FATSearchDLL/rabin2_strings_data.txt:538`;
  `re-workspace/rtti_classes.json` FATSearchDLL.dll list;
  `re-workspace/artifacts/SearchDLL/fat-exfat-engine-internals.md:21`).
- The artifact claim: "`IRecycleBinNode2UI` surfaces recycle-bin items through the
  dedicated UI flow (CRecycleBinRecoveryController on DRWUI side) — including the
  `$I…/$R…` info/restore pairing by index across bin subfolders"
  (`fat-exfat-engine-internals.md:37-40`; the `$RECYCLE.BIN` name comparisons verified
  in code at `fat-exfat-engine-internals.md:101`).
- The decompile evidence: the Ghidra FAT decompile contains NO vftable reference to
  `IRecycleBinNode2UI` (grep over `FATSearchDLL_decompiled.c` = 0 hits) — the class is
  reachable in the binary's RTTI data but its instantiation/dispatch site is
  **UNRESOLVED — corpus does not document** how the object is created or which vtable
  slots it carries. The "pairing by index" half of the artifact claim IS code-verified
  (§4); the "IRecycleBinNode2UI surfaces … through CRecycleBinRecoveryController"
  linkage half is artifact-prose only — no code-level bridge between the two classes is
  present in the corpus.

---

## 4. The recycle list partitioner `FUN_1800369e0` — what it actually does

`FUN_1800369e0(param_1=tree/partition, param_2=file-node, param_3=parent-index,
param_4=tree, param_5=merge-out-list, param_6=…, param_7, param_8)` at
`NTFS:43504-43778`. All [CODE]:

### 4.1 Recycle-descendant test (the `bVar5` bit)

- Walks `param_2`'s parent chain (`puVar12 = puVar12[1]`, `NTFS:43550`) testing every
  ancestor with `FUN_18002e5b0`; ANY hit ⇒ `bVar5 = true` (`NTFS:43544-43549`); chain
  end with no hit ⇒ `bVar5 = false` (`NTFS:43571-43572`). A visited-list (`local_98`,
  insert `FUN_1800143b0` @ `NTFS:43560`) breaks cycles.
- `FUN_18002e5b0` (`NTFS:37355-37409`): the node's property object's vtable+0x38
  attribute must have bit 0x10 (directory), then the name (properties vtable+0x10) is
  `_stricmp`-compared against **"Recycler" (:37388), "Recycled" (:37393),
  "$Recycle.Bin" (:37398), "$RECYCLE.BI0" (:37403)** — 4 literals, case-insensitive;
  returns 1 in the low byte on match.

### 4.2 The tree-walk merge

- The RB-tree at `param_4` is keyed by payload+0x10 (a parent reference);
  `param_3` locates the lower/upper bounds (`NTFS:43596-43622` — a
  `std::map::_lower/upper_bound` walk), so the loop visits all records whose key
  equals `param_3`.
- For each payload `piVar2` with a non-null pair object at payload+0x18
  (`NTFS:43631`), subject to a same-deletion-state gate comparing the current node's
  and the payload's properties via vtable slot 0x1b / +0x72-bit-0 (`NTFS:43632-43647`
  — skip the payload when the two flags disagree), a fresh node is allocated
  (`FUN_180031070`, `NTFS:39209`) and wired: new[7] = the record, new[6] = the record's
  +0x18 object, new[0xb] = the record key, new[9] = param_3, new[10] = record+0x20;
  the record's +0x18 is moved and cleared (`NTFS:43672-43693`), and the new node is
  spliced into `param_2`'s child chain and, if `*piVar2 != 0`, appended to the
  `param_5` list (`NTFS:43694-43705`).
- After each payload the loop advances the tree iterator and frees consumed records
  (`NTFS:43735-43777`). Iteration ends when the bound range is exhausted
  (`LAB_180036e9d`, `NTFS:43625-43629`).
- Caller: `FUN_1800375a0` (`NTFS:44172`) loops this per parent level, starting at
  index 5 (the root directory) and following `*(node[7] + 0x20)` upward
  (`NTFS:44211-44232`) — i.e. the partitioner runs once per directory level while the
  path chain is reconstructed.

### 4.3 The twin pairing inside the partitioner (recycle descendants only)

- Gate: `if (bVar5 && …)` (`NTFS:43706`) — pairing only runs for nodes under a recycle
  folder.
- Lookup: `FUN_1800362f0(index, mergedNode, '\x01')` (`NTFS:43707`) — insert-or-match
  against a per-call index list (`local_88`, initialized at `NTFS:43539`).
- On match, direction is fixed by name: if the index-found twin's properties name
  starts with `'$'` + `'I'` (`NTFS:43725`), the call becomes
  `FUN_1800365f0(container, mergedNode /* $R side */, foundNode /* $I side */, …)`
  else the arguments swap (`NTFS:43726-43731`) — param_2 is always the $R-named node,
  param_3 the $I-named node (the one whose stream is read).

### 4.4 `FUN_1800362f0` — the index-based twin pairing rule (the actual pairing semantics)

`FUN_1800362f0(indexList, node, flag)` at `NTFS:43170-43313`:

1. If the node is null or the index empty: with flag != 0 push the node and return
   (`NTFS:43196-43211`).
2. The node's name must be ≥ 2 chars (`NTFS:43227`).
3. **Pairing key**: the node's own name decides which letter to seek — if it starts
   with `"$I"` the seek letter is `'I'` (0x49), else `'R'` (0x52) (`NTFS:43244-43250`).
4. **The match test**: for every index entry, copy the entry's name into a 272-byte
   buffer, **overwrite buffer[1] with the seek letter** (`local_158[1] = uVar15`,
   `NTFS:43285`), then `_stricmp(buffer, nodeName)` (`NTFS:43292`) — i.e. two names
   pair when they are equal case-insensitively EXCEPT the second character, which is
   flipped between 'I' and 'R'. The rest of the name — random segment AND any
   extension — must match case-insensitively, in full.
   A properties field at +0x19 (ushort for CNTFSFileProperties, polymorphic vtable
   slot 0 otherwise) is gated `< 0x105` (`NTFS:43266-43271`) — identity of that field:
   **UNRESOLVED** (a length gate is the plausible reading; not documented).
5. **Dedup/ordering**: the index is a `std::list` scanned linearly — FIRST match wins
   (`NTFS:43253-43305`); the matched entry is **removed from the index** (unlink,
   free, count-1, `NTFS:43294-43299`) — a consuming match, so each $R pairs with at
   most one $I and vice versa. The payload of the matched entry is returned.
6. **Insert rule**: on no match, and only with flag != 0, the node is pushed into the
   index if its name's first char is `'$'` (0x24) or `'#'` (0x23) — the check
   `(*name - 0x23U) < 2` (`NTFS:43307`) — via `FUN_1800246b0` (`NTFS:29083`,
   called `NTFS:43308`).
7. There is **no subfolder/SID component in the key** — the pairing key is the name
   alone (char[1]-normalized). This is the code-level substance behind the artifact's
   "pairing by index across bin subfolders" phrase (`fat-exfat-engine-internals.md:39`):
   twins in different SID subfolders of `$RECYCLE.BIN` still pair, because the index
   never keys on the parent.

### 4.5 The second, controller-persistent pairing site (post-scan drain)

`FUN_18003a2b0` (`NTFS:46375`) — the scan driver — (a) during its name-record loop,
pushes every record whose name starts `'$'` + `'I'` into the **controller-persistent
index at param_1+7** (`FUN_1800246b0(param_1 + 7, …)`, `NTFS:46489-46495`); (b) after
the walk, drains the pending list (counter at param_1[8], `NTFS:46551-46561`) calling
`FUN_1800362f0(param_1 + 7, node, '\0')` (flag 0 = lookup only, no insert,
`NTFS:46563`) and, on a match, applies the same direction rule
(`NTFS:46565-46584` — found twin named `"$I…"` ⇒ param_3 = the found node) and calls
`FUN_1800365f0(param_1[6], $R, $I, *(param_1[5]+0x10), *(undefined4 *)(param_1[5]+0xc))`
(`NTFS:46585-46586`). This is the safety net for twins that never met inside a single
`FUN_1800369e0` call.

### 4.6 The SID-pattern test (context, from D19, code-verified)

`FUN_180044490` (`NTFS:53973-54001`): names ≥ 4 chars starting `"S-"`/`"s-"` ⇒ 1
(`NTFS:53987`); otherwise 1 if a flag-mode test holds (`FUN_18002e6f0` /
`FUN_180031730` < `FUN_180031720` with param_2 != 0, `NTFS:53988-53994`) or the node
is a recycle folder (`FUN_18002e5b0`, `NTFS:53992`). Its callers include the
name-record merge `FUN_180023350` (`NTFS:28213, :28236`, with flag '\x01' — a record
is treated as SID-folder-exempt when the test returns 0) and the listing-filter
regions `FUN_18003c520`/`FUN_18003c970` (`NTFS:48221, :48300, :48498` — flag variants
'\x00'/'\x01'). The bridge from the walk's unconditional listing filters
(`FUN_18001acc0`, D19) to this recycle surface remains **UNRESOLVED — corpus does
not document** (D19's gap; nothing this session contradicts it).

---

## 5. The $R twins' contents and the twin-name grammar

### 5.1 Contents — the role split (documented)

- The **$I twin is metadata-only** in the corpus: its data-run stream is the only
  stream read by the recycle code (§1.1 step 4-5; the reader reads it to get the
  version + path).
- The **$R twin is the recovered-content node**: it is the node that receives the
  restored original name (properties vtable slot 1, `NTFS:43463`), the engine recycle
  flag (`node+0x74 |= 4`, `NTFS:43476`), and whose properties (size, data runs)
  therefore carry the deleted file. No site in the corpus documents a dedicated $R
  content reader — the $R twin flows through the ordinary file-content path (its
  data-run list is the file's bytes). The corpus does NOT document the $R content
  being validated against the $I's size field (the $I size field is never read at
  all, §1.2).

### 5.2 Name grammar — what the corpus actually pins

Corpus-documented constraints (all [CODE]):

1. **First char**: `'$'` (0x24) or `'#'` (0x23) — the index-insert gate
   `(*name - 0x23U) < 2` (`NTFS:43307`); the engine's $I-direction test requires
   `name[0] == '$' && name[1] == 'I'` (`NTFS:43725`, `:46579`; DRWUI's variant adds
   `len ≥ 4`, `DRWUI:1030485-1030486`-region).
2. **Second char**: `'I'` or `'R'` — the flip pairing (§4.4 step 3-4). The FAT engine
   even **generates** the twin name by copying a name and overwriting byte[1] with
   `'R'` (0x52) (`local_468._1_1_ = 0x52`, `FAT:16306`).
3. **Remainder**: compared in full between twins — case-insensitively on the NTFS
   engine (`_stricmp` on the char[1]-normalized name, `NTFS:43292`), but
   **byte-exactly (memcmp) from byte 2** on the exFAT engine
   (`memcmp(pcVar6+2, lVar9+2, len-2)`, `exFAT:40571-40573`) and on DRWUI
   (`memcmp(pcVar7+2, lVar10+2, min(len)-2)`, `DRWUI:1029133`).
4. **The '#' variant (FAT-era grammar)**: a separate test comparing the **last two
   characters** of two exactly-8-char names against `"#I"`/`"#R"` case-insensitively
   (`FUN_180041ef0`, `FAT:54279-54460`; the 8-char gate `FAT:54306`, the tail
   comparisons `FAT:54332-54379`). So the corpus documents TWO twin grammars: the
   `$`-prefixed NTFS-style twins and the `#`-suffixed (name ends in `#I`/`#R`, 8-char
   names) twins; the engine index (§4.4) accepts both prefixes.
5. **Minimum length**: ≥ 2 chars overall (`NTFS:43227`); the UI-side $I test requires
   ≥ 4 chars (`DRWUI:1030485-1030486`-region).

**UNRESOLVED**: the "6-char random segment + original extension" grammar
(`$RRGKMVX.jpg`, `$RRCPQIL.jpg`) is NOT in the corpus. Those examples are the port's
own device-e2e observations recorded in `docs/PARITY-DELTAS.md` D19, not corpus
citations. The corpus documents no random-segment length, no extension requirement,
and no character-set constraint on the segment beyond the full-remainder match of
§5.2.3. Any port rule beyond "first char $/#, second char I/R, remainder matched in
full (case-insensitively per engine)" is extrapolation.

---

## 6. Which DLL implements the recycle surface — full enumeration

Every recycle-related site found in the corpus, by binary (decompile grep + RTTI +
artifacts; EXT4/HFSPlus/ReFS/Btrfs/Zfs/RAW engine DLLs have ZERO recycle references —
`grep -c "Recycle\|RECYCLE"` over each `*_decompiled.c` = 0, this session):

### 6.1 NTFSSearchDLL.dll (the deepest engine surface; NO recycle-named RTTI class — its 27 RTTI classes are all generic, `re-workspace/rtti_classes.json`)

| Function | Lines | Behavior |
|---|---|---|
| `FUN_18002e5b0` | `NTFS:37355-37409` | Recycle-folder recognition: directory attribute bit 0x10 + `_stricmp` vs Recycler / Recycled / $Recycle.Bin / $RECYCLE.BI0 |
| `FUN_180044490` | `NTFS:53973-54001` | SID-pattern test ("S-"/"s-" ≥ 4 chars) + recycle-folder + flag-mode fallbacks |
| `FUN_180023350` | `NTFS:28055` (SID gate :28213, :28236) | Name-record merge consulting `FUN_180044490` (flag 1) |
| `FUN_1800375a0` | `NTFS:44172` (calls :44213) | Per-parent-level driver of the partitioner, from root index 5 |
| `FUN_1800369e0` | `NTFS:43504-43778` | The recycle list partitioner (§4) |
| `FUN_1800362f0` | `NTFS:43170-43313` | Index-based $I/$R twin pairing (flip char[1], consuming first match, '$'/'#' insert gate) |
| `FUN_1800365f0` | `NTFS:43318-43483` | $I stream reader + original-name restoration (§1, §2) |
| `FUN_180038020` | `NTFS:44744-44840` | The stream reader: min(0x400, filesize) bytes from the data runs |
| `FUN_180006610` | `NTFS:4860-4878` | UTF-8 conversion (WideCharToMultiByte, CP 65001) |
| `FUN_18003a2b0` | `NTFS:46375` | Walk driver: pushes "$I"-prefixed records into the persistent index (:46489-46495); post-scan drain pairing (:46548-46590) |
| `FUN_18003c520` / `FUN_18003c970` | `NTFS:48195` / `NTFS:48401` (tests :48221, :48300, :48498) | Listing surfaces consulting `FUN_180044490` (flag variants) |

### 6.2 FATSearchDLL.dll — owns the `IRecycleBinNode2UI` RTTI (the only binary that does)

- RTTI `.?AVIRecycleBinNode2UI@@` @ 0x18006c410
  (`re-workspace/reversed/ci-multitool/searchdll/FATSearchDLL/rabin2_strings_data.txt:538`;
  `fat-exfat-engine-internals.md:21`); instantiation site UNRESOLVED (§3.4).
- 4-literal folder recognition `_stricmp` "Recycler"/"Recycled"/"$Recycle.Bin"/"$RECYCLE.BI0" (`FAT:1668-1677`); `$RECYCLE.BIN` sites at `FAT:11799` (walk skips a call for it), `FAT:15974/16014/16053`, `FAT:30388`; the `$RECYCLE.BIN` root node stored at partition+0x80 with twin trees at +0x60/+0x70 (`FAT:45420-45470`).
- Twin grammar: `FUN_180041ef0` `#I`/`#R` last-two-chars test (`FAT:54279-54460`); twin-name generation byte[1]='R' (`FAT:16306`).
- $I readers (same algorithm as NTFS): `FUN_180003c10` (`FAT:2253`, buffer :2291, version :2298) and inside `FUN_180016150` (`FAT:16216`, buffer :16309).
- Artifact: `fat-exfat-engine-internals.md:37-40` (the `$I…/$R…` pairing claim), :71 (exFAT mirrored), :101 (confidence note).

### 6.3 exFATSearchDLL.dll

- 4-literal folder test (`exFAT:40583-40592`); `$RECYCLE.BIN` sites `exFAT:4066, 6720, 6830, 7152, 13121, 13243, 42135, 42147`.
- Pairing driver `FUN_1800312f0` (`exFAT:40530-40608`): iterates a pending-vector (param_1+0xe0..0xe8), '$'/'#' + second-char-'R' gate (:40552-40555, :40600-40602), 4-literal parent-folder gate (:40582-40596), index-vector search `name[1] == 'I'` + `memcmp` from byte 2 (:40571-40573), then `FUN_180031b30` (`exFAT:40904`, the pair processor with the 0x800 buffer).
- $I reader twin `FUN_18002ac60` (`exFAT:35810`) with UTF-8 converter `FUN_18000d0b0` (CP 65001).

### 6.4 DRWUI.exe (the UI surface)

- RTTI: `CRecycleBinRecoveryController`, `RecycleBin`, `RecycleBinScanNoRltWnd`, `Recycle::RecycleBin` (`re-workspace/rtti_classes.json`); factory case 4 (`DRWUI:903297`), ctor/dtor (`DRWUI:910598`, `:910694`).
- Folder tests: `FUN_140392270` (4-literal, header `DRWUI:610547`, `_stricmp` body
  `:610580-610636`), `FUN_1403923b0` ("$Recycle.Bin" only, `DRWUI:610612-610646`),
  `FUN_140392470` (parent-chain + cycle guard, `DRWUI:610648-610696`).
- Pairing: `FUN_14062ace0` ($R/#R gate `DRWUI:1029117-1029121`, memcmp-from-byte-2 `:1029133`, "$RECYCLE.BIN" parent check via `_strupr`+`strcmp` `:1029152-1029160`, flags `:1029169-1029180`, desktop.ini special case `:1029199`-region), driver `FUN_14062b330` (`DRWUI:1029210`, "restore file name %d" `:1029314`), helpers `FUN_14062c930`/`FUN_14062cde0` (`DRWUI:1029306`-region, `:1030489`-region).
- Presentation: recycle flag `FUN_140452f00` (`DRWUI:727250`), display-path "$Recycle Bin\\" insertion (`DRWUI:731226-731231`), ":\$Recycle Bin" comparison (`DRWUI:746239-746245`), label chooser (`DRWUI:364269`), scan-param log (`DRWUI:314003`), scan-tree log (`DRWUI:1314162`), StrStrIA "$recycle.bin" path checks (`DRWUI:421607`, `:647168`, `:1885178`), empty state (`DRWUI:1650251-1650520`), deviceType-3 label (`rsf-format--scan-session.md:169`).
- Artifact prose: `DRWUI-exe--main-ui-architecture.md:75` (RecycleBinScanNoRltWnd), :101 (controller family); `08-scan-phase-deep-dive.md:56`; `09-results-phase-deep-dive.md:37`; `01-visual-inventory.md:43,54,83,91`; `03-window-class-map.md:68`; `35-redesign-reference-atlas.md:158`; `dynamic-ground-truth--landing-page-windows.md:37,45,64`; `architecture/04-recovery-workflow.md:48`; `architecture/07-user-flow-uiux.md:32`; `architecture/05-uiux-architecture.md:41` (iconography).

### 6.5 Other binaries

- **DRW.exe**: `-recycle` command-line pass-through (`DRW-exe--launcher.md:88`).
- **cloud_session.dll**: RTTI `class RecycleBin` (`per-binary/cloud_session.md:42`) — a cloud-domain recycle surface (iCloud/Dropbox trash), unrelated to the disk engines; no further documentation.
- **DRWReport.exe**: no recycle-named RTTI class; its only tie is the deviceType→label table in DRWUI noted above (rsf doc).
- **EXT4SearchDLL / HFSPlusSearchDLL / ReFSSearchDLL / BtrfsSearchDLL / ZfsSearchDLL / RAWSearchDLL**: zero recycle references (grep-verified) — the recycle surface exists ONLY in the NTFS/FAT/exFAT engines + DRWUI/DRW + the cloud library.

---

## 7. UNRESOLVED — corpus does not document (consolidated)

1. **The walk→recycle bridge** (D19's gap, re-confirmed): how $-prefixed / hidden+system recycle records survive the walk's unconditional listing filters to reach the recycle surface. Nothing read this session documents it.
2. **The $I field table**: size-at-+8, deletion-FILETIME-at-+0x10, fixed path offset (+0x18), v1/v2 OS-generation meaning, v1=0x140/v2=0x220 total sizes — none are documented; only the version dword {1,2} and the dynamically-located UTF-16 path are pinned (§1).
3. **The +0x28 virtual unit and the +0xc multiplier** semantics (cluster size? sector size? MFT record size?) — formula pinned, unit identity not (§1.1 step 2).
4. **IFileProperties vtable slot 1's method name** (the string setter used for the restored name) and slots 0x1b/0x68/0x70/0x80 identities — behavioral only (§2, §3).
5. **IRecycleBinNode2UI**: instantiation site, vtable slots, and its actual linkage to CRecycleBinRecoveryController — RTTI + artifact prose only; no code site found in any decompile (§3.4).
6. **The result-group contract**: which node becomes the recycle group root, the label source for the group node, any "original location" column (no such UI string exists), and the exFAT second-string (full original path?) semantics (§2.6, §3.2).
7. **The 6-char random + extension twin grammar** — port observation (PARITY-DELTAS D19), not corpus; corpus pins only char[0] ∈ {'$','#'}, char[1] ∈ {'I','R'}, remainder matched in full (case-insensitively on NTFS, byte-exactly on exFAT/DRWUI) (§5.2).
8. **The properties +0x19 field gated < 0x105** in the pairing scan (§4.4 step 4) — identity undocumented.
9. **`Recycle::RecycleBin`** (DRWUI) — cast site only (§3.1).
