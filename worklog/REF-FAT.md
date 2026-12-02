# REF-FAT — FAT12/16/32 line of the EaseUS DRW reference (engine internals, clean-room behavior spec)

> Extraction session over `DiskWizard_research` (read-only). Every claim below was verified
> against the decompile this session unless marked doc-only or UNRESOLVED.
> Decompile abbreviation: `[FD]` = `re-workspace/reversed/ghidra-searchdll/FATSearchDLL_decompiled.c`
> (64,658 ln, 1,265 fns). Citations: `([FD] FUN_xxxx @ :line)`; the Ghidra address is `0x` + the
> FUN suffix (FUN_180041c80 = 0x180041c80). Prior docs re-verified: `artifacts/SearchDLL/
> fat-engine--deep-dive.md`, `fat-exfat-engine-internals.md`, `fat-exfat-engine-algorithms-v2.md` —
> five corrections applied (marked CORRECTION, §1, §2, §3, §6, and the 0xE5-site census §6).
> Cross-references (not restated): REF-NTFS.md (props/grading model), REF-GRADING.md (3-band
> recovery chance), REF-SCAN.md (quick→deep transition), REF-INVENTORY.md §2.2.

## 1. Factory contract & engine entry

- **Export names**: the binary's PE export table contains exactly `EUCreateFATQuickSearcher`
  (ordinal 1) and `EUCreateFATSearcher` (ordinal 2) — read directly from `og-codebase/
  FATSearchDLL.dll`. Ghidra labels the two bodies `DWCreateFATSearcher` / `DWCreateFATQuickSearcher`
  (`[FD] :22` / `:37`); the EU*/DW* pair is the same code (matches REF-NTFS's EU*/DW* naming note).
- **Complete searcher** `DWCreateFATSearcher` @ :22-32: `operator new(0x280)` → ctor
  FUN_180005780 @ :3398-3506 = **CFatCompleteSearch** (dual vftable refs at +0xB8 qword slots
  `param_1[0x17]` @ :3414, i.e. two interfaces); fields: 0xFFFFFFFF at +0xF8 (:3416) and +0x138
  (:3440), `u16 1` at +0xF0 (:3421), **sector-size field 0x200 at +0x278** (:3504).
- **Quick searcher** `DWCreateFATQuickSearcher` @ :37-71: `operator new(0x1C0)` → installs
  `CFATQuickSearch::vftable` @ :53. Fields: +0x10 = 0xE (14 = the FAT-family type code; also the
  CFATSearchedPartitionInfo ctor default, §1 next), +0x78 flag byte (:51), two `std::string`s at
  +0x180 / +0x1A0 (empty-string init `FUN_18001a440(...,&DAT_18005299a,0)` @ :64/:68).
- **CORRECTION (over fat-engine--deep-dive §1)**: `FUN_180027ed0(puVar1+0xA0, 0x200)` @ :57 is
  NOT an "embedded 0x200-byte sector buffer" — FUN_180027ed0 @ :31588-31624 is the
  **CFATSearchedPartitionInfo constructor** (vftable @ :31614). Its 0x200 argument is the
  **sector-size field** (at object +0x58, :31602), normalized to 0x200 unless a multiple of 0x200
  (gate `param_2 & 0x1FF != 0 || param_2 == 0 → 0x200` @ :31610-31612). So CFATQuickSearch (0x1C0
  bytes) **embeds a CFATSearchedPartitionInfo at +0xA0 with sector size 512**; that is the object
  the deep scan fills in per found partition (see §8). The object layout consumed elsewhere:
  +0x08 type, +0x0C spc, +0x10 start sector, +0x18 slack, +0x60 total sectors, +0x90 n_fats(u16),
  +0x94 fat size, +0x98 cluster count, +0x9C root sectors, +0xA4 flags (written by FUN_180007f70
  @ :5322-5332; flags |= 0x10 @ :5322).
- **CFATQuickSearch::Search** FUN_180021310 @ :26445 (this, device, tree-builder):
  - device `vt[5]()` → controller +0xF8 @ :26503-26504; DBR read = device `vt[1](dev, buf, 0, 1)`
    into a 0x1000 stack buffer @ :26515; **DBR retry at +6 sectors** (backup DBR) when the first
    validation fails, then `ReleaseTrace("Failed to read DBR information!")` → abort @ :26529-26539.
  - phase fields: +0xA8 = 2, +0xAC = 1 @ :26500-26502; status flags 0x3C3 (FAT12/16) or 0x3CC
    (FAT32) OR-ed into controller +0x140 @ :26542-26546; device-size fallback at +0x100 @ :26521-26528
    and :26551-26567 (BPB total sectors used when device size unknown).
- **CFATQuickSearch::CFATQuickSearchWorker** ctor FUN_180021c30 @ :26898-27114 (vftable @ :26931),
  13 parameters + this, invoked from Search @ :26645-26648 with
  (controller, device, fat_type, base_offset, **sectors_per_cluster**, root_dir_start,
  root_dir_sectors, root_cluster, stack, first_data_sector, total_sectors, fat_table, ctrl_flag@+0x78).
  - **sector-size defaulting**: `param_3 == 0 ? 0x200 : device vt[0x28]()` @ :26967-26974 (sector
    size stored at worker +0xA0).
  - **FAT32-only extras (param_4 == 2)** @ :27037-27105: builds a **169-entry (0xA9) uppercase
    extension list** from `DAT_180067720` (stride 9, `_strupr`) @ :27038-27062 plus one 3-char
    entry @ :27063-27080; progress math `units = device_size / (spc << 16)` @ :27084-27100;
    buffer `operator new(sector_size*2+1)` at +0xC8 @ :27102-27103; then lazy-loads the RAW
    carving registry (below).
  - **RAWSearchDLL runtime linking**: FUN_180024d20 @ :29203-29420 = `LoadLibraryA("<exe dir>\\RAWSearchDLL.dll")`
    + `GetProcAddress("DWGetAnalyserList"/"DWGetAnalyserMap"/"DWGetAnalyserMultimap")` @ :29300,
    :29316, :29361 (duplicate loader FUN_180013050 @ :13884). This is the capa "runtime function
    linking" hit — the FAT engine pulls the carving analyser registry in for its deep/raw handoff.
- Config: `config\FilterFolder.ini` → `GetPrivateProfileStringA("Filter","FATFilterName",...)`
  @ :26050-26052 (duplicate at :3222) — the name/extension junk filter consumed by the deleted
  re-chain handlers (§7).

## 2. Boot sector / BPB parse, validation gates, FAT-type detection

All offsets are byte offsets into the 512-byte DBR; widths verified at read sites.

- **Fields read** (quick search FUN_180021310 unless noted): bytes/sector `u16@+0x0B`
  (FUN_18002f970 @ :38053/:38073), sectors/cluster `u8@+0x0D` (:26595, :38050), reserved sectors
  `u16@+0x0E` (:26575), n_fats `u8@+0x10` (:26595, :38049), root entries `u16@+0x11` (:26604),
  total sectors `u16@+0x13` (FAT12; FAT16 fallback `u32@+0x20` when u16==0; FAT32 `u32@+0x20`)
  @ :26552-26564, media/FAT size `u16@+0x16` (FAT12/16) @ :26568-26573, FAT size `u32@+0x24`
  (FAT32) @ :26572, hidden sectors `u32@+0x1C` (FUN_18000b430 caller @ :8017), root cluster
  `u32@+0x2C` (FAT32) @ :26617/:26638, boot signature 0x55/0xAA @ +0x1FE/+0x1FF @ :38056-38057
  (standalone check FUN_18002f950 @ :38025-38032).
- **Geometry derived**: FAT12/16 root start = reserved + fat_size×n_fats + base @ :26603
  (`lVar18`), first data sector = root_start + `((root_entries<<5)/sector_size)` @ :26604;
  FAT32 first data sector = `(root_cluster−2)×spc + reserved + fat_size×n_fats + base` @ :26583-26587.
- **Label gate (type from OEM strings)** FUN_18002f970 @ :38037-38090 — writes type into the
  caller's struct at +8 and returns root-dir sectors:
  - **FAT16 gate**: `_strnicmp(boot+0x36, "FAT16   ", 8) == 0` @ :38048 AND `n_fats ∈ {1,2}`
    (`(n_fats−1) < 2` @ :38049) AND **spc ∈ {1,2,4,8,16,32,64}** — bitmask
    `0x800000008000808b >> ((spc−1)&0x3F) & 1` (set bits 0,1,3,7,15,31,63) OR spc == 0x80 @
    :38050-38052 — AND `u16@+0x0B == device sector size` @ :38053 AND **root entries ≥ 0xE0**
    (`0xdf < root_entries` @ :38054) AND `(root_entries<<5) % sector_size == 0` @ :38055 AND
    `u16@+0x16 != 0` @ :38056 AND 0x55AA @ :38056-38057 → **type 1**.
  - **FAT32 gate**: `_strnicmp(boot+0x52, "FAT32   ", 8) == 0` @ :38062 — same n_fats / spc /
    sector-size / 0x55AA gates, plus `u32@+0x24 != 0` @ :38075 → **type 2**.
  - **Else type 0xE (unknown)** @ :38088. **CORRECTION**: the FAT32 compare string is
    `"FAT32   "` (8 bytes, 3 trailing spaces), not bare "FAT32" (deep-dive §2 imprecision).
  - **There is no "FAT12" label check anywhere** (grep over all `"FAT…` literals → only :38048 and
    :38062). Verified negative with a wide consequence: **no on-disk path in this DLL produces
    FAT-type 0** (see §11).
- **FAT-signature refinement** FUN_180021000 @ :26284-26408 (runs after the label gate inside
  Search; out-param initialized 0xE @ :26310; bails immediately if label type == 0xE @ :26319):
  - Geometry gate: `total_sectors ≥ n_fats × fat_size` else fail @ :26358.
  - Reads FAT1's first sector (at reserved+base) @ :26360 into a stack window; `FAT[0]` = u32@+0,
    `FAT[1]` = u32@+4, `FAT[2]` = u32@+8.
  - **FAT32 signatures** @ :26363-26377: `FAT[2] == 0xFFFFFFFF` → try FAT16 check only; else
    `FAT[0] == 0xFFFFFFFF` → no decision; else
    `(FAT[0] & 0x0FFFFFFF) == 0x0FFFFFF8` AND (`(FAT[1] & 0x0FFFFFF8) == 0x0FFFFFF8` OR
    `(FAT[1] & 0x07FFFFF8) == 0x07FFFFF8`) → **type 2**; OR
    `(FAT[0] & 0x0FFFFFFF) == 0x0FFFFFF0` AND `(FAT[1] & 0x0FFFFFF0) == 0x0FFFFFF0` → **type 2**
    (the "dirty" 0x0FFFFFF0 BIOS forms); **FAT16 signature** `FAT[0] == 0xFFFFFFF8` (i.e. FAT[0]
    = 0xFFF8 + FAT[1] = 0xFFFF packed in the u32) → **type 1** @ :26369-26370.
  - **Second-FAT cross-check**: reads 1 sector at `fat_size + reserved + base` (FAT2 start) and
    repeats the same signature tests @ :26382-26404 — the FAT-copy contents confirm/refine 16↔32.
- **Cluster-count fallback (the Fat32CalcPartition math)** — used by the deep scan when only the
  geometry (not the label) is known:
  - FUN_180007d40 @ :5157-5197: `cluster_count = (device_size − base) / cluster_bytes`
    (:5167-5168), with a partition-relative override (:5170-5174). If
    `cluster_count − 0xFFF4 < 0xFFF0000` (i.e. 65524 ≤ cc < 2^32-ish) → **FAT32**, with
    `fat_size = ceil(cc×8/(sector_size×2))` = cc×4/ss @ :5176-5179; else delegate:
  - FUN_180007e50 @ :5202-5263 — bounds table by probe id: **id 0 (FAT12): cc ∈ [1, 0xFF5)**,
    numerator 3 (fat_size = ceil(cc×3/(ss×2)) = cc×1.5/ss); **id 1 (FAT16): cc ∈ [0xFF5, 0xFFF4)**,
    numerator 4 (cc×2/ss); **id 2 (FAT32 verify): cc ∈ [0xFFF4, 0xFFFFFF4)**, numerator 8 @
    :5217-5232, :5248-5257. A `base/2 < fat_size` recompute + range re-check rejects degenerate
    geometry (:5181-5185, :5252-5257). FUN_180007d40 itself only ever probes id 1 → returns
    {1, 2, 0xE}; **id 0 (FAT12 bounds) exists but no caller passes it** — another FAT12 negative.
  - FUN_180007f70 @ :5268-5340 materializes a **CFATSearchedPartitionInfo** from these numbers
    (`operator new(200)` + FUN_180027ed0 @ :5319-5320; total = cc×spc + 1 + 2×fat_size + root
    sectors @ :5323; root-dir allowance = min(0x4000/ss, slack) for type < 2 @ :5300-5308).
  - **Fat32CalcPartition** is the found-partition registry these objects go into: RTTI
    `__RTDynamicCast(ICalcPartition → Fat32CalcPartition)` @ :5592-5599 and :5816-5831, vftable
    equality check @ :5744, collection insert at object +0x38 @ :5598/:5822.
- **FAT-size gates on the table itself** (FUN_180036e90, §3): FAT12 loaded only if
  `fat_size ≤ 12` sectors @ :44716; FAT16 only if `12/(ss>>9) ≤ fat_size ≤ 256/(ss>>9)` sectors
  (i.e. 12..256 at ss=512) @ :44743; FAT32 only if `256/(ss>>9) ≤ fat_size ≤ 0x96000/(ss>>9)`
  (256..614400 sectors ≈ 78.6M entries) @ :44775.

## 3. FAT table model (IRealFATTable / CFAT12Table / CFAT16Table / CFAT32Table / CDoubleFATTable)

- **Factory** FUN_180036de0 @ :44663-44681 (called from Search @ :26577 with device, total+base,
  type, fat_size): returns NULL if fat_size == 0 (:44771); builds child table #1 at FAT start
  (reserved+base) and child #2 at `fat_start + fat_size` (the second copy) via FUN_180036e90
  (:44674-44675), then wraps them in a **CDoubleFATTable** `{vftable, table1@+8, table2@+0x10}`,
  `operator new(0x18)` (:44676-44680).
- **Per-type construction** FUN_180036e90 @ :44687-44793: object 0x30 bytes (FAT12/16) or 0x38
  (FAT32; extra flag byte at +0x30 = ctor param_5 @ :44773). Layout: +0x08 device, +0x10 FAT start
  sector, +0x18 fat size (u32, sectors), +0x1C **entry count**, +0x20 in-memory buffer, +0x28
  sector size. Base `IRealFATTable::vftable` installed then replaced with
  `CFAT12Table::vftable` @ :44715 / `CFAT16Table::vftable` @ :44742 / `CFAT32Table::vftable` @
  :44772. **The whole FAT is read into RAM**: `operator new(sector_size × fat_size)` +
  one device `vt[8]` read (:44717-44721, :44744-44748, :44776-44780), then a vtable `vt[0x10]`
  validity call (:44784-44790). Entry counts: FAT12 = `ss×fs >> 2` (:44714) — **conservative:
  true FAT12 capacity is bytes×2/3, so the bound understates by ~⅜**; FAT16 = `ss×fs >> 1`
  (:44741); FAT32 = `ss×fs >> 2` (:44771). FAT32 additionally sets the global watermark
  **DAT_1800728d4 = entry_count × 0.98** (:44782) — "98% of the FAT" (used by §3 deep checks).
- **CFAT12Table::Next** FUN_1800416f0 @ :53783-53808 — the 12-bit packing arithmetic:
  - byte offset = `(cluster × 3) >> 1` @ :53791; bounds: `offset+1 ≤ sector_size × fat_size`
    @ :53792; reads `u16` at buffer+offset @ :53793.
  - **even cluster → entry & 0xFFF; odd cluster → entry >> 4** (test `(-cluster & 1) == 1` @
    :53794-:53797).
  - `0xFFF → 0xFFFFFFFF` (max EOC) @ :53798-53800; `0xFF8..0xFFE → 0x0FFFFFF8` (canonical EOC)
    @ :53801-53803; **ERRATUM (confirmed, REF-INVENTORY #3): `0xFF7` (FAT12 BAD cluster, 4087) is
    returned RAW as 0xFF7** — no canonicalization to 0x0FFFFFF7 at the 12-bit boundary
    (:53801-53804: only `0xff7 < uVar2` is EOC-tested).
  - Buffer NULL or OOB → 0 (:53790, :53807).
- **CFAT16Table::Next** FUN_180041c80 @ :54125-54143: `cluster ≥ entry_count(+0x1C) → 0` @
  :54131-54133; `u16 = *(buffer + cluster×2)` @ :54134; `0xFFF7 → 0x0FFFFFF7` (canonical BAD) @
  :54135-54137; `< 0xFFF8 → raw` ; else `→ 0x0FFFFFF8` (canonical EOC) @ :54138-54142.
- **CFAT32Table::Next** FUN_1800419e0 @ :53955-53962: returns the **RAW u32**
  `*(buffer + cluster×4)` with only a bounds check — **no BAD/EOC canonicalization at all**;
  callers test raw values (`< 0x0FFFFFF8` as chain-continue, e.g. FUN_18000fb80 @ :11231).
- **CDoubleFATTable** (two-FAT handling):
  - Destructor FUN_180041d00 @ :54170-54190 — **CORRECTION**: the v2 doc called this the "ctor
    composing two child IFATTables"; it is the **destructor** (cascading child Release).
  - IsValid FUN_180041d80 @ :54195-54202: valid iff either child is non-NULL.
  - **Next FUN_180041de0 @ :54207-54251 — the FAT1→FAT2 fallback semantics**:
    1. If table1 exists and `Next1(cluster) != 0` → return it (FAT1 wins).
    2. Else use table2 (`Next2`, :54220-54224).
    3. **Backward links from FAT2** (`next < cluster`) are accepted only after consistency checks:
       `Next2(cluster+1) == next+1` → reject (0) (:54227-54231); `Next2(next−1) == next` → reject
       (:54234-54239); `Next2(next) == next+1` → accept (:54240-54242).
    4. **Forward links** are accepted for anything EXCEPT canonical BAD (0x0FFFFFF7), canonical
       EOC (0x0FFFFFF8), 0xFFFFFFFF and 0x0FFFFFFF — the `1 < next + 0xF0000009` idiom @
       :54245-54248. (So a FAT2-sourced EOC is swallowed: the chain simply ends 0.)
- **CFAT32Table deep validation** FUN_1800417c0 @ :53831-53926 (vtable "IsValid", run when the
  ctor flag +0x30 is set, :53867-53868): FAT header signatures as §2 (`FAT[2] != 0xFFFFFFFF`,
  `FAT[0] != 0xFFFFFFFF` @ :53853; 0x0FFFFFF8/0x0FFFFFF0 families @ :53854-53863); then
  FUN_180041990 @ :53931-53950 — **the FAT must be at least 98% claimed**: the first cluster in
  [2, DAT_1800728d4) whose entry is 0 / 1 / == index / (≥ entry_count AND < 0x0FFFFFF7) fails the
  check; then FUN_180041a00 @ :53967-54009 (contiguous-run census, >5 breaks fail); then a
  **predecessor-map scan** @ :53885-53919: builds `entry_count×4` map, walks chains from every
  unclaimed cluster, records predecessors; a cluster with two different predecessors, or a chain
  covering `entry_count − 2` free clusters, fails (:53905, :53910-53914). This is the FAT-tree
  sanity check that rejects random data acting as a FAT.

## 4. Cluster chain walk

- **Contiguous-run extender** FUN_18000f950 @ :11053-11183 (the batching layer): loops
  `next = FATtable->vt[0x10](cluster)` while `next == cluster+1` **and `spc × run < 0x80` (128
  sectors per batched read)** @ :11121, with a per-iteration cancel check (`vt[0x88]` @
  :11123-11124) and found-partition overlap tests against the rb-tree maps at context +0x1E8 /
  +0x1A0 (:11075-11116). Returns run length in clusters.
- **Directory chain accumulator** FUN_18000fb80 @ :11188-11345: allocates
  `entry_capacity(+0x98) × 0x82` bytes @ :11221; loop **`while cluster < 0x0FFFFFF8`** (canonical
  EOC, :11231); per iteration: run extend (FUN_18000f950, :11233), break on 0-run / cancel /
  EOC (:11234-11238); **sector = `(cluster − 2) × spc(+0x20) + first_data_sector(+0x40)`** @
  :11239; device-size bound check (device `vt[0x18]`) @ :11240-11244 (violation → free + NULL);
  capacity guard @ :11245-11246; **whole-run device read in one call** @ :11247-11249; **every
  cluster of the run is inserted into the visited-cluster std::map at context +0x80**
  (`FUN_18001cef0` per cluster, :11319-11321; the map insert returns {node, inserted-flag} and the
  flag is the natural cycle guard — FUN_18001cef0 @ :22302-22377; at this call site the duplicate
  flag is not re-tested, see §11); **".". / ".." detection on the first cluster**: "." = u64@+0 ==
  0x202020202020202E, `u16@+8 == 0x2020`, byte@+0xA == ' ', attr@+0xB & 0x10 (:11283-11285),
  ".." = the same at entry +0x20 (:11295-11297) — both must match the caller's is-directory
  expectation else the buffer is discarded (:11291-11305). Leftover partial-entry carry across
  clusters: `memmove` + `FUN_180032270`, debug string
  `"Found unproessed buffer, lengh:%d bytes"` [sic] @ :11328-11332.
- **Entry-batch parser** FUN_18000ffa0 @ :11350-11911 (called per buffer): per-entry cancel @
  :11528-11530; entry validator (§6) @ :11541; LFN run tracking (attr 0x0F) @ :11551-11555;
  volume-label skip @ :11570-11601; "."/".." counter capped at 2 @ :11603-11609; first cluster =
  `{u16@+0x14, u16@+0x1A}` (FAT32 high word — read even on the FAT12/16 paths, :11611, :28438,
  :42986); cluster bounds `cluster < 3 || (cluster−2)×spc > extent` @ :11612; self-reference skip
  (cluster == owning dir cluster) @ :11614-11618; **directory dispatch** FUN_180015a30 with the
  deleted flag as last arg @ :11741-11742; **file dispatch** FUN_180015f30 @ :11714.
- **Size vs chain reconciliation** FUN_180012e60 @ :13702-13777:
  `needed_clusters = ceil(size@+0x1C / (entry_capacity × spc))` (:13735-13742); dispatches deleted
  re-chaining (file: FUN_1800140d0; directory: FUN_180014530, §7); updates the global
  lost-cluster watermark DAT_1800728c8 when deleted or `chain > 0x10000` (:13755-13759); **if the
  walked chain length exceeds the recorded maximum (context +0x160), the entry's first-cluster
  fields are patched back to the original value** (:13766-13770); result committed via props
  `vt[0x28](cluster)` (:13775).
- **Deleted-chain reconstruction (the `< 0x10000` guard)** — because a deleted file's chain is
  freed, the engine *searches* for plausible chains:
  - FUN_180012c00 @ :13618-13697: candidate sectors `(cluster−2)×spc+first_data_sector`,
    bounds-checked (:13649-13651); for files: found-partition map lookups (:13653-13658),
    **dentry-continuity check FUN_180012b20 comparing sector N−1 vs sector N** (:13659), claim-map
    checks (:13663-13669); for directories: **FUN_1800134f0 = dot/dotdot validation of the
    candidate cluster** (:13675). Candidates step by **+0x10000 (65536) clusters** (:13687) — the
    synthetic high-16-bit "cluster block" space; the same-block test
    `(context+0x168 ^ candidate) & ~0xFFFF == 0` (:13680). Success sets the out-flag and returns
    the found cluster (:13681-13682).
  - Plain variant FUN_180012340 @ :13160-13245 — same +0x10000 stepping (:13213, :13245), claim-map
    (FUN_180043e40) + `(context+0x168) ≤ cluster` gates (:13202-13206), sector N−1/N continuity
    (:13199), second pass probing predecessor/successor claims (:13231-13244).
  - **Guard sites (`< 0x10000` clusters = 64 KiB chain cap)**: FUN_1800140d0 @ :14634 (entry) and
    :14721/:14754 (walk args); FUN_180014530 @ :14831; FAT12/16 twins at :29978 and :29473; also
    :14208, :14432, :17938. The guard applies to *original* cluster numbers (no synthetic high
    bits) and bounds the corrupt-chain search.
  - On success the reconstructed first cluster is **written back into the raw entry**
    (`u16@+0x14 = high, u16@+0x1A = low`) @ :14772-14773 and :14839-14841 (see §7).
- **EOC / BAD / out-of-range handling summary**: out-of-range (≥ entry_count) or NULL table → 0
  (chain ends, entry still listed); canonical EOC 0x0FFFFFF8 → loop end (FAT12 0xFF8-0xFFF, FAT16
  ≥ 0xFFF8, FAT32 raw values tested by callers); BAD: canonical 0x0FFFFFF7 only exists in the
  FAT16 Next — FAT12 0xFF7 and FAT32 0x0FFFFFF7 flow through raw; CDoubleFATTable treats a
  BAD/EOC value from FAT2 as end-of-chain.

## 5. Root directory

- **Root driver** FUN_18000e130 @ :9762-9936: creates the root node (`new(0x290)` →
  FUN_18002a540 @ :9847-9848) and root props (`new(0xA0)` → FUN_18002fbf0 @ :9849-9850);
  **root name = "FAT12"/"FAT16"/"FAT32" by type, else "UNKNOWN"** @ :9858-9871 (the type-string
  census sites :27904-9860s, :34341-34349 are the same switch); root attrs |= 0x10 @ :9881, root
  first cluster = 0 @ :9882, parent ref = 0xFFFFFFFF @ :9883; debug trace
  `"******%d  area:%I64d,clu:%d,totoal:%I64d ******"` [sic "totoal"] @ :9891.
- **FAT32**: root cluster (context +0x34, from BPB +0x2C) walked as a normal chain via
  FUN_18000fb80 @ :9914-9918 (including the dot/dotdot identity check of §4).
- **FAT12/16**: the **fixed root region is read in ONE device call** —
  `buffer = new(root_dir_sectors × sector_size)` @ :9921, `device vt[8](dev, buffer, root_start_
  sector, root_dir_sectors)` @ :9923-9924, parsed by FUN_18000ffa0 @ :9929-9931. Root start
  sector/sector count come from the BPB math of §2 (worker ctor params 7/8, :26645-26647).

## 6. Directory-entry parse (8.3 + LFN)

**8.3 entry layout (verified read sites)**: name bytes +0x00..+0x07, extension +0x08..+0x0A,
NTRes case byte +0x0C, attribute byte +0x0B, create time/date u16 +0x0E/+0x10, access date u16
+0x12, first-cluster high u16 +0x14, write time/date u16 +0x16/+0x18, first-cluster low u16
+0x1A, size u32 +0x1C.

- **Name formatter** FUN_180036350 @ :44124-44258: trims trailing spaces off the 8-byte base
  (:44153-44165) and the 3-byte extension (:44174-44181); **deleted first byte 0xE5 → replaced
  with '#'** (cVar2 = '#'/0x23) in the output name @ :44169-44172; NTRes case rules @
  :44191-44231: 0x00 → base UPPER + ext UPPER; 0x08 → base lower + ext UPPER; 0x10 → base UPPER +
  ext lower; 0x18 → both lower; any other value → no case conversion; no extension → base alone.
- **Entry validator** FUN_1800365a0 @ :44263-44375 (the gate every entry passes):
  - **LFN entry valid**: attr == 0x0F AND u16@+0x1A == 0 @ :44287-44289.
  - **Volume label**: attr bit 3 with only bits 0x08/0x20 (`(attr−8) & 0xDF == 0`, not hidden) @
    :44298-44301.
  - **Time/date sanity** (deleted and live): write time `u16@+0x16` minutes field (bits 5-10) must
    be ≤ 59 (`(t & 0x1E0)−1 ≤ 0x17F`) and seconds field non-zero-with-nonzero-time @
    :44307-44310; write date `u16@+0x18` day field @ :44311-44314; access date `u16@+0x12` @
    :44315-44318; **"~n" alias rescue**: name[6] == '~' and `atoi(name+7) ∈ [1,5]` @ :44335-44339.
  - **Deleted-directory sanity**: size@+0x1C != 0 AND high@+0x14 != 0 → invalid @ :44350
    (directories must have size 0).
  - **Deleted-file sanity**: `has_cluster == has_size` required (FUN_1800368a0 returns
    `{u16@+0x14, u16@+0x1A}` or an override; `has_cluster != 0 == (size == 0)` → invalid) @
    :44344-44348.
  - 21-byte byte-histogram over entry+0xB..+0x1F: any byte value occurring > 9 times → invalid
    (random-data rejection) @ :44356-44369.
- **LFN fragment extraction** FUN_180036140 @ :44051-44119: reads the **13 UTF-16 characters**
  at +0x01,+0x03,+0x05,+0x07,+0x09 (chars 1-5), +0x0E,+0x10,+0x12,+0x14,+0x16,+0x18 (chars
  6-11), +0x1C,+0x1E (chars 12-13) @ :44079-44091; appends a terminator; converts with
  **WideCharToMultiByte(0xFDE9 = CP_UTF8)** @ :44093/:44098, fallback
  `WideCharToMultiByte(0, 0x200, …, '_', &usedDefault)` @ :44106-44111 — LFN names become UTF-8
  in the props model.
- **LFN assembly** FUN_1800285d0 @ :31950-32165: iterates entries while attr == 0x0F @
  :32014-32016, extracts each fragment, concatenates into one string with a **0x206-char cap** @
  :32029 and the concatenation block @ :32044-32060 (decompiler-noisy; fragment order = buffer
  order — see §11 for the open forward/reverse question); rejects names containing any of
  `?*|\/:"<>` @ :32084-32093 (checks in FUN_180036800 @ :44380-44405); on failure falls back to
  the 8.3 alias via FUN_180036350 @ :32096-32099.
- **LFN ↔ 8.3 name resolution** FUN_180028cc0 @ :32269-32510: when an LFN was assembled and the
  short entry is a file (attr & 0x10 == 0, :32322), the 8.3 name is formatted and compared
  case-insensitively against the LFN base/extension; when they agree (short = case-folded LFN)
  the long name wins; formatting variants `"%s.%s"`/`"%s%s"` @ :32502 and lowercase folding of
  short names @ :32488-32497. **This is a plain string comparison — see the checksum finding
  below.**
- **Deleted first-byte 0xE5 (== `-0x1b` as signed char) — complete census, 11 sites** (the
  deep-dive's "6 sites" was an undercount; CORRECTION):
  - `:11742` FUN_18000ffa0 — deleted flag forwarded into directory recursion (FAT32 batch).
  - `:14634` FUN_1800140d0 — deleted FILE re-chain entry gate **AND `chain < 0x10000` guard**.
  - `:14825` FUN_180014530 — deleted DIRECTORY re-chain entry gate.
  - `:28601` FUN_180023bb0 — stores the deleted flag into props +0x4E.
  - `:28703` FUN_180023bb0 — deleted flag forwarded into the FAT12/16 directory commit
    (FUN_180027880).
  - `:29978` FUN_180025c50 — FAT12/16 twin of :14634 (deleted FILE + `< 0x10000` guard).
  - `:30178` FUN_180026110 — FAT12/16 twin of :14825 (deleted DIRECTORY).
  - `:32155` FUN_1800285d0 — orphan/deleted LFN commit: props `vt[0x70](1)` marker.
  - `:43066` FUN_180034db0 — FAT12/16 batch parser: live-entry continuity check
    (`!= 0xE5` branch updates the max-cluster tracker).
  - `:44169` FUN_180036350 — the '#' name substitution (above).
  - `:53649` FUN_180041370 — first-valid-entry filter: skip deleted / hidden (attr bit 1) /
    volume label (attr ∈ {0x08, 0x28}).
- **CORRECTION (over fat-engine--deep-dive §4)**: the doc's "LFN 0x40 last-entry flag checks at
  11442, 28446, 33978, 44355" are misattributed — :11442 and :28446 are **props-object flag
  checks (`props+0x72 & 0x40`)** gating a deleted-inhibit bit; :33978 counts a props flag 0x40 in
  the result-tree statistics loop; :44355 is an **entry attribute byte** `& 0x40` test. **No LFN
  sequence-number 0x40 (last-logical-entry) handling and no LFN checksum verification exists
  anywhere in this decompile** (greps for the standard rotate-add checksum arithmetic
  `((sum&1)<<7)+(sum>>1)+c` return nothing). The LFN glue is positional + string-compare only.
  The 8.3-alias-vs-LFN cross-check is FUN_180028cc0's string comparison.
- **Volume-label / hidden filtering**: label = `(attr & 2)==0 && (attr−8 & 0xDF)==0` at :11570,
  :44298, :53649; hidden entries (attr bit 1) filtered at :53649; label entries reset the LFN
  run counters at :42981-42984 (attr == 8 or 0x28).
- **dot / dotdot handling**: identity checks at :11283-11297 (chain accumulator, §4), :42994-43006
  and :43023-43035 (FAT12/16 batch parser, `u64 == 0x202020202020202E` / `0x2020202020202E2E` +
  `short == 0x2020` + `byte@+0xA == ' '` + attr & 0x10); the parser takes the parent directory's
  cluster from ".." first-cluster low `u16@+0x1A` @ :43037-43044; deep-scan free-space directory
  detection uses the same pair at :6481 and :6386.

## 7. Deleted-entry viability

- **Deleted entries are KEPT, not dropped**: every parser branches on 0xE5 and processes the
  entry (site census §6); the props deleted marker is set at :28601 (props+0x4E), :32155-32156
  (props `vt[0x70](1)`), and the batch parser forwards `*entry == 0xE5` into the directory
  recursion at :11741-11742.
- **Chain re-attachment heuristics** (the FAT engine does NOT trust the FAT for deleted files —
  the FAT entries are freed on delete):
  - File: FUN_1800140d0 @ :14588-14794 — gated by `first_byte == 0xE5 && chain < 0x10000`
    (:14634); the file's name/extension is matched against the extension filter list (the 169
    -entry FAT32 list §1 / FilterFolder.ini list §1) via FUN_180018f10 @ :14689-14711; then the
    deleted-chain searcher FUN_180012c00 runs with the guard (:14720-14721); on success the
    reconstructed cluster is **written back into the entry's first-cluster fields** (:14772-14773)
    and a watermark-rebased synthetic cluster can be substituted
    (`(DAT_1800728c8 & ~0xFFFF) + chain` when `chain < DAT_1800728c8`, :14754-14756).
  - Directory: FUN_180014530 @ :14799-14860 — only accepts a candidate cluster that passes
    **FUN_1800134f0 (dot/dotdot directory-shape validation)** (:14827-14831, walker FUN_180012c00
    with param `1`); the `DAT_1800728c8 > 0x310000` rebase retry (:14834-14841). FAT12/16 twins:
    FUN_180025c50 @ :29937+ (file, :29978) and FUN_180026110 @ :30153+ (directory, :30178).
- **Allocation-claim check on the first cluster (FAT's analog of the NTFS bitmap viability)**:
  FUN_180015f30 @ :16112-16211 — computes `sector = (first_cluster − 2) × spc + first_data_sector`
  (:16157-16158); if the sector is claimed in the scan's claim map (**FUN_180043e40**, or the
  secondary map via child `vt[0x20]`, :16159-16162) **and the NEXT sector is also claimed → the
  file is DROPPED** (:16177-16183); if props+0x4E (deleted flag) is set the entry is still added
  with a flag (:16163-16187). So: the reference does check allocation status of the first cluster
  (and the one after it) for deleted files, but tolerates singly-claimed first clusters.
- **Size gates**: none absolute (no NTFS-style 0x3FF floor); the gates are the chain guard
  `< 0x10000`, the entry sanity rules of §6 (dir size/high-cluster zero; file cluster↔size
  consistency), and the 98%/predecessor FAT checks (§3).
- **Directory vs file differences**: directories get the dot/dotdot validation and size-must-be-
  zero rules; files get the extension filter and the claim-map drop rule.
- **LFN orphans**: FUN_1800285d0's commit block creates props for orphan/deleted LFN runs with
  **synthetic names "folder%d" / "file%d"** from the global counter DAT_180072aa0 (:32114-32122),
  attributes (:32130), size (:32129), timestamps (§9), and the deleted marker (:32155).

## 8. Recursive directory walk & the lost-partition walkers

- **The main recursion** is vtable-driven (Ghidra shows no direct callers): root driver
  FUN_18000e130 (§5) → batch parser FUN_18000ffa0 → per-entry dispatch: files FUN_180015f30
  (§7), directories FUN_180015a30 @ :15857+ (recursion carries the deleted flag in, :11741);
  ordering is on-disk order (no sorting found); every loop has a cancel check (`vt[0x88]`
  :11528, :11237, :13192, :13646); progress = the worker ctor's unit math (§1) + `vt[0x38]`
  progress calls (:8202-8207).
- **FUN_180008d50** @ :6073-6155 — **"register a found partition"** in the deep scan (NOT the
  directory walker): builds a CFATSearchedPartitionInfo via FUN_180009960 (:6102); deduplicates
  against the found-partition map at controller +0x128 via FUN_1800080d0 (:6105, the rb-tree
  lookup-by-start/type helper @ :5345-5413); new partitions are inserted at +0x128 and their
  start/end offsets at +0x228 (:6108-6120); duplicates get flags |= 8 and are released
  (:6122-6125); for FAT32 finds it validates the root directory (reads the root's first sector
  at `(root_cluster−2)×spc + start` and runs FUN_180010d40, the dot/dotdot shape check) before
  registering the virtual device record at +0x1F8 (:6126-6150).
- **FUN_18000b430** @ :8065-8360+ — the **deep walker for a FAT32 partition found in raw
  space**: hard-gated to type 2 (:8132); re-parses the BPB (spc/n_fats/reserved/fat_size/root
  cluster/total, §2 sites); reads the FAT1 header sector (:8159-8161) and applies the
  FAT[0]/FAT[2] signature checks (:8188-8190, same families as §2); extracts the volume label via
  FUN_180041060 and strips trailing '_' (:8200-8245); reports progress via `vt[0x38]` (:8202-8207);
  computes the first-data-sector from the root cluster (:8285-8294) and registers the partition
  end offset into the map at +0x170 (:8290-8320).
- **Their caller** (the function ending at :8057): the FAT32 candidate verifier — label check +
  hidden-sector consistency (`device_size + offset == hidden_sectors`, :8016-8019), **backup-DBR
  probe at +6 sectors** with signature comparison (:8020-8045), then `FUN_180008d50(…, base−6
  when backup confirmed …)` and, if registered, `FUN_18000b430` (:8048-8055).
- **Deep-scan free-space sweep** FUN_180009240 @ :6271-6440: reads 128-sector (0x80) chunks
  (`buffer = ss×0x80 + 0x1000`, :6355-6367), validates 0x20-byte entries with FUN_1800351e0
  (:6373), detects directory structures by "."/".." (:6386) and zero-entry runs (`memcmp` vs
  DAT_1800522c8, :6375), then feeds the FAT32-geometry reconstruction of §2 (:6476-6514) and the
  partition registration of §8 — this is how deleted/lost FAT32 directory areas are found in
  unallocated space. Its driver is FUN_180008a00 @ :5896+ (called at :8724).

## 9. Result model (props / tree / paths)

- **CFATFileProperties is CNTFSFileProperties**: the factory FUN_180045330 @ :57346-57372 does
  `operator new(0x73)` and installs **CNTFSFileProperties::vftable** (:57355) — the shared
  props class family (same as the NTFS engine; see REF-NTFS §cross-refs). Field map (verified
  read/write sites): name string +0x11, attributes +0x23 (attr byte), timestamps +0x19/+0x128
  (creation), +0x168 (modified), +0x1A8 (accessed) — set via `DosDateTimeToFileTime` in
  FUN_1800285d0: creation {u16@+0x10, u16@+0x0E} (:32133-32136), modified {u16@+0x16, u16@+0x18}
  (:32142-32145), access {u16@+0x12, 0} (:32150-32151); size +0x3E (props `vt[6]`, :11702);
  parent/owning-directory cluster +0x42 (:11654, :32129); **deleted flag +0x4E** (:28601) and the
  deleted marker method `vt[0x70](1)` (:32155, :11699); flags byte +0x72 (masked & 0xC0 at
  construction, :57356).
- **Nodes**: each directory entry becomes a **CFileNode** (vftable installed at :12284, :32799,
  ctor family :32837-32888); CFileSystemNode type checks at :13728 (node type field +0x1D4 —
  0=FAT12/1=FAT16/2=FAT32 partitions, the `FUN_18002b710` switch at :34341-34349 also sets the
  partition node's name and attr 0x10 by this type). Parent linkage is by **directory cluster**
  (props+0x42), not by MFT-style references.
- **Root**: one synthetic root per scan named "FAT12"/"FAT16"/"FAT32" (§5) — the tree root is the
  partition itself.
- **"File Path Lost"-style orphan roots**: the literal "File Path Lost" is **NOT present in
  FATSearchDLL** (grep zero hits; it exists only in the NTFS engine / DRWUI). FAT-side orphans
  are handled by synthetic names "folder%d"/"file%d" (§7) and the deleted re-chain machinery;
  how they are grouped into the UI's lost tree is DRWUI-side (REF-NTFS §8 groups) — FAT-engine
  evidence ends at the props/node model.
- **Recycle bin**: recognized names "Recycler", "Recycled", "$Recycle.Bin" **and "$RECYCLE.BI0"**
  (a corrupted-label tolerance) @ :1668-1677; further `$RECYCLE.BIN` comparisons at :11799,
  :15974, :16014, :16053, :30388, :45438. (The `$I/$R` pairing lives in DRWUI, per the prior
  docs — doc-only, not re-verified here.)
- **Grading inputs**: the result-tree statistics loop counts files with props flags 0x40 and 0x800
  (:33971-33980) — the deleted/poor-state counters the UI's 3-band recovery chance consumes
  (REF-GRADING.md scope). The claim-map drop rule (§7) is the FAT-side viability input.

## 10. Quick vs Complete searcher (FAT-internal deltas)

- **Quick** (`EUCreateFATQuickSearcher` → CFATQuickSearch, 0x1C0): Search FUN_180021310 does the
  DBR read (+6-sector retry), label + FAT-signature type detection (§2), FAT-table factory
  (CDoubleFATTable, §3), geometry (§2), then constructs the worker (§1) which runs the root walk
  (§5), entry parsing (§6), live + deleted listing with re-chain heuristics (§7) — all on the
  mounted partition's own structures, threaded per worker.
- **Complete** (`EUCreateFATSearcher` → CFatCompleteSearch, 0x280): everything Quick does, plus
  the deep passes (verified function set):
  - **Free-space sweep for lost directories** FUN_180009240 (§8) driven by FUN_180008a00 @
    :5896+: 128-sector chunks through unallocated areas, dot/dotdot detection, FAT12/16-twin
    parsers (FUN_180025c50/FUN_180026110/FUN_180023bb0 family).
  - **Geometry-based FAT32 partition reconstruction** (FUN_180007f70/FUN_180007d40/FUN_180007e50,
    §2) registered into the **Fat32CalcPartition** registry — "lost FAT32 partition" recovery.
  - **Found-partition walkers** FUN_180008d50 + FUN_18000b430 with the +6 backup-DBR probe (§8),
    the root-cluster validation, and the virtual-device registration (controller +0x1F8, :6147).
  - **The 98% FAT watermark & deep CFAT32Table validation** (§3) — only meaningful on the deep
    pass's reconstructed tables.
  - **RAWSearchDLL analyser registry** integration for the carving handoff (§1).
- The quick searcher itself loads the RAW registry only on its FAT32 branch (§1) — i.e. the
  carving hook is prepared early but the carving pass is the deep scan's.

## 11. UNRESOLVED ledger (corpus does not document; never invent)

1. **FAT12 type origin**: no on-disk detection path yields type 0 — the only OEM gates are
   "FAT16   " (+0x36) and "FAT32   " (+0x52) (FUN_18002f970 @ :38048/:38062); the geometry
   fallback FUN_180007d40 only probes FAT16 bounds; the FAT12 bounds table (FUN_180007e50 id 0)
   and CFAT12Table are only reachable when a type-0 value is *passed in* (worker ctor param_4,
   node-type switches +0x18/+0x1D4). Whether the type-0 value comes from an external layer
   (partition detection in DRWUI/MOM) or FAT12 support is effectively unreachable in this DLL
   could not be determined from the decompile alone. A "FAT12   "-labeled DBR fails both gates →
   0xE → "Failed to read DBR information!" (FUN_180021310 @ :26538).
2. **LFN fragment order**: FUN_1800285d0 concatenates fragments in buffer order, but standard
   on-disk LFN order is reverse; the exact append/prepend arithmetic at :32044-32060 is obscured
   by decompiler noise (std::string inlining). Whether the engine compensates (or produces
   reversed names for multi-fragment LFNs) could not be conclusively decoded.
3. **LFN checksum**: no checksum verification exists (verified negative, §6) — but whether some
   other engine in the product (exFAT/RAW) validates FAT LFN checksums is out of scope here.
4. **FUN_180021000 return value**: Ghidra types it `void`, the caller tests RAX (`uVar6 == 0`
   triggers the +6 DBR retry). The exact success/failure encoding could not be recovered
   line-certainly; the observable contract (fail → retry at +6 → abort with the trace string) is
   verified.
5. **Cycle-detection reaction**: the visited-cluster map insert (FUN_18001cef0 @ :11319-11321)
   ignores the duplicate flag at that call site; whether a repeated cluster stops the walk
   elsewhere (e.g. in FUN_18000ffa0 or the claim map FUN_180043e40) is not line-verified — the
   practical cycle guards verified are the claim-map checks and the `< 0x10000`/run caps.
6. **props+0x72 flag 0x40 / 0x800 semantics** (the grading counters, §9): which component sets
   them in the FAT engine (vs DRWUI) is not decoded.
7. **Recycle-bin `$I/$R` pairing engine-side**: only name recognition is verified in this DLL;
   the pairing/index logic claimed in fat-exfat-engine-internals.md §FAT is DRWUI-side (doc-only).
8. **DAT_180067720 extension list contents** (the 169-entry filter): the data blob is in .rdata,
   not the decompile; entries not enumerated.
9. **Grading / recovery-chance computation for FAT**: the engine-side inputs (flags 0x40/0x800,
   claim-map viability) are verified; the banding itself is REF-GRADING.md scope (not re-derived
   here).

## Port-relevant constants table

| constant | meaning | citation |
|---|---|---|
| `EUCreateFATSearcher` / `EUCreateFATQuickSearcher` | the two PE exports (Ghidra labels DW*) | ([FD] :22-32, :37-71; PE export table) |
| 0x280 / 0x1C0 | complete / quick controller object sizes | ([FD] :28 vs :43) |
| 0x200 (+0x278 / +0x58) | sector-size fields, default and normalization gate `& 0x1FF` | ([FD] :3504; FUN_180027ed0 @ :31602-31612) |
| +0x36 "FAT16   " / +0x52 "FAT32   " (8-byte `_strnicmp`) | OEM-label type gates | ([FD] FUN_18002f970 @ :38048, :38062) |
| spc ∈ {1,2,4,8,16,32,64} (mask 0x800000008000808b) or 0x80 | cluster-size gate in label detection | ([FD] FUN_18002f970 @ :38050-38052) |
| n_fats ∈ {1,2}; root entries ≥ 0xE0; root×32 % ss == 0; u16 fat size ≠ 0; 0x55AA @ +0x1FE | FAT16 gate set | ([FD] FUN_18002f970 @ :38049-38057) |
| FAT[0]&0x0FFFFFFF == 0x0FFFFFF8 + FAT[1] EOC-family; FAT[0]&0x0FFFFFFF == 0x0FFFFFF0 + FAT[1]&0x0FFFFFF0 | FAT32 FAT-header signatures (0x0FFFFFF8 & 0x0FFFFFF0 families, 0x07FFFFF8 tolerance) | ([FD] FUN_180021000 @ :26365-26377; FUN_1800417c0 @ :53853-53863) |
| 0xFFFFFFF8 | FAT16 FAT-header signature (FAT[0]=0xFFF8 + FAT[1]=0xFFFF) | ([FD] FUN_180021000 @ :26369) |
| 0xFF5 / 0xFFF4 / 0xFFFFFF4 | cluster-count bounds: FAT12 < 4085, FAT16 < 65524, FAT32 ≥ 65524 | ([FD] FUN_180007e50 @ :5219-5231; FUN_180007d40 @ :5176) |
| 12 / 256 / 614400 sectors | FAT-size gates: FAT12 ≤ 12, FAT16 12..256, FAT32 256..614400 (ss=512) | ([FD] FUN_180036e90 @ :44716, :44743, :44775) |
| 0.98 × entry_count | FAT32 "98% claimed" watermark DAT_1800728d4 | ([FD] FUN_180036e90 @ :44782; FUN_180041990 @ :53938) |
| cluster×3 >> 1; even &0xFFF / odd >>4 | FAT12 12-bit packing | ([FD] FUN_1800416f0 @ :53791-53797) |
| 0xFFF→0xFFFFFFFF; 0xFF8-0xFFE→0x0FFFFFF8; 0xFF7 RAW | FAT12 Next canonicalization (BAD erratum) | ([FD] FUN_1800416f0 @ :53798-53804) |
| 0xFFF7→0x0FFFFFF7; ≥0xFFF8→0x0FFFFFF8 | FAT16 Next canonicalization | ([FD] FUN_180041c80 @ :54135-54142) |
| raw u32 | FAT32 Next (no canonicalization) | ([FD] FUN_1800419e0 @ :53958-53961) |
| (c−2)×spc + first_data_sector | cluster→sector translation (context +0x20/+0x40) | ([FD] FUN_18000fb80 @ :11239; FUN_180012c00 @ :13649) |
| 0x80 sectors | max contiguous-run batch | ([FD] FUN_18000f950 @ :11121) |
| 0x0FFFFFF8 | canonical EOC (chain-loop bound) | ([FD] FUN_18000fb80 @ :11231) |
| < 0x10000 clusters | deleted-chain guard (64 KiB chains) | ([FD] :14634, :14721, :14831, :29978, :29473) |
| +0x10000 steps / (c & ~0xFFFF) blocks | synthetic deleted-cluster block space; DAT_1800728c8 watermark | ([FD] FUN_180012c00 @ :13687; FUN_180012340 @ :13213; FUN_1800140d0 @ :14754) |
| 0xE5 (== −0x1b) × 11 sites | deleted-entry first byte (census) | ([FD] §6 list) |
| '#' (0x23) | deleted 8.3 name's first-char substitution | ([FD] FUN_180036350 @ :44169-44172) |
| attr 0x0F + u16@+0x1A == 0 | LFN entry signature | ([FD] FUN_1800365a0 @ :44287-44289) |
| 13 UTF-16 chars @ +0x01/+0x0E/+0x1C (widths 10/12/4) | LFN fragment layout; UTF-8 via CP 0xFDE9 | ([FD] FUN_180036140 @ :44079-44098) |
| 0x206 | max LFN length | ([FD] FUN_1800285d0 @ :32029) |
| +0x14 / +0x1A | first-cluster high (FAT32) / low u16 fields | ([FD] :11611, :28438, :42986, :14772) |
| "FAT12"/"FAT16"/"FAT32"/"UNKNOWN" | root node name by type | ([FD] FUN_18000e130 @ :9858-9871) |
| "folder%d"/"file%d" + DAT_180072aa0 | synthetic orphan names | ([FD] FUN_1800285d0 @ :32114-32122) |
| "Recycler"/"Recycled"/"$Recycle.Bin"/"$RECYCLE.BI0" | recycle-bin name set (BI0 = corruption tolerance) | ([FD] :1668-1677) |
| "Failed to read DBR information!" | DBR validation failure trace (+6-sector retry first) | ([FD] FUN_180021310 @ :26538) |
| "Found unproessed buffer, lengh:%d bytes" [sic] | cross-cluster entry-carry trace | ([FD] FUN_18000fb80 @ :11329) |
| "******%d area:%I64d,clu:%d,totoal:%I64d ******" [sic] | root geometry trace | ([FD] FUN_18000e130 @ :9891) |

## Confidence & gaps

Confidence: every claim with a citation was read in the decompile this session. Corrections
applied to the prior docs: (1) FUN_180027ed0 is the CFATSearchedPartitionInfo ctor with a
sector-size field, not a "0x200-byte buffer" (§1); (2) the FAT32 OEM compare is "FAT32   "
with padding spaces (§2); (3) FUN_180041d00 is the CDoubleFATTable destructor, not its ctor,
and the factory is FUN_180036de0 (§3); (4) the LFN "0x40 flag" sites of the deep-dive are
props/attribute checks, and no LFN checksum verification exists (§6); (5) the 0xE5 site census
is 11 sites, not 6 (§6). UNRESOLVED items are §11 — most notably the FAT12 type origin, which
any port must decide explicitly.
