# REF-NVME-LOG — NVMe SMART/Health Log data path (Microsoft-documented, verified)

Agent B, Phase 0 research. Date verified: 2026-12-02.
Every fact below was verified against a learn.microsoft.com page fetched with WebFetch, or
against the published `windows` crate 0.62.2 source (downloaded from static.crates.io and
inspected locally; docs.rs is a stub for 0.62.2 and 404s these paths — see gaps).
Anything not verifiable is marked **UNVERIFIED**.

---

## 0. SURPRISES / CORRECTIONS TO TASK ASSUMPTIONS

1. **NVME_HEALTH_INFO_LOG is in `nvme.h`, NOT `winioctl.h`.** The task's URL
   `.../winioctl/ns-winioctl-nvme_health_info_log` returns **HTTP 404**. The real page is
   `https://learn.microsoft.com/en-us/windows/win32/api/nvme/ns-nvme-nvme_health_info_log`.
   Consequently, in the `windows` crate 0.62.2 the struct lives in
   `windows::Win32::Storage::Nvme`, NOT `windows::Win32::System::Ioctl`.
2. **Field names differ from the task's assumed names** (matches the real struct):
   - `Temperature[2]` — NOT "CompositeTemperature" (the *concept* is called Composite
     Temperature in the docs' prose, the *field* is `Temperature`)
   - `HostWrittenCommands` — NOT "HostWriteCommands"
   - `PowerCycle` — NOT "PowerCycles"
   - `MediaErrors` — NOT "MediaAndDataIntegrityErrors"
   - `ErrorInfoLogEntryCount` — NOT "NumberOfErrorLogEntries"
   - `Reserved0[26]` (not "Reserved[32]") and trailing `Reserved1[296]`
   - Counter fields are `UCHAR[16]` byte arrays (128-bit LE values in raw form), NOT a u128 type.
3. **docs.rs 0.62.2 is a stub** ("This is a stub. The latest API documentation is here").
   The docs.rs URLs given in the task 404. Working rendered docs for the same crate content:
   `https://microsoft.github.io/windows-docs-rs/doc/windows/...` (verified HTTP 200). Crate
   contents were verified directly from `windows-0.62.2.crate` (crates.io tarball).
4. The Kelvin→Celsius note ("subtract 273") is NOT on the struct page; it appears in the
   worked example on the "Working with NVMe Drives" page (exact quote in §5).
5. `NVME_LOG_PAGE_HEALTH_INFO = 2` (02h) is NOT stated numerically on any learn.microsoft.com
   page I could reach; it is verified from the crate source (`NVME_LOG_PAGES(2i32)`) and is
   consistent with the enum's documented member order. See gaps.

---

## 1. NVME_HEALTH_INFO_LOG — field-by-field reference

Source: https://learn.microsoft.com/en-us/windows/win32/api/nvme/ns-nvme-nvme_health_info_log
Header: **nvme.h**. Minimum supported client: **Windows 10**.
Description: "Contains fields that specify the information contained in the SMART / Health
Information Log page." The log page "provides SMART and general health information over the
life of the controller that is retained across power cycles. The log page is supported on a
global basis. To request the global log page, specify the namespace `FFFFFFFFh`."

### (a) Offset table (512-byte log page; running byte total verified by script)

Offsets are computed from the documented field order and C types (natural alignment:
UCHAR=1, USHORT=2, ULONG=4). The struct page does not print explicit offsets; sizes/offsets
follow from the documented declaration order, which is authoritative.

| # | Field (C name, nvme.h) | C type | Off | Len | End | Meaning (per Microsoft docs) |
|---|------------------------|--------|----:|----:|----:|------------------------------|
| 1 | CriticalWarning | union {bitfield UCHAR; AsUchar} | 0 | 1 | 1 | Critical warnings, see bits below |
| 2 | Temperature | UCHAR[2] | 1 | 2 | 3 | Composite temperature, degrees Kelvin |
| 3 | AvailableSpare | UCHAR | 3 | 1 | 4 | Normalized % (0–100) remaining spare capacity |
| 4 | AvailableSpareThreshold | UCHAR | 4 | 1 | 5 | Threshold % (0–100) for AvailableSpare |
| 5 | PercentageUsed | UCHAR | 5 | 1 | 6 | Vendor estimate of % of NVM life used; 100 = endurance consumed; may exceed 100; >254 shown as 255; updated once per power-on hour |
| 6 | Reserved0 | UCHAR[26] | 6 | 26 | 32 | Reserved |
| 7 | DataUnitRead | UCHAR[16] | 32 | 16 | 48 | 512-byte data units host has read; "reported in thousands and is rounded up. For example, a value of 1 corresponds to 1000 units of 512 bytes read." Includes Compare+Read. NOT including metadata |
| 8 | DataUnitWritten | UCHAR[16] | 48 | 16 | 64 | Same units, writes; includes Write; Write Uncorrectable not counted |
| 9 | HostReadCommands | UCHAR[16] | 64 | 16 | 80 | Number of Read commands completed (NVM set: Compare and Read) |
| 10 | HostWrittenCommands | UCHAR[16] | 80 | 16 | 96 | Number of Write commands completed |
| 11 | ControllerBusyTime | UCHAR[16] | 96 | 16 | 112 | Minutes the controller is busy with I/O commands |
| 12 | PowerCycle | UCHAR[16] | 112 | 16 | 128 | Number of power cycles |
| 13 | PowerOnHours | UCHAR[16] | 128 | 16 | 144 | Power-on hours; excludes low-power-state time |
| 14 | UnsafeShutdowns | UCHAR[16] | 144 | 16 | 160 | Shutdowns where SHN notification was not received prior to power loss |
| 15 | MediaErrors | UCHAR[16] | 160 | 16 | 176 | Occurrences of unrecovered data integrity errors (uncorrectable ECC, CRC, LBA tag mismatch) |
| 16 | ErrorInfoLogEntryCount | UCHAR[16] | 176 | 16 | 192 | Error Information log entries over controller life |
| 17 | WarningCompositeTemperatureTime | ULONG | 192 | 4 | 196 | Minutes operational with Temperature >= WCTEMP and < CCTEMP; 0 if WCTEMP/CCTEMP is 0h |
| 18 | CriticalCompositeTemperatureTime | ULONG | 196 | 4 | 200 | Minutes operational with Temperature > CCTEMP; 0 if CCTEMP is 0h |
| 19–26 | TemperatureSensor1..8 | USHORT each | 200–214 | 2 each | 216 | Current temperature in degrees Kelvin from sensor N |
| 27 | Reserved1 | UCHAR[296] | 216 | 296 | **512** | Reserved |

**Running total: 216 + 296 = 512 bytes.** (Verified programmatically; see §1b note.)

### CriticalWarning bits (documented on the struct page)

The field is a union: `struct { ... } DUMMYSTRUCTNAME` / `AsUchar`. Each bit:
- **bit 0 — AvailableSpaceLow**: "the available spare space has fallen below the threshold"
- **bit 1 — TemperatureThreshold**: "a temperature is above an over temperature threshold or
  below an under temperature threshold"
- **bit 2 — ReliabilityDegraded**: "NVM subsystem reliability has been degraded due to
  significant media related errors or any internal error that degrades NVM subsystem reliability"
- **bit 3 — ReadOnly**: "the media has been placed in read only mode"
- **bit 4 — VolatileMemoryBackupDeviceFailed**: "the volatile memory backup device has
  failed" (only valid if the controller has a volatile memory backup solution)
- bits 5–7 ("Reserved: 3"): "Bits 05:07 of the CriticalWarning structure are reserved."

These bit meanings are corroborated by the temperature-threshold page
(https://learn.microsoft.com/en-us/windows/win32/api/nvme/ns-nvme-nvme_cdw11_feature_temperature_threshold):
"When a temperature is greater than or equal to its corresponding over temperature threshold
or less than or equal to its corresponding under temperature threshold, then bit one of the
CriticalWarning field in the NVME_HEALTH_INFO_LOG structure is set to one."

### Data unit size note

The Microsoft struct page says DataUnitRead/Written count "512 byte data units ... reported
in thousands ... a value of 1 corresponds to 1000 units of 512 bytes read." So 1 unit of the
field's value = 1000 × 512 = **512,000 bytes**. (This matches the NVMe base spec's
"512,000 bytes per unit" definition; the Microsoft page expresses it as "thousands of
512-byte units".) Task's framing "u128 = 16 bytes LE" is right about the raw 16-byte
little-endian encoding; the C type is UCHAR[16].

### 1b. Script-verified size math

Computed by /home/z/my-project/scripts/nvme_size_math.py (kept for re-verification):
field-by-field running offsets as in the table above; total asserted == 512.
Also computed there: query-header 8 bytes, STORAGE_PROTOCOL_SPECIFIC_DATA 40 bytes,
log data at buffer offset 48, total buffer 560 bytes, descriptor 48 bytes.

---

## 2. The query path: IOCTL_STORAGE_QUERY_PROPERTY

Sources (all fetched 2026-12-02):
- https://learn.microsoft.com/en-us/windows/win32/api/winioctl/ni-winioctl-ioctl_storage_query_property
- https://learn.microsoft.com/en-us/windows/win32/api/winioctl/ns-winioctl-storage_property_query
- https://learn.microsoft.com/en-us/windows/win32/api/winioctl/ne-winioctl-storage_property_id
- https://learn.microsoft.com/en-us/windows/win32/api/winioctl/ns-winioctl-storage_protocol_specific_data
- https://learn.microsoft.com/en-us/windows/win32/api/winioctl/ne-winioctl-storage_protocol_type
- https://learn.microsoft.com/en-us/windows/win32/api/winioctl/ne-winioctl-storage_protocol_nvme_data_type
- https://learn.microsoft.com/en-us/windows/win32/api/winioctl/ns-winioctl-storage_protocol_data_descriptor
- https://learn.microsoft.com/en-us/windows/win32/fileio/working-with-nvme-devices

IOCTL page facts: header winioctl.h (include Windows.h); min client Windows XP / server
Windows Server 2003 (protocol-specific properties themselves require Windows 10, per the
STORAGE_PROTOCOL_SPECIFIC_DATA page: min client **Windows 10**, min server **Windows Server
2016**). Input buffer is a STORAGE_PROPERTY_QUERY; "The optional output buffer returned
through the lpOutBuffer parameter can be one of several structures depending on the value of
the PropertyId member"; "If the QueryType member ... is set to PropertyExistsQuery then no
structure is returned."

STORAGE_PROPERTY_QUERY (winioctl.h):
```c
typedef struct _STORAGE_PROPERTY_QUERY {
  STORAGE_PROPERTY_ID PropertyId;   // enum, 4 bytes
  STORAGE_QUERY_TYPE  QueryType;    // enum, 4 bytes; PropertyStandardQuery = 0
  BYTE                AdditionalParameters[1];  // STORAGE_PROTOCOL_SPECIFIC_DATA starts here
} STORAGE_PROPERTY_QUERY;
```
Documented protocol-specific recipe (identical on the STORAGE_PROTOCOL_SPECIFIC_DATA page,
the NVMe data-type page, the descriptor page, and Working with NVMe Drives — quoted from the
latter, which is the most complete):

- "Allocate a buffer that can contains both a STORAGE_PROPERTY_QUERY and a
  STORAGE_PROTOCOL_SPECIFIC_DATA structure."
- "Set the PropertyID field to StorageAdapterProtocolSpecificProperty or
  StorageDeviceProtocolSpecificProperty for a controller or device/namespace request,
  respectively."
- "Set the QueryType field to PropertyStandardQuery."
- "Fill the STORAGE_PROTOCOL_SPECIFIC_DATA structure with the desired values. The start of
  the STORAGE_PROTOCOL_SPECIFIC_DATA is the AdditionalParameters field of
  STORAGE_PROPERTY_QUERY."
- NVMe specifics: ProtocolType = ProtocolTypeNVMe; DataType = NVMeDataTypeLogPage
  ("Use NVMeDataTypeLogPage to get log pages (including SMART/health data)").

STORAGE_PROTOCOL_SPECIFIC_DATA (winioctl.h; the struct page's current declaration has
ProtocolDataRequestSubValue2/3/4; the Working-with-NVMe page shows the same names and notes
the older published layout used `Reserved[3]` in that position — both renderings are 40 bytes):
```c
typedef struct _STORAGE_PROTOCOL_SPECIFIC_DATA {
  STORAGE_PROTOCOL_TYPE ProtocolType;         // enum, 4 bytes
  DWORD DataType;                            // 4  (STORAGE_PROTOCOL_NVME_DATA_TYPE value)
  DWORD ProtocolDataRequestValue;            // 4  (log page id, e.g. NVME_LOG_PAGE_HEALTH_INFO)
  DWORD ProtocolDataRequestSubValue;         // 4  (see below)
  DWORD ProtocolDataOffset;                  // 4  "offset of the data buffer that is from the
                                             //     beginning of this structure. The typical
                                             //     value can be sizeof(STORAGE_PROTOCOL_SPECIFIC_DATA)."
  DWORD ProtocolDataLength;                  // 4  "length of the protocol data"
  DWORD FixedProtocolReturnData;             // 4  "the returned data"
  DWORD ProtocolDataRequestSubValue2;        // 4
  DWORD ProtocolDataRequestSubValue3;        // 4
  DWORD ProtocolDataRequestSubValue4;        // 4
} STORAGE_PROTOCOL_SPECIFIC_DATA;            // total 40 bytes
```

### (b) IOCTL input/output buffer layout (bytes)

Input buffer (single buffer, same one reused for output in Microsoft's examples):

```
Offset  Size  Content
------  ----  ---------------------------------------------------------------
0       4     PropertyId   = StorageDeviceProtocolSpecificProperty (50)
              (StorageAdapterProtocolSpecificProperty (49) for a controller query)
4       4     QueryType    = PropertyStandardQuery (0)
8       40    STORAGE_PROTOCOL_SPECIFIC_DATA:
  +8    4     ProtocolType            = ProtocolTypeNvme (3)
  +12   4     DataType                = NVMeDataTypeLogPage (2)
  +16   4     ProtocolDataRequestValue= NVME_LOG_PAGE_HEALTH_INFO (2)
  +20   4     ProtocolDataRequestSubValue = 0   (see below)
  +24   4     ProtocolDataOffset      = 40 (= sizeof(STORAGE_PROTOCOL_SPECIFIC_DATA))
  +28   4     ProtocolDataLength      = 512 (sizeof(NVME_HEALTH_INFO_LOG))
  +32   4     FixedProtocolReturnData= 0 (filled on return)
  +36   12    ProtocolDataRequestSubValue2/3/4 = 0
48      512   NVME_HEALTH_INFO_LOG page data (512 bytes, 02h)
------
Total input/output buffer: 48 + 512 = 560 bytes
```

Microsoft's own sizing from the example (Working with NVMe Drives):
`bufferLength = FIELD_OFFSET(STORAGE_PROPERTY_QUERY, AdditionalParameters) +
sizeof(STORAGE_PROTOCOL_SPECIFIC_DATA) + NVME_MAX_LOG_SIZE;` where FIELD_OFFSET(...) = 8.
The example then sends the SAME buffer as lpInBuffer and lpOutBuffer, and Microsoft
explicitly recommends this: "Although separate buffers could be allocated for both input and
output, we recommend using a single buffer to query NVMe related-information."

Output buffer interpretation (STORAGE_PROTOCOL_DATA_DESCRIPTOR at offset 0):
```c
typedef struct _STORAGE_PROTOCOL_DATA_DESCRIPTOR {
  DWORD Version;      // +0, 4
  DWORD Size;         // +4, 4  "total size of the descriptor, including the space for all protocol data"
  STORAGE_PROTOCOL_SPECIFIC_DATA ProtocolSpecificData;  // +8, 40
} STORAGE_PROTOCOL_DATA_DESCRIPTOR;  // 48 bytes, then protocol data follows
```
Microsoft's example validates `protocolDataDescr->Version == sizeof(STORAGE_PROTOCOL_DATA_DESCRIPTOR)`
and `Size == sizeof(...)`, then locates the log via
`(PCHAR)protocolData + protocolData->ProtocolDataOffset` — i.e. the 512-byte log page sits
at byte 48 (8-byte query header + 40-byte protocol data struct), exactly where the input
buffer reserved it.

### Buffer sizing rule (documented, quoted)

Two "Important" notes on Working with NVMe Drives (both repeated after the examples):
> "For an IOCTL_STORAGE_QUERY_PROPERTY that uses a STORAGE_PROPERTY_ID of
> StorageAdapterProtocolSpecificProperty, and whose STORAGE_PROTOCOL_SPECIFIC_DATA or
> STORAGE_PROTOCOL_SPECIFIC_DATA_EXT structure is set to ProtocolType=ProtocolTypeNvme and
> DataType=NVMeDataTypeLogPage, set the ProtocolDataLength member of that same structure to
> a minimum value of 512 (bytes)."

Also: "If `ProtocolType` = `ProtocolTypeNvme` and `DataType` = `NVMeDataTypeLogPage`,
callers should request 512 byte chunks of data." (STORAGE_PROPERTY_ID section of the same
page.) No specific buffer *alignment* requirement is documented on these pages for the
query-property path — **UNVERIFIED** (see gaps; in practice the single-buffer pattern with
the structs at offset 0 satisfies any alignment the structs themselves need).

### ProtocolDataRequestValue = NVME_LOG_PAGE_HEALTH_INFO (02h)

`ProtocolDataRequestValue` carries the NVMe log page identifier (LID). The
Working-with-NVMe example sets `protocolData->ProtocolDataRequestValue =
NVME_LOG_PAGE_HEALTH_INFO;` for the SMART/health query. NVME_LOG_PAGES
(https://learn.microsoft.com/en-us/windows/win32/api/nvme/ne-nvme-nvme_log_pages, header
nvme.h) lists `NVME_LOG_PAGE_HEALTH_INFO` as the second member, after NVME_LOG_PAGE_ERROR_INFO,
described as "The SMART / Health Information log page that contains SMART and general health
information. The information contained in the SMART/Health Information log page is defined
in the NVME_HEALTH_INFO_LOG structure." Numeric value **2 (02h)** is verified from the
windows crate source (§4); the learn page does not print the number — see gaps.

### ProtocolDataRequestSubValue = 0

The Working-with-NVMe Get Log Pages example annotates:
- `ProtocolDataRequestSubValue = 0;  // This will be passed as the lower 32 bit of log page
  offset if controller supports extended data for the Get Log Page.`
- SubValue2 = higher 32 bit of log page offset; SubValue3 = "Log Specific Identifier in
  CDW11"; SubValue4 = "will map to STORAGE_PROTOCOL_DATA_SUBVALUE_GET_LOG_PAGE definition,
  then user can pass Retain Asynchronous Event, Log Specific Field."
So SubValue = 0 = zero log-page offset (start of the page). Note this is NOT documented as a
namespace selector on this path; the namespace-specific behavior documented on the struct
page belongs to the NVMe Get Log Page command itself (global page = namespace FFFFFFFFh).

### Required handle privilege (documented, quoted)

CreateFileW "Physical Disks and Volumes" remarks
(https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-createfilew):
> "Direct access to the disk or to a volume is restricted."
> "The following requirements must be met for such a call to succeed:
> - The caller must have administrative privileges. ...
> - The dwCreationDisposition parameter must have the OPEN_EXISTING flag.
> - When opening a volume or floppy disk, the dwShareMode parameter must have the
>   FILE_SHARE_WRITE flag."
Also: "When opening a physical drive x:, the lpFileName string should be the following
form: `\\.\PhysicalDriveX`. Hard disk numbers start at zero." And: "The dwDesiredAccess
parameter can be zero, allowing the application to query device attributes without accessing
a device."

### Pass-through alternative (one line, per task)

IOCTL_STORAGE_PROTOCOL_COMMAND (winioctl.h, min Windows 10) is the direct NVMe pass-through
mechanism, but Microsoft's Working with NVMe Drives page says it "is intended for sending
vendor-specific commands. To send other admin or non-vendor specific NVMe commands such as
Identify, this pass-through IOCTL should not be used. For example,
IOCTL_STORAGE_QUERY_PROPERTY should be used for Identify or Get Log Pages." — so it is NOT
needed for the health-log query.

---

## 3. Determining whether a PhysicalDrive is NVMe

Two documented routes:

**(1) Cheapest first probe — STORAGE_ADAPTER_DESCRIPTOR BusType (recommended).**
IOCTL_STORAGE_QUERY_PROPERTY with PropertyId = StorageAdapterProperty (value 1), QueryType
= PropertyStandardQuery; output STORAGE_ADAPTER_DESCRIPTOR
(https://learn.microsoft.com/en-us/windows/win32/api/winioctl/ns-winioctl-storage_adapter_descriptor,
winioctl.h, min client Windows XP). Field `BusType` "Specifies a value of type
STORAGE_BUS_TYPE that indicates the type of the bus to which the device is connected."
Compare against STORAGE_BUS_TYPE
(https://learn.microsoft.com/en-us/windows/win32/api/winioctl/ne-winioctl-storage_bus_type):
`BusTypeNvme` is member #18 in the documented declaration order (BusTypeUnknown = 0x00 ...
BusTypeNvme, BusTypeSCM, BusTypeUfs, BusTypeNvmeof, BusTypeMax, BusTypeMaxReserved = 0x7F),
i.e. **17 (0x11)** as verified in the crate (the learn page does not print BusTypeNvme's
number — see gaps).
Reason to prefer: it needs no protocol-specific struct, no 512-byte data area, works on the
same PhysicalDrive handle with a tiny fixed-size descriptor, and predates the
protocol-specific query (Windows XP vs Windows 10), so it also cleanly filters out non-NVMe
disks without risking an invalid request.

**(2) Protocol-specific Identify query.** IOCTL_STORAGE_QUERY_PROPERTY with
StorageDeviceProtocolSpecificProperty (or StorageAdapterProtocolSpecificProperty),
ProtocolTypeNvme, DataType = NVMeDataTypeIdentify: "This can be either Identify Controller
data or Identify Namespace data. When this type of data is being queried, the
ProtocolDataRequestValue field ... will have a value of NVME_IDENTIFY_CNS_CONTROLLER for
adapter or NVME_IDENTIFY_CNS_SPECIFIC_NAMESPACE for namespace. If the
ProtocolDataRequestValue is NVME_IDENTIFY_CNS_SPECIFIC_NAMESPACE, the
ProtocolDataRequestSubValue field ... will have a value of the namespace ID."
(https://learn.microsoft.com/en-us/windows/win32/api/winioctl/ne-winioctl-storage_protocol_nvme_data_type).
Useful when you also want Identify Controller data (e.g. WCTEMP/CCTEMP thresholds for
temperature interpretation). Heavier: needs the 40-byte protocol struct + 4096-byte
identify buffer.

---

## 4. windows crate 0.62.2 mapping

Verified against the published crate tarball `windows-0.62.2.crate` (static.crates.io,
sha-checked by download) — source paths below are inside
`src/Windows/Win32/.../mod.rs` of that tarball. docs.rs renders 0.62.2 as a stub; the
equivalent rendered docs are at microsoft.github.io/windows-docs-rs (HTTP 200 verified):

| Rust item | Crate path (0.62.2) | Rust shape | Rendered docs URL (verified 200) |
|---|---|---|---|
| NVME_HEALTH_INFO_LOG | windows::Win32::Storage::Nvme | #[repr(C)], Clone/Copy/Default; fields exactly as §1 (CriticalWarning: NVME_HEALTH_INFO_LOG_0 union {Anonymous: NVME_HEALTH_INFO_LOG_0_0 { _bitfield: u8 }, AsUchar: u8}; Temperature: [u8;2]; ...; DataUnitRead: [u8;16]; HostWrittenCommands: [u8;16]; PowerCycle: [u8;16]; MediaErrors: [u8;16]; ErrorInfoLogEntryCount: [u8;16]; WarningCompositeTemperatureTime: u32; TemperatureSensor1..8: u16; Reserved0: [u8;26]; Reserved1: [u8;296]) | https://microsoft.github.io/windows-docs-rs/doc/windows/Win32/Storage/Nvme/struct.NVME_HEALTH_INFO_LOG.html |
| NVME_LOG_PAGE_HEALTH_INFO | windows::Win32::Storage::Nvme | `NVME_LOG_PAGES(2i32)` — exists, value 2 | https://microsoft.github.io/windows-docs-rs/doc/windows/Win32/Storage/Nvme/constant.NVME_LOG_PAGE_HEALTH_INFO.html |
| NVME_LOG_PAGES (type) | windows::Win32::Storage::Nvme | struct NVME_LOG_PAGES(pub i32) | (same module) |
| NVME_MAX_LOG_SIZE | windows::Win32::Storage::Nvme | u32 = 4096 | (same module) |
| NVME_IDENTIFY_CNS_CONTROLLER | windows::Win32::Storage::Nvme | NVME_IDENTIFY_CNS_CODES(1i32) | (same module) |
| STORAGE_PROPERTY_QUERY | windows::Win32::System::Ioctl | #[repr(C)]: PropertyId: STORAGE_PROPERTY_ID; QueryType: STORAGE_QUERY_TYPE; AdditionalParameters: [u8; 1] | https://microsoft.github.io/windows-docs-rs/doc/windows/Win32/System/Ioctl/struct.STORAGE_PROPERTY_QUERY.html |
| STORAGE_PROTOCOL_SPECIFIC_DATA | windows::Win32::System::Ioctl | #[repr(C)]: ProtocolType: STORAGE_PROTOCOL_TYPE; DataType: u32; ProtocolDataRequestValue: u32; ProtocolDataRequestSubValue: u32; ProtocolDataOffset: u32; ProtocolDataLength: u32; FixedProtocolReturnData: u32; ProtocolDataRequestSubValue2: u32; ProtocolDataRequestSubValue3: u32; ProtocolDataRequestSubValue4: u32 | https://microsoft.github.io/windows-docs-rs/doc/windows/Win32/System/Ioctl/struct.STORAGE_PROTOCOL_SPECIFIC_DATA.html |
| STORAGE_PROTOCOL_DATA_DESCRIPTOR | windows::Win32::System::Ioctl | Version: u32; Size: u32; ProtocolSpecificData: STORAGE_PROTOCOL_SPECIFIC_DATA | (same module) |
| STORAGE_PROPERTY_ID (type) + StorageDeviceProtocolSpecificProperty | windows::Win32::System::Ioctl | struct STORAGE_PROPERTY_ID(pub i32); const StorageDeviceProtocolSpecificProperty = STORAGE_PROPERTY_ID(50i32); StorageAdapterProtocolSpecificProperty = 49; StorageAdapterProperty = 1 | (same module) |
| STORAGE_PROTOCOL_NVME_DATA_TYPE + NVMeDataTypeLogPage | windows::Win32::System::Ioctl | struct(pub i32); NVMeDataTypeUnknown=0, NVMeDataTypeIdentify=1, NVMeDataTypeLogPage=2, NVMeDataTypeFeature=3 (also NVMeDataTypeLogPageEx/NVMeDataTypeFeatureEx exist in the crate but are NOT documented on the learn page) | (same module) |
| STORAGE_PROTOCOL_TYPE + ProtocolTypeNvme | windows::Win32::System::Ioctl | struct(pub i32); ProtocolTypeUnknown=0x00, ProtocolTypeScsi=1, ProtocolTypeAta=2, ProtocolTypeNvme=3, ProtocolTypeSd=4, ... ProtocolTypeProprietary=0x7E, ProtocolTypeMaxReserved=0x7F | (same module) |
| STORAGE_QUERY_TYPE + PropertyStandardQuery | windows::Win32::System::Ioctl | PropertyStandardQuery = 0 | (same module) |
| IOCTL_STORAGE_QUERY_PROPERTY | windows::Win32::System::Ioctl | u32 = 2954240 (0x2D1400) | (same module) |
| IOCTL_STORAGE_PROTOCOL_COMMAND | windows::Win32::System::Ioctl | u32 = 3003328 (pass-through, NOT needed for query-property) | (same module) |
| STORAGE_ADAPTER_DESCRIPTOR | windows::Win32::System::Ioctl | Version: u32; Size: u32; MaximumTransferLength: u32; MaximumPhysicalPages: u32; AlignmentMask: u32; AdapterUsesPio: bool; AdapterScansDown: bool; CommandQueueing: bool; AcceleratedTransfer: bool; BusType: u8; BusMajorVersion: u16; BusMinorVersion: u16; SrbType: u8; AddressType: u8 | (same module) |
| STORAGE_BUS_TYPE + BusTypeNvme | windows::Win32::Storage::FileSystem (NOT System::Ioctl) | struct STORAGE_BUS_TYPE(pub i32); BusTypeNvme = STORAGE_BUS_TYPE(17i32) | https://microsoft.github.io/windows-docs-rs/doc/windows/Win32/Storage/FileSystem/constant.BusTypeNvme.html |
| STORAGE_QUERY_DEPENDENT_VOLUME_{REQUEST,RESPONSE,LEV1_ENTRY,LEV2_ENTRY} | windows::Win32::System::Ioctl | exist (not needed for this data path) | (same module) |
| STORAGE_PROTOCOL_DATA_SUBVALUE_GET_LOG_PAGE | windows::Win32::System::Ioctl | union, exists (referenced by SubValue4 semantics) | (same module) |

Feature flags required (Cargo.toml of 0.62.2): `Win32_Storage_Nvme` (implies `Win32_Storage`),
`Win32_System_Ioctl` (implies `Win32_System`), `Win32_Storage_FileSystem` (for BusTypeNvme).
Note: NVME_HEALTH_INFO_LOG is NOT in System::Ioctl in this crate version — importing from
the wrong module is the likely first compile error.

---

## 5. Composite temperature semantics (documented wording)

- Struct page (Temperature field): "Indicates the composite temperature, in degrees Kelvin,
  of the overall device, including the controller and the NVM subsystem." "Warning and
  critical overheating composite temperature threshold values are reported by the WCTEMP and
  CCTEMP fields in the Identify Controller data structure."
- Kelvin→Celsius: the struct page does NOT give a conversion. The Working with NVMe Drives
  example computes it: `((ULONG)smartInfo->Temperature[1] << 8 | smartInfo->Temperature[0]) - 273`
  — i.e. big-endian-assemble the 2 bytes then **subtract 273** (the docs example uses the
  literal 273; the exact physical constant is 273.15, but the documented code says 273).
- Multi-sensor: "A controller may report up to nine temperature values in the SMART / Health
  Information Log (NVME_HEALTH_INFO_LOG). For example, the Composite Temperature and
  Temperature Sensor 1 through Temperature Sensor 8." (NVME_CDW11_FEATURE_TEMPERATURE_THRESHOLD
  page). Each TemperatureSensorN field "Indicates the current temperature in degrees Kelvin
  reported by temperature sensor N." (struct page).
- Sensor 0 = not implemented: the temperature-threshold page says the over/under threshold
  features "are implemented for all implemented temperature sensors (all Temperature Sensor
  fields that report a non-zero value)" — i.e. a TemperatureSensor field reporting 0 marks an
  unimplemented sensor. The struct page itself does not spell out "0 = not implemented"
  verbatim for the sensor fields; treat that specific sentence as inferred from the
  "non-zero value" wording (flagged in gaps).
- Kelvin applies to thresholds too: TMPTH "Indicates the threshold for the temperature of
  the overall device ... in units of Kelvin."

---

## (e) GAPS / UNVERIFIED

1. **Task URL 404**: `https://learn.microsoft.com/en-us/windows/win32/api/winioctl/ns-winioctl-nvme_health_info_log`
   does not exist (HTTP 404, both with and without trailing slash). The structure is
   documented under nvme.h: `.../api/nvme/ns-nvme-nvme_health_info_log` (used throughout).
2. **Numeric value 2 for NVME_LOG_PAGE_HEALTH_INFO**: no learn.microsoft.com page I fetched
   prints the number; verified as 2 from windows crate 0.62.2 source. Consistent with the
   documented enum order (NVME_LOG_PAGE_ERROR_INFO first, HEALTH_INFO second) but the
   number itself is crate-verified, not docs-page-verified.
3. **BusTypeNvme = 17**: same situation — the learn STORAGE_BUS_TYPE page documents the
   declaration order and 0x00/0x7F endpoints but not each middle member's number; 17 is
   verified from the crate.
4. **Byte offsets of NVME_HEALTH_INFO_LOG fields**: the learn page documents field order and
   types but does not print a byte-offset table; offsets in §1(a) are derived from the
   documented order/types with natural alignment (and the total provably sums to 512, which
   the trailing Reserved1[296] pins exactly). Confidence is high but the specific offset
   numbers themselves are derived, not quoted.
5. **"0 = sensor not implemented" for TemperatureSensor fields**: inferred from the
   temperature-threshold page's "all Temperature Sensor fields that report a non-zero value"
   wording; the struct page does not state it verbatim for sensors.
6. **docs.rs URLs for windows 0.62.2**: docs.rs serves a stub for this version; the
   `docs.rs/windows/0.62.2/windows/Win32/...` URLs 404. Use
   `https://microsoft.github.io/windows-docs-rs/doc/windows/...` (verified 200) or the crate
   tarball itself.
7. **Buffer alignment requirement for IOCTL_STORAGE_QUERY_PROPERTY**: no explicit alignment
   requirement documented on the fetched pages (only offsets within the single buffer);
   marking the absence as noted, UNVERIFIED that none is needed beyond the struct layouts.
8. **STORAGE_PROTOCOL_SPECIFIC_DATA "Reserved" vs SubValue2/3/4 naming**: the task listed
   `Reserved`; the struct page and Working-with-NVMe page document
   ProtocolDataRequestSubValue2/3/4 (crate matches). The older `Reserved[3]` shape appears
   only in the "from Windows 10 and later" snippet on Working-with-NVMe; treat
   SubValue2/3/4 as authoritative (both are 40 bytes, so layout is unaffected).
9. **Exact privilege wording for the IOCTL itself**: the IOCTL page states no privilege
   requirement; the administrator requirement is documented on CreateFileW for opening
   \\.\PhysicalDriveX (quoted in §2). It is the handle, not the IOCTL, that carries the
   requirement.

## Source pages fetched (all 2026-12-02, all learn.microsoft.com)

1. https://learn.microsoft.com/en-us/windows/win32/api/nvme/ns-nvme-nvme_health_info_log
2. https://learn.microsoft.com/en-us/windows/win32/api/nvme/ne-nvme-nvme_log_pages
3. https://learn.microsoft.com/en-us/windows/win32/api/nvme/ns-nvme-nvme_cdw10_get_log_page
4. https://learn.microsoft.com/en-us/windows/win32/api/nvme/ns-nvme-nvme_cdw11_feature_temperature_threshold
5. https://learn.microsoft.com/en-us/windows/win32/api/winioctl/ni-winioctl-ioctl_storage_query_property
6. https://learn.microsoft.com/en-us/windows/win32/api/winioctl/ns-winioctl-storage_property_query
7. https://learn.microsoft.com/en-us/windows/win32/api/winioctl/ne-winioctl-storage_property_id
8. https://learn.microsoft.com/en-us/windows/win32/api/winioctl/ns-winioctl-storage_protocol_specific_data
9. https://learn.microsoft.com/en-us/windows/win32/api/winioctl/ne-winioctl-storage_protocol_type
10. https://learn.microsoft.com/en-us/windows/win32/api/winioctl/ne-winioctl-storage_protocol_nvme_data_type
11. https://learn.microsoft.com/en-us/windows/win32/api/winioctl/ns-winioctl-storage_protocol_data_descriptor
12. https://learn.microsoft.com/en-us/windows/win32/api/winioctl/ns-winioctl-storage_adapter_descriptor
13. https://learn.microsoft.com/en-us/windows/win32/api/winioctl/ne-winioctl-storage_bus_type
14. https://learn.microsoft.com/en-us/windows/win32/fileio/working-with-nvme-devices
15. https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-createfilew
16. https://learn.microsoft.com/en-us/windows/win32/api/winioctl/ (winioctl.h index — confirms
    NVME_HEALTH_INFO_LOG is absent from winioctl.h listings)
17. https://learn.microsoft.com/en-us/windows/win32/fileio/naming-a-file (\\.\ device namespace)
Crate verification: windows-0.62.2.crate from https://static.crates.io/crates/windows/windows-0.62.2.crate
(inspected locally under /home/z/my-project/tmp/win0622/).
