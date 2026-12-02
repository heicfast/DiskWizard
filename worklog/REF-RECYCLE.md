# REF-RECYCLE — Windows Recycle Bin recovery line of the EaseUS DRW reference

> Extraction agent B (recycle-flow session). Corpus: `/home/z/my-project/DiskWizard_research`
> (read-only). Every claim below was re-read in a decompile or artifact this session unless
> marked doc-only or UNRESOLVED. Decompile abbreviations (paths under the corpus root):
> - `[SD]` = `re-workspace/reversed/ghidra-searchdll/NTFSSearchDLL_decompiled.c` (62,395 ln)
> - `[FD]` = `re-workspace/reversed/ghidra-searchdll/FATSearchDLL_decompiled.c` (64,659 ln)
> - `[ED]` = `re-workspace/reversed/ghidra-searchdll/exFATSearchDLL_decompiled.c` (58,044 ln)
> - `[DU]` = `re-workspace/reversed/ghidra-drwui/DRWUI_decompiled.c` (2,381,187 ln)
> - `[IR]` = `og-codebase/Resource/ImageResource.xml` + `og-codebase/style.css`
> - `[STR]` = `re-workspace/reversed/DRWUI.exe/{strings_ascii.txt,qt_strings_english.txt}`
> Citations: `([SD] FUN_xxxx @ :line)`; the Ghidra address is `0x` + the FUN suffix.
> Doc claims cite `corpus-path §section` / line.
>
> **Correction of the entry-point attribution**: the three "recycle" functions the prior sheets
> cite (FUN_18002e5b0, FUN_180044490, FUN_1800369e0) live in **NTFSSearchDLL** (`[SD]` — the
> 0x180000000 image base), NOT in DRWUI (whose decompile uses FUN_140xxxxx naming). The line
> numbers given in PARITY-DELTAS D19 resolve exactly in `[SD]` (:37355, :53973, :43504). The
> recycle surface is therefore ENGINE-side plus a parallel DRWUI-side surface (§9).
> Cross-references (do not restate): REF-NTFS.md §8 (result groups, "File Path Lost" −0xF,
> type-ID 0x18/7), docs/PARITY-DELTAS.md D19 (recycle-family listing exemption — ported),
> REF-SCAN.md (scan phases), FILTER-MODEL.md (config filtering).

## 1. Where the recycle surface lives (census)

- **Engine classes**: `IRecycleBinNode2UI` RTTI in FATSearchDLL
  (`.?AVIRecycleBinNode2UI@@` @ reversed/FATSearchDLL.dll/strings_ascii.txt:961) — the recycle
  bridge class name; NTFSSearchDLL has no such-named RTTI but carries the full behavior set
  (§2–§5) in unattributed functions. Doc: fat-exfat-engine-internals.md:21,37–40 —
  "`IRecycleBinNode2UI` surfaces recycle-bin items through the dedicated UI flow
  (CRecycleBinRecoveryController on DRWUI side) — including the `$I…/$R…` info/restore
  pairing by index across bin subfolders."
- **DRWUI classes**: `CRecycleBinRecoveryController` (RTTI `.?AVCRecycleBinRecoveryController@@`
  @ [STR] strings_ascii.txt:40914; ctor `FUN_140577180 @ [DU] :910590-910620` — derives
  IRecoveryController, sets own vftable @ :910598); `RecycleBinScanNoRltWnd` (RTTI
  @ [STR] strings_ascii.txt:20654; widget objects RecycleBinScanNoRltTitle/Icon @
  ui-resources/objectname_loop.json:18784-18820); `Recycle@Recycle` (RTTI
  `.?AVRecycleBin@Recycle@@` @ [STR] strings_ascii.txt:40557 — namespace-qualified class,
  no decoded behavior).
- **Doc map**: architecture/04-recovery-workflow.md:48 — "Recycle Bin | (context) |
  CRecycleBinRecoveryController" (scenario→controller routing table);
  DRWUI-exe--main-ui-architecture.md:101 — IRecoveryController family list.

## 2. Recycle-folder recognition — the four literals

- **Engine test `FUN_18002e5b0 @ [SD] :37355-37409`** (the function D19 cites as ":37388-37403"):
  node → props (`FUN_1800311f0` = node+0x30 @ :39299-39303); gate 1 — directory: props vtable
  +0x38 returns u16, must satisfy `(u & 0x10) == 0x10` @ :37378-37381; gate 2 — parent: node+0x08
  (`FUN_1800312a0` @ :39348-39352), if non-null its vtable+8 call must be non-zero @
  :37382-37386; then the node's name (props vtable+0x10) is `_stricmp`-compared,
  **case-insensitive**, against exactly four literals, in order, return-true-on-match @
  :37388-37408: `"Recycler"`, `"Recycled"`, `"$Recycle.Bin"`, `"$RECYCLE.BI0"` (the last with a
  zero — byte-exact; a corrupted-variant catcher, semantics undocumented). Name equality only —
  not a path substring test.
