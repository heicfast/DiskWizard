# REF-DEEP-SCAN — deep scan (lost MFT / orphaned-record walk) + $UsnJrnl surfaces

Date: 2026-12-02. Scope: the **corpus's own** deep-scan code evidence for DiskWizard's Rust port —
(1) the PartitionRecoveryD.mo lost-partition block-parse layer, (2) the NTFSSearchDLL engine's
deep/complete pass (raw-sector orphaned-record sweep), (3) the DRWUI deep-scan trigger and the
"Reconstructed" result groups, (4) $UsnJrnl record layout + consumption with decompile addresses,
(5) $LogFile evidence.

Citation keys (line numbers are the decompile's own `:line` prefixes):
- `[PRD]` = `re-workspace/reversed/ghidra-mo/PartitionRecoveryD_decompiled.c` (28,463 lines / 1,571 fns)
- `[SD]`  = `re-workspace/reversed/ghidra-searchdll/NTFSSearchDLL_decompiled.c` (62,394 lines / 1,931 fns)
- `[DU]`  = `re-workspace/reversed/ghidra-drwui/DRWUI_decompiled.c`
- Doc cites = `re-workspace/artifacts/<path>`.

**Non-duplication statement**: REF-NTFS-DEEP.md covers the *third-party* references
(ntfs-recover `scanner.rs:314-358`, mft-rescue fixup-required filter) — NOT repeated here. This
sheet adds only corpus-internal code. REF-NTFS.md (engine quick-scan, fixup chain §2, deleted
viability §6, USN v1 §7, orphans §8) is cross-referenced, not restated; where this session went
deeper or found a correction, it is flagged inline.

---

## PART 1 — Deep scan

### 1.1 Layer split (who "deep scans" what)

- **PartitionRecoveryD.mo** = the *lost partition* layer: raw-sector walk for filesystem roots
  (boot sectors) on disks with damaged partition tables, claiming **lost partitions**.
  (`artifacts/MOM-modules/PartitionRecoveryD.md` — role; class census below.)
- **NTFSSearchDLL** = the *engine* deep pass: given a (found) volume, walk raw sectors for
  **orphaned MFT records / index blocks** (lost MFT / lost files), run at the complete
  controller level (`artifacts/SearchDLL/ntfs-engine--deep-dive.md` §5).
- **DRWUI** = triggers the deep phase after quick completes and buckets results
  (REF-SCAN.md §2.2–2.4 — cross-ref).

### 1.2 PartitionRecoveryD.mo — the four scan levels and the generator-set registry

**Registry**: a process-global map level→factory-thunk, `DAT_18003c1e8` (singleton init
`FUN_18000d1e0 @ [PRD] :7957`), filled by `FUN_18000d3b0(registry, level, factory) @ :7919-7945`
(calls `FUN_18000ea10` to store; inserts only when the key is absent). Four registrations exist:

| level | generator-set class | registration site | factory thunk addr |
|---|---|---|---|
| 1 | CGeneratorSetRegSearch | `FUN_18000b300 @ :6577-6585` (static-init call at `:5`) | 0x18000b200 |
| 2 | CGeneratorSetFastSearch | `:8746-8747` | 0x18000f270 |
| 3 | CGeneratorSetFast1MSearch | `:8690-8691` | 0x18000f0a0 |
| 4 | **CGeneratorSetCompleteSearch** | `FUN_18000b090 @ :6482-6490` | 0x18000afa0 |

(The thunk bodies sit in Ghidra gaps — e.g. 0x18000afa0 lies between `FUN_18000af20` :6440 and the
`CGeneratorSetCompleteSearch` ctor `FUN_18000b050 @ :6471-6477`. Level = scan-depth index, 4 = deepest.)

**Instantiation by level**: engine driver `FUN_180022b40 @ [PRD] :21044` reads the scan level from
engine field **+0x3c** and calls `FUN_18000d240(registry, &set, *(int*)(engine+0x3c), start, end)
@ :7869-7914`, which looks the level up and invokes the factory `(entry+8)(&obj, start, end)`.

**Per-level generator composition** (dispatch in `FUN_180022430 @ :20860-20901`, gated by
engine+0x3c; all compose into the set via vtable +0x18 "add generator"):

- **Level 1 — RegSearch** (`FUN_1800214c0 @ :20431-20459`): one generator
  `FUN_18000f390 @ :8767` = **CLocationGenFromReg** (vftable `:8774`) — known locations from the
  registry/config (module strings `lostpart.dat` / `partinfo.dat`, `artifacts/MOM-modules/PartitionRecoveryD.md`
  "Notable string evidence").
- **Level 2 — FastSearch** (`FUN_1800215e0 @ :20464-20606`):
  - 2 × **CLocationGenDependOnGeomotry** (`FUN_18000ec90 @ :8533-8543`, vftable `:8537`) with
    hard-coded CHS geometries built by `FUN_1800026c00(&geom, heads, spt)`: **(0xff, 0x3f)** =
    255 heads/63 spt and **(0xf0, 0x3f)** = 240/63 (`:20514-20515`);
  - 2 × **CLocationGenOneByOneWithinSingleCylinder** (`FUN_180010d40 @ :9718-9728`, vftable `:9723`)
    with the same two geometries (`:20536-20555`);
  - 1 × **CLocationGenAbnormal** (`FUN_18000cec0 @ :7731-7763`, vftable `:7746`) — fixed probe
    offsets **{6, 0x22, 0x80, 0x100, 0x800, 0x10800}** (`:7749-7760`);
  - if start < **0x1001**: 1 × **CLocationGenOneByOne** over `[start, min(end, 0x1001)]`
    (`FUN_180010bc0 @ :9647-9654`, `:20566-20581`);
  - 1 × CLocationGenDependOnGeomotry with the **device's real geometry** (spt = vtable +0x38,
    heads = vtable +0x30 call, `:20582-20600`).
- **Level 3 — Fast1MSearch** (`FUN_180021b80 @ :20611-20666`): geometry `(1, 0x100000/sector_size)`
  (`:20639`) — "cylinders" of 1 MiB — one DependOnGeomotry + one WithinSingleCylinder at that granularity.
