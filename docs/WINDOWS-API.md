# DiskWizard — Windows API surface

Every Win32 API the product uses, its contract, its error surface, and its
privilege requirement. New API ⇒ new row, in the same commit
(CONTRIBUTING.md). Sources: Microsoft Learn pages cited per row (fetched and
verified 2026-12-01; the audit's per-call verification trail is in
`docs/audits/AUDIT-WINDOWS-API.md`). Crate: `windows 0.62.2`.

Privilege context: `docs/ADR/0002-privilege-model.md` — the app runs
elevated via a `requireAdministrator` manifest; the device layer is the only
privileged code; access-denied is classified and typed (`device-permission`),
never a silent empty list.

## Alignment and buffering rules (the invariants behind the device layer)

From Microsoft "File buffering"
(learn.microsoft.com/en-us/windows/win32/fileio/file-buffering):

- A **buffered** handle (flags = 0, our current device handle) accepts
  unaligned offsets/lengths; the OS rounds internally. We still keep every
  transfer sector-aligned (`device::clamped_read`) so a future switch to
  unbuffered I/O is a flag change, not a semantics change.
- An **unbuffered** handle (`FILE_FLAG_NO_BUFFERING`) requires offset,
  length, AND buffer-address alignment to the volume's sector size, or the
  read fails. When the performance phase introduces it, transfers clamp to
  the **physical** sector size (from
  `IOCTL_STORAGE_QUERY_PROPERTY`/StorageAccessAlignmentProperty) and buffers
  are `AlignedBuf`-aligned to match.
- Cache coherency: a raw device handle reads the disk **beneath** the volume
  cache. Volume writes must be flushed (`Write-VolumeCache` in the E2E
  harness) before raw-device validation reads them — proven by
  device-e2e run 46524023960 (the "empty MFT" was cache incoherence, not an
  engine bug).

## API inventory