- **DRWUI mirror**: identical four-literal chain `FUN_140392270 @ [DU] :610547-610601` (dir bit
  @ :610570-610573, parent gate @ :610574-610578, _stricmp chain @ :610580-610600); a
  `$Recycle.Bin`-only variant `FUN_1403923b0 @ [DU] :610606-610642`.
- **DRWUI ancestor-chain test `FUN_140392470 @ [DU] :610647-610687`**: walks parents
  (`FUN_1400886b0`) upward; with mode 0 tests each ancestor with the four-literal test, with
  mode 1 with the $Recycle.Bin-only test; a visited-set (`FUN_140392550 @ :610692-610728`)
  breaks cycles. I.e. "is any ancestor a recycle folder".
- **FAT engine**: same four literals as an ancestor-chain walk @ [FD] :1668-1677 (dir bit via
  props vtable+0x38 @ :1663-1664, parent gate @ :1665-1666). exFAT engine: ten `_stricmp
  "…$RECYCLE.BIN"` sites (@ [ED] :4066, :6720, :6830, :7152, :13121, :13243, :42135, :42147)
  plus one `"$RECYCLE.BI0"` @ [ED] :40592 — doc phrasing "mirrored from FAT engine (multiple
  _stricmp sites)" (fat-exfat-engine-internals.md:71,101).
- String-table proof of the literals on the DRWUI side: `$Recycle.Bin` / `$RECYCLE.BI0` /
  `Recycler` / `Recycled` @ [STR] strings_ascii.txt:35392-35395; `$recycle.bin` (lowercase, the
  substring form) @ :25701, :30739, :34938; `$RECYCLE.BIN` @ :36019.

## 3. The recycle-family node test — SID subfolders + $R twins (`FUN_180044490`)

`FUN_180044490(node, flag) @ [SD] :53973-54001` — the predicate D19 cites as ":53987":

1. Name (via `FUN_1800319c0` @ :39651-39679 — node+0x40 override name first, else props name
   at +0x11, else the empty-string constant). NULL name → false.
2. **SID-subfolder test** @ :53986-53997: `strlen ≥ 4 && (name[0]=='S' || name[0]=='s') &&
   name[1]=='-'` → **true**. (SIDs are `S-1-5-21-…` — per-user bin subfolders.)
3. Otherwise @ :53988-53994 — true if ANY of:
   - `FUN_18002e6f0(node)` — the **$R-twin-name test** @ [SD] :37414-37455: name len > 1,
     `name[0] ∈ {'#','$'}` and `name[1]=='R'` @ :37434-37436, and the name is NOT a member of
     the set `"$RmMetadata$Reparse$Repair"` (set built @ :37435, containment search
     `FUN_180020520` @ :37437; not-found (−1) → true @ :37438-37439). I.e. an `$R…`/`#R…` name
     that is not one of the three `$R`-prefixed NTFS metadata names. (`#`-prefix is an
     engine-internal alternative prefix — also at [SD] :43307 add-gate `(byte)(c-0x23U) < 2`
     i.e. c ∈ {'#','$'}, and `[DU] :1029126-1029127`/`:1028549` '$R'/'#R' and '$I'/'#I'
     variants. Semantics of '#' UNRESOLVED.)
   - `(FUN_180031720(node) < FUN_180031730(node)) && flag != 0` @ :53989-53991 — node+0x50 <
     node+0x48 (both u64 node fields, ctored to −1 @ FUN_180031070 :39237-39238; +0x48 =
     parent's +0x50 per the tree-link `FUN_1800312b0 @ :39372`, so plausibly parent-ref vs
     self-ref — exact identity UNRESOLVED), only when the flag argument is set.
   - `FUN_18002e5b0(node)` — is a recycle folder (§2).
- Used as an **exemption gate in the engine's merge/dedup logic** (§9): `[SD] :28213`
  (name-equal merge skips recycle-family), `[SD] :48221-48309` (FUN_18003c520: duplicate-name
  dedup — recycle-family nodes routed to FUN_18003cc20 instead of the normal replace), and
  `[SD] :48498-48517` (tree-walk: recycle-family excluded from the same-key dedup).
