# REF-USN-JOURNAL — $UsnJrnl consumption chain in the reference's complete NTFS scan

> Clean-room port extraction sheet. Corpus (read-only):
> `/home/z/my-project/repos/DiskWizard_research`. Primary evidence:
> `re-workspace/reversed/ghidra-searchdll/NTFSSearchDLL_decompiled.c` — cited as
> `NTFSSearchDLL_decompiled.c:LINE`. Artifact docs cited as
> `artifacts/SearchDLL/<doc>.md §section`. Prior sheet `worklog/REF-NTFS.md` §7 was
> re-verified against the decompile this session; drift notes inline.
> All quotes are ≤15 words, identifiers/constants only. No decompiled statements are
> reproduced; behavior is described in prose pinned to citations.

## Entry chain (context for §1–§7)

- The whole USN machinery hangs off a context object constructed by
  `FUN_180018570` (qword fields +4/+6/+0xd are `FUN_180012fd0` maps, a 1 MiB
  staging buffer at qword +0xb, unit field +2 = 8) —
  `FUN_180018570 @ :19376` `FUN_18002be40(0x100000)`.
- Two orchestration entry points drive it:
  - Complete-scan open: `FUN_1800019e0` calls `FUN_180018740(ctx, device, …)` at
    `NTFSSearchDLL_decompiled.c:757`, then `FUN_1800193c0` (the $J read) at
    `:760` — gated by a field at `param_1+0x330` being nonzero.
  - Quick/complete result-tree pass: `FUN_180010c00` calls `FUN_180019a20` at
    `:12589` and `FUN_1800193c0` at `:12593`, over a per-partition list at
    `param_1+0x140` (nodes with `*(longlong)(lVar3+0x160) != 0`, `:12583`).
- `FUN_180019a20` (the second $J-stream opener, `:20217–20324`) mirrors
  `FUN_1800190d0` and additionally stores the caller's unit at ctx+0x10
  (`8 or param_5`, `:20247–20250`) and a 64-bit base at ctx+0x78 (`:20245`).

## 1. How $Extend is located

- **Not by record number — by $INDEX_ROOT/$INDEX_ALLOCATION name lookup.**
- `FUN_180018a80` (`:19568–19663`) takes a parsed MFT record and an index-reader
  callback set; if the record has no $INDEX_ROOT (type **0xA0**) it bails
  (`FUN_180041850(param_2, 0xa0, 0)` at `:19597` — probe returns 0 → skip).
- It parses the record's $FILE_NAME into a string (`FUN_180043b40`/
  `FUN_180043b00`, `FUN_180040b80`/`FUN_180040b50`, `:19625–19627`), then
  performs one device read of **8 bytes at the child index block's VCN-derived
  offset** into a 0x8000 buffer (`:19632–19635` — `**,_Dst,…,8,0` call through
  device vtable +8).
- The index block is parsed (`FUN_180046530`) and looked up by name: the wide
  string **L"$Extend"** is built via `FUN_180019ee0(…,L"$Extend",7)` at
  `:19641` and matched by `FUN_180046320` at `:19642`.
- Return value = the matched index entry's MFT reference **masked to low 48
  bits** (`*puVar7 & 0xffffffffffff`, `:19644`) — i.e. $Extend's MFT record
  number, or 0xFFFFFFFFFFFFFFFF when absent.
- Caller context: `FUN_180018740` invokes it at `:19488` after locating a
  candidate root record; in `FUN_180018d80` (§2) the *record* is verified as
  `$Extend` by an 8-iteration byte compare of its name against the literal
  `"\"$Extend\""` (`*(char *)(lVar6+lVar5) != \"$Extend\"[lVar5]`, `:19730`,
  loop bound 8 at `:19732`).

## 2. How $UsnJrnl is located inside $Extend

- **$INDEX_ROOT (0x90) directory-index scan of the $Extend record, matching the
  entry name `"$UsnJrnl"` — not a $FILE_NAME of the record itself.**
