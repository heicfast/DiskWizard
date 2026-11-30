# DiskWizard Phase-0 — Platform Reference Sheet (verified)

Agent F, Phase-0 study. Every fact below was retrieved with the WebFetch tool from the cited URL on **2026-11-30**. Facts the reachable public documentation does *not* state are explicitly marked **UNVERIFIED** — no fact in this sheet is guessed. Quotes are verbatim from the fetched pages.

Scope: raw device access, geometry IOCTLs, NTFS on-disk structures, Tauri 2 IPC, Rust/Windows 7 support for DiskWizard (Rust NTFS recovery engine behind a Tauri 2 UI).

---

## 1. Raw device access on Windows

### 1.1 CreateFileW on `\\.\PhysicalDriveN` and `\\.\Volume{GUID}` — verified 2026-11-30

Source: <https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-createfilew> (section "Physical Disks and Volumes")

- "You can use the **CreateFile** function to open a physical disk drive or a volume, which returns a direct access storage device (DASD) handle that can be used with the **DeviceIoControl** function. This enables you to access the disk or volume directly, for example such disk metadata as the partition table."
- "Direct access to the disk or to a volume is restricted." (Windows Server 2003/XP were "not restricted in this manner".)
- Required for the call to succeed (verbatim list):
  - "The caller must have administrative privileges."
  - "The *dwCreationDisposition* parameter must have the **OPEN_EXISTING** flag." (Also, under *dwCreationDisposition*: "For devices other than files, this parameter is usually set to **OPEN_EXISTING**.")
  - "When opening a volume or floppy disk, the *dwShareMode* parameter must have the **FILE_SHARE_WRITE** flag."
