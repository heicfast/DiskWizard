# REF-NTFS-MISC — NTFS/RAW misc reference surfaces (A–E)

> Clean-room extraction agent, 2026-12-02. Corpus: `/home/z/my-project/repos/DiskWizard_research` (read-only).
> Citations: `[SD]` = `re-workspace/reversed/ghidra-searchdll/NTFSSearchDLL_decompiled.c`;
> `[RD]` = `re-workspace/reversed/ghidra-searchdll/RAWSearchDLL_decompiled.c`;
> `[DU]` = `re-workspace/reversed/ghidra-drwui/DRWUI_decompiled.c`; `[CFG]` = `og-codebase/config/RawConfig.ini`;
> `[ART/<name>]` = `re-workspace/artifacts/…`. Quotes are ≤15-word evidence snippets (identifiers/strings/constants only).
> Cross-referenced sheets (not restated): REF-NTFS.md, REF-SIGNATURES.md (which pins `raw_signs.json` itself).

---

## A. BAAD / 'FILE0' corrupted-record discrimination — `FUN_18002a780` [SD]

Function: `void FUN_18002a780(int *param_1, undefined8 *param_2, ulonglong *param_3)` at [SD] :34079.
Inputs (from the caller at [SD] :33799): `param_1` = controller/object, `param_2` = a 2-MFT-record-sized buffer
(the caller reads MFT-sized pages and hands each candidate record here), `param_3` = record size in bytes.

Classification tests, in order:

1. **Size gate** — record < 0x60 bytes is discarded outright (`(uVar13 < 0x60) goto …return` [SD] :34123).
2. **'FILE0' family test** — applied when the record's attribute-offset word `*(short*)(rec+6)` (MFT header
   usa-ofs-like field) equals 2 or 0x16. Two candidate magic sites are probed at fixed offsets:
   - site 1: bytes at `rec + 0x58` (i.e. `param_2 + 0xb` qwords): first dword must be `0x454c4946` ("FILE") AND
     byte at `rec + 0x5c` must be `'0'` (`*(char*)((longlong)param_2 + 0x5c) != '0'` [SD] :34154);
   - site 2 (only if site 1 fails): bytes at `rec + 0x60` (`param_2 + 0xc` qwords) with the same
     `"FILE" + '0'` test (`(int)*_Src == 0x454c4946 && … == '0'` [SD] :34161).
   The probed size is `size - 0x58` for site 1, re-cut to `size - 0x60` for site 2 (:34151, :34155), i.e. the
   function looks **0x58/0x60 bytes past the record start** — the "second 'FILE' magic site with a '0' suffix
   check at rec+0x5C" documented at [ART/SearchDLL/ntfs-engine-algorithms-v2--deleted-viability.md:122].
   So the accepted magic is the 5-byte string `"FILE0"` (0x454C4946 + '0') at either of two alignments.
3. **Acceptance window** — the recovered span must be ≥ 0x71 (0x70 < uVar11) and < 0x400 bytes
   (`(0x70 < uVar11) && … (uVar11 < 0x400)` [SD] :34160). Outside → not a valid 'FILE0' fragment.
4. **Payload check** — the span is copied into a 0x400 stack buffer and fixed up
   (`memcpy(local_448,_Src,(size_t)_Size)` :34164; fixup/validate `FUN_180041970` :34166 — per
   REF-NTFS.md corrections this is the **base-record test**, not an in-use test). Only if `FUN_180041970`
   returns 0 and a fixup context exists (`param_1 + 0x12`) does it run the full record parser
   (`FUN_1800431d0(local_498,local_448,0x400,…)` :34170) and `FUN_180043030`; a successful parse sets
   `cVar15 = (puVar5 != 0)` (:34185) — the "torn" flag candidate.