- `FUN_180018d80` (`:19668–19798`):
  1. Allocates a 0x2000 buffer, zeroed; reads **2 sectors** of the $Extend
     record through the device vtable (`:19701–19705`, count argument 2).
  2. Wraps it in a record-parser context (`FUN_1800431d0`, `:19708`) with
     parse size **0x400**.
  3. Resolves the record's properties (`FUN_180006db0` with 0x200 arg,
     `:19713`) and checks the record name equals `$Extend` — 8-byte literal
     compare loop (`:19728–19732`).
  4. Requires $INDEX_ROOT type **0x90** (`FUN_1800430b0(local_88, 0x90, …)` at
     `:19733`), then `FUN_1800460e0` (`:19734`) — must be non-null and a flag
     at `+0x1c` must not equal 1 (`:19735`).
  5. Builds the index-entry map (`FUN_180046060` at `:19738`) and the entry
     cursor (`FUN_180046230` at `:19743`).
  6. Builds the wide literal **L"$UsnJrnl"** (`FUN_180019ee0(…,L"$UsnJrnl",8)`
     at `:19761`) and looks it up via `FUN_180046390` at `:19762`.
  7. Returns the entry's MFT reference low-48 (`*puVar8 & 0xffffffffffff`,
     `:19776`), else 0xFFFFFFFFFFFFFFFF (`:19706`).
- **$UsnJrnl stream selection (the "$J" named $DATA):**
  - `FUN_1800190d0` (`:19805–19908`) re-reads the $UsnJrnl record (0x2000
    buffer, 2 sectors, `:19839–19843`), wraps it (`FUN_1800431d0`, `:19847`,
    with `FUN_180042ef0` fixup pre-pass at `:19845`), resolves properties
    (`FUN_180006db0`, `:19853`) and requires the record name equal
    **`"$UsnJrnl"`** — `strcmp(_Str1,"$UsnJrnl")` at `:19868` (this is the
    strcmp site).
  - It then iterates **up to 10 attributes of type 0x80 ($DATA)**
    (`FUN_1800430b0(local_78, 0x80, …)` loop, `:19873–19888`, counter < 10).
  - For each **non-resident** $DATA (`FUN_180045400` false, `:19876`) whose
    **name length < 3 and name bytes are 0x24 0x4A** — i.e. `"$J"` in UTF-16
    (`*psVar6 == 0x24 && psVar6[1] == 0x4a`, `:19878–19880`) — it builds the
    run reader (`FUN_180044e60(puVar5, &local_98, &local_res20, …, 1)` at
    `:19883`).
  - So: **the unnamed $DATA is not used; the $J named stream is the journal**.
    The run-reader object is attached to the record wrapper via
    `FUN_180003250` at `:19891` and stored at ctx+0x18 (`:19895`).
  - On failure the record object is released (`(*…+0x138)(plVar4,1)`,
    `:19903`) and the function returns 0; success returns 1 (`:19907`).
- `FUN_180019a20` (`:20217–20324`) is the identical second site: same 0x2000
  read (`:20253–20257`), same `strcmp(_Str1,"$UsnJrnl")` at **`:20282`**, same
  ≤10×0x80 loop and `$J` name test (`0x24/0x4a` at `:20294`), same
  `FUN_180044e60(…,1)` attach (`:20297`), storing at ctx+0x18 (`:20309`).

## 3. How the USN journal stream is read