- **DRWUI mirror of the SID test**: `FUN_14062cfd0 @ [DU] :1030501-1030583` — the four-literal
  ancestor call @ :1030518, `$Recycle.Bin`-folder marker: sets a recycle-mode flag at
  `param_1+0x1a0 = 1` @ :1030529 and inserts node+0x50 into a map @ :1030526-1030527; the SID
  test in arithmetical form @ :1030547: `len > 3 && ((name[0] + 0xAD) & 0xDF) == 0 &&
  name[1] == '-'` (true for 'S'/'s'); `$I`-file gate @ :1030566 (`name[0]=='$' && name[1]=='I'`,
  len ≥ 2); final answer also true if node+0x48 is in the recorded vector
  `[param_1+0x150, param_1+0x158)` @ :1030574-1030581.

## 4. The $I/$R twin grammar and pairing

**Twin name grammar** (all forms byte-exact in the corpus): `$I`/`$R` (and `#I`/`#R`) +
random segment + original extension — evidenced by:
- Engine match rule `FUN_1800362f0 @ [SD] :43170-43313`: given a pending node's name and the
  current node's name, the **second character of the pending name is overwritten with the
  current node's prefix letter** ('I' if the current name is `$I…`, else 'R' — @ :43247-43250:
  `uVar15 = 0x49` / `0x52`) and the result compared with `_stricmp` @ :43292 — i.e.
  `$I<rest>` pairs with `$R<same rest>`, **case-insensitive, remainder from byte 2 on**.
- Match preconditions on the pending node: props present, name ≥ 2 chars @ :43221-43227;
  **name length (props+0x19, u16) < 0x105 (261)** @ :43266-43271 — twins with names ≥ 261
  bytes are never matched (the comparison buffer is 0x104 = 260 bytes + NUL, `memset @ :43251`).
- On match the pending entry is removed from the list (unlink+free @ :43294-43299) and the
  pending node returned. On no-match and add-flag: the node is appended **only if
  `name[0] ∈ {'#','$'}`** (`(byte)(*name − 0x23) < 2` @ :43307; append via FUN_1800246b0 @ :43308).
- `$R`-directory grammar evidence: `[DU] :1028524-1028531` — a *directory* named `$R`/`#R` with
  len ≥ 4 takes the twin-map insert branch (folders deleted to the bin are `$R<random>` dirs).

**Where pairing runs** (engine):
- `FUN_1800369e0 @ [SD] :43504-43778` — the child-list partitioner D19 cites as ":43544". It
  walks the incoming sibling chain; if **any node in the chain is a recycle folder**
  (`FUN_18002e5b0` per node @ :43544-43549) the batch flag `bVar5` is set (the visited-list
  accumulation is cycle protection @ :43550-43570, discarded either way @ :43574-43586). It then
  drains the per-parent-key subtree (std::_Tree walk keyed by record+0x10; find loops @
  :43601-43622) creating UI nodes (parent link, child-list insert @ :43681-43693, append to the
  result list when `*record != 0` @ :43694-43705), gated by **both parent-props and
  record-props having props+0x72 bit 1 set** @ :43631-43647 (bit 1 = the deleted-state bit —
  the same bit gates deleted-node handling at [SD] :28215-28232; see REF-NTFS §6/§8 for the
  +0x72 flags byte).
- For each created node, **if the batch is recycle-flagged**: `FUN_1800362f0(pendingList,
  node, 1)` @ :43706-43708 — the twin lookup; then the argument order is chosen by the found
  node's name: if it starts `$I` → `(new, found)` else `(found, new)` @ :43709-43730, and
  `FUN_1800365f0(controller+0x10, R_node, I_node, …)` @ :43731-43732 — i.e. **param_2 = the
  $R node, param_3 = the $I node** in both cases (§5).
- `FUN_18003a2b0 @ [SD] :46375-46594` — the results-finalize pass (called from the engine's
  post-scan tree build @ :42857): clears the pending twin list (param_1+7) @ :46407-46419; for
  every node in the result vector (ctx+0x130..+0x138): sets node+0x6c (u16) = 1 @ :46462, gets
  the name, and **registers every `$…`/`#…` node with name[1]=='R' or 'I' (len > 2)** into the
  pending list @ :46473-46496. After the node pass, while the pending list is non-empty
  @ :46549-46589: pops entries, `FUN_1800362f0(pending, node, 0)` (match-only, no add) @ :46563,
  same `$I`-order swap @ :46579-46582, and `FUN_1800365f0(param_1[6], R, I, ctx+0x10,
  ctx+0xc)` @ :46585-46586. This is the "pairing by index across bin subfolders" surface the
  doc describes (fat-exfat-engine-internals.md:39-40) — the index/sequence machinery proper is
  DRWUI-side (below).