5. **What the walk does with each class**:
   - `'FILE'` + passes `FUN_180041bb0` fixup at the batch loader ([SD] :21152: `(*piVar1 == 0x454c4946)` +
     `FUN_180041bb0(piVar1,uVar16)`) → normal MFT record processing (REF-NTFS.md §1, not restated).
   - `'FILE0'` at rec+0x58/0x60 (the **corrupt/torn-record family**): the recovered bytes are kept as a
     reconstructed record — the tail (from `uStack_4c8` + the "record" attribute payload at `rec+0x30+off`,
     via `FUN_18002a340` :34218-34225) is parsed, and if `cVar15` (payload recovered) and a computed
     `CONCAT44(uStack_4cc,uStack_4d0)` value is non-zero, the span is **copied, heap-allocated
     (`FUN_18002be40`, `memcpy`) and appended to a list at `param_1 + 0x34..0x38`** ([SD] :34227-34246) —
     these salvaged fragments are the "corrupted-record family" entries.
   - **BAAD** (0x44414142): NO literal BAAD constant appears anywhere in the corpus decompilations
     (`grep 44414142` across `re-workspace/reversed/` = 0 hits). The only BAAD claims are artifact prose:
     "[ART/SearchDLL/ntfs-engine-internals.md:43]" ("BAAD-family records skipped") and
     "[ART/SearchDLL/ntfs-engine-algorithms-v2--deleted-viability.md:122]" (labels FUN_18002a780 the
     "BAAD/'FILE0' variant discrimination"). The code-side BAAD test is **UNRESOLVED** — no decompiled
     BAAD magic check exists to cite; "skipped" is consistent with the function simply never matching
     `"FILE"…'0'` for such records (falls through to `LAB_18002ab78` = plain return, :34247-34248), but the
     specific BAAD byte test is not in the decompilation.

---

## B. The hex-datarun serializer and the engine↔UI interface

**Serializer (engine side): `FUN_180003440` [SD] :2338.** A virtual-callback writer: the IFileProperties-
shaped object `param_1` is written field-by-field through `(**(code **)(*param_2 + 0x78))(param_2, field, width)`
— vtable slot +0x78 = the record-4 "write field" primitive ([SD] :2342-2366). Field map (offset/width in
`param_1`, in write order):
`+0x19 u16` (:2342), `+0x11 str (u16 length + chars)` (:2344-2346), `+0x1b u64` (:2347), `+0x23 u16`
(:2348), `+0x25 u64` (:2349), `+0x2d u64` (:2350), `+0x35 u64` (:2351), `+0x3d u8` (:2352), `+0x40 u64`
(:2353), `+0x64 u32` (`param_1 + 100` :2354), `+0x60 u32` (:2355) — matching the map documented at
[ART/SearchDLL/ntfs-engine--deep-dive.md:124-128] `{flags, name, size, times, attributes, runlist-in-hex}`.

**Runlist text grammar** — the runlist at `param_1 + 0x48` is a **NUL-terminated hex-text string** (the
"shared engine↔UI hex datarun interface", [ART/SearchDLL/ntfs-engine--deep-dive.md:141]). Serialization:
- absent runlist (`*(longlong*)(param_1 + 0x48) == 0`) → `u32 0` marker field (writes `local_res8` low dword
  `<< 0x20` = 0, width 4) ([SD] :2360-2362);
- present → writes `u32 1` (the `local_res10 = 1` "hasRun" marker, :2365), then the **text length is
  computed by the runlist nibble walk** (:2367-2379):
  `iVar5 += (byte >> 4) + 1 + (byte & 0xf)` per header byte, terminating at `pcVar2[lVar4] == '\0'`, then
  `+1` for the NUL — the classic NTFS datarun header (high nibble = offset-field width, low nibble =
  length-field width; [ART/SearchDLL/ntfs-engine--deep-dive.md:131-135] quotes the identical walk at lines
  2378-2384); the length (with NUL) is written as `u32`, then the raw hex string bytes
  (`*(undefined8 *)(lVar1 + 8)`, width `local_res8 & 0xffffffff`), then a trailing `u16` (`lVar1`, width 2)
  ([SD] :2380-2382). So the wire form per node is `hasRun:u32` + `len:u32` + `<hex-text>` + `u16 flags`,
  exactly the `DataRunList [u32 len][NTFS datarun bytes][u16 flags]` documented at
  [ART/SaveScan/ifileproperties-part1--ntfs-fat-exfat.md:87] (record-4 grammar, same field map).
- runlist-map at `param_1 + 0x50` follows: `u64 count` (`plVar3[1]`) then count × (`u64,u64`) extent pairs
  ([SD] :2385-2394) — matching [ART/SaveScan/ifileproperties-part1--ntfs-fat-exfat.md:88].