- `FUN_1800193c0` (`:19913–19988`) — the whole-$J walker:
  - Gets the run-list object from ctx+0x18 via vtable slot **+0x78**
    (`(**(code **)(**(longlong **)(param_1 + 0x18) + 0x78))()`, `:19933`);
    zero → return 0.
  - Run iterator `FUN_1800340b0(lVar6)` at `:19937` — same {LCN, length}
    pair-table iterator as the MFT walk.
  - Read buffer: **0xA00064 bytes** (10 MiB + 100 slack), allocated once and
    memset before each chunk (`FUN_18002be40(0xa00064)`, `:19938`; memset per
    chunk `:19952`).
  - Chunk size = `0xA00000 / sector_size` **in sectors** (`lVar10 = 0xa00000 /
    iVar5`, `:19941`), i.e. the read covers 10 MiB of journal bytes per chunk.
  - **Sparse runs (LCN == −1) skipped entirely** (`if (lVar2 != -1)`, `:19944`).
  - Per chunk: device read of `min(remaining, chunk)` sectors at
    `lVar9 + unit*lVar2 + base` (`:19954–19959`), then the chunk is handed to
    `FUN_180019570(param_1, _Dst, iVar5 * lVar14)` at `:19962` — note the byte
    count passed is `sector_size × sectors_read`.
  - Read failure of any chunk aborts the whole walk (`if (iVar5 == 0) goto
    LAB_180019547`, `:19960`), as does the parser returning 0 (`:19963`).
  - Direction: **forward, run after run, chunk after chunk**
    (`lVar9 += chunk; lVar11 -= chunk`, `:19964–19965`); no reverse walk.
- Cross-check with prior sheet: REF-NTFS.md §7 said buffer 0xA00064 and chunk
  0xA00000/sector — **confirmed, no drift**, except it did not note the
  per-chunk memset (`:19952`) or the abort-on-failure semantics (`:19960`).

## 4. USN_RECORD_V2 layout as the reference parses it

Framing (`FUN_180019570`, `:19993–20051`):
- Record length is a **u32 at record+0** (`*puVar1`, `:20022`–`:20023`):
  - `> 0x200` → **stop the whole walk of this chunk** (break, `:20023`);
  - `== 0` → **skip 4 bytes** and continue (`sVar4 += 4`, `:20025`);
  - else advance by the length (`sVar4 = *puVar1 + sVar4`, `:20030`), tracking
    a validated boundary only when it stays ≤ the chunk size (`:20031–:20033`).
- A 1 MiB staging buffer (ctx qword +0xb, from the ctor) carries **leftover
  bytes across chunk boundaries**: the next chunk is prefaced by copying
  `(uint)(staged_end - staged_begin)`… i.e. `memcpy(remaining, chunk, _Size)`
  (`:20008–20018`), and after a partial record the tail is stashed
  (`memcpy(staging, chunk+iVar6, sVar4)`, `:20042`, only when `sVar4 <
  0x100000`, `:20041`).

Fields (`FUN_1800196d0`, `:20056–20127` — all offsets into the record):
- file reference (MFT ref) — **u64 @ +0x08** (`*(undefined8 *)(param_2 + 8)`
  stored to entry[0], `:20080`); its **low 48 bits** are the record number,
  and the **high 16 bits are rotated into a map key** for the directory map:
  `uVar2 << 0x10 | uVar2 >> 0x30` (`:20107`).
- parent reference — **u64 @ +0x10** (`*(undefined8 *)(param_2 + 0x10)`,
  `:20081`, entry[1]).
- timestamp — **u64 @ +0x20** (`local_res18[3] = *(undefined8 *)(param_2 +
  0x20)`, `:20083`).
- reason mask — **u32 @ +0x28** (`*(undefined4 *)(local_res18 + 2) = *(… +
  0x28)`, `:20082`; tested `& 0x200` at `:20098`).
- file attributes — **u32 @ +0x34** (`*(undefined4 *)(local_res18 + 4) =
  *(undefined4 *)(param_2 + 0x34)`, `:20079`; tested `& 0x10` at `:20104`).
- name length — **u16 @ +0x38** (`*(ushort *)(param_2 + 0x38)`, `:20088`,
  `:20093`; converted `>> 1` for char count).
- name — **UTF-16 buffer @ +0x3C** (`pWVar1 = (LPCWSTR)(param_2 + 0x3c)`,
  `:20077`), converted to a narrow string with
  `WideCharToMultiByte(0xfde9 UTF-8, …)` (`FUN_180006610`, `:4867`) with a
  `_`-fallback best-effort pass (`FUN_1800066f0`, `:4895`, flag 0x200) when the
  first conversion fails (`:20088–20094`); the converted length is stored at
  entry+0x30 (`*(undefined2 *)(local_res18 + 6) = local_res10`, `:20097`).
