# REF-WMI-COUNTERS — WMI Storage Reliability Counter Classes (Verified vs Microsoft Learn)

**Agent D — Phase 0 research. Date: 2026-12-02.**
Every "VERIFIED" fact below was read from the cited learn.microsoft.com page during this session.
Anything not confirmed on a fetched page is marked **UNVERIFIED**.

**Important URL note (affects all links):** the entire Storage Management (stormgmt) doc set
was moved off `learn.microsoft.com/en-us/previous-versions/windows/desktop/stormgmt/*` — those URLs
now return **HTTP 404** (verified with curl this session). The live canonical pages are under
`https://learn.microsoft.com/en-us/windows-hardware/drivers/storage/...`. Both URL forms are given
for each class; the `windows-hardware` one is the one actually fetched and quoted.

Verified pages fetched this session:

| Page | URL (fetched) |
| --- | --- |
| MSFT_StorageReliabilityCounter | https://learn.microsoft.com/en-us/windows-hardware/drivers/storage/msft-storagereliabilitycounter |
| MSFT_StorageReliabilityCounter.Reset | https://learn.microsoft.com/en-us/windows-hardware/drivers/storage/msft-storagereliabilitycounter-reset |
| MSFT_PhysicalDisk | https://learn.microsoft.com/en-us/windows-hardware/drivers/storage/msft-physicaldisk |
| MSFT_PhysicalDiskToStorageReliabilityCounter | https://learn.microsoft.com/en-us/windows-hardware/drivers/storage/msft-physicaldisktostoragereliabilitycounter |
| MSFT_DiskToStorageReliabilityCounter | https://learn.microsoft.com/en-us/windows-hardware/drivers/storage/msft-disktostoragereliabilitycounter |
| MSFT_Disk | https://learn.microsoft.com/en-us/windows-hardware/drivers/storage/msft-disk |
| MSFT_StorageObject (base class) | https://learn.microsoft.com/en-us/windows-hardware/drivers/storage/msft-storageobject |
| Get-StorageReliabilityCounter (cmdlet) | https://learn.microsoft.com/en-us/powershell/module/storage/get-storagereliabilitycounter?view=windowsserver2025-ps |
| STORAGE_DEVICE_NUMBER | https://learn.microsoft.com/en-us/windows/win32/api/winioctl/ns-winioctl-storage_device_number |
| IOCTL_STORAGE_GET_DEVICE_NUMBER | https://learn.microsoft.com/en-us/windows/win32/api/winioctl/ni-winioctl-ioctl_storage_get_device_number |
| CreateFileW (PhysicalDriveN naming) | https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-createfilew |
| Storage Spaces health/operational states | https://learn.microsoft.com/en-us/windows-server/storage/storage-spaces/storage-spaces-states |
| Microsoft Q&A: MSFT_Disk to MSFT_PhysicalDisk | https://learn.microsoft.com/en-us/answers/questions/5892943/msft-disk-to-msft-physicaldisk |
| Microsoft Q&A: Get-StorageReliabilityCounter equivalent | https://learn.microsoft.com/en-us/answers/questions/2286011/get-storagereliabilitycounter-equivalent |
| PowerShell issue #19093 (Temperature column) | https://github.com/PowerShell/PowerShell/issues/19093 |

---

## (a) MSFT_StorageReliabilityCounter — full property table

**Class URL (fetched):** https://learn.microsoft.com/en-us/windows-hardware/drivers/storage/msft-storagereliabilitycounter
(404 legacy alias: `.../previous-versions/windows/desktop/stormgmt/msft-storagereliabilitycounter`)
**Namespace:** `Root\Microsoft\Windows\Storage` — **MOF:** `Storagewmi.mof` — **Base class:** `MSFT_StorageObject`
**Page intro (quote):** "The MSFT_StorageReliabilityCounter class provides reliability statistics or counters reported by a storage device. **This information is dynamic and should be obtained from the storage device whenever needed.**"