**IMPORTANT LIMITATION — the exact hex grammar (per-run separators, sign handling for sparse/negative LCN,
terminator character) is UNRESOLVED as text detail**: the decompiled code copies the string bytes verbatim
and only counts them; the runlist string is *constructed elsewhere* (the runlist objects write hex via their
own paths — no `%X`/`%I64X` format strings exist anywhere in [SD]: `grep -c "%X|%I64X" = 0`). What IS pinned:
the nibble-encode walk (high nibble = length-field width is `(byte & 0xf)`, offset-field width is
`(byte >> 4)`, advance `+ nibbles + 1`), the NUL terminator (`pcVar2[lVar4] != '\0'` loop, :2375-2378), and
that it is raw-bytes-in-text form shared with DRWUI (below). Sign/separator conventions are UNRESOLVED.

**DRWUI re-materialization: `FUN_1405f5150` [DU] :992809.** Reads the node's runlist pointer
(`*(ushort **)(param_1 + 0x73)` :992827) and its hex-text buffer (`pcVar2 = *(char **)(puVar3 + 4)` :992832),
first computing the same **nibble-walk length** over the text (`(*(byte…) & 0xf) + (*(byte…) >> 4) + 1` per
header byte, `while (cVar4 != '\0')` :992841-992847, `iVar10 = (int)puVar6 + 1` :992848) — byte-identical
math to the serializer's walk at [SD] :2372-2378, proving the shared interface. Then:
- `*puVar3 == 0` (flag word 0) → constructs `CNoneResidentNTFSDataRunList` (alloc 0x48, vftable assigned
  :992851-992855) and parses the text into it (`FUN_14051ead0(puVar5, text, len)` :992858);
- else → a `CRefsResidentDataRunList` path: `FUN_140c4da70(text, len, …)` (:992862), builds
  `CRefsResidentDataRunList` (alloc 0x50, :992868-992874), stores the leading `{u64,u64}` pair
  (:992876-992886) and `*(uint *)(puVar5 + 9) = *puVar3` flag (:992889). Per
  [ART/SearchDLL/refs-engine--deep-dive.md:15] this is "the only per-FS runlist class DRWUI
  re-materializes". The resident/non-resident decision by leading flag word 0 is documented at
  [ART/SaveScan/ifileproperties-part1--ntfs-fat-exfat.md:108-109].

---

## C. RawConfig.ini gates

**The shipped file** [CFG] `og-codebase/config/RawConfig.ini` — single `[Filter]` section, exactly 34
`EXT=0|1` keys, no other keys, no comments (34 lines, 34 `=`, machine-counted):

```
HEIC=1 VCF=1 WEBM=1 WEBP=1 M1V=1 M2T=1 M2TS=1 JP2=1 STL=0 M4P=1 XMIND=1 RVT=1
MOBI=1 MMAP=1 POS=1 EDDX=1 WFP=1 VPJ=0 OSP=1 HFP=1 DRP=1 HIK=1 ODP=1 ODT=1
ODS=1 7Z=1 INSP=1 INSV=1 GPX=1 CRM=1 AEP=1 FFF=1 DPX=1 MUSX=1
```
(as-shipped order; 32 enabled, 2 disabled: `STL=0`, `VPJ=0`).

**Loader** — [RD] `FUN_1800114f0` call chain around :13121-13216:
- **Path construction** (:13127-13131): the DLL's own module path via
  `GetModuleFileNameA((HMODULE)0x0, local_1848, 0x3ff)` (:13129), `_splitpath_s(local_1848, &local_1978, 0x20,
  local_1958, 0x104, 0,0, 0,0)` (:13130) extracts the **drive** (into `local_1978`, max 0x20 chars), then
  `FID_conflict_sprintf_s(&DAT_180096ad0, 0x3ff, L"猥猥", &local_1978)` (:13131) composes a cached
  drive-qualified prefix into the global `DAT_180096ad0` (first call only, guarded by
  `DAT_180096ac0 == 0` :13122). The final path is built by `FUN_1800114f0(local_1448, &DAT_180066f88,
  &DAT_180096ad0, "config/RawConfig.ini")` (:13133) — a path-join of drive prefix + the literal
  `"config/RawConfig.ini"` (same relative-literal pattern as `"config/config.ini"` at [SD] :3001/:9819).
  `&DAT_180066f88` (first arg object) is the [Filter] section name constant (paired with the
  `GetPrivateProfileSectionA("Filter", …)` call at :13137).