- Record-length, source-id, security-id fields beyond +0x0 are not consumed.
  (Standard USN_RECORD_V2 also carries +0x30 source id and +0x34 security id;
  the reference reads only the fields above.)

Drift check vs REF-NTFS.md §7: prior sheet said file ref +0x08, parent +0x10,
timestamp +0x20, reason +0x28, attrs +0x34, name len +0x38, name +0x3C —
**all confirmed**. It omitted the name-conversion detail (UTF-8 0xfde9 with
best-effort fallback) and the high-16 rotation at `:20107`.

## 5. The reason 0x200 filter — which records are kept

- Kept iff **(ctx+0x80 mode flag != 0) OR (reason u32 @ +0x28 & 0x200)**
  (`if ((*(char *)(param_1 + 0x80) != '\0') || ((*(uint *)(param_2 + 0x28) &
  0x200) != 0))`, `:20098`).
  - 0x200 = USN_REASON_FILE_DELETE. So in the default mode only
    **delete-reason records survive**; when the mode flag is set every record
    survives.
  - The mode flag provenance: in `FUN_180010c00` the USN context is the stack
    struct whose +0x80 byte is `local_58` — and the code sets
    **`local_58 = 1`** right after `FUN_180019a20` succeeds (`:12592`). In
    `FUN_180016440`'s embedded use the context is `param_1+0x52` of the
    quick-search object where no such write was decoded — the flag there stays
    at its constructor default (not written by `FUN_180018570`, which
    initializes up to qword +0x10) — i.e. **delete-filter mode**.
- Rejected records are freed (`free((void *)local_res18[5])`, `:20123`).
- Kept records are inserted into:
  - a **name→entry map** at ctx+0x30 keyed by the file reference **low 48**
    (`FUN_18001a170`/`FUN_18001a1c0` at `:20102–20103`), and
  - appended to the **entry vector** at ctx+0x40/+0x48 (`FUN_180001100` /
    `FUN_180013a20` at `:20115–20120`).
- Additionally, when **file attributes & 0x10** (directory) the entry is
  inserted into a **directory map at ctx+0x68** keyed by the file reference
  **rotated 16 bits left** (`uVar2 << 0x10 | uVar2 >> 0x30`, `:20107`;
  `FUN_1800151c0`/`FUN_1800144c0` at `:20108–20109`).
- NOTE the kept-entry contents: entry[0]=file ref, entry[1]=parent ref,
  entry[2](+0x10)=timestamp, +0x20=reason-word (u32, from +0x28), +0x28=
  attributes u32 (from +0x34), +0x30=converted-name length u16, entry[5]=
  converted name pointer (`:20079–20097`).

## 6. What is done with kept records (backfill of deleted/lost MFT refs)

Two distinct consumers:

**(a) Record-reference correction — `FUN_1800198a0` (`:20132–20185`)**
- Called with the USN ctx (`param_1` — e.g. `param_1+0x52` of the search
  object at `:17781` and `:18478`), a live `CNTFSFileProperties` object
  (`param_2`), and an in/out slot `param_3` holding the record's current
  MFT-reference value.
- Preconditions at `:20146–20148`: the props' name getter (vtable +0x10)
  returns non-null, the props' flag getter (vtable +0x68) has bit 0 set, and
  ctx+0x38 is non-null (the timestamp-ordered map exists).
- It walks the map by **timestamp key** (`param_2[0xb]` is the props'
  timestamp slot; tree-walk `:20149–20167`) to find the first node whose key
  ≥ the record's timestamp (floor search).
- Then byte-compares the node's stored name (`*(char **)(lVar4 + 0x28)`)
  against the props' name (`do { cVar1 = *pcVar8; … } while (cVar2 != '\0')`,
  `:20172–20177`) — an exact ANSI name match.
