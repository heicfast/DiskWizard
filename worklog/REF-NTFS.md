# REF-NTFS — NTFS line of the EaseUS DRW reference (engine internals, re-verified)

> Extraction agent C2 (re-verification session over agent C's verified report).
> Corpus: `/home/z/my-project/repos/DiskWizard_research` (read-only). Every claim below was
> re-verified against the decompilations this session unless marked doc-only or UNRESOLVED.
> Decompile abbreviations (paths under the corpus root):
> - `[SD]` = `re-workspace/reversed/ghidra-searchdll/NTFSSearchDLL_decompiled.c` (62,394 ln)
> - `[NL]` = `re-workspace/reversed/ghidra-mo/NTFSLib_decompiled.c` (25,791 ln)
> - `[NU]` = `re-workspace/reversed/ghidra-mo/NTFSUtil_decompiled.c` (132,414 ln)
> - `[DU]` = `re-workspace/reversed/ghidra-drwui/DRWUI_decompiled.c`
> Citations: `([SD] FUN_xxxx @ :line)`; the Ghidra address is `0x` + the FUN suffix
> (e.g. FUN_180041bb0 = 0x180041bb0). Doc claims cite `corpus-path §section`.
> Corrections applied from `re-workspace/artifacts/CORRECTIONS.md`: #1 (no 0xFFF resident
> $DATA cap), #2 (FUN_180041970 = base-record test, not in-use), #7 (viability gate is
> strict `0x3ff < size`). All three re-confirmed in code this session.
> Cross-references (do not restate): REF-PARAMETERS.md (buffers/thresholds table),
> REF-GRADING.md (3-band recovery-chance model + viability asymmetry), REF-SCAN.md
> (quick→deep transition), REF-SIGNATURES.md, REF-LOADERS.md, REF-PRODUCT-STATE.md,
> REF-NTFS-DEEP.md (external ntfs-recover/mft-rescue reference repos).
> Corpus re-verified 2026-12-02 against heicfast/DiskWizard_research @ 0a2f26a (re-upload of easeus-drw-research, same content); 9/10 corpus citations resolve (1 unresolved: re-workspace/artifacts/CORRECTIONS.md, absent from the re-upload); checksums verified.

## 1. MFT bootstrap and walk

- **Boot math** (callers of the bootstrap at `[SD] :1001–1069` and `:31606/:31628`):
  `$MFT` sector offset = MFT_LCN × sectors-per-cluster (`param_4[0] = FUN_18003f990 × FUN_18003f940`
  @ :1008-1009); `$MFTMirr` likewise (`param_4[1]` @ :1013-1014); record-size unit byte stored at
  MFT-info+0x1C (`FUN_18003f9b0` @ :1010-1011). Sectors-per-record = record-unit / sector-size
  (`uVar2 = uVar7/uVar9` @ :1040, `:1059`), gated: must be even, < 0x11, 0 → 1
  (@ :1042-1045); default sectors-per-cluster 8 if 0 (@ :1025-1029).
- **Bootstrap** `[SD] FUN_18001a3c0 @ :20718–20762`: 64 KiB stack buffer
  (`aiStack_10038[16388]`, memset 0x10000 @ :20735), one device read via vtable slot +8
  (@ :20736); validate+fixup `FUN_180041bb0(buf, sector_size × sectors_per_record)` @ :20739;
  record-0 sanity = name test `FUN_1800411d0(buf)` @ :20740 → `FUN_180040e40(buf, L"$MFT")`
  (FUN_1800411d0 @ :52109-52114; FUN_180040e40 @ :51945-51955 wraps FUN_180040d70 @ :51895-51940:
  `$STANDARD_INFORMATION` flags must have bits 4 AND 2 set AND `$FILE_NAME` name equal —
  `[SD] :51914-51925`, name comparator `FUN_180043580` @ :53428-53449).
- **$ATTRIBUTE_LIST probe** @ :20741: `FUN_180041850(buf, 0x20, 0)` — present → log
  `"MFT file record has 0x20 attribute, MFT start sector is %I64d"` @ :20755 → fragmented-MFT
  handler `FUN_18001a540` @ :20756 (see §9). Absent → `FUN_180041cf0`/`FUN_180041c50`/
  `FUN_180007550` parse the $MFT runlist from record 0 directly (@ :20743-20752).
- **Fragmented $MFT** `FUN_18001a540 @ :20769–20870` (details §9): follows the attr-list record
  chain in 0x1000-byte buffers with per-record fixup re-validation (`FUN_180041bb0(local_1048,
  0x1000)` @ :20840), installing each extension record into the MFT extent map
  (`FUN_180044ab0` @ :20798, :20850; install size = min(recsize×sectorclass, 0x1000) @ :20843-20849).
- **$MFTMirr**: `[NL]` `CNtfsMFT::InitMFT` mirror branch @ :17300–17420 — on the mirror path
  (`param_2 != 0`) it re-inits, reads MFT record 1 via `ReadFileRecord(this,1,…)` (@ :17345 region),
  walks attributes for type 0x80 ($DATA) with zero name length (@ +9 == 0); **resident $DATA →
  hard error `"$MFTMirror::$DATA is resident!"`**; non-resident → `GetDataRunList` into this+0x60.
  The literal `"i:\\_drw_main\\partitionrecovery\\legacy_mod\\mod.ntfslib\\ntfsmft.cpp", 0xda`
  is byte-exact in the first branch's failure log (`[NL] :17316-17319`) — confirmed agent C's
  `ntfsmft.cpp :0xDA` claim. Mirror end-offset math at `[NL] :17406-17412`
  (`(last run LCN+len) × unit`). Boot math stores the mirror LCN (`[SD] :1013-1014`), and the
  verify path reads 2 sectors from the mirror case (`FUN_180004c00` param_5==3, local_d0=0x2,
  `[SD] :3595-3598`).
