# REF-BITLOCKER — EaseUS Data Recovery Wizard: BitLocker behavior (reference ground truth)

Date: 2026-12-01. Agent D, reference-parity session. Corpus: `/home/z/my-project/repos/DiskWizard_research`
(read-only, HEAD be0cfe9; og-codebase/ binaries never opened — only reversed/*.c decompiles,
string dumps, artifacts). Evidence classes: **[DECODED]** (decompiled code w/ FUN_ address or
verbatim string), **[DOC]** (artifact/architecture prose), **[GT]** (raw-evidence captures).
`[UNRESOLVED]` = corpus does not document. CORRECTIONS.md read first — no BitLocker rows exist
there, so no artifact claim below is superseded [DOC: re-workspace/artifacts/CORRECTIONS.md].
Corpus re-verified 2026-12-02 against heicfast/DiskWizard_research @ 0a2f26a (re-upload of easeus-drw-research, same content, new HEAD; the re-upload de-brands file names — e.g. pe-payload-census--buildpe-easeus-x64.md now pe-payload-census--buildpe-diskwizard-x64.md, content identical); 33/34 corpus citations resolve (32 by cited path + 1 via that rename; 1 unresolved: re-workspace/artifacts/CORRECTIONS.md, absent from the re-upload); checksums verified.

---

## 1. DETECTION AT ENUMERATION

1.1 Boot-sector OEM marker (raw read). `BitLockerManager::GetBitLockerStatus` reads the volume's
first sector and `memcmp("-FVE-FS-", buf+3, 8)` — the BitLocker volume boot marker at VBR OEM
offset. Result cached in `this[0x40]`: 0 = not FVE, 1 = "-FVE-FS-" present, 4 = present **and**
a nonzero field at bootbuf+200 [DECODED: re-workspace/reversed/ghidra-partition/BitLockerLib_decompiled.c
BitLockerManager::GetBitLockerStatus :27028-27070, RVA 0x2cee0; memcmp :27056]. Five further
"-FVE-FS-" compare/insert sites: :17892 (FUN_180020180, which also *builds* a synthetic
"-FVE-FS-" VBR), :33716 (FUN_180036af0), :40113 (FUN_180042350), :41440 (FUN_180044e90),
:38855 (FUN_180040560) [DECODED: same file].

1.2 Shell property system (per drive letter). `IsBitLockerEncrypted(char driveLetter)` and
`IsBitLockerLocked(char)` do `CoInitializeEx` → `SHCreateItemFromParsingName(L"<letter>:")` →
`PSGetPropertyKeyFromName(L"System.Volume.BitLockerProtection")` → property-store vtable+0x68
get. Encrypted = protection value ∈ {1,3,5,6,8}; **locked = value 6** [DECODED:
BitLockerLib_decompiled.c IsBitLockerEncrypted :27384-27441 (RVA 0x2da30), IsBitLockerLocked
:27448-27504 (RVA 0x2dc10); imports SHELL32::SHCreateItemFromParsingName, PROPSYS::
PSGetPropertyKeyFromName, OLE32::CoInitializeEx — ghidra-partition/BitLockerLib_imports.txt].

1.3 Registry FVEAutoUnlock (elevated, service side). DRWService.exe ("BitlockerReadFVEService",
service name "Read FVE Server") enumerates `HKLM\SYSTEM\CurrentControlSet\Control\FVEAutoUnlock`
subkeys (one per auto-unlocked volume GUID), uppercases the GUID (`_strupr_s`), reads each
subkey's `"Data"` value (external-key blob) into a 0x200 buffer, inserts {GUID, size, blob}
into a std::map [DECODED: re-workspace/reversed/ghidra-core/DRWService_decompiled.c
FUN_140001260 :79-143 — RegOpenKeyExA :104, RegEnumKeyExA :115, RegQueryValueExA("Data") :124;
DOC: artifacts/DRWService-exe--bitlocker-service.md §2]. bitlockerhelp.mo also carries a
hardcoded `\ControlSet001\Control\FVEAutoUnlock\` string (fallback read inside the MOM module)
[DOC: artifacts/MOM-modules/bitlockerhelp.md "Notable string evidence"].

1.4 WMI. bitlockerhelp.mo strings include `\\.\root\CIMV2\Security\MicrosoftVolumeEncryption`
(the Win32_EncryptableVolume WMI namespace) [DECODED string: MOM-modules/bitlockerhelp.md].
General device enumeration is WMI-first (`DeviceManager.mo` — "Enumeration, hot-plug notify,
WMI queries"; "WMI + setupapi + IoCtl") [DOC: artifacts/PartitionRecovery/mom-module-system--architecture.md
:58, :93]; the dynamic run confirms `wbemprox:wbem_locator_ConnectServer` ×2 during splash
[GT: artifacts/UIUX/dynamic-ground-truth--wine-loader-run.md :37].

1.5 Who classifies the partition. DRWUI holds `CCheckBitlockerPartition` (sibling of
`CCheckFatPartition` in the partition-check family) — the enumeration-time classifier that
marks a listed partition as BitLocker [DECODED: re-workspace/reversed/ghidra-drwui/
DRWUI_decompiled.c :438595/:439190 vftable sites; DOC: artifacts/DRWUI-exe--main-ui-architecture.md
:54]. Engine-side, deep-scan block parser `BitlockerParser` ships in PartitionRecoveryD.mo
[DOC: artifacts/PartitionRecovery/mo-module-map.md :25]; Device.mo carries `BitLockerManager`
[DOC: mo-module-map.md :20]. Deep scan surfaces lost FVE volumes via the UI string
`"Lost bitlocker partition found (%1)"` [DECODED: re-workspace/reversed/DRWUI.exe/
strings_ascii.txt :15181/:15183/:15185]. GetVolumeInformation-flag detection and any FVE IOCTL
probe are NOT documented anywhere in the corpus [UNRESOLVED].

## 2. SURFACE BEHAVIOR (device list / landing)

2.1 Lock icons, not chips. The home device list uses `ImageResource.xml` type codes: system
0–1 basic, **2/4 = BitLocker-locked, 3/5 = unlocked**; USB 6–13 = existing/lost/**lock/unlock**;
partitions 14–21 existing/lost/lock/unlock; **46–49 = lost-partition lock/unlock variants**
(`drivetype_ico_*_{lock,unlock}` SVGs, DriveTypes/ dir, 60 assets). The same states repeat in
the results tree (`leftree_ico_root_*`) and breadcrumb path bar [DOC: artifacts/UIUX/
01-visual-inventory.md :54, §3 table :76-89; architecture/05-uiux-architecture.md :41 —
"50-state device/partition type system (existing/lost/BitLocker-lock/unlock × …)"].

2.2 Row content. Each `DrwHomePartListView`/`CPartitionListItem` row: state icon, drive letter
+ label, file system, capacity bar, TRIM chip, per-row Scan button — no decoded "encrypted"
text chip [DOC: artifacts/UIUX/07-home-phase-deep-dive.md :17]. A BitLocker row item class
`CPartitionPartitionItemBitlocker` + `unlock` state string exists [DECODED: DRWUI.exe/
strings_ascii.txt :14247-14248]. DRWUI also has `BitlockerDevice` (FUN_140176a70 ctor, vftable
:271060/:274938) as the device-wrapper class [DECODED: ghidra-drwui/DRWUI_decompiled.c].

2.3 Dedicated entry surfaces. Home tile "Bitlocker Drive" with guidance copy `"Select a
location to unlock Bitlocker and start recovering"` routes to `CBitlockerStartWnd`
[DOC: architecture/05-uiux-architecture.md :20; 07-home-phase-deep-dive.md :30, :38, :55].
More-Tools copy: `"BitLocker Recovery"` / `"Get back your data from BilLocker Encryption."
[sic]`; recovery-tool rows `"Inaccessible Bitlocker"` / `"Easily unlock the inaccessible
Bitlocker drives to retrieve the data."`, `"Lost Bitlocker Partitions"` / `"Search and unlock
the Bitlocker partitions to find your lost data."`, `"Bitlocker Partition Missing/Damaged"` /
`"Repair lost or corrupted Bitlocker partitions"`, and auto-unlock marketing `"Automatically
unlock Bitlocker drives with general keys, local keys and keys in the Microsoft account."`
[DECODED: DRWUI.exe/strings_ascii.txt :12985-12986, :13914-13921, :14312-14313].

2.4 Live ground truth. On the real-Windows CI runner (full landing capture) the visible tiles
were `Windows (C:)` + a second internal drive — no BitLocker volume existed, so no locked tile
was captured; all landing strings verified verbatim against DRWUI strings (100% correlation)
[GT: artifacts/UIUX/dynamic-ground-truth--landing-page-windows.md §1-§3; raw-evidence/
ui-screenshots/02-landing/ (landing-baseline.png etc. + README; image viewing unavailable in
this session — the artifact's VLM decode is the visual evidence)]. Whether the Scan button on
a locked row is disabled vs. routes to the unlock dialog is not decoded [UNRESOLVED]; the
scenario-routing table shows BitLocker volumes opening `CBitlockerStartWnd` → unlock dialogs
[DOC: architecture/04-recovery-workflow.md :45; artifacts/DRWUI-exe--main-ui-architecture.md :131].

## 3. THE LEGITIMATE UNLOCK PATH

3.1 Broker: DRWService.exe = "Read FVE Server". LocalSystem service, `SERVICE_WIN32_OWN_PROCESS`,
**SERVICE_AUTO_START** (auto-start at every boot), installed/started by DRWUI running
`"<installdir>\DRWService.exe /install"`; uninstalled via `/uninstall` (OpenSCManager →
OpenService(0x10024) → ControlService(SERVICE_STOP) → DeleteService) [DECODED: ghidra-core/
DRWService_decompiled.c FUN_140002550 :1192-1265 = /install path — CreateServiceA("Read FVE
Server","Read FVE Server",0xf01ff,0x10,2,1,path) :1234, prior-install cleanup call to
FUN_1400027b0 :1213; FUN_1400027b0 :1266-1330 = /uninstall — ControlService ~:1303,
DeleteService ~:1310; DOC: artifacts/DRWService-exe--bitlocker-service.md §1].

3.2 Pipe topology — service is the CLIENT, DRWUI is the SERVER. DRWUI's FUN_140270640:
checks a prior-keys flag (FUN_140271ca0); if unset, first runs `DRWService.exe /uninstall`
(cleanup), then `CreateNamedPipeA("\\\\.\\Pipe\\DRWBitlocker", 3 /*DUPLEX*/, 6
/*TYPE_MESSAGE|READMODE_MESSAGE*/, 0xff instances, 0xC800 in, 0xC800 out)`, then runs
`DRWService.exe /install`, `ConnectNamedPipe`, `ReadFile(pipe, buf, 0xC800)` [DECODED:
ghidra-drwui/DRWUI_decompiled.c :430634-430743 — CreateNamedPipeA :430715, /install :430725,
ConnectNamedPipe :430737]. Service side: `WaitNamedPipeA("\\\\.\\Pipe\\DRWBitlocker", 10000)`
(connect within 10 s), `CreateFileA` + `SetNamedPipeHandleState(PIPE_READMODE_MESSAGE)`
[DECODED: ghidra-core/DRWService_decompiled.c FUN_140002a60 :1496-1505].

3.3 Wire format (count-first, one-shot push). Message = `u32 count` then records, **0x138
(312)-byte stride**, ≤100 records, total ≤0xC7FF, single `WriteFile`; then the service idles
`WaitForSingleObject(stopEvent, INFINITE)` and reports STOPPED [DECODED: DRWService_decompiled.c
FUN_140002a60 — caps `0xc7ff` :1535, `100 < iVar13` :1548, WriteFile :1594, idle :1600; DOC:
artifacts/DRWService-exe--bitlocker-service.md §3]. Record layout, pinned from both endpoints:
`{ char guid[50] @+0x00; pad[2] @+0x32; u32 keySize @+0x34; u8 keyBlob[≤256] @+0x38 }` —
writer `strncpy_s(dst,0x32,GUID)` :1525, size store :1526, `memcpy(dst,key,min(size,0x100))`
:1531; reader takes size at +0x34 and key bytes at +0x38, stride-advances :430761 [DECODED:
DRWService_decompiled.c :1516-1533; DRWUI_decompiled.c :430744-430762]. (Refines the service
artifact §3 summary "guid[50]; pad[10]; key[256]": the 4 bytes at +0x34 are the size u32,
visible in both endpoints.)

3.4 Consumer side. DRWUI parses each record into {GUID string → key blob} entries inserted
into two maps (caller's + manager's at +0x50) [DECODED: DRWUI_decompiled.c :430748-430772 —
FUN_1402721c0/FUN_140272230 inserts], then **persists the raw message to `<installdir>\auto.txt`**
(delete-then-create, WriteFile) [DECODED :430781-430798], sets a done flag at +0x49, `Sleep(2000)`,
then runs `DRWService.exe /uninstall` — the service is removed after the key harvest
[DECODED :430806-430816]. A pre-existing auto.txt short-circuits the service dance (the
`FUN_140271ca0 == 0` branch calls FUN_140271d70 = cached-key restore) [DECODED :430701-430704;
restore semantics inferred — marked]. Downstream, `BitLockerManager::GetAutoUnlockKey(uchar*,
u64*)` hands the blob out (requires buffer ≥0x20 bytes) [DECODED: BitLockerLib_decompiled.c
:26944-26978, RVA 0x2cd80]. Keys go DRWService→DRWUI **only** — no evidence of keys pushed to
any engine DLL or kernel driver [DECODED: data flow §3.2-3.4; UNRESOLVED for any second consumer].

3.5 Auto-unlock vs user key — two distinct paths.
- **Auto (no user input)**: FVEAutoUnlock external keys (3.1-3.4) + `SetProcessProtectorKey` /
`SetProcessProtectorKeyFromBEK` (BEK = external-key file protector) [DOC: artifacts/
PartitionRecovery/bitlockerlib--bitlocker-implementation.md API table]. UI states: "Try
Automatically Unlock" button (BitlockerUnlockAutoButton), `"Automatically Unlocking"`,
failure `"Bitlocker Automatically Unlock Failed"` [DECODED: DRWUI.exe/strings_ascii.txt
:15222/:15223, :15186, :15190; strings_utf16.txt :6252; qt_strings_english.txt :210, :226].
The zh Foxit OEM build carries the equivalent failure copy `BitLocker 自动解密失败` [DOC:
artifacts/Languages/language-packs--family-census.md :24 — "Foxit=NAS+BitLocker-forward"].
- **User-provided**: the unlock dialog asks for `"BitLocker password or 48-bit recovery key"`
[verbatim, sic — 48-*digit* intended; DECODED: strings_ascii.txt :15231] with `"Key ID: %1"`
hint (BitlockerUnlockDialogNoKeyLabel :15229), input edit BitUnlockerInputEdit, Forget
Password? → MS guide, buttons Unlock/Cancel (BitUnlockerCancelBtn) [DECODED: strings_utf16.txt
:6250-6253; strings_ascii.txt :15221-15242].

3.6 The actual Windows unlock APIs (what the corpus decoded — no FveOpenVolume anywhere).
- **PowerShell (primary user path)**: `BitLockerManager::PSUnlockBitLocker(mountPoint, password)`
builds and `WinExec`s: `powershell -Command "$SecureString = ConvertTo-SecureString '<pwd>'
-AsPlainText -Force; Unlock-BitLocker -MountPoint '<drive>' -Password $SecureString"` — i.e.
the WinRM/ManageBde WMI cmdlet with a **password** protector [DECODED: BitLockerLib_decompiled.c
:27557-27628, RVA 0x2de80 — string assembly :27589-27621, WinExec :27623].
- **manage-bde (recovery-password fallback)**: `BitLockerManager::UnlockVolumeAndRefresh`
enumerates the volume's protectors via vtable+0x60 `GetProtectors(3, buf)` (≤10 records,
stride 0x126: type byte @+0x25, value string @+0x26, 0x37=55 chars = a 48-digit password with
dashes), and for each type-3 (recovery password) record builds `manage-bde -unlock <drive>
-RecoveryPassword <pwd>`, `Sleep(3000)`, `WinExec` [DECODED: :28607-28714, RVA 0x2fb00 —
GetProtectors call :28662-28663, 0x37 read :28687, command build :28694-28698, WinExec :28703;
GetProtectors itself :27173-27263 RVA 0x2d260 — protector_t {char id[0x24]=36-char GUID;
u8 type @+0x25; value @+0x26}, types 2/3/8 branches :27219-27259].
- **Windows' own shell**: bitlockerhelp.mo strings `\system32\bitlockerwizard.exe %1 U` /
`%1 Y` (the Windows BitLocker wizard) and `C:\Program Files\EaseUS\BL`, `temp.dat`
[DECODED strings: MOM-modules/bitlockerhelp.md]. FveOpenVolume/IVolumeAdvanced: zero corpus
hits [UNRESOLVED — not the mechanism].

