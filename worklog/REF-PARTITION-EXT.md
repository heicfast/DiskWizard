# REF-PARTITION-EXT — Extended-MBR chains, GPT validation, volume recognition, lost-partition scan (reference ground truth)

Date: 2026-12-02. Agent F, partition-ext extraction session. Corpus: `/home/z/my-project/DiskWizard_research`
(read-only). Evidence classes: **[DECODED]** (decompiled code w/ FUN_ address or verbatim string),
**[DOC]** (artifact prose), **[CONST]** (on-disk constant read as *data* from
`og-codebase/PartitionRecovery/Partition.mo` / `PartitionRecoveryD.mo` .rdata — pure byte extraction of
GUID/string tables, no code copied; addresses cited), `[UNRESOLVED]` = corpus does not document.
Primary decompiles: `re-workspace/reversed/ghidra-mo/Partition_decompiled.c` (38,246 ln, 2,179 fns),
`CheckVersion_decompiled.c` (16,170 ln), `PartitionRecoveryD_decompiled.c` (28,463 ln),
`re-workspace/reversed/ghidra-partition/PartitionRecovery_decompiled.c` (70,706 ln).
Consumer: this sheet is what a Rust port of extended-MBR chains + partition-volume recognition is
written from. DiskWizard's current `crates/diskwizard-core/src/partitions.rs` ports MBR + GPT
enumeration with an NTFS boot probe; §9 lists exactly what it lacks vs. this sheet.

Class census backing the scope [DOC: artifacts/MOM-modules/Partition.md "Vftable-instantiated
classes": CPartitionEntryGPT ×16, CPartitionEntry ×8, CFileSystemPartition ×6, CRangeDevice ×6,
CFileSystemPartitionExtendInfo ×4, CMBR ×3, CExtendMBR ×2, CDiskDeviceType ×2].

---

## 1. MBR PARSE (CMBR)

1.1 Signature + entry table. `CMBR::Load(buffer, size)` requires `size >= 0x200`; if the u16 at
`buffer+0x1FE == 0x55AA` (decompiled as `-0x55ab`), the 4 entries at `0x1BE + i*0x10` are copied
into the entry list; **if the signature is bad every entry is replaced by a zeroed 16-byte entry —
a bad MBR yields an empty table, not an error** [DECODED: Partition_decompiled.c FUN_180009d40
:6332-6361; zero-entry path :6347-6357]. `CMBR::Save` writes 0xAA55 at 0x1FE then writes each of
the 4 entries at 0x1BE+i*16, zeroing empty slots [DECODED: FUN_180009c30 :6299-6327]. CMBR ctor
binds `IStorageDevice` + entry list [DECODED: FUN_180009610 :6053-6062]; a "blank MBR" ctor
zeroes a 0x1000 buffer and sets the 0xAA55 signature [DECODED: FUN_180009690 :6069-6099].

1.2 Entry record = the raw 16 bytes, copied verbatim; accessors by offset [DECODED:
Partition_decompiled.c]:
| Meaning | Accessor | Entry offset | Address :line |
|---|---|---|---|
| ctor (16-byte copy) | FUN_18002e0d0 | 0..15 | :32138-32143 |
| IsUsed (size≠0 ∧ type≠0) | FUN_18002e110 | +0xC, +4 | :32148-32160 |
| **IsExtended: type ∈ {0x05, 0x0F, 0x85}** | FUN_18002e150 | +4 | :32165-32178 |
| boot/active flag (>0x7F) | FUN_18002e1b0 | +0 | :32183-32187 |
| hidden-FAT types {0x11,0x14,0x16,0x17,0x1B,0x1E,0x1C,0x92,0x93} | FUN_18002e1f0 | +4 | :32192-32209 |
| GetStartLBA (u32) | FUN_18002e2a0 | +8 | :32214-32218 |
| GetSectorCount (u32) | FUN_18002e2c0 | +0xC | :32223-32227 |
| GetType (u8) | FUN_18002e2e0 | +4 | :32232-32236 |
| 16-byte equality | FUN_18002e320 | all | :32250-32276 |

**The extended-type set is {0x05, 0x0F, 0x85}** — DiskWizard's partitions.rs only special-cases
0x05/0x0F (missing 0x85, the "extended boot-record lba addressing" Windows-LDM-ish container).

1.3 CHS fields. LBA→CHS helper: cylinder = LBA/(heads*sectors), head = (LBA/sectors)%heads,
sector = LBA%sectors+1 [DECODED: FUN_1800012e0 :185-198]. CHS→bytes with clamping: head >0xFF→
0xFF, sector >0x3F→0x3F, cylinder >0x3FF→0x3FF with the cylinder high bits 8..9 folded into the
sector byte bits 6..7 [DECODED: FUN_18002e610 :32321-32354; used by entry-write ctor
FUN_18002e490 :32281-32316].

