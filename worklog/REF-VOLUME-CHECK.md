# REF-VOLUME-CHECK — NTFS volume recognition/validation + RawFixer pre-scan repair (reference ground truth)

Date: 2026-12-02. Agent D, clean-room volume-check session. Corpus: `/home/z/my-project/DiskWizard_research`
(read-only). Evidence classes: **[DECODED]** (decompiled code, cited `FUN_xxxxx @ file :line`), **[DOC]** (artifact
prose), **[STR]** (verbatim string dumped from the binary's .rdata via PE section mapping), **[BIN]** (bytes dumped
from the binary by file-offset). `[UNRESOLVED]` = corpus does not document. Distinct from
`worklog/REF-NTFS-DEEP.md` (that sheet extracts the THIRD-PARTY ntfs-recover/mft-rescue model — repairer.rs:179-290
$MFT delta-grouping; this sheet extracts the corpus's OWN repair chain, RawFixer.dll, which shares the
"$MFT data-run" idea but is a different design: template-DBR rewrite + mirror sync + undo buffers). No duplication
of docs/ROADMAP.md "Repair ops" (which cites only REF-NTFS-DEEP for the algorithm study; the RawFixer semantics
below are new ground truth for the port's apply/undo contract).

Primary decompile: `re-workspace/reversed/ghidra-partition/RawFixer_decompiled.c` (86,575 lines, "R").
Secondary: `re-workspace/reversed/ghidra-mo/NTFSLib_decompiled.c` ("L", 25,791),
`.../ghidra-mo/FileSystemCheck_decompiled.c` ("F", 9,964),
`.../ghidra-mo/NTFSFileSystemAnalyser_decompiled.c` ("A", 6,698),
`re-workspace/reversed/ghidra-partition/PartitionRecovery_decompiled.c` ("P", 70,707).

---

## 1. NTFS volume recognition — CNtfsVolume (NTFSLib.mo)

1.1 **Static predicate `CNtfsVolume::IsNtfsPartition(tagNTFS_BOOT*)`** — three checks [DECODED: L :19182-19192, RVA 0x16590]:
```
if ( boot[+3]  == 0x5346544e          /* OEM "NTFS" (first 4 of "NTFS    ") */
 && (bps@0x0B & 0x1FF) == 0            /* bytes-per-sector is a 512 multiple (0 also passes) */
 && spc@0x0D * MFT_LCN@0x30 < totalSectors@0x28 )   /* unsigned-byte spc; MFT LCN sanity */
    return 1;
```
No 0x55AA signature check, no reserved-field checks here — this is the *loose* recognizer. The strict validator is
RawFixer's `FUN_1800637c0` (§3.1).

1.2 **Loader `CNtfsVolume::LoadNtfsVolume(drive, start, size, ILdmVolume*)`** [DECODED: L :19216-19353, RVA 0x165d0]:
`CHardDriveIO::OpenDisk` → `SetLdmInterface`/`SetLdmVolumeAsDisk` (LDM dynamic-disk path, :19283-19288) → read 1
sector at start → re-runs the IsNtfsPartition triple (:19297-19301; failure message `"It is not a NTFS volume!"`
:19344) → then parses and stores:
- bps u16@0x0B → this+0x18 (:19306)
- **spc decode (signed byte!)**: `spc < 0x81 ? spc : 1 << (-spc & 0x1f)` → this+0x1c (:19307-19313)
- **MFT-record size @0x40 (i8)**: if negative → `(1 << -val) / bps` (bytes→**sectors**); else `val × spc` → this+0x24 (:19315-19321)
- **index-record size @0x44 (byte)**: if `< 0x81` → `bps × val × spc` (**bytes**); else `1 << -val` → this+0x20 (:19323-19330)
- $MFT LCN u64@0x30 → this+8; $MFTMirr LCN u64@0x38 → this+0x10; totalSectors u64@0x28 → this+0x28; serial u64@0x48 → this+0x40 (:19332-19335)
Note the unit asymmetry (record size stored in sectors, index size in bytes) — preserved verbatim for the port.

1.3 The same signed-SPC decode exists in RawFixer as `FUN_18005f520` [DECODED: R :65809-65821] — byte < 0x81 → value;
else `1 << (-byte & 0x1f)`. RawFixer's `UpdateDBR` re-encodes it (§4.3), so the corpus's own BPB convention accepts
negative-encoded sectors-per-cluster (cluster size = bps × 2^(-spc_byte)) even though its strict validator (§3.1)
only admits spc ∈ {1..0x80}.

## 2. CCheckNTFSVolume — the 6-step volume check (FileSystemCheck.mo)

`FUN_1800045a0` = CCheckNTFSVolume::CheckVolume [DECODED: F :2758-3049; checkntfs.cpp source trace strings :2812,
:2846, :2856, :2879, :2938, :3010, :3034; class vftable :2367; artifact: MOM-modules/FileSystemCheck.md ("CCheckNTFSVolume ×3",
checkntfs.cpp trace) [DOC]]. Progress = 6 sub-steps (`FUN_800032a0(this,0,6)` :2821):
1. **"NTFS Volume Loading"** — `m_ntfsVolume.LoadNtfsVolume()` vtable call (:2827-2829, fail → log :2829). Then a
   size sanity: if `param_4 < volume.totalSectors (this+0x40)` → **error code 0x1001** (:2832-2835, also used by
   CCheckFAT at F :577) — "partition smaller than volume claims".
2. **"Checking $MFT"** (:2838): record-size guards `this+0x30 < 1` (fail :2843, line 0x31d) and `this+0x38 < 1`
   (fail :2851, line 0x320/printed 800); `local_114 = max(this+0x38, this+0x30)` (:2860-2864). LCN bound:
   `$MFT_LCN < totalSectors / spc` (:2867); offset = `spc × LCN + volumeStart(this+0x48)` (:2872). Reads
   record-size sectors (:2876), `CNtfsFileRecord::InitFromSourceFileRecord` (:2885); then finds the **$FILE_NAME
   (type 0x30) attribute** (:2899) and validates the resident name:
   `nameLen@0x40 == 4 && *(u64*)(name+0x42) == 0x540046004d0024 && *(u16*)(name+0x4a) == 0` → the record's
   $FILE_NAME must be **exactly "$MFT"** (0x540046004d0024 = "$MFT" in UTF-16LE) (:2909-2912); non-resident
   $FILE_NAME also fails (:2900-2905). Errors → **0x1008**.
3. **"Checking $MFTMirr"** (:2921): same read at $MFTMirr LCN (this+0x28, :2924-2933); the record at the mirror
   location must be a resident **"$MFT"**-named record (:2956-2964) — i.e. the mirror's first record must be a copy
   of MFT record 0. Errors → **0x1009** (:2948, :2968, :2979).
4. `m_ntfsMft.Init()` (this+0x70, :2986; fail log :2988) then **"Checking NTFS Version"** (:2996):
   `CNTFSLib::GetNTFSVersion` (:2997) must return one of {0x30000000102 (=3.0), 0x301 (=3.1), +1 more table entry}
   (:2994-3003) else **0x100a**.
5. **"Checking $Bitmap"** (:3006) — `FUN_180005590` = LoadVolumeBitmap (fail :3009, line 0x3d9; internal errors
   **0x100b**/0x100c at F :3881/:4071); uses `m_ntfsMft.ReadFileRecord(FILE_Bitmap, …)` (F :3815).
6. `FUN_180004d80` = CollectTheLocationOfData (:3018; fail :3020) then **"Checking Finished"** (:3027) if
   this+0x198 == 0 (else error line 0x3e5 :3032-3036).

Error-code table observed: 0x1001 size mismatch; 0x1008 $MFT record; 0x1009 $MFTMirr; 0x100a NTFS version;
0x100b/0x100c $Bitmap/data-run collection. Error strings for the codes: [UNRESOLVED — no message table found in the
decompile]. WinChkdsk.exe string evidence: MOM-modules/FileSystemCheck.md [DOC].

## 3. RawFixer.dll — NTFSFixer: validation core

3.1 **Strict DBR structural validator `FUN_1800637c0`** (no trace string — plain helper) [DECODED: R :68170-68246]:
for a 512-byte sector, returns 1 only if ALL hold:
- `memcmp(sector+3, "NTFS    ", 8) == 0` (:68182) — full 8-byte OEM label
- `(bps u16@0x0B & 0x1FF) == 0` (:68184) — 512-multiple (0 passes here; bps==0 is caught later by CheckMFT :67830)
- `reserved u16@0x0E == 0` (:68185) and `< 0x65` (:68191, dead re-check)
- **spc u8@0x0D ∈ {1, 2, 4, 8, 0x10, 0x20, 0x40, 0x80}** — positive powers of two only (:68186-68190)
- `totalSectors u64@0x28 != 0` (:68192)
- bytes @0x10,0x11,0x12,0x13,0x14 all zero; u16@0x16 zero; u32@0x20 zero (:68196-68207)
- signature `0x55 ('U') @0x1FE && 0xAA @0x1FF` (:68208-68210)
Failure returns are field-value-derived bit patterns (decompiler artifact) — port should return a typed error enum.

3.2 **`NTFSFixer::CheckDBR` = FUN_180062330** [trace "NTFSFixer::CheckDBR", ntfsfixer.cpp:0x17d, R :67391-67504]:
`CheckDBR(this, sectorIndex)` → read 1 sector at `sectorIndex` through the device vtable (:67461-67470) →
`FUN_1800637c0` validate (:67473) → if valid, **`CheckMFT(this, sector)`** (:67481). Returns 0 = healthy,
0xFFFFFFFF = damaged (read fail / BPB invalid / MFT invalid). The dual-probe `FUN_18005fb40` (R :66064-66079)
checks DBR at 0 then, if damaged, at `GetTotalSectors()−1` — the primary/backup DBR pair.

3.3 **`NTFSFixer::CheckMFT` = FUN_180062bd0** [trace ntfsfixer.cpp:0x1b3, R :67742-67966] — the MFT assessment:
- guard: `bps u16@boot+0x0B == 0` → 0xFFFFFFFF (:67830)
- `spc = FUN_18005f520(boot[0x0D])` → this+0x30 (:67842-67843)
- MFT start sector = `MFT_LCN u64@0x30 × spc` (:67844) → read 1 sector there (:67848)
- parse the sector as an MFT record; extract its **$DATA (type 0x80) data-run list** → store at this+0x38
  (:67863-67864 via FUN_18005dfc0 §3.5); `this+0x10 = run[0].LCN` (the $MFT's own start LCN, re-derived from the
  record, not trusted from the DBR) (:67875-67876)
- **MFT record size from the BPB's signed byte @0x40**: `<0 → 1 << (−val & 0x1f)` else `val × (bps × spc)` (:67877-67884);
  `this+0x28 = recordSize / bps` (record size in sectors) (:67887)
- read **MFT record 1** ($MFTMirr) through the run-walk (`FUN_180063c70(this,…,1)` :67889-67892) → `this+0x18 = its
  $DATA run[0].LCN` (= $MFTMirr's LCN) (:67912-67913)
- read **MFT record 5** (root dir) (:67918-67924) → **`IsValidRootDir`** verdict; 0 = pass, 0xFFFFFFFF = fail
  (early-outs at every step).

3.4 **`NTFSFixer::IsValidRootDir` = FUN_180063480** [ntfsfixer.cpp:0x1f7, R :68035-68125]: record != 0 AND
magic `0x454c4946 "FILE"` (`FUN_18005f4e0` :65797-65804) AND flags@0x16 **& 2** (directory, `FUN_18005f480` :65773)
AND flags@0x16 **& 1** (in-use, `FUN_18005f4c0` :65785) AND the record's $FILE_NAME (attr type 0x30, name at
attr+0x42 wchar, len at attr+0x40, converted with CP_UTF8 0xFDE9) **== "."** (DAT_18007ce1c = `".\0"` [BIN]) —
compare at :68103-68105.

3.5 **Data-run parser `FUN_18005dfc0`** [DECODED: R :65045-65119]: finds the $DATA (0x80) attribute
(`FUN_18005e4c0(rec, 0x80, …)` :65078); run list at `attr + *(u16*)(attr+0x20)` (the run-list-offset field, :65086);
classic decode loop: header byte → high nibble = LCN field size, low nibble = length size; length little-endian;
LCN delta **sign-extended** (`sign bit → subtract 1<<(size*8)`, :65102-65106) and accumulated to absolute LCN
(:65107); pushes `{LCN, runLength}` pairs. **MFT-record reader `FUN_180063c70`** [R :68322-68428]: guard
`this+0x28 (record sectors) != 0 && this+0x30 (spc) != 0` (:68363); for record N, per-sector loop maps
record-sector → cluster index → **walks this+0x38's run pairs** (begin/end `FUN_180013040/013020`, stride 16 =
pair) (:68386-68399): if clusterIndex < accumulatedLen + run.len → byte offset =
`(run.LCN + clusterIndex − acc) × clusterBytes + (recordStart + sector)×bps % clusterBytes`; reads 1 sector per
record sector. This is the corpus's own VCN→LCN walk (compare REF-NTFS-DEEP §repairer.rs:179-290 — same problem,
different implementation).