**Where pairing runs** (DRWUI results-tree builder):
- The twin map handler @ `[DU] :1029100-1029203`: for a node named `$R`/`#R` (or `#R` +
  not-a-recycle-folder @ :1029126-1029127) it scans a pending map for a name equal from byte 2
  onward: `memcmp(name+2, other+2, min(len1,len2) − 2)` @ :1029136-1029142 (note: min-length
  prefix match — looser than the engine's full-length stricmp). When `param_3 > 0` (the
  per-bin-subfolder **index**): the node's display name is uppercased and `strcmp` against
  `"$RECYCLE.BIN"` — a folder literally named $RECYCLE.BIN, or any `#`-prefixed node, is
  skipped @ :1029161-1029163; otherwise the node is marked recycle-family: `+0x72 |= 8`
  @ :1029169 (live branch) or :1029180 (deleted branch — the latter also assigns a monotonic
  sequence from `param_1+0x178` into node+0x50 and node+0x48 = index @ :1029181-1029182).
  `desktop.ini` inside the bin also records the index (node+0x48 = param_3) @ :1029198-1029201
  — note desktop.ini is on the FilterFolder.ini hide-list
  (config-files/filtering-priority--config-layer.md:38) yet participates in the index bookkeeping.
  On a map hit → `FUN_14062cde0(param_1, R, matched, …, index)` @ :1029193 and the map entry
  is erased @ :1029194.
- `FUN_14062cde0 @ [DU] :1030408-1030496`: prepares a 0x800-byte wide buffer + 0x400 (wchar)
  capacity @ :1030418-1030462; requires the FS type to satisfy bitmask `0x488` (bits 3, 7, 11
  @ :1030466 — 3=NTFS, 7=exFAT per architecture/04-recovery-workflow.md:56-58; 11
  UNRESOLVED) and the matched node's name to be `$I…` (len ≥ 4) @ :1030477; then runs the $I
  parse (§5) and the tree re-parent (§6); on any miss it still marks `+0x72 |= 8` @ :1030489
  and sets node+0x48 = the index @ :1030490-1030492.
- `FUN_140629fb0 @ [DU] :1028485-1028565` (the caller): recycles-family classification first
  (`FUN_14062cfd0` @ :1028505); `$R`-named **directories** (folder deleted to bin) take a
  separate map path @ :1028514-1028531; `$I` **files** fall through to the +0x108 map
  @ :1028549-1028563.

## 5. The $I record parser — byte-exact layout evidence

Two independent implementations exist and agree; this is the strongest-documented part of the
recycle flow.

**Engine: `FUN_1800365f0 @ [SD] :43318-43483`** (called with the $R node as param_2 and the $I
node as param_3):
1. Allocates a 0x30-byte read task @ :43354; fields: task[4] = base-offset arg, task+0x14 (u32) =
   unit/sector-size arg @ :43362-43363; `task+0x10 = vtable+0x28(controller) × unit`
   @ :43364-43366; run buffer = count × 8 @ :43388.
2. Requires the $I node's props and its **file size**: engine reads `props+0x1b` (u64) directly
   for CNTFSFileProperties @ :43369 (DRWUI form: props vtable+0x18 getter @ :1027991); size
   must be > 0 @ :43375.
3. Builds the run-list via the props vtable+0x78 getter @ :1027994 (engine form: raw
   `props+0x48` passed to `FUN_180033aa0` @ :43376-43380 — the non-resident run-list field,
   cf. REF-NTFS §10); a props with no run-list gets no rename.
4. **Reads the $I file content** through `FUN_180038020 @ [SD] :44744-44830` into a
   **0x418-byte (1048) buffer, zero-filled first** @ :43391; the read length is
   **min(file size, 0x400 = 1024)** bytes @ :44779-44782; extent math is the standard engine
   formula `((vcn + LCN) × unit + base)` @ :44799-44803 (mirrors REF-NTFS §9).
5. **Version gate**: the first u32 of the record must be **1 or 2** @ :43398
   (`local_468 == 1 || local_468 == 2`); anything else → cleanup, no rename, no flag.