- **Record-number→offset math**: the 4 KiB-page loader `[SD] :5648–5680` advances through the
  MFT's own runs (device reads of 0x1000 @ :5658/:5678, re-validate every 0x400 slot via
  `FUN_180041bb0(buf+slot, 0x400)` @ :5663-5666, MFT LCN advanced by
  `(slots/records_per_unit)/sectorclass` @ :5672-5675); `FUN_180042980` (@ :53019-53039, §9)
  resolves a VCN to a byte offset through the extent map (`FUN_180040570`). All device offsets
  are 64-bit; **>2^32 handling**: none special — chunk sizes and loop bounds use 32-bit signed
  int casts (`(int)uVar9` @ :21144-21146, `(int)lVar22-(int)lVar21` @ :17937), so each chunk is
  inherently < 2^31 and large MFTs are covered by iterating runs/chunks (64-bit offsets).
- **Chunked MFT reads**: `FUN_180016750 @ :17843–17969` — buffer = `malloc(vt[0x28]() << 15)`
  (@ :17894; 16 MiB at a 0x200-class getter, 32 MiB if the getter is record-size — unit naming
  below), reads capped at 0x8000 units per chunk (@ :17938-17939), per-chunk cancel check
  (@ :17933-17935), per-run walk (sparse −1 skipped @ :21004 in the sibling phase). The lost-MFT
  driver `FUN_18001a980 @ :20957–21046` uses the same `vt[0x28]() << 15` buffer (@ :20982) and
  0x8000 chunk cap (@ :21018-21019), feeding `FUN_18001acc0` per chunk (@ :21024). The
  batch/assembly buffers (0x10000 bootstrap, 0x100000 batch, 0x1000 page) are tabulated in
  REF-PARAMETERS.md §A — not restated here.
- **Unit caveat**: the device getter `vt[+0x28]` behaves as sector-size at the bootstrap
  (record bytes = getter × sectors-per-record, :20739/:1046) and as the record stride / buffer
  base / parse floor source in `FUN_18001acc0` (`max(0x400, getter)` @ :21139-21142, fallback
  0x200 when < 1 @ :21135-21136). The decompile does not fully disambiguate the unit per
  call-site (flagged in "Confidence & gaps").

## 2. Record parsing

- **Header layout (byte offsets, all verified)**: magic +0x00 (0x454C4946 "FILE"); USA offset
  +0x04 and USA count +0x06 (`FUN_1800411f0` reads both @ :52129-52132); sequence +0x10
  (`FUN_180041700` @ :52316, wrapper accessor `FUN_180042f90` @ :53194-53209); attributes
  offset +0x14 (`FUN_1800416d0` @ :52307-52311); flags +0x16 — bit0 in-use
  (`FUN_1800415a0` @ :52244-52248), bit1 directory (`FUN_180041940` @ :52402-52406); used size
  +0x18 (`FUN_180041670` @ :52289-52293); alloc size +0x1C (`FUN_1800416a0` @ :52298-52302);
  base-record reference +0x20 (`FUN_180041970` @ :52411-52415, `!= 0` test — **erratum #2:
  base-record test, NOT in-use**).
- **USA fixup chain**:
  - `FUN_1800411f0 @ :52119–52139` (USN check): size ≥ 0x400; compares the USN
    (`*(u16*)(buf + usa_ofs)`) against only the **first 2 sector tails** — loop bound
    `i < (usa_count − 1) && i < 2`, tail at `buf − 2 + (i+1)·0x200` (@ :52129-52134). Sector
    tails beyond the first two are NOT USN-checked by this gate.
  - `FUN_180041a20 @ :52442–52468` (apply): runs `FUN_1800411f0` first (USN-check failure →
    no apply), then replaces **every** sector tail (bound `i < usa_count−1 && i·0x200 < size`)
    with the saved value from the USA array (`*(u16*)(buf + usa_ofs + 2 + i·2)`) @ :52457-52463.
  - `FUN_180041290 @ :52144–52165` (restore): inverse — writes the current tail content back
    into the USA array slot and re-stamps the USN into every tail (@ :52157-52160), returning
    the buffer to on-disk form.
  - `FUN_180041bb0 @ :52513–52543` (validate): gates size ≥ 0x400 and the header-plausibility
    heuristic `FUN_180046160` (@ :55187-55227: FILE magic; usa_count < 0x11; alloc % 0x400 == 0
    and ≤ 0x1000; alloc/0x200 ≥ usa_count−1; usa_ofs ∈ [0x2A, 0x100]; "valid" is encoded as an
    odd low byte, invalid as low byte 0 — the shallow `(x & 0xff) == 0 → reject` reading in
    REF-PARAMETERS §A row is this mechanism). Then: `ok_apply = FUN_180041a20` (apply),
    `ok_walk = FUN_180041370` (attribute walk); **valid iff ok_walk passes — a USN mismatch is
    SWALLOWED**; if apply also succeeded the buffer is immediately restored via `FUN_180041290`
    (@ :52535-52537), so the validator leaves the record in on-disk form.
  - Record owner `FUN_180041cf0 @ :52579–52610` (copy-on-wrap via `thunk_FUN_18002be40`) applies
    the real fixup only when `FUN_1800411f0` passes (flag +0xC, @ :52602-52605); destructor
    `FUN_180041c70 @ :52557-52574` restores via `FUN_180041290(buf, 0x400)`.
- **Attribute walk** `FUN_180041370 @ :52170–52201`: starts at attrs offset (+0x14); terminates
  at offset > **0x3F7** (return 1) or at the **0xFFFFFFFF END terminator** (`*(u32*) == -1`)
  @ :52182; per attribute: length sanity `FUN_1800454a0`, type `FUN_180045290`; type 0x30
  ($FILE_NAME) must pass the gate `FUN_1800434f0` (§4) or the whole walk fails; advance by the
  attribute length (`FUN_180045480`). The same 0x3F7 cap + −1 terminator guard the attr finder
  `FUN_180041850 @ :52368–52397` (:52381) and the counters/walkers `FUN_1800414c0`/`FUN_180041730`.