- **Level 4 — CompleteSearch** (`FUN_180021d70 @ :20671-20699`): requires device sector-size
  (vtable +0x40) non-zero (`:20685`), then **ONE generator: CLocationGenOneByOne over the full
  [start, end] range** (`:20687-20692`). The dispatch also sets the progress step **0x4000** for
  level 4 (`FUN_180022430 @ :20894-20897`).

**Generator strides** (next-location methods):
- CLocationGenOneByOne `FUN_180010c60 @ :9676-9689`: `next = base(+0x8) + i(+0x18)`, `i++`, fail
  (−1) when `> limit(+0x10)` — **stride = 1 unit (a sector)**.
- CLocationGenDependOnGeomotry `FUN_18000ed90 @ :8561-8580`: CHS walk —
  `next = cylinder(+0x20) × cylinder_size + head(+0x30) × spt(+0x1c)`; head++ rolls cylinder when
  parity wraps (`:8570-8575`); cylinder size = heads × spt in sectors (ctor `:8540` — **255×63 =
  0x3EC1 = 16065 sectors = one "cylinder"**).
- CLocationGenOneByOneWithinSingleCylinder `FUN_180010e10 @ :9745-9759` + bounds init
  `FUN_180010ec0 @ :9775-9789`: iterates units inside one geometry-cylinder block.

So the **raw-sector block-parse semantics of the .mo deep scan**: at level 4, every sector unit of
the range is offered to a *parser set*; at levels 1–3 only geometry-strided / registry /
head-of-disk locations are offered.

### 1.3 PartitionRecoveryD.mo — parser sets and the per-unit parse loop

**Parser-set composition** (each parser added via `FUN_180016c80 @ [PRD] :13520`):
- **CBlockParseWin32** ctor `FUN_180001c50 @ :651-695` registers:
  1. `FUN_1800061d0 @ :3524-3530` = **CFatxBlockParser** (vftable `:3528`) — the FAT-family parser
     (internal CFAT12Table/CFAT16Table/CFAT32Table + IRealFATTable classes, vftables `:2990/:3087/:3271/:3469`);
  2. `FUN_180010f90 @ :9807-9813` = **CNTFSBlockParser** (vftable `:9811`);
  3. `FUN_180001e60 @ :728-734` = **CExFatBlockParser** (vftable `:732`);
  4. `FUN_180001e20 @ :717-723` = **BitlockerParser** (vftable `:721`).
- **CBlockParserLinux** ctor `FUN_180001b40 @ :599-616` registers:
  `FUN_180002b00 @ :1219-1226` = **CExtXBlockParser** (vftable `:1223`).
- Parser-set plumbing classes: IBlockparserSet `:7653`, CParserSetGeneralImpl `:13436`.

**The per-unit parse loop — `FUN_180021080 @ [PRD] :20330-20426`** (this is the block-parse core):
```
while (3 < unitCount):
    ok = parserSet->vt[+8](parserSet, block@unitOffset, unitIndex, &result, deviceReader)   // :20369
    if ok == 0:
        1. sector-size consistency gate: claimed field (FUN_180024b60(result)) must equal the
           device sector size (vt[0x28]) → else error -6                                // :20371-20377
        2. if engine+0xd8 == 0: claimed start+length must be ≤ 0x100000000 (4 GiB)        // :20379-20385
        3. if engine+0xd0 == 0 or claimed end ≤ engine+0xd0:                              // :20386-20388
             - levels 1|2: schedule CLocationGenOneByOne over [claimedStart, claimedStart +
               claimedLen + 0x3EC1] into the generator set (one full 255×63 "cylinder" past
               the end — the follow-up one-by-one sweep of a found partition)             // :20389-20405
             - parserSet->vt[+0x10](... , result) — commit/publish                        // :20406-20408
             - FUN_180020a60(engine, result) — claim the found partition into results      // :20409
    progress: every 100th unit (global DAT_18003cb08 % 100 == 0) → FUN_1800208c0(engine, idx) // :20411-20414
    advance ONE sector: unitIndex++, blockOffset += sectorSize                            // :20415-20420
```
**Claim/emit driver** `FUN_180022850 @ :20960-20993` (level 0 re-scan) → `FUN_180021e90 @ :20704-20854`:
reads the current partition list (`FUN_180023280`), for each pending candidate reads **4 sectors**
(`local_c8 = 1 + 3`, device read `:20778`) at the candidate location, runs `FUN_180021080`
(`:20787`), then **de-duplicates against the existing partition table**: entries equal when
`{+0x28, +0x30, +0x08}` (start/size/type) all match (`:20825-20833`); non-duplicates flip a
"changed" flag that resets the engine's found counters (`:20848-20851`).

### 1.4 PartitionRecoveryD.mo — CNTFSBlockParser: MFT-record candidate gating

**Parse entry** `FUN_180011150 @ [PRD] :9880-9914`: wrap the 512-byte candidate boot sector
(`FUN_180011980` ctor = memset 0x200, `FUN_1800119c0` = copy if `FUN_180011bf0` passes the
**"NTFS    " OEM memcmp at +3** — memcmp sites `:10346`, `:10365`, buffer+3 via stack layout
`:10338-10344`); then `FUN_180011260` (backup-boot cross-check) and, if that fails,
`FUN_180011560` (MFT-region validation). Result publishing variant `FUN_180011010 @ :9835-9875`
publishes internal FS id **4** + geometry/serial fields into the result object
(`FUN_180001a20(param_4,4)` `:9856`).

