> HISTORICAL — archived by the wiring-stable-release session (2026-12-02) from `worklog/AUDIT-WINDOWS-API.md`.
> Point-in-time Win32 call audit; the living registry is docs/WINDOWS-API.md.
> Content below is the point-in-time record, unmodified; file:line citations pin the tree of that day.

# AUDIT-WINDOWS-API — Windows API correctness audit (Audit Agent D)

- **Date:** 2026-12-01
- **Repo:** /home/z/my-project/DiskWizard · branch `main` · HEAD `f2df3d5` · clean tree
- **Scope:** every Win32 usage in product code — `crates/diskwizard-core/src/device/raw.rs`, `crates/diskwizard-ipc/src/state.rs`, the `windows` crate manifests, and (skim only) the PowerShell device-e2e harness. `src-tauri` was grepped: **zero** Win32/`unsafe`/`Command` usage there.
- **Method:** this audit was produced **by source reading**, not by local Windows execution (this sandbox is Linux). Every Win32 call was verified against Microsoft Learn pages **fetched live on 2026-12-01** (URL + verbatim quote below), every `windows` 0.62.2 signature/struct layout against the **published crate source** (`https://static.crates.io/crates/windows/windows-0.62.2.crate` — the Linux `CARGO_HOME` registry holds no copy since Linux builds never compile it), and compile/run claims cross-checked against recorded CI evidence (worklog.md run IDs). One defect (D1) was additionally confirmed by compiling the **verbatim** `read_at` loop outside the repo with the Win32 calls stubbed (debug + release profiles) — no product file was touched for this.

---

## 1. Executive summary — defects and risks

