# REF-ATA-SMART — ATA SMART Attribute Data Path (Windows)

Agent C, Phase 0 research. Date: 2026-12-02.
Scope: verify and document the SMART_RCV_DRIVE_DATA IOCTL path, the SENDCMDINPARAMS/IDEREGS/SENDCMDOUTPARAMS structures, the 512-byte SMART attribute table, known attribute IDs, the windows crate 0.62.2 mapping, and the IOCTL_ATA_PASS_THROUGH alternative. No implementation code.

**Sourcing rules used here:** every Microsoft claim cites a learn.microsoft.com page that was actually fetched on 2026-12-02. Community/spec claims (ATA command set, attribute table layout, attribute IDs) are marked `COMMUNITY` and cite smartmontools source or Wikipedia. Anything not verifiable is marked `UNVERIFIED`.

## 0. Critical URL correction (read first)

The win32 API URLs commonly cited for this feature **are dead (HTTP 404)**:

- `https://learn.microsoft.com/en-us/windows/win32/api/winioctl/ni-winioctl-smart_rvc_drive_data` → 404
- `https://learn.microsoft.com/en-us/windows/win32/api/winioctl/ns-winioctl-sendcmdinparams` → 404
- `https://learn.microsoft.com/en-us/windows/win32/api/winioctl/ns-winioctl-ideregs` → 404
- `https://learn.microsoft.com/en-us/windows/win32/api/winioctl/ns-winioctl-sendcmdoutparams` → 404
- `https://learn.microsoft.com/en-us/windows/win32/api/winioctl/ni-winioctl-ioctl_ata_pass_through` / `..._ex` → 404