3.7 Key derivation (in-library, no Windows involvement). The 48-digit recovery-password
stretch is an 8-round word-mixing chain (`x' = ((x>>11|x<<21)^(x<<7|x>>25)^…)`) decompiled at
~:181-230, and the library carries its **own AES-NI rounds** (`aesenc/aesdec/aesenclast/
aesimc` sites at :1290, :1668-1680, :2994-3066, …) — BitLockerLib's only crypto import is
`BCRYPT.DLL::BCryptGenRandom` [DECODED: BitLockerLib_decompiled.c; BitLockerLib_imports.txt;
DOC: bitlockerlib--bitlocker-implementation.md "Key-recovery crypto" (round description
cites decompiled arithmetic; KDF position inferred — labeled there)]. Full API set:
GetFullVolumeEncryptionKey (0x2d030), SetProcessProtectorKey, SetProcessProtectorKeyFromBEK,
GenerateKeys, Encryption/Decryption/CancelEncryption, BuildMetadataEOWInformation (metadata
authoring), LockVolume (0x2dde0), GetBitLockerStatus (0x2cee0) [DOC: bitlockerlib artifact
API table — symbols byte-exact; DECODED cross-verified at the cited RVAs].

3.8 Success. Unlock dialog result states: `"Congratulations! Unlock Successful!"` /
`"Congratulations! Unlocking Successful!"` (BitlockerUnlockRetTitle), content `"Continue to
find your valuable data."`, and the result dialog **echoes the working key**: `"Your
Bitlocker Key:"` + BitlockerUnlockRetFramePassword/LabelPassword + a Copy button
(BitlockerUnlockRetBtnCopy) [DECODED: strings_ascii.txt :15194/:15203-15207; qt_strings_
english.txt :306]. Icons then switch lock→unlock via the type codes 2/4→3/5 (§2.1) and the
scan proceeds on the unlocked volume; "Remaining time: %1" (BitlockerRemainTime) + a
Decrypting label (BitUnlockerDecryptingLabel) cover the in-progress state [DOC: artifacts/
UIUX/15-scenario-flows-nas-bitlocker-linux-pe.md §3 ("scan proceeds on the unlocked volume
(device icons switch lock→unlock via ImageResource.xml type codes 2-5/9-13/17-21/46-49)");
DECODED: strings_ascii.txt :15212, strings_utf16.txt :6256-6258]. `UnlockVolumeAndRefresh`'s
name + the dialog chain (`BitlockerUnlockRetDlg`/`BitlockerUnlockRetWithPwdDlg`) imply
re-enumeration after unlock; an explicit re-enumeration call site is not decoded [UNRESOLVED
for the exact refresh trigger].

## 4. REFUSAL BEHAVIOR

4.1 Wrong key. Inline validation state: `"Verifying"` then `"Incorrect Bitlocker key."`
(translatable, qm id 00014fd2) [DECODED: strings_ascii.txt :15237-15238; qt_strings_english.txt
:619]. Cancel confirmation exists: `"Sure to Cancel Unlocking BitLocker?"` (qm 00027d61)
[DECODED: qt_strings_english.txt :1253].

4.2 Locked volume + user declines to unlock. The unlock dialog offers **`"Search Without
Unlock"`** (qm 000239eb) — an explicit path to proceed without any key [DECODED:
qt_strings_english.txt :1126; strings_ascii.txt :15240]. What that scan actually reads is not
decoded (see §5/UNRESOLVED). No decoded disabled-Scan state for locked rows [UNRESOLVED].

4.3 Auto-unlock failure. `"Bitlocker Automatically Unlock Failed"` state with the MS-account
recovery guide as the suggested remedy: `"Step1: Sign into your Microsoft account"` /
`"Step2: Find your recovery key"` (BitLockerMSGuideDlg) with link
`https://account.microsoft.com/devices/recoverkey` (url_msbitlocker) and copy `"You can
also try to find the recovery key in Microsoft account"` [DECODED: strings_ascii.txt
:15187-15197, :15201; DOC: artifacts/UIUX/03-window-class-map.md :46 ("MS guide")].
Architecture doc: "Disk not writable/BITLOCKER locked: unlock dialogs (password/recovery-key;
FVE keys via service; BitLockerLib PowerShell manage-bde fallback + registry FVE reads)"
[DOC: architecture/04-recovery-workflow.md :182-183].