6. **Original-path scan**: scans UTF-16 wchars **backward from index 511** (buffer+0x3FE) for
   `L'\\'` (0x5C) @ :43399-43417 — the last backslash; the substring **after** it is the
   original basename. Then scans forward from wchar 0 for the drive-absolute prefix — a
   `L':'` (0x3A) immediately followed by `L'\\'` @ :43437-43440 with the loop bound
   "must occur before the last-backslash position" @ :43479-43482 — i.e. the original path
   must contain an `X:\` drive prefix, else the parse aborts (no rename, no flag).
7. **Rename**: converts the basename to a narrow string (`FUN_180006610(wide, wcslen, &out)`
   @ :43441-43446), then **calls the $R node's props vtable+8 with it** @ :43458-43463 —
   SetName (the same slot `[DU] FUN_140629120 @ :1027926` uses: `(**(code **)(*props+8))(props,
   narrow_name)`), replacing `$R<random><ext>` with the **original file name**.
8. **Marks the node**: `$R node+0x74 |= 4` @ :43476 — the "recycle-restored" bit.

**DRWUI: `FUN_140629260 @ [DU] :1027948-1028068`** — the same algorithm with the same
constants: 0x30 task @ :1027977; task fields @ :1027985-1027989; size via props vtable+0x18 @
:1027991; run-list via props vtable+0x78 @ :1027994; **memset 0x418 buffer @
:1028001; read `FUN_14054b830(task, 0, buf, 0x400)` @ :1028004**; **version gate {1,2} @
:1028008**; backward 0x5C scan from wchar 511 @ :1028010-1028027; `':'`+`'\\'` forward scan @
:1028048-1028067 — **plus one DRWUI-only step**: when the destination capacity (param_7) is
> 0x1ff and non-null, the **original path substring is copied out as UTF-16 into the caller's
buffer** @ :1028051-1028059; then `FUN_140629120(basename, $R)` @ :1028060 and
`$R node+0x74 |= 4` @ :1028061.

**$I layout — what the corpus actually evidences**:

| offset/region | evidence in corpus | citation |
|---|---|---|
| +0x00 | version, read as u32; accepted values exactly {1, 2}; gate shared by v1 (Vista) and v2 (Win10) with **no v2-specific delta anywhere in the corpus** | `[SD] :43398`; `[DU] :1028008` |
| whole record | read of the first **min(size, 0x400)** bytes; parse buffer 0x418 | `[SD] :44779-44782`, `:43391`; `[DU] :1028004`, `:1028001` |
| path region | UTF-16LE, NUL-terminated (the backward scan counts non-NUL wchars and the ':\\'+'\\' search operates on the wide buffer); **located by scanning, never by a fixed offset** — a `X:\…\name` grammar is required | `[SD] :43399-43417`, `:43437-43440`; `[DU] :1028010-1028058` |
| +0x08 file size, +0x10 deletion FILETIME | **UNRESOLVED — corpus does not document**: no code on any path reads bytes 4–0x17 of an $I record; greps for 544/0x220/0x208 near the parsers return nothing | (absence verified this session) |
| 544-byte record size | **UNRESOLVED — corpus does not document** (only the 0x400 read cap and 0x418 buffer are evidenced) | — |

The general-knowledge layout in docs/ROADMAP.md (544-byte file, size@+0x08, FILETIME@+0x10,
path@+0x18) has **no corpus confirmation** for the three field offsets; the path is de-facto
found near +0x18 in well-formed records only because the ':'-scan finds the drive colon there.

## 6. Original-path restoration in the results tree (DRWUI)

After the $I parse (§5), `FUN_14062c350 @ [DU] :1029902-1030025` reconstructs the original
location from the copied-out path:
1. `WideCharToMultiByte` with codepage **0xfde9 = 65001 (UTF-8)** @ :1029943-1029948.
2. `strstr(path, ":")` → `strtok(colon+2, "\\")` @ :1029951-1029953 — splits the path after the
   drive `X:\` into per-component strings (:1029958-1029993 builds a std::vector<std::string>).
3. `FUN_14062cc50 @ [DU] :1030316-1030403` — resolves the component chain against the
   results-tree children: only directory nodes (props vtable+0x38 & 0x10 @ :1030356) whose
   name equals the component (char-exact compare @ :1030361-1030381), skipping virtual nodes,
   are followed; returns the deepest matching directory (or the start node if the vector is
   empty @ :1030340-1030342).
4. `FUN_14062ca30 @ [DU] :1030233-1030311` — walk the $R node's siblings with equal node+0x50
   and equal FS type (props vtable+0x18 @ :1030258-1030263), comparing the **run-lists
   element-by-element** (props vtable+0x78 objects @ :1030250/:1030266; LCN+length pairs @
   :1030270-1030271) — i.e. detects whether an existing node already occupies the $R's exact
   on-disk extents (a duplicate-content marker; the out byte from §4's `FUN_14062cde0`
   @ :1029998-1029999).
So the **original path is used to re-locate the $R entry inside the results tree** (display
side). The recovered name (§5) and this re-parent together implement the "info/restore" half of
the doc's `$I…/$R…` phrasing (fat-exfat-engine-internals.md:39).

## 7. The recycle result group and display surface

- **Group/type marker**: in the results-side type assignment function, a node whose name/path
  contains `"$recycle.bin"` (`StrStrIA`, case-insensitive substring) gets the type marker
  **0xfffffffffecb9bef = −20210705** @ `[DU] :421607-421609` — the same marker family as
  "File Path Lost" (−0xF) and "Unimportant" (−0x134B42B). −20210705 matches
  **ImageResource.xml id="20210705"** = the recycle-bin filetype icon
  (`filetype_ico_recyclebin_{24,72,160}.png` @ [IR] ImageResource.xml:294-297) — the marker is
  the negated icon/type id.
- **Display path**: recycle-family nodes get the virtual prefix `"$Recycle Bin\\"` @ `[DU]
  :731231` and the drive-level suffix `":\\$Recycle Bin"` @ :746241-746245 (a path-comparison
  function appends it when `FUN_140452f00` — the node+0x72 bit 3 recycle flag @ :727250-727254
  — is set); contrast "Files Lost Location" for the −0xF marker @ :731210.
- **Node flags**: DRWUI recycle-family bit = **node+0x72 bit 3** (setters @ :1029169, :1029180,
  :1030489; getter FUN_140452f00 @ :727250-727254); the engine-side $R twin additionally gets
  node+0x74 bit 2 after the $I rename (§5). Qt label: `tr("Recycle Bin")` @ :1210056,
  :1315054, :1666355; `[STR] qt_strings_english.txt:965`.
- **Left-tree roots**: ImageResource.xml `<Tree>` types **24/25** =
  `leftree_ico_root_recyclebin.png` + `path_ico_recycle_bin.png` @ [IR]:78-79, and **124/125** =
  `leftree_ico_root_recyclebin0.png` @ [IR]:154-155 — a dedicated recycle root in the results
  left tree; device-list icon type **33** = `drivetype_ico_recyclebin.png` @ [IR]:37
  (doc: UIUX/01-visual-inventory.md:83,91; UIUX/09-results-phase-deep-dive.md:37).
- **Empty-bin state**: `RecycleBinScanNoRltWnd` with objects RecycleBinScanNoRltTitle/Icon —
  style.css:16407-16425; text "Can't find the data in the Recycle Bin? Please scan the lost
  data partition directly" @ [STR] qt_strings_english.txt:244 and [DU] :1650516; signal
  `sigCloseRecycleBinNoRltWnd` @ [STR] strings_ascii.txt:18228; doc: UIUX/08-scan-phase-deep-
  dive.md:56 ("Empty-recycle-bin special case"), architecture/07-user-flow-uiux.md:32.

## 8. The dedicated scan flow (recycle bin as a scan target)

- **Home-page target**: the "Specify a location" section has a Recycle Bin tile (35-redesign-
  reference-atlas.md:158); the scan-target classifier writes the location label `L"Recycle Bin"`
  @ `[DU] :364269` (alongside L"Desktop" @ :364256, L"Lostpartition" @ :364240, L"CloudLocal"
  @ :364261/364273); the home scan-tree log "buildScanTree scan folder=%1, desktop=%2,
  recyclebin=%3 device is null=%4" @ [STR] strings_ascii.txt:12759.
- **Scan-device push**: `CDoScanPartition::PushRecycleBinScanDevices` @ `[DU] :568678-568727`
  (FUN_14034f4f0): when the strategy's recycle flag (`param_1+0x250` @ :568694, guarded by
  FUN_14034f3c0 @ :568644-568673 — drive letter A-Z, FS sanity) is set, it enumerates logical
  drives of types {1, 2, 3, 7} @ :568706-568707 and pushes **every drive letter A..Z** as a
  scan device @ :568708-568715 — the Recycle Bin target scans the $Recycle.Bin of all local
  volumes. Log line @ :568721-568722 ("run to CDoScanPartition::PushRecycleBinScanDevices",
  source line 0x244=580). Telemetry "Scan Recyclebin:%d" @ [DU] :314003 / [STR]:24130.
- **Controller**: `CRecycleBinRecoveryController` ctor @ `[DU] :910590-910620` (IRecoveryController
  base @ :910595, own vftable @ :910598; a 0x820-byte member array @ :910618); routing table:
  architecture/04-recovery-workflow.md:48. Controller-internal behavior beyond construction is
  not decoded (vtable map exists: drwwui_vtable_map.json:36719).
- **Session persistence**: .rsf scan sessions store deviceType u32 @ +0x68 with the resolver
  `2→"Desktop", 3→"Recycle Bin"` (rsf-format--scan-session.md:169-170, citing FUN_14039ff20) —
  the recycle-bin scan type survives save/load.
- **CLI**: `-recycle` command-line pass-through "enables shell-integrated Recycle-Bin-specific
  launch" of DRW.exe (DRW-exe--launcher.md:88).
- **FAT/exFAT engines**: FAT has its own $I/$R name-splitting pair — the `$I` splitter @ [FD]
  :1714-1871 (finds the extension dot backward @ :1781-1792, searches `'_'` in the prefix @
  :1825-1829, with an 8-char/0x3ff size special-case @ :1827-1829) and the `$R` splitter @
  [FD] :1878-1975 with the `$RmMetadata$Reparse$Repair` exclusion @ :1932 and the `#R`/`$R`
  prefix test @ :1939-1946. The full FAT-side twin grammar (the `_` split) is only partially
  decoded — UNRESOLVED.