The live documentation is under the **Windows Hardware DDI reference** (these structures/IOCTLs live in `ntdddisk.h` and `ntddscsi.h`, not the win32 `winioctl.h` public API set). The `winioctl.h` header index (fetched: https://learn.microsoft.com/en-us/windows/win32/api/winioctl/) lists **no** SMART_* IOCTL and no SENDCMD*/IDEREGS/ATA_PASS_THROUGH* structures. Also note: **`IOCTL_ATA_PASS_THROUGH_EX` does not exist** — the ntddscsi.h header index (fetched: https://learn.microsoft.com/en-us/windows-hardware/drivers/ddi/ntddscsi) lists only `IOCTL_ATA_PASS_THROUGH` and `IOCTL_ATA_PASS_THROUGH_DIRECT`; `ATA_PASS_THROUGH_EX` is the *structure* used with `IOCTL_ATA_PASS_THROUGH`.

Live URLs (all fetched 2026-12-02):

| Topic | URL |
| --- | --- |
| SMART_RCV_DRIVE_DATA control code (archived DDI page) | https://learn.microsoft.com/en-us/previous-versions/windows/hardware/device-stage/drivers/ff566204(v=vs.85) |
| SENDCMDINPARAMS | https://learn.microsoft.com/en-us/windows-hardware/drivers/ddi/ntdddisk/ns-ntdddisk-_sendcmdinparams |
| IDEREGS | https://learn.microsoft.com/en-us/windows-hardware/drivers/ddi/ntdddisk/ns-ntdddisk-_ideregs |
| SENDCMDOUTPARAMS | https://learn.microsoft.com/en-us/windows-hardware/drivers/ddi/ntdddisk/ns-ntdddisk-_sendcmdoutparams |
| DRIVERSTATUS | https://learn.microsoft.com/en-us/windows-hardware/drivers/ddi/ntdddisk/ns-ntdddisk-_driverstatus |
| IOCTL_ATA_PASS_THROUGH | https://learn.microsoft.com/en-us/windows-hardware/drivers/ddi/ntddscsi/ni-ntddscsi-ioctl_ata_pass_through |
| ATA_PASS_THROUGH_EX structure | https://learn.microsoft.com/en-us/windows-hardware/drivers/ddi/ntddscsi/ns-ntddscsi-_ata_pass_through_ex |
| CTL_CODE macro / IOCTL layout | https://learn.microsoft.com/en-us/windows-hardware/drivers/kernel/defining-i-o-control-codes |
| FILE_DEVICE_* values | https://learn.microsoft.com/en-us/windows-hardware/drivers/kernel/specifying-device-types |

---

## (a) IOCTL constants table

CTL_CODE formula (Microsoft, verbatim from https://learn.microsoft.com/en-us/windows-hardware/drivers/kernel/defining-i-o-control-codes, where it is shown as defined in *devioctl.h*):

```c
#define CTL_CODE( DeviceType, Function, Method, Access ) (                 \
    ((DeviceType) << 16) | ((Access) << 14) | ((Function) << 2) | (Method) \
)
```

Bit layout (same page): Common bit 31; DeviceType bits 16-30; Access bits 14-15 (FILE_ANY_ACCESS / FILE_READ_DATA / FILE_WRITE_DATA, read+write may be ORed); Custom bit 13; Function bits 2-12; Method bits 0-1 (METHOD_BUFFERED = 0).

`FILE_DEVICE_DISK = 0x00000007` (verbatim from https://learn.microsoft.com/en-us/windows-hardware/drivers/kernel/specifying-device-types: `#define FILE_DEVICE_DISK 0x00000007`).

Decompositions below were computed and re-checked with a script (`/home/z/my-project/scripts/ctl_code_decompose.py`), using the Microsoft formula:

| Constant | Value | DeviceType | Access | Function | Method | Notes / source |
| --- | --- | --- | --- | --- | --- | --- |
| SMART_RCV_DRIVE_DATA | 0x0007C088 (508040) | 7 = FILE_DEVICE_DISK | 3 = FILE_READ_DATA\|FILE_WRITE_DATA (both bits set) | 0x0022 (34) | 0 = METHOD_BUFFERED | Value verified from windows crate 0.62.2 source (508040u32); MS does not print the hex on the DDI page. CTL_CODE decomposition verified against the MS formula. |
| SMART_SEND_DRIVE_COMMAND | 0x0007C084 (508036) | 7 = FILE_DEVICE_DISK | 3 (read+write) | 0x0021 (33) | 0 | windows crate source: 508036u32 |
| SMART_GET_VERSION | 0x00074080 (475264) | 7 = FILE_DEVICE_DISK | 1 (FILE_READ_DATA) | 0x0020 (32) | 0 | windows crate source: 475264u32 |
| SMART_RCV_DRIVE_DATA_EX | 0x0007008C (458892) | 7 = FILE_DEVICE_DISK | 0 (FILE_ANY_ACCESS) | 0x0023 (35) | 0 | windows crate source: 458892u32. Not Microsoft-documented in the pages fetched; listed in crate only. |
| IOCTL_ATA_PASS_THROUGH | 0x0004D02C (315436) | 4 = FILE_DEVICE_CONTROLLER | 3 (read+write) | 0x040B (1035) | 0 | windows crate source: 315436u32 |
| IOCTL_ATA_PASS_THROUGH_DIRECT | 0x0004D030 (315440) | 4 | 3 | 0x040C (1036) | 0 | windows crate source: 315440u32 |
| IOCTL_ATA_PASS_THROUGH_EX | — does not exist | — | — | — | — | Not in ntddscsi.h header index (fetched); `_EX` variants exist only for SCSI/MPIO pass-through IOCTLs. |

**SMART_RCV_DRIVE_DATA documented behavior** (Microsoft, archived DDI page, verbatim key points):

- "Returns the ATA-2 identify data, the Self-Monitoring Analysis and Reporting Technology (SMART) thresholds, or the SMART attributes for the device. This IOCTL must be handled by drivers that support SMART."
- Input: "The buffer at Irp->AssociatedIrp.SystemBuffer contains a SENDCMDINPARAMS structure that describes the request being sent to the device. The irDriveRegs.bCommandReg member specifies ID_CMD when identify data is requested and SMART_CMD when SMART data is requested."
- Input buffer length: "must be >= (sizeof(SENDCMDINPARAMS) - 1)".
- Output buffer length: "must be >= (**sizeof(SENDCMDOUTPARAMS) - 1 + 512**)". (Recorded exactly; the page does not mention READ_ATTRIBUTE_BUFFER_SIZE — that constant comes from ntdddisk.h / the windows crate, value 512.)
- Output: "The driver returns the SENDCMDOUTPARAMS structure and a 512-byte buffer of drive data".
- I/O status: on success Information = `(sizeof(SENDCMDOUTPARAMS) - 1 + 512)`; on failure Information = 0 and Status = "possibly STATUS_INVALID_PARAMETER or STATUS_INSUFFICIENT_RESOURCES".
- For SMART_READ_LOG subcommands, bSectorCountReg must hold the sector count and the output buffer must be >= max(sizeof(SENDCMDOUTPARAMS), sizeof(SENDCMDINPARAMS) - 1 + bSectorCountReg * SMART_LOG_SECTOR_SIZE).
- Requirements: "Supported in Microsoft Windows 2000 and later operating systems. Header: Ntdddisk.h".

**Admin privilege requirement: UNVERIFIED on Microsoft pages.** The archived SMART_RCV_DRIVE_DATA page makes no privilege statement at all. In contrast, the IOCTL_ATA_PASS_THROUGH page states (verbatim): "Applications do not require administrative privileges to send a pass-through request to a device, but they must have read/write access to the device." Community knowledge (not verified on any fetched MS page): obtaining a read/write handle on `\\.\PhysicalDriveN` in practice requires elevation. Treat "SMART_RCV_DRIVE_DATA needs admin" as community knowledge, not MS-documented.

## (b) SENDCMDINPARAMS / IDEREGS register table (values for SMART READ DATA 0xD0)

SENDCMDINPARAMS (Microsoft, verbatim from https://learn.microsoft.com/en-us/windows-hardware/drivers/ddi/ntdddisk/ns-ntdddisk-_sendcmdinparams):

```c
typedef struct _SENDCMDINPARAMS {
  ULONG   cBufferSize;
  IDEREGS irDriveRegs;
  UCHAR   bDriveNumber;
  UCHAR   bReserved[3];
  ULONG   dwReserved[4];
  UCHAR   bBuffer[1];
} SENDCMDINPARAMS, *PSENDCMDINPARAMS, *LPSENDCMDINPARAMS;
```

- `cBufferSize` — "Contains the buffer size, in bytes."
- `irDriveRegs` — "Contains a IDEREGS structure used to report the contents of the IDE controller registers."
- `bDriveNumber` — Microsoft (verbatim): "This member is opaque. Do not use it. The operating system ignores this member, because the physical drive that receives the request depends on the handle that the caller uses when making the request."
- `bReserved[3]`, `dwReserved[4]` — Reserved.
- `bBuffer[1]` — "Pointer to the input buffer." (input data buffer for SMART_WRITE_LOG)

IDEREGS (Microsoft, verbatim from https://learn.microsoft.com/en-us/windows-hardware/drivers/ddi/ntdddisk/ns-ntdddisk-_ideregs — syntax and per-field text):

```c
typedef struct _IDEREGS {
  UCHAR bFeaturesReg;
  UCHAR bSectorCountReg;
  UCHAR bSectorNumberReg;
  UCHAR bCylLowReg;
  UCHAR bCylHighReg;
  UCHAR bDriveHeadReg;
  UCHAR bCommandReg;
  UCHAR bReserved;
} IDEREGS, *PIDEREGS, *LPIDEREGS;
```

| Register | MS-documented meaning (verbatim) | Value for SMART attribute read | Value source |
| --- | --- | --- | --- |
| bFeaturesReg | "Holds the contents of the Features register. This register is used to specify Self-Monitoring Analysis and Reporting Technology (SMART) commands." SMART subcommand list on the page: READ_ATTRIBUTES ("Retrieve the device attributes"), READ_THRESHOLDS, ENABLE_DISABLE_AUTOSAVE, SAVE_ATTRIBUTE_VALUES, EXECUTE_OFFLINE_DIAGS, SMART_READ_LOG, SMART_WRITE_LOG, ENABLE_SMART, DISABLE_SMART, RETURN_SMART_STATUS, ENABLE_DISABLE_AUTO_OFFLINE | **0xD0** (SMART READ DATA / READ_ATTRIBUTES). **The MS page does NOT give hex values for any of these feature names.** | COMMUNITY: smartmontools `atacmds.h` `#define ATA_SMART_READ_VALUES 0xd0` (source: https://raw.githubusercontent.com/smartmontools/smartmontools/master/smartmontools/atacmds.h, fetched 2026-12-02). Crate constant does not exist (see (f)). |
| bSectorCountReg | "Holds the contents of the sector count register. IDE sector count register." | 1 (one 512-byte sector) — COMMUNITY (smartmontools practice); MS does not state it for D0. | COMMUNITY |
| bSectorNumberReg | "Holds the contents of the sector number register." | 0 — COMMUNITY | COMMUNITY |
| bCylLowReg | "Holds the contents of the IDE low-order cylinder register." | **0x4F** — required for SMART commands (SMART CYL LOW). Not stated on any fetched MS page. | COMMUNITY + crate: smartmontools `atacmds.h` `#define SMART_CYL_LOW 0x4F`; windows crate `SMART_CYL_LOW: u32 = 79` (79 = 0x4F, verified). |
| bCylHighReg | "Holds the contents of the IDE high-order cylinder register." | **0xC2** — required for SMART commands (SMART CYL HI). Not stated on any fetched MS page. | COMMUNITY + crate: smartmontools `#define SMART_CYL_HI 0xC2`; windows crate `SMART_CYL_HI: u32 = 194` (194 = 0xC2, verified). |
| bDriveHeadReg | "Holds the contents of the IDE drive/head register." | 0xA0 (LBA bit + drive 0) typical; MS documents nothing about the value. | COMMUNITY: UNVERIFIED against MS docs; smartmontools uses 0xA0/0xB0 for master/slave selection. |
| bCommandReg | "Holds the contents of the IDE command register." MS (SMART_RCV_DRIVE_DATA page): "specifies ID_CMD when identify data is requested and SMART_CMD when SMART data is requested" — **value not printed**. | **0xB0** (SMART_CMD). ID_CMD = 0xEC (identify). | Value from windows crate: `SMART_CMD: u32 = 176` (176 = 0xB0), `ID_CMD: u32 = 236` (236 = 0xEC) — verified in crate source. Names Microsoft-documented, hex values crate/header-verified. |
| bReserved | "Reserved for future use. Should always be zero." | 0 | MS-documented |

Additional Microsoft-documented facts (SENDCMDINPARAMS page, SMART_SEND_DRIVE_COMMAND section): bCommandReg must specify SMART_CMD and bFeaturesReg a SMART subcommand for that other IOCTL; input buffer >= `(sizeof(SENDCMDINPARAMS) - 1)`; for SMART_WRITE_LOG the input must also hold `bSectorCountReg * SMART_LOG_SECTOR_SIZE` bytes in bBuffer.

## (c) SENDCMDOUTPARAMS layout

Microsoft, verbatim from https://learn.microsoft.com/en-us/windows-hardware/drivers/ddi/ntdddisk/ns-ntdddisk-_sendcmdoutparams:

```c
typedef struct _SENDCMDOUTPARAMS {
  ULONG        cBufferSize;
  DRIVERSTATUS DriverStatus;
  UCHAR        bBuffer[1];
} SENDCMDOUTPARAMS, *PSENDCMDOUTPARAMS, *LPSENDCMDOUTPARAMS;
```

- `cBufferSize` — "Contains the size in bytes of the buffer pointed to by bBuffer."
- `DriverStatus` — "Contains a DRIVERSTATUS structure that indicates the driver status."
- `bBuffer[1]` — "Pointer to a buffer in which to store the data read from the drive." **The 512-byte sector data lands here, immediately after the struct header** (the MS SMART_RCV_DRIVE_DATA page: "The driver returns the SENDCMDOUTPARAMS structure and a 512-byte buffer of drive data" and, for READ_LOG, "The data read from the log will be placed in the buffer specified by the bBuffer member of SENDCMDOUTPARAMS").

DRIVERSTATUS (Microsoft, verbatim from https://learn.microsoft.com/en-us/windows-hardware/drivers/ddi/ntdddisk/ns-ntdddisk-_driverstatus):

```c
typedef struct _DRIVERSTATUS {
  UCHAR bDriverError;
  UCHAR bIDEError;
  UCHAR bReserved[2];
  ULONG dwReserved[2];
} DRIVERSTATUS, *PDRIVERSTATUS, *LPDRIVERSTATUS;
```

- `bDriverError` — "Error code from driver, or 0 if no error."
- `bIDEError` — "Contents of IDE Error register."
- `bReserved[2]`, `dwReserved[2]` — Reserved.

The numeric driver-error codes are NOT documented on the MS DRIVERSTATUS page. Values verified from the windows crate 0.62.2 source (`Win32::System::Ioctl`), which mirrors ntdddisk.h: SMART_NO_ERROR=0, SMART_IDE_ERROR=1, SMART_INVALID_FLAG=2, SMART_INVALID_COMMAND=3, SMART_INVALID_BUFFER=4, SMART_INVALID_DRIVE=5, SMART_INVALID_IOCTL=6, SMART_ERROR_NO_MEM=7, SMART_INVALID_REGISTER=8, SMART_NOT_SUPPORTED=9, SMART_NO_IDE_DEVICE=10. (Crate/header-verified, not MS-page-verified.)

Packed sizes (windows crate marks both `#[repr(C, packed(1))]`; computed: SENDCMDINPARAMS = 33 bytes, SENDCMDOUTPARAMS = 17 bytes, so the documented output allocation is `17 - 1 + 512 = 528` bytes).

## (d) The 512-byte SMART attribute table (READ DATA, subcommand 0xD0 response)

**Marked clearly: this layout is ATA spec / community-documented (smartmontools), NOT a Microsoft structure.** Microsoft documents only that 512 bytes of "drive data" are returned in bBuffer. Source: smartmontools `atacmds.h` (fetched 2026-12-02, https://raw.githubusercontent.com/smartmontools/smartmontools/master/smartmontools/atacmds.h), which encodes the layout in `struct ata_smart_values` with `STATIC_ASSERT(sizeof(ata_smart_values) == 512)` and `STATIC_ASSERT(sizeof(ata_smart_attribute) == 12)`.

Sector layout (offsets within the 512-byte bBuffer payload):

| Offset | Size | Field (smartmontools `ata_smart_values`) | Notes |
| --- | --- | --- | --- |
| 0-1 | 2 | `revnumber` (u16 LE) | SMART data structure version ("version" at offset 0 — verified). |
| 2-361 | 360 | `vendor_attributes[30]` — 30 attribute entries x 12 bytes | Entry i starts at `2 + 12*i`. Verified against struct. |
| 362 | 1 | `offline_data_collection_status` | "off-line data collection status at 362" — verified. |
| 363 | 1 | `self_test_exec_status` | self-test execution status — verified. |
| 364-365 | 2 | `total_time_to_complete_off_line` (u16) | minutes; "IBM different" per smartmontools comment. |
| 366 | 1 | `vendor_specific_366` | "Maxtor & IBM current segment pointer". |
| 367 | 1 | `offline_data_collection_capability` | |
| 368-369 | 2 | `smart_capability` (u16) | |
| 370 | 1 | `errorlog_capability` | |
| 371 | 1 | `vendor_specific_371` | Maxtor/IBM self-test failure checkpoint. |
| 372 | 1 | `short_test_completion_time` | minutes. |
| 373 | 1 | `extend_test_completion_time_b` | "If 0xff, use 16-bit value below". |
| 374 | 1 | `conveyance_test_completion_time` | |
| 375-376 | 2 | `extend_test_completion_time_w` (u16) | per smartmontools: "added to T13/1699-D Revision 1c, April 2005". |
| 377-385 | 9 | `reserved_377_385[9]` | |
| 386-510 | 125 | `vendor_specific_386_510[125]` | vendor-specific; smartmontools notes "Maxtor bytes 508-509 Attribute/Threshold Revision #". Do NOT interpret as capacity/health — vendor-specific passthrough only. |
| 511 | 1 | `chksum` | data structure checksum. |

Per-entry 12-byte map (`struct ata_smart_attribute`, smartmontools; running offsets for entry i, base = 2 + 12*i):

| Entry offset | Size | Field | Running example (entry 0 / entry 1 / entry 2) |
| --- | --- | --- | --- |
| +0 | 1 | `id` — attribute ID | 2 / 14 / 26 |
| +1..+2 | 2 | `flags` (u16 LE) | 3-4 / 15-16 / 27-28 |
| +3 | 1 | `current` (normalized current value) | 5 / 17 / 29 |
| +4 | 1 | `worst` (normalized worst value) | 6 / 18 / 30 |
| +5..+10 | 6 | `raw[6]` (raw value, little-endian) | 7-12 / 19-24 / 31-36 |
| +11 | 1 | `reserv` (reserved) | 13 / 25 / 37 |

- Terminator rule: an entry with `id == 0` ends the attribute list; remaining entries are unused. (COMMUNITY — smartmontools practice; consistent with Wikipedia's "Drives do not support all attribute codes".)
- Entry 29 occupies bytes 350-361; the tail (offset 362+) follows immediately.
- Discrepancy note (honesty): the Wikipedia S.M.A.R.T. article (fetched) describes the 12-byte record as "1 byte ID, 1 byte status flags, 1 byte threshold, 1 byte normalized value, plus 8 vendor bytes", with the raw value commonly 6 bytes inside the vendor area. The smartmontools struct (id, flags u16, current, worst, raw[6], reserv) is the layout actually implemented by every tool and asserted to 12 bytes; prefer it. Thresholds are NOT in this sector — they come from the separate READ THRESHOLDS response.

## (e) Known attribute ID table

COMMUNITY / vendor knowledge — cited source: Wikipedia "Self-Monitoring, Analysis and Reporting Technology" (fetched 2026-12-02, https://en.wikipedia.org/wiki/Self-Monitoring,_Analysis_and_Reporting_Technology). Wikipedia itself cautions: "Each drive manufacturer defines a set of attributes"; meanings "varies between manufacturers, and are sometimes considered a trade secret"; the list is "a general guide only".

| ID (dec/hex) | Name (as listed by source) | Notes |
| --- | --- | --- |
| 5 / 0x05 | Reallocated Sectors Count | |
| 9 / 0x09 | Power-On Hours | raw semantics vary by vendor (minutes vs hours vs 48-bit counter) — community knowledge |
| 12 / 0x0C | Power Cycle Count | |
| 173 / 0xAD | SSD Wear Leveling Count | Wikipedia lists 173 as "SSD Wear Leveling Count" |
| 177 / 0xB1 | Wear Range Delta | **Correction to the task brief:** Wikipedia lists 177 as "Wear Range Delta", NOT "Wear Leveling Count" (that is 173, per the same table). |
| 187 / 0xBB | Reported Uncorrectable Errors | |
| 190 / 0xBE | Temperature Difference or Airflow Temperature | the "Airflow Temperature" variant of temperature |
| 194 / 0xC2 | Temperature or Temperature Celsius | |
| 196 / 0xC4 | Reallocation Event Count | |
| 197 / 0xC5 | Current Pending Sector Count | |
| 198 / 0xC6 | (Offline) Uncorrectable Sector Count | a.k.a. Offline Uncorrectable / UNC |
| 199 / 0xC7 | UltraDMA CRC Error Count | |
| 231 / 0xE7 | Life Left (SSDs) or Temperature | SSD-specific on some vendors; pre-2010 drives used it as temperature |
| 233 / 0xE9 | Media Wearout Indicator (SSDs) or Power-On Hours | SSD-specific on some vendors; pre-2010 drives used it as power-on hours |

**No-fake-values rule (important):** attribute raw meanings for SSD-specific IDs (231, 233, 177, 173, 170-176, 232, 233-249...) are vendor-specific; Wikipedia explicitly documents vendor families (170-176 Intel/Kingston/Samsung, 22 HGST, 23/24 Toshiba, 183/185/186 WD, 246-248 Micron). Present these strictly as raw passthrough (ID + value/worst + raw hex/dec); NEVER convert to "% health / life left" without vendor-specific knowledge. Same for raw values of 1/7/195, which are "often not meaningful as a decimal number" (Wikipedia, verbatim fragment).

## (f) windows crate 0.62.2 mapping table

Verified against the actual crate source downloaded from crates.io (`windows-0.62.2.crate`, sha-checked download, inspected `src/Windows/Win32/System/Ioctl/mod.rs` and `src/Windows/Win32/Storage/IscsiDisc/mod.rs`). Note: docs.rs pages for `windows` 0.62.2 are stubs ("This is a stub. The latest API documentation is here: https://microsoft.github.io/windows-docs-rs/") — the canonical browsable docs are the Microsoft-hosted mirror; mirror URLs verified HTTP 200 on 2026-12-02. Feature gates: `Win32_System_Ioctl = ["Win32_System"]`, `Win32_Storage_IscsiDisc = ["Win32_Storage"]` (crate Cargo.toml).

| Item | Rust name / value | Module | Mirror docs URL (verified 200) |
| --- | --- | --- | --- |
| SMART_RCV_DRIVE_DATA | `pub const SMART_RCV_DRIVE_DATA: u32 = 508040u32` | `windows::Win32::System::Ioctl` | https://microsoft.github.io/windows-docs-rs/doc/windows/Win32/System/Ioctl/constant.SMART_RCV_DRIVE_DATA.html |
| SMART_SEND_DRIVE_COMMAND | `u32 = 508036` | same | https://microsoft.github.io/windows-docs-rs/doc/windows/Win32/System/Ioctl/constant.SMART_SEND_DRIVE_COMMAND.html |
| SMART_GET_VERSION | `u32 = 475264` | same | https://microsoft.github.io/windows-docs-rs/doc/windows/Win32/System/Ioctl/constant.SMART_GET_VERSION.html |
| SMART_RCV_DRIVE_DATA_EX | `u32 = 458892` | same | (exists in crate; not MS-page-documented) |
| SENDCMDINPARAMS | `pub struct SENDCMDINPARAMS { pub cBufferSize: u32, pub irDriveRegs: IDEREGS, pub bDriveNumber: u8, pub bReserved: [u8; 3], pub dwReserved: [u32; 4], pub bBuffer: [u8; 1] }` — `#[repr(C, packed(1))]` | same | https://microsoft.github.io/windows-docs-rs/doc/windows/Win32/System/Ioctl/struct.SENDCMDINPARAMS.html |
| SENDCMDOUTPARAMS | `pub struct SENDCMDOUTPARAMS { pub cBufferSize: u32, pub DriverStatus: DRIVERSTATUS, pub bBuffer: [u8; 1] }` — `#[repr(C, packed(1))]` | same | https://microsoft.github.io/windows-docs-rs/doc/windows/Win32/System/Ioctl/struct.SENDCMDOUTPARAMS.html |
| IDEREGS | `pub struct IDEREGS { bFeaturesReg: u8, bSectorCountReg: u8, bSectorNumberReg: u8, bCylLowReg: u8, bCylHighReg: u8, bDriveHeadReg: u8, bCommandReg: u8, bReserved: u8 }` — `#[repr(C)]` (not packed) | same | https://microsoft.github.io/windows-docs-rs/doc/windows/Win32/System/Ioctl/struct.IDEREGS.html |
| DRIVERSTATUS | `pub struct DRIVERSTATUS { pub bDriverError: u8, pub bIDEError: u8, pub bReserved: [u8; 2], pub dwReserved: [u32; 2] }` — `#[repr(C, packed(1))]` | same | https://microsoft.github.io/windows-docs-rs/doc/windows/Win32/System/Ioctl/struct.DRIVERSTATUS.html |
| SMART_CMD | `u32 = 176` (0xB0) | same | https://microsoft.github.io/windows-docs-rs/doc/windows/Win32/System/Ioctl/constant.SMART_CMD.html |
| SMART_CYL_LOW | `u32 = 79` (0x4F) | same | https://microsoft.github.io/windows-docs-rs/doc/windows/Win32/System/Ioctl/constant.SMART_CYL_LOW.html |
| SMART_CYL_HI | `u32 = 194` (0xC2) | same | https://microsoft.github.io/windows-docs-rs/doc/windows/Win32/System/Ioctl/constant.SMART_CYL_HI.html |
| ID_CMD | `u32 = 236` (0xEC) | same | (identify command) |
| SMART_READ_LOG / SMART_WRITE_LOG | `u32 = 213` (0xD5) / `u32 = 214` (0xD6) | same | |
| READ_ATTRIBUTE_BUFFER_SIZE / READ_THRESHOLD_BUFFER_SIZE | `u32 = 512` each | same | matches the "+512" in the MS buffer-size rule |
| SMART driver error codes | SMART_NO_ERROR=0 … SMART_NO_IDE_DEVICE=10 (full list in (c)) | same | |
| **SMART_READ_DATA (0xD0)** | **NOT PRESENT** — no such constant anywhere in the crate (full-source grep: zero hits for SMART_READ_DATA / READ_ATTRIBUTES / READ_ATTRIBUTE_THRESHOLDS) | — | **Must be defined locally with a citation comment**, e.g. `/// SMART READ DATA subcommand, ATA feature value 0xD0 (smartmontools atacmds.h ATA_SMART_READ_VALUES; MS names it READ_ATTRIBUTES in IDEREGS docs without a value).` Same for the 0xD1 thresholds code. |
| ATA_PASS_THROUGH_EX | `pub struct ATA_PASS_THROUGH_EX { pub Length: u16, pub AtaFlags: u16, pub PathId: u8, pub TargetId: u8, pub Lun: u8, pub ReservedAsUchar: u8, pub DataTransferLength: u32, pub TimeOutValue: u32, pub ReservedAsUlong: u32, pub DataBufferOffset: usize, pub PreviousTaskFile: [u8; 8], pub CurrentTaskFile: [u8; 8] }` — `#[repr(C)]` | `windows::Win32::Storage::IscsiDisc` | https://microsoft.github.io/windows-docs-rs/doc/windows/Win32/Storage/IscsiDisc/struct.ATA_PASS_THROUGH_EX.html |
| ATA_PASS_THROUGH_DIRECT / DIRECT32 / EX32 | also present in same module (DIRECT uses `DataBuffer: *mut c_void` instead of `DataBufferOffset: usize`) | same | https://microsoft.github.io/windows-docs-rs/doc/windows/Win32/Storage/IscsiDisc/struct.ATA_PASS_THROUGH_DIRECT.html |
| IOCTL_ATA_PASS_THROUGH | `u32 = 315436` (0x0004D02C) | same | https://microsoft.github.io/windows-docs-rs/doc/windows/Win32/Storage/IscsiDisc/constant.IOCTL_ATA_PASS_THROUGH.html |
| IOCTL_ATA_PASS_THROUGH_DIRECT | `u32 = 315440` (0x0004D030) | same | https://microsoft.github.io/windows-docs-rs/doc/windows/Win32/Storage/IscsiDisc/constant.IOCTL_ATA_PASS_THROUGH_DIRECT.html |
| ATA_FLAGS_* | DRDY_REQUIRED=1, DATA_IN=2, DATA_OUT=4, 48BIT_COMMAND=8, USE_DMA=16, NO_MULTIPLE=32 (all `u32`) | same | matches the MS ATA_PASS_THROUGH_EX page table |

Caveats for the implementer: the packed(1) structs contain `u32` fields at unaligned offsets — take raw pointers/`read_unaligned`, do not take references to fields; `bBuffer: [u8; 1]` is a 1-byte tail array, allocate `sizeof(SENDCMDOUTPARAMS) - 1 + 512 = 528` bytes total and read the payload from offset 16 (17-1).

## (g) ATA_PASS_THROUGH_EX — the documented alternative

IOCTL_ATA_PASS_THROUGH (Microsoft, verbatim from https://learn.microsoft.com/en-us/windows-hardware/drivers/ddi/ntddscsi/ni-ntddscsi-ioctl_ata_pass_through):

- "Allows an application to send almost any ATA command to a target device", with restrictions (verbatim list): requests must go to the class driver if one exists for the device type; cannot be used if the command requires the underlying driver to access memory directly (use IOCTL_ATA_PASS_THROUGH_DIRECT then); "Applications must not attempt to send a pass-through request asynchronously. All pass-through requests must be synchronous."; and "Applications do not require administrative privileges to send a pass-through request to a device, but they must have read/write access to the device."
- "The calling application provides the ATA task file register contents for the intended command in the ATA_PASS_THROUGH_EX structure. The system double buffers all data transfers. This request is typically used for transferring small amounts of data (less than 16 KB)."
- Caller initializes all members except PathId/TargetId/Lun (port driver fills those). Read command: InputBufferLength = sizeof(ATA_PASS_THROUGH_EX); output = struct + DataTransferLength bytes located at DataBufferOffset from the start of the structure. Port driver updates CurrentTaskFile with the device's output registers on completion; the application interprets output registers for errors.
- Requirements: "Available starting with Windows Server 2003. Header: ntddscsi.h". Major code IRP_MJ_DEVICE_CONTROL.

ATA_PASS_THROUGH_EX structure fields (Microsoft, verbatim from https://learn.microsoft.com/en-us/windows-hardware/drivers/ddi/ntddscsi/ns-ntddscsi-_ata_pass_through_ex):

| Field | MS-documented meaning (verbatim) |
| --- | --- |
| Length (USHORT) | "Specifies the length in bytes of the ATA_PASS_THROUGH_EX structure." |
| AtaFlags (USHORT) | "Indicates the direction of data transfer and specifies the kind of operation to be performed." Values: ATA_FLAGS_DRDY_REQUIRED ("Wait for DRDY status…"), ATA_FLAGS_DATA_IN ("Read data from the device"), ATA_FLAGS_DATA_OUT ("Write data to the device"), ATA_FLAGS_48BIT_COMMAND ("uses the 48-bit LBA feature set … PreviousTaskFile … should be valid"), ATA_FLAGS_USE_DMA ("Set the transfer mode to DMA"), ATA_FLAGS_NO_MULTIPLE ("Read single sector only"). |
| PathId / TargetId / Lun (UCHAR) | IDE port/bus, target device, logical unit — "This value is set by the port driver." |
| ReservedAsUchar | Reserved. |
| DataTransferLength (ULONG) | "Indicates the size, in bytes, of the data buffer. If an underrun occurs, the miniport driver must update this member to the number of bytes that were actually transferred." |
| TimeOutValue (ULONG) | "number of seconds that are allowed for the request to execute" before the port driver times it out. |
| ReservedAsUlong | Reserved. |
| DataBufferOffset (ULONG_PTR) | "Specifies the offset, in bytes, from the beginning of this structure to the data buffer." |
| PreviousTaskFile[8] | "contents of the task file input registers prior to the current pass-through command … not used when the ATA_FLAGS_48BIT_COMMAND flag is not set." |
| CurrentTaskFile[8] | "Specifies the content of the task file register on both input and output." |

CurrentTaskFile byte map (Microsoft tables, verbatim) — INPUT: byte 0 Features, 1 Sector count, 2 Sector number, 3 Cylinder low, 4 Cylinder high, 5 Device/head, 6 Command, 7 Reserved. OUTPUT (after completion): byte 0 Error, 1 Sector count, 2 Sector number, 3 Cylinder low, 4 Cylinder high, 5 Device/head, 6 Status, 7 Reserved.

For a SMART READ DATA (0xD0) via this path: CurrentTaskFile = [0xD0, 1, 0, 0x4F, 0xC2, 0xA0, 0xB0, 0], AtaFlags = ATA_FLAGS_DATA_IN (| ATA_FLAGS_DRDY_REQUIRED per some bridges), DataTransferLength = 512, DataBufferOffset = sizeof(ATA_PASS_THROUGH_EX) (40 on x64-ABI — computed: 2+2+1+1+1+1+4+4+4+ptr(8)+8+8 = 44? see UNVERIFIED note below), Length = sizeof(ATA_PASS_THROUGH_EX). The 512-byte table (layout in (d)) then lands at DataBufferOffset. Register values themselves are community knowledge as in (b); the mapping of bytes to registers is Microsoft-documented.

**Why this path matters (USB bridges):** the claim "USB bridges pass ATA commands as SCSI per SAT, so ATA passthrough often needs IOCTL_ATA_PASS_THROUGH instead of SMART_RCV_DRIVE_DATA" is **COMMUNITY knowledge — UNVERIFIED against Microsoft documentation**. What Microsoft actually documents: (1) SMART_RCV_DRIVE_DATA is an ntdddisk.h IOCTL that "must be handled by drivers that support SMART" and originates in the ATA-2/IDE world; (2) IOCTL_ATA_PASS_THROUGH lives in ntddscsi.h — the SCSI port driver stack (the crate even exposes `DD_SCSI_DEVICE_NAME = "\\Device\\ScsiPort"` in the same module) — and sends an embedded ATA command through the port driver, which is the stack USB/UAS storage devices attach to. The inference "USB-attached ATA disks are more likely reachable via the scsiport/storport pass-through than via the IDE-path SMART IOCTL" is reasonable but was not found stated on any fetched MS page; smartmontools.org pages timed out during this research, so no community citation was fetched for it either.

## (h) Gaps / UNVERIFIED

1. **IOCTL_ATA_PASS_THROUGH_EX does not exist** (task brief assumed it). Only IOCTL_ATA_PASS_THROUGH / _DIRECT, with structures ATA_PASS_THROUGH_EX / _DIRECT (and 32-bit variants). Verified via the ntddscsi.h header index.
2. **Admin privilege for SMART_RCV_DRIVE_DATA: UNVERIFIED.** No Microsoft page fetched states a privilege requirement for it. IOCTL_ATA_PASS_THROUGH explicitly needs no admin but needs read/write device access. The practical need for elevation to open `\\.\PhysicalDriveN` read/write is community knowledge.
3. **Hex values of SMART feature subcommands (0xD0, 0xD1, 0xD5, 0xD6, 0xD8, 0xD9, 0xDA, 0xDB) are NOT Microsoft-documented.** MS names them (READ_ATTRIBUTES, READ_THRESHOLDS, SMART_READ_LOG, …) without values; values come from smartmontools atacmds.h (0xD0 READ VALUES, 0xD1 READ_THRESHOLDS, 0xD2 AUTOSAVE, 0xD3 SAVE, 0xD4 IMMEDIATE_OFFLINE, 0xD5 READ_LOG_SECTOR, 0xD6 WRITE_LOG_SECTOR, 0xD7 WRITE_THRESHOLDS, 0xD8 ENABLE, 0xD9 DISABLE, 0xDA STATUS, 0xDB AUTO_OFFLINE per SFF 8035i Rev 2).
4. **Cylinder values 0x4F/0xC2 required for SMART commands: community-documented** (smartmontools `SMART_CYL_LOW/SMART_CYL_HI` defines) and present as constants in the windows crate (79/194), but not stated on any Microsoft page fetched. The crate constants are strong corroboration (they are generated from Windows headers) but the MS *pages* don't explain them.
5. **bDriveHeadReg = 0xA0/0xB0 master/slave and LBA bit semantics: UNVERIFIED** on MS pages (MS only says "Holds the contents of the IDE drive/head register"). Community knowledge.
6. **The 512-byte attribute table layout: community/spec (smartmontools), not Microsoft.** MS documents only "a 512-byte buffer of drive data". Wikipedia's description of the 12-byte record differs slightly (mentions a threshold byte inside the record); the smartmontools layout (id/flags/current/worst/raw[6]/reserv) is the implemented one and is asserted to 12 bytes in their source.
7. **Thresholds (subcommand 0xD1):** Microsoft *does* document that SMART_RCV_DRIVE_DATA can return "the SMART thresholds" and IDEREGS lists READ_THRESHOLDS as a bFeaturesReg value — but without the 0xD1 value, and with no threshold-sector structure documented anywhere on MS pages fetched. Decision recommendation (marked: community-informed judgment): fetching thresholds is the *same* IOCTL path, not a second fragile one (same buffers, only bFeaturesReg 0xD1 vs 0xD0), but the response layout is undocumented-by-MS and ATA-4+ deprecated mandatory attribute tables (per Wikipedia: ATA-4 "removed the requirement to keep an internal attribute table, mandating only an 'OK'/'NOT OK' result"). Recommendation: model `threshold: Option<u8>` = None by default; populate only if the 0xD1 read succeeds and the returned sector parses; never synthesize a threshold.
8. **windows crate docs.rs URLs for 0.62.2 are stubs**; the browsable canonical docs are https://microsoft.github.io/windows-docs-rs/ (verified live). The mapping table in (f) was verified directly from the crates.io-published source, which is authoritative for the pinned version.
9. **USB/SAT bridge behavior: UNVERIFIED** (see end of (g)). No fetched source, Microsoft or community, states which IOCTL works over which bridge. Needs on-hardware testing (Agent D/E scope).
10. **SMART_RCV_DRIVE_DATA_EX (0x7008C)** exists as a crate constant but no Microsoft page for it was found/fetched; purpose UNVERIFIED.
11. Computed `sizeof(ATA_PASS_THROUGH_EX)` on x64 was not independently re-verified against a Microsoft statement (MS does not print the size); use `size_of::<<ATA_PASS_THROUGH_EX>>()` at runtime rather than a hard-coded constant. UNVERIFIED as a number.

## Primary-path recommendation (Agent C opinion, based on the above)

Implement **SMART_RCV_DRIVE_DATA first, IOCTL_ATA_PASS_THROUGH as the fallback**, for an ATA-attribute reading feature:

- SMART_RCV_DRIVE_DATA is the purpose-built, simplest path: one structure pair, documented 512-byte output rule, documented ID_CMD/SMART_CMD usage, and the windows crate ships every struct and the SMART_CMD/CYL constants for it. It is the minimal-risk primary for internal SATA/IDE disks.
- IOCTL_ATA_PASS_THROUGH is the documented generalization ("almost any ATA command") through the SCSI port stack with an explicit no-admin-but-read/write-access statement — the better bet for USB/bridge-attached drives, at the cost of manual task-file byte layout and double-buffered data placement. The missing 0xD0 constant must be defined locally in both paths (cite smartmontools atacmds.h).
- Both paths return the same 512-byte sector; parse it once with the (d) layout, present unknown/vendor-specific attributes as raw passthrough only (no-fake-values rule, (e)).
