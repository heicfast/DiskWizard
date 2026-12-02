# REF-EXFAT — exFAT line of the EaseUS DRW reference (engine internals, clean-room behavior spec)

> Extraction agent session over the exFATSearchDLL decompilation. Corpus:
> `/home/z/my-project/DiskWizard_research` (read-only). Every claim below was verified
> against the decompile this session; no source code was copied, only behavior is documented.
> Decompile abbreviation (paths under the corpus root):
> - `[XF]` = `re-workspace/reversed/ghidra-searchdll/exFATSearchDLL_decompiled.c` (58,043 ln / 1,299 fns)
> Citations: `([XF] FUN_xxxx @ :line)`; the Ghidra address is `0x` + the FUN suffix
> (FUN_18000edd0 = 0x18000edd0). Function line ranges verified via a generated
> FUN→line index; all single-line cites re-read in the decompile.
> Naming note: this corpus re-upload de-brands exports EU\*→DW\* (same rename noted in
> REF-INVENTORY.md): the factories appear as `DWCreateEXFATSearcher` /
> `DWCreateEXFATQuickSearcher` (the product's exported names are EU-prefixed).
> Prior docs re-verified and corrected: `artifacts/SearchDLL/exfat-engine--deep-dive.md`,
> `fat-exfat-engine-internals.md`, `fat-exfat-engine-algorithms-v2.md` (corrections marked
> **correction** inline; every one is listed in §12).

## 1. Factory contract and engine entry

- **Complete search factory** `DWCreateEXFATSearcher` @ :11–21: `operator_new(0x420)` → ctor
  `FUN_180003ad0` @ :2332–2517 which installs `CExFatCompleteSearch::vftable` @ :2356 (a second
  ctor for the derived class installs it again @ :2566). The ctor closes with a probe of
  `c:\log\dwExfat.log` (`fopen_s(..., "r")` @ :2511; existence → boolean flag at object+0x98
  @ :2515) — logging is compiled in but gated on that file existing.
- **Quick search factory** `DWCreateEXFATQuickSearcher` @ :26–46: `operator_new(0x8e0)`
  @ :32 — the largest quick-searcher of the family — inline field init, installs
  `CExFatQuickSearch::vftable` @ :42, then constructs the embedded sub-object at **+0x88**
  via `FUN_18000db40(puVar1 + 0x11)` @ :43 (0x11 qwords = +0x88). Confirms the 0x8E0 size
  claim in exfat-engine--deep-dive.md.
- **Embedded sub-object (CExFatQuickSearchEx)** `FUN_18000db40` @ :11111–11186: sets
  `CQuickSearchAndBuildBitmap::vftable` @ :11120 (base class) then overwrites with
  `CExFatQuickSearchEx::vftable` @ :11131 — the quick searcher embeds a
  CQuickSearchAndBuildBitmap-derived worker at +0x88. Defaults visible in the ctor:
  fields +0x7a8/+0x7ac = 9 @ :11146–11147 (later log2 cluster/sector sizes), a 0x440-byte
  region at +0x130 zeroed @ :11150 (the dentry-parser state, §5), a std::string at +0x830
  @ :11179 (volume label), +0x818 = 1 and +0x810 = −2 @ :11183–11184.
- **Quick-search main entry** `FUN_18000e170` @ :11370–11952: creates a 0x290
  `CExFatPartitionEx` (`FUN_180018570` @ :11438–11439) plus a 0xB8 `CExFatFileProperties`
  root node named `"EXFAT"` (0x5441465845) @ :11441–11450, marks it directory
  (`flags |= 0x10` @ :11459), sets +0x54 = −1 @ :11461, then opens the volume
  (`FUN_18000f050` @ :11343, §2), seeds a directory walk queue, and iterates found
  subdirectories with a visited-interval-map at +0x7d8 keyed by start sector @ :11633–11688
  (already-walked sectors are not re-walked — cycle guard). A recycle-bin name filter using
  the literal `"$RmMetadata$Reparse$Repair"` (0x1a chars) is applied to found names
  @ :11563–11575.
- **Per-directory walk driver** `FUN_180010310` @ :12924–13325: called for the root @ :12304
  (from `FUN_18000f050`) and per queued subdirectory @ :12676 (from the queue walker
  `FUN_18000f970` @ :12459–12695, which also computes progress = processed·100/total and
  calls a cancel/progress vtable @ :12680–12689).
- **Class census (vftable sites, all verified in [XF])**: CExFatQuickSearch @ :42/:251,
  CExFatQuickSearchEx @ :11131/:11228, CQuickSearchAndBuildBitmap @ :10523/:10577/:11120/:11328,
  CExFatCompleteSearch @ :2356/:2566, CExFatPartition @ :11323/:44834/:44858,
  CExFatPartitionEx @ :35640/:35690/:37215/:40430, **CExFatVolumeAnalyer [sic — vendor typo]**
  @ :24283, CExFatDataRunList @ :4935/:28995/:34287, CExFatFileProperties @ :3885/:27462 and
  ~20 more sites, CFileNode @ :19486/:19539/:19749/:19999, CFileSystemNode @ :19586/:19903/:19957,
  ExFatCalcPartition @ :12724, plus the reused NTFS classes (§9). The 0x8E0-byte
  CExFatQuickSearch claim of the prior docs is confirmed; the prior docs omitted the
  complete-searcher size, which is **0x420** @ :17.

## 2. Boot sector / DBR

- **DBR search (quick line)** `FUN_18000edd0` @ :11965–12043: candidate sector-offset table
  `local_98` = {0 (skipped unless flag at object+0x808 set), 0xC, 0x3F, 0x4B, 0x400, 0x40C,
  0x800, 0x80C, 0x8000, 0x800C} @ :11983–11996. Reads one sector per candidate into the
  0x1000 global `DAT_180062290` @ :12000–12003. On a hit the matched candidate is returned
  and **odd-index candidates get −0xC applied** @ :12026–12030, so the effective probed
  volume starts are {0, 63, 75, 1024, 2048, 32768} and {12, 1036, 2060, 32780} are the
  **backup DBRs located +12 sectors after each candidate** (exFAT's backup boot sector sits
  at sector 12; the −0xC recovers the true partition start). **The prior docs' open question
  "backup-DBR offset 12? or 65536?" is resolved: +12 sectors; 65536 appears nowhere.**
- **DBR validation gates** (all on the 0x1000 buffer, same function): BootSignature 0xAA55 at
  +0x1FE (`DAT_18006248e == -0x55ab` as i16) @ :12005; OEM `"EXFAT   "` (0x2020205441465845)
  at +3 @ :12005; **MustBeZero region of 53 (0x35) bytes at +0x0B** @ :12006–12016
  (int-stepped then byte-stepped loop from DAT_18006229b = buf+0x0B);
  BytesPerSectorShift (+0x6C) ∈ [9,12] **and** `1 << shift == device sector size`
  @ :12017; `BytesPerSectorShift + SectorsPerClusterShift < 0x1A` (cluster < 64 MiB)
  @ :12018; NumberOfFats (+0x6E) ∈ {1,2} (`(nf−1) < 2`) @ :12019; FatOffset (+0x50) ≠ 0,
  FatLength (+0x54) ≠ 0, ClusterHeapOffset (+0x58) ≠ 0, VolumeLength (+0x48) ≠ 0,
  ClusterCount (+0x5C) ≠ 0 @ :12019–12021; FirstClusterOfRootDirectory (+0x60) > 1 @ :12022;
  geometry ordering FatOffset ≤ VolumeLength, ClusterHeapOffset ≤ VolumeLength,
  FatOffset+FatLength ≤ ClusterHeapOffset, and
  `ClusterHeapOffset + (ClusterCount−1)·2^SectorsPerClusterShift ≤ VolumeLength` @ :12022–12025.
- **Not consumed anywhere in the engine** (verified: none of these DAT_ offsets are
  referenced): VolumeFlags (+0x6A), FileSystemRevision (+0x68), VolumeSerialNumber (+0x64),
  DriveSelect (+0x6F), PercentInUse (+0x70). **Correction to the task's expected surface —
  VolumeFlags is never read.**
- **Geometry install** `FUN_18000f050` @ :12048–12179 (param_1 = the CExFatQuickSearchEx):
  volume start sector = base + found offset @ :12083; cluster-heap base (+0x50) =
  ClusterHeapOffset(DBR+0x58) + volume start @ :12110; sectors/cluster (+0x4c) =
  `1 << DBR[+0x6D]` @ :12111; root cluster (+0x104) = DBR[+0x60] @ :12112;
  **working cluster count (+0x100) = max(ClusterCount(DBR+0x5C), (1<<BytesPerSectorShift)·FatLength(DBR+0x54)/4)**
  @ :12114–12119 (i.e. max of the declared count and the FAT-capacity-derived count — the
  prior docs did not mention this max rule); bytes/cluster (+0x108) @ :12123–12124; volume
  length (+0x7a0) = device sectors − start @ :12105; log2 cluster size / log2 sector size at
  +0x7a8/+0x7ac @ :12103–12104 (counted by halving loops @ :12089–12102); a one-cluster
  buffer is allocated at +0x7b0 @ :12125–12127; the root directory's first cluster is read
  via `(root−2)·SPC + heap` @ :12130–12138.
- **Complete-line volume open** `FUN_180004680` @ :2889–2984: gated on partition FS code
  `param_1+0x10 == 7` @ :2927; reads DBR at sector 0 (buffer sized by the device sector-size
  getter, default 0x1000) @ :2937–2944; validates via `FUN_180021e80` @ :2953; stores sector
  size (+0x230) and VolumeLength from DBR+0x48 (+0x238) @ :2955–2957; reads the root cluster
  `(FirstClusterOfRootDir(DBR+0x60) − 2)·2^SPCShift(DBR+0x6D) + ClusterHeapOffset(DBR+0x58)`
  @ :2962–2971 and hands it to the bitmap loader (§4) @ :2974–2976. The raw sector loop of
  the deep scan re-checks the signature per sector as `buf[0x1FE] == 0x55 && buf[0x1FF] == 0xAA`
  @ :3483–3485 (`FUN_180005080`), then re-validates with `FUN_180021e80` and inits the walk
  context `FUN_18002c0b0` @ :3486–3493.

## 3. FAT table

- **Entry width 4 bytes**: `FUN_180021c60` reads `*(int *)(window + (cluster & 0x3ffff) * 4)`
  @ :28148/:28158 — 1 MiB window = 262,144 entries. There is **no per-entry "in-use bit at
  bit 0"** — the only special value tested is **0 = free** (`if (iVar4 == 0)` @ :28160).
  **Correction to the task's hypothesis.**
- **Windowed accessor** `FUN_180021b10` @ :27960–28034 (object at searcher+0xd0 in the quick
  line, initialized with FAT start = FatOffset(DBR+0x50)+volume start and length =
  FatLength(DBR+0x54) @ :12120–12122): 1 MiB buffers (0x100000) @ :27996; window-aligned
  sector for entry `c` = `((c·4)/sector_size) & ~(window_sectors−1) + FAT_start` @ :28062–28065;
  windows are tracked in an ordered interval map; when a window is absent a new one is read,
  and once **≥ 9 windows** are live the first (oldest) node's buffer is reused @ :28088–28097
  (≈8 MiB FAT cache).
- **Next-cluster semantics** `FUN_180021c60` @ :28039–28166: entry 0 (free) → sets the
  caller's flag byte and returns **cluster+1** @ :28160–28163 — the engine treats a broken
  (zero) FAT link as "continue contiguously"; no windows → −1 @ :28058–28059.
- **Chain walk** `FUN_18000fe80` @ :12700–12919: cluster→sector `(c−2)·SPC + heap_base`
  @ :12766 (initial, incl. device start) and @ :12771–12772 (loop); guard
  `0xfffffff3 < cluster−2` terminates — valid chain clusters are **2..0xFFFFFFF5**, so any
  value ≥ 0xFFFFFFF6 (bad cluster 0xFFFFFFF7 and the EOC family ≥ 0xFFFFFFF8 alike) ends the
  walk @ :12770; the EOC canonicalization is done one level up in the callers:
  `if (working_cluster_count <= next) next = 0xFFFFFFFF` @ :12906–12908 (quick walk),
  @ :45037–45039 (run-list build), @ :42237–42239 (deleted-dir walk). Budget guard = remaining
  bytes decremented by bytes/cluster @ :12901/:12911; device-read failure aborts @ :12778.
  **There is no `< 0x10000` chain-length guard in the exFAT engine** (the guard family is:
  cluster range above, byte budget, and a 0x10000000 cap for deleted-dir chains, §7).
  **Correction to the prior docs' FAT-engine-analogy guess.**
- Cancel checks via the controller at object+0x850 (vtable +0x10, +0x88) @ :13075–13080.
- The FAT is followed only when a per-file flag says so: the walk reads the next entry unless
  a "NoFatChain" flag (param_8, from the stream's NoFatChain bit, §5) is set and the volume
  flag at +0xf8 is clear @ :12902–12905; NoFatChain runs are materialized without FAT
  consultation (§5, run-list builder).

## 4. Allocation bitmap dentries (0x81/0x82)

- **On-disk bitmap load** `FUN_18001e2e0` @ :24675–24728: scans the root-directory cluster
  buffer **at 8-byte stride** for type byte **0x81** @ :24696 (only the first bitmap; 0x82 is
  never loaded by this path); reads FirstCluster u32 @ dentry+0x14 (:24711) and DataLength
  u64 @ dentry+0x18 (:24697); allocates `ceil(DataLength/sector_size)·sector_size` bytes and
  reads the bitmap from `(FirstCluster−2)·SPC + heap_base` for that many sectors @ :24697–24712;
  output pair {buffer, DataLength−1} at searcher+0x120/+0x128 @ :24714.
- **Complete-line parse** `FUN_18001ec60` case 0x81 @ :25557–25574 (validity
  `FUN_18001e1d0` @ :24612–24632): FirstCluster−2 < 0xFFFFFFF4, DataLength/cluster <
  cluster count, `(DataLength>>shift)+FirstCluster < 0xFFFFFFF6`, and dentry bytes **+2..+0x13
  all zero** @ :24625–24627 (BitmapFlags at +1 is *not* checked); on hit: ctx+0x60 |= 2,
  ctx+0x68 = DataLength·8, cluster-count tracker updated @ :25566–25570. Case 0x82 @
  :25575–25597 (validity `FUN_18001e240` @ :24637–24657: same cluster/length bounds and
  **+1..+0x13 all zero**): ctx+0x60 |= 4, ctx+0x6C = FirstCluster, ctx+0x70 = DataLength
  @ :25585–25590.
- **Up-case table: NOT parsed.** The engine has no upcase-table code at all — grep over the
  whole decompile finds zero "upcase" strings, no CRC-32 polynomial (0xEDB88320 etc.), and
  no TableCheckSum validation. Both 0x81 and 0x82 are treated as allocation-bitmap
  descriptors; the quick line consumes only the 0x81 one. **Correction to the task's
  expected "Up-case table 0x81/0x82/0x83" surface: volume label is 0x83, bitmaps are
  0x81/0x82, and up-case (also 0x81/0x82 per spec) is never distinguished or read.**
- **In-memory "build bitmap" (per-SECTOR bits)**: set-bits `FUN_18001bba0` @ :22618–22640
  (`buf[(base+idx)>>3] |= 1<<((base+idx)&7)`, bit limit at +0x10, rebase at +0x50, count
  parameter); bit test `FUN_18001bc50` @ :22665–22679 with secondary-map fallback
  `FUN_18001bc10` @ :22645–22660 (bitmap object slot +0xC's vtable +0x20). Marked from live
  files by `FUN_180010b10` @ :13330–13410 (quick line; first cluster @ :13346, each extent
  cluster @ :13385) and inside the run-list builder @ :45026–45032 / :45116–45124
  (bitmap object at walk-context +0xd0, enable flag at +0xd8). This is the
  CQuickSearchAndBuildBitmap behavior: the quick scan mirrors allocation **while walking
  dentries**, then uses the mirror for deleted viability (§7).
- **Use in the scan**: the on-disk bitmap buffer (root 0x81) is used to seed the mirror;
  the build bitmap is consulted for (a) deleted-entry viability (§7) and (b) the run-list
  builder's used-cluster skip loop `FUN_18001bc10` @ :45000–45013.

## 5. Dentry model: File 0x85 / Stream 0xC0 / Name 0xC1 (and label 0x83)

All dentries are 0x20 bytes; **type byte low 7 bits = class, bit 7 (0x80) = InUse** (clear =
deleted). Engine type dispatch is `(t−k)&0x7F == 0` style throughout (e.g. @ :1845–1863).

- **Parser state machine (quick line)** `FUN_18001e870` @ :25043–25128, iterating 0x20-strided
  entries over one cluster (state area = 0x440 bytes at walk-ctx+0x10, zeroed per file set):
  - **File (0x05/0x85)** @ :25078–25093: resets state; SecondaryCount u8 @ +1 stored as a
    countdown @ :25086; **FileAttributes u16 @ +4** @ :25087; **Create/LastModified/LastAccessed
    u32 @ +8/+0xC/+0x10** (FAT-style packed) @ :25088–25090; InUse = `type>>7` @ :25085;
    deleted flag = `~type>>7` @ :25092; the set's cluster sector recorded @ :25091.
    **The 10 ms increments and UTC-offset bytes (+0x14..+0x17) are never parsed by any
    engine path — correction to the task's expected surface.**
  - **Stream Extension (0x40/0xC0)** @ :25094–25112: requires the File dentry to be the
    immediately preceding entry (`counter == 1`, state == 1) **and its InUse bit to equal the
    File's** @ :25097–25098 — live streams pair with live files, deleted with deleted;
    then **DataLength u64 @ +0x18** @ :25102, **FirstCluster u32 @ +0x14** @ :25103,
    **NoFatChain = (GeneralSecondaryFlags(+1) >> 1) & 1** @ :25104, **ValidN =
    FileNameLength u8 @ +3** @ :25105; SecondaryCount countdown decremented @ :25099.
  - **File Name (0x41/0xC1)** → `FUN_18001e530` @ :24779–25038: requires InUse parity with the
    File @ :24813, state ≥ 2 @ :24814, and the fragment to be **consecutive** (state ==
    running dentry counter) @ :24815; appends up to **15 UTF-16 chars read from dentry+2**
    @ :24824–24830 — note the engine reads the fragment from **+2**, whereas the exFAT spec
    puts a reserved byte at +2 and the name at +3 (verified twice: validator `FUN_180003030`
    @ :1817 walks `+2+2i`, accumulator @ :24830 converts from `(LPCWSTR)(param_2 + 2)`;
    document the engine's off-by-one as reference behavior). Conversion is
    WideCharToMultiByte with codepage **0xFDE9 (65001, UTF-8)** @ :24048 — `FUN_18001d350`
    @ :24042–24062; accumulated into a 1023-byte name buffer at ctx+0x41 @ :24824.
    A NUL in the last char slot (+0x1E) terminates the set early @ :24833. Completed sets:
    files appended to a std::list at ctx+0x458 (`FUN_180020c00` @ :26990–27011);
    directories inserted into a std::map keyed by **FirstCluster** at ctx+0x468
    (`FUN_180020d00` @ :27053+) @ :24842–24844/:24923. State resets after each set @ :25033–25034.
  - **Volume Label (0x03/0x83)** @ :25062–25067: type must be exactly 0x03/0x83 (`& 0x60 == 0`)
    and pass `FUN_18001e120` @ :24573–24607, else **the whole directory walk fails**
    (uVar2 = 0 → chain walk stops, @ :25069–25071). `FUN_18001e120`: VolumeLabelLength u8 @
    +1 < 0xE @ :24582; UTF-16 label chars @ +2 each validated by a 256-entry table at
    0x18004a150 (chars ≥ 0x100 pass) @ :24586–24588; trailing bytes to +0x1F zero @ :24592–24601.
  - **0x81/0x82**: skipped in this walker @ :25117–25119.
  - **Default**: unknown type byte **< 0x90 fails the walk**; ≥ 0x90 is skipped @ :25074–25076.
- **Stand-alone dentry validators** (used by the deleted-set detector and the complete scan):
  - File `FUN_180002f90` @ :1779–1803: SecondaryCount 2..18 (`(sc−2) < 0x11` @ :1787);
    timestamp plausibility on Create (@ +8) directly @ :1787–1791 and on LastModified (@ +0xC)
    and LastAccessed (@ +0x10) via `FUN_180002f40` @ :1756–1774 — day bits ≠ 0, month 1–12,
    hour ≤ 23, minute ≤ 59, 2-second count < 30 (the FAT packed-u32 bit layout
    2s:5|min:5|h:5|day:5|mon:4|yr:7); Reserved u16 @ +6 == 0 @ :1795; reserved +0x19..+0x1F
    zero @ :1795–1797. **Correction to fat-exfat-engine-algorithms-v2.md §3, which
    mislabels `(t−5)&0x7F` as the "allocation-bitmap dentry" — it is the File (0x85)
    dentry.**
  - Stream `FUN_180003090` @ :1853–1859: reserved +2, +6/+7, +0x10..+0x13 zero, and
    FirstCluster u32 @ +0x14 must be **≠ 1 and < 0xFFFFFFF7** (valid = 0 or 2..0xFFFFFFF6)
    — **correction to algorithms-v2.md, which inverted the polarity ("must be 1 or ≥
    0xFFFFFF7"); the complete-line variant `FUN_18001e080` @ :24545–24568 confirms the same
    bounds and additionally bounds ValidDataLength u64 @ +8 and DataLength u64 @ +0x18 by the
    cluster count, and applies a NoFatChain containment rule** (`FirstCluster == 0 ||
    NoFatChain clear || FirstCluster + length-in-clusters < 0xFFFFFFF6` @ :24558–24561).
  - Name `FUN_180003030` @ :1808–1832: GeneralSecondaryFlags @ +1 must be 0 (`& 3 == 0` and
    `< 4`) @ :1814; u16 at +2 ≠ 0 @ :1814; 15-char walk at +2 with an invalid-pair rule
    (low byte 0 AND table[PTR_180045a00][high byte] == 0 → invalid) @ :1820–1822; NUL
    terminates validly @ :1817–1819.
  - Label-triple rule `FUN_180003090` @ :1847: a 0x03/0x83 entry is accepted (as a set anchor)
    only when entry[+0x20] == 0x81 and entry[+0x40] == 0x82 — the canonical root prologue
    {Volume Label, Bitmap, Up-case/Bitmap2}.
- **SetChecksum** `FUN_18001eba0` @ :25153–25198 — the only checksum the engine computes:
  u16 at File+2; checksum = for each byte i in the set (length `(SecondaryCount+1)·0x20`),
  skipping i ≤ 2: `acc = (acc >> 1 | acc << 15) + byte[i]` (ROR16 then add) @ :25172.
  For **deleted sets (type 0x05)** a second accumulator runs in parallel with the type bytes
  **repaired to live values** — 0x85 at i=0, 0xC0 at i=0x20, 0xC1 at every 0x20 boundary
  @ :25173–25187 — and the set passes if **either** accumulator equals the stored checksum
  @ :25194. Verified in the complete line at `FUN_18001fef0` @ :26291.
- **Timestamps → result model**: the three u32 fields are split and converted with
  `DosDateTimeToFileTime(date = hi16, time = lo16)` — Create @ :45174–45180, LastModified
  @ :45181–45187, LastAccessed @ :45188–45194 (in the props builder §9). **No 10 ms/UTC
  handling exists anywhere.**
- **Run lists / NoFatChain contiguous runs** `FUN_1800361b0` @ :44899–45130 (returns a 0x48
  `CExFatDataRunList`, vftable @ :44963): runs are `{heapRelativeStart = cluster−2, count}`
  pairs appended via vtable slot +0x38 @ :45017–45020; FAT-chained files get one run per FAT
  step; **NoFatChain files (or files whose first FAT entry is free) get the contiguous
  extension loop** @ :45041–45092 — it advances while the next sequential cluster's FAT entry
  is free, stops at an owned cluster, and sets the out-flag `*param_3 = 1` ("recovered
  heuristically") on any skip/repair (:45011, :45055, :45070, :45075); single-run form for
  the remaining case: count = ceil(DataLength/bytes_per_cluster), one run @ :45109–45115.
  **After an EOC value the chain does not stop if the byte budget remains: next = previous+1**
  @ :45093–45095 — the engine continues contiguously until DataLength is exhausted (same
  fallback in the deleted-dir walker @ :42240–42242). Grading consequence in §7.

## 6. Deleted detection

- **InUse bit**: deleted = type byte with bit 7 clear (0x05 File / 0x40 Stream / 0x41 Name);
  the engine's per-set deleted flag is `~type >> 7` @ :25092 and the raw byte is carried at
  state+0x25 @ :25085. **Confirmed: 0x80 bit clear = deleted.**
- **Re-pairing**: identical machinery for live and deleted sets — Stream requires the
  preceding File with the **same InUse bit** @ :25097–25098, Name fragments likewise @ :24813;
  a deleted File whose Stream is live (or vice versa) is simply never paired — the state
  resets on mismatch @ :25108–25110, so both fragments are dropped. "Both fragments survive"
  means: all three members carry the same bit-7 value and sit consecutively (counter rules
  @ :24815 and :25097).
- **Deleted-set detector** `FUN_180003390` @ :1971–2326: walks the dentry region validating
  each entry (File @ :2097–2103, Stream @ :2105–2112, Name @ :2113–2127), binning them into
  three std::lists; **success = >2 valid dentries AND all three lists non-empty** (a complete
  {file, stream, name} multiset exists) @ :2093–2094, or the terminal adjacency rules: live
  Stream followed by Name @ :2202–2204, deleted Stream (0x40) followed by deleted Name (0x41)
  @ :2205–2207, Name followed by a zeroed hole or another Name @ :2208–2219. When a failing
  (e.g. zeroed) entry follows accumulated names, `FUN_180003120` @ :1882–1966 checks that the
  entry *before* the hole was a Stream or Name (set terminated cleanly) @ :2133–2147.
- **Deep-scan classifier** `FUN_18001f700` @ :25877–26172: 3-dentry raw typing + the detector
  + timestamp field comparison (`FUN_18001f4f0` @ :26079–26097, comparing year/month/day/
  hour/min/sec fields of two u32 timestamps), logging
  `"********************NeedBreakFDT:sec:%lld"` @ :26127 — the broken-FDT marker used when a
  raw sector turns out to be a deleted directory fragment.
- **Complete-line salvage**: standalone Stream dentries are registered even without a File
  head (`FUN_180029280` @ :25536–25544), Name fragments likewise (`FUN_180029440` @ :25546–25555,
  tolerated when invalid if ≥5 valid entries were already seen in the cluster @ :25549–25551);
  complete raw sets are copied whole — `(SecondaryCount+1)·0x20` bytes @ :26344–26346 — into
  a map keyed by the set's start address, with overlap dedupe (`FUN_1800203a0`) @ :26396–26411.

## 7. Deleted viability

- **Hard gates in the props builder** `FUN_180036660` @ :45135–45223: DataLength == 0 → no
  props object at all @ :45148–45150; names starting with `"._"` → dropped @ :45151–45152.
- **Allocation cross-check** (complete line) `FUN_180032df0` @ :41879–42280: for a deleted
  set (node+0x1D == 0 @ :42070), the first cluster's sector is tested against the build
  bitmap (`FUN_18001bc50`) and a secondary map; if the cluster is **allocated**, the set goes
  through extra handling (flag 2 written at props+0x6C when a controller flag at +0x98 is set
  @ :42081–42083) and, on the grade-4 path, the props are rebuilt with the second
  (FAT-strict) run-list mode @ :42086–42102 — i.e. allocated-over deleted entries are
  downgraded rather than silently listed.
- **Grading**: node grade byte at +0x71; the run-list builder's out-flag ("chain repaired /
  contiguous fallback used") forces **grade 4**, or degrades grade-3 entries by setting
  0x40 bits on the +0x73 flag byte @ :45207–45216 (quick) and @ :42094–42102 (complete).
  The listing callback receives the node (§9) — destroyed files whose extents are fully
  overwritten are not dropped here; the drop is via the DataLength/name gates above and the
  rebuild path.
- **Deleted directories**: unnamed (empty-name) ones get the synthetic name
  `"LostDir%d"` (printf with the first cluster) @ :42033–42048 (complete) and @ :5178–5185
  (the other materializer `FUN_180007550` @ :5071–5348); their chains are walked recursively
  with a **DataLength cap of 0x10000000 (256 MiB)** @ :42216, cluster by cluster with the
  EOC→+1 contiguous fallback @ :42236–42242 and the same FAT/cluster-count clamps
  @ :42236–42239.
- **What is listed vs dropped**: listed = paired sets passing the name/size gates; dropped =
  empty files, `._`-prefixed names, unpaired single fragments (state reset), sets whose
  stream failed the reserved/FirstCluster gates, and walk-failing clusters (unknown type < 0x90).

## 8. Directory walk

- Root directory located from FirstClusterOfRootDirectory (DBR+0x60) via the heap
  translation `(c−2)·SPC + heap_base` (@ :12130–12133, :2962–2971). No dot/dotdot entries
  exist in exFAT and the engine has none (no such handling in the parser or walker).
- **Recursion**: found directories are inserted into a map keyed by FirstCluster (dedupe by
  construction), merged with the file list — **directories first (map order = ascending
  FirstCluster), then files in discovery order** @ :13015–13073 — and subdirectories are
  queued in the queue walker; already-queued/walked sectors are caught by the visited
  interval map at +0x7d8 @ :11633–11688 (cycle protection; re-encountered directories attach
  to the existing node instead of re-walking). Cancel is checked per found entry @ :13075–13081;
  progress percent via the queue walker @ :12680–12689.
- **NoFatChain directories** are walked like files: the dentry parser gives them the same
  set pipeline; the complete line materializes their cluster list contiguously with the
  FAT-collision stop @ :42216–42268.
- Chain budget = remaining bytes (caller-provided), decremented by bytes/cluster @ :12901 —
  so a directory's walk stops after DataLength bytes even if the FAT chain continues.
- Recycle bin: `_stricmp(name, "$RECYCLE.BIN")` @ :13121/:13243 (quick materializer) and
  :42135 (complete, via the parent chain); `$RECYCLE.BIN` paths collected at +0x7e8
  @ :13246–13255; `$I…`/`$R…` pairing via `FUN_1800028b0` @ :1380–1537 (name starts `#`/`$` +
  `I`, extension stripped, no `_`, 8 chars, and a size getter > 0x3FF @ :1491–1495) and
  `FUN_180002b90` @ :1544–1778 (`$R`-names tested against the literal
  `"$RmMetadata$Reparse$Repair"` via substring search @ :1599–1624); the pairing map is
  keyed by start sector at +0x7d8-family fields @ :13457–13489 (`FUN_180010cc0`).

## 9. Result model and NTFS-class reuse

- **Props object** = `CExFatFileProperties` (0xB8 bytes), built in `FUN_180036660` @
  :45155–45171 (defaults) — vtable slots observed: SetName @ vt+8 @ :45195, SetFirstCluster @
  vt+0x28 @ :45172, SetAttributes @ vt+0x40 @ :45173, mark-deleted @ vt+0x70 @ :45199–45201.
  Field offsets observed: size at +0x28 (@ :45196, also read directly @ :12615/:13105),
  create/mod/access FILETIMEs at +0x34/+0x3C/+0x44 @ :45180–45194, name at +0x29-ish region
  (state value+0x29 → props via SetName), deleted byte at +0x59 @ :45198, flags byte at
  +0x72 (bit 2 used in viability gates @ :42066/:42199), +0x6C u16 flag (recycle/controller
  state @ :42082). A separate **node** object (from `FUN_180017c80`, ≥0xB8) carries props at
  +0x30, cluster sector at +0x58, grade at +0x71, sub-flags at +0x72/+0x73, parent at +0x28
  region, start sector at +0x50 (@ :42084).
- **Extent model = CExFatDataRunList (0x48)**, runs `{cluster−2, count}` (§5), attached to
  props via `FUN_1800214d0` @ :45205 and released immediately (refcounted handoff).
- **NTFS-class reuse — verified in-binary**: the shared properties library is compiled into
  exFATSearchDLL: `CNoneResidentNTFSDataRunList::vftable` @ :45510/:46016/:46474,
  `CResidentNTFSDataRunList::vftable` @ :45523/:45967/:46487, `CNTFSFileProperties::vftable`
  ctor sites @ :46263/:46571 (+RTTI type-descriptor use @ :46186, dynamic-cast style checks at
  :46198), `CNTFSFileRecordDataRunsAttribute::vftable` @ :53803,
  `CNTFSFileRecordFileNameAttribute::vftable` @ :54612. The engine constructs
  CExFatFileProperties for results but the shared IFileProperties/CFileNode/CFileSystemNode
  family (CFileNode @ :19486+, CFileSystemNode @ :19586+) is the same library compiled into
  every engine — the engine→DRWUI handoff is by object (matches the finding in
  fat-exfat-engine-algorithms-v2.md §4, re-confirmed here).
- **Reporting callback**: the controller object at searcher+0x20, vtable slot +0x28, called
  as `cb(controller, props, 4, &flag, …)` — result type code **4** — @ :13192–13194; the
  deep sub-volume detector uses the same type 4 @ :29810–29816. Callback returning 0 releases
  the node @ :13195–13199.
- **Tree/path reconstruction**: the queue walker `FUN_18000f970` @ :12459–12695 rebuilds full
  paths by concatenating the parent-chain names (std::string map at DAT_1800632f0 with
  cluster-keyed insert `FUN_18001c1a0` @ :12622–12635, the cluster→name map
  `FUN_18001c040`/`DAT_1800632c0` @ :12780). Orphan/deleted directories land under the
  synthetic **"LostDir%d"** roots (§7) — **"File Path Lost" does not exist in this DLL**
  (grep over the whole decompile: no such string; it is a DRWUI-side label, cf. REF-NTFS.md
  §8). Grading inputs = the grade byte +0x71 and sub-flags +0x72/+0x73 (§7).

## 10. Quick vs Complete; tinyxml2

- **Quick (CExFatQuickSearch, 0x8E0)**: DBR probe over the candidate-offset table (§2),
  on-disk allocation bitmap load (§4), FAT-windowed chain walk of live directories from the
  root, one props node per found file set, run lists with the contiguous/EOC fallback,
  build-bitmap marking of live files, recycle-bin detection, progress/cancel callbacks.
  Deleted sets encountered inside walked directories are materialized by the same
  per-directory pass (the paired/live-deleted machinery of §5–§6 runs in the same parser).
- **Complete (CExFatCompleteSearch, 0x420)**: volume open at sector 0 with the FS-code-7
  gate (§2); raw per-cluster scanning (`FUN_180005080` @ :3373–3708) through the walk
  context `FUN_18002c0b0` (init @ :3493/:2961) and the cluster dentry scanner
  `FUN_18001ec60` (label+bitmap1+bitmap2 accumulation with the flags-&-7 completion check
  @ :25687–25692 → found-volume handoff `FUN_180023a40` @ :29623–29855, incl. a
  sub-volume FAT-window init @ :29845 and a 0x1f400001 span bound @ :29842); raw deleted-set
  copies with SetChecksum verification (§5); deleted-set processing with the allocation
  cross-check, grade downgrade/rebuild (§7); recursive deleted-directory chain walking with
  the 256 MiB cap; "NeedBreakFDT" sector classification for deep scan.
- **Embedded XML = the extension filter.** `FUN_180038720` @ :47087–47525 loads
  **`FileFilter.xml`** (path built as `"%sFileFilter.xml"` beside the DLL @ :47165, opened
  `"rb"` @ :47209, failure → `"Failed to open file"` @ :47244) through the embedded
  **TinyXml** (`TinyXml::TiXmlDocument::vftable` @ :47175; the parser family spans
  :46982–:48150+). Parsed model: elements `"FileCategory"` @ :47262 with attributes
  `"iconIndex"` (atoi) @ :47277–47280, `"FileType"` @ :47297, `"Description"` @ :47328
  (a `"TIFF"` special case @ :47343), and `"Extention"` [sic — vendor typo] @ :47347/:47407
  whose values are uppercased (`_strupr` @ :47430) and collected into a global map
  @ :47440. **The engine only reads XML; it never writes XML.**
- **Other config**: `FilterFolder.ini` → `GetPrivateProfileStringA("Filter",
  "FATFilterName", …)` @ :1140 (loader `FUN_1800022b0` @ :1100–1167; matcher
  `FUN_180002540` @ :1174+). Logs: `c:\log\dwExfat.log` existence probe @ :2511;
  `"%s\log\DelexFat.log"` (deleted-scan log path) @ :5501 (`FUN_180007d00` @ :5435–5515).
- **Hash usage**: a genuine **FNV-1a 64** (init 0xcbf29ce484222325, ×0x100000001b3) appears
  @ :13667–13673 — string-keyed map hashing in the path/result machinery (capa's "FNV hash"
  confirmed; its "parse credit card information" rule remains a false positive on the
  carving-signature loop, as the family doc notes).

## 11. UNRESOLVED ledger (never invent)

1. **PTR_180045a00 table contents** (name-fragment high-byte validity table, §5) — the table
   bytes are not present as data in the .c listing; only its use (@ :1821, :2120, :24423,
   :26742) is verified. Same for the label char table at 0x18004a150 (@ :24588).
2. **Who sets the +0x808 "probe offset 0 first" flag** (§2) — the flag's writer was not
   traced (it gates whether candidate 0 is tried before the backup candidates).
3. **Exact identity/layout of the 0x138 accumulator context** in `FUN_18001ec60` (§5
   complete-line parser) — field defaults read (@ :25236–25289: +0x30 = 0xFFFFFFF6,
   +0x38 = 0x200, +0x3C = 0x2000000, +0x64 = 2) but only partially attributed.
4. **props+0x6C = 2 flag semantics** (§7) — written under a controller condition; consumer
   not traced end-to-end.
5. **param_8 pair of FUN_180010310** (passed as `(props+0x58 low byte, uVar21)` @ :12675–
   :12677; consumed as "skip recycle-bin list add" @ :13245) — its exact meaning (an
   inherited-mode bit pair) is not fully decoded.
6. **FUN_180005080's full sector-iteration order** (complete-line driver) — the head, DBR
   branch and walk-context calls are verified (@ :3373–3708 summary in §10); the complete
   loop bounds over the heap were not read line-by-line this session.
7. **Up-case table** — definitively not parsed (§4); whether any downstream component
   (outside this DLL) reads it is out of scope here.
8. **VolumeFlags / FileSystemRevision / serial / PercentInUse / DriveSelect** — verified
   unread by this engine (§2); any DRWUI-side display of them would live outside this DLL.
9. **FNV-1a's exact map** (@ :13667) — verified in-binary; the mapped key type not decoded.

## 12. Corrections to prior docs (all verified in [XF] this session)

| # | Prior claim | Correction | Evidence |
|---|---|---|---|
| 1 | (task/§2 open question) backup DBR at 12 or 65536 | **+12 sectors** (candidates 0xC/0x40C/0x80C/0x800C with −0xC adjustment); 65536 absent | ([XF] FUN_18000edd0 @ :11991, :12026–12030) |
| 2 | algorithms-v2 §3: `(t−5)&0x7F` = "allocation-bitmap dentry" | It is the **File (0x85) dentry** validator (SecondaryCount/timestamps/reserved) | ([XF] FUN_180003090 @ :1848–1849; FUN_180002f90 @ :1779–1803) |
| 3 | algorithms-v2 §3: stream "u32@+0x14 must be 1 or ≥ 0xFFFFFF7" | Inverted: FirstCluster must be **≠ 1 and < 0xFFFFFFF7** (0 or 2..0xFFFFFFF6) | ([XF] FUN_180003090 @ :1857–1859; FUN_18001e080 @ :24552–24553) |
| 4 | algorithms-v2 §3: 0x83-triple "+0x20 must be 0x81 (TX), +0x40 must be 0x82 (label)" | Confirmed sequence {0x83, 0x81, 0x82} = {Volume Label, Bitmap, second 0x82 structure}; the 0x82 slot is treated as a bitmap descriptor, never as up-case | ([XF] FUN_180003090 @ :1847; FUN_18001e1d0/FUN_18001e240 @ :24612/:24637) |
| 5 | fat-exfat-engine-internals: "exFAT uses a FAT-like table, no chains for contiguous files" plus implied chain-length guard family | No `< 0x10000` guard; guards are cluster range [2, 0xFFFFFFF5], byte budget = DataLength, 256 MiB deleted-dir cap; free FAT entry (0) → contiguous continuation, and **EOC also → contiguous continuation while budget remains** | ([XF] FUN_18000fe80 @ :12770, :12901–12908; FUN_1800361b0 @ :45093–45095; FUN_180032df0 @ :42216, :42240–42242) |
| 6 | Task §3 hypothesis "in-use bit (bit 0 of entry)" | No bit-0 in-use bit; FAT entry 0 = free is the only special value | ([XF] FUN_180021c60 @ :28160–28163) |
| 7 | Task §5 expectation of 10 ms/2 s deltas + UTC offset fields | The engine parses only the three packed u32 timestamps (via DosDateTimeToFileTime); +0x14..+0x17 are never read | ([XF] FUN_18001e870 @ :25088–25090; FUN_180036660 @ :45174–45194) |
| 8 | Task §5 expectation "up-case table dentry parsing + TableCheckSum" | No upcase/any-checksum code beyond the File-set SetChecksum (which *is* verified, with deleted-type repair) | ([XF] FUN_18001eba0 @ :25153–25198; grep: no upcase/CRC-32) |
| 9 | exfat-deep-dive: complete-searcher size unstated | **0x420** bytes | ([XF] DWCreateEXFATSearcher @ :17) |
| 10 | algorithms-v2 §3 "walks entries BACKWARD from the stream dentry" (FUN_180003120) | Backward by exactly one slot: it checks the single entry at −0x40 to confirm the set ended on a Stream/Name member | ([XF] FUN_180003120 @ :1905, :1914–1931) |

## Port-relevant constants table

| constant | meaning | citation |
|---|---|---|
| 0x420 / 0x8E0 | complete / quick controller object sizes | ([XF] DWCreateEXFATSearcher @ :17; DWCreateEXFATQuickSearcher @ :32) |
| +0x88 | embedded CExFatQuickSearchEx (base CQuickSearchAndBuildBitmap) inside quick object | ([XF] FUN_18000db40 @ :43, :11120–11131) |
| {0, 0xC, 0x3F, 0x4B, 0x400, 0x40C, 0x800, 0x80C, 0x8000, 0x800C}; odd → −0xC | DBR probe candidates; backup = +12 sectors | ([XF] FUN_18000edd0 @ :11983–11996, :12026–12030) |
| 0xAA55 @ +0x1FE; "EXFAT   " @ +3; 53 zero bytes @ +0x0B | DBR magics | ([XF] FUN_18000edd0 @ :12005–12016; :3483–3485) |
| +0x48/+0x50/+0x54/+0x58/+0x5C/+0x60/+0x6C/+0x6D/+0x6E | VolumeLength/FatOffset/FatLength/ClusterHeapOffset/ClusterCount/FirstClusterOfRootDir/BytesPerSectorShift/SectorsPerClusterShift/NumberOfFats | ([XF] FUN_18000edd0 @ :12017–12025) |
| shift ∈ [9,12]; shifts sum < 0x1A; NFats ∈ {1,2}; root > 1 | DBR gates | ([XF] FUN_18000edd0 @ :12017–12022) |
| cluster count = max(ClusterCount, FatBytes/4) | working cluster count | ([XF] FUN_18000f050 @ :12114–12119) |
| (c−2)·SPC + heap | cluster→sector translation | ([XF] FUN_18000fe80 @ :12771; FUN_18000f050 @ :12131) |
| 4 B entries; 1 MiB windows; ≥9 windows → evict oldest; entry & 0x3FFFF | FAT accessor | ([XF] FUN_180021b10 @ :27996; FUN_180021c60 @ :28088–28097, :28148) |
| FAT entry 0 → next = c+1 (+flag); next ≥ cluster count → 0xFFFFFFFF; chain clusters 2..0xFFFFFFF5 | FAT chain semantics | ([XF] FUN_180021c60 @ :28160–28163; FUN_18000fe80 @ :12770, :12906–12908) |
| 0x20 | dentry size | ([XF] FUN_18001e870 @ :25054–25057) |
| type bit 7 | InUse (clear = deleted) | ([XF] FUN_18001e870 @ :25085, :25092) |
| 0x03/0x83, 0x05/0x85, 0x40/0xC0, 0x41/0xC1, 0x81/0x82 | label / file / stream / name / bitmap(+upcase slot) classes, `(t−k)&0x7F` dispatch | ([XF] FUN_18001e870 @ :25061–25119) |
| File: +1 sec-count (2..18), +4 attrs u16, +8/+0xC/+0x10 ts u32, +2 SetChecksum u16; +0x14..+0x17 unread | File dentry layout (engine view) | ([XF] FUN_180002f90 @ :1787–1797; FUN_18001e870 @ :25086–25090) |
| Stream: +1 flags (bit1 = NoFatChain), +2 reserved, +3 ValidN, +8 ValidDataLength u64, +0x14 FirstCluster u32, +0x18 DataLength u64; reserved +6/+7/+0x10..0x13 zero | Stream dentry layout | ([XF] FUN_18001e870 @ :25099–25105; FUN_18001e080 @ :24551–24561) |
| Name: +1 flags (must be 0), +2 15×UTF-16 (engine reads from +2), +0x1E last-char NUL | Name dentry layout | ([XF] FUN_180003030 @ :1814–1822; FUN_18001e530 @ :24825–24833) |
| Label: +1 length < 0xE, +2 UTF-16 label, trailing zero to +0x1F | Volume label layout | ([XF] FUN_18001e120 @ :24582–24601) |
| ROR16+add over bytes 3..set-end; deleted sets re-checksummed with repaired type bytes 0x85/0xC0/0xC1 | SetChecksum | ([XF] FUN_18001eba0 @ :25172–25194) |
| UTF-8 (cp 65001) conversion, ≤15 chars/fragment, 1023-byte name buffer | name assembly | ([XF] FUN_18001d350 @ :24048; FUN_18001e530 @ :24824) |
| 0x440 @ walk-ctx +0x10 | parser state area; +0x41 name, +0x450 counter, +0x458 files list, +0x468 dirs map | ([XF] FUN_18001e870 @ :25080–25081; FUN_18001e530 @ :24842–24844, :24923) |
| ≥3 valid + all 3 lists non-empty; stream→name adjacency; entry-before-hole is stream/name | deleted-set detector rules | ([XF] FUN_180003390 @ :2093–2094, :2202–2219; FUN_180003120 @ :1905–1931) |
| DataLength==0 drop; "._" prefix drop; first-cluster allocated → downgrade/rebuild; grade 4 / 0x40-flag degrade | deleted viability + grading | ([XF] FUN_180036660 @ :45148–45152; FUN_180032df0 @ :42066–42102; FUN_180036660 @ :45207–45216) |
| 0x10000000 | deleted-dir chain walk budget cap | ([XF] FUN_180032df0 @ :42216) |
| "LostDir%d" | synthetic deleted-directory root name (no "File Path Lost" in this DLL) | ([XF] FUN_180032df0 @ :42041; FUN_180007550 @ :5182) |
| cb(controller, props, 4, …) via vt+0x28 | found-result reporting, type code 4 | ([XF] FUN_180010310 @ :13192–13194) |
| "$RECYCLE.BIN", "$I"/"$R" (8 chars, no "_", size > 0x3FF), "$RmMetadata$Reparse$Repair" | recycle-bin handling | ([XF] :13121, :13243, :42135; FUN_1800028b0 @ :1491–1495; FUN_180002b90 @ :1599) |
| CExFatDataRunList 0x48; runs {cluster−2, count}; NoFatChain contiguous loop; EOC→prev+1 | extent model | ([XF] FUN_1800361b0 @ :44959–44963, :45020, :45041–45095) |
| CNTFSFileProperties / CNTFSFileRecordDataRunsAttribute / C(Non)ResidentNTFSDataRunList | NTFS-class reuse compiled in | ([XF] :46263, :53803, :45510, :45523) |
| FileFilter.xml via embedded TinyXml; FileCategory/iconIndex/FileType/Description/Extention [sic]; read-only | XML usage | ([XF] FUN_180038720 @ :47165, :47262, :47277, :47297, :47328, :47347) |
| FilterFolder.ini ("Filter"/"FATFilterName"); dwExfat.log / DelexFat.log | ini + log channels | ([XF] :1140; :2511; :5501) |
| FNV-1a 64 (0xcbf29ce484222325 / 0x100000001b3) | string-map hashing | ([XF] :13667–13673) |

## Confidence & gaps

Every claim marked with a citation was read in the decompile this session. Corrections to the
prior docs are enumerated in §12 (items 2, 3, 5, 10 correct previously-published readings).
Unresolved items are listed in §11 — the reference upcase table, PTR_180045a00's byte values,
the +0x808 flag's writer, and the complete-line driver's full iteration order are the
principal gaps. Offsets written relative to "walk context", "node", "props", "ctx" refer to
the embedded objects identified inline (CExFatQuickSearchEx fields, the 0xB8 props, the
FUN_180017c80 node, the 0x138 accumulator); absolute quick-object offsets are quick+0x88+field
where stated.