4.4 Unlocked-but-unreadable (corrupt FVE metadata). No decoded scan-time behavior (no error
string, no refusal code pinned) [UNRESOLVED]. Adjacent capability context: the library can
*author/repair* FVE metadata (BuildMetadataEOWInformation — most-referenced structure builder;
"write capability … metadata parse/author (EOW)") and the pending-operation engine has
`CBitlockerTurnOffOperation` (pause/decrypt flows around recovery of encrypted volumes)
[DOC: bitlockerlib--bitlocker-implementation.md "Engineering assessment"; artifacts/
PartitionRecovery/pending-operation-engine.md :62]. Marketing row "Bitlocker Partition
Missing/Damaged — Repair lost or corrupted Bitlocker partitions" [DECODED: strings_ascii.txt
:14312-14313].

## 5. RAW READ SCOPE

5.1 Yes — raw sectors of a *locked* volume are read, for detection and metadata. Detection
itself reads the locked volume's VBR (`-FVE-FS-` memcmp, §1.1); `ParserBitLocker` parses FVE
metadata (info blocks, backup boot sector — GetBackupBootOffset 0x2ce40, GetInformationOffset,
VolumeSize, SectorSize 0x2f090) from raw sectors via `BitLockerManager::ReadRawData` →
volume-IO object vtable (FUN_18002f000/FUN_180017bd0 chain) on the EPMNtDrv path
(`\\.\EPRDTDRV\<disk#>\<part#>`; imports CreateFileW + DeviceIoControl) [DECODED:
BitLockerLib_decompiled.c ReadRawData :28141-28159 (RVA 0x2f020); DOC: bitlockerlib
implementation API table ("WriteRawData/ReadRawData — raw sector IO … via EPMNtDrv path");
architecture/04-recovery-workflow.md :76-77]. FUN_180020180 additionally constructs a
synthetic FAT32-style VBR bearing "-FVE-FS-" (0xaa55, "NO NAME", "FAT32") — the
metadata-authoring side [DECODED: :17842-17892 region].