**Boot-sector BPB getters** (direct offsets into the 512-byte boot block):
| getter | offset | field |
|---|---|---|
| `FUN_180011880 @ :10144` | +0x0B (u16) | bytes per sector |
| `FUN_180011b90 @ :10306` | +0x0D (u8) | sectors per cluster |
| `FUN_180011bb0 @ :10315` | +0x28 (u64) | total volume sectors |
| `FUN_180011b10 @ :10278` | +0x30 (u64) | **$MFT LCN** |
| `FUN_180011b30 @ :10287` | +0x38 (u64) | **$MFTMirr LCN** |
| `FUN_180011a10 @ :10231` | +0x40 (s8) | clusters per MFT record: 0 → **0x400** (1024) default; high bit → power-of-two exponent |
| `FUN_180011bd0 @ :10324` | +0x48 (u64) | volume id (used only in the equality compare) |

(Field-name caveat: `+0x0B/+0x0D/+0x40` and the `+0x30/+0x38` **$MFT/$MFTMirr** identities are
proven by usage — `FUN_180011560`'s read offsets `field × spc + base` and its fallback
(`:10052-10054`, `:10064-10067`); `+0x28`/`+0x48` identities are usage-derived from the
backup-boot compare (`param_3 − field` = backup location, `:9945-9947`) — the BPB layout matches
the ntfs-3g boot-sector offsets, but the corpus itself names no fields.)

**Backup-boot validation** `FUN_180011260 @ :9921-9985`: reads 8 sectors (0x1000 buffer
`local_1018[4096]`, `:9936-9949`) at offset `param_3 − u64@+0x28` (i.e. measured back from the
range end by the volume-sector count), re-checks "NTFS    " on it (`FUN_180011e30`), re-wraps it
and requires **three BPB fields equal** between primary and backup: `+0x28` (`FUN_180011bb0`,
`:9956`), `+0x48` (`FUN_180011bd0`, `:9959`), `+0x30` (`FUN_180011b10`, `:9962`), and the
`+0x28` field non-zero (`:9963-9964`).

**MFT-region validation** `FUN_180011560 @ :10023-10080` — the volume-root candidate gate:
1. record size = `FUN_180011a10(boot)`; buffer of `4 × recordSize`; byte offset =
   **$MFT LCN (+0x30) × sectors-per-cluster (+0x0D) + base** (`:10052-10054`); read
   `4×recordSize/sectorSize` sectors (`:10056-10061`).
2. `FUN_180011440 @ :9990-10018` — **all first 4 MFT records must pass the full record gate**
   (`FUN_180014610(buffer + i×recordSize, recordSize)`, `:10013`), then per-record identity:
   record 0 = **$MFT** (`FUN_180015060 → FUN_1800120e0 @ :10505`), 1 = **$MFTMirr**
   (`FUN_1800150a0 → FUN_180012110 @ :10515`), 2 = **$LogFile** (`FUN_1800150e0 → FUN_180012140 @ :10525`),
   3 = **$Volume** (`FUN_1800151e0 → FUN_1800121d0 @ :10555`) — each via `FUN_1800122e0 @ :10590-10600`
   → `FUN_180012340 @ :10605-10650`: requires **$STANDARD_INFORMATION (type 0x10) flags &4 (hidden)
   AND &2 (system)** (`:10621-10625`) plus **$FILE_NAME (type 0x30) name equal** (`FUN_180015e50`,
   `:10632`).
3. On failure, **fallback read at $MFTMirr LCN (+0x38) × spc + base** and re-run
   `FUN_180011440` (`:10064-10073`).