1.4 MBR structural validation. A valid MBR has **at most one used extended entry**: iterate entries,
count (IsExtended ∧ IsUsed); count ≥ 2 → 0xFFFFFFFF, else 0 [DECODED: FUN_1800097d0 :6116-6154].
(Empty table → 0xFFFFFFFF.)

## 2. THE EXTENDED (EBR) CHAIN WALK — priority section

2.0 Class split. One loader reads a sector and wraps it: **LBA 0 → CMBR object; any LBA > 0 →
CExtendMBR object** [DECODED: FUN_18002a6a0 :29901-29993, branch :29948-29964; wrappers via
FUN_18002c1c0 (CMBR) / FUN_18002c040 (CExtendMBR)]. Read failure logs `"Failed to read sector <N>."`
to cout and returns 0xFFFFFFFF [DECODED: :29981-29989].

2.1 The walk driver `FUN_18002de80` [DECODED: Partition_decompiled.c :32060-32133] — pseudocode
reconstruction (every element cited):

```
base = 0                  // EBR-link base (:32086)
mbr = load(0)             // read sector 0 → CMBR (:32087, FUN_18002a540 :29849-29854 → FUN_18002a6a0)
prevLba = mbr.LBA()       // = 0 (:32088-32095, vtable slot +0x38)
for iter = 0; ; iter++ {
    if (mbr == null || iter > 0x31) break;              // (:32097-32099) cap = 49 (50 MBRs processed)
    emit volumes:                                        // FUN_18002b280 :30112-30161
        for each entry e of mbr where !IsExtended(e) && IsUsed(e):
            record = {e[16], containerLba = mbr.LBA(), containerLba}   // FUN_18002ce80 :31251-31266
            push(record) into result list                // FUN_18002dcd0 :31960-31973
    prev = copy(mbr)                                     // FUN_18002c3d0 :30734-30739 (CTempBuffer copy)
    status = find-extended-and-load-next:                // FUN_18002a570 :29859-29896
        e = first entry of prev with IsExtended && IsUsed // (:29881-29892)
        if none: mbr = null; return 0                     // (:29882-29887) CHAIN TERMINATOR
        mbr = load(base + e.startLBA)                     // (:29893-29894)
    if (status < 0) break                                 // (:32105-32106) invalid EBR stops chain
    if (mbr == null) break                                // (:32107-32108)
    if (mbr.LBA() == prevLba) break                       // (:32111-32115) SELF-LOOP CYCLE GUARD
    prevLba = mbr.LBA()                                   // (:32116-32118)
    if (base == 0) base = mbr.LBA()                       // (:32119-32121) chain base = first EBR LBA
}
```

Semantics, explicitly:
- **Primary extended entry is absolute**: the MBR's extended entry start is added to base 0
  (base is 0 on the first link hop).
- **EBR link entries are chain-base-relative**: after the first hop, base := LBA of the first EBR
  (= extended partition start) and stays fixed; each subsequent link entry resolves to
  `base + linkEntry.startLBA` [DECODED: :32119-32121 + :29893-29894].
- **Logical volumes**: each EBR's non-extended used entry is emitted with its containing EBR's LBA
  (volume start = container LBA + entry.startLBA — the data entry is relative to its own EBR)
  [DECODED: FUN_18002b280 :30139-30155; GetStartLBA call :30149]. The record's second u64 field
  duplicates the container LBA in the decompile (a second distinct value is lost to decompiler
  artifacts — [UNRESOLVED] exact role of field 2).
- **Cycle safeguards**: (a) immediate self-loop — next EBR's LBA equals the previous record's LBA
  → stop [DECODED: :32111-32115]; (b) hard iteration cap 0x31 (49) — at most 50 MBR/EBR sectors
  processed [DECODED: :32099]; (c) read failure → 0xFFFFFFFF → stop [DECODED: :32105-32106,
  :29981-29989]. Longer cycles (A→B→A) are bounded only by the cap.
- **Link terminator**: an EBR with no used extended entry nulls the current MBR and ends the walk
  (return 0, null holder) [DECODED: FUN_18002a570 :29882-29887].
- **EBR structural validation**: `CExtendMBR` validate counts used data entries (not extended) and
  used link entries (extended); **≥2 of either → 0xFFFFFFFF** (a valid EBR has exactly one data
  entry and ≤1 link entry); that status is the walk's `< 0` stop condition [DECODED:
  FUN_18000a110 :6457-6508; slot-inferred +0x28; CExtendMBR ctors FUN_18000a060/a0c0 :6435-6452].