## 4. RawFixer.dll — NTFSFixer: the DBR repair ops

4.1 **`NTFSFixer::FixDBR` = FUN_180062740** [ntfsfixer.cpp:0x196, R :67549-67655]: `FixDBR(this, sectorIndex)`:
read 1 sector at `sectorIndex` (:67627) → `CheckMFT(this, sector)` (:67630) → if valid → **`UpdateDBR(this)`**
(:67632). Returns 0 on success (valid source DBR + successful rewrite), 0xFFFFFFFF otherwise.

4.2 **`NTFSFixer::FixFromDBR` = FUN_18005f890** [ntfsfixer.cpp:0x31, R :65944-66019] — the **backup-DBR logic**:
```
if (FixDBR(this, 0) != 0) {                       // primary DBR at LBA 0 damaged →
    last = FUN_180063410(this);                    // GetTotalSectors() (§5.2)
    if (FixDBR(this, last-1) != 0) → give up;       // try the BACKUP DBR at the volume's LAST sector
}
// one FixDBR succeeded:
if (FUN_1800639d0(this) == 0)                      // $MFTMirr sync (§5.1) failed →
    vtable[+0x28](this);                           // → NTFSFixer::Undo()  (transactional rollback)
```
So: primary DBR first; on damage, the **last sector of the volume** (NTFS's backup boot sector, located as
`GetTotalSectors()−1`, which is $Bitmap-derived or partition-size-derived) is the fallback source. The surviving
DBR is the *validation oracle*; the rewrite itself installs re-derived values (§4.3). [The vtable slot +0x28 is
confirmed as Undo by CRawFixer's driver calling the same slot after a successful fix when the volume fails the
writability gate, §7.2.]