- On a **full match** and a differing file reference, the output slot is
  overwritten with the USN entry's file reference low-48:
  `uVar5 = *(ulonglong *)(lVar4 + 8) & 0xffffffffffff; … *param_3 = uVar5`
  (`:20178–20181`).
- So the correction semantics: **match key = exact name + timestamp floor
  (USN timestamp ≥ record timestamp); updated field = the MFT record-reference
  slot**, which callers then feed into `FUN_180016f10(param_1, plVar3[0xb],
  *puVar1, …)` (the tree-insert with corrected parent) at `:17785` and the
  record-reference holder at `:18482–18484` (`*(longlong *)(lVar1 + 0x10) =
  uVar12` when it was −1).

**(b) Synthetic nodes from USN entries — `FUN_180010c00` (`:12595–12637`)**
- After `FUN_1800193c0` parses the whole $J, the code walks the **directory
  map** entries (`plVar13` walk at `:12594–12662`) and for each entry with a
  name pointer (`puVar4[5] != 0`, `:12597`) builds a **new props object**
  (`FUN_180002f90`, `:12598`) copying from the USN entry:
  - three timestamp slots +0x25/+0x2d/+0x35 = entry[3] (`uVar5`, `:12603–12605`)
  - record reference = `uVar14` = entry[0] **low 48** (`uVar6 &
    0xffffffffffff`, `:12601`, stored `plVar12[0xb] = uVar14`, `:12612`)
  - sequence = entry[0] **high 16** (`(short)(uVar6 >> 0x30)`, `:12615`)
  - a +0x6a field = entry word at +0xe (`uVar2`, `:12602`, `:12616`)
  - flags +0x23 = **0x10** (directory) (`:12610`); visible marker +0x3d = 1
    (`:12611`)
  - **the name is installed via the virtual `(*plVar12+8)(plVar12, puVar4[5])`
    call** (`:12620`) — the USN-converted name becomes the node's name.
- Only entries with record number > 0xE are turned into nodes (`if (0xe <
  uVar14)`, `:12621`), and they are pushed into a per-partition result list
  (`FUN_180001100`/`FUN_180013520` at `:12628–12636`) with a type marker 2 at
  +0x6c (`:12627`).
- I.e. the directory map gives the tree **parent-directory nodes with names
  and timestamps for MFT records that no longer resolve** — the backfill.

Drift check vs REF-NTFS.md §7 consumer description: it said "name match +
timestamp ≤ record timestamp floor search… slot corrected to USN entry's file
reference (low 48)" — **confirmed** (`:20153–20181`), with the clarification
that the map key ordered is the USN entry timestamp and the search is a floor
(key ≥ record time). It did not document consumer (b) at all — that is new
here.

## 7. Cancellation / progress / bounds around the journal walk

- **No cancellation check exists inside the USN chain** — none of
  `FUN_180018740`/`FUN_180018a80`/`FUN_180018d80`/`FUN_1800190d0`/
  `FUN_1800193c0`/`FUN_180019570`/`FUN_1800196d0`/`FUN_180019a20`/
  `FUN_1800198a0` reads a cancel/progress callback. The MFT-phase cancel
  pattern (`controller cancel via vtable +0x10`, e.g. `:21148–21150`) has no
  counterpart here.
- **Bounds that do exist:**
  - chunk reads capped at 0xA00000 bytes per iteration (`:19941`,
    `:19954–19956`); run-level remaining length honored (`lVar13`, `:19946`,
    `:19966`);
  - record length > 0x200 stops the chunk walk (`:20023`);
  - zero-length record → 4-byte skip (`:20025`);
  - staging carry only when `sVar4 < 0x100000` (`:20041`);
  - ≤ 10 $DATA attributes scanned for $J (`:19888`, `:20302`);
  - $Extend name compare bounded at 8 (`:19732`); the index lookups are
    bounded by the index-entry iteration (`FUN_180046390`, `:55309–55320`).
  - `FUN_1800198a0`'s map walk is bounded by the tree structure only.