2.2 Write path. Sector write does read-modify-write with **post-write verify** — read-back
mismatch logs `"Failed to verify sector <N>."` / write failure logs `"Failed to write sector <N>."`
→ 0xFFFFFFFF [DECODED: FUN_18002aa10 :30046-30107, verify :30082-30094]. MBR/EBR save via
CMBR::Save (§1.1).

## 3. GPT

3.1 Protective MBR. Verify MBR sector: u16 at +0x1FE == 0xAA55, else `"Verify GPT MBR sector
failed."` → -1; **entry-0 type byte at +0x1C2 == 0xEE**, else `"Failed to find PART_GPT."` → -1
[DECODED: FUN_180007820 :4776-4800].

3.2 GPT header validation `FUN_1800078d0` [DECODED: :4805-4856] (primary when param_3=0, backup
when ≠0; disk size in sectors at this+8):
- signature "EFI PART" (u64 0x5452415020494645); revision == 0x00010000; HeaderSize == 0x5C;
  reserved (+0x14) == 0 [DECODED: :4813-4814].
- primary: MyLBA(+0x18) == 1 ∧ AlternateLBA(+0x20) == lastLBA; backup: MyLBA == lastLBA ∧
  AlternateLBA == 1 [DECODED: :4815-4827].
- FirstUsableLBA(+0x28) < diskSectors; FirstUsableLBA < LastUsableLBA(+0x30); LastUsableLBA <
  diskSectors [DECODED: :4828-4830].
- PartitionEntryLBA(+0x48) must lie OUTSIDE [FirstUsable, LastUsable] (below or above the usable
  area — the entry array must not overlap partition space) [DECODED: :4831-4832].
- SizeOfPartitionEntry(+0x54) == 0x80 **exactly** [DECODED: :4833].
- CRC32: save CRC(+0x10), zero it, `GPT_ChksumCrc32(header, 0x5C)` (poly 0xEDB88320, table init
  `GPT_ChksumCrc32Initialize` [DECODED: :3977-4005]), mismatch → `"Checksum GPT HEADER sector
  failed."` + `CLogWriter::Log("… should be 0x%x")` → -1 [DECODED: :4834-4845].

3.3 Entries-array CRC: `GPT_ChksumCrc32(entries@+0x210, len@+0x218)` == header's array CRC else
`"Checksum PartitionEntryArrayCRC in GPTPartitionTable failed. should be 0x%x"` → -1 [DECODED:
FUN_180007b50 :4861-4878].

3.4 Detection incl. backup GPT + hybrid MBR heuristics. `CGPTDiskAnalyzer::IsGPTDisk(dev,
diskSectors, diskNumber)` [DECODED: :4166-4234]: read LBA 0, check 0x55AA; entry-0 type == 0xEE;
if entry-1 type (+0x1D2) is non-zero and ≠ 0xEE (hybrid MBR): if this disk is the firmware boot
disk AND boot is BIOS (`CurIsBiosBoot`) → not GPT; else if protective entry's sector count
(+0x1CA) ×2 < diskSectors → not GPT; then **read LBA 1 and require "EFI PART", else read the LAST
LBA (diskSectors−1) and require "EFI PART" (backup GPT header) — either suffices** [DECODED:
:4186-4221]. `IsBootRelativeDisk` parses `rdisk(%d)` from HKLM\System\CurrentControlSet\Control
`FirmwareBootDevice`, fallback `SystemBootDevice` [DECODED: :4261-4322]; `CurIsBiosBoot` reads the
BCD hive registry key `BCD00000000\Objects\{9dea862c-5cdd-4e70-acc1-f32b344d4795}\Elements\
12000002` value `Element` and looks for `bootmgfw.efi` [DECODED: :4329-4372].

3.5 Entry-array read bounds. A separate GPT read path validates the header structurally
("EFI PART", rev 0x10000, size 0x5C, reserved 0), then **clamps NumberOfPartitionEntries ≤ 0x80
(128) and SizeOfPartitionEntry ≤ 0x80**, allocates count×size, reads at PartitionEntryLBA(+0x48)
for (count×size)/sectorSize sectors, requiring the full read [DECODED: FUN_180002bd0 :1249-1343;
clamps :1295-1300, read :1302-1313 — the two header field loads are decompiler-lost but the 0x80
clamps bound exactly those fields]. DiskWizard's GPT_MAX_ENTRIES=1024 bound is far looser than the
reference's 128 clamp.