4.3 **`NTFSFixer::UpdateDBR` = FUN_1800616d0** [ntfsfixer.cpp:0x139, R :66935-67336] — rebuilds the DBR from a
**512-byte template embedded in the binary, DAT_18009c640** [BIN, file offset 0x9b240]: OEM "NTFS    ", jmp
`EB 52 90`, bps 0x200, spc 0xF5 (placeholder), media 0xF8, spt 63, heads 255, hidden 0x8000, total 0x18FFFFFF,
$MFT LCN 0xC00, $MFTMirr LCN 1, cpr 0xF6 (−10), cpir 0xF4 (−12), serial 0x54d476dad476bdb4, sig 0x55AA, and a
full Windows bootsector bootloader (strings "A disk read error occurred", "BOOTMGR is compressed", "Press
Ctrl+Alt+Del to restart") — the template is a real bootable NTFS DBR image. Patched fields (stack-slot math
confirmed for all eight):
- bps@0x0B ← device vtable[0] (actual sector size, :67106)
- **spc@0x0D ← re-encoded this+0x30**: `spc < 0x81 ? spc : −(char)log2(spc)` (FUN_1800658a0 = log2,
  :67099-67105) — round-trips the negative encoding of §1.3
- hidden u32@0x1C ← this+0x50, **default 0x1D (29)** when zero (:67112-67117)
- **totalSectors u64@0x28 ← `FUN_180063410(this) − 1`** (last-sector index value written into the total field,
  :67108-67109; the same local is the backup-DBR write position :67211 — off-by-one semantics [UNRESOLVED:
  intentional shrink or last-index convention])