The MOF syntax block on the page lists exactly 20 properties. **Several properties the task brief
asked about do NOT exist on this class** (details in section (f)): Manufacturer, Model, SerialNumber
are absent; they live on MSFT_PhysicalDisk / MSFT_Disk instead.

| Property | Type (doc) | Units / semantics (doc quote, abridged) | Nullable? | Source |
| --- | --- | --- | --- | --- |
| DeviceId | String | "An identifier that uniquely names the associated storage device. When associated with an MSFT_PhysicalDisk, it will be the same as its DeviceId member. When associated with an MSFT_Disk, it will be the same as its Number field." | not stated | counter page |
| Temperature | UInt8 | "The current temperature of the storage device in degrees Celsius." | not stated; sample output on cmdlet page shows other fields empty (Wear blank) — NULLs occur in practice | counter page |
| TemperatureMax | UInt8 | "The maximum temperature in degrees Celsius at which the storage device is capable of normal operation." | not stated | counter page |
| PowerOnHours | UInt16 | "The number of hours that the storage device has been powered on since it was manufactured." Note: **UInt16 caps at 65 535 h (~7.5 years)** — this is the documented type. | not stated (cmdlet sample shows `PowerOnHours : 0`) | counter page |
| StartStopCycleCount | UInt32 | "The number of start-stop cycles that were performed by the storage device." | not stated | counter page |
| StartStopCycleCountMax | UInt32 | "The maximum number of start-stop cycles that can be performed by the storage device in normal operation." | not stated | counter page |
| LoadUnloadCycleCount | UInt32 | "The number of load-unload cycles that were performed by the storage device." | not stated | counter page |
| LoadUnloadCycleCountMax | UInt32 | "The maximum number of load-unload cycles that can be performed by the storage device in normal operation." | not stated | counter page |
| Wear | UInt8 | "The storage device wear indicator, in percentage. At 100 percent, the estimated wear limit will have been reached." | not stated; cmdlet example shows `Wear :` (empty) — NULL occurs in practice | counter page |
| ReadErrorsTotal | UInt64 | "The total number of read errors that were encountered by the storage device." | not stated | counter page |
| ReadErrorsCorrected | UInt64 | "The number of read errors that were corrected by the storage device." | not stated | counter page |
| ReadErrorsUncorrected | UInt64 | "The number of read errors that were not corrected by the storage device." | not stated | counter page |
| WriteErrorsTotal | UInt64 | "The total number of write errors that were encountered by the storage device." | not stated | counter page |
| WriteErrorsCorrected | UInt64 | "The number of write errors that were corrected by the storage device." | not stated | counter page |
| WriteErrorsUncorrected | UInt64 | "The number of write errors that were not corrected by the storage device." | not stated | counter page |
| ReadLatencyMax | UInt64 | "Maximum latency experienced by a read request, **in milliseconds**. A value greater than 10 seconds may indicate a problem with the disk or the HBA." | not stated | counter page |
| WriteLatencyMax | UInt64 | "Maximum latency experienced by a write request, **in milliseconds**. A value greater than 10 seconds may indicate a problem with the disk or the HBA." | not stated | counter page |
| FlushLatencyMax | UInt64 | "Maximum latency experienced by a flush request, **in milliseconds**. A value greater than 10 seconds may indicate a problem with the disk or the HBA." | not stated | counter page |
| ManufactureDate | String | "The year and week when the storage device was manufactured." Documented type is **String, not CIM/Datetime** (see section 5). Cmdlet example renders it as `Year: 2011 Week: 33`. | not stated | counter page |