5.2 Encrypted-stream scanning. No evidence the engine scans the AES-XTS ciphertext as noise:
the workflow doc states BitLocker volumes get "FVE keys via \\.\Pipe\DRWBitlocker …, content
decrypted XTS-AES" — the engines see a plaintext view [DOC: architecture/04-recovery-workflow.md
:78-79]. Content XTS lives in DRWUI, which imports `LIBCRYPTO-1_1-X64.DLL::EVP_aes_128_xts` +
`EVP_aes_256_xts` [DECODED: ghidra-drwui/DRWUI_imports.txt; DOC: artifacts/DRWUI-exe--main-ui-
architecture.md crypto table :326; artifacts/SaveScan/rsf-format--scan-session.md :22 attributes
the EVP XTS imports to BitLocker content decryption]. BitLockerLib's own AES-NI rounds (§3.7)
handle metadata/VMK-layer crypto [DECODED]. Keys are handed to DRWUI (user mode) only; **no
evidence DRWService or DRWUI pushes keys into the driver stack** — EPMNtDrv/EUDCPEPM decodes
document device open/copy/lock hooks, not FVE key injection [DOC: worklog.md :16-32; UNRESOLVED
for any driver-side decrypt]. The "Search Without Unlock" scan's data source (locked-ciphertext
carve vs. metadata only) is not decoded [UNRESOLVED].