- $MFT LCN u64@0x30 ← this+0x10, $MFTMirr LCN u64@0x38 ← this+0x18 (re-derived from the actual records' data
  runs, :67110-67111)
- cpr@0x40 / cpir@0x44 ← from a **13-entry static std::map keyed by spc** built at :67119-67186:
  {1:(2,8), 2:(1,4), 4:(0xF6,2), 8:(0xF6,1), 0x10..0x1000:(0xF6,0xF4)} — the classic NTFS
  clusters-per-record/clusters-per-index-record table (512B clusters → 2/8; 1KB → 1/4; 2KB → 0xF6/2; 4KB →
  0xF6/1; ≥8KB → 0xF6/0xF4). spc not in the table → **throws `ASSERT FAILED`** C++ exception (:67191-67198).

**Transactional write sequence** (:67207-67218): (1) READ 1 sector at LBA 0 into undo buffer 1 (this+0x64); (2)
READ 1 sector at `last` into undo buffer 2 (this+0x264); (3) remember `last` at this+0x468; (4) WRITE the rebuilt
DBR at LBA 0; (5) WRITE the same DBR at `last` (backup). Log strings [STR]: "Read DBR failed,please close
WinHex\n" (0x18007ddd8/0x18007de50, lines 0x162/0x167), "Write DBR failed,please close WinHex\n" (0x18007dec8/
0x18007df40, lines 0x16e/0x173), "Rebuild DBR succeed\n" (0x18007dfb8, line 0x177) — level 2 success / level 4
failure. Both undo buffers are pre-zeroed in the constructors (2×512 bytes at this+0x64 and this+0x264, R
:65863-65872 / :65913-65922).