- **Ini read API**: `GetPrivateProfileSectionA("Filter", local_1038, 0x1000, lpFileName)` (:13137) — the whole
  `[Filter]` section, as a `key\0value\0…\0\0` buffer, then keys are split at `'='` by
  `FUN_18000f820(…, 0, "=", 1)` (:13171). The section buffer is walked entry-by-entry
  (`_Src = _Src + lVar9 + 2` :13214, until `*_Src != '\0'` fails at :13216 — the double-NUL section
  terminator).
- **Default when a key is absent / not '1'**: the test is `if ((local_19f8 == 1) && (*(char *)pppcVar6 ==
  '1'))` (:13180) — a value is "enabled" **only if the value string is exactly one char `'1'`**; anything
  else (absent key, `'0'`, `"12"`, empty) → disabled. There is no other default source: keys absent from the
  file are simply never inserted, so the effective default for unknown extensions is **off** (the extension
  is not in the preference map).
- **What a toggle does** (:13186-13203): each `EXT=1` key is inserted into the **per-extension user
  preference map** at `param_1 + 8` (the `FUN_180001350()+0x60/+0x90` global — same singleton as
  `GetRawUserInfoMap()` returns +0x90 of, [RD] :72213-72218): the extension string is interned
  (`FUN_180007060`) and inserted via `FUN_180011970(plVar1, …)` (:13190) + `FUN_180011a10(…)` (:13192)
  with a marker `local_1a34 = 4`; a disabled (`EXT=0`) key is inserted the same way (:13196-13201) with marker
  `local_1a34 = 8`. So both states are recorded — the gate is a **map membership/flag the carving pass
  consults**, not an analyser unregister: the analyser registry (`FUN_180006a80`, [ART/SearchDLL/
  rawsearchdll--analyser-registry-census.md] §1-2) is built by the static initializer independently of this
  file. Per [ART/SearchDLL/rawsearch-carving--deep-dive.md:25] this map "ties to config/RawConfig.ini" and is
  the "per-extension user preference table". Whether a disabled entry causes candidate-drop vs analyser-skip
  inside the carve loop is not visible in this function — the consumers are the `FUN_18000ed00` insert sites
  (§D) — **UNRESOLVED** at the exact branch level.

---

## D. Carve-statistics map — `FUN_18000ed00` [RD] :11376-11525

- **Map identity**: the map lives at `FUN_180001350() + 0x60` (the caller passes
  `(longlong)(puVar1 + 0x60)` :11594, :14376, :17878 and 34 more sites — 37 call sites total, one per
  analyser-callback path). It is a `std::map<std::string, counter>` (FUN_18000f680/FUN_180001550 =
  find/lower-bound; the comparator is a char-by-char string compare loop :11436-11450).
- **Cleared at searcher init**: [RD] `FUN_18000beb0` :9044-9051 — `FUN_180001350()` globals reset
  (`*(u64*)(puVar3 + 0x60) = 1`, `*(u64*)(puVar3 + 0x70) = 200000000`, `*(u64*)(puVar3 + 0x68) = 0`
  :9048-9050) then **`FUN_180001500((longlong *)(puVar3 + 0x90))`** (:9051) — the map ctor/clear for the
  +0x90 user-info map (the same object `GetRawUserInfoMap()` returns, :72218). So both the counters and the
  preference map reset per searcher construction.