| # | Severity | Location | Finding |
|---|----------|----------|---------|
| D1 | **CRITICAL** | `raw.rs:202-242` (`RawDevice::read_at` scratch loop) | The chunk bookkeeping (`done`) is wrong for any read whose sector-rounded span exceeds the 1 MiB scratch buffer: debug builds panic on a `u64` underflow; release builds mostly fail with a **bogus** `aligned copy overrun` parse error, and the exact-2-MiB case returns `Ok(())` with the tail of the caller's buffer **silently untouched** (zeros for fresh `vec![0u8; n]` buffers). Violates the `Device` trait contract "Never zero-fills silently" (`device/mod.rs:32-33`). Recovery of any file with a data run > 1 MiB and $Bitmap loads on volumes ≳ 33 GiB are broken. Verified by exact-code simulation (§5); the device-e2e workflow **cannot pass at HEAD** (selfcheck alone trips it). |
| D2 | **MEDIUM** | `raw.rs:130-190` (`query_geometry`) + `raw.rs:73-80` | Both `DeviceIoControl` failures are swallowed (`g.is_ok() else (0,0)`; `q` failure → `physical=0`) and the first failure's `GetLastError` context is lost; the caller then converts it into the generic parse error `"device reported 0-byte sector size"` — the real cause (e.g. `ERROR_ACCESS_DENIED`) is unrecoverable from the message. windows 0.62.2 `DeviceIoControl` returns `Result<()>` carrying the error; the code discards it. |
| D3 | **MEDIUM** | `raw.rs:272` (`enumerate_physical_drives`) | `Err(_) => tracing::debug!(path, "physical drive not openable; skipping")` drops the error **body** entirely and logs at DEBUG. On a non-admin process all 32 probes fail with `ERROR_ACCESS_DENIED` (per CreateFileW docs, physical-drive DASD opens *require* administrative privileges) and the UI sees an empty device list with the privilege story invisible at default log level. |
| D4 | **LOW** | `state.rs:967` (`GetLogicalDrives`) | Return value 0 means **failure** per the docs and is not checked; failure is indistinguishable from "no drives"; `GetLastError` never captured. (Practically rare — hard to make `GetLogicalDrives` fail — but the call is simply not fully checked.) |
| D5 | **LOW** | `diskwizard-core/Cargo.toml:22-29`, `diskwizard-ipc/Cargo.toml:17-21` | Over-declared `windows` features + comment drift: core declares `Win32_System_Threading` (nothing in the crate uses it); ipc declares `Win32_System_Ioctl` and `Win32_Foundation` while only `Win32_Storage_FileSystem` (+ `windows-core`'s `PCWSTR`) is used, and the comment claims "per-disk device numbers" — no such code exists. Hygiene/surface issue, not a correctness one. |
| R6 | **RISK** (accepted-pattern) | `raw.rs:137-148` | `IOCTL_DISK_GET_DRIVE_GEOMETRY_EX` output buffer is exactly `sizeof(DISK_GEOMETRY_EX)` = 40 B on a struct the docs call **variable-length**; only the fixed head (`Geometry.BytesPerSector`, `DiskSize`) is consumed, and this is the standard pattern (runtime-proven on device-e2e run 46498702569 where `plan` got as far as reading LBA0), but the docs do not guarantee the fixed head is delivered in a buffer too small for `Data[1]` onward; no `returned`/plausibility validation. |
| R7 | **RISK** (forward-looking, Phase 4) | `raw.rs:64-88`, `device/mod.rs:108-121` | Current handle is buffered (`FILE_FLAGS_AND_ATTRIBUTES(0)`) so sector-clamping is *conservative*, not required. The Phase-4 `FILE_FLAG_NO_BUFFERING` reader **must** clamp offset+length to sector multiples **and** align buffer **addresses**; Microsoft recommends aligning unbuffered I/O to the **physical** sector. Today's loop clamps to the **logical** sector only and `AlignedBuf` is constructed with logical-sector alignment — must change with Phase 4. |
| R8 | **RISK** (edge) | `raw.rs:74-88` | If a pathological device reports a non-power-of-two `BytesPerSector`, `AlignedBuf::new`'s `assert!` panics **after** `CreateFileW` succeeded and **before** `Self` is constructed → the handle leaks (no `Drop`). Not triggerable by real disks; worth a pre-open validation. |
| I9 | **INFO** (OK) | various | Verified-correct items cataloged in §4: handle lifetime (no double-close, no leak, **no `DuplicateHandle` usage anywhere in the repo**), `to_wide` NUL-termination at every site, `PCWSTR` buffer lifetimes, share-mode choice, sync `SetFilePointerEx`+`ReadFile` discipline, `GetDiskFreeSpaceExW` out-param mapping, `i64::try_from` bounds, `explorer` arg-based spawn. |

**Defect count: 1 CRITICAL, 2 MEDIUM, 2 LOW, 3 RISK, plus OK-verdict items in the inventory (§6).**

---

## 2. Inventory — how the list was built and why it is complete

Searches run over the whole repo (excluding `worklog/`): `rg "windows::"`, `rg "Win32::"`, `rg "unsafe"`, `rg "cfg\(windows\)"`, `rg "Command"`, `rg "DuplicateHandle|OVERLAPPED|Threading"`. All hits outside product code are either worklog notes, `ui/` eslint rules (TypeScript, unrelated), or `scripts/dev/gen-core-a.sh` — a Phase-0 generator that embeds an **older draft copy** of `raw.rs` (flagged to the dead-code audit as a drift hazard; not product code, not audited line-by-line here).

Product Win32 surface (complete):

1. `crates/diskwizard-core/src/device/raw.rs` — `to_wide` (51-53), `CreateFileW` (60-70), `query_geometry` (130-190: `DeviceIoControl` × 2, `std::mem::zeroed`, descriptor reinterpret 185-186), sector==0 early-return `CloseHandle` (74-80), `aligned_read` (`SetFilePointerEx` 109-115, `ReadFile` 118-126), `read_at` scratch loop (202-242), `Drop`/`CloseHandle` (255-262), `enumerate_physical_drives` 0..32 probe (266-276), `#[allow(dead_code)] _overlapped_shape_note` + `OVERLAPPED` import (282-285).
2. `crates/diskwizard-ipc/src/state.rs` — `system_free_bytes`/`GetDiskFreeSpaceExW` (933-959), `list_mount_points`/`GetLogicalDrives` (963-1009) with a second `GetDiskFreeSpaceExW` (975-994), `open_path`/`std::process::Command::new("explorer")` (1013-1029); plus Windows-only helpers `friendly`/`kind_of` (101-112, no Win32 calls).
3. `crates/diskwizard-testkit/src/bin/dw-e2e.rs:36-43` — `open_device`: `\\.\`-prefixed paths → `RawDevice::open` (the third consumer; no new Win32 calls).
4. Manifests: `crates/diskwizard-core/Cargo.toml:18-29`, `crates/diskwizard-ipc/Cargo.toml:14-21`, `scripts/dev/check-windows.sh:50-58` (scratch manifest mirrors core's), `Cargo.lock` pins `windows 0.62.2`.

No other `cfg(windows)` product code exists (verified by `rg "cfg\(windows\)"` across `crates/` — all hits listed above). `src-tauri` has none.

---

## 3. Per-call audit (every claim cited)

Citation key: each doc quote below is verbatim from the URL given, fetched 2026-12-01. Where the task prompt suggested a URL, corrections are noted. The `windows` 0.62.2 signature quotes are verbatim from the published crate source (`static.crates.io/crates/windows/windows-0.62.2.crate`; `windows-core` 0.62.2 → `windows-strings` 0.4.2 for `PCWSTR`).

### 3.1 `CreateFileW` — raw.rs:60-70

Call: `CreateFileW(PCWSTR::from_raw(wide.as_ptr()), GENERIC_READ.0, FILE_SHARE_MODE(FILE_SHARE_READ.0 | FILE_SHARE_WRITE.0), None, OPEN_EXISTING, FILE_FLAGS_AND_ATTRIBUTES(0), None)` → `Result<HANDLE>`.

Doc: https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-createfilew

- Desired access: *"The most commonly used values are GENERIC_READ, GENERIC_WRITE, or both (GENERIC_READ | GENERIC_WRITE)."* The engine opens read-only — `GENERIC_READ.0` = `0x80000000` (crate constant, verified) and the raw `u32` matches the windows-0.62.2 signature `dwdesiredaccess: u32` (crate source `Storage/FileSystem/mod.rs:361`).
- Physical-drive rules (section "Physical Disks and Volumes"): *"Direct access to the disk or to a volume is restricted."* … *"The following requirements must be met for such a call to succeed: The caller must have administrative privileges. For more information, see Running with Special Privileges. The dwCreationDisposition parameter must have the OPEN_EXISTING flag. When opening a volume or floppy disk, the dwShareMode parameter must have the FILE_SHARE_WRITE flag."* — the code passes `OPEN_EXISTING` ✓ and (stronger than required for physical drives) `FILE_SHARE_READ|FILE_SHARE_WRITE` ✓.
- Share-mode semantics (dwShareMode): *"FILE_SHARE_READ 0x00000001 Enables subsequent open operations on a file or device to request read access."* / *"FILE_SHARE_WRITE 0x00000002 Enables subsequent open operations on a file or device to request write access. Otherwise, no process can open the file or device if it requests write access. If this flag is not specified, but the file or device has been opened for write access or has a file mapping with write access, the function fails."* and the conflict rule: *"You cannot request a sharing mode that conflicts with the access mode that is specified in an existing request that has an open handle. CreateFile would fail and the GetLastError function would return ERROR_SHARING_VIOLATION."* — with the OS holding mounted volumes open on the drive, `R|W` is the only combination compatible with a read-only scanner on a live disk; the code is correct.
- Name form: *"When opening a physical drive x:, the lpFileName string should be the following form: "\\.\PhysicalDriveX". Hard disk numbers start at zero."* — `enumerate_physical_drives` builds exactly this (raw.rs:269).
- Namespace (https://learn.microsoft.com/en-us/windows/win32/fileio/naming-a-file): *"The "\\.\" prefix will access the Win32 device namespace instead of the Win32 file namespace. This is how access to physical disks and volumes is accomplished directly, without going through the file system, if the API supports this type of access."* and *"Another example of using the Win32 device namespace is using the CreateFile function with "\\.\PhysicalDriveX" (where X is a valid integer value) or "\\.\CdRomX". This allows you to access those devices directly, bypassing the file system."*

**Error surface:** `ERROR_ACCESS_DENIED` (5) *"Access is denied."* (admin requirement — https://learn.microsoft.com/en-us/windows/win32/debug/system-error-codes--0-499-), `ERROR_SHARING_VIOLATION` (32) *"The process cannot access the file because it is being used by another process."*, `ERROR_FILE_NOT_FOUND` (2) *"The system cannot find the file specified."* (absent `PhysicalDriveN` — the expected probe-miss). **Privilege:** administrator. **Verdict: OK** (D3 covers the swallowed error path).

### 3.2 `SetFilePointerEx` — raw.rs:109-115

Call: `SetFilePointerEx(self.handle, signed_offset, None, FILE_BEGIN)` → `Result<()>`; `signed_offset = i64::try_from(offset)`.

Doc: https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-setfilepointerex

- `FILE_BEGIN` = 0: *"The starting point is zero or the beginning of the file. If this flag is specified, then the liDistanceToMove parameter is interpreted as an unsigned value."* — the code always passes a non-negative `i64`, so no wraparound concern.
- Return: *"If the function fails, the return value is zero. To get extended error information, call GetLastError."* — windows 0.62.2 returns `Result<()>` with the error mapped; the code maps it immediately into `Error::Io` (raw.rs:110-114) — GetLastError discipline preserved ✓.
- Multithreading (the doc's warning): *"Use caution when setting the file pointer in a multithreaded application. You must synchronize access to shared resources. For example, an application whose threads share a file handle, update the file pointer, and read from the file must protect this sequence by using a critical section object or a mutex object."* — `read_at` holds the `scratch` `Mutex` across the whole seek+read loop (`raw.rs:217-240`), so every seek/read pair is serialized ✓ (this is exactly the fix class of commit 2cfb940).
- Nonseeking devices: *"You cannot use the SetFilePointerEx function with a handle to a nonseeking device such as a pipe or a communications device."* — physical-drive handles are seekable; not a concern.

**Verdict: OK.**

### 3.3 `ReadFile` — raw.rs:118-126

Call: `ReadFile(self.handle, Some(buf), Some(&mut read), None)` → `Result<()>`; success requires `read as usize == buf.len()`.

Doc: https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-readfile

- Synchronous-handle semantics: *"Considerations for working with synchronous file handles: If lpOverlapped is NULL, the read operation starts at the current file position and ReadFile does not return until the operation is complete, and the system updates the file pointer before ReadFile returns."* — the handle is opened without `FILE_FLAG_OVERLAPPED` (*"If hFile is opened with FILE_FLAG_OVERLAPPED, it is an asynchronous file handle; otherwise it is synchronous."*), so passing `lpOverlapped = None` is correct, and this sentence is the documented reason the seek-before-read fix (2cfb940) is required.
- Bytes-read pointer: *"A pointer to the variable that receives the number of bytes read when using a synchronous hFile parameter. ReadFile sets this value to zero before doing any work or error checking."* — passing `Some(&mut read)` on a synchronous handle is the documented pattern.
- Partial reads: *"If a read operation on a file begins before the end of the file, but the read operation extends past the end of the file, then the read operation succeeds, and the number of bytes read is the number of bytes that were read before the end of file was reached."* — the code's short-read → `Error::parse("short read from raw device")` (raw.rs:122) turns the documented tail-truncation behavior into a loud error, matching the `Device` trait contract ("Never zero-fills silently", `device/mod.rs:32-33`).
- Failure: *"If the function fails, or is completing asynchronously, the return value is zero (FALSE). To get extended error information, call the GetLastError function."* — mapped immediately into `Error::Io` (raw.rs:123-125) ✓.
- windows 0.62.2 signature (crate source `Storage/FileSystem/mod.rs:2114`): `ReadFile(hfile: HANDLE, lpbuffer: Option<&mut [u8]>, lpnumberofbytesread: Option<*mut u32>, lpoverlapped: Option<*mut OVERLAPPED>) -> windows_core::Result<()>` — the slice-based call is the documented 0.62 shape ("windows 0.62 ReadFile takes the buffer as a slice", raw.rs:116-117; this was fixed in 8f729c1 per worklog).

**Error surface (notable, documented):** `ERROR_HANDLE_EOF` (38) *"Reached the end of the file."*, plus device-level read errors (`ERROR_CRC` 23, `ERROR_SECTOR_NOT_FOUND` 27, `ERROR_READ_FAULT` 30 — the latter three cited from the system-error-codes page and PLATFORM-DOCS.md §1.4; the ReadFile page itself documents no bad-sector-specific behavior). **Verdict: OK.**

### 3.4 `DeviceIoControl` × 2 — raw.rs:137-148 and 170-181

Doc: https://learn.microsoft.com/en-us/windows/win32/api/ioapiset/nf-ioapiset-deviceiocontrol

- *"If lpOverlapped is NULL, lpBytesReturned cannot be NULL."* — both calls pass `Some(&mut returned)` / `Some(&mut r2)` ✓.
- *"If hDevice was opened without specifying FILE_FLAG_OVERLAPPED, lpOverlapped is ignored."* — both calls pass `None`; consistent with the non-overlapped handle ✓.
- Buffer sizing: *"If the output buffer is too small to receive any data, the call fails, GetLastError returns ERROR_INSUFFICIENT_BUFFER, and lpBytesReturned is zero."* and *"If the output buffer is too small to hold all of the data but can hold some entries, some drivers will return as much data as fits. In this case, the call fails, GetLastError returns ERROR_MORE_DATA, and lpBytesReturned indicates the amount of data received."* — the failure-mode citations for R6 (below).

#### 3.4.1 Geometry IOCTL — raw.rs:137-148

Doc: https://learn.microsoft.com/en-us/windows/win32/api/winioctl/ni-winioctl-ioctl_disk_get_drive_geometry_ex — *"Retrieves extended information about the physical disk's geometry: type, number of cylinders, tracks per cylinder, sectors per track, bytes per sector, and size."* The page's parameter table: input `NULL`/0, output buffer / size / `lpBytesReturned` / `lpOverlapped` — the call matches exactly (`None, 0, Some(&mut geo), size_of::<DISK_GEOMETRY_EX>() as u32, Some(&mut returned), None`).

Output struct (https://learn.microsoft.com/en-us/windows/win32/api/winioctl/ns-winioctl-disk_geometry_ex): `typedef struct _DISK_GEOMETRY_EX { DISK_GEOMETRY Geometry; LARGE_INTEGER DiskSize; BYTE Data[1]; }` — *"DiskSize: The disk size, in bytes."*; *"Data[1]: Any additional data."*; *"DISK_GEOMETRY_EX is a variable-length structure composed of a DISK_GEOMETRY structure followed by a DISK_PARTITION_INFO structure and a DISK_DETECTION_INFO structure."*; *"The information returned does not include the number of partitions nor the partition information contained in the DISK_PARTITION_INFO structure."*

windows 0.62.2 layout (crate source `System/Ioctl/mod.rs:1424-1435`): `pub struct DISK_GEOMETRY_EX { pub Geometry: DISK_GEOMETRY, pub DiskSize: i64, pub Data: [u8; 1] }` — `repr(C)`, size 40 (24 + 8 + 1 → padded to align 8). `geo.DiskSize` and `geo.Geometry.BytesPerSector` (field path per `System/Ioctl/mod.rs:1417-1423`) compile — proven by check-windows.sh (`cargo check`/`clippy --target x86_64-pc-windows-msvc`, green per 2cfb940's message) and by device-e2e run 46498702569, on which the geometry path ran on a real windows-latest device (the run failed later, at `plan`'s LBA0 read — the seek bug — after geometry had succeeded).

**Partition-info truncation:** passing `sizeof(DISK_GEOMETRY_EX)` = 40 B cannot hold the variable `Data` portion; the code never reads `Data`, so this is the standard fixed-head pattern — but the IOCTL page states no minimum buffer size and the struct page calls the structure variable-length, so the fixed-head delivery in an undersized-for-`Data` buffer is convention, not a documented guarantee (the `DeviceIoControl` page's `ERROR_MORE_DATA` "some drivers will return as much data as fits" is driver-dependent). **RISK R6.** `DiskSize` reliability: the doc gives no caveat ("The disk size, in bytes."); the `i64`→`u64` cast at raw.rs:151 is safe for any real disk (a negative DiskSize would wrap — pedantic).

#### 3.4.2 Storage-property IOCTL — raw.rs:158-188

Doc: https://learn.microsoft.com/en-us/windows/win32/api/winioctl/ni-winioctl-ioctl_storage_query_property — the page's table labels the input buffer *"STORAGE_PROPERTY_QUERY structure"* and the remarks state: *"The optional output buffer returned through the lpOutBuffer parameter can be one of several structures depending on the value of the PropertyId member of the STORAGE_PROPERTY_QUERY structure pointed to by the lpInBuffer parameter."*

Input struct (https://learn.microsoft.com/en-us/windows/win32/api/winioctl/ns-winioctl-storage_property_query): `PropertyId` (STORAGE_PROPERTY_ID), `QueryType` (STORAGE_QUERY_TYPE), `AdditionalParameters[1]` — *"Contains an array of bytes that can be used to retrieve additional parameters for specific queries."*; `PropertyStandardQuery` (0): *"Instructs the port driver to report a device descriptor, an adapter descriptor or a unique hardware device ID (DUID)."* The code sets `PropertyId = StorageAccessAlignmentProperty` (= 6) and `QueryType = PropertyStandardQuery` (= 0) — both constants verified in the crate source (`System/Ioctl/mod.rs:7006, 4125`) as free constants, matching the raw.rs:161-162 comment.

- **Input size (check e):** windows 0.62.2 layout (`System/Ioctl/mod.rs:6279-6290`): `PropertyId: STORAGE_PROPERTY_ID(i32)` + `QueryType: STORAGE_QUERY_TYPE(i32)` + `AdditionalParameters: [u8; 1]` → `repr(C)` size **12** (9 bytes + pad-to-4). Passing `size_of::<STORAGE_PROPERTY_QUERY>()` = 12 is exactly what a C caller passes (`sizeof(STORAGE_PROPERTY_QUERY)` includes the 1-byte `AdditionalParameters` and the same padding); the doc imposes no other input-size requirement. **Correct.**
- **Output size + guard (check e):** output buffer is 256 B; the success path requires `r2 as usize >= size_of::<STORAGE_ACCESS_ALIGNMENT_DESCRIPTOR>()` = **28** (crate source `System/Ioctl/mod.rs:5340-5350`: 7 × `u32`, matching https://learn.microsoft.com/en-us/windows/win32/api/winioctl/ns-winioctl-storage_access_alignment_descriptor — *"BytesPerLogicalSector: The number of bytes in a logical sector of the device."* / *"BytesPerPhysicalSector: The number of bytes in a physical sector of the device."*). The guard is the correct minimum-fit check.
- **Descriptor-first reinterpret (check e):** the output begins with the 8-byte header — STORAGE_DESCRIPTOR_HEADER (https://learn.microsoft.com/en-us/windows/win32/api/winioctl/ns-winioctl-storage_descriptor_header): `Version` (*"Contains the size of this structure, in bytes."*) + `Size` (*"Specifies the total size of the data returned, in bytes. This may include data that follows this structure."*), with the remark *"The data retrieved by IOCTL_STORAGE_QUERY_PROPERTY is reported in the buffer immediately following this structure."* For `StorageAccessAlignmentProperty` the returned structure *is* `STORAGE_ACCESS_ALIGNMENT_DESCRIPTOR`, whose first two members are exactly `Version`/`Size` — i.e. the header and the descriptor coincide at offset 0, so `*(out.as_ptr() as *const STORAGE_ACCESS_ALIGNMENT_DESCRIPTOR)` (raw.rs:185-186) reads the documented layout, guarded by the `r2 >= 28` fit check. The same page also documents that `Version`/`Size` change as members are added — the 28-byte fit check, not a hard-coded version, is the right validity condition; the code does exactly that. **Correct.**

**Error surface:** `ERROR_INSUFFICIENT_BUFFER` (122) / `ERROR_MORE_DATA` (234) per the DeviceIoControl page; `ERROR_NOT_SUPPORTED` (50) is the plausible code when a property is unsupported (constant definition cited from the system-error-codes page; the IOCTL page does not enumerate property-specific codes). **Privilege:** device-dependent; querying an open `\\.\PhysicalDriveN` handle requires the admin-opened handle. **Verdict: OK, minus D2 (the errors are discarded).**

### 3.5 `CloseHandle` — raw.rs:76-78, 258-260

Doc: https://learn.microsoft.com/en-us/windows/win32/api/handleapi/nf-handleapi-closehandle (note: the task prompt's `fileapi/nf-fileapi-closehandle` URL 404s; the function lives in handleapi.h): *"Closes an open object handle."* … *"If the application is running under a debugger, the function will throw an exception if it receives either a handle value that is not valid or a pseudo-handle value. This can happen if you close a handle twice, or if you call CloseHandle on a handle returned by the FindFirstFile function instead of calling the FindClose function."* … *"In general, CloseHandle invalidates the specified object handle, decrements the object's handle count, and performs object retention checks. After the last handle to an object is closed, the object is removed from the system."*

windows 0.62.2 signature (crate source `Foundation/mod.rs:2-5`): `CloseHandle(hobject: HANDLE) -> windows_core::Result<()>`.

**Double-close analysis (check a):** the sector==0 early-return path calls `CloseHandle` (raw.rs:77) and returns `Err` **before** `Self` is constructed, so `Drop` never runs for that handle — exactly one close. `Drop` (raw.rs:255-261) closes exactly once for every constructed `RawDevice`. `enumerate_physical_drives` drops each probe device inside the match arm (one close per probe). `dw-e2e.rs:36-43` and `state.rs:57-60` construct `RawDevice` normally → `Drop` closes. **No path double-closes; no path constructs-then-leaks** except the R8 panic edge (§1). **`DuplicateHandle` is used nowhere in the repo** (repo-wide grep: zero hits; only the audit prompt mentions it). `Drop` ignores the `CloseHandle` result (`let _ =`), which is correct for a destructor — nothing actionable remains (the doc's failure codes are `ERROR_INVALID_HANDLE`-class, i.e. already-invalid handles).

**Verdict: OK.**

### 3.6 `GetDiskFreeSpaceExW` — state.rs:940-951 and 980-993

Doc: https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-getdiskfreespaceexw

- Signature (crate source `Storage/FileSystem/mod.rs:996-1002`): `GetDiskFreeSpaceExW<P0: Param<PCWSTR>>(lpdirectoryname: P0, lpfreebytesavailabletocaller: Option<*mut u64>, lptotalnumberofbytes: Option<*mut u64>, lptotalnumberoffreebytes: Option<*mut u64>) -> windows_core::Result<()>` — the code passes `Some(&mut avail), Some(&mut total), Some(&mut free)` with the **correct positional mapping** (`avail` ← FreeBytesAvailableToCaller, `total` ← TotalNumberOfBytes, `free` ← TotalNumberOfFreeBytes) and returns `free` from `system_free_bytes` ✓. The `Option<*mut u64>` out-params are the doc's optional out-params (*"This parameter can be NULL."* for each); passing `Some` is fine — the Option wraps the pointer, not the value.
- Doc semantics: `lpDirectoryName` — *"A directory on the disk. … This parameter does not have to specify the root directory on a disk. The function accepts any directory on a disk. The calling application must have FILE_LIST_DIRECTORY access rights for this directory."* — both call sites pass a drive root (`"A:\"` style), which is a directory on the disk ✓.
- Quota nuance: `lpFreeBytesAvailableToCaller` — *"If per-user quotas are being used, this value may be less than the total number of free bytes on a disk."*; `lpTotalNumberOfBytes` — *"If per-user quotas are being used, this value may be less than the total number of bytes on a disk. To determine the total number of bytes on a disk or volume, use IOCTL_DISK_GET_LENGTH_INFO."* — for a user-facing free-space display the quota-limited values are arguably the honest ones; if the mount list is ever used for capacity math, switch to the IOCTL (noted for docs/WINDOWS-API.md).
- Return: *"If the function succeeds, the return value is nonzero. If the function fails, the return value is zero (0). To get extended error information, call GetLastError."* — the code checks `.is_ok()` (the windows 0.62.2 wrapper returns `Result<()>`, capturing the failure) and degrades to `None`/`0` — display-only, but the failure is unlogged (I9; the failure *is* detected, unlike `GetLogicalDrives`).
- **Wide-buffer lifetime (check f):** `let wide: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();` is NUL-terminated ✓ and `wide` is alive across the `unsafe` call (used, not moved; dropped at scope end) — no use-after-free ordering. `windows::core::PCWSTR(wide.as_ptr())` constructs the `pub struct PCWSTR(pub *const u16)` (windows-strings 0.4.2, `src/pcwstr.rs:6`) — valid.

**Error surface:** zero return + `GetLastError` (e.g. `ERROR_FILE_NOT_FOUND`-class for nonexistent roots; page does not enumerate codes). **Privilege:** none beyond FILE_LIST_DIRECTORY on the directory. **Verdict: OK** (unlogged degradation noted).

### 3.7 `GetLogicalDrives` — state.rs:967

Doc: https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-getlogicaldrives — *"Retrieves a bitmask representing the currently available disk drives."* … *"If the function succeeds, the return value is a bitmask representing the currently available disk drives. Bit position 0 (the least-significant bit) is drive A, bit position 1 is drive B, bit position 2 is drive C, and so on."* … **"If the function fails, the return value is zero. To get extended error information, call GetLastError."**

windows 0.62.2 signature (crate source `Storage/FileSystem/mod.rs:1313-1316`): `pub unsafe fn GetLogicalDrives() -> u32` — a bare `u32`, so the wrapper cannot capture failure; the code does not check `mask == 0` (D4). The bit loop `for i in 0..26` with `mask & (1 << i)` matches the documented bit order (bit 0 = A) ✓. **Verdict: DEFECT D4 (unchecked failure), logic otherwise correct.**

### 3.8 `explorer` spawn — state.rs:1016-1019

Code: `std::process::Command::new("explorer").arg(path).spawn()` — note the task prompt described an `explorer /select,<path>` invocation; **the actual code passes the bare path** (`open_path` opens the containing folder of what the UI hands it; there is no `/select,` at HEAD).

Rust std doc, https://doc.rust-lang.org/stable/std/process/struct.Command.html#method.arg: *"Note that the argument is not passed through a shell, but given literally to the program. This means that shell syntax like quotes, escaped characters, word splitting, glob patterns, variable substitution, etc. have no effect."* and the Windows caveat: *"On Windows, use caution with untrusted inputs. Most applications use the standard convention for decoding arguments passed to them. These are safe to use with arg. However, some applications such as cmd.exe and .bat files use a non-standard way of decoding arguments. They are therefore vulnerable to malicious input."* — `explorer.exe` is not `cmd.exe`/`.bat`; arg-based spawning is the safe pattern. **No command-injection surface** (there is no shell; the worst a crafted path can do is make explorer parse it as one of explorer's own switches, e.g. a leading `/` — a cosmetic risk, noted for docs/WINDOWS-API.md).

**Exit status:** not awaited and not checked — fire-and-forget. For "open in Explorer" this is acceptable; checking would even be misleading since explorer.exe habitually exits nonzero on success (community knowledge, **UNVERIFIED** on Microsoft Learn — flagged as such, consistent with PLATFORM-DOCS.md's discipline). The spawn error itself is mapped (`map_err` at state.rs:1019) ✓. **Verdict: OK** (document the no-shell property + unwaited child in docs/WINDOWS-API.md).

### 3.9 `to_wide` / `PCWSTR` SAFETY discipline (check g)

- `raw.rs:51-53` — `s.encode_utf16().chain(std::iter::once(0)).collect()` → NUL-terminated ✓; used at raw.rs:57-62 with `PCWSTR::from_raw(wide.as_ptr())`; `from_raw` is `pub const fn` in windows-strings 0.4.2 (not `unsafe` — the surrounding `unsafe` block is conservative, harmless); `wide` outlives the call ✓.
- `state.rs:936` and `state.rs:976` — inline `encode_utf16().chain(once(0))` ✓, both NUL-terminated, both buffers alive across the call ✓ (checked f/g).
- `dw-e2e.rs` passes no wide strings (uses `RawDevice::open` with `&str` → `to_wide` inside).

**Verdict: OK at all three sites.**

---

## 4. Targeted correctness checks a–j (as commissioned)

**(a) HANDLE lifetime.** Every path closed: `CreateFileW` failure → no handle; `sector==0` → `CloseHandle` then `Err` before construction (raw.rs:74-80) — exactly one close; `Drop` (raw.rs:255-261) — one close per constructed device; `enumerate_physical_drives` — probe devices dropped in-arm (one close each); `dw-e2e.rs`/ipc hold devices open by design (registered devices, bounded by device count). **No double-close anywhere.** **No `DuplicateHandle` usage anywhere** — confirmed by repo-wide search. Sole leak edge: R8 (`AlignedBuf::new` assert panic between open and construction — pathological non-power-of-two `BytesPerSector` only).

**(b) GetLastError discipline.** Immediate-capture sites ✓: `CreateFileW` (raw.rs:71), `SetFilePointerEx` (raw.rs:110-114), `ReadFile` (raw.rs:123-125) — each maps the windows error (which wraps the thread error at call time) into `Error::Io` with the call + offset context before any subsequent call. Catalog of dropped error context:
1. `query_geometry` IOCTL 1 fails → `(0, 0)` returned; the error object is discarded; caller converts to `Error::parse("device reported 0-byte sector size", 0)` (raw.rs:73-80) — the real cause (e.g. `ERROR_NOT_SUPPORTED`, `ERROR_ACCESS_DENIED`) is lost (D2).
2. `query_geometry` IOCTL 2 fails → `physical = 0` silently, then `open` quietly falls back `physical → sector` (raw.rs:86) — acceptable degradation, but zero telemetry.
3. `enumerate_physical_drives` → `Err(_)` body dropped; debug-level log without the error string (D3).
4. `GetLogicalDrives` → zero-return unchecked, no GetLastError (D4).
5. `GetDiskFreeSpaceExW` failures → `None`/`0`, unlogged (I9; detected, merely quiet).

**(c) Alignment.** Current handle: `FILE_FLAGS_AND_ATTRIBUTES(0)` (raw.rs:67) — **not** `FILE_FLAG_NO_BUFFERING`; verified. The file-buffering rules (https://learn.microsoft.com/en-us/windows/win32/fileio/file-buffering) apply to the no-buffering flag: *"When opening or creating a file with the CreateFile function, the FILE_FLAG_NO_BUFFERING flag can be specified to disable system caching…"* with the requirements *"File access sizes, including the optional file offset in the OVERLAPPED structure, if specified, must be for a number of bytes that is an integer multiple of the volume sector size."* and *"File access buffer addresses for read and write operations should be physical sector-aligned…"*. While buffered, the current logical-sector clamping is conservative, not required — correct today. **Phase-4 requirement:** clamping must be to the sector size the unbuffered handle enforces, and Microsoft's recommendation is the *physical* sector: *"Most current Windows APIs, such as IOCTL_DISK_GET_DRIVE_GEOMETRY and GetDiskFreeSpace, will return the logical sector size, but the physical sector size can be retrieved through the IOCTL_STORAGE_QUERY_PROPERTY control code, with the relevant information contained in the BytesPerPhysicalSector member in the STORAGE_ACCESS_ALIGNMENT_DESCRIPTOR structure. Microsoft strongly recommends that developers align unbuffered I/O to the physical sector size as reported by the IOCTL_STORAGE_QUERY_PROPERTY control code…"*. Today's loop clamps to `self.sector` (logical) and `AlignedBuf` is built with logical alignment (`raw.rs:87`, `device/mod.rs:108-121`) — **both must change for Phase 4** (R7). Sync `SetFilePointerEx`+`ReadFile` (no `OVERLAPPED`) is the correct discipline for this handle (cited in §3.2/§3.3); the `OVERLAPPED` import is dead-code-only (raw.rs:282-285, `#[allow(dead_code)]` roadmap note).

**(d) DISK_GEOMETRY_EX (windows 0.62.2).** Vendored-source layout verified (see §3.4.1): `{ Geometry: DISK_GEOMETRY, DiskSize: i64, Data: [u8;1] }`, size 40; `geo.DiskSize` / `geo.Geometry.BytesPerSector` are the correct field paths; compile evidence: check-windows.sh + windows-latest CI (worklog: ci 46484026284, e2e 46484026532 compile the workspace on windows-latest; device-e2e 46498702569 ran this code on a real device). Partition-info truncation at `sizeof` is by-design-but-undocumented-guarantee (R6, §3.4.1). `DiskSize` reliability is documented without caveat; recommend a plausibility check (see fixes).

**(e) IOCTL_STORAGE_QUERY_PROPERTY.** `nInBufferSize = size_of::<STORAGE_PROPERTY_QUERY>()` = **12** (4+4+1 → repr(C) pad to 4) — byte-identical to a C caller's `sizeof`, and the struct page documents `AdditionalParameters[1]` as part of the structure (*"Contains an array of bytes that can be used to retrieve additional parameters for specific queries."*), so 12 is correct, not 9. 256-byte output + `r2 >= 28` guard: correct minimum-fit check. Descriptor-first-in-buffer: correct per the IOCTL remarks + the header/descriptor `Version`,`Size` coincidence (§3.4.2). **Verdict: OK** (error swallowing → D2).

**(f) GetLogicalDrives / GetDiskFreeSpaceExW.** `GetLogicalDrives`: 0 = failure **unchecked** (D4). `GetDiskFreeSpaceExW`: out-params are `Option<*mut u64>` in windows 0.62.2 and the code's `Some(&mut u64)` usage is the documented optional-out-param pattern; positional mapping verified correct (§3.6). Wide buffer: NUL-terminated, alive across the call — no use-after-free ordering at any site.

**(g) to_wide + PCWSTR::from_raw.** NUL-termination at every call site verified (§3.9).

**(h) Share mode + admin + churn.** `GENERIC_READ` only + `FILE_SHARE_READ|FILE_SHARE_WRITE` on `\\.\PhysicalDriveN` while volumes are mounted: correct per the CreateFileW conflict rule and the volume-share requirement quoted in §3.1 (for physical drives the doc mandates admin + OPEN_EXISTING; the R|W share is the standard recipe that avoids `ERROR_SHARING_VIOLATION` against the OS's own opens — the doc's dwShareMode entries + the conflict sentence are the citation). Admin requirement: cited verbatim (*"The caller must have administrative privileges."*). **Churn:** each `enumerate_physical_drives()` pass opens `\\.\PhysicalDrive0..=31` (32 `CreateFileW` + 64 IOCTL attempts + up to 32 closes), all 32 typically failing with `ERROR_ACCESS_DENIED` on non-admin runs, then the ipc layer *re-opens* each found device (`state.rs:57-60`) — real Phase-4 churn evidence (cache descriptors per enumeration, or move to a proper enumeration API).

**(i) explorer spawn.** Arg-based, no shell — injection-safe per the Rust std doc (§3.8); exit status deliberately not awaited (fire-and-forget, spawn errors mapped). Note the actual code has **no** `/select,` — if the UI wants "reveal file", that switch must be added (with the same no-shell argument discipline).

**(j) i64::try_from(offset).** Fails only for offsets ≥ 2^63 bytes (≈ 9.22 EB) — unreachable for storage; error mapped cleanly (raw.rs:105-106). Fine.

---

## 5. D1 deep-dive — the `read_at` scratch-loop defect (CRITICAL)

**Where:** `raw.rs:202-242`. **Blast radius:** every `RawDevice::read_at` whose sector-rounded span exceeds the 1 MiB scratch buffer (`AlignedBuf::new(1024 * 1024, sector)`, raw.rs:87):
- `recover/mod.rs:115-120` — `want = run.clusters * cs` single read per data run → **recovery of any file with a contiguous run > 1 MiB is broken** (12 MB `film.mp4`, 8 MB `talk.mp4`, 5 MB `archive.zip`, 4 MB `clip.mp4`, 2 MB fragments in the device-e2e phases; 5 MB `video.mp4` + 1.5 MB `archive.zip` in the selfcheck seed image).
- `ntfs/bitmap.rs:51-53` — `$Bitmap` loaded per run; a bitmap run > 1 MiB (volume ≳ 33 GiB at 4 KiB clusters) is corrupted/errors → used-space and deleted-confidence grading degrade.
- MFT record reads (1 KiB), boot/partition probes (512 B) are single-chunk and unaffected — which is why scans pass on the e2e VHDs and why Linux never sees it (`ImageDevice` bypasses the loop entirely).

**Root cause:** `done` is seeded with the leading slack (`offset - start`) *and* incremented by the full chunk size each iteration, so from the second chunk onward `from = done.min(chunk) == chunk`, `n` collapses to 0, and `out_start`/`remaining` are computed from the inflated `done` — since `start+pos+done` grows ~2× faster than `end`, debug builds hit the `end - (start + pos + done)` u64 underflow and **panic**, release builds wrap and then either trip the `aligned copy overrun` guard (bogus error) or — when the final `out_start + n` lands exactly at `buf.len()` (observed at exactly 2 MiB, sector-aligned) — pass silently with the tail of the caller's buffer untouched.

**Evidence (verbatim code, Win32 stubbed, compiled outside the repo, debug + release):**

| read (offset, len) | debug profile | release profile |
|---|---|---|
| spans fitting one scratch chunk (≤ 1 MiB, e.g. 4096/1 KiB, 100/1000, 0/1 MiB) | ok, all bytes correct | ok, all bytes correct |
| any span > 1 MiB **except** exactly 2 MiB (tested: 612/1 MiB, 0/1.5 MB, 0/2.5 MB, 0/3–16 MiB, 12 MB, 8 MB, 0/1 MiB+100) | **panic: "attempt to subtract with overflow" at raw.rs:231 (`remaining`)** — the inflation of `done` eventually drives `start+pos+done` past `end` | **ERR `aligned copy overrun`** (bogus error; only the first 1 MiB was ever delivered) |
| 0, exactly 2 MiB | **ok — second MiB silently untouched (zeros)** | **ok — second MiB silently untouched (zeros)** |

**CI consequence:** the device-e2e workflow cannot pass at HEAD — `selfcheck.ps1` recovers the seed image's 1.5 MB and 5 MB single-run files through `\\.\` (dw-e2e.rs:40-41 routes `\\.\`-prefixed paths to `RawDevice`), and `phase1/2` recover the 12 MB/8 MB files; each must fail with `aligned copy overrun` → non-zero exit → workflow throws. The only recorded device-e2e run (46498702569, cited in 2cfb940) predates this check and failed at phase-1 `plan` (the seek bug); **no post-2cfb940 device-e2e result is recorded in the worklog, and the worklog.md:128 "device-e2e CI … green" statement is not backed by any recorded post-fix run** (it cites 46498702569, which failed).

**Fix sketch (for the production plan, not applied here):** compute per-iteration absolute positions instead of the `done` accumulator — e.g. `let skip = offset.saturating_sub(start + pos).min(chunk); let n = end.saturating_sub(start + pos + skip).min(chunk - skip); let out_start = (start + pos + skip - offset) as usize;` — and make the chunking algorithm Linux-testable (extract it or fake `aligned_read`) so a regression test can cover the > 1 MiB span against `ImageDevice` semantics; then re-run device-e2e (selfcheck + phases) as the gate.

---

## 6. Windows API inventory — seed for docs/WINDOWS-API.md

| API | Used at (file:line) | Contract | Error surface (documented, notable) | Privilege | Verified against | Verdict |
|---|---|---|---|---|---|---|
| `CreateFileW` | `device/raw.rs:61` (also via `dw-e2e.rs:41`, `state.rs:59`) | Open device `\\.\PhysicalDriveN` / `\\.\Volume{GUID}`; `GENERIC_READ` only (0x80000000); share `READ\|WRITE`; `OPEN_EXISTING`; flags 0; returns handle, `INVALID_HANDLE_VALUE` on failure (wrapper maps to `Result`) | `ERROR_ACCESS_DENIED` (5, admin), `ERROR_SHARING_VIOLATION` (32), `ERROR_FILE_NOT_FOUND` (2, absent drive) | **Administrator** (DASD) | learn.microsoft.com/…/fileapi/nf-fileapi-createfilew (+ naming-a-file) | **OK** (error swallowed → D3) |
| `SetFilePointerEx` | `device/raw.rs:110` | Absolute seek (`FILE_BEGIN`, i64 distance, no new-pointer out) before every read; sync handle | zero-return + `GetLastError` (e.g. `ERROR_NEGATIVE_SEEK`-class) | — (handle) | …/fileapi/nf-fileapi-setfilepointerex | **OK** |
| `ReadFile` | `device/raw.rs:119` | Synchronous read into slice (`Option<&mut [u8]>` in windows 0.62.2), bytes-read out-param; partial reads possible at device end | `ERROR_HANDLE_EOF` (38), device errors `ERROR_CRC` (23), `ERROR_SECTOR_NOT_FOUND` (27), `ERROR_READ_FAULT` (30) | — (handle) | …/fileapi/nf-fileapi-readfile | **OK** (short read → loud error ✓) |
| `DeviceIoControl` (geometry) | `device/raw.rs:138` | `IOCTL_DISK_GET_DRIVE_GEOMETRY_EX` (458912), NULL/0 input, `DISK_GEOMETRY_EX` out (40 B), `lpBytesReturned` required (non-overlapped) | `ERROR_INSUFFICIENT_BUFFER` (122), `ERROR_MORE_DATA` (234), `ERROR_ACCESS_DENIED` | handle (admin-opened) | …/ioapiset/nf-ioapiset-deviceiocontrol + …/winioctl/ni-winioctl-ioctl_disk_get_drive_geometry_ex + ns-winioctl-disk_geometry_ex | **RISK R6** (buffer = sizeof on variable-length struct; error discarded → D2) |
| `DeviceIoControl` (storage query) | `device/raw.rs:171` | `IOCTL_STORAGE_QUERY_PROPERTY` (2954240), input `STORAGE_PROPERTY_QUERY` (12 B: PropertyId=6, QueryType=0), output 256 B → `STORAGE_ACCESS_ALIGNMENT_DESCRIPTOR` (28 B) | `ERROR_INSUFFICIENT_BUFFER` (122), `ERROR_MORE_DATA` (234), `ERROR_NOT_SUPPORTED` (50) | handle (admin-opened) | …/ioapiset/nf-ioapiset-deviceiocontrol + ni-winioctl-ioctl_storage_query_property + ns-winioctl-storage_property_query + ns-winioctl-storage_access_alignment_descriptor + ns-winioctl-storage_descriptor_header | **OK** (error discarded → D2) |
| `CloseHandle` | `device/raw.rs:77` (early return), `raw.rs:259` (`Drop`) | Close kernel handle exactly once per handle; ignored result in `Drop` | `ERROR_INVALID_HANDLE` (6-class); double-close raises under debugger | — | …/handleapi/nf-handleapi-closehandle | **OK** (no double-close; no `DuplicateHandle` anywhere) |
| `GetDiskFreeSpaceExW` | `ipc/state.rs:941`, `ipc/state.rs:981` | Free/total bytes for a directory (drive roots passed); all three out-params optional pointers; windows 0.62.2 `Option<*mut u64>` | zero-return + `GetLastError` | FILE_LIST_DIRECTORY on the directory | …/fileapi/nf-fileapi-getdiskfreespaceexw | **OK** (failure → None/0, unlogged; quota nuance for totals) |
| `GetLogicalDrives` | `ipc/state.rs:967` | Bitmask of drive letters; bit 0 = A; **0 = failure** | zero-return + `GetLastError` | — | …/fileapi/nf-fileapi-getlogicaldrives | **DEFECT D4** (zero-return unchecked) |
| `explorer` via `std::process::Command` (`CreateProcessW` under std) | `ipc/state.rs:1016` | Open path with the shell; single arg, no shell parsing; child not waited | spawn failure mapped; exit status ignored | user | doc.rust-lang.org/stable/std/process/struct.Command.html#method.arg | **OK** (no `/select,` at HEAD — prompt's description differs from code) |

Constants/types verified against the windows 0.62.2 crate source: `GENERIC_READ` = 0x80000000 (`Foundation`), `FILE_SHARE_READ` = 1, `FILE_SHARE_WRITE` = 2, `OPEN_EXISTING` = 3, `FILE_BEGIN` = 0 (`Storage::FileSystem`), `FILE_FLAG_NO_BUFFERING` = 0x02000000 (declared in scope docs, **not used** by the code), `IOCTL_DISK_GET_DRIVE_GEOMETRY_EX` = 458912, `IOCTL_STORAGE_QUERY_PROPERTY` = 2954240, `StorageAccessAlignmentProperty` = 6, `PropertyStandardQuery` = 0 (`System::Ioctl`), `DISK_GEOMETRY_EX` = 40 B, `STORAGE_PROPERTY_QUERY` = 12 B, `STORAGE_ACCESS_ALIGNMENT_DESCRIPTOR` = 28 B, `OVERLAPPED` (imported for the dead-code roadmap note only). Manifests: core + check-windows.sh scratch declare `Win32_Storage_FileSystem, Win32_System_IO, Win32_System_Ioctl, Win32_System_Threading, Win32_Foundation, Win32_Security` (Threading unused → D5; `Win32_Security` **is** required by `CreateFileW`'s `SECURITY_ATTRIBUTES` parameter type — confirmed in the vendored signature); ipc declares `Win32_Storage_FileSystem, Win32_System_Ioctl, Win32_Foundation` (Ioctl/Foundation unused → D5). `Cargo.lock` pins `windows 0.62.2`.

**Windows-only paths not (yet) used by the product, kept out of scope:** overlapped I/O, `DuplicateHandle`, `WaitForSingleObjects`-family — all absent from product code (verified).

---

## 7. PowerShell device-e2e (skim — API-adjacent contracts only)

The harness (`crates/diskwizard-testkit/windows-e2e/*.ps1`) drives a **diskpart VHD lifecycle**: `common.ps1` writes a generated diskpart script (`create vdisk file=… type=fixed maximum=…` / `attach vdisk` / `detach vdisk`) and locates the attached disk by `Get-Disk -BusType 'File Backed Virtual'` (disk number may differ across re-attaches — handled in phase2). Two API-adjacent contracts: (1) phase2 corrupts an MFT record **through the detached VHD file at `partition_offset + mft_offset + record*record_size`**, relying on fixed VHDs storing disk bytes linearly from file offset 0 — test-only assumption, valid for `type=fixed` diskpart VHDs and exercised successfully on run 46498702569's phase-1 (plan ran; corruption phase is phase 2); (2) `selfcheck.ps1` opens the seeded image as `\\.\C:\…\image.raw` — a device-namespace file handle (the naming-a-file doc's `\\.\` rule) routed through `RawDevice`, which additionally means the geometry IOCTLs are exercised on a volume-stack file handle. Deletions use real filesystem APIs (`Remove-Item`, VB `FileIO`), not Win32 audit scope. The harness is correct for its purpose; its recovery expectations are exactly what catches D1 the next time the workflow runs.

---

## 8. Prioritized fix list (for the production plan — not applied in this audit)

1. **D1 (CRITICAL):** rewrite the `read_at` chunk bookkeeping with per-iteration absolute positions (fix sketch in §5); add a Linux-visible regression test for spans > 1 MiB and for unaligned head/tail (extract the algorithm or stub `aligned_read`); re-run device-e2e (selfcheck + phases 1–3) as the acceptance gate — it cannot pass before this fix.
2. **D2:** make `query_geometry` return `Result<(u64, u32, u32), windows::core::Error>` (or carry `tracing::warn!` with the error body); stop degrading IOCTL failures into the misleading "device reported 0-byte sector size" parse error.
3. **D3:** log the actual error in `enumerate_physical_drives` (`tracing::debug!(path, error = %e, …)` at `warn!` for `ERROR_ACCESS_DENIED`-class), and surface an explicit "elevation required" signal to the UI when all probes fail with access-denied (the docs-mandated admin requirement is today invisible).
4. **D4:** check `GetLogicalDrives() == 0` → treat as failure (log; empty list), per the doc's zero-return rule.
5. **D5:** prune `Win32_System_Threading` from core (and the scratch manifest), prune `Win32_System_Ioctl`/`Win32_Foundation` from ipc or implement the comment's "per-disk device numbers"; fix the comment.
6. **R6:** enlarge the geometry output buffer (e.g. `sizeof(DISK_GEOMETRY_EX) + 1 KiB`) or validate `returned >= 40` and plausibility (`DiskSize > 0`, `BytesPerSector` a power of two in 512..65536) before trusting it.
7. **R7 (Phase 4 gate):** when `FILE_FLAG_NO_BUFFERING` lands: clamp transfers to the **physical** sector, build `AlignedBuf` with physical-sector (or page) alignment for buffer **addresses**, and re-measure on-device — cite the file-buffering page in docs/WINDOWS-API.md.
8. **R8:** validate `sector` is a power of two (and plausible) *before* `CreateFileW`/`AlignedBuf::new` so the pathological case returns an error instead of panicking with an open handle.
9. **Hygiene:** regenerate or delete the stale `raw.rs` copy embedded in `scripts/dev/gen-core-a.sh`; record the post-fix device-e2e run IDs in worklog.md (the "green" claim at worklog.md:128 currently cites a failed run).

---

*Audit produced by reading source against live-fetched Microsoft Learn pages (2026-12-01), the published windows 0.62.2 crate source, recorded CI evidence, and an out-of-repo verbatim-code simulation for D1. No product code was changed during this audit.*

---

## Addendum at b005eec (post-audit delta, 2026-12-01)

After the audit's base (f2df3d5) the concurrent session landed 845139c/6bce36c, adding one new Windows call inside `raw.rs` that the audit had not covered. Covered here before any Phase-2 change to `raw.rs`:

- **`GetFileSizeEx(handle, &mut size)`** in `query_file_fallback` (raw.rs:133-142): used when both geometry IOCTLs fail, so `\\?\`-opened plain files (the Windows self-check path) get a size. Verified against `learn.microsoft.com/windows/win32/api/fileapi/nf-fileapi-getfilesizeex`: **OK** — same handle as `CreateFileW` (doc: "retrieves the file size of the specified file"), `i64` out-param correct, failure checked with `.is_err()`, `size <= 0` rejected (a negative or zero file size is not a usable device size). The 512/512 sector fallback for a seekable file handle is sound (no IOCTL contract applies to plain files). New call added to the §7 inventory below.
- **CI-state note (not a raw.rs defect):** the same era's `state.rs:93` `kind_of(&d.kind)` needless-borrow is a Windows-only clippy failure — see AUDIT-QUALITY/AUDIT-DEAD-CODE companions; the fix lands with this session's Phase 1.
- **Impact on D2:** `query_geometry`'s error-swallowing (audit D2) now ALSO feeds `query_file_fallback`: the fallback triggers on `sector == 0` regardless of *which* IOCTL failed, so the GetLastError cause is still lost for genuinely-failing disk handles. The Phase-2 fix (geometry errors carried as typed context) must preserve the file-fallback distinction.