4.4 **`NTFSFixer::Undo` = FUN_180061170** [ntfsfixer.cpp:0x120, R :66736-66891] — restores three things, each
logged on failure at level 4 [STR]:
1. **$MFTMirr window**: WRITE the saved buffer at this+0x470 (size `(this+0x28 << 2)` sectors = 4 record-sizes) at
   offset `this+0x18 × spc` (:66813-66818) — "Undo Mirr MFT failed" (0x18007dc38, line 0x129)
2. **primary DBR**: WRITE undo buffer 1 at LBA 0 (:66841) — "Undo DBR failed" (0x18007dc98, line 0x12d)
3. **backup DBR**: WRITE undo buffer 2 at `this+0x468` (the saved last-sector index) (:66864-66865) — "Undo
   Backup DBR failed" (0x18007dcf0, line 0x131)
then `this+0x60 = 0` (resets the scan state machine) (:66886). Undo is fire-and-forget: partial failures are
logged, not propagated.

## 5. The $MFTMirr sync + volume-size re-derivation

5.1 **`FUN_1800639d0`** [no trace string, R :68251-68317] — the mirror repair, run after a successful FixDBR
(§4.2) and at FixByScanSector terminal state 1 (§6.2):
```
bytes = (this+0x28) << 2 sectors;                    // first FOUR MFT records (:68279)
save  = READ(bytes) at this+0x18 × spc;             // $MFTMirr position → this+0x470 (Undo data, :68285-68288)
src   = READ(bytes) at this+0x10 × spc;              // $MFT position (:68296)
WRITE(src) at this+0x18 × spc;                       // overwrite mirror's 4-record window from $MFT (:68300-68301)
```
I.e. **the corpus repairs $MFTMirr FROM $MFT** (primary → mirror), the opposite direction of the classic
chkdsk/TestDisk fix. Returns false on any size mismatch → caller (FixFromDBR/FixByScanSector) invokes Undo.

5.2 **`FUN_180063410` = GetTotalSectors** [R :68011-68030]: `FUN_180062b10` reads **MFT record 6 ($Bitmap)**
(via the run-walk, :67716) and takes its $DATA size (`FUN_18005ea10`: resident → u32@attr+0x10, non-resident →
u64@attr+0x30 [R :65345-65373; non-directory only]) → `totalSectors = bitmapBytes × 8 × spc` (:67726). If that
yields 0 → fallback `this+0x58` (the constructor-supplied partition sector count); nonzero → both values combined
via FUN_18001f680 (min/clamp — exact op [UNRESOLVED]). This re-derives the volume size from $Bitmap instead of
trusting the damaged DBR — and defines the **backup-DBR sector = totalSectors−1**.

## 6. The sector-scan state machine (CheckSector / FixByScanSector)

6.1 **`NTFSFixer::CheckSector` = FUN_18005fb90** [ntfsfixer.cpp:0x53/0x5f/0x71/0x78/0x7f/0x87, R :66084-66397]
and **`FixByScanSector` = FUN_180060670** [lines 0xbb/0xc7/0xd9/0xe0/0xe7/0xef, R :66412-66731] — identical
4-state machines over `(this, sectorIndex, sectorData)`; state at this+0x60 (0=start):
- **state 0** (looking for $MFT record 0): parse sector; accept if magic "FILE" **and $FILE_NAME == "$MFT"**
  (`FUN_18005de40`, string DAT_18007d398 [STR "$MFT"]); log "MFT found\n" [STR 0x18007d628]. Store its $DATA runs
  at this+0x38; `this+0x10 = run0.LCN` ($MFT LCN); `this+0x20 = sectorIndex`; **`spc = FUN_18005f570(sectorIndex,
  run0.LCN)`** — the power-of-2-quotient helper (`a/b` only if `a ≥ b && a%b==0 && (a/b) power of 2` else 0
  [R :65826-65840]) → geometry re-derivation: absolute sector of $MFT ÷ its LCN = sectors-per-cluster. Log
  "mainMFTCluster:{} _sectorsPerCluster:{} _mainMFTSectorOffset:{}" (:66202). spc==0 → state 4
  ("MFT Invalid cluster size\n" [STR 0x18007d7e0] path), else state 3.
- **state 3** (looking for MFT record 1): accept if "FILE" **and $FILE_NAME == "$MFTMirr"** (`FUN_18005df00`,
  :65013-65040, inline "$MFTMirr" :65028); log "MFTMirr found\n" [STR 0x18007d718]. `this+0x18 = its run0.LCN`
  ($MFTMirr LCN); **`this+0x28 = sectorIndex − this+0x20`** — the observed record stride = MFT record size in
  sectors (record 1 follows record 0) (:66254); → **state 1**.