- **Contrast — DiskWizard today**: `crates/diskwizard-core/src/ntfs/record.rs` `apply_fixup`
  rejects the record on **any** USN mismatch (`Error::TornRecord`, "torn data is never passed
  on"), requires `usa_count == sectors + 1` exactly, `usa_offset >= 48`, power-of-two sector
  size ≥ 256, record size a multiple of sector size. **The reference tolerates torn records
  when the attribute walk passes, and USN-checks only the first two sector tails** — a
  port-relevant tolerance delta (DiskWizard is stricter).
- 'FILE0'/BAAD discrimination at `FUN_18002a780` (rec+0x5C) — doc-only
  (ntfs-engine-algorithms-v2 §5); not re-verified line-level this session.

## 3. Runlist decode

- **Byte decoder** `FUN_1800347d0 @ :41853–41970` (exact loop):
  - header byte → offset-field size = high nibble (`bVar1 >> 4`), length-field size = low nibble
    (`& 0xF`) @ :41883-41884;
  - terminator: header byte == 0x00 → return @ :41880-41882;
  - bounds checks present: `offset + ofsSize + lenSize` must stay < the caller-supplied runlist
    byte budget (param_3, pre-computed by callers as run-bytes + 1, e.g. `FUN_180033aa0`
    @ :41195-41201 which sums `lenSize + ofsSize + 1` per run) @ :41887-41890;
    `lenSize > 8` → bail (break) @ :41891; `ofsSize > 8` → bail @ :41892-41894;
  - length: zero-extended memcpy of lenSize bytes @ :41895;
  - **delta sign extension by field size**: sizes 1/2/4/8 via native (char)/(short)/(int)
    casts @ :41900-41912; sizes 3/5/6/7 via explicit top-bit subtraction @ :41905-41927
    (3: `&0x800000 → −0x200000`; 5: `&0x8000000000 → −0x2000000000`;
    6: `&0x800000000000 → −0x200000000000`; 7: `&0x80000000000000 → −0x20000000000000`);
  - absolute LCN = accumulated signed delta (`uVar12 += delta` @ :41962); **sparse run =
    offset-field size 0 → entry LCN = −1 sentinel** (length still recorded) @ :41937-41941;
  - entries stored in an open-addressed pair table (rehash when load factor trips,
    `FUN_1800331d0` @ :41943-41952).
  - No escape-byte handling exists (none needed — NTFS runlists have no escape byte).
- **Iterator**: `FUN_1800340b0` (first entry) @ :41481-41510, `FUN_180034150` (advance) @
  :41515-41534, `FUN_1800341c0` (done: index == start+count) @ :41539-41544; entries are
  {LCN, length} pairs (`*plVar13` = LCN, `plVar13[1]` = length — sparse = LCN −1, verified at
  :21220/:21004).
- **Resident vs non-resident split**: `FUN_180033aa0 @ :41171–41241` dispatches on the
  attribute's unit field — non-resident → `CNoneResidentNTFSDataRunList` (alloc 0x48,
  runlist decoded by `FUN_1800347d0`); resident → `CResidentNTFSDataRunList` (alloc 0x50,
  built by `FUN_180034660 @ :41782–41797` as ONE synthetic entry {content pointer, content
  length} + a unit field at +0x48) — a uniform run-list interface over both forms.
- Runlist serializer constant (`total += (b>>4)+1+(b&0xF)` terminator walk) is in
  REF-PARAMETERS.md §A (rsf side) — cross-referenced, not restated.

## 4. $FILE_NAME semantics