3.6 Type-GUID → name mapping. `GPT_GetPartitionTypeFromTypeGUID` memcmp-chains 8 GUIDs (.rdata
0x180036ef0-0x180036f60) → enum 0..7, else 8; name table `FUN_180005be0(type)` returns
`PTR_s_Unused_Partition_180036f70[type]` [DECODED: :3703-3762, :3810-3814]. Extracted table
[CONST: og-codebase/PartitionRecovery/Partition.mo .rdata @0x36ef0..0x36f60, name ptrs @0x36f70]:
| enum | GUID | name |
|---|---|---|
| 0 | 00000000-0000-0000-0000-000000000000 | Unused Partition |
| 1 | c12a7328-f81f-11d2-ba4b-00a0c93ec93b | EFI System Partition |
| 2 | e3c9e316-0b5c-4db8-817d-f92df00215ae | Reserved Partition |
| 3 | ebd0a0a2-b9e5-4433-87c0-68b6b72699c7 | Data Partition |
| 4 | 5808c8aa-7e8f-42e0-85d2-e1e90434cfb3 | LDM Metadata Partition |
| 5 | af9b60a0-1431-4f62-bc68-3311714a69ad | LDM Data Partition |
| 6 | de94bba4-06d1-4d40-a16a-bfd50179d6ac | Recovery Partition |
| 7 | e75caf8f-f680-4cee-afa3-b001e56efc2d | SpacePool Protective Partition |
| 8 | (default) | Unknown Partition |
GUID string formatting is plain `%02X…` uppercase-hex (mixed-endian Data1/2/3 reversed)
[DECODED: GPT_FormatGUID :3821-3832]. Enumerate the distinct type names present via
`FUN_180007640` (walk entries stride 0x80, map known GUIDs, format + insert) [DECODED:
:4690-4711].

3.7 Overlap validation. Walk GPT entries in order (stride 0x80): each entry's start must be ≥ the
previous entry's end, else `"Partition overlapped!"` and abort — i.e. entries must be sorted and
non-overlapping [DECODED: FUN_180007720 :4727-4771].

3.8 LDM (dynamic disk) detection. `IsLdmDisk`: for MBR — entry types checked include 0x42 ('B'),
0x85, 0xEE; with 0x42/0x85 present it reads LBA 6 and checks the **"PRIVHEAD"** magic (u64
0x4441454856495250) after GUID byte-reorder; for GPT (entry-0 type 0xEE) it reads LBA 2 and walks
the entry array (stride 0x80) matching the entry name field (+0x38, UTF-16) against
"…Reserved Partition" and "LDM data partition" strings; both-present → LDM; fallback
`FUN_180002bd0` memcmps the raw type GUIDs against the LDM-metadata (0x36630) + LDM-data (0x36640)
GUIDs, requiring BOTH [DECODED: FUN_180002190 :843-1149 (entry-type dispatch :998-1011, LBA-6 read
:1021-1022, PRIVHEAD check FUN_180002b30/b90 :1210-1240, GUID reorder FUN_1800029e0 :1188-1204,
GPT name walk :1130-1148); FUN_180002bd0 :1317-1335 with [CONST: GUIDs
5808c8aa-…/af9b60a0-… at .rdata 0x36630/0x36640]].

## 4. PARTITION VOLUME RECOGNITION (CFileSystemPartition)

4.1 Init `FUN_1800030f0` [DECODED: :1431-1507]: fields — std::string FS name at +0x10, u64 volume
size at +0x30, **FS type code at +0x38 (0xFF default = unknown)**, flags at +0x3C/+0x3D. It asks
the MOM module `"FileSystemAnalyser"` (by name) to analyse (device, offset) and takes the analyser's
type code; then:
- type 0xB → BitLocker refinement probe (below).
- type 0xFF → direct boot-sector probes: **exFAT** then **ReFS** (below).
- otherwise → take the analyser's FS-name string (truncate 0x40) and volume size; size 0 → type
  0xFF [DECODED: :1470-1503].

4.2 exFAT probe: read boot sector; OEM at +3 == "EXFAT    " (int 0x41465845 at +3 ∧ int
0x20202054 at +7) ∧ u16 at +0x1FE == 0xAA55 → type code set later; volume size := u64 at +0x48
(VolumeLength), stored into +0x30 [DECODED: FUN_180003650 :1650-1679 → FUN_180003750 :1684-1702].

4.3 ReFS probe: int at +3 == 0x53466552 ("ReFS") ∧ int at +0x10 == 0x53525346 ("FSRS" boot-signature)
→ type 0xD; volume size := u64 at +0x18 [DECODED: FUN_180003810 :1707-1740 → FUN_180003900
:1745-1762].