- **state 4** (spc failed at state 0): accept "$MFTMirr"-named record; log "MFTMirr dataruns found\n" [STR
  0x18007d778]; same this+0x18/this+0x28 assignments; **spc = FUN_18005f570(S1, MFTMirr_LCN)** (:66318) — correct
  when the state-0 hit was the mirror's copy of record 0 (S1 = MFTMirr_LCN × spc); then **re-READ 1 sector at
  `this+0x10 × spc`** (the real $MFT position, :66345/66379) → **state 2**, else reset to state 0.
- **FixByScanSector tail only** (:66723-66728): state 1 → run §5.1 mirror-sync; if it fails reset state 0; states
  1/2 (post-sync) → **`UpdateDBR`** (§4.3). CheckSector is the probe-only variant (same transitions, no repair).

6.2 **The linear scan driver `FUN_18006a4f0`** [rawfixer.cpp:0xc1/0xd9/0xde trace labels "FixByScanSector",
R :73613-73792]: sequential per-sector loop over the whole partition; per sector: progress value =
`0x1e + (0x46 × sector)/total` (this phase spans progress 30→76 of 100, :73714); `CCallBackOperate::
DoMessageLoop` → return **0x4C7 = user-cancel** → log "User cancel SectorId {}" and abort (:73717-73741); read
sector; then for each of the three fixers: `vtable[+0x20](fixer, sector, buf)` (= FixByScanSector step) — a
nonzero return means terminal state reached → writability gate (§7.2): pass → log "Fix success\n" [STR 0x18007e640]
and stop; fail → `vtable[+0x28]` (Undo) (:73759-73787). Scan exhausted → log **"Fix failed, key features not
found."** [STR 0x18007e6e0] (rawfixer.cpp:0xde).

## 7. CRawFixer facade + the transactional keep/rollback gate

7.1 **`CRawFixer::Start(IManagerItem*, callback, ctx)`** [R :74001-74053, RVA 0x6b080; trace strings :85643]:
opens "RawFixer.log" (:74025); resolves device + start + count from the item's interfaces (or GetInterfaceEx →
vtable+0x28/+0x30, :74026-74033; ASSERT throw if none, :74035-74041); gets the volume's **drive letter**
(`FUN_180069bd0` via an interface property, :73264-73283); then worker **`FUN_18006aa40`** (:73797-73874):
constructs the fixer trio — sizes 0x268 (FATFixer, `FUN_1800583d0`), 0x70 (ExFATFixer, `FUN_18000eb40`), **0x488
(NTFSFixer, 4-arg ctor `FUN_18005f720` (this, device, start, count) — 2-arg variant `FUN_18005f5d0` for
CheckPartition)** — then `FUN_18006a260` (FixFromDBR driver, §7.2) and, if that failed (returned −1), the
`FUN_18006a4f0` deep scan (§6.2). Progress: `StartChildOperation(0x200a, 0xfffd, 0xfffc)` (:73827) —
opcodes/units [UNRESOLVED beyond the call].

7.2 **FixFromDBR driver `FUN_18006a260`** [R :73503-73598]: iterates the trio; progress += `0x1e/3` per fixer
(:73553, :73567); calls `vtable[+0x08]` (FixFromDBR) per fixer (:73568). On a nonzero (fixed) result:
**`FUN_180004450(driveLetter)` — the volume writability gate** [DECODED: R :2856-2940]: builds `\\.\%c:`,
`CreateFileW` R/W, `DeviceIoControl(0x90020 = FSCTL_DISMOUNT_VOLUME)` ("Failed to dismount volume." on failure),
then probes `C:\rawtest.txt`: ifstream-readable → fall-through; else ofstream-create → if creatable →
`DeleteFileA` → writable. **Gate passes → keep the fix**, log "Fix success\n" [STR 0x18007e5c0,
rawfixer.cpp:0x9b] and return 0; **gate fails → `vtable[+0x28]` Undo (rollback) and continue to the next fixer**
(:73594). Same gate inside the deep-scan driver (§6.2).