5.3 Noise layer for unlocked volumes. The post-scan filter treats BitLocker housekeeping
files as noise: `FatFilterName` excludes `AadRecoveryPasswordDelete`,
`ClientRecoveryPasswordRotation`, `FveDecryptedVolumeFolder` (Azure AD + FVE state files)
alongside `System Volume Information` [DOC: artifacts/config-files/filtering-priority--
config-layer.md :39, :47].

## 6. PE / BUILDPE VARIANT

6.1 The service ships, the library does not. BUILDPE/EaseUS-x64 (180 files) contains
DRWService.exe as product core ("Same supervisor chain as live Windows (DRWLoader→DRWUI,
BitLocker pipe service …)") [DOC: artifacts/WinPE/pe-payload-census--buildpe-easeus-x64.md
§1 "Product core" row]. But the whole `PartitionRecovery/` directory (31 .mo + 19 DLLs —
which is where BitLockerLib.dll, bitlockerhelp.mo, Device.mo, PartitionRecoveryD.mo live)
is present ONLY in the live tree, and **zero `.mo` files exist anywhere under BUILDPE**
(find-verified) [DOC: pe-payload-census §2 dir table :47, :49; bitlockerlib artifact header
("Binary: og-codebase/PartitionRecovery/BitLockerLib.dll"); mo-module-map :20/:25/:40].