**MFT-record validation pipeline** `FUN_180014610 @ :12005-12031`:
```
plausibility FUN_180016560(rec, size)     // :12012 — "FILE" magic + USA-count bounds (below)
→ fixup verify + de-fixup FUN_180014750   // :12017
→ attribute-walk validation FUN_180014870  // :12018 — walk from +0x14, terminate on type −1/0,
                                           //   attr-validate FUN_1800155c0, extra check when
                                           //   attr type == 0x30 ($FILE_NAME): FUN_180015dc0
→ re-stamp fixup FUN_1800146a0             // :12025 — restores on-disk layout
```
**Fixup trio** (same semantics as the engine's chain in REF-NTFS.md §2 — this is the .mo twin):
- `FUN_1800147f0 @ :12082-12100` **verify**: for i in [0, USAcount−1): u16 at
  `rec + u16@+0x04 (USA offset)` must equal the tail u16 at `rec − 2 + (i+1)×0x200` (`:12095-12096`).
- `FUN_180014750 @ :12055-12077` **de-fixup**: verify, then `tail_i := u16 at rec + USAoff + 2 + i×2`
  (`:12068-12073`).
- `FUN_1800146a0 @ :12036-12050` **re-stamp**: `USA[i+1] := tail_i` then `tail_i := USA[0]` (`:12042-12048`).

**Header plausibility gates**:
- `FUN_180016560 @ :13253-13287`: `*rec == 0x454C4946 ("FILE")` (`:13260`); if u16@+0x06 (USA
  count) < 0x11: bounds-check the byte offset `param_2/512 < USAcount − 1` (`:13262-13263`) —
  sector-offset-within-record vs record-size-in-sectors; other branches read u16@+0x04 high byte
  (decompiler noise; failure encodings). Non-"FILE" → returns `rec & ~0xFF` (fail).
- `FUN_180014c60 @ :12220-12234`: **USA offset (u16@+0x04) ≥ 0x30 AND u16@+0x2A == 0** → valid
  (the XP-header padding must be zero).
- Record wrapper ctor `FUN_180014dd0 @ :12275-12308` (size, buffer, copy-flag): runs the full
  `FUN_180014610` gate; on success verify (`FUN_1800147f0`) + de-fixup (`FUN_180014750`) and sets
  a "fixup applied" flag @ wrapper+0x11 (`:12300-12303`).

**Record-header field getters** (MFT record header layout as consumed): attr offset +0x14
(`FUN_180014a00 @ :12158`), bytes-in-use +0x18 (`FUN_180014a30 @ :12167`), bytes-allocated +0x1C
(`FUN_1800149d0 @ :12149`), LSN +0x08 (`FUN_180014a60 @ :12176`), in-use bit `+0x16 & 1`
(`FUN_180014cd0 @ :12248`), base-record ref +0x20 (`FUN_180014d50 @ :12257`, low-48 mask
`FUN_180014d90 @ :12266`), MFT record index +0x2C (`FUN_180014ca0 @ :12239`). Attribute walk:
`FUN_180014b50 @ :12185` (find attr by type/index; type getter `FUN_180015660 @ :12614`,
length getter `FUN_180015640 @ :12623`; terminator = type −1 or 0, `:12198`). **Metafile name
table** = 15 entries (`FUN_180012200 @ :10565-10585`). **$MFT data-run parse**
`FUN_180012610 @ :10749-10783`: per-run header byte low nibble = length-field size, accumulated
LCN offset, entries `{−1, prevLCN, runLength}` pushed via `FUN_180014390` (decompiler shows the
high-nibble offset-width memcpy collapsed to 0 — flagged as noise, gap G3).

**Sibling parsers (validation gates, for completeness)**:
- FAT-family classifier `FUN_180004610 @ :2516-2608`: boot block must have 0x55AA at 0x1FE
  (`FUN_180004100 @ :2234-2246`), non-zero geometry; data-area thresholds **< 0xFF5 → FAT12,
  < 0xFFF5 → FAT16, < 0xFFFFFF0 → FAT32** (`:2547/:2564/:2581`); signature probes
  `FUN_1800048f0 @ :2613`, `FUN_180004a40 @ :2650`, `FUN_180004b70 @ :2685` (**"FAT32   "
  memcmp at +0x52**, `:2692`); **BitLocker-marked boot → type 0xB** when the "-FVE-FS-" pattern
  matches (`FUN_180004ce0 @ :2731`, signature bytes at `:2778-2809`, memcmps at `:2817/:2820`).
- exFAT `FUN_180002270 @ :872-904`: "EXFAT" at +3, 0x55AA@0x1FE, non-zero fields (+0x50/+0x54/
  +0x5C/+0x60/+0x48), heap-geometry inequalities (cluster-heap ≤ volume, FAT start+len within
  heap, shift checks) — the CExFatBlockParser parse (`FUN_180001f50 @ :775-813` publishes type 8).

### 1.5 NTFSSearchDLL — the engine deep pass (orphaned-record sweep)

Prior sheets: quick = MFT walk (REF-NTFS.md §1/§6; ntfs-engine--deep-dive.md §3). The deep pass
surface decoded this session:

**(a) Raw-sector scan — `FUN_18000c890 @ [SD] :9452-9709`** (raw-anchor scan; REF-NTFS.md §7c
noted it — mechanics now decoded):
- Clamps end to engine+0x11c (`:9500-9502`); reads a chunk via device vt+8 at
  `engine+0x120 + engine+0xc0` (`:9507-9509`); walks the buffer sector-by-sector.
- **Stride**: for a sector whose first qword is 0 → skip 0x200 (one sector) (`:9522-9526`).
  Otherwise, if a **volume bitmap** (param_4) is supplied and the bit test `FUN_18002c2e0(bitmap,
  sector)` says allocated (or the secondary map at bitmap[0xC] vtable+0x20 claims it), and the
  cursor is **cluster-aligned** (`sector % clusterSize == 0`) → advance a whole **cluster**
  (`uVar13 = clusterSize × sectorSize`, `:9684-9693`); else advance one sector (`:9690-9696`).
  I.e. the sweep inspects **free space at sector granularity and jumps in-use clusters**.
- **Candidate window**: `remaining = start − cur + count` clamped to **≤ 0x10 sectors**
  (`:9532-9536`), window = remaining × sectorSize (≤ 0x2000 bytes). Special pre-pattern
  `bVar3` (`:9537-9542`): previous-hit window from engine+0x800 with `sector − lastEnd == 8`,
  window > 0x1FF, and `*p == −1 && p[0x3F] == −1` (0xFF… filler).
- After `FUN_18003f6d0(sector)` (`:9543`) fails: dispatch the window to the record-claim path
  **`FUN_18000b4c0(engine, sector, buffer, windowLen)`** (`:9547`); if it claims 0 records, fall
  back to the **"RCRD" ($LogFile record-page) probe**: `FUN_1800469e0` (small windows) or
  `FUN_180046980` = magic **0x44524352 "RCRD"** (`FUN_180046850 @ :55454-55458`) + validation
  `FUN_1800467a0` (`:9550-9554`); RCRD fixup-apply exists at `FUN_1800468a0 @ :55463-55486`
  (8 tails from USA at u16@+4). Any hit (claim, RCRD, or bVar3) updates the **last-found tracking
  window** in the 0x28-byte region entry at engine+0x800 (fields −0x10/−0x18/−0x20/−0x28:
  `:9556-9572`) and stamps `engine+0x3E8(=2000)`/`+0x838` with the hit sector.
- **$LogFile restart-page recognition** (`:9580-9590`): `*p == 0x52545352 ("RSTR")` AND
  `p[0x12] == 0x5300460054004E` (wide "NTFS" at +0x90) AND an 8-element u16 pattern: shorts at
  `+0x1FE + i×0x100` (i<8) must all equal the u16 at `+0x1E` (`:9584-9590`). Hits append the
  sector to a $LogFile-location std::list (8-byte nodes, cap **< 500000** entries, `:9622-9641`)
  — the anchor used because $LogFile physically follows $MFT.
- A `$STANDARD_INFORMATION` string-pattern loop at `:9653-9682` feeds `FUN_18002bd60` diagnostics
  (logging noise, not a gate).

**(b) Orphaned-record claim — `FUN_18000b4c0 @ [SD] :8586-8790`**:
- **8-sector staging**: globals `DAT_180086d68` (pending flag), `DAT_180086d70` (0x1000 staging),
  `DAT_180086040` (sector), `DAT_180086d58` (sector-in-window). First hit: window < 0x1000 and
  **`FUN_1800456f0(buf)`: first u32 == 0x58444E49 ("INDX")** (`:8627-8634`, magic `@ :54786-54790`)
  → stage. Continuation: next sector must be **contiguous** (`param_2 == stagedSector + offset`)
  and complete **8 sectors** (`8 − offset ≤ window/512`) → the 0x1000 block is assembled
  (`:8637-8648`). Reset the globals after (`:8646-8648`).
- **Fixup pipeline on the 8-sector block**: `FUN_180045d60(buf, size, 1) @ :55015-55039` =
  plausibility (`FUN_180045510`) → fixup-apply `FUN_180045720 @ :54795-54818` (tails := USA[i+1],
  bounds-gated) → **index-entry walk** `FUN_180045990 @ :54871-54906+` (walks entries from the
  INDX first-entry offset: entry length via `FUN_180045690`, per-entry flags `u16@+0xC & 2`,
  `u16@+0xC == 1`/`u16@+8 == 0` terminators, name check `FUN_180045b50`, and **file-reference
  equality including the sequence half**: `(ref & 0xFFFFFFFFFFFF) == (entry+0x10 low-48) AND
  ref >> 0x30 == entry+0x10 >> 0x30`) → re-stamp `FUN_1800458a0 @ :54847-54866`.
- **Record gate**: `FUN_180045cb0(buf) != 5` (`:8653-8654`) — the block's referenced file
  record number (u64 at `block + entryOffset + 0x10`, low-48 = `FUN_180045cb0 @ :54982-54990`;
  high 16 = sequence, `FUN_180045c40 @ :54969-54977`; u64 at `+0x18` = parent ref,
  `FUN_180045bd0 @ :54949-54964`) must not be 5.
- **Found-entry build** (`:8655-8675`, 0x30-byte entry): `[0]` = sector, `[3]` = file ref
  (low-48 from `FUN_180045cb0`), `+0x1E` = sequence (`FUN_180045c40`), `[1]`/`[2]` =
  `FUN_180045d20`/`FUN_180045d40`, `[4]` = parent ref (`FUN_180045bd0`), `[5]` =
  `FUN_1800456c0` (u32@+0x1C).
- **Claim**: descend the engine+0x150 tree keyed by the entry's record number (`:8689-8710`);
  for matching extent-map entries (`:8714-8720` — the entry's run list translates the sector:
  `translated = runBase + (sector − runStart)`), gates: translated ≠ −1; **not already claimed**
  (`FUN_180022f00(engine+0x888, extentEntry)` `:8722`); sequence match
  (`entry+0x1E == extent+0x38`, `:8723`); `extent+0x40 ≤ entry[4]` and byte `extent+0x3A == 0`
  (`:8724`); **`0x27 < extent key`** (`:8725`). Then read the full record
  `FUN_180021d00(sector, translated, u32@extent+0x28, 0x20, …)` (`:8726-8729`), validate
  `FUN_18000b3a0` (`:8731`); under critical section engine+0x7A8, cluster-alignment gates
  (`rec+0x9C != 0x20` OR `rec+0xC != 0 AND rec[2] % rec+0xC == 0`, `:8738-8743`) →
  **insert into the found-MFT-region set (engine+0x140, `FUN_180043f60 @ :8745`) and emit to the
  results list (engine+0x878, `FUN_180003ed0 @ :8753`)**.
- Sibling claim path `FUN_18000c390 @ :9202+` with the same read/claim shape at `:8887-8893`.

**(c) Deep-phase finalize — `FUN_18000a040 @ [SD] :7602-7791`** (no direct caller = interface
method; runs after the sweep): builds a synthetic MFT-region entry (0x1A8 object,
`FUN_180039390`), applies the same 0x20/cluster-alignment gates and **inserts it into the
engine+0x140 set + emits it** (`:7638-7698`); post-processes each region (worker registration
`FUN_180014170` `:7723`, cross-check vs the +0x878 list `:7724-7738`, adjacency/merge markers on
neighboring regions `:7740-7776`); finalizes the claimed-set (`FUN_180022130 @ :7778`,
`FUN_180022910 @ :7779`); **then runs `FUN_180010c00` (the deep USN injection, §2.5) at
`:7781`**; frees the scan buffer (`:7782-7784`).

This **partially resolves REF-NTFS.md gap #4** (per-phase dispatch): USN-for-found-regions
(FUN_180010c00) runs at deep-phase finalize (`:7781`), NOT at controller open; the open-time USN
chain is the live-volume one (§2.1 below). The vtable slot that invokes FUN_18000c890 /
FUN_18000a040 is not visible in the decompile (both have zero direct callers) — invoked through
the ICompleteFileSystemSearchController interface (GAP G2).

### 1.6 DRWUI — deep-scan trigger and result groups

- **Trigger** (cross-ref, not re-derived): quick completion → deep start; ground truth
  `CDoScanPartition::ScanThread:364 → ScanThread type=1 (deep)` after `type=0` quick —
  REF-SCAN.md §2.2/§3.3 (its citations: vendor QA logs + ui-wiring captures under
  `re-workspace/raw-evidence/`). Engine factories: FS-code 3 → `DWCreateNTFSQuickSearcher`
  (DRWUI `FUN_140577d40`), complete set `FUN_140580720` (`artifacts/SearchDLL/ntfs-engine--deep-dive.md`
  §10; `artifacts/SearchDLL/engine-matrix--factory-contract-verification.md`).
- **Result groups** (type getter `FUN_14008b040(node)`): the path builder at `[DU] :320978-321012`
  branches on the type: **type 7 → "Reconstructed"** prefix (`:320990-320997`), **type 0x18 →
  "File Path Lost"** prefix (`:320999-321006`), type 0 → `"...\%s\%s"`, else `%s\%s`; the built
  path goes into a 5000-cap ring list at `+0x1D0` (`:321014-321034`).
- **Category-path builder** `FUN_1403c6fc0 @ [DU] :642755-642822`: deleted files (classifier
  `FUN_1400d3ee0 == 1`) → "Lost Files" + … + **type 7 → "Reconstructed" segment (`:642785-642787`),
  type 6 → "Tags Extracted" (`:642789-642791`)**; existing (`== 0`) → type 4 "Existing Files",
  type 0 → "Lost Files"/"Deleted" (`:642794-642808`).
- **Group-label slots** `FUN_1403940a0 @ :611612-611646`: fixed labels "Reconstructed" (slot
  +0x268), "File Path Lost" (+0x2A8), plus classification 2 = "Desktop", 3 = "Recycle Bin",
  7 (+ drive-name search) = "Lost Partition", "Local Disk"/"USB Drive" (`:611618-611643`).
- What lands in "Reconstructed": RAW-carved regrouped results (REF-SCAN.md §2.4 — cross-ref);
  the orphaned-MFT/lost-path records land under "File Path Lost" (REF-NTFS.md §8 — engine-side
  synthetic root "File Path Lost" `FUN_180037ea0`). The deep-pass USN-injected synthetic nodes
  (§2.5) get parent = USN parent-ref (node fields `:12624-12627`) — their UI group assignment is
  not separately decoded (GAP G5).

---

## PART 2 — $UsnJrnl (USN journal)

REF-NTFS.md §7 documented the v1 chain; this section goes deeper with exact field reads and two
refinements (§2.8).

### 2.1 When it runs (two distinct consumption paths)

1. **Controller open (live/quick volume)**: `FUN_180001650 @ [SD] :402-781` calls the USN
   orchestration `FUN_180018740(engine+0x318, reader, volName, unit, base)` at `:757`, then —
   if the USN ctx's $J run object (ctx+0x330 = ctx+0x18 field) is set — **reads the journal
   immediately**: `FUN_1800193c0(engine+0x318)` at `:759-761`.
2. **Deep-phase finalize (found MFT regions)**: `FUN_180010c00 @ :12547` (called from
   `FUN_18000a040 @ :7781`) — per found region: open a fresh USN ctx
   (`FUN_180018570 @ :12588`, `FUN_180019a20 @ :12589`, **`FUN_1800193c0 @ :12593`**) and inject
   the journal entries as synthetic result nodes (§2.5).

### 2.2 Location chain

`FUN_180018740 @ [SD] :19422-19563`: builds an MFT record-reader over the first 0x14 records;
reads the **$Root record (record #5)** — offset `0x1400` when sector size == 0x200 else
`sectorSize × 5` (`:19477-19485`), fixup'd via `FUN_180041bb0(rec, 0x400)` (`:19486`) — then
`FUN_180018a80 @ :19568` locates **$Extend** via $Root's index, walks $Extend's index entries
(`:19490-19512`), computes the child byte offset (`unit × entryStart + (ref − acc) × 2`,
`:19497-19498`), and calls `FUN_180018d80 @ :19668` (locate **$UsnJrnl** — the 2-sector index-block
read + "$UsnJrnl" name lookup per REF-NTFS.md §7) and `FUN_1800190d0 @ :19524/:19805` (open $J).

### 2.3 $J stream open — `FUN_1800190d0 @ [SD] :19805-19908`

- Reads 2 sectors (0x2000 buffer) of the $UsnJrnl record (`:19839-19843`), wraps it
  (`FUN_180042ef0`/`FUN_1800431d0 @ :19845-19847`), builds props (`FUN_180006db0 @ :19853`).
- `strcmp(props->name, "$UsnJrnl") == 0` gate (`:19868`).
- Iterates **up to 10** $DATA (type 0x80) attributes (`:19872-19888`): for **non-resident**
  (`FUN_180045400 @ :19875`) ones whose name is **"$J"** — name length < 3 AND `name[0] == 0x24
  ('$')` AND `name[1] == 0x4A ('J')` (`:19878-19880`) — builds the runlist reader
  (`FUN_180044e60 @ :19883`) and stores it in the ctx (`ctx+0x18`, `:19895`).
- **Only the "$J" stream is opened — no "$Max" reference exists anywhere in the engine decompile
  (grep `$Max` = 0 hits).** UNRESOLVED — the corpus never mentions $Max / the change-journal
  metadata stream.

### 2.4 $J read + record framing

- **$J read** `FUN_1800193c0 @ :19913-19988`: buffer **0xA00064** bytes (`:19938`), chunk =
  **0xA00000 / sectorSize** units (`:19941`); per run (`FUN_1800340b0` iterator `:19937`):
  **sparse runs (LCN −1) skipped** (`:19943-19944`); per chunk: device read (`:19957-19959`) →
  parse `FUN_180019570(ctx, buf, len)` (`:19962`); run iterator advance `:19969-19981`.
- **Framing** `FUN_180019570 @ :19993-20051`: staging = **0x100000 (1 MiB)** buffer at ctx+0x58
  with carry length at ctx+0x60 (leftover appended first, `:20008-20018`). Record walk
  (`:20020-20035`): **record length = u32 @ +0x00; > 0x200 (512) → STOP the entire walk**
  (`:20023`); **== 0 → skip 4 bytes** (`:20024-20027`); else parse one record
  (`FUN_1800196d0 @ :20029`) and advance by the length. Trailing partial (< 0x100000) copied to
  staging (`:20038-20046`).

### 2.5 USN record layout — exactly the fields the corpus reads

`FUN_1800196d0 @ [SD] :20056-20127` builds a 0x38-byte internal entry from the raw USN record
(`param_2`); these are the **only** field reads on this path:

| USN_RECORD offset | read | goes to internal entry | citation |
|---|---|---|---|
| **+0x00** | u32 RecordLength (framing) | — (advance) | `:20023-20030` |
| **+0x08** | u64 FileRefNumber | `entry+0x00`; low-48 = map key ctx+0x30 (`:20099-20100`); **rotated left 16** (`ref<<16 \| ref>>48`) = directory-map key ctx+0x68 (`:20107`) | `:20080`, `:20099-20100`, `:20107` |
| **+0x10** | u64 ParentFileRefNumber | `entry+0x08`; low-48 backfilled by the consumer (§2.7) | `:20081`, `:20179-20180` |
| **+0x20** | u64 TimeStamp | `entry+0x18` | `:20083` |
| **+0x28** | u32 ReasonFlags | `entry+0x10`; **& 0x200 = USN_REASON_FILE_DELETE** keep-filter | `:20082`, `:20098` |
| **+0x34** | u32 FileAttributes | `entry+0x20`; **& 0x10 (directory)** → also insert into ctx+0x68 map | `:20079`, `:20104` |
| **+0x38** | u16 FileNameLength | name char count (`>> 1`) | `:20088`, `:20093` |
| **+0x3C** | UTF-16 FileName | converted to char\* (FUN_180006610 / FUN_1800066f0) → `entry+0x28`; converted length u16 → `entry+0x30` | `:20077`, `:20096-20097` |

**Fields never read anywhere in the corpus decompile**: `+0x04 MajorVersion`, `+0x06
MinorVersion`, `+0x18 USN`, `+0x30 SourceInfo`, `+0x3A FileNameOffset` — no read sites exist.
The engine's USN parser is version-agnostic (it never checks V2 vs V3; a V3 record would parse
with the same offsets, whether correctly or not is UNRESOLVED — the corpus does not document V3
handling).

**Entry filter** (`:20098`): keep the entry when the all-records mode flag `ctx+0x80` is set OR
`reason & 0x200`. Kept entries insert into the record-number-keyed map (ctx+0x30) and, if
directory-flagged, the rotated-key map (ctx+0x68); a flat entry list is grown at ctx+0x40/0x50
(`:20111-20121`). Rejected entries are freed (`:20123-20126`). Duplicate-key policy of the
ctx+0x30 map across multiple journal records for one file is not resolvable from the decompile
(`FUN_18001a170` find + `FUN_18001a1c0` insert-with-hint at `:20102-20103`) — GAP G6.

### 2.6 Deep-pass USN injection — `FUN_180010c00 @ [SD] :12547-12640+`

Walks the found-MFT-region set (engine+0x140, `:12576-12583`); for each region with +0x160 set:
open USN (§2.1 path 2) and for each kept entry (`:12594-12595`) build a **synthetic props/node**
(`:12596-12629`): record number = `entry[0] & 0xFFFFFFFFFFFF` (`:12601`, `plVar12[0xB]`),
sequence = `ref >> 0x30` (`:12615`), all three timestamps set from the entry's timestamp
(`uVar5 = entry[3]` = entry+0x18 → props +0x25/+0x35/+0x2D, `:12599-12605`),
**props+0x23 = 0x10 (directory flag)**, `+0x3D = 1`, name = entry[5] (`:12620`), **gate `recordNumber > 0xE`**
(`:12621`), node parent = `entry[0x08] & 0xFFFFFFFFFFFF` (`:12625-12626`), node type field = 2
(`:12627`). These synthetic directory nodes (USN-derived) are attached under the found region
(`:12628+`).

### 2.7 Consumer (reference backfill) — `FUN_1800198a0 @ [SD] :20132-20185`

Gates: props name non-null (vt+0x10, `:20146`), **deleted marker** (vt+0x68 & 1, `:20147`), map
exists (ctx+0x38 ≠ 0, `:20148`). Then descends the ctx+0x30 tree with the **props' key at
+0x58** (`:20153-20167` — std::map floor-style descent comparing node key at node+0x20); takes
the found node's value (node+0x28) = the entry; **byte-exact name compare** entry-name vs props
name (`:20169-20177`); on match and difference: **`*refSlot = entry+0x08 & 0xFFFFFFFFFFFF`**
(`:20178-20180`) — i.e. the reference slot is set to the **USN record's PARENT file reference
(low 48)**. Call sites: `:17781` — inside `FUN_180016440` (lost-MFT props processor; the slot is
the record's parent-reference at `lVar12+0x28`, then used for the tree insert `FUN_180016f10` at
`:17785` and as the new node's parent `:17818`); and `:18478` (second site, same shape).

### 2.8 Refinements over REF-NTFS.md §7 (corrections)

1. **Map key**: the ctx+0x30 map is keyed by the **FileRefNumber low-48 (record number)** — NOT
   "timestamp-ordered" (`:20099-20100` insertion, `:20153-20167` descent on record-number keys).
2. **Backfilled value**: the consumer writes the **ParentFileRefNumber (+0x10) low-48** into the
   props' reference slot (`:20179-20180`) — REF-NTFS.md's "corrected to the USN entry's file
   reference" is refined: it is the *parent* reference. (Both readings describe entry+0x08 of the
   *internal* entry object; the source field is record+0x10.)
3. The timestamp field (+0x20) is captured into the internal entry (`:20083`) and used in the
   deep-injection path as the synthetic node's timestamps (`:12603-12605`) — but **no timestamp
   comparison exists in the consumer** (`FUN_1800198a0` never compares times) — the prior sheet's
   "timestamp ≤ record timestamp floor search" is not present in the code as decoded this session.

### 2.9 $LogFile — verdict

- **No transaction-backfill parsing exists.** $LogFile evidence in the engine: (a) name tests
  `FUN_180040e40(rec, L"$LogFile") @ :52092`, `strcmp "$LogFile" @ :18516`, and the **$LogFile
  locator `FUN_18001cdd0 @ :22783-22851`** (props name `strstr "$LogFile"` `:22822` → keep its
  $DATA runlist at +0x10; called via `FUN_18001cf20` from controller open `:753`); (b) restart-page
  magic **0x52545352 "RSTR"** checked at offset 0 and +8×sectorSize (`FUN_180004c00 @ :3628-3629`);
  (c) **"RCRD" 0x44524352** record-page recognition + fixup in the raw scan
  (`FUN_180046850 @ :55457`, `FUN_1800468a0 @ :55463-55486`, dispatch `:9550-9553`); (d) the
  RSTR/wide-"NTFS" pattern anchoring the MFT region (`:9580-9590`). All uses are *locating* /
  *anchoring*, none replay transactions. **UNRESOLVED — the corpus does not document any
  $LogFile transaction-recovery semantics** (matches REF-NTFS.md §7's verdict; the RCRD/RSTR page
  details here are the added evidence).

---

## Port-relevant constants (deep-scan surface only; REF-NTFS.md's table not repeated)

| constant | meaning | citation |
|---|---|---|
| levels 1/2/3/4 | RegSearch / FastSearch / Fast1MSearch / **CompleteSearch** generator-set registry keys | [PRD] FUN_18000d3b0 registrations `:6488, :6583, :8691, :8747` |
| stride 1 unit | CLocationGenOneByOne next = base+i (sector granularity) | [PRD] FUN_180010c60 @ :9676-9689 |
| 0x3EC1 (16065) | one 255×63 "cylinder" in sectors; follow-up sweep extent after a found partition | [PRD] FUN_180021080 @ :20397; FUN_18000ec90 @ :8540 |
| (0xff,0x3f)/(0xf0,0x3f) | hard-coded CHS geometries of FastSearch | [PRD] FUN_1800215e0 @ :20514-20515 |
| {6, 0x22, 0x80, 0x100, 0x800, 0x10800} | CLocationGenAbnormal fixed probe offsets | [PRD] FUN_18000cec0 @ :7749-7760 |
| 0x1001 | head-of-disk one-by-one scan bound (level 2) | [PRD] FUN_1800215e0 @ :20566-20576 |
| 0x100000/sector | Fast1MSearch 1-MiB "cylinder" granularity | [PRD] FUN_180021b80 @ :20639 |
| 0x4000 | level-4 progress step | [PRD] FUN_180022430 @ :20896 |
| 0x100000000 | claimed-partition extent cap (when engine+0xd8 == 0) | [PRD] FUN_180021080 @ :20382 |
| 4 records / $MFT,$MFTMirr,$LogFile,$Volume | first-4-MFT-record identity gate of an NTFS root candidate | [PRD] FUN_180011440 @ :10002-10008, FUN_1800122e0 |
| 0x454C4946 / 0x11 / 0x30 / +0x2A==0 | "FILE" magic; USA-count<0x11 branch; USA offset ≥ 0x30; XP pad zero | [PRD] FUN_180016560 @ :13260-13263; FUN_180014c60 @ :12227 |
| 0x58444E49 "INDX" | orphaned index-block candidate magic; 8-sector staging (0x1000) | [SD] FUN_1800456f0 @ :54789; FUN_18000b4c0 @ :8627-8648 |
| 0x44524352 "RCRD" / 0x52545352 "RSTR" + wide "NTFS" @ +0x90 | $LogFile page/restart recognition in the raw sweep | [SD] FUN_180046850 @ :55457; FUN_18000c890 @ :9580-9590 |
| cluster-jump when bitmap-marked & aligned | deep sweep skips allocated clusters whole | [SD] FUN_18000c890 @ :9684-9696 |
| 0x10 sectors (0x2000) | candidate window clamp | [SD] FUN_18000c890 @ :9532-9536 |
| 500000 | $LogFile location list cap | [SD] FUN_18000c890 @ :9623 |
| 0xA00064 / 0xA00000 | $J read buffer / chunk divisor | [SD] FUN_1800193c0 @ :19938-19941 |
| 0x100000 | USN staging buffer + carry cap | [SD] FUN_180019570 @ :20036, :20041 |
| 0x200 / 4 | USN record-length stop bound / zero-length skip | [SD] FUN_180019570 @ :20023-20025 |
| ≤ 10 / "$J" / < 3 | $DATA attr iteration cap; stream name gate | [SD] FUN_1800190d0 @ :19886-19888, :19878-19880 |
| 0x200 (reason) / 0x10 (attrs) | USN delete reason filter / directory bit | [SD] FUN_1800196d0 @ :20098, :20104 |
| rotl64(ref, 16) | directory-map key encoding | [SD] FUN_1800196d0 @ :20107 |
| 0xE / 5 | record-number floors (USN injection / INDX claim) | [SD] :12621 / :8653-8654 |
| type 7 / 0x18 / 6 / 4 / 0 | DRWUI result groups "Reconstructed"/"File Path Lost"/"Tags Extracted"/"Existing Files"/"Lost Files-Deleted" | [DU] :320990-321006, :642785-642807 |

## Gaps / UNRESOLVED

- **G1** — `[PRD]` factory thunks (0x18000afa0/0x18000b200/0x18000f0a0/0x18000f270) are in
  Ghidra gaps (not decompiled as functions); the level→class mapping is inferred from the adjacent
  ctor vftables, line-cited but thunk bodies unseen.
- **G2** — the vtable slots that invoke `[SD]` FUN_18000c890 (raw sweep) and FUN_18000a040
  (deep finalize) are not visible (zero direct callers in the decompile) — they are interface
  methods of the complete controller; which DRWUI scan-mode value maps to which slot is
  UNRESOLVED (REF-NTFS.md gap #4 remains partially open).
- **G3** — `[PRD]` FUN_180012610's runlist offset-nibble width shows as a 0-length memcpy
  (decompiler noise); advance math uses only the low nibble as visible.
- **G4** — USN_RECORD fields +0x04/+0x06/+0x18/+0x30/+0x3A are never read by corpus code; USN
  V3 record handling is UNRESOLVED (no version check exists).
- **G5** — the DRWUI group (7 vs 0x18) assignment for deep-pass USN-injected synthetic nodes
  (node field = 2 at `[SD] :12627`) is not decoded end-to-end.
- **G6** — duplicate-record-number policy of the ctx+0x30 USN map (first-wins vs replace) is
  decompile-ambiguous (`FUN_18001a170`/`FUN_18001a1c0`).
- **G7** — $Max stream, USNReason decoding beyond 0x200, and any $LogFile transaction replay:
  **UNRESOLVED — the corpus does not document them.**
- **G8** — the .mo engine+0xd8/0xd0 claim-limit gates and the `(uVar6 != 5)` INDX record-5
  exclusion: gate *meaning* (what product-level rule they encode) is not documented beyond the code.

Confidence: every `[PRD]/[SD]/[DU]` line above was read this session in the decompiles. Doc-only
claims are attributed to their artifacts. No constants were invented; decompiler-noise spots are
flagged inline.