- **What is counted — the key is the EXTENSION string** (`param_2` is a `ushort *`-typed std::string). At
  every call site the caller builds the key from the candidate's own extension before calling: e.g.
  [RD] :11569-11594 (the RIFF-family callback): on magic `0x58464952` ("RIFX") it *forces the key to the
  literal* `&DAT_180067008` (a 6-char string, i.e. a canonical alias like `"webm"`/`"riff"`) —
  `memmove(_Dst, &DAT_180067008, 6)` (:11590) — then `FUN_18000ed00((longlong)(puVar1 + 0x60), local_40)`
  (:11594). I.e. **each analyser, when it validates a candidate, increments the counter for the extension
  (or the analyser's canonical alias) it carves** — per-analyser call sites (37) mean every carve hit is
  tallied under its format key.
- **Increment logic** (:11462-11477): find-or-insert (`FUN_18000f680` … `FUN_18000fad0` = map insert at
  :11476); if the key exists, `plVar10[8] = plVar10[8] + 1` (:11466) — **node+0x40 is the u64 hit-count
  slot**; a freshly-inserted node gets `*(u8 *)(lVar14 + 0x20) = 1` (:11526 — a seen/init flag on the node
  value at +0x20). So the value is `{u64 count @ +0x40, u8 flag @ +0x20}`.
- **Read path post-scan**: the host reads the map through the DLL export `GetRawUserInfoMap()`
  ([RD] :72213-72218: `puVar1 = FUN_180001350(); return puVar1 + 0x90;`) — the +0x90 offset object is the
  same family (the counters map sits at +0x60 of the same singleton; +0x90 is the preference/statistics
  surface the UI polls). Documented at [ART/SearchDLL/rawsearchdll--analyser-registry-census.md:25]:
  "`GetRawUserInfoMap()` exposes the user-extension→analyser bindings" and
  [ART/SearchDLL/rawsearch-carving--deep-dive.md:25]: "returns `FUN_180001350()+0x90` — the per-extension
  user preference table". The exact DRWUI-side polling call is **UNRESOLVED** (not located in [DU] this
  session).

---

## E. Recycle-bin $I/$R twin metadata

What the corpus documents — the pairing model only, no binary $I layout:

- [ART/SearchDLL/fat-exfat-engine-internals.md:39] — "`IRecycleBinNode2UI` surfaces recycle-bin items …
  including the `$I…/$R…` info/restore pairing by index across bin subfolders." (i.e. twins are matched by
  index; the engines pair `$I` metadata with the `$R` payload file of the same index inside each
  `$RECYCLE.BIN\<SID>\` subfolder.)
- [ART/SearchDLL/fat-exfat-engine-internals.md:37] — `$RECYCLE.BIN / Recycled / Recycler` recognition is
  byte-exact `_stricmp` sites (also :71, :101: "$RECYCLE.BIN comparisons verified in code").
- [ART/DRWUI-exe--main-ui-architecture.md:101] — `CRecycleBinRecoveryController` is one of the five
  `IRecoveryController` strategies (the dedicated recycle-bin recovery flow). [DU] confirms the class:
  `CRecycleBinRecoveryController::vftable` at [DU] :903297, :910598, :910694; also
  `RecycleBinScanNoRltWnd` UI at [DU] :1650251-1650390, `PushRecycleBinScanDevices` trace string at
  [DU] :568722, `Recycle::RecycleBin::RTTI_Type_Descriptor` at [DU] :152522.
- No `$I`-record parsing code was found in [DU] (grep `\$I` / `IRecycleBinNode2UI` in [DU]: the class name
  does not appear in the DRWUI decompilation — only the artifact prose cites it) and no $I offsets are
  documented in any artifact grepped (`fat-exfat-engine-internals.md`, `DRWUI-exe--main-ui-architecture.md`).

**UNRESOLVED**: the Vista+ $I binary layout (version u32 @ 0x00, file size u64 @ 0x08, deletion time
FILETIME u64 @ 0x10, original path length u32 @ 0x18, original path UTF-16 @ 0x1C) is **not documented
anywhere in this corpus** — neither in the decompilations read this session nor in the artifacts. A Rust port
must treat the $I header layout as externally-specified (standard Windows format) or re-extract it from the
engines' recycle-bin pass in a follow-up session; the corpus pins only the pairing-by-index model and the
controller class names above.

---

## Verification log

- [CFG] read directly (cat), 34 `=` keys machine-counted, 34 lines, single `[Filter]` section.
- All [SD]/[RD]/[DU] line cites re-read this session (sed at the quoted lines).
- `BAAD` (0x44414142) grep across all of `re-workspace/reversed/`: 0 hits → §A BAAD test UNRESOLVED.
- `%X`/`%I64X` grep in [SD]: 0 hits → hex-text construction site not found → §B sign/separator grammar
  UNRESOLVED beyond the nibble-walk and framing.
- `FUN_18000ed00` call sites counted: 37 in [RD]; all pass `(longlong)(x + 0x60)`.