## 9. Engine-side special-casing vs the walk filters (the D19 bridge, re-verified)

- The walk-side listing filter is **unconditional** — re-verified @ `[SD] :21186-21188`:
  `(props+0x23 & 4) || name == NULL || name[0] == '$'` → release-and-skip. No recycle exemption
  is visible on the walk path itself (D19's gap stands: how `$`-prefixed $I/$R/$Recycle.Bin
  entries survive this filter to reach the §4 surface is not documented; the plausible bridge —
  recycle content arriving via the live-tree path rather than the deleted-batch loop — is
  hypothesis only, not code).
- The recycle-family exemption gates that DO exist in the engine are all **post-walk**, in the
  merge/dedup layers: `[SD] :28213-28250` (same-name props replacement skipped for
  recycle-family), `[SD] :48221-48309` + `:48498-48517` (duplicate-name/record dedup routing).
  The partitioner and finalize pass (§4) then re-assemble the twin pairs and mark/renames the
  $R nodes.
- Conclusion for the port (consistent with PARITY-DELTAS D19): the ENGINE implements the
  recycle surface (recognition, twin pairing, $I parse, $R rename, node marks) — it is not
  merely UI-side filtering; the DRWUI adds a parallel surface (tree re-parent, display path,
  group marker, scan flow).