6.2 Consequences. The 9 FS SearchDLL engines + 3 OpenSSL generations ship in PE, so deep/RAW
scan works [DOC: pe-payload-census §1]. In PE, the FVEAutoUnlock registry read + pipe push is
possible (service present) and WinPE boots English-first (software.reg Language=English)
[DOC: pe-payload-census §3; language-packs census :32] — but the BitLockerLib unlock/decrypt
library and the MOM BitLocker helpers are absent, so the in-PE unlock flow's fate (dialog
error vs. hidden tile) is not documented [UNRESOLVED]; no PE-side BitLocker runtime capture
exists in the corpus [UNRESOLVED].

---

## UNRESOLVED — corpus does not document

1. **Scan-button state on a locked row** (disabled vs. routes to unlock dialog) — only the routing table and "Search Without Unlock" string exist; no disabled-state decode.
2. **What "Search Without Unlock" actually scans** — encrypted-stream carve (ciphertext as input) vs. FVE-metadata-only listing; no engine-side decode of a locked-volume scan.
3. **UI password vs. 48-digit-key per dialog** — the input copy takes both ("BitLocker password or 48-bit recovery key"); which dialog variant maps to PSUnlockBitLocker (password) vs. manage-bde (recovery password) is not wired in the decode; BEK-file entry has no decoded dialog either.
4. **Origin of the type-3 protector value string** used by manage-bde in UnlockVolumeAndRefresh (user-entered-and-registered vs. parsed-from-metadata) — not pinned.
5. **Re-enumeration trigger after successful unlock** (name implies refresh; call site not decoded).
6. **Corrupt-FVE-metadata scan-time behavior** (no error string/refusal decoded; only the repair capability and marketing copy exist).
7. **GetVolumeInformation-flag or IOCTL-based FVE detection** — not documented; decoded detection = -FVE-FS- VBR memcmp + Shell property + FVEAutoUnlock registry + WMI.
8. **FveOpenVolume / direct WMI Win32_EncryptableVolume method calls** — no hits; decoded unlock = PowerShell Unlock-BitLocker + manage-bde + bitlockerwizard.exe + registry keys. The WMI namespace string exists in bitlockerhelp.mo but its call sites are not decoded.
9. **Driver-stack key injection** — no evidence any key reaches EPMNtDrv/EUDCPEPM; decryption is user-mode (DRWUI XTS + BitLockerLib AES-NI). Absence of evidence only.
10. **PE BitLocker runtime behavior** — service binary present, library absent; no captured PE run showing what the unlock surface does.