7.3 **`CRawFixer::CheckPartition(IManagerItem*, enumFILE_SYSTEM_TYPE&)`** [R :74072-74130, RVA 0x6b2d0; traces
:85701]: default `*fsType = 0x19` (unknown, :74101); worker `FUN_180069f60` (:73409-73498): trio (2-arg ctors);
**type probe `FUN_180069c80`** (:73309-73334) — for each fixer call `vtable[+0x10]` (per-FS DBR probe; NTFSFixer
slot semantics per §8) until one claims the volume, then `vtable[+0x30]` → index → **`FUN_180069c30`** maps {0→3,
1→8, 2→4, else 0x19} (:73288-73304) into the FS-type enum. On probe success it walks a candidate vector
(16-byte entries) and runs **`FUN_180069d30`** (:73339-73404): a bounded linear scan (reader at the candidate
base, count from the entry) calling `vtable[+0x18]` (= **CheckSector**, the probe-only variant of §6.1) per sector
per fixer; first fixer terminal → its FS type is the answer. The one candidate entry observed is built in
CheckPartition as `{0, 0x96000}` (:74122-74124) — a scan window of 0x96000 = 614400 **sectors** (≈300 MiB;
[INFERRED — units not stated in decompile, sector interpretation from the read-loop count]). `CRawFixer::
GetErrorInfo` returns "Raw fix error" (:74138-74171).

## 8. NTFSFixer vtable layout (recovered from call sites) [DECODED]

| slot | method | evidence |
|---|---|---|
| +0x00 | scalar dtor | FUN_18005f840 :65931 |
| +0x08 | FixFromDBR() → bool | called R :73568 |
| +0x10 | per-FS DBR probe → bool | called R :73326 |
| +0x18 | CheckSector(sector, buf) | called R :73384 |
| +0x20 | FixByScanSector(sector, buf) | called R :73759 |
| +0x28 | Undo() | called R :66007, :73594, :73787 |
| +0x30 | GetFSTypeIndex() → {0,1,2} | called R :73330 |

## 9. RawInfoCollector — candidate boot sectors [DECODED]