## 10. Restore semantics — original path vs recover destination

- Corpus-evidenced: the $I record's original path drives **(a)** the $R node's display name
  (basename via props SetName — §5) and **(b)** the $R entry's position in the results tree
  (path-component resolve — §6). No code path writes recovered content back to the original
  on-disk path: the recovery-destination flow (user-chosen destination picker; see REF-NTFS
  §10 / architecture/04-recovery-workflow.md §5) applies to recycle recoveries like all
  others — recycle-specific write-to-original-path behavior is **UNRESOLVED — corpus does not
  document** (nearest evidence: the doc's "info/restore pairing" phrasing is the tree-level
  restoration of §6).

## Port-relevant constants table

| constant | meaning | citation |
|---|---|---|
| "Recycler" / "Recycled" / "$Recycle.Bin" / "$RECYCLE.BI0" | recycle-folder literals, case-insensitive name equality | ([SD] FUN_18002e5b0 @ :37388-37408; [DU] FUN_140392270 @ :610580-610600; [FD] :1668-1677) |
| props vtable+0x38 & 0x10 | directory gate before the folder test | ([SD] :37378-37381; [DU] :610570-610573) |
| strlen ≥ 4; name[0] ∈ {'S','s'}; name[1] == '-' | SID subfolder test | ([SD] FUN_180044490 @ :53987; [DU] :1030547 arith form) |
| '#' or '$' + 'R'; ∉ {$RmMetadata, $Reparse, $Repair} | $R-twin-name test | ([SD] FUN_18002e6f0 @ :37434-37439; [FD] :1939-1946) |
| 2nd-char swap 'I'↔'R' + `_stricmp` | twin match: `$I<rest>` ↔ `$R<rest>`, case-insensitive from byte 2 | ([SD] FUN_1800362f0 @ :43247-43292) |
| props+0x19 (u16) < 0x105 | twin candidate name-length gate (260-byte buf) | ([SD] :43266-43271; name-len getter FUN_180031a40 @ :39684-39700) |
| (c − 0x23) < 2, i.e. '#' or '$' | pending-twin add gate | ([SD] :43307; [DU] :1029126-1029127) |
| memcmp(name+2, other+2, min(len)−2) | DRWUI twin match (min-length prefix) | ([DU] :1029136-1029142) |
| version u32 @ +0 ∈ {1, 2} | $I version gate (v1 and v2 share one parser) | ([SD] :43398; [DU] :1028008) |
| min(size, 0x400) read; 0x418 buffer | $I content read | ([SD] :44779-44782, :43391; [DU] :1028004, :1028001) |
| L'\\' (0x5C) backward from wchar 511; L':' (0x3A)+L'\\' forward | original-path extraction; drive-absolute validation | ([SD] :43399-43417, :43437-43440; [DU] :1028010-1028067) |
| props vtable+8 | SetName($R, original basename) | ([SD] :43458-43463; [DU] FUN_140629120 @ :1027926) |
| node+0x74 |= 4 (engine/DRWUI $R mark); node+0x72 |= 8 (DRWUI recycle-family bit) | restored/recycle flags | ([SD] :43476; [DU] :1028061, :1029169/:1029180/:1030489, getter @ :727250-727254) |
| props+0x1b u64 (size); props+0x48 runlist; props vtable+0x18/+0x78 (DRWUI getters) | $I node data source for the read | ([SD] :43369, :43376-43380; [DU] :1027991, :1027994) |
| 0xfde9 (65001/UTF-8); strtok "\\"; strstr ":" | DRWUI original-path split | ([DU] FUN_14062c350 @ :1029943-1029953) |
| −20210705 (marker) / 20210705 (icon id) | recycle group type marker = negated ImageResource id | ([DU] :421609; [IR] ImageResource.xml:294-297) |
| "$Recycle Bin\\" / ":\\$Recycle Bin" | virtual display-path prefix/suffix | ([DU] :731231, :746241-746245) |
| ImageResource Tree types 24/25, 124/125; DriveType 33 | recycle left-tree root + device icons | ([IR] ImageResource.xml:78-79, :154-155, :37) |
| $R node+0x6c (u16) = 1 (finalize); node+0x48 = bin index | engine/DRWUI bookkeeping | ([SD] :46462; [DU] :1029170/:1029181, :1030492) |
| FS-type mask 0x488 (bits 3, 7, 11) | FS gate for the DRWUI twin pair action (3=NTFS, 7=exFAT) | ([DU] :1030466; FS codes: architecture/04-recovery-workflow.md:56-58) |
| drive types {1,2,3,7}; letters A-Z | PushRecycleBinScanDevices scope | ([DU] :568706-568715) |
| deviceType 3 = "Recycle Bin" in .rsf | persisted scan type | (rsf-format--scan-session.md:169-170) |
| 0x30 task; vtable+0x28(ctrl) × unit; ((vcn+LCN)×unit+base) | read-task plumbing (same shape as REF-NTFS §9/§10) | ([SD] :43354-43366, :44799-44803; [DU] :1027977-1027989) |