4.4 BitLocker subtyping (from type 0xB): boot OEM `memcmp("-FVE-FS-", buf+3, 8)`; then
`memcmp(buf+0x11, "SRS", 3)` → 0x17; else `*(short*)(buf+0x11)==0` ∧ `*(char*)(buf+0x15)==0` →
0x13; else 0xF; without FVE: `memcmp(buf+3, "MSWIN4.1", 8)` ∧ `*(short*)(buf+0x11)!=0` → 0x15,
else 0xF [DECODED: FUN_1800039b0 :1767-1819; [CONST: the 3 bytes at .rdata 0x36674 = "SRS"; the
"MSWIN4.1" OEM string follows at 0x36678]]. Meaning of codes 0xF/0x11/0x13/0x15/0x17 beyond
"BitLocker family" [UNRESOLVED].

4.5 Recoverable set: `IsSupported` = type ∈ {1,2,3,4,5,6} [DECODED: FUN_180003530 :1579-1594].
The 1..6 → FS-name mapping lives in FileSystemAnalyser.mo, not this module [UNRESOLVED here; see
artifacts/MOM-modules/FileSystemAnalyser.md].

4.6 CRangeDevice: instantiated only as MOM aggregate/clone wrappers (CMomAggObject<class_
CRangeDevice> ×several) — the per-volume ranged device view over a partition's byte range; no
distinct read logic decoded in this module [DECODED: vftable sites :16248-16453, :16678-16694,
:19155+; [UNRESOLVED] its IBlockDevice read/size methods live in the aggregation plumbing].

4.7 CDiskDeviceType classification `FUN_1800015f0` [DECODED: :295-385]: default code 4;
`CGPTDiskAnalyzer::IsGPTDisk` → 2; `IsLdmDisk` (§3.8) bumps 4→5 and 2→3; an extra path gated on a
device vtable+0x58 predicate consults "FileSystemAnalyser" and "Partition" modules and sets code 8
when either returns a non-0xFF result — exact meaning of code 8 [UNRESOLVED]. Codes: 2/3 = GPT
basic/dynamic, 4/5 = MBR basic/dynamic; 1 [UNRESOLVED].

## 5. CheckVersion — locating Windows installs