- **Share flags — why they are needed.** The CreateFileW page's *dwShareMode* table states the sharing rule: "You cannot request a sharing mode that conflicts with the access mode that is specified in an existing request that already has an open handle. **CreateFile** would fail and the **GetLastError** function would return **ERROR_SHARING_VIOLATION**." `FILE_SHARE_READ` "Enables subsequent open operations on a file or device to request read access"; `FILE_SHARE_WRITE` "Enables subsequent open operations on a file or device to request write access". Note: the page requires `FILE_SHARE_WRITE` for volume/floppy opens (because the file system already holds the volume open for write, an open without sharing write conflicts); it does **not** state the common `FILE_SHARE_READ | FILE_SHARE_WRITE` recipe verbatim — that combination follows from the sharing-conflict rule above, not from an explicit sentence on the page.
- **Physical drive name form.** "When opening a physical drive *x:*, the *lpFileName* string should be the following form: `\\.\PhysicalDriveX`. Hard disk numbers start at zero." Example table: `\\.\PhysicalDrive0` opens the first physical drive, `\\.\PhysicalDrive2` the third.
- To map a volume to its physical drives: open the volume handle and use `IOCTL_VOLUME_GET_VOLUME_DISK_EXTENTS` (same page).
- **Volume by drive letter.** "When opening a volume or removable media drive … the *lpFileName* string should be the following form: `\\.\X:`. Do not use a trailing backslash (\\), which indicates the root directory of a drive." Table: `\\.\A:` opens floppy drive A; **`\\.\C:` opens the C: volume; `\\.\C:\` opens the file system of the C: volume.**
- **Noncached / alignment behavior of volume handles.** "A volume contains one or more mounted file systems. Volume handles can be opened as noncached at the discretion of the particular file system, even when the noncached option is not specified in **CreateFile**. You should assume that all Microsoft file systems open volume handles as noncached. The restrictions on noncached I/O for files also apply to volumes. A file system may or may not require buffer alignment even though the data is noncached. However, if the noncached option is specified when opening a volume, buffer alignment is enforced regardless of the file system on the volume. It is recommended on all file systems that you open volume handles as noncached, and follow the noncached I/O restrictions."
- To read/write the last sectors of a volume you must pass `FSCTL_ALLOW_EXTENDED_DASD_IO` (same page).
- `FILE_FLAG_NO_BUFFERING` = `0x02000000` (flags table): "The file or device is being opened with no system caching for data reads and writes. … There are strict requirements for successfully working with files opened with **CreateFile** using the **FILE_FLAG_NO_BUFFERING** flag, for details see [File Buffering]." `FILE_FLAG_OVERLAPPED` = `0x40000000`. `FILE_FLAG_WRITE_THROUGH` = `0x80000000`; docs note NO_BUFFERING and WRITE_THROUGH are independent and may be combined.

Related error code (verified 2026-11-30): **ERROR_DIRECT_ACCESS_HANDLE = 130** "Attempt to use a file handle to an open disk partition for an operation other than raw disk I/O." Source: <https://learn.microsoft.com/en-us/windows/win32/debug/system-error-codes--0-499->

### 1.2 Volume GUID naming — verified 2026-11-30

Source: <https://learn.microsoft.com/en-us/windows/win32/fileio/naming-a-volume>

- Volume GUID paths identify volumes: `"\\?\Volume{GUID}\"` where GUID identifies the volume; also called a *unique volume name*.
- "The `\\?\` prefix disables path parsing and is not considered to be part of the path."
- Three volume mount-point types: drive letter (`C:\`), volume GUID path (`\\?\Volume{26a21bda-a627-11d7-9931-806e6f6e6963}\`), mounted folder (`C:\MountD\`).
- "All volume and mounted folder functions that take a volume GUID path as an input parameter require the trailing backslash … but this is not the case with the **CreateFile** function. **You can open a volume by calling CreateFile and omit the trailing backslash from the volume name you specify. CreateFile processes a volume GUID path with an appended backslash as the root directory of the volume.**"
- Obtain a volume's GUID path with `GetVolumeNameForVolumeMountPoint`.

### 1.3 FILE_FLAG_NO_BUFFERING alignment rules — verified 2026-11-30

Source: <https://learn.microsoft.com/en-us/windows/win32/fileio/file-buffering> (the current "File Buffering" article; sections "Overview" and "Alignment and File Access Requirements")

- **Transfer size and offset:** "File access sizes, including the optional file offset in the **OVERLAPPED** structure, if specified, must be for a number of bytes that is an integer multiple of the volume sector size. For example, if the sector size is 512 bytes, an application can request reads and writes of 512, 1,024, 1,536, or 2,048 bytes, but not of 335, 981, or 7,171 bytes."
- **Buffer address:** "File access buffer addresses for read and write operations should be physical sector-aligned, which means aligned on addresses in memory that are integer multiples of the volume's physical sector size. Depending on the disk, this requirement may not be enforced."
- "Because buffer addresses for read and write operations must be sector-aligned, the application must have direct control of how these buffers are allocated. One way to sector-align buffers is to use the **VirtualAlloc** function … Another way to obtain manually-aligned memory buffers is to use the `_aligned_malloc` function from the C Run-Time library." (Page size 4,096 bytes on x64/x86; sector size "typically 512 to 4,096 bytes for direct-access storage devices".)
- ReadFile cross-reference (verified 2026-11-30, <https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-readfile>): "There are strict requirements for successfully working with files opened with CreateFile using the FILE_FLAG_NO_BUFFERING flag. For details see File Buffering."
- **Misaligned/unaligned reads taking a slow path: UNVERIFIED.** Neither this page nor CreateFileW states that a misaligned unbuffered read falls back to a slow path. What the docs state: transfer sizes/offsets "must" be multiples of the sector size (non-compliant requests are not valid — see also ERROR_OFFSET_ALIGNMENT_VIOLATION = 327, "The command specified a data offset that does not align to the device's granularity/alignment", <https://learn.microsoft.com/en-us/windows/win32/debug/system-error-codes--0-499->), and for volume handles opened noncached, "buffer alignment is enforced regardless of the file system on the volume" (CreateFileW). The only performance statement found: unbuffered I/O "will need to be aligned to [the physical sector] in order to have optimal performance and reliability characteristics" (same File Buffering page, § logical vs physical sector).

### 1.4 Device error semantics (bad sectors) — partially verified 2026-11-30

- **Error constants** (source: <https://learn.microsoft.com/en-us/windows/win32/debug/system-error-codes--0-499->):
  - **ERROR_CRC = 23 (0x17)** — "Data error (cyclic redundancy check)."
  - **ERROR_SECTOR_NOT_FOUND = 27 (0x1B)** — "The drive cannot find the sector requested."
  - **ERROR_READ_FAULT = 30 (0x1E)** — "The system cannot read from the specified device." (Note: the documented constant is `ERROR_READ_FAULT`; there is no `ERROR_READ_ERROR` constant on this page.)
  - **ERROR_OFFSET_ALIGNMENT_VIOLATION = 327 (0x147)** — "The command specified a data offset that does not align to the device's granularity/alignment."
- **ReadFile** (<https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-readfile>): "The **ReadFile** function returns when one of the following conditions occur: The number of bytes requested is read … **An error occurs.**" The page documents no bad-sector-specific behavior and no zero-fill behavior for raw/device reads.
- **File-system-level behavior** (verified 2026-11-30, archived TechNet "How NTFS Works", <https://learn.microsoft.com/en-us/previous-versions/windows/it-pro/windows-server-2003/cc781134(v=ws.10)>): "When NTFS detects a bad sector, NTFS dynamically remaps the cluster containing the bad sector … If the error occurred during a read, NTFS returns a read error to the calling program, and the data is lost. If the error occurs during a write, NTFS writes the data to the new cluster, and no data is lost." Also "NTFS puts the address of the cluster containing the bad sector in the bad cluster file, **$BadClus**, in the MFT so that the bad sector is not reused."
- **UNVERIFIED: "no silent zero-fill on raw device reads."** No reachable Microsoft page states what data a `ReadFile` on a `\\.\PhysicalDriveN` / `\\.\C:` DASD handle returns (or how much) when a sector is unreadable. Must be validated empirically against a scratch disk with induced bad sectors, and against reference implementations (Linux `ntfs3` / `ntfsls`-family tools, `ddrescue` semantics are not comparable). Design implication for DiskWizard: treat any returned byte count on a failed/crc read as undefined until tested.

---

## 2. Geometry IOCTLs

### 2.1 IOCTL_DISK_GET_DRIVE_GEOMETRY_EX → DISK_GEOMETRY_EX — verified 2026-11-30

- IOCTL page (<https://learn.microsoft.com/en-us/windows/win32/api/winioctl/ni-winioctl-ioctl_disk_get_drive_geometry_ex>): "Retrieves extended information about the physical disk's geometry: type, number of cylinders, tracks per cylinder, sectors per track, bytes per sector, and size." Called via `DeviceIoControl` with `NULL` input buffer, output buffer `DISK_GEOMETRY_EX`. Minimum: Windows XP / Server 2003.
- Structure page (<https://learn.microsoft.com/en-us/windows/win32/api/winioctl/ns-winioctl-disk_geometry_ex>), exact field list:
  ```cpp
  typedef struct _DISK_GEOMETRY_EX {
    DISK_GEOMETRY Geometry;
    LARGE_INTEGER DiskSize;
    BYTE          Data[1];
  } DISK_GEOMETRY_EX, *PDISK_GEOMETRY_EX;
  ```
  - `Geometry` — a DISK_GEOMETRY structure.
  - `DiskSize` — "The disk size, in bytes." (LARGE_INTEGER)
  - `Data[1]` — "Any additional data."
  - "DISK_GEOMETRY_EX is a variable-length structure composed of a DISK_GEOMETRY structure followed by a DISK_PARTITION_INFO structure and a DISK_DETECTION_INFO structure." Use `DiskGeometryGetDetect` / `DiskGeometryGetPartition` macros to access them.
- Embedded DISK_GEOMETRY (<https://learn.microsoft.com/en-us/windows/win32/api/winioctl/ns-winioctl-disk_geometry>), exact field list:
  ```cpp
  typedef struct _DISK_GEOMETRY {
    LARGE_INTEGER Cylinders;
    MEDIA_TYPE    MediaType;
    DWORD         TracksPerCylinder;
    DWORD         SectorsPerTrack;
    DWORD         BytesPerSector;
  } DISK_GEOMETRY, *PDISK_GEOMETRY;
  ```
  Members: `Cylinders` ("The number of cylinders"), `MediaType` ("The type of media"), `TracksPerCylinder`, `SectorsPerTrack`, `BytesPerSector` ("The number of bytes per sector").

### 2.2 IOCTL_STORAGE_QUERY_PROPERTY → STORAGE_ACCESS_ALIGNMENT_DESCRIPTOR — verified 2026-11-30

- IOCTL page (<https://learn.microsoft.com/en-us/windows/win32/api/winioctl/ni-winioctl-ioctl_storage_query_property>): "Windows applications can use this control code to return the properties of a storage device or adapter." Input buffer is a `STORAGE_PROPERTY_QUERY`; "The optional output buffer returned through the *lpOutBuffer* parameter can be one of several structures depending on the value of the **PropertyId** member of the STORAGE_PROPERTY_QUERY structure." If `QueryType` is `PropertyExistsQuery`, no structure is returned.
- STORAGE_PROPERTY_QUERY (<https://learn.microsoft.com/en-us/windows/win32/api/winioctl/ns-winioctl-storage_property_query>):
  ```cpp
  typedef struct _STORAGE_PROPERTY_QUERY {
    STORAGE_PROPERTY_ID PropertyId;
    STORAGE_QUERY_TYPE  QueryType;
    BYTE                AdditionalParameters[1];
  } STORAGE_PROPERTY_QUERY, *PSTORAGE_PROPERTY_QUERY;
  ```
  `QueryType`: `PropertyStandardQuery` = 0, `PropertyExistsQuery` = 1.
- STORAGE_PROPERTY_ID enum (<https://learn.microsoft.com/en-us/windows/win32/api/winioctl/ne-winioctl-storage_property_id>): **`StorageAccessAlignmentProperty`** — "Indicates that the caller is querying for the access alignment descriptor, STORAGE_ACCESS_ALIGNMENT_DESCRIPTOR." (Not supported before Windows Vista / Server 2008. The enum lists `StorageDeviceProperty = 0` first; the numeric value of StorageAccessAlignmentProperty is not printed on the page.)
- STORAGE_ACCESS_ALIGNMENT_DESCRIPTOR (<https://learn.microsoft.com/en-us/windows/win32/api/winioctl/ns-winioctl-storage_access_alignment_descriptor>), exact field list:
  ```cpp
  typedef struct _STORAGE_ACCESS_ALIGNMENT_DESCRIPTOR {
    DWORD Version;
    DWORD Size;
    DWORD BytesPerCacheLine;
    DWORD BytesOffsetForCacheAlignment;
    DWORD BytesPerLogicalSector;
    DWORD BytesPerPhysicalSector;
    DWORD BytesOffsetForSectorAlignment;
  } STORAGE_ACCESS_ALIGNMENT_DESCRIPTOR, *PSTORAGE_ACCESS_ALIGNMENT_DESCRIPTOR;
  ```
  - `BytesPerLogicalSector` — "The number of bytes in a logical sector of the device."
  - `BytesPerPhysicalSector` — "The number of bytes in a physical sector of the device."
  - `BytesOffsetForSectorAlignment` — "The logical sector offset within the first physical sector where the first logical sector is placed, in bytes." (Page shows an LBA/physical-sector diagram; example `BytesOffsetForSectorAlignment = 3 * BytesPerLogicalSector`.)

### 2.3 Why physical sector size matters (4Kn / 512e) — verified 2026-11-30

Source: <https://learn.microsoft.com/en-us/windows/win32/fileio/file-buffering>

- "Application developers should take note of new types of storage devices being introduced into the market with a physical media sector size of 4,096 bytes. The industry name for these devices is 'Advanced Format'. As there may be compatibility issues with directly introducing 4,096 bytes as the unit of addressing for the media, a temporary compatibility solution is to introduce devices that emulate a regular 512-byte sector storage device but make available information about the true sector size through standard ATA and SCSI commands."
- "As a result of this emulation, there are in essence two sector sizes that developers will need to understand: **Logical Sector**: The unit that is used for logical block addressing for the media. We can also think of it as the smallest unit of write that the storage can accept. This is the 'emulation'. **Physical Sector**: The unit for which read and write operations to the device are completed in a single operation. This is the unit of atomic write, and what unbuffered I/O will need to be aligned to in order to have optimal performance and reliability characteristics."
- "Most current Windows APIs, such as IOCTL_DISK_GET_DRIVE_GEOMETRY and GetDiskFreeSpace, will return the logical sector size, but the physical sector size can be retrieved through the IOCTL_STORAGE_QUERY_PROPERTY control code, with the relevant information contained in the BytesPerPhysicalSector member in the STORAGE_ACCESS_ALIGNMENT_DESCRIPTOR structure. … **Microsoft strongly recommends that developers align unbuffered I/O to the physical sector size as reported by the IOCTL_STORAGE_QUERY_PROPERTY control code to help ensure their applications are prepared for this sector size transition.**"

### 2.4 Guidance on misaligned unbuffered reads — UNVERIFIED

No reachable Microsoft page documents that misaligned unbuffered reads take a slow path (e.g. an internal buffered copy). Documented behavior is only: sizes/offsets **must** be sector multiples (§1.3); buffer address "should be physical sector-aligned … Depending on the disk, this requirement may not be enforced" (§1.3); noncached volume handles enforce buffer alignment (§1.1). Treat "slow path" claims as folklore to be benchmarked, not relied on.

---

## 3. NTFS on-disk structures

### 3.1 Which authoritative sources are reachable on learn.microsoft.com — checked 2026-11-30

- Task-suggested **NTFS technical reference**: <https://learn.microsoft.com/en-us/windows/win32/fileio/ntfs-technical-reference> → **HTTP 404** (fetch failed). Search-engine retries found no live "NTFS technical reference" page on learn.microsoft.com.
- Task-suggested **[MS-NTFS] Open Specifications** section: <https://learn.microsoft.com/en-us/openspecs/windows_protocols/ms-ntfs/> → **HTTP 404**. The Windows Protocols PDF host also 404s: <https://winprotocoldoc.z19.web.core.windows.net/MS-NTFS/%5bMS-NTFS%5d.pdf>. The [MS-WINPROTLP] Technical Documents index (<https://learn.microsoft.com/en-us/openspecs/windows_protocols/ms-winprotlp/e36c976a-6263-42a8-b119-7a3cc41ddd2a>) lists the protocol set (e.g. [MS-FSCC], [MS-FSA]) but the page was truncated by the fetch in the MS-M section, so an MS-N* entry could neither be confirmed nor ruled out from that page; every direct attempt to reach [MS-NTFS] failed. **Conclusion: [MS-NTFS] is UNVERIFIED (fetch failed); treat the binary-structure level as not documented in reachable public Microsoft pages.**
- What **is** reachable and was verified:
  1. Archived TechNet technical reference "How NTFS Works: Local File Systems" (Windows Server 2003): <https://learn.microsoft.com/en-us/previous-versions/windows/it-pro/windows-server-2003/cc781134(v=ws.10)> — this is the document the [MS-FSCC] spec cites as **[MSFT-NTFSWorks]** via fwlink <https://go.microsoft.com/fwlink/?LinkId=168880> (verified 2026-11-30: 302 → technet.microsoft.com/en-us/library/cc781134(WS.10).aspx → 301 → the learn.microsoft.com archived page above). It contains the full NTFS boot-sector/BPB field table and metadata-file table quoted below.
  2. [MS-FSCC] "NTFS Attribute Types": <https://learn.microsoft.com/en-us/openspecs/windows_protocols/ms-fscc/a82e9105-2405-4e37-b2c3-28c773902d85>
  3. [MS-FSCC] "NTFS Streams": <https://learn.microsoft.com/en-us/openspecs/windows_protocols/ms-fscc/c54dec26-1551-4d3a-a0ea-4fa40f848eb3>
  4. Win32 API pages: NTFS_VOLUME_DATA_BUFFER, FSCTL_GET_VOLUME_BITMAP, Change Journals, File Times (below).

### 3.2 Boot sector / BPB — verified 2026-11-30 (archived TechNet, Windows Server 2003)

Source: <https://learn.microsoft.com/en-us/previous-versions/windows/it-pro/windows-server-2003/cc781134(v=ws.10)>

- Boot-sector layout table (verbatim offsets): `0x00` 3 bytes jump instruction; `0x03` 8 bytes OEM ID; `0x0B` 25 bytes BPB; `0x24` 48 bytes Extended BPB; `0x54` 426 bytes bootstrap code; `0x01FE` 2 bytes end-of-sector marker (0x55AA). "When you format an NTFS volume, the format program allocates the first 16 sectors for the boot sector and the bootstrap code."
- **OEM ID:** "Following the jump instruction is the 8-byte OEM ID, a string of characters that identifies the name and version number of the operating system that formatted the volume. To preserve compatibility with MS-DOS, Windows Server 2003 records 'NTFS' in this field." (The page's sample hex dump of a WS2003-formatted volume shows `4E 54 46 53 20 20 20 20` at 0x03, i.e. "NTFS" followed by four 0x20 pad bytes.)
- **BPB fields (verbatim table excerpt, "BPB and Extended BPB Fields on NTFS Volumes"):**
  | Offset | Len | Field (verbatim) |
  | --- | --- | --- |
  | 0x0B | 2 | **Bytes Per Sector**. "The size of a hardware sector. For most disks used in the United States, the value of this field is 512." |
  | 0x0D | 1 | **Sectors Per Cluster**. "The number of sectors in a cluster." |
  | 0x28 | 8 | **Total Sectors**. "The total number of sectors on the hard disk." |
  | 0x30 | 8 | **Logical Cluster Number for the File $MFT**. "Identifies the location of the MFT by using its logical cluster number." |
  | 0x38 | 8 | **Logical Cluster Number for the File $MFTMirr**. "Identifies the location of the mirrored copy of the MFT by using its logical cluster number." |
  | 0x40 | 1 | **Clusters Per MFT Record**. "If this number is positive (up to 7F), then it represents clusters per MFT record. If the number is negative (80 to FF), then the size of the file record is 2 raised to the absolute value of this number." |
  | 0x44 | 1 | **Clusters Per Index Buffer**. Same signed encoding as 0x40. |
  | 0x48 | 8 | **Volume Serial Number**. |
  - Several fields "must be 0 or NTFS fails to mount the volume" (0x0E, 0x10, 0x13, 0x16, 0x20); others "Not used or checked by NTFS" (0x18, 0x1A, 0x1C, 0x24, 0x41, 0x45, 0x50); 0x15 media descriptor (F8 hard disk).
- On-disk cross-check available at runtime: **NTFS_VOLUME_DATA_BUFFER** from `FSCTL_GET_NTFS_VOLUME_DATA` (<https://learn.microsoft.com/en-us/windows/win32/api/winioctl/ns-winioctl-ntfs_volume_data_buffer>) returns `BytesPerSector`, `BytesPerCluster`, `BytesPerFileRecordSegment`, `ClustersPerFileRecordSegment`, `MftValidDataLength` ("The length of the master file table, in bytes"), `MftStartLcn` ("The starting logical cluster number of the master file table"), `Mft2StartLcn` ("The starting logical cluster number of the master file table mirror"), `MftZoneStart`, `MftZoneEnd`.
- Partition table: "the System ID field, which defines the file system, such as NTFS, on the partition. For NTFS volumes, the system ID is 0x07." (same source)

### 3.3 $MFT and $MFTMirr roles; MFT record structure — partially verified 2026-11-30

Source (unless noted): <https://learn.microsoft.com/en-us/previous-versions/windows/it-pro/windows-server-2003/cc781134(v=ws.10)>

- "NTFS stores all objects in the file system using a record called the Master File Table (MFT), similar in structure to a database. … The MFT is a relational database that consists of rows of file records and columns of file attributes. It contains at least one entry for every file on an NTFS volume, including the MFT itself."
- "NTFS reserves the first 16 records of the MFT for metadata files (approximately 16 KB)". Metadata file table (MFT record # → file → purpose, verbatim excerpts): 0 `$Mft` "Contains one base file record for each file and folder on an NTFS volume …"; 1 `$MftMirr` "Guarantees access to the MFT in case of a single-sector failure. It is a duplicate image of the first four records of the MFT."; 2 `$LogFile` "Contains information used by NTFS for faster recoverability. The log file is used … to restore metadata consistency to NTFS after a system failure."; 3 `$Volume`; 4 `$AttrDef` "Lists attribute names, numbers, and descriptions."; 5 root folder; 6 `$Bitmap` "Represents the volume by showing free and unused clusters."; 7 `$Boot` "Includes the BPB used to mount the volume …"; 8 `$BadClus`; 9 `$Secure`; 10 `$Upcase`; 11 `$Extend`; "12–15 Reserved for future use."
- "$MftMirr … is a duplicate image of either the first four records of the $Mft or the first cluster of the $Mft, whichever is larger. If any MFT records in the mirrored range are corrupted or unreadable, NTFS reads the boot sector to find the location of the $MftMirr …"
- "File and folder records are 1 KB each and are stored in the MFT" (WS2003-era; note: modern volumes can use larger records — the Windows Server NTFS overview, <https://learn.microsoft.com/en-us/windows-server/storage/file-server/ntfs-overview>, documents `format /L` / `UseLargeFRS` "enables support for large file record segments" with 64 KB allocation units).
- MFT zone: "NTFS reserves 12.5 percent of volume by default for exclusive use of the MFT."
- **MFT record header binary layout — UNVERIFIED from public docs:** the "FILE" magic/signature, the update sequence array offset/count, flags (in-use 0x01, directory 0x02), base file record reference, and allocated/used record size fields are **not** documented on any Microsoft page reached. They exist only in the non-reachable [MS-NTFS]/NTFS Technical Reference or in reference implementations (see gaps §6).

### 3.4 Update Sequence Array (USA) fixup semantics — UNVERIFIED

No reachable Microsoft page describes the multi-sector-header fixup (USA at end of sector, replace last 2 bytes of each sector with USN, etc.). Careful: the Win32 "Change Journals" page talks about an "update sequence number (USN) change journal" — that is a *different* concept (§3.8) and must not be confused with the MFT-record fixup array. Needed: [MS-NTFS] PDF (not reachable) or reference implementations.

### 3.5 Attributes: resident vs non-resident, type codes — partially verified 2026-11-30

- Concept (verified, archived TechNet §"NTFS File Record Attributes", <https://learn.microsoft.com/en-us/previous-versions/windows/it-pro/windows-server-2003/cc781134(v=ws.10)>): "NTFS views each file (or folder) as a set of file attributes. … Each attribute is identified by an attribute type code and an optional attribute name." / "When a file's attributes can fit within the MFT file record for that file, they are called **resident attributes**. Attributes such as file name and time stamp are always resident. When the amount of information for a file does not fit in its MFT file record, some file attributes become **nonresident**. Nonresident attributes are allocated one or more clusters of disk space. A portion of the nonresident attribute remains in the MFT and points to the external clusters. NTFS creates the Attribute List attribute to describe the location of all attribute records."
- Attribute names (verified, [MS-FSCC] 5.2 NTFS Attribute Types, <https://learn.microsoft.com/en-us/openspecs/windows_protocols/ms-fscc/a82e9105-2405-4e37-b2c3-28c773902d85>): "On a NTFS volume, each unit of information associated with a file including its name, its owner, its timestamp, its contents, and so on, is implemented as a file attribute. A file's data is an attribute; the 'Data Attribute' known as $DATA." The table lists: `$ATTRIBUTE_LIST` ("Lists the location of all attribute records that do not fit in the MFT record"), `$BITMAP` ("Attribute for Bitmaps"), `$DATA` ("Contains the default file data"), `$EA`, `$EA_INFORMATION`, `$FILE_NAME` ("File name"), `$INDEX_ALLOCATION` ("The type name for a Directory Stream …"), `$INDEX_ROOT` ("Used to support folders and other indexes"), `$LOGGED_UTILITY_STREAM` ("Use by the encrypting file system"), `$OBJECT_ID` ("Unique GUID for every MFT record"), `$PROPERTY_SET` (obsolete), `$REPARSE_POINT` ("Used for volume mount points"), `$SECURITY_DESCRIPTOR`, `$STANDARD_INFORMATION` ("Standard information, such as file times and quota data"), `$SYMBOLIC_LINK` (obsolete), `$TXF_DATA`, `$VOLUME_INFORMATION` ("Version and state of the volume"), `$VOLUME_NAME`, `$VOLUME_VERSION` (obsolete). The same page cites "[WININTERNALS] Chapter 12 and [MSFT-NTFSWorks]" for comprehensive discussion.
- **Numeric attribute type constants — UNVERIFIED from public docs:** the values $STANDARD_INFORMATION = 0x10, $ATTRIBUTE_LIST = 0x20, $FILE_NAME = 0x30, $DATA = 0x80, $BITMAP = 0xB0 are **not** listed on any reached Microsoft page (neither [MS-FSCC] 5.2 nor the archived TechNet page prints numbers; they only print names). Hint from the verified TechNet page: `$AttrDef` "Lists attribute names, numbers, and descriptions" — i.e. the authoritative runtime source is the on-volume $AttrDef metadata file; otherwise [MS-NTFS] or reference implementations.
- **Attribute header binary layout (resident/non-resident record layout, runlist offset field, allocated/initialized/real size fields) — UNVERIFIED:** not on any reached public page.
- Stream naming (verified, [MS-FSCC] NTFS Streams, <https://learn.microsoft.com/en-us/openspecs/windows_protocols/ms-fscc/c54dec26-1551-4d3a-a0ea-4fa40f848eb3>): full stream name form `<filename>:<stream name>:<stream type>`; default data stream is `sample.txt::$DATA`; directories' stream type is $INDEX_ALLOCATION with default stream name `$I30` (`C:\Users` == `C:\Users:$I30:$INDEX_ALLOCATION`).

### 3.6 Runlist encoding (signed LCN deltas, sparse runs) — UNVERIFIED

Not documented on any reached Microsoft page ("a portion of the nonresident attribute remains in the MFT and points to the external clusters" is as specific as public docs get). Must be taken from [MS-NTFS] (not reachable), or validated against reference implementations: Linux kernel `fs/ntfs3`, `ntfs-3g`/libntfs-3g, `libfsntfs`, and the "Windows NT File System Internals" (OSR) book.

### 3.7 $FILE_NAME structure — partially verified 2026-11-30

- Verified (archived TechNet page): the File Name attribute is "A repeatable attribute for both long and short file names. The long name of the file can be up to 255 Unicode characters. The short name is the 8.3, case-insensitive name for the file. Additional names, or hard links, required by POSIX can be included as additional file name attributes." Every file gets both a long name and a generated 8.3 short name; short-name generation rules and the ~1..~4 then THA1CA~1 algorithm are documented in detail on that page.
- **UNVERIFIED from public docs:** binary layout of the $FILE_NAME attribute — parent directory reference encoded as 48-bit MFT record number + 16-bit sequence number, the four timestamps, namespace byte (POSIX / Win32 / DOS / Win32&DOS), length fields, UTF-16 name. Not documented on reached Microsoft pages.

### 3.8 $Bitmap, $UsnJrnl, $LogFile purposes — verified 2026-11-30

- **$Bitmap** (metadata file): "$Bitmap … Represents the volume by showing free and unused clusters." (archived TechNet table). Runtime view verified at <https://learn.microsoft.com/en-us/windows/win32/api/winioctl/ni-winioctl-fsctl_get_volume_bitmap>: "Retrieves a bitmap of occupied and available clusters on a volume." — "The bitmap uses one bit to represent each cluster: The value 1 indicates that the cluster is allocated (in use). The value 0 indicates that the cluster is not allocated (free)." Also: "The handle used here must be a Volume handle and have been opened with any access. Note that only Administrators can open Volume handles."
- **$UsnJrnl** (change journal): <https://learn.microsoft.com/en-us/windows/win32/fileio/change-journals>: "the NTFS file system maintains an update sequence number (USN) change journal. When any change is made to a file or directory in a volume, the USN change journal for that volume is updated with a description of the change and the name of the file or directory." Purpose: lets backup/indexing/replication apps avoid whole-volume rescans ("The I/O cost depends on how many files have changed, not on how many files exist on the volume."). **The on-disk file/stream names (`$Extend\$UsnJrnl:$J`, `$Max`) are NOT stated on the reached pages — UNVERIFIED from public docs.**
- **$LogFile**: "$LogFile … Contains information used by NTFS for faster recoverability. The log file is used by Windows Server 2003 to restore metadata consistency to NTFS after a system failure." (archived TechNet). Corroborated by <https://learn.microsoft.com/en-us/windows-server/storage/file-server/ntfs-overview>: "NTFS enhances reliability by maintaining a transaction-based log file and checkpoint information. If a system failure occurs, NTFS uses this log to automatically restore file system consistency during the next startup, minimizing the risk of data loss."

### 3.9 NTFS timestamp format — verified 2026-11-30

Source: <https://learn.microsoft.com/en-us/windows/win32/sysinfo/file-times>

- "A *file time* is a **64-bit value that represents the number of 100-nanosecond intervals that have elapsed since 12:00 A.M. January 1, 1601 Coordinated Universal Time (UTC)**."
- "The NTFS file system stores time values in UTC format, so they are not affected by changes in time zone or daylight saving time." (FAT stores local time, for contrast.)
- "The NTFS file system delays updates to the last access time for a file by up to 1 hour after the last access." (More detail in §3.3's archived TechNet page: one-hour interval, in-memory accuracy.)

---

## 4. Tauri 2 IPC

### 4.1 Events (emit/listen) and Channels recommendation — verified 2026-11-30

Source: <https://v2.tauri.app/develop/calling-frontend/> (page title: communicating with the frontend / event system)

- "Tauri ships a simple event system you can use to have bi-directional communication between Rust and your frontend."
- "The AppHandle and WebviewWindow types implement the event system traits Listener and Emitter."
- Rust side: `Emitter#emit` for global events (`app.emit("download-started", &url)`), `Emitter#emit_to` for webview-specific events (`app.emit_to("login", "login-result", result)`), `Emitter#emit_filter` for a list of webviews. "Events are either global (delivered to all listeners) or webview-specific (only delivered to the webview matching a given label)." "The event payload can be any serializable type that also implements Clone."
- JS side: `import { listen } from '@tauri-apps/api/event';` — `listen` registers a listener; it returns an `unlisten` function; "The listen function keeps the event listener registered for the entire lifetime of the application"; listeners are auto-unregistered on page reload (not on SPA route changes); `listen_any` catches all events. Payload is accessed as `event.payload` in the examples.
- **Events vs Channels (verbatim, same page):**
  - "The event system was designed for situations where small amounts of data need to be streamed or you need to implement a multi consumer multi producer pattern (e.g. push notification system)."
  - "The event system is not designed for low latency or high throughput situations."
  - "event payloads are always JSON strings making them not suitable for bigger messages"
  - "Channels are designed to be fast and deliver ordered data." / "They are used internally for streaming operations such as download progress, child process output and WebSocket messages."
  - "For ordered, high-throughput data delivery, consider using Channels instead of the event system."
  - So: **Channels are the documented primitive for high-frequency/ordered streaming (e.g. scan progress); events are for small, broadcast-style notifications.** Confirmed on this page; the dedicated Channels API walkthrough is on the calling-rust page (see 4.2).

### 4.2 Commands, Result error serialization, Channel API details — UNVERIFIED (fetch failed)

- Target page <https://v2.tauri.app/develop/calling-rust/> (cited by the task) timed out on every attempt (plain, no-trailing-slash, and via CDN mirrors of the official `tauri-apps/tauri-docs` repo: jsdelivr 404/timeout, statically timeout, raw.githubusercontent timeout, github.com blob 503/timeout). The GitHub directory listing **was** verified (2026-11-30): the file exists at `src/content/docs/develop/calling-rust.mdx` in the tauri-apps/tauri-docs repo, branch `v2` (<https://github.com/tauri-apps/tauri-docs/tree/v2/src/content/docs/develop>), and `src/content/docs/security/capabilities.mdx` (<https://github.com/tauri-apps/tauri-docs/tree/v2/src/content/docs/security>).
- Consequently the following specifics are **UNVERIFIED (fetch failed)** and must be re-fetched or taken from the local `tauri` crate docs:
  - `#[tauri::command]` definition/`generate_handler` registration details;
  - commands returning `Result<T, E>` and the exact statement that the error variant must implement `serde::Serialize` / how the error is serialized to the JS `invoke()` rejection;
  - the `tauri::ipc::Channel<T>` Rust-side examples (`on_progress: Channel<T>` command parameter, `channel.send(...)`) and JS-side (`new Channel()`, `channel.onmessage`) walkthrough. (The *recommendation* to use Channels for progress streaming is independently verified via §4.1; only the API details/example code on that specific page are unverified.)
  - the `docs.rs` page for `tauri::ipc::Channel` (<https://docs.rs/tauri/latest/tauri/ipc/struct.Channel.html>) also timed out on 2026-11-30.

### 4.3 Capabilities / permissions (capabilities/default.json) — UNVERIFIED (fetch failed)

Target page <https://v2.tauri.app/security/capabilities/> timed out on every attempt (2026-11-30); mirrors failed as above (file existence confirmed at `src/content/docs/security/capabilities.mdx`, branch `v2`, in tauri-apps/tauri-docs). The exact capability-file schema (`identifier`, `windows`, `local`, `remote`, `permissions`), the `core:default` permission set, how app commands are allow-listed, and whether the generated default file is `src-tauri/capabilities/default.json` are **not verified**. Re-fetch, or read the generated capability files in the DiskWizard `src-tauri/capabilities/` directory and the tauri crate's permission definitions as ground truth.

---

## 5. Windows 7 support (Rust)

Verified 2026-11-30:

- **Announcement** (<https://blog.rust-lang.org/2024/02/26/Windows-7/>, "Updated baseline standards for Windows targets"): "The minimum requirements for Tier 1 toolchains targeting Windows will increase with the 1.78 release (scheduled for May 02, 2024)." — "Windows 10 will now be the minimum supported version for the `*-pc-windows-*` targets." — "These requirements apply both to the Rust toolchain itself and to binaries produced by Rust." — "Prior to now, Rust had Tier 1 support for Windows 7, 8, and 8.1 but these targets no longer meet our requirements." Affected tier-1 targets: `x86_64-pc-windows-msvc`, `i686-pc-windows-msvc`, `x86_64-pc-windows-gnu`, `i686-pc-windows-gnu`, `x86_64-pc-windows-gnullvm`, `i686-pc-windows-gnullvm`. — "Two new targets have been added with Windows 7 as their baseline: x86_64-win7-windows-msvc and i686-win7-windows-msvc." — "They are starting as Tier 3 targets"; "Once these targets reach Tier 2 status, they will be available to use via rustup."
- **Release confirmation** (<https://blog.rust-lang.org/2024/05/02/Rust-1.78.0/>, Rust 1.78.0, May 2, 2024): "As previously announced, Rust 1.78 has increased its minimum requirement to Windows 10 for the following targets:" followed by the same target list (link "previously announced" points to the 2024-02-26 post).
- **Tier-3 target status** (<https://doc.rust-lang.org/rustc/platform-support/win7-windows-msvc.html>, rustc book, page "*-win7-windows-msvc"): "Tier: 3"; targets listed: `i686-win7-windows-msvc`, `x86_64-win7-windows-msvc`; "Windows targets continuing support of Windows 7." — "Rust does not ship pre-compiled artifacts for this target. To compile for this target, you will either need to build Rust with the target enabled … or build your own copy by using build-std or similar."

Bottom line for DiskWizard: shipping on stock `x86_64-pc-windows-msvc` means Windows 10+ only. A Windows 7 build would have to use the tier-3 `x86_64-win7-windows-msvc` target (no prebuilt std, build-std/self-built toolchain, tier-3 = not built or tested automatically by the Rust project) — a significant CI and support cost that should gate any Win7 commitment.

---

## 6. Unverified / gaps

Items that could not be verified from reachable public documentation on 2026-11-30. Each needs either the [MS-NTFS]/NTFS Technical Reference document (not fetchable — 404s, see §3.1) or validation against reference implementations and/or experiments:

1. **[MS-NTFS] Open Specifications document** — unreachable: <https://learn.microsoft.com/en-us/openspecs/windows_protocols/ms-ntfs/> → 404; openspecs PDF host `https://winprotocoldoc.z19.web.core.windows.net/MS-NTFS/%5bMS-NTFS%5d.pdf` → 404; [MS-WINPROTLP] index truncated before the MS-N section. UNVERIFIED (fetch failed).
2. **"NTFS technical reference" page at the URL given in the task** (<https://learn.microsoft.com/en-us/windows/win32/fileio/ntfs-technical-reference>) — 404; no live equivalent found on learn.microsoft.com. The closest verified substitutes: archived TechNet "How NTFS Works" (§3.1) and [MS-FSCC] pages.
3. **MFT record binary header**: "FILE" magic, USA offset/count, flags (in-use 0x01 / directory 0x02), base record reference, allocated/used record size — UNVERIFIED.
4. **Update Sequence Array fixup semantics** — UNVERIFIED (public pages never describe it; note the distinct "USN change journal" concept that the Win32 docs do describe).
5. **Attribute header binary layout** (resident/non-resident record layout, runlist offset field, allocated/initialized/real size fields) — UNVERIFIED.
6. **Numeric attribute type constants** ($STANDARD_INFORMATION 0x10, $ATTRIBUTE_LIST 0x20, $FILE_NAME 0x30, $DATA 0x80, $BITMAP 0xB0 …) — names verified (§3.5), numbers UNVERIFIED from public docs; on-volume `$AttrDef` metadata file is the runtime authority per the archived TechNet page.
7. **Runlist encoding** (signed LCN deltas, sparse runs) — UNVERIFIED; reference implementations needed: Linux kernel `fs/ntfs3`, `ntfs-3g`/libntfs-3g, `libfsntfs`, OSR "Windows NT File System Internals".
8. **$FILE_NAME binary layout** (48-bit parent record + 16-bit sequence number, four timestamps, namespace byte with POSIX/Win32/DOS/Win32&DOS, UTF-16 name) — UNVERIFIED (only the behavioral facts of §3.7 are verified).
9. **$UsnJrnl on-disk stream names** (`$Extend\$UsnJrnl:$J`, `$Max`) — UNVERIFIED (purpose of the change journal is verified, §3.8).
10. **Bad-sector semantics of raw DASD reads** (`ReadFile` on `\\.\PhysicalDriveN` / `\\.\C:` returning ERROR_CRC vs ERROR_READ_FAULT, partial data before failure, no zero-fill) — UNVERIFIED; only FS-level behavior (cluster remapping, read error to the calling program, data lost on read) is verified (§1.4). Needs an experiment on a scratch disk with induced bad sectors.
11. **"Misaligned unbuffered reads take a slow path"** — UNVERIFIED; docs only say alignment is required/enforced and that physical-sector alignment yields "optimal performance and reliability characteristics" (§2.3).
12. **Tauri `calling-rust` page** (<https://v2.tauri.app/develop/calling-rust/>) — UNVERIFIED (fetch failed): `#[tauri::command]`/`generate_handler` details, `Result` error serialization statements, `Channel<T>` Rust+JS example code. File existence verified at `src/content/docs/develop/calling-rust.mdx` (tauri-apps/tauri-docs, branch v2). Also `docs.rs/tauri/.../ipc/struct.Channel.html` timed out.
13. **Tauri capabilities page** (<https://v2.tauri.app/security/capabilities/>) — UNVERIFIED (fetch failed): capability file schema, permission identifiers, `capabilities/default.json` naming, tauri.conf.json wiring. File existence verified at `src/content/docs/security/capabilities.mdx` (tauri-apps/tauri-docs, branch v2).
14. **STORAGE_PROPERTY_ID numeric value of `StorageAccessAlignmentProperty`** — the enum page prints names and only some explicit values (StorageDeviceProperty = 0, StorageDeviceIoCapabilityProperty = 48, StorageDeviceSelfEncryptionProperty = 64); the alignment property's number is not printed. Minor gap; confirm from `winioctl.h`.

*(End of sheet.)*