## Confidence & gaps

Confidence: every claim marked with a citation was read line-level in a decompile or artifact
this session; the two $I parsers ([SD] FUN_1800365f0 / [DU] FUN_140629260) were decoded
function-by-function and agree constant-for-constant. UNRESOLVED items:

1. **$I header fields +0x04..0x17** (original file size @ +0x08, deletion FILETIME @ +0x10)
   and the **544-byte record size** — no corpus code reads them (§5 table). The port must
   treat the ROADMAP layout of these fields as unverified or re-derive from external
   standards knowledge.
2. **$I2 / version-2 layout deltas** — none: one shared gate {1,2}, one parser (§5).
3. **The '#' alternative prefix** (engine + DRWUI, alongside '$') — semantics undocumented.
4. **The walk-filter bridge** (D19): unconditional filter at [SD] :21186-21188 vs the
   recycle surface — still a corpus gap; the post-walk dedup exemptions (§9) are the nearest
   documented gates. Live-tree arrival hypothesis unverified.
5. **node+0x48 / node+0x50 field identities** in FUN_180044490's flag branch — observed
   (parent/self key shapes per FUN_1800312b0) but not conclusively identified.
6. **CRecycleBinRecoveryController runtime behavior** — ctor + routing only; the vtable's
   4xxx methods are mapped (drwwui_vtable_map.json:36719) but undecoded.
7. **FAT-side twin grammar** (the '_' split at [FD] :1825-1829) — partially decoded.
8. **Write-to-original-path restore** — not documented anywhere; tree-level re-parent (§6)
   is the deepest evidenced "restore".
9. **`$RECYCLE.BI0`** (with a zero) — byte-exact literal; purpose undocumented.
10. **The exact string resource / label for the recycle result-group node** — the "Recycle Bin"
    tr string and icon id are evidenced, but the marker −20210705's full consumption chain
    (marker → icon/group resolution) is doc-level (ImageResource.xml) rather than code-decoded.
11. **DRWUI-side `local_858`/`local_850` IO plumbing** in FUN_14062cde0/FUN_140629260 —
    Ghidra register juggling hides two args; the 0x800 buffer/0x400-capacity reading is
    inferred from the call-site register state and the constants, flagged inline (§5).