5.1 Flow `FUN_180003050` [DECODED: CheckVersion_decompiled.c :1731-1849]: build candidate dir
list **{`\winnt`, `\windows`}** [DECODED: :1768, :1802; strings `C:\winnt\` / `C:\windows\`
[DECODED: reversed/PartitionRecovery/CheckVersion.mo/strings_ascii.txt :176-177]; create
`IsWindowsServerInstalled` predicator (vftable :1833) + `DiskContainer`, then run the predicator
chain `FUN_180003580` over it [DECODED: :1835-1837].

5.2 Predicator walk: for **rdisk 0..0x1F (32 disks) × partition 1..0x20 (32 partitions)** build
ARC path `multi(0)disk(0)rdisk(%d)partition(%d)` (partition(1) probe first), resolve each, and
call the predicator callback; first predicate hit stops the walk [DECODED: FUN_180003580
:2027-2095; format strings :2052/:2066; bounds :2088-2090].

5.3 Per-install probe `IsWindowsServerInstalled` `FUN_1800029e0` [DECODED: :1401-1662]: for each
candidate dir build **`%s\System32\config\system`** (the SYSTEM hive — :1461); open + load it into
the RegistryReader (offline hive mounted under the pseudo-root **`\$$$PROTO.HIV`** — :1473);
read **`\$$$PROTO.HIV\SELECT\Current`** (control-set number, default 1 — :1479-1496); build
**`\$$$PROTO.HIV\CONTROLSET00%d\CONTROL\PRODUCTOPTIONS\PRODUCTTYPE`** (:1497-1506) and read the
string; classify: `"ServerNT"` (:1563) or `"LanmanNT"` (:1579) → server, first comparison against
a 5-char constant at DAT_180015920 (presumed "WinNT" — value [UNRESOLVED]) → client.

5.4 File access needs an offline NTFS reader: `FUN_18000db50` validates an NTFS boot sector
strictly before use — "NTFS    " OEM (+3), zero reserved fields (+0xE, +2, +0x11, +0x13, +0x16),
media byte ∈ allowed set, bytes/sector ∈ {0x80,0x100,0x200,0x400,0x800}, sectors/cluster ∈
{odd-mask set …0x80}, total sectors (+0x28), $MFT LCN (+0x30), $MFTMirr LCN (+0x38) all non-zero,
clusters-per-record sane, then reads the $MFT record and walks its attributes [DECODED:
:9606-9729; signature :9665, bounds :9671-9679, MFT read :9691, attribute walk :9696-9703].
The physical disk is opened as `\\.\PhysicalDrive%d` [DECODED: FUN_180003740 :2144-2179, strncpy
:2176; [DECODED: strings_ascii.txt :193]]. Registry classes: RegistryReader/RegValueI/RegistryI
[DOC: artifacts/MOM-modules/CheckVersion.md "RTTI classes"].

## 6. DeviceManager / Device surface (skim)

6.1 Roles: Device.mo = `CDiskEnumerator`, `CDiskDriveLayoutReadWriter` (raw layout R/W);
DeviceManager.mo = `CPartitionManager` + **`CPartitionManagerGPT`**, `CPartitionBootInfo`,
`CUpdateGptSystemBootPartition` [DOC: artifacts/PartitionRecovery/mo-module-map.md :20-21].
6.2 Enumeration strings: `\??\Harddisk%dPartition%d`, `\Device\Harddisk%u\Partition%u`,
`\DosDevices\%C:`, `\GLOBAL??\%s`, `\Boot\bcd`, `\MountedDevices`, `\Microsoft\Windows NT\
CurrentVersion` [DOC: artifacts/MOM-modules/DeviceManager.md "Notable string evidence"]. `\Boot\bcd`
presence checks appear in code [DECODED: DeviceManager_decompiled.c :48017-48019, :50906-50916].
6.3 Geometry gates: geometry constants 0x3F (63 sectors/track) appear in geometry code
[DECODED: DeviceManager_decompiled.c :56505, :56629-56630]; IOCTL usage incl. 0x560000 (storage
query), 0x7c100/0x7c010/0x7c058 (disk-layout family) [DECODED: :13234, :13355, :13402, :13418].
Ordering/alignment semantics of CDiskEnumerator: **[UNRESOLVED — skim depth; corpus does not
document]**.

## 7. LOST-PARTITION SCAN (the host's own search)

7.1 Host plumbing (PartitionRecovery.dll): exports `CreateEnumPartitionObject` / **`CreateScan
LostPartitionObject`** / `CreateRecoveryPartitionObject` / `CreateExplorerPartitionObject` /
`CreateCheckPartitionObject` [DECODED: PartitionRecovery_decompiled.c :768-927; RTTI
`.?AVScanLostPartition@@` [DECODED: reversed/PartitionRecovery/PartitionRecovery.dll/
strings_ascii.txt :3498-3500]]. The `ScanLostPartition` callback operator holds: **default sector
size 0x200** (field +0x3C), and loads the MOM module **"PartitionRecoveryD"** to do the parsing
[DECODED: FUN_180015ce0 :14520-14561; sector size :14534; module load :14554]. Start wires volume
sizes and launches the worker thread [DECODED: FUN_180016060 :14614-14742; thread launch :14736];
the progress callback converts (current/total) to a percent clamped to [1,100] [DECODED:
FUN_180018ad0 :15857-15906]. Architecture: "lost-partition detection = scan unallocated space for
partition signatures"; found partitions are rebuilt as records and can be written back via the
MainModule pending-op engine [DOC: artifacts/PartitionRecovery/mom-module-system--architecture.md
:94, :96]. The UI surface is "Smart Partition Scanning" — "Scanning disk sectors: %1", driven by
`CEnumPartitionThread` / strategy `CDoScanLostPartition` [DOC: artifacts/UIUX/08-scan-phase-
deep-dive.md :17-23, :52].

7.2 Where to look (location generators, PartitionRecoveryD.mo) — the stride layer:
- **CLocationGenOneByOne**: Next returns `index + base` with `index += 1`, end-gated (returns
  0xFFFFFFFFFFFFFFFF past end) — probe every sector [DECODED: PartitionRecoveryD_decompiled.c
  FUN_180010c60 :9676-9689; ctor FUN_180010bc0 :9647-9654].
- **CLocationGenOneByOneWithinSingleCylinder**: one-by-one stepping bounded to the cylinder
  containing the start — end = ceil(start / (heads×spt)) × (heads×spt) [DECODED: ctor
  FUN_180010d40 :9718-9728; Next FUN_180010e10 :9745-9759; bound FUN_180010ec0 :9775-9789].
- **CLocationGenDependOnGeomotry**: emits track-start offsets — `cyl × cylindersize + head ×
  sectorsPerTrack` (cylindersize = heads × spt), advancing head then wrapping to the next
  cylinder; out-of-range → -1 [DECODED: ctor FUN_18000ec90 :8533-8547; Next FUN_18000ed90
  :8561-8588; init FUN_18000eed0 :8596-8601; the head wrap modulus is decompiler-mangled — exact
  wrap constant [UNRESOLVED]]. I.e. **probe sector 0 of every track**, geometry-gated.
- Also present: `CLocationGenFromReg` (locations from registry data), `CLocationGenAbnormal`,
  `CRangleLocationGen` ("range"), `CNullObjectLocationGen` [DOC: RTTI census in
  reversed/PartitionRecovery/PartitionRecoveryD.mo/strings_ascii.txt :485-507; FromReg ctor
  FUN_18000f390 :8767-8781].
- Generator **sets** register scan phases: phase 1 = `CGeneratorSetRegSearch`, phase 2 =
  `CGeneratorSetFastSearch`, phase 3 = `CGeneratorSetFast1MSearch`, phase 4 = `CGeneratorSet
  CompleteSearch` [DECODED: FUN_18000b300 :6577-6585 (phase 1), FUN_18000f320 :8741-8749 (2),
  FUN_18000f150 :8685-8693 (3), FUN_18000b090 :6482-6490 (4)]. The 1M/complete naming vs actual
  strides: [UNRESOLVED — phase-to-generator wiring is behind un-decompiled thunks
  0x18000afa0/0x18000b200/0x18000f270/0x18000f0a0].

7.3 Candidate validation (block parsers, CBlockParseWin32 installs: CFatxBlockParser,
CNTFSBlockParser, CExFatBlockParser, BitlockerParser; CBlockParserLinux its own set) [DECODED:
ctors FUN_180001c50 :651-695, FUN_180001b40 :597-616; parser ctors FUN_1800061d0 :3524-3530,
FUN_180010f90 :9807-9813, FUN_180001e60 :728-734, FUN_180001e20 :717-723]:
- **NTFS** `CNTFSBlockParser::Parse` [DECODED: FUN_180011010 :9835-9875]: boot-copy +
  "NTFS    " OEM match (helper FUN_1800119c0 :10216-10226 / mangled memcmp :10335-10350) → emit
  found-record {type-code 4, size, volume size, offset, count} (:9856-9865). Second-stage
  validation: **backup-boot-sector check** — read a second sector at an offset derived from the
  boot (FUN_180011260 :9921-9985) and require its OEM match plus **TotalSectors(+0x28),
  MFTMirrLCN(+0x48), MFTLCN(+0x30) equal between the two** (:9954-9962); then an MFT-side check
  (FUN_180011560 :10023-10059) [UNRESOLVED — exact derived offset arithmetic is decompiler-lost].
- **exFAT** [DECODED: FUN_180002270 :872-904]: OEM at +3 "EXFAT" [CONST: string at .rdata →
  pointer .data 0x3a000 → "EXFAT" in og PartitionRecoveryD.mo] ∧ u8 at +0x1FE == 0x55 ∧ +0x1FF
  == 0xAA ∧ 53 zero bytes at +0x0B..0x3F (FUN_180002490 :909-936) ∧ BytesPerSectorShift(+0x6C) +
  SectorsPerClusterShift(+0x6D) < 0x1A ∧ NumberOfFATs(+0x6E) ∈ {1,2} ∧ VolumeLength(+0x48) ≠ 0
  ∧ FatOffset(+0x50) ≠ 0 ∧ FatLength(+0x54) ≠ 0 ∧ ClusterCount(+0x5C) ≠ 0 ∧
  FirstClusterOfRootDir(+0x60) ≠ 0 ∧ FatOffset ≤ VolumeLength ∧ ClusterHeapOffset(+0x58) ≤
  VolumeLength ∧ FatOffset+FatLength ≤ ClusterHeapOffset ∧ ClusterHeapOffset + (ClusterCount <<
  SectorsPerClusterShift) ≤ VolumeLength. (Field names per exFAT spec layout; the comparison
  constants are verbatim from the decompile.)
- **BitLocker** [DECODED: FUN_180001080 :32-76]: boot must be 512-aligned, size % 0x200 == 0
  (FUN_180001480 :107-202) ∧ OEM at +3 ∈ {"-FVE-FS-", "MSWIN4.1"}; then for i in 0..2 read the
  u64 at +0xB0+i*8 and re-probe at that offset: second sector must again start "-FVE-FS-" and
  satisfy a small header sanity (FUN_1800015f0 :208-234). All 3 offset candidates can be tried;
  first success wins; found-record type 0xB with volume size ÷ sector-size (:64-72).
- **FAT**: FAT tables validated for internal consistency (4 sequential region checks + table walk)
  [DECODED: FUN_180011440 :9990-10018]; CFAT12/16/32Table classes [DOC: mo-module-map.md :25].
- **FATX**: CFatxBlockParser (Xbox legacy) [DOC: mo-module-map.md :25, :59].

7.4 Found-record emission: setters write {FS-type code, cluster/sector size, volume size,
offset, sector-size} into the result record [DECODED: FUN_180001f50 :775-813 (exFAT path);
FUN_180011010 :9856-9865 (NTFS)]. Overlap resolution between candidate partitions (merging
duplicates/nested candidates): **[UNRESOLVED — corpus does not document]** beyond the sorted/
overlap check used for GPT entries (§3.7) and the UI presentation of found partitions [DOC:
08-scan-phase-deep-dive.md :21].

## 8. MISC REFERENCE BEHAVIOR

- MBR write-side entry builder computes CHS for both start and last sector (§1.3) [DECODED:
  FUN_18002e490 :32281-32316].
- MBR entry list container ops (std::list of 16-byte entries; overlap testing between entries)
  exist for table editing [DECODED: FUN_180009a20 :6228-6294].
- LDM GUID reordering for PRIVHEAD (mixed-endian GUID swaps at offsets 0x123/0x11B/0x133/0x13B/
  0x143/0x14B/0x14F/0x153/0x15B/0x163) [DECODED: FUN_1800029e0 :1188-1204].

## 9. GAP TABLE — what DiskWizard's partitions.rs lacks vs this sheet

| # | Reference behavior (section) | partitions.rs today |
|---|---|---|
| 1 | Extended chain walk: absolute primary entry, chain-base-relative links, container-relative logical volumes (§2) | Extended containers (0x05/0x0F) skipped entirely |
| 2 | Extended type set {0x05, 0x0F, **0x85**} (§1.2) | only 0x05/0x0F recognized |
| 3 | Cycle guards: prev-LBA self-loop + 50-sector cap + null-terminator (§2.1) | none (n/a — no chain) |
| 4 | EBR validation (≤1 data + ≤1 link) and MBR validation (≤1 extended) (§1.4, §2.1) | none |
| 5 | Bad MBR signature → empty table, not error (§1.1) | hard error |
| 6 | GPT: backup-header detection at last LBA; full header validation (MyLBA/Alternate/usable-range/entries-outside-usable); CRC32 header+entries; entry-size==0x80 exact; count/size clamps ≤128 (§3) | signature+bounds only; no CRC, no backup read, clamp 1024 |
| 7 | GUID→name table (9 entries incl. LDM/SpacePool) (§3.6) | basic-data GUID only |
| 8 | GPT overlap/sorted validation (§3.7) | none |
| 9 | Hybrid-MBR/boot-disk registry heuristics in GPT detection (§3.4) | none |
| 10 | exFAT/ReFS/BitLocker volume recognition per partition (§4) | NTFS-only boot probe |
| 11 | LDM dynamic-disk detection (§3.8) | none |
| 12 | Lost-partition scan: stride generators (one-by-one / within-cylinder / track-starts) + candidate validators (§7) | none |
| 13 | CHS field handling with clamps (§1.3) | none (LBA-only) |
| 14 | Windows-install detection across partitions (§5) | none |

Port priorities for the Rust port: 1–4 (the chain), then 6 (GPT hardening), then 10 (volume
recognition beyond NTFS), then 12 (lost-partition scan scaffold).

## 10. UNRESOLVED (corpus does not document)

- The two int fields of the chain driver's context struct (FUN_18002a4e0 :32228→? — {int,int,
  device-ptr}; likely disk number + flag) — exact meaning.
- The second u64 of the emitted logical-volume record (§2.1) — decompiler casualty.
- vtable slot mapping (0x28 validate / 0x30 GetEntries / 0x38 GetLBA) — inferred from call
  patterns, vtables not dumped.
- CRangeDevice's own IBlockDevice methods (§4.6).
- CDiskDeviceType code 8's meaning; code 1 (§4.7).
- FS type-code ↔ name mapping for codes 1..6 (lives in FileSystemAnalyser.mo).
- BitLocker subcodes 0xF/0x11/0x13/0x15/0x17 naming (§4.4).
- The 5-char "WinNT" constant at DAT_180015920 (§5.3).
- Location-generator phase wiring (§7.2 thunks) and the exact head-wrap constant of the geometry
  generator; CRangleLocationGen/CLocationGenAbnormal stride details.
- Lost-partition candidate overlap resolution/merge rules (§7.4).
- CDiskEnumerator ordering/alignment semantics (§6.3).
- NTFS backup-boot offset arithmetic detail in FUN_180011260 (§7.3).