`re-workspace/reversed/ghidra-partition/RawFixer_decompiled.c` :78440-78517 (rawinfocollector.cpp; ASSERT trace at
:78514 line 0x73): builds the candidate list **`{0, 6, 0xC, totalSectors−1}`** (:78465-78468) — LBA 0 (primary
DBR), 6 (FAT32 backup), 12 (exFAT backup), last sector (NTFS backup) — then reads each candidate sector and logs
"Collect sector {}: {}" (:78502). Read failure → C++ exception. Per the artifact, RawInfoCollector also gathers
disk/volume geometry and partition boundaries [DOC: PartitionRecovery/rawfixer-fs-repair.md — "Gathers disk/volume
geometry + raw sector evidence used by the fixers (sector sizes, partition boundaries, candidate boot sectors)"];
geometry details beyond the candidate list: [UNRESOLVED — no further decompiled geometry code located this
session].

## 10. CNTFSVolumeAnalyser (NTFSFileSystemAnalyser.mo)

The "×5" vftable census resolves to the MOM object-model chain, not five different analysers [DECODED: A
:1212-1255, :1275-1279]: `CNTFSVolumeAnalyser`, `CMomObject<CNTFSVolumeAnalyser>`, `CMomAggObject<…>`,
`CMomCloneObject<CMomAggObject<…>>`, `CMomCloneObject<CNTFSVolumeAnalyser>` — plus module shell
`CModuleImpl<CNTFSFileSystemAnalyserModule>` + `CMomEventObject`/`CMomStackObject` wrappers (A :724-729; rtti
census re-workspace/rtti_classes.json:5977 "class CNTFSVolumeAnalyser" under NTFSFileSystemAnalyser.mo). The
analyser clone is constructed with **`(IStorageDevice const&, u64 const&)`** (A :984 ConstructFunction signature)
— device + start offset. Loaded by MainModule.dll via the MOM contract (`name → <Name>.mo → LoadLibraryA →
GetModule/CreateObject`) [DOC: MOM-modules/NTFSFileSystemAnalyser.md; PartitionRecovery/mo-module-map.md:29
"CNTFSVolumeAnalyser — NTFS volume recognition/assessment"]. The decompile body is dominated by MOM
clone/agg/vector machinery; the file-tree reconstruction and verdict semantics for partition-recovery
(found/lost/partially-overwritten grading) are **[UNRESOLVED — corpus does not document beyond the census and the
IFSAnalyser role]**; the artifact docs only restate the role. No NTFS-specific analyser logic (DBR checks, MFT
walks) is present in the .mo — recognition code lives in NTFSLib.mo (§1) and the engines (REF-SCAN.md).

## 11. Call chain into the scan (REF-INVENTORY §3.2 claim)

[DECODED: P = re-workspace/reversed/ghidra-partition/PartitionRecovery_decompiled.c]
1. **FS-type query path**: a DeviceManager-walking function resolves the IManagerItem by disk/partition ids
   (P :156-231) and calls `CRawFixer::CheckPartition(fixer, item, &fsType)` (P :233); nonzero result → fsType
   reset to 0x19 unknown (P :234-236). (Second identical use P :15354.)
2. **Recovery-wizard path**: the controller flow bearing the string "CRecoveryWizardController" (P :11288-11291)
   runs its pre-check (status at +0x1c; error 0x1001a tolerated → 0, P :11314-11316), then iterates its partition
   list (0x10-stride entries, P :11341-11344) and calls **`CRawFixer::Start(fixer, item, callback, ctx)` per
   partition** (P :11347) — the pre-scan repair — collecting per-partition success (P :11349-11357), then proceeds
   (progress fields P :11361-11370).
3. PartitionRecovery.dll also `LoadLibraryA("\RecoveryModule.dll" | "\PartitionRecovery\RecoveryModule.dll")` +
   `GetProcAddress("CreateObject")` and registers it (P :11149-11156) — the module host chain upward.
4. Downward, the repaired volume feeds the structured engines: NTFS-engine deep-dives are documented in
   `artifacts/SearchDLL/ntfs-engine--deep-dive.md` (loaded via the SearchDLL family, REF-SCAN.md); FAT-engine
   deep-dive cross-links "RawFixer FAT repair feeding this engine" [DOC: SearchDLL/fat-engine--deep-dive.md:89].
   The "only volumes that resist RawFixer fall through to pure RAW carving (RAWSearchDLL)" claim [DOC:
   PartitionRecovery/rawfixer-fs-repair.md "Why this matters" + REF-INVENTORY.md §3.2 Row "RawFixer.dll"] is
   consistent with the per-partition Start before the wizard's scan phase — an explicit RawFixer→RAWSearchDLL
   decision branch was **[UNRESOLVED — not found in decompile this session]** (the gate is implied by ordering:
   fix first, then engine dispatch by detected FS type).

## 12. Port notes (Rust mapping, no invented constants)

- Validation layer: port §3.1 (strict DBR) + §1.1 (loose predicate) + §3.3/3.4 (MFT + root-dir) as typed
  functions returning enums; keep the two-tier looseness deliberate (loose = enumeration-time recognition, strict =
  repair-time oracle).
- Repair transaction: the corpus model = snapshot(target bytes) → patch → verify → rollback-on-fail, with THREE
  undo targets (DBR@0, backup DBR@last, $MFTMirr 4-record window) and an in-object undo log — matches the
  connector's `dryRunRepair/applyRepair/getUndoLog/undoRepairs` contract (docs/ROADMAP.md "Repair ops") with
  `getUndoLog` = the three saved buffers + positions.
- The DBR rebuild = template + 8 patched fields + standard spc→(cpr,cpir) table (§4.3) — the table values are
  byte-exact from the decompile; the template itself is a bootable Windows NTFS bootsector (port should build
  structurally, not embed vendor bytes — clean-room).
- $MFT/$MFTMirr LCNs are RE-DERIVED from the records' own data runs, never copied from a damaged DBR — same
  principle as REF-NTFS-DEEP repairer.rs:179-290 but corpus-specific implementation (run-walk reader, §3.5).
- Progress/cancel: per-phase child-op ranges (FixFromDBR: thirds of 30; scan: 30→76; cancel code 0x4C7) and the
  writability gate (dismount + rawtest.txt create/delete) before KEEP vs auto-UNDO.

## 13. Confidence

[DECODED]/[BIN]/[STR] 100% for: §1 IsNtfsPartition/LoadNtfsVolume field math; §2 the 6-step check, error codes,
"$MFT" name check (0x540046004d0024) and version table; §3.1 the strict validator incl. the spc∈{1..0x80} set;
§3.3-3.5 CheckMFT sizing/run-walk/IsValidRootDir ("." compare); §4 the template fields, spc→(cpr,cpir) table,
5-write transaction, Undo's 3 restores + log strings; §5 mirror direction (primary→mirror) and $Bitmap-size
re-derivation; §6 the 4-state machine incl. both spc-derivation formulas and record-stride; §7 facade, trio,
0x4C7 cancel, writability gate; §8 vtable layout (call-site inferred, 7 slots consistent); §9 candidate set
{0,6,0xC,N−1}. [INFERRED]: §7.1's 0x96000 units; §7.2 the gate's ifstream fall-through polarity; state-4's
"mirror copy" narrative. [UNRESOLVED]: analyser verdict semantics (§10); the 0x1D (29) hidden-sectors default's
rationale; FUN_18001f680's exact combine op; totalSectors' −1 quirk intent; error-code→message tables; explicit
RawFixer→RAWSearchDLL fallback branch; WinChkdsk interplay (string only). CORRECTIONS.md errata: none apply to
RawFixer/NTFS volume rows.