Inherited from **MSFT_StorageObject** (verified on
https://learn.microsoft.com/en-us/windows-hardware/drivers/storage/msft-storageobject):
`ObjectId` (String, Key, "used to opaquely and uniquely identify an instance of a class ...
globally unique"), `UniqueId` (String, "uniquely identify a logical instance ... must be the same
for an object viewed by two or more provider instances"), plus `PassThroughIds`,
`PassThroughServer`, `PassThroughNamespace`, `PassThroughClass` (all String, vendor passthrough).

### Methods on MSFT_StorageReliabilityCounter (VERIFIED)

Only one method is documented: **`Reset`** — "Resets reliability values."
(https://learn.microsoft.com/en-us/windows-hardware/drivers/storage/msft-storagereliabilitycounter-reset)
Syntax `UInt32 Reset();`, no parameters; return values: Success(0), Not Supported(1),
Unspecified Error(2), Timeout(3), Failed(4), Invalid Parameter(5). **The Reset method's
Requirements table says "Minimum supported client: Windows 8.1 / Windows Server 2012 R2"** — one
OS notch higher than the class itself (Windows 8 / 2012).

### How instances are obtained — direct query vs method (critical implementation fact)

* **There is NO `GetReliabilityCounter` method on MSFT_PhysicalDisk.** VERIFIED two ways:
  the MSFT_PhysicalDisk page's Methods table lists only Maintenance, Reset, SetAttributes,
  SetDescription, SetFriendlyName, SetUsage, SetWriteCache — and `grep -i reliability` over the
  raw GitHub source (MicrosoftDocs/windows-driver-docs-pr .../msft-physicaldisk.md) finds no
  match. Probe of `.../msft-physicaldisk-getreliabilitycounter` doc URL → 404. The task brief's
  assumption of "MSFT_PhysicalDisk.GetReliabilityCounter()" is **not a documented API**.
* The documented retrieval path is **association traversal**, via two association classes:
  * `MSFT_PhysicalDiskToStorageReliabilityCounter` — properties `PhysicalDisk` (MSFT_PhysicalDisk REF, Key) and `StorageReliabilityCounter` (MSFT_StorageReliabilityCounter REF, Key).
    (https://learn.microsoft.com/en-us/windows-hardware/drivers/storage/msft-physicaldisktostoragereliabilitycounter)
  * `MSFT_DiskToStorageReliabilityCounter` — properties `Disk` (MSFT_Disk REF, Key) and `StorageReliabilityCounter` (MSFT_StorageReliabilityCounter REF, Key).
    (https://learn.microsoft.com/en-us/windows-hardware/drivers/storage/msft-disktostoragereliabilitycounter)
* The **Get-StorageReliabilityCounter cmdlet** (fetched, windowsserver2025-ps view; also 2016/2019/2022 views exist) has exactly two parameter sets, both **mandatory, pipeline-bound CimInstance input**: `-PhysicalDisk <CimInstance>` (ByPhysicalDisk) and `-Disk <CimInstance>` (ByDisk). There is **no parameterless "get all counters" invocation** — you must start from a disk/physical-disk object. Inputs documented as `ROOT/Microsoft/Windows/Storage/MSFT_PhysicalDisk` and `.../MSFT_Disk`; Output documented as `MSFT_StorageReliabilityCounter`.
* **Whether `SELECT * FROM MSFT_StorageReliabilityCounter` returns instances directly: UNVERIFIED
  from Microsoft docs.** The class page documents the class but says nothing about direct
  enumerability; no fetched MS page states it. Community evidence (section (e)) shows the
  association route working from MSFT_PhysicalDisk. The smartmontools-adjacent windows_exporter
  docs (gitfox.ru mirror of prometheus-community/windows_exporter `collector.wmi.md`) state for
  their WMI collector that "WQL ASSOCIATORS OF and REFERENCES OF queries are not supported" —
  an implementation constraint of that tool, not of WMI itself.
* Cmdlet example (fetched) confirms the access pattern and the join key:
  `Get-PhysicalDisk -FriendlyName "PhysicalDisk8" | Get-StorageReliabilityCounter | Format-List`
  with output fields including `DeviceId : 8`, `Temperature : 28`, `TemperatureMax : 68`,
  `Wear :` (empty), `PowerOnHours : 0`, `ManufactureDate : Year: 2011 Week: 33`.

---

## (b) MSFT_PhysicalDisk — properties and enum mappings

**Class URL (fetched):** https://learn.microsoft.com/en-us/windows-hardware/drivers/storage/msft-physicaldisk
(404 legacy alias: `.../previous-versions/windows/desktop/stormgmt/msft-physicaldisk`)
**Namespace:** `Root\Microsoft\Windows\Storage` — **MOF:** `Storagewmi.mof` — **Base:** `MSFT_StorageFaultDomain` (which chains to MSFT_StorageObject: ObjectId/UniqueId inherited).

Properties needed for correlation/display (types and semantics from the fetched page):

| Property | Type | Documented semantics (abridged quotes) |
| --- | --- | --- |
| DeviceId | String | "An address or other identifier that uniquely names the physical disk." (In practice the numeric disk number as a string — see (c); the "number" reading is documented indirectly via the counter-class DeviceId text and Q&A, and by the cmdlet example DeviceId "8".) |
| FriendlyName | String | "A user-friendly display name for the physical disk." |
| SerialNumber | **NOT on this class.** MSFT_PhysicalDisk has NO SerialNumber, Manufacturer, or Model property in the fetched MOF/syntax or property list. SerialNumber/Manufacturer/Model are on **MSFT_Disk** (verified there). See (f). |
| FirmwareVersion | String | "A string representation of the firmware revision." (also PartNumber, SoftwareVersion exist) |
| BusType | UInt16 | "The storage bus type of the physical disk." Enum below. |
| MediaType | UInt16 | "The media type of the physical disk." Enum below. |
| SpindleSpeed | UInt32 | Units qualifier ("RPM"). "For solid state devices (SSDs) or other non-rotational media, this member should be set to 0. For rotating media that has an unknown speed, this member should be set to 0xFFFFFFFF (UINT32_MAX)." |
| Size | UInt64 | Units ("Bytes"). "Total physical storage size of the disk, in bytes." |
| CanPool | Boolean | "TRUE if this physical disk can be added to a concrete pool." |
| Usage | UInt16 | "The intended usage of this physical disk within a concrete pool." Enum below. |
| HealthStatus | UInt16 | "A high-level indication of device health." Enum below. |
| OperationalStatus | UInt16 array | "An array of operational status values further explaining a given health status." The MSFT_PhysicalDisk page itself documents **no value table** for it (the MSFT_Disk page's OperationalStatus table and the Storage-Spaces drive-state page are the documented value sources — see below). |

### Verified enum value mappings (exact, from fetched pages)

**BusType (MSFT_PhysicalDisk page, VERIFIED):** 0 Unknown, 1 SCSI, 2 ATAPI, 3 ATA, 4 IEEE 1394,
5 SSA, 6 Fibre Channel, **7 USB**, 8 RAID, 9 iSCSI, 10 SAS, 11 SATA, 12 SD (Secure Digital),
13 MMC, 14 MAX (reserved), 15 File Backed Virtual, 16 Storage Spaces, **17 NVMe**, 18.. Microsoft
Reserved. → **The task brief's "7=NVMe" is WRONG: 7 = USB; NVMe = 17.**
(MSFT_Disk's BusType table is identical except 14 is labeled "Virtual" instead of "MAX".)

**MediaType (MSFT_PhysicalDisk page, VERIFIED):** 0 Unspecified, 3 HDD, 4 SSD, 5 SCM.
→ Task brief's "3=HDD, 4=SSD, 5=SCM" is **correct**.

**HealthStatus (MSFT_PhysicalDisk page, VERIFIED):** 0 Healthy, 1 Warning, 2 Unhealthy,
**5 Unknown**. → Task brief's "4 = Unknown" is **WRONG: Unknown = 5**. (MSFT_Disk's own
HealthStatus table documents only 0/1/2.)

**Usage / SupportedUsages (MSFT_PhysicalDisk page, VERIFIED):** 0 Unknown, 1 Auto-Select,
2 Manual-Select, 3 Hot Spare, 4 Retired, 5 Journal.

**OperationalStatus value names for drives (documented on the Storage Spaces states page,
fetched):** OK, In Service (Healthy); Lost Communication, Removing from Pool, Starting/Stopping
Maintenance Mode, In Maintenance Mode, Predictive Failure, IO Error, Transient Error, Abnormal
Latency (Warning); Not Usable, Split, Stale Metadata, Unrecognized Metadata, Failed Media,
Device Hardware Failure, Updating Firmware, Starting (Unhealthy). The MSFT_Disk page documents
the numeric OperationalStatus enum: 0 Unknown, 1 Other, 2 OK, 3 Degraded, 4 Stressed,
5 Predictive Failure, 6 Error, 7 Non-Recoverable Error, 8 Starting, 9 Stopping, 10 Stopped,
11 In Service, 12 No Contact, 13 Lost Communication, 14 Aborted, 15 Dormant,
16 Supporting Entity in Error, 17 Completed, 0xD010 Online, 0xD011 Not Ready, 0xD012 No Media,
0xD013 Offline, 0xD014 Failed. **The numeric list for MSFT_PhysicalDisk.OperationalStatus
specifically is not published on its page — mapping above is from the sibling MSFT_Disk page;
treat the physical-disk-specific numeric mapping as UNVERIFIED-adjacent (documented values are
the names on the storage-spaces-states page).**

### MSFT_Disk (one short table)

**URL (fetched):** https://learn.microsoft.com/en-us/windows-hardware/drivers/storage/msft-disk
(404 legacy alias: `.../previous-versions/windows/desktop/stormgmt/msft-disk`)
Namespace `Root\Microsoft\Windows\Storage`, MOF `Storagewmi.mof`, base MSFT_StorageObject.
Has SerialNumber (String, "A string representation of the disk's serial number"), Manufacturer
(String), Model (String), FirmwareVersion, FriendlyName, **Number (UInt32, "The operating
system's number for the disk. Disk 0 is typically the boot device. Disk numbers may not
necessarily remain the same across restarts.")**, **Path (String, "A path that can be used to
open an operating system handle to the disk device.")**, Guid (String, GPT disk GUID, NULL for
other styles), PartitionStyle (0 Unknown, 1 MBR, 2 GPT), IsBoot / IsSystem / IsOffline /
IsReadOnly / IsClustered (Boolean), LargestFreeExtent (UInt64, bytes), Signature (UInt32, MBR
only, NULL otherwise), UniqueId (String, "contains the VPD Page 0x83 information"), Location
(PnP location path, e.g. `PCIROOT(0)#PCI(0100)#ATA(C01T03L00)`; **NULL for Hyper-V/VHD**),
OperationalStatus & HealthStatus enums (quoted above). Windows 10+ remark: "MSFT_Disk derives
from MSFT_StorageObject. It now inherits the property ObjectId."

---

## (c) Correlation: \\.\PhysicalDriveN ↔ MSFT_PhysicalDisk.DeviceId

```
 Win32 handle world                       WMI Storage namespace (Root\Microsoft\Windows\Storage)
 ─────────────────                        ─────────────────────────────────────────────────────
 "\\\\.\\PhysicalDriveN"                  MSFT_PhysicalDisk.DeviceId  (String, e.g. "0")
   CreateFileW doc:                       MSFT_Disk.Number            (UInt32, e.g. 0)
   "Hard disk numbers start at zero"        │  "The operating system's number for the disk"
   (verified quote, CreateFileW page)       │
        │                                  │  MSFT_StorageReliabilityCounter.DeviceId (String):
        │  IOCTL_STORAGE_GET_DEVICE_NUMBER │  "When associated with an MSFT_PhysicalDisk, it will
        ▼  on the PhysicalDriveN handle →  │   be the same as its DeviceId member. When associated
  STORAGE_DEVICE_NUMBER.DeviceNumber ──────┼─▶ with an MSFT_Disk, it will be the same as its Number
   (DWORD; "The number of this device";     │   field."  ← the documented join rule
    "guaranteed to remain unchanged until   │
    the device is removed or the system     ▼
    is restarted")                    string(number) == DeviceId == counter.DeviceId
                                            Unambiguous joins: UniqueId (VPD 0x83), ObjectId,
                                            SerialNumber (MSFT_Disk only)
```

Facts behind the diagram:

* `\\.\PhysicalDriveX` naming, zero-based, admin-gated: CreateFileW page (fetched) — "When
  opening a physical drive *x*: the lpFileName string should be of the following form:
  `\.\PhysicalDriveX`. Hard disk numbers start at zero." and "The caller must have
  administrative privileges" for direct disk/volume access; examples `\.\PhysicalDrive0`,
  `\.\PhysicalDrive2`.
* `IOCTL_STORAGE_GET_DEVICE_NUMBER` (fetched): "Retrieves the device type, device number, and,
  for a partitionable device, the partition number"; STORAGE_DEVICE_NUMBER =
  `{ DEVICE_TYPE DeviceType; DWORD DeviceNumber; DWORD PartitionNumber; }`, PartitionNumber is
  −1 for non-partitionable devices. Remark: "The values ... are guaranteed to remain unchanged
  until the device is removed or the system is restarted. It is not guaranteed to be persistent
  across device restarts or system restarts." Min OS: Windows XP / Server 2003.
  **Note: the structure page does NOT itself spell out the DeviceNumber↔PhysicalDriveN equality;
  the equality is the CreateFileW naming convention + MSFT_Disk.Number + counter DeviceId text
  combined. No single MS page states "\.\PhysicalDriveN where N == DeviceNumber" verbatim —
  UNVERIFIED as a single quote, but each half is documented.**
* MSFT_Disk.Number caveat (fetched, quoted above): "Disk numbers may not necessarily remain the
  same across restarts." Same instability as STORAGE_DEVICE_NUMBER's remark.
* Documented unambiguous keys: MSFT_StorageObject.UniqueId ("must be the same for an object
  viewed by two or more provider instances") and ObjectId (Key, globally unique, but "the same
  object may appear with two different ObjectId values ... For determining if two object
  instances are the same object, refer to the UniqueId property"); MSFT_Disk.UniqueId = VPD
  Page 0x83; MSFT_Disk.SerialNumber exists (MSFT_PhysicalDisk.SerialNumber does NOT).
* Microsoft Q&A (fetched, section (e)) confirms `MSFT_Disk.Number` ↔ `MSFT_PhysicalDisk.DeviceId`
  matching in practice, with a moderator caveat that under Storage Spaces "a single virtual
  MSFT_Disk could be backed by multiple physical drives. When that happens, the Number property
  may not align with the physical DeviceId" — fallback matching on SerialNumber/UniqueId advised.

---

## (d) Privileges + OS availability (VERIFIED facts)

* **Minimum OS for every storage class page fetched:** "Minimum supported client: Windows 8
  [desktop apps only]; Minimum supported server: Windows Server 2012 [desktop apps only]" —
  applies to MSFT_StorageReliabilityCounter, MSFT_PhysicalDisk, MSFT_Disk, MSFT_StorageObject,
  and both association classes. **Therefore the whole `Root\Microsoft\Windows\Storage` surface
  is Windows 8 / Server 2012+ and is NOT available on Windows 7 / Server 2008 R2** (inferred
  from the requirements tables: no fetched page states "not on Windows 7" verbatim, but the
  minimum-support rows are explicit). Exception: the **Reset method** requires Windows 8.1 /
  Server 2012 R2. The PowerShell cmdlet page lists other-supported-versions views only down to
  windowsserver2016-ps (older Windows had it in the Storage module since Win8/2012 — the 2016
  view exists, earlier views not verified on the fetched page).
* **Privileges:** neither the class pages nor the Get-StorageReliabilityCounter cmdlet page
  documents an admin requirement — the cmdlet Notes only say: "When used in Failover Cluster,
  cmdlets from the Storage module operate on cluster level (all servers in the cluster)."
  What IS documented as admin-gated on fetched MS pages: opening `\\.\PhysicalDriveN` handles
  (CreateFileW: "The caller must have administrative privileges"). Community evidence that the
  association/counter retrieval itself needs elevation is in section (e). Generic WMI namespace
  security model: https://learn.microsoft.com/en-us/windows/win32/wmisdk/access-to-wmi-namespaces
  (listed in search results; page itself not fetched — treat as reference pointer only).

---

## 5. ManufactureDate / CIM datetime handling (one paragraph)

Despite the task brief's expectation, **ManufactureDate is documented as `String`, not a CIM/DATETIME
qualified property** — the counter class page says "Data type: String ... The year and week when
the storage device was manufactured", and the Get-StorageReliabilityCounter example output renders
it as the free-form text `ManufactureDate : Year: 2011 Week: 33`. Parsing implication: do NOT run
it through a DMTF datetime parser (`YYYYMMDDHHMMSS.mmmmmm+UTC` SWbemDateTime logic); expect a
human-readable "Year: YYYY Week: WW" string and parse those two numbers defensively, treating any
other shape (or NULL) as unknown. No fetched Microsoft page documents a strict format contract
for this string, so the exact format should be treated as **UNVERIFIED beyond the one example**.

---

## (e) Community observations (clearly labeled — NOT Microsoft-documented facts)

1. **Elevation needed for counter retrieval in practice.** Microsoft Q&A "MSFT_Disk to
   MSFT_PhysicalDisk" (https://learn.microsoft.com/en-us/answers/questions/5892943/msft-disk-to-msft-physicaldisk,
   fetched): answerer RLWA32's VB sample marks the `GetRelated("MSFT_StorageReliabilityCounter")`
   calls with "' Uncomment below if running as Administrator" — i.e., the associator retrieval
   was observed to require elevation, while plain MSFT_Disk/MSFT_PhysicalDisk enumeration did
   not. A serverfault thread ("permissions for MSFT classes",
   https://serverfault.com/questions/979542/permissions-for-msft-classes) is also about
   Root/Microsoft/Windows/Storage access being denied for non-admin; **the page itself returned
   HTTP 403 to our fetch — content UNVERIFIED, only the search snippet was seen**.
2. **NVMe may return an empty counter set; USB returns nothing filled.** Microsoft Q&A
   "Get-StorageReliabilityCounter equivalent"
   (https://learn.microsoft.com/en-us/answers/questions/2286011/get-storagereliabilitycounter-equivalent,
   fetched): StewartBW — "Will not run into the For Next even once, so maybe my nvme SSD drives
   are not supported"; Castorix31 — "I have 2 disks : old SATA SCSI disk and removable USB
   stick. It goes in the loop for both, but only the data are filled for SATA disk." Also:
   "I get nothing with MSFT_DiskToStorageReliabilityCounter ... But with MSFT_PhysicalDisk and
   MSFT_StorageReliabilityCounter, I get values."
3. **Empty Temperature column in PowerShell is a formatting bug, not missing data.** PowerShell
   issue #19093 (https://github.com/PowerShell/PowerShell/issues/19093, fetched): the
   MSFT_StorageReliabilityCounter format definition's Temperature column script block
   (`$_str += $_.Temperature` then append " C") throws "Cannot convert value "C" to type
   "System.Byte."" and formatting errors are suppressed, so the column renders empty unless you
   `Select-Object Temperature`. Resolution-External (Windows storage module owners).
4. **PowerOnHours sometimes from the wrong source / zero.** The cmdlet example itself (Microsoft
   doc) shows `PowerOnHours : 0` for a drive with 80 start-stop cycles, and the UInt16 type caps
   at 65 535 h — consistent with the community claim that PowerOnHours is unreliable (may come
   from a different SMART attribute or stay 0). **No fetched page explicitly says "wrong
   source"; that stronger claim remains UNVERIFIED.**
5. **Wear only meaningful on SSDs.** Documentation says Wear is "the storage device wear
   indicator, in percentage" with no media qualifier; the cmdlet example shows a blank Wear on
   an HDD. Community shorthand "Wear is SSD-only" is consistent with, but not stated by, the
   docs — treat the strong claim as UNVERIFIED.
6. **smartmontools context for cross-checking:** smartmontools reads NVMe health on Windows via
   an "enhanced version of IOCTL_STORAGE_QUERY_PROPERTY ... supported since smartmontools 6.6"
   (https://www.smartmontools.org/wiki/NVMe_Support, from search results — page not fetched in
   full); recurring failure modes are VMD/RST-mapped NVMe ("Read NVMe Identify Controller
   failed: IOCTL_STORAGE_QUERY_PROPERTY(NVMe)", smartmontools tickets 947/1958, search results
   only). Useful background for why a WMI-based app sees inconsistent per-bus coverage; details
   UNVERIFIED beyond snippets.
7. **windows_exporter WMI collector** (gitfox.ru mirror of prometheus-community docs, search
   snippet) explicitly does not support `ASSOCIATORS OF`/`REFERENCES OF` WQL — relevant precedent
   that tooling sometimes must enumerate the association class directly
   (`SELECT * FROM MSFT_PhysicalDiskToStorageReliabilityCounter`) instead. UNVERIFIED beyond snippet.

---

## (f) Gaps / UNVERIFIED items (do not code against these without a Windows box)

1. **Direct WQL enumerability of MSFT_StorageReliabilityCounter** (`SELECT * FROM
   MSFT_StorageReliabilityCounter` with no association) — no Microsoft page fetched documents
   it either way; community threads use the association route. Must be tested on a real machine.
2. **Manufacturer / Model / SerialNumber on the counter class — DO NOT IMPLEMENT.** They do not
   exist on MSFT_StorageReliabilityCounter (fetched MOF list is authoritative). Serial/
   Manufacturer/Model exist on **MSFT_Disk**; MSFT_PhysicalDisk has none of the three (only
   PartNumber, FirmwareVersion, SoftwareVersion, FriendlyName). If the UI needs serial numbers
   per physical disk, correlate via MSFT_Disk (Number↔DeviceId) or UniqueId.
3. **Nullability** of individual counter properties — the class page marks everything
   Read-only but never says "may be NULL"; only the cmdlet sample output (blank Wear) and
   community reports demonstrate NULLs. Treat every property as potentially absent/NULL in code.
4. **Numeric OperationalStatus mapping for MSFT_PhysicalDisk** — its page documents no value
   table; the numeric enum is documented on the MSFT_Disk page and names-only on the Storage
   Spaces states page. Cross-check on a live system before hardcoding numbers for physical disks.
5. **HealthStatus "Unknown" = 5** (not 4) is verified on the MSFT_PhysicalDisk page; MSFT_Disk's
   table lists only 0/1/2. Any UI enum must use 5 for Unknown on physical disks.
6. **Windows 7 absence** is an inference from "Minimum supported client: Windows 8" rows; no
   fetched page says "not available on Windows 7" verbatim. The OS matrix decision (Win8/2012
   floor) is nevertheless solidly grounded in the requirements tables.
7. **Admin requirement for reading counters via WMI** — not documented by Microsoft; only
   community evidence (Q&A comment, 403-blocked serverfault thread). Test from a
   non-elevated process during implementation.
8. **smartmontools wiki/ticket details** — cited from search-result snippets only (pages not
   fetched); re-verify before quoting them further.
9. **Legacy `previous-versions/windows/desktop/stormgmt` URLs are dead (404)** — any older doc
   or code comment linking there should be updated to the `windows-hardware/drivers/storage` path.

---

### One-line implementation guidance distilled from the above (no code, per task rules)

Enumerate `MSFT_PhysicalDisk` (and/or `MSFT_Disk`) in `Root\Microsoft\Windows\Storage`, walk the
`MSFT_PhysicalDiskToStorageReliabilityCounter` / `MSFT_DiskToStorageReliabilityCounter`
associations per disk (expect empty results on unsupported buses), join everything on
DeviceId/Number (string form of the `\\.\PhysicalDriveN` number), run elevated, treat every
counter property as nullable, parse ManufactureDate as free text, and gate the whole feature on
Windows 8 / Server 2012 minimum (Reset method needs 8.1/2012 R2).