- **Gate** `FUN_1800434f0 @ :53397–53423`: attribute must fit inside the record
  (`FUN_1800454a0(attr, record_size − attr_ofs)`), type must be 0x30, and the name must contain
  none of `0x22 "`, `0x2A *`, `0x2F /`, `0x3A :`, `0x3C <`, `0x3E >`, `0x3F ?`, `0x5C \`,
  `0x7C |` (validator `FUN_1800433a0` @ :53355-53381). The walk (`FUN_180041370` :52190-52192)
  fails the whole record when this gate fails.
- **Namespace preference — VERIFIED**: the picker is `FUN_1800448b0 @ :54124–54162`. It takes
  only the **first two** $FILE_NAME attributes (find index 0 and index 1, @ :54139-54140);
  namespace byte at attr+0x59 clamped to 4 when ≥ 4 (`FUN_180043330` @ :53338-53350). Rules
  (ns: 0=POSIX, 1=WIN32, 2=DOS, 3=WIN32&DOS): second is WIN32(1) → pick the second
  (@ :54147); both POSIX → the longer name wins (@ :54148-54153, `len(second) <= len(first)`
  → first); first POSIX + second neither WIN32 nor DOS → first (@ :54155); first DOS(2) +
  second POSIX(0) → second (@ :54155-54158); otherwise (e.g. DOS+DOS, WIN32&DOS first) →
  first. Net effect: **WIN32 > POSIX > DOS, longer POSIX name beats shorter**; a single
  $FILE_NAME is returned as-is (@ :54141 comma-assign).
- **Layout (attr-relative, verified via accessors)**: parent MFT reference u64 @ +0x18 —
  record number = low 48 bits (`FUN_1800438b0` @ :53547-53551), parent sequence = high 16 bits
  (`FUN_180043660` @ :53463-53467, decoded as `*(u64*)(p+0x18) >> 0x30`); creation @ +0x20
  (`FUN_1800437f0`), modification @ +0x28 (`FUN_1800437b0`), access @ +0x38 (`FUN_180043770`);
  allocated size @ +0x40 (`FUN_180043610`), real size @ +0x48 (`FUN_1800436b0`) — both
  accessed through a `((value << 0x10) >> 0x10)` 32-bit window (decompiler artifact; sizes
  beyond 32 bits would window-trim — flagged in gaps); flags u32 @ +0x50
  (`FUN_180043730` @ :53493-53497); name length u8 @ +0x58 (`FUN_180043830`), namespace u8 @
  +0x59, name buffer @ +0x5A (`FUN_180043870`).
- **Sequence validation of the parent**: the parent sequence is captured (FUN_180043660, sole
  consumer `[SD] :5277` stores it into a props local) but no code compares it against the
  target record's sequence — no sequence validation found (gap).
- **Hard links**: multiple $FILE_NAME attributes are hard links; the engine surfaces exactly
  one name via the picker above. The record's link-count header field is not consulted by the
  picker (record sequence +0x10 is captured via `FUN_180042f90` → props local_41 @ :5272).
- **Timestamps**: creation/modification/access from $FILE_NAME; when a record also has
  $STANDARD_INFORMATION the props builder prefers its timestamps
  (`FUN_180006db0` @ :5343-5350: `local_84/7c/74 = FUN_180045090/5040/4ff0` from the 0x10 attr),
  matching the class model (ntfs-engine-internals.md §Record processing — doc for which
  timestamp wins; code order shows $STD_INFO overwrites the $FILE_NAME values).
- USN backfill matches names against props timestamps (§7, §8).

## 5. $Bitmap

- **Location by name**: `$Bitmap` tests `FUN_1800410e0` (record form) / `FUN_180040ff0`
  (wrapper form) @ :52049-52074 / :52019-52024 → metafile test `FUN_180040d70` @ :51895-51940
  (requires $STANDARD_INFORMATION flags with bits 4 AND 2 — hidden+system — plus $FILE_NAME
  name match). The sibling lookups $MFT/$MFTMirr/$LogFile/$Volume/$UpCase/$AttrDef live at
  :52082-52113 and :51875-51890. Volume-verify phase uses these (`[SD] :3014, :3403, :3425,
  :3717, :3976, :4138-4153, :4254, :4277`).
- **Bit test** `FUN_18002c2e0 @ :35643–35657`: `pos = bitmap.base(+0x50) + index`; reject when
  `pos ≥ bitmap.limit(+0x10)` or buffer(+0x00) == NULL; else `buf[pos>>3] & (1 << (pos & 7))`.
  Callers pass `index = controller-field-0x28-unit × LCN` (e.g. `[SD] :21222`), i.e. the bitmap
  is re-based and scaled by the controller's unit — the unit is not fully disambiguated by the
  decompile (gap).
- **Consumers**: (a) deleted-viability walk `FUN_18001acc0` @ :21209-21227 — bitmap pair at
  controller **+0x40** (primary) and **+0x48** (fallback) with a secondary map check at
  bitmap-obj[0xC] vtable +0x20; (b) cross-record extent-claim checks `FUN_18001bf30` @
  :22233/:22252 (bitmap at +0x50 of that context, same bit test against another record's first
  run); (c) volume-verify @ :9685.
- **Build**: the quick phase builds its own used-space map `CNTFSBuildVolumeBitmap`
  (RTTI class; ntfs-engine-internals.md §Quick vs Complete — the build loop itself is doc-only).
- **Grading**: the intact/total outcome feeds the listing decision and (downstream) the
  3-band recovery-chance model — see REF-GRADING.md §2/§4 (not restated).

## 6. Deleted-record detection and classification

- **Batch loop** `FUN_18001acc0 @ :21095–21302` (driven per ≤0x8000-unit chunk by
  `FUN_18001a980 @ :20957-21046` over candidate $MFT runs):
  1. cancel check per iteration @ :21148-21150;
  2. magic 0x454C4946 @ :21152; validate `FUN_180041bb0` @ :21153; **metafile test
     `FUN_180034b20 == 0`** @ :21154 — `FUN_180034b20` @ :41992-42005 wraps `FUN_180040ea0`
     @ :51960-51988 (name-in-metafile-table via `FUN_180040f20` @ :51993-52014, a 15-entry
     name/type table at DAT_180086060, **and** $STD_INFO flags 4|2) — metafiles rejected;
  3. **base-record test `FUN_180041970 == 0`** @ :21155 — extension records skipped
     (**erratum #2** — this is NOT the in-use bit);
  4. record wrapper `FUN_1800431d0` @ :21161 + non-null check `FUN_180043030` @ :21163;
     props builder `FUN_180006db0` @ :21165;
  5. props filters @ :21186: flags(+0x23) & 4, name NULL, name[0] == '$' → Release+skip;
     the props builder itself additionally rejects names `$Tops` (5 chars, byte-exact in the
     decompile — matches no real NTFS metafile; likely an internal marker), `$TxfLog`,
     `$RmMetadata`, `$Repair` (`[SD] :5295-5324`);
  6. **deleted state**: record in-use bit (flags+0x16 bit0 via `FUN_180043060` →
     `FUN_1800415a0`) — when clear, a status byte gets bit 0x08 (`FUN_180006db0` @ :5374-5380,
     `local_37 = 8`); the add path then sets +0x3d |= 1 @ :21268-21275 (visible-marker).
- **Viability model (full)** @ :21190-21263: applies only when props+0x23 & 0x10 == 0
  (**0x10 = directory**, from $FILE_NAME flags & 0x10000000 via `FUN_180043700` @ :53481-53488
  → mapped at `FUN_180006db0` @ :5327-5331 — this RESOLVES the previously-unresolved 0x10-bit
  provenance) — i.e. non-folder files; then:
  - **strict `0x3ff < size` gate** @ :21208 (**erratum #7**; 1023-byte files take the fast path;
    **no 0xFFF resident cap exists — erratum #1**, re-confirmed: the 0xFFF sites in the file are
    std::string/vector destructor constants);
  - bitmap pair +0x40/+0x48 @ :21209-21212; both must exist (`*plVar17 != 0` @ :21214);
  - run walk `FUN_1800340b0` → advance via index++ and pair-table lookup @ :21217-21248;
    **sparse runs (LCN == −1) are EXCLUDED from both counters** (`if (*plVar13 != -1)` @
    :21220 — total++ and the bit test happen only inside);
  - `intact++` when the bitmap bit is set OR the secondary map claims it @ :21224-21229;
  - **destroyed only when `(0 < total) && (intact == total)`** @ :21249 → Release (no node);
    partially-overwritten files survive to the results.
- Sequence handling: record sequence captured into props (FUN_180042f90 @ :5272); USN record
  refs carry sequence in bits 48-63 (rotated into map keys, §7); no MFT-record sequence
  validation gate exists in this loop (gap).
- The listing/grading consequences (3-band model, parent propagation) are REF-GRADING.md's
  scope — cross-referenced.

## 7. $UsnJrnl / $LogFile / $Extend usage — RESOLVED this session

Previously UNRESOLVED; now decoded (all `[SD]`):

- **$Extend location** `FUN_180018a80 @ :19568–19663`: requires the record to have
  $INDEX_ROOT (type 0xA0) @ :19597; parses index entries (`FUN_180040b80/FUN_180040b50`,
  `FUN_180043b40/FUN_180043b00`); reads the child index block (entry VCN(+0x10-field) × unit +
  base, 8-byte read into a 0x8000 buffer @ :19632-19635); parses it (`FUN_180046530`) and looks
  up `"L"$Extend""` (7) in the index (`FUN_180019ee0` + `FUN_180046320` @ :19641-19642) →
  returns the $Extend MFT record number (low 48 bits) @ :19644.
- **$UsnJrnl location** `FUN_180018d80 @ :19668–19798`: reads an index block (0x2000 buffer,
  2 sectors @ :19701-19705), wraps the record, name must equal `$Extend` (8-byte compare
  @ :19728-19732), then $INDEX_ROOT (0x90) @ :19733 → `FUN_1800460e0` → entry map
  (`FUN_180046060/FUN_180046230`) → lookup `"$UsnJrnl"` (8) (`FUN_180019ee0` + `FUN_180046390`
  @ :19761-19762) → $UsnJrnl record number @ :19776.
- **$J stream open** `FUN_1800190d0 @ :19805–19908`: reads the $UsnJrnl record (0x2000 buffer
  @ :19839), name check `strcmp(props-name, "$UsnJrnl")` @ :19868; iterates up to **10 $DATA
  (0x80) attributes** @ :19873-19888; for non-resident ones named "$J" (name length < 3 and
  `name[0]==0x24('$'), name[1]==0x4a('J')` @ :19878-19880) builds the runlist reader
  (`FUN_180044e60` @ :19883); stores the run object.
- **$J read** `FUN_1800193c0 @ :19913–19988`: buffer `0xA00064` bytes, chunk size
  `0xA00000 / sector_size`, walked run by run, **sparse runs (LCN −1) skipped** @ :19944,
  per-chunk device reads @ :19957-19959, parsed by `FUN_180019570`.
- **USN record parse** `FUN_180019570 @ :19993–20051` (framing): record length u32 @ +0; > 0x200
  → stop; == 0 → skip 4 bytes; 1 MiB staging buffer + leftover carry across chunks
  (@ :20008-20018, :20036-20046). `FUN_1800196d0 @ :20056–20127` (fields): file reference u64
  @ +0x08, parent reference u64 @ +0x10, timestamp u64 @ +0x20, reason u32 @ +0x28, file
  attributes u32 @ +0x34, name length u16 @ +0x38, name @ +0x3C. Entries kept when a mode flag
  (ctx+0x80) is set **or reason & 0x200 (USN_REASON_FILE_DELETE)** @ :20098; directories
  (attributes & 0x10) additionally inserted into a directory map @ :20104-20110; a name→ref
  map and entry list are built.
- **Consumer** `FUN_1800198a0 @ :20132–20185`: for a deleted record whose name matches a USN
  entry (byte-exact name compare) with timestamp ≤ record timestamp (floor search in the
  timestamp-ordered map @ :20153-20167), the record-reference slot is corrected to the USN
  entry's file reference (low 48) @ :20178-20181. Called from the lost-MFT props processor
  `FUN_180016440 @ :17781`. Orchestration `FUN_180018740 @ :19422–19563` runs at controller
  open (`[SD] :757`).
- **$LogFile**: NOT parsed for transaction/recovery semantics anywhere in the engine. Uses
  found: (a) name test `FUN_180041170` @ :52089-52094 (consumers in the volume-verify path
  `[SD] :3552, :4144, :4254, :4277`); (b) restart-header magic check **0x52545352 ("RSTR")**
  at offset 0 and at +8×sector_size, reading 0x10 sectors (`FUN_180004c00 @ :3499-3639`,
  checks @ :3628-3629); (c) the raw-sector MFT-anchor scan `FUN_18000c890 @ :9452–9880`
  recognizes $LogFile records by RSTR + wide "NTFS" at +0x90 + an 8-sector USN pattern
  (tails at +0x1FE vs USN at +0x1E, stride 0x100) @ :9580-9590 — used to locate the MFT
  region on damaged volumes ($LogFile physically follows $MFT).
- **$TxfLog / $RmMetadata / $Repair**: rejected as metafiles in the props builder
  (`[SD] :5295-5324`); `$Extend` also appears in the deep USN chain above.

## 8. Orphans and tree reconstruction

- **Engine-side synthetic root**: a props object named **"File Path Lost"** is built as the
  lost-file root (`FUN_180037ea0(lVar3, "File Path Lost", 0x62, …)` @ `[SD] :44708-44713`;
  flags byte +0x72 masked `& 0xC2`, name stored at +0x11) — the group deleted/unreachable
  records land in.
- **Name recovery + reference repair**: names are taken from $FILE_NAME even when the parent
  is gone (ntfs-engine-internals.md §Record processing — doc-only for the reparenting wording);
  the USN journal backfills/corrects record references by name+timestamp match (§7,
  `FUN_1800198a0`).
- **DRWUI result groups (labels, code-verified in `[DU]`)**: "File Path Lost" — marker −0xF
  @ :319865, type-ID 0x18 @ :321001, also :357700, :611619, :642786-746012 string usage;
  "Reconstructed" — type-ID 7 @ :320992, :357713, :611618, :642786; "Unimportant Files" —
  marker −0x134B42B @ :319869; path assembly `"...\\%s\\%s"` into a 0x400 buffer @
  :320988-320990. Deep-scan RAW views: "&Other deleted files", "&Lost data not found"
  (architecture/04-recovery-workflow.md §5.1 — doc).
- **"Deleted Only"**: NOT FOUND — grep over the whole corpus (engines, DRWUI, docs) returns
  no such label; it is not a result-group name in this product line.
- **Cycle handling / live children of deleted parents**: UNRESOLVED — corpus does not document
  cycle detection or live-child special-casing in the NTFS tree builder (the USN directory map
  §7 and the parent-propagation code in REF-GRADING.md §4 are the nearest evidence).

## 9. $ATTRIBUTE_LIST following

- **Detection**: `FUN_1800419e0 @ :52430-52437` (`find_attribute(rec, 0x20, 0) != NULL`);
  probe at the bootstrap `[SD] :20741`.
- **Entry collection** `FUN_180042a80 @ :53044–53163`: validates + applies fixup
  (`FUN_180041bb0`/`FUN_180041a20` @ :53077-53080), requires the 0x20 attribute; content
  either resident (at attr + name-offset, `FUN_180045320/350` @ :53114-53116) or non-resident
  read through the attribute's own runlist with VCN bounds (`FUN_180045240/260` start/end VCN
  sanity: `end ≥ start`, both non-zero, @ :53093-53102; `FUN_1800420d0` reader @ :53106).
  **Entry format consumed**: type u32 @ +0 (== 0 terminates), entry length u16 @ +4 (== 0
  terminates), and the MFT reference u64 @ +0x10 masked to the low 48 bits = the extension
  record number (@ :53130-53141: `*(u64*)(entry+0x10) & 0xffffffffffff`; advance by entry
  length). The VCN field (@ +0x08) is not consumed on this engine path.
- **Chain following** `FUN_18001a540 @ :20769–20870` (fragmented $MFT): install record 0
  (`FUN_180044ab0` @ :20798); parse the attr-list entry set; dedupe; then repeat-until-no-new
  (do/while @ :20824-20865): for each referenced record number, `FUN_180042980` @ :53019-53039
  resolves VCN→byte offset **through the MFT extent map** (`FUN_180040570` extent lookup;
  `offset = volume_base + extent_start × unit + (vcn × unit) % unit` @ :53034-53035), the
  record is read into a 0x1000 buffer (@ :20836-20839), **re-validated and fixed up**
  (`FUN_180041bb0(local_1048, 0x1000)` @ :20840), and installed into the extent map
  (`FUN_180044ab0` @ :20850, size min(recsize×sectorclass, 0x1000) @ :20843-20849). Finalize
  `FUN_180040b10` @ :20866.
- **MOM counterpart**: NTFSLib carries `extendmft.cpp` / `mftwith0x20.cpp` source traces and a
  `CExtendMFT` class (re-workspace/artifacts/MOM-modules/NTFSLib.md — doc/class census).
- **Contrast — DiskWizard today**: `crates/diskwizard-core/src/ntfs/mft.rs` parses
  $ATTRIBUTE_LIST entries (`AttrListEntry` type/VCN/base_reference/attr_id, minimum entry
  length 0x1A, unit-tested) but **does not follow base references to load extension
  records** (documented roadmap item in that file's header comment) — the reference engine's
  bootstrap path follows the chain, re-fixups each extension record, and merges it into the
  MFT extent map.

## 10. Extent reading for $DATA

- **Resident vs non-resident**: uniform run-list interface (§3): resident $DATA becomes a
  single synthetic entry {content pointer, content length} (`FUN_180034660`); non-resident
  decodes to {LCN, length} pairs (`FUN_1800347d0`).
- **Sparse holes**: sparse runs carry LCN == −1 in the run table; the MFT-phase walks skip them
  (`[SD] :21004`, `:21220`, USN $J read `:19944`). What the content-read path does for a sparse
  hole (zero-fill vs skip) is not documented anywhere — UNRESOLVED (corpus does not document).
- **Compressed $DATA**: **no decompression exists in the scan/recovery engine.** Grep for
  lznt/lzx/decompress/RtlDecompress over `[SD]` returns zero hits; `[DU]` returns zero for
  lznt/RtlDecompressBuffer. LZNT1 exists only outside the scan path: `[NL]` has
  `LZNT1FindMatchStandard`/`LZNT1FindMatchMaximum` (RtlCompressBuffer find-match callbacks —
  i.e. compression for writing MFT patches; `[NL] :3269, :4554-4555, :9376-9450`), and `[NU]`
  has `decompress.cpp` traces plus `CFatVirtualFileItem::DeCompressDataProc` (`[NU] :28199`)
  and a `[CNtfsAnalyze] Decompress open fail` log (`[NU] :64341`) — all in the partition-ops
  layer (resize/merge, NTFS→FAT conversion), not the recovery engine. Whether recovered output
  for a compressed file is the raw compressed stream is UNRESOLVED (nothing decodes it on the
  engine path; the run-list extent model has no compression-unit handling — the
  "compression/sparse flags" mention in ntfs-engine-internals.md §Record processing is
  doc-only).
- Extent readability checks on the results side (CCheckNodeThread "extent readability, size
  sanity") are DRWUI's — architecture/04-recovery-workflow.md §5.5 (doc).

## 11. Quick vs advanced/deep — NTFS-internal deltas

- **Factories**: `EUCreateNTFSSearcher` @ `[SD] :33-47` → `CNTFSSearchController` (0x940 B,
  complete); `EUCreateNTFSQuickSearcher` @ :52-61 → `FUN_1800014a0` @ :339-396 →
  `CNTFSQuickSearch` (0x4E0 B, `IQuickFileSystemSearchController`). The quick→deep transition
  trigger itself is REF-SCAN.md's scope (cross-referenced).
- **Quick** (`CNTFSQuickSearch`): pairs with `CNTFSBuildVolumeBitmap` — reads $Bitmap to know
  which clusters are in use, walks the MFT for live + recently-deleted records; skips
  full-cluster carving (ntfs-engine-internals.md §Quick vs Complete — the build loop is
  doc-only; the class pair is RTTI/`[SD]` code census).
- **fastsearch toggle**: `GetPrivateProfileIntW(L"search", L"fastsearch", 1, …)` from
  `Config.dat` @ `[SD] :7163-7164` (default ON) — stored at controller +0x124
  (REF-PARAMETERS §A row).
- **Complete/deep engine-internal extras (decoded this session, all `[SD]`)**:
  - USN journal location + $J parse + name/parent backfill chain (§7) — runs at controller
    open (:757) / lost-MFT props processing (:17781);
  - raw-sector $LogFile/RSTR-anchored MFT search `FUN_18000c890 @ :9452+` (§7c) — sector-wise
    scan anchoring the MFT region on damaged volumes;
  - MFT-candidate run walker `FUN_18001a980 @ :20957` (≤0x8000-unit chunks over candidate
    $MFT-like files' runs) feeding the deleted-batch loop `FUN_18001acc0` with the full
    viability model (§6);
  - fragmented-$MFT $ATTRIBUTE_LIST chain (§1/§9).
- Which of these run per phase vs always at open is not separable from the decompile alone —
  no per-phase dispatch table for these functions was decoded (flagged in gaps).

## 12. NTFSUtil / MOM-line behaviors (volume detection, sector math)

- **Dependency note**: the scan engine (NTFSSearchDLL) is standalone — it does not link
  NTFSUtil/NTFSLib; NTFSUtil.mo is the PartitionRecovery utility layer (resize/merge/
  NTFS→FAT convert). The NTFS volume-detection/sector-math behaviors in the corpus's MOM line
  live in NTFSLib (`CNtfsVolume`), used by the MOM NTFSFileSystemAnalyser
  (re-workspace/artifacts/MOM-modules/NTFSFileSystemAnalyser.md — doc).
- **Volume detection** `[NL] CNtfsVolume::IsNtfsPartition @ :19182-19192`: OEM "NTFS"
  (0x5346544E) at boot+3; bytes/sector (u16, +0x0B class) `& 0x1FF == 0`; and
  `u8(+0x0D class) × u64(+0x30 class) < u64(+0x28 class)` — byte-exact per the decompile
  (standard-field reading: +0x28 = $MFT LCN, +0x30 = $MFTMirr LCN; the unit mix is as decoded —
  see gap 14). `LoadNtfsVolume @ :19216-19390`: reads 1 boot sector, same checks, then the
  **record-size byte rule**: value < 0x81 → record size = value (clusters-per-record), else
  `1 << (−byte & 0x1F)` (negative-exponent form, e.g. 0xF6 → 2^10 = 1024) @ :19307-19312
  (the rule shape is unambiguous; the decompiled field position appears as the +0x0D-class
  local — Ghidra local-offset noise, gap 14).
- **MFT init sanity** `[NL] CNtfsMFT::InitMFT @ :17232-17300`: sector/cluster/record getters
  < 1 → fail with ntfsmft.cpp line tags 0x7C/0x7F/0x82 (@ :17271-17295).
- **MFT-record-count clamps**: none found. Total record counts derive from run lengths
  (sum over runs, `[SD] :17906-17908`); the only caps are per-chunk (0x8000 units, §1) and the
  15-entry metafile name table (`FUN_180040f20` @ :52006-52011). An explicit global MFT-record
  clamp is UNRESOLVED (none exists in the decoded paths).
- **NTFSUtil specifics**: decompression only in the convert workflow (§10); resize/merge class
  census per re-workspace/artifacts/MOM-modules/NTFSUtil.md (doc). The engine's own boot-math
  is §1.

## Port-relevant constants table

| constant | meaning | citation |
|---|---|---|
| 0x454C4946 | MFT record magic "FILE" | ([SD] FUN_18001acc0 @ :21152) |
| 0x52545352 | $LogFile restart-header magic "RSTR" (checked at 0 and +8×sector) | ([SD] FUN_180004c00 @ :3628-3629; FUN_18000c890 @ :9582) |
| +0x04 / +0x06 | record header: USA offset / USA count | ([SD] FUN_1800411f0 @ :52129-52132) |
| +0x10 | record sequence number | ([SD] FUN_180041700 @ :52316; FUN_180042f90 @ :53194) |
| +0x14 | attributes offset | ([SD] FUN_1800416d0 @ :52307-52311) |
| +0x16 bit0 / bit1 | in-use / directory flags | ([SD] FUN_1800415a0 @ :52244; FUN_180041940 @ :52402) |
| +0x20 | base-record reference (≠0 → extension record, skip) | ([SD] FUN_180041970 @ :52411-52415; erratum #2) |
| 0x3F7 | attribute-walk offset cap | ([SD] FUN_180041370 @ :52182; FUN_180041850 @ :52381) |
| 0xFFFFFFFF | attribute END terminator | ([SD] FUN_180041370 @ :52182) |
| 0x400 | minimum record parse size / fixup floor | ([SD] FUN_180041bb0 @ :52520; FUN_18001acc0 @ :21139-21142) |
| 0x200 | sector-class fallback when vt[0x28] < 1; sector tail stride in fixup | ([SD] :21135-21136; FUN_1800411f0 @ :52132) |
| first 2 tails | USN check covers only the first 2 sector tails | ([SD] FUN_1800411f0 @ :52129-52134) |
| (x&0xFF)==0 | fixup header-plausibility gate encoding (usa_ofs∈[0x2A,0x100], usa_cnt<0x11, alloc%0x400==0, alloc≤0x1000) | ([SD] FUN_180046160 @ :55187-55227, consumed by FUN_180041bb0 @ :52524-52527) |
| 0x3FF (strict <) | deleted-viability size gate: only size > 1023 B walks $Bitmap | ([SD] FUN_18001acc0 @ :21208; erratum #7) |
| 0xFFF | N/A — no resident $DATA cap (std::string dtor artifact) | (CORRECTIONS.md #1; re-confirmed absent) |
| LCN −1 | sparse-run sentinel; excluded from both viability counters | ([SD] FUN_1800347d0 @ :41937-41941; FUN_18001acc0 @ :21220) |
| header byte 0x00 | runlist terminator; nibbles = offset/length field sizes; field sizes ≤ 8 | ([SD] FUN_1800347d0 @ :41879-41894) |
| sign masks 0x800000/0x8000000000/0x800000000000/0x80000000000000 | delta sign-extension for 3/5/6/7-byte offset fields | ([SD] FUN_1800347d0 @ :41905-41927) |
| 0x30 / 0x80 / 0x10 / 0x20 / 0x90 / 0xA0 | attribute types: $FILE_NAME / $DATA / $STD_INFO / $ATTRIBUTE_LIST / $INDEX_ROOT / $INDEX_ALLOCATION | ([SD] FUN_1800434f0 @ :53409; FUN_1800190d0 @ :19873; FUN_180006db0 @ :5343; FUN_180041850 @ :20741; FUN_180018d80 @ :19733; FUN_180018a80 @ :19597) |
| $FILE_NAME attr offsets +0x18/+0x20/+0x28/+0x38/+0x40/+0x48/+0x50/+0x58/+0x59/+0x5A | parent ref / creation / modification / access / alloc size / real size / flags / name-len / namespace / name | ([SD] FUN_1800438b0, 43 7f0, 43 7b0, 43 770, 43 610, 43 6b0, 43 730, 43 830, 43 330, 43 870 @ :53454-53551) |
| 0x10000000 → 0x10 | $FILE_NAME flags directory bit mapped to Win32-style 0x10 in props+0x23 | ([SD] FUN_180043700 @ :53481-53488; FUN_180006db0 @ :5327-5331) |
| bits 1/2/4/0x20/0x400 | props+0x23 copies $STD_INFO flags (read-only/hidden/system/archive/sparse) | ([SD] FUN_180006db0 @ :5352-5370) |
| namespace clamp 4 | namespace byte ≥4 → 4 (invalid) | ([SD] FUN_180043330 @ :53338-53350) |
| invalid name chars 0x22 0x2A 0x2F 0x3A 0x3C 0x3E 0x3F 0x5C 0x7C | $FILE_NAME gate rejects names containing any | ([SD] FUN_1800433a0 @ :53363-53379) |
| ctrl+0x40 / +0x48 | $Bitmap pair for viability | ([SD] FUN_18001acc0 @ :21209-21212) |
| bitmap base +0x50, limit +0x10, buffer +0x00 | bit test re-basing | ([SD] FUN_18002c2e0 @ :35649-35654) |
| 0x8000 | MFT chunk cap (units per chunk) and $Extend index buffer size | ([SD] :21018-21019, :17938-17939; :19594) |
| vt[0x28]() << 15 | chunk buffer alloc formula | ([SD] :17894, :20982) |
| 0x10000 / 0x100000 / 0x1000 / 0x400 | bootstrap 64 KiB / 1 MiB batch / 4 KiB page / record slot | REF-PARAMETERS.md §A (cross-ref; verified again at :20735, :5658-5678) |
| USN: len>0x200 stop, 0→skip 4, reason 0x200 delete-filter, attrs 0x10 dir-map, ≤10 $DATA attrs, 0xA00000/0xA00064 buffers | USN_RECORD framing and filters | ([SD] FUN_180019570 @ :20023-20025; FUN_1800196d0 @ :20098-20110; FUN_1800190d0 @ :19873-19888; FUN_1800193c0 @ :19938-19939) |
| 0x940 / 0x4E0 | complete / quick controller object sizes | ([SD] :39 vs :346) |
| 0x48 / 0x50 | non-resident / resident run-list object allocs | ([SD] FUN_180033aa0 @ :41203, :41216) |
| sector & 0x1FF == 0; OEM 0x5346544E; record byte ≥0x81 → 2^(−b&0x1F) | MOM volume detection / record-size exponent rule | ([NL] CNtfsVolume::IsNtfsPartition @ :19186; LoadNtfsVolume @ :19307-19312) |
| metafile name table 15 entries; metafile = $STD_INFO flags 4&2 | metafile classification | ([SD] FUN_180040f20 @ :52006-52011; FUN_180040d70 @ :51914-51918) |
| "$MFT"/"$MFTMirr"/"$LogFile"/"$Volume"/"$UpCase"/"$AttrDef"/"$Bitmap"/"$Extend"/"$UsnJrnl"/"$TxfLog"/"$RmMetadata"/"$Repair" (+"$Tops" oddity) | metafile name literals in engine | ([SD] :52112, :52102, :52092, :52082, :51878, :51888, :52022, :19641, :19761, :5295-5316) |

## Confidence & gaps

Confidence: every claim above marked with a citation was re-read in the decompile this session
(agent C's report was accurate; three refinements folded in — see below). Doc-only claims are
marked. UNRESOLVED items:

1. **Sparse-hole read semantics** (zero-fill vs skip on content reads) — corpus does not
   document (§10).
2. **Compressed-$DATA recovery output** — the engine never decompresses (verified); what the
   recovered bytes are is UNRESOLVED (§10).
3. **Cycle handling in tree reconstruction** and live children of deleted parents — corpus does
   not document (§8).
4. **Per-phase dispatch of the deep-scan functions** (which of USN chain / raw-anchor scan /
   MFT-candidate walker run in quick vs deep) — no dispatch table decoded (§11); transition
   semantics are REF-SCAN.md's scope.
5. **MFT-record-count global clamp** — none found; existence of one outside decoded paths
   UNRESOLVED (§12).
6. **Parent-sequence validation** — captured but never compared; no validation found (§4).
7. **vt[0x28] unit semantics per call-site** (sector size vs record stride/buffer base) and the
   **controller+0x28 bitmap multiplier unit** — decompile ambiguity, flagged inline (§1, §5).
8. **"(x<<16)>>16" size windowing** in FUN_180043610/FUN_1800436b0 — decoded as written; likely
   decompiler noise over 32-bit loads; effect on >32-bit sizes unclear (§4).
9. **"$Tops" 5-char metafile literal** at FUN_180006db0 :5295-5296 — byte-exact in the decompile
   but matches no real NTFS metafile (possible product-internal marker or typo); kept as-is.
10. **USN mode flag (ctx+0x80)** — all-records mode decoded at the filter, its enabler not
    traced (§7).
11. **$ATTRIBUTE_LIST entry VCN field (+0x08)** — not consumed on the engine path (only the
    +0x10 record reference); whether the MOM CExtendMFT consumes it is doc-only (§9).
12. **'FILE0'/BAAD discrimination** (FUN_18002a780, rec+0x5C) — doc-only this session
    (ntfs-engine-algorithms-v2 §5), not line-re-verified.
13. **CNTFSBuildVolumeBitmap build loop** — class + role verified (RTTI, docs); the loop itself
    is doc-only (§5, §11).
14. **[NL] boot-field positions in IsNtfsPartition/LoadNtfsVolume** — the rule shapes (OEM
    check, bps & 0x1FF, record-size exponent < 0x81 → 2^(−b&0x1F)) are unambiguous, but the
    Ghidra local-offset mapping of the multiplied/record-size byte fields (+0x0D vs +0x38
    class) is ambiguous in the decompile; the exact BPB field identities are not line-certain
    (§12).

Refinements over agent C's report (no drift found in the cited facts; three items sharpened):
(a) the 0x10 bit of props+0x23 is now RESOLVED as directory ($FILE_NAME flags & 0x10000000);
(b) FUN_180041290 is the full inverse of apply (saves tails back into USA and re-stamps USN),
and FUN_180041bb0 restores the buffer to on-disk form after validation; (c) the fixup gate
`(x & 0xff) == 0` is the low-byte encoding of the FUN_180041660 header-plausibility heuristic
(full bounds listed in §2 and the table).