| API | Used at | Contract | Error surface | Privilege | Notes / verdict |
|---|---|---|---|---|---|
| `CreateFileW` | `device/raw.rs` (open `\\.\PhysicalDriveN`) | GENERIC_READ only (engine never writes source media); share `FILE_SHARE_READ \| FILE_SHARE_WRITE` (a read-only scanner must not displace the OS's mounted-volume access); `OPEN_EXISTING`; flags 0 (buffered). | HRESULT (windows 0.62 `Result`) — mapped immediately to `Error::Windows { code, message }`. ERROR_ACCESS_DENIED (0x80070005) classifies as the elevation signature. | **Admin required for `\\.\PhysicalDriveN`** — CreateFileW docs: "The caller must have administrative privileges" for physical drive access. | Verified OK vs docs. Plain-file `\\?\` opens use the same call (self-check path). |
| `SetFilePointerEx` | `device/raw.rs::aligned_read` | Absolute seek (`FILE_BEGIN`) before EVERY `ReadFile` — ReadFile consumes the handle's file pointer and engine access is not sequential. Found on real-device validation (run 46498702569). | HRESULT → `Error::Windows`. | None. | The seek+read pair happens under the device's scratch mutex — the maintaining invariant for the shared file pointer (see `RawDevice` SAFETY note). |
| `ReadFile` | `device/raw.rs::aligned_read` | Synchronous (no OVERLAPPED); slice buffer; full-length read enforced (short reads are errors, never silent zero-fill — the Device trait contract). | HRESULT → `Error::Windows`; short read → `Error::Device`. | None beyond the open. | The >1 MiB scratch-loop bug class is gone: tiling lives in `device::clamped_read`, platform-independent and unit-tested on every platform (regression: spans > scratch, exact multiples, unaligned heads/tails). |
| `DeviceIoControl` (x2) | `device/raw.rs::query_geometry` | `IOCTL_DISK_GET_DRIVE_GEOMETRY_EX` into a buffer sized `sizeof(DISK_GEOMETRY_EX) + 1 KiB` (the struct embeds a variable-length partition-info tail); `IOCTL_STORAGE_QUERY_PROPERTY` with `STORAGE_PROPERTY_QUERY { PropertyId: StorageAccessAlignmentProperty, QueryType: PropertyStandardQuery }`, `nInBufferSize = sizeof(STORAGE_PROPERTY_QUERY)` (12 = 9 bytes + C padding; verified against windows 0.62.2 field layout), 256-byte output. | Both failures now carry their HRESULT into `Error::Windows` (audit D2: previously degraded to a misleading "0-byte sector size" parse error); `lpBytesReturned` checked ≥ struct size before reinterpret; the physical-sector query failing is survivable (falls back to logical) but logged with its code. | Requires a disk/volume handle (admin for physical drives). | Verified OK vs docs + windows crate source. |
| `GetFileSizeEx` | `device/raw.rs::query_file_fallback` | Same handle; `i64` out-param; used when both geometry IOCTLs fail — plain files opened through `\\?\` do not answer the IOCTLs. `size <= 0` rejected. | HRESULT → `Error::Windows` (the fallback's own failure surfaces; never a swallowed cause). | None. | Verified OK vs docs. |
| `CloseHandle` | `device/raw.rs` (`Drop` + two early-return paths in `open`) | Exactly-once close: single owner (`Drop`), early-error paths close before the handle is stored. | Ignored (`let _ =`) — nothing to do after close; no diagnostic value on close failure. | None. | No double-close path (audited); no `DuplicateHandle` anywhere in the product. |
| `GetDiskFreeSpaceExW` | `ipc/state.rs::system_free_bytes` | Optional out-pointers (all `Some`); volume free bytes for a path. | Failure → `None` (honest unknown). | None. | `lpFreeBytesAvailableToCaller` is quota-limited per the docs; the volume's free bytes are used — recovery does not run under a quota. |
| `GetLogicalDrives` | `ipc/state.rs::list_mount_points` | No arguments; returns a bitmask (bit 0 = A:). **Zero = failure** (docs), not "no drives" — checked and logged (audit D4: was unchecked, a failure silently rendered as an empty mount-point list). | Zero return → logged warn + empty list (honest). | None. | |
| `explorer` spawn | `ipc/state.rs::open_path` | `std::process::Command` with ARGV (no shell) — no command-injection surface by construction (Rust std docs: args are passed to the OS, not a shell). | Spawn failure → `IpcError`. Exit status deliberately not awaited (fire-and-reveal). | None. | |

## Constants this layer depends on

| Constant | Value | Source |
|---|---|---|
| `ACCESS_DENIED_HRESULT` | `0x8007_0005` | `HRESULT_FROM_WIN32(ERROR_ACCESS_DENIED)`; ERROR_ACCESS_DENIED = winerror.h line 5; HRESULT encoding per learn.microsoft.com/windows/win32/seccrypto/common-hresult-values |
| `PHYSICAL_DRIVE_PROBE_COUNT` | 32 | The `\\.\PhysicalDriveN` namespace per the CreateFileW documentation; covers every realistic Windows system |
| `SCRATCH_TRANSFER_BYTES` | 1 MiB | Engine choice: bounded scratch for clamped reads (documented trade-off, not an external constant) |
| Sector plausibility bounds | 512..=65536, power of two | BytesPerSector field contract of `DISK_GEOMETRY`/`BOOT` sector semantics |

## Deliberately NOT used (and why)

- `DuplicateHandle` — one owner per handle, no inheritance needs.
- `FILE_FLAG_NO_BUFFERING` / `OVERLAPPED` — deferred to the performance
  phase with on-device measurement (docs/ROADMAP.md; the alignment invariants
  above are already maintained so the switch is contained).
- `WriteFile` on source media — the engine is read-only on sources
  (docs/ROADMAP.md repair write path is scoped separately).
- Volume handles (`\\.\Volume{GUID}`) — partition entries over the physical
  drive cover the product's needs; the doc's volume-handle rules
  (share-mode + access specifics) apply if they are introduced.

## Verification trail

- Per-call verification against Microsoft Learn (2026-12-01) with verdicts:
  `docs/audits/AUDIT-WINDOWS-API.md` (including the addendum covering
  `GetFileSizeEx`).
- The cfg(windows) surface is checked + clippy'd for
  `x86_64-pc-windows-msvc` before every push
  (`scripts/dev/check-windows.sh`) — Linux clippy cannot see it.
- Real-device proof: every `device-e2e.yml` run (real VHDs, seeded +
  deleted through the real filesystem, byte-verified recovery).

## SMART subsystem (2026-12-02, worklog/SMART-PLAN.md)

| API | Contract | Min OS | Error surface | Privilege |
|---|---|---|---|---|
| SMART APIs (smart/win.rs) — fetched & verified 2026-12-02, citations in worklog/REF-NVME-LOG.md / REF-ATA-SMART.md / REF-RUST-CRATES.md ||||
| IOCTL_STORAGE_QUERY_PROPERTY (StorageDeviceProtocolSpecificProperty, NVMeDataTypeLogPage) | NVMe SMART/health log page (512B) | Windows 10+ | Error::Windows w/ HRESULT | admin (handle) |
| SMART_RCV_DRIVE_DATA (0x0007C088) | ATA SMART READ DATA (0xD0) attribute table | documented IDE/ATA path | driver status + HRESULT | admin (handle) |
| IOCTL_ATA_PASS_THROUGH (+ATA_PASS_THROUGH_EX struct) | USB/SAT ATA passthrough fallback | Win2k+ per docs | HRESULT | no-admin documented; read/write access |
| IOCTL_STORAGE_GET_DEVICE_NUMBER | WMI correlation key (DeviceNumber) | XP+ | HRESULT | admin (handle) |
| STORAGE_DEVICE_DESCRIPTOR (StorageDeviceProperty) | vendor/product/revision identity | XP+ | HRESULT | admin (handle) |
| WMI root\Microsoft\Windows\Storage (MSFT_PhysicalDisk / MSFT_Disk / MSFT_StorageReliabilityCounter / association classes) | reliability counters + identity | Windows 8+ (namespace floor) | WMIError mapped w/ message | community-reported elevation need (REF-WMI-COUNTERS §4) |