- **Progress reporting**: none — no counters surface anywhere in the chain.
- **The whole chain is sequential and fail-fast**: any device read failure or
  parser 0-return aborts the $J walk and frees the buffer (`:19960–19963`,
    `:19984–19987`), returning 1 (not an error) — the scan continues without
    USN data.

## Verification ledger vs REF-NTFS.md §7 (prior sheet)

| Prior-sheet claim | Status this session |
|---|---|
| $Extend via index lookup, L"$Extend" | Confirmed (`:19641–19644`) — prior sheet cited `FUN_180046320` as the lookup; actual direct worker is `FUN_180046390` (`:55280`), wrapped by `FUN_180046320` (`:55264`) — no material drift |
| $UsnJrnl via $INDEX_ROOT 0x90 + L"$UsnJrnl" | Confirmed (`:19733`, `:19761–19762`) |
| $J = non-resident $DATA, name "$J" (0x24/0x4A), len < 3 | Confirmed (`:19876–19880`, `:20290–20294`) |
| ≤ 10 $DATA attrs | Confirmed (`:19888`, `:20302`) |
| $J read: 0xA00064 buffer, 0xA00000/sector chunks, sparse skip | Confirmed (`:19938–19944`) |
| Framing: u32 len @ +0, > 0x200 stop, 0 → +4 | Confirmed (`:20023–20025`) |
| 1 MiB staging + carry | Confirmed (`:20008–20018`, `:20036–20046`) |
| Field offsets +0x08/+0x10/+0x20/+0x28/+0x34/+0x38/+0x3C | Confirmed (`:20079–20083`, `:20088`) |
| reason 0x200 filter, attrs & 0x10 dir map | Confirmed (`:20098`, `:20104`) |
| ctx+0x80 all-records mode, enabler untraced | **Partially resolved**: enabler found for the `FUN_180010c00` path (`local_58 = 1` at `:12592`, stack alias of ctx+0x80) — see §5 |
| Consumer FUN_1800198a0 name+timestamp match, ref low-48 correction | Confirmed (`:20146–20181`); callers `:17781`, `:18478` |
| Orchestration FUN_180018740 at :757 | Confirmed; second orchestration `FUN_180010c00` at `:12589–12593` documented here (prior sheet omitted it) |
| "$Extend" 8-byte compare at :19730 | Confirmed (`:19728–19732`) |

## Open questions — corpus does not document

1. **ctx+0x80 enabler in the `FUN_180016440`/complete-scan path** — the quick
   object's embedded ctx (`param_1+0x52`) never gets an explicit `= 1` write in
   the decoded functions; whether some undiscovered caller sets it (making the
   complete scan keep all USN records) is unresolved. Only the `FUN_180010c00`
   stack-context enabler (`local_58 = 1`) is proven.
2. **Timestamp floor key identity in FUN_1800198a0** — the map's ordering key
   is the USN entry timestamp slot, but which timestamp (record vs map node)
   bounds "≤" vs "≥" at the tree walk (`:20153–20167`) is a Ghidra-local
   reading; the exact comparison direction is not line-certain.
3. **$UsnJrnl:$J id-vs-max/max stream selection** — only $J is consumed; $Max
   (the second named stream NTFS journals also define) is never referenced
   anywhere in the corpus.
4. **The +0x6a field copied into synthetic nodes** (`:12616`) — its semantic
   identity (cache code? source id?) is not documented.
5. **Whether the complete scan ever sets the all-records mode deliberately** —
   no UI/controller wiring for that flag was found in NTFSSearchDLL; DRWUI
   side not examined for it this session.
6. **Journal-walk cancellation** — no cancel hook exists (verified absent), but
   whether callers cancel around the whole chain at a coarser granularity is
   not documented.
7. **`FUN_180044e60` internals** — the run-reader constructor's exact
   buffering/VCN math was not opened this session; its contract (attach at
   `FUN_180003250`, iterate via `FUN_1800340b0`) is what the chain relies on.
