# DiskWizard Phase-0 — Rust Crate Verification for SMART/Health (Agent E)

**Verification date: 2026-12-02.** All facts below were pulled live on this date from:
the crates.io HTTP API (`/api/v1/crates/wmi`, `/api/v1/crates/wmi/versions`, per-crate),
the actual `.crate` source archives downloaded from `static.crates.io` (`wmi-0.18.4.crate`,
`wmi-0.17.3.crate`, `windows-0.62.2.crate`, `windows-core-0.62.2.crate` — the shipped
generated Rust source is the ground truth for item availability and exact struct shapes),
the docs.rs features page `https://docs.rs/crate/windows/0.62.2/features` (HTTP 200,
feature names confirmed present), and the official docs mirror
`https://microsoft.github.io/windows-docs-rs/doc/...` (HTTP 200 on every page probed).

**Important docs-hosting fact (re-confirmed):** docs.rs builds the `windows` crate with
**default features only** (`default = ["std"]`), so all `Win32::*` module pages on docs.rs
return **404** (verified: `https://docs.rs/windows/0.62.2/windows/Win32/System/Ioctl/index.html`
→ 404). That is a hosting artifact, not missing coverage. The canonical item URLs are on the
mirror `https://microsoft.github.io/windows-docs-rs/doc/windows/...`, which currently tracks
**0.62.2** (version string found in the mirror's index page). Item/shape verification in this
document comes from the shipped 0.62.2 source itself, which is authoritative.

Raw evidence preserved under `/home/z/my-project/scripts/agentE/` (crate archives, extracted
source, JSON API responses, fetched HTML pages).

Repo context (verified by reading the repo): workspace pins `windows = "0.62.2"` with
features `Win32_Storage_FileSystem, Win32_System_IO, Win32_System_Ioctl, Win32_Foundation,
Win32_Security` in `crates/diskwizard-core/Cargo.toml` and `Win32_Storage_FileSystem` in
`crates/diskwizard-ipc/Cargo.toml` (both `[target.'cfg(windows)'.dependencies]`); serde
1.0.229 workspace-wide; rust-toolchain.toml pins 1.100.1; Cargo.lock already contains
windows 0.62.2 + windows-core 0.62.2, chrono 0.4.45, time 0.3.55, log 0.4.35, thiserror
1.0.69 + 2.0.21, serde 1.0.229 (no `futures` yet).

---

## (a) windows 0.62.2 — verified feature list

Crate: `windows` 0.62.2, license **MIT OR Apache-2.0**, `rust-version = "1.82"`, edition 2021
(verified from its Cargo.toml in the shipped archive). Dependencies: `windows-core 0.62.2`,
`windows-collections 0.3.2`, `windows-future 0.3.2`, `windows-numerics 0.3.1` (all
`default-features = false`). `default = ["std"]`.

Feature names verified present in the feature map (crate Cargo.toml lines cited + each
confirmed on `https://docs.rs/crate/windows/0.62.2/features`):

| Cargo feature | Cargo.toml line | Needed for (verified items) | Status in repo today |
|---|---|---|---|
| `Win32_Storage_FileSystem` | 542 | `CreateFileW`, `GetLogicalDrives`, `GetDiskFreeSpaceExW`, `GetVolumeInformationByHandleW`, `GetFileSizeEx`, `ReadFile`, `SetFilePointerEx`, `STORAGE_BUS_TYPE` + `BusType*` consts | **already enabled** (core + ipc) |
| `Win32_System_IO` | 605 | `DeviceIoControl`, `OVERLAPPED`, `GetOverlappedResult` | **already enabled** (core) |
| `Win32_System_Ioctl` | 607 | all `IOCTL_*`/storage-query/SMART structs below | **already enabled** (core) |
| `Win32_Foundation` | 416 | `CloseHandle`, `HANDLE`, `GENERIC_READ` (`CloseHandle` lives here, NOT in FileSystem) | **already enabled** (core) |
| `Win32_Security` | 509 | `SECURITY_ATTRIBUTES` (CreateFileW param) | **already enabled** (core) |
| `Win32_Storage_Nvme` | 548 | `NVME_HEALTH_INFO_LOG` (+ all other NVMe structs) | **NEW — required for NVMe health** |
| `Win32_Storage_IscsiDisc` | 546 | `ATA_PASS_THROUGH_EX`, `ATA_PASS_THROUGH_EX32`, `ATA_PASS_THROUGH_DIRECT(_32)`, `IOCTL_ATA_PASS_THROUGH`, `IOCTL_ATA_PASS_THROUGH_DIRECT`, `ATA_FLAGS_*` | **NEW — required for ATA passthrough** |
| `Win32_System_Com` | 568 | `CoInitializeEx`, `CoCreateInstance`, `CoInitializeSecurity`, `CoSetProxyBlanket`, `CoIncrementMTAUsage` | NEW — only for raw-WMI path |
| `Win32_System_Wmi` | 680 | `IWbemLocator`, `IWbemServices`, `IWbemContext`, `IEnumWbemClassObject`, `IWbemClassObject`, `WbemLocator` CLSID, `WBEM_*` flags | NEW — only for raw-WMI path |
| `Win32_System_Ole` | 619 | required (with Com+Variant) to unlock 129 cfg-gated items in the Wmi module incl. `IWbemClassObject::Get(PWSTR, ..., *mut VARIANT, ...)` | NEW — only for raw-WMI path |
| `Win32_System_Variant` | 657 | `VARIANT` type for manual unpacking (same triple-cfg) | NEW — only for raw-WMI path |
| `Win32_System_Rpc` | 635 | `RPC_C_AUTHN_LEVEL` etc. for `CoSetProxyBlanket` security levels | NEW — only for raw-WMI path |

Note: `Win32_Storage_Vhd` (line 546 area, confirmed on features page) gates
`STORAGE_QUERY_DEPENDENT_VOLUME_RESPONSE`/`_LEV1_ENTRY`/`_LEV2_ENTRY` — irrelevant for SMART
but documented so nobody is surprised by the cfg.

`windows` core traits needed for the raw-WMI path (verified in windows-core 0.62.2 source):
`windows_core::Interface` (unsafe trait, `src/interface.rs:14`), `windows_core::Param`
(`src/param.rs:8`), `windows_core::CanInto<T>` (`src/imp/can_into.rs:1`).
**`CanTryInto` does NOT exist in windows-core 0.62.2** (grepped the whole shipped source).
The wmi crate itself only needs `windows_core::Result`, `BSTR`, and the interface types via
the `windows` re-export — verified from its source.

## (b) Item availability table (all verified in the shipped 0.62.2 source)

Mirror URL prefix: `https://microsoft.github.io/windows-docs-rs/doc/windows/` (docs.rs 404s
for all Win32 pages of this crate — see header note).

| Item (exact Rust name) | Module | Feature | Present | URL (mirror path) |
|---|---|---|---|---|
| `NVME_HEALTH_INFO_LOG` | `Win32::Storage::Nvme` | `Win32_Storage_Nvme` | YES (struct, Nvme/mod.rs:2632) | `Win32/Storage/Nvme/struct.NVME_HEALTH_INFO_LOG.html` (HTTP 200) |
| `STORAGE_PROPERTY_QUERY` | `Win32::System::Ioctl` | `Win32_System_Ioctl` | YES (Ioctl/mod.rs:6281) | `Win32/System/Ioctl/struct.STORAGE_PROPERTY_QUERY.html` (HTTP 200) |
| `STORAGE_PROTOCOL_SPECIFIC_DATA` | `Win32::System::Ioctl` | `Win32_System_Ioctl` | YES (10 fields, incl. `ProtocolDataRequestSubValue2/3/4`) | `Win32/System/Ioctl/struct.STORAGE_PROTOCOL_SPECIFIC_DATA.html` (HTTP 200) |
| `STORAGE_PROTOCOL_NVME_DATA_TYPE` | `Win32::System::Ioctl` | `Win32_System_Ioctl` | YES (newtype i32); consts `NVMeDataTypeUnknown(0)/Identify(1)/LogPage(2)/Feature(3)` | `Win32/System/Ioctl/struct.STORAGE_PROTOCOL_NVME_DATA_TYPE.html` |
| `STORAGE_PROPERTY_ID` | `Win32::System::Ioctl` | `Win32_System_Ioctl` | YES (newtype i32); `StorageDeviceProperty(0)`, `StorageAdapterProtocolSpecificProperty(49)`, **`StorageDeviceProtocolSpecificProperty(50)`** | `Win32/System/Ioctl/struct.STORAGE_PROPERTY_ID.html` |
| `STORAGE_PROTOCOL_TYPE` | `Win32::System::Ioctl` | `Win32_System_Ioctl` | YES (newtype i32, mod.rs:6419); `ProtocolTypeScsi(1)/Ata(2)/Nvme(3)` | `Win32/System/Ioctl/struct.STORAGE_PROTOCOL_TYPE.html` |
| `STORAGE_QUERY_DEPENDENT_VOLUME` | `Win32::System::Ioctl` | `Win32_System_Ioctl` (+`Win32_Storage_Vhd` for RESPONSE) | **SPLIT — no single struct.** Family: `STORAGE_QUERY_DEPENDENT_VOLUME_REQUEST {RequestLevel: u32, RequestFlags: u32}` (plain struct) + `STORAGE_QUERY_DEPENDENT_VOLUME_RESPONSE {ResponseLevel, NumberEntries, Anonymous: union}` (mod.rs:6426–6475) | `Win32/System/Ioctl/index.html` (search STORAGE_QUERY_DEPENDENT_VOLUME) |
| `IOCTL_STORAGE_QUERY_PROPERTY` | `Win32::System::Ioctl` | `Win32_System_Ioctl` | YES (const u32; already used by repo) | `Win32/System/Ioctl/constant.IOCTL_STORAGE_QUERY_PROPERTY.html` |
| `SMART_RCV_DRIVE_DATA` | `Win32::System::Ioctl` | `Win32_System_Ioctl` | YES (const u32 = 508040; also `SMART_RCV_DRIVE_DATA_EX`=458892, `SMART_SEND_DRIVE_COMMAND`=508036, `SMART_GET_VERSION`=475264) | `Win32/System/Ioctl/constant.SMART_RCV_DRIVE_DATA.html` |
| `SENDCMDINPARAMS` | `Win32::System::Ioctl` | `Win32_System_Ioctl` | YES: `{cBufferSize: u32, irDriveRegs: IDEREGS, bDriveNumber: u8, bReserved: [u8;3], dwReserved: [u32;4], bBuffer: [u8;1]}` | `Win32/System/Ioctl/struct.SENDCMDINPARAMS.html` |
| `SENDCMDOUTPARAMS` | `Win32::System::Ioctl` | `Win32_System_Ioctl` | YES: `{cBufferSize: u32, DriverStatus: DRIVERSTATUS, bBuffer: [u8;1]}` | `Win32/System/Ioctl/struct.SENDCMDOUTPARAMS.html` |
| `IDEREGS` | `Win32::System::Ioctl` | `Win32_System_Ioctl` | YES: 8× `u8` reg fields (bFeaturesReg…bReserved) | `Win32/System/Ioctl/struct.IDEREGS.html` |
| `DRIVERSTATUS` | `Win32::System::Ioctl` | `Win32_System_Ioctl` | YES: `{bDriverError: u8, bIDEError: u8, bReserved: [u8;2], dwReserved: [u32;2]}` | `Win32/System/Ioctl/struct.DRIVERSTATUS.html` |
| `ATA_PASS_THROUGH_EX` | **`Win32::Storage::IscsiDisc`** (NOT Ioctl) | `Win32_Storage_IscsiDisc` | YES (IscsiDisc/mod.rs:584): `{Length: u16, AtaFlags: u16, PathId/TargetId/Lun/ReservedAsUchar: u8, DataTransferLength: u32, TimeOutValue: u32, ReservedAsUlong: u32, DataBufferOffset: usize, PreviousTaskFile: [u8;8], CurrentTaskFile: [u8;8]}`; also `ATA_PASS_THROUGH_EX32` (32-bit offsets, cfg-gated aarch64/arm64ec/x86_64) and `ATA_PASS_THROUGH_DIRECT(_32)` | `Win32/Storage/IscsiDisc/struct.ATA_PASS_THROUGH_EX.html` (HTTP 200) |
| `IOCTL_ATA_PASS_THROUGH` | `Win32::Storage::IscsiDisc` | `Win32_Storage_IscsiDisc` | YES (const u32 = 315436). **`IOCTL_ATA_PASS_THROUGH_EX` does NOT exist** — the two real consts are `IOCTL_ATA_PASS_THROUGH` and `IOCTL_ATA_PASS_THROUGH_DIRECT` (315440) | `Win32/Storage/IscsiDisc/constant.IOCTL_ATA_PASS_THROUGH.html` |
| `STORAGE_DEVICE_NUMBER` | `Win32::System::Ioctl` | `Win32_System_Ioctl` | YES: `{DeviceType: u32, DeviceNumber: u32, PartitionNumber: u32}` | `Win32/System/Ioctl/struct.STORAGE_DEVICE_NUMBER.html` |
| `IOCTL_STORAGE_GET_DEVICE_NUMBER` | `Win32::System::Ioctl` | `Win32_System_Ioctl` | YES (const u32) | `Win32/System/Ioctl/constant.IOCTL_STORAGE_GET_DEVICE_NUMBER.html` |
| `STORAGE_DEVICE_DESCRIPTOR` | `Win32::System::Ioctl` | `Win32_System_Ioctl` (+`Win32_Storage_FileSystem` for its `Default` impl) | YES: `{Version, Size, DeviceType: u8, …, BusType: super::super::Storage::FileSystem::STORAGE_BUS_TYPE, RawPropertiesLength: u32, RawDeviceProperties: [u8;1]}`. Not yet used by repo code (grep found no usage) | `Win32/System/Ioctl/struct.STORAGE_DEVICE_DESCRIPTOR.html` |
| `STORAGE_BUS_TYPE` + `BusType*` | **`Win32::Storage::FileSystem`** (NOT Ioctl) | `Win32_Storage_FileSystem` | YES (newtype i32, FileSystem/mod.rs:7786); consts `BusTypeAta(3)`, `BusTypeNvme(17)`, `BusTypeSas`, `BusTypeSata`, `BusTypeScsi`, etc. | `Win32/Storage/FileSystem/struct.STORAGE_BUS_TYPE.html` |
| `CreateFileW` | `Win32::Storage::FileSystem` | `Win32_Storage_FileSystem` | YES — `pub unsafe fn CreateFileW<P0>(lpfilename: P0, dwdesiredaccess: u32, dwsharemode: FILE_SHARE_MODE, …) -> windows_core::Result<HANDLE>` | `Win32/Storage/FileSystem/fn.CreateFileW.html` |
| `CloseHandle` | **`Win32::Foundation`** | `Win32_Foundation` | YES — `pub unsafe fn CloseHandle(hobject: HANDLE) -> windows_core::Result<()>` (Foundation/mod.rs:2) | `Win32/Foundation/fn.CloseHandle.html` |
| `GetLogicalDrives` | `Win32::Storage::FileSystem` | `Win32_Storage_FileSystem` | YES — `pub unsafe fn GetLogicalDrives() -> u32` | `Win32/Storage/FileSystem/fn.GetLogicalDrives.html` |
| `GetDiskFreeSpaceExW` | `Win32::Storage::FileSystem` | `Win32_Storage_FileSystem` | YES — `…(lpdirectoryname: P0, Option<*mut u64> ×3) -> windows_core::Result<()>` | `Win32/Storage/FileSystem/fn.GetDiskFreeSpaceExW.html` |
| `GetVolumeInformationByHandleW` | `Win32::Storage::FileSystem` | `Win32_Storage_FileSystem` | YES — `…(hfile: HANDLE, Option<&mut [u16]> ×2, Option<*mut u32> ×3) -> windows_core::Result<()>` | `Win32/Storage/FileSystem/fn.GetVolumeInformationByHandleW.html` |
| `DeviceIoControl` | `Win32::System::IO` | `Win32_System_IO` | YES — `pub unsafe fn DeviceIoControl(hdevice: HANDLE, dwiocontrolcode: u32, Option<*const c_void>, u32, Option<*mut c_void>, u32, Option<*mut u32>, Option<*mut OVERLAPPED>) -> windows_core::Result<()>` | `Win32/System/IO/fn.DeviceIoControl.html` |
| `CoInitializeEx` / `CoCreateInstance` | `Win32::System::Com` | `Win32_System_Com` | YES. `CoInitializeEx(Option<*const c_void>, COINIT) -> HRESULT` (returns raw HRESULT, not Result); `CoCreateInstance<P1, T>(&GUID, P1, CLSCTX) -> windows_core::Result<T>`; also `CoIncrementMTAUsage()`, `CoSetProxyBlanket`, `CoInitializeSecurity` | `Win32/System/Com/fn.CoInitializeEx.html` etc. |
| `IWbemLocator` / `IWbemServices` / `WbemLocator` CLSID | `Win32::System::Wmi` | `Win32_System_Wmi` | YES (Wmi/mod.rs: `impl IWbemLocator` :6987, `impl IWbemServices` :8473, `pub const WbemLocator: GUID` :11843). Raw COM path: `IWbemServices::ExecQuery(&BSTR, &BSTR, WBEM_GENERIC_FLAG_TYPE, P3) -> Result<IEnumWbemClassObject>`; `IEnumWbemClassObject::Next(i32, &mut [Option<IWbemClassObject>], *mut u32) -> HRESULT`; `IWbemClassObject::Get(wszname, i32, *mut VARIANT, …)` **cfg-gated on `all(Win32_System_Com, Win32_System_Ole, Win32_System_Variant)`** (129 such items in the module) | `Win32/System/Wmi/struct.IWbemServices.html` (HTTP 200) |

## (c) The 0.62.2 `STORAGE_PROPERTY_QUERY` exact shape (the churn point)

Verified verbatim from the shipped 0.62.2 source (`src/Windows/Win32/System/Ioctl/mod.rs:6281`),
mirror URL `https://microsoft.github.io/windows-docs-rs/doc/windows/Win32/System/Ioctl/struct.STORAGE_PROPERTY_QUERY.html`:

```rust
#[repr(C)]
pub struct STORAGE_PROPERTY_QUERY {
    pub PropertyId: STORAGE_PROPERTY_ID,     // newtype(i32); use StorageDeviceProtocolSpecificProperty (50)
    pub QueryType: STORAGE_QUERY_TYPE,       // newtype(i32); PropertyStandardQuery (0)
    pub AdditionalParameters: [u8; 1],       // trailing variable-length byte array — NOT a union
}
```

**There is NO union and NO `ProtocolSpecificData` field in 0.62.2.** The struct is a plain
header with a 1-byte trailing array (the classic Win32 variable-length pattern). To issue a
protocol-specific (NVMe/ATA) query you allocate one buffer containing
`STORAGE_PROPERTY_QUERY` immediately followed by `STORAGE_PROTOCOL_SPECIFIC_DATA` (which
itself is followed by any protocol payload), set `PropertyId`/`QueryType` on the header,
populate the `STORAGE_PROTOCOL_SPECIFIC_DATA` after it, and pass the whole buffer to
`DeviceIoControl` with `IOCTL_STORAGE_QUERY_PROPERTY`. The same trailing-array pattern
applies to `STORAGE_PROPERTY_SET`, `SENDCMDINPARAMS.bBuffer`, `SENDCMDOUTPARAMS.bBuffer`,
and `STORAGE_DEVICE_DESCRIPTOR.RawDeviceProperties`.

The "union change" the session prompt alludes to lands on the
`STORAGE_QUERY_DEPENDENT_VOLUME*` **family**, not on `STORAGE_PROPERTY_QUERY`: in 0.62.2
there is no single `STORAGE_QUERY_DEPENDENT_VOLUME` struct; it is split into
`STORAGE_QUERY_DEPENDENT_VOLUME_REQUEST` (plain struct) and
`STORAGE_QUERY_DEPENDENT_VOLUME_RESPONSE`, whose `Anonymous` field is the union
`STORAGE_QUERY_DEPENDENT_VOLUME_RESPONSE_0 { Lev1Depends: [..LEV1_ENTRY; 1], Lev2Depends:
[..LEV2_ENTRY; 1] }` (cfg-gated on `Win32_Storage_Vhd`). What 0.58 or older looked like is
**UNVERIFIED** (not fetched); only the 0.62.2 shape above is verified.

`NVME_HEALTH_INFO_LOG` (feature `Win32_Storage_Nvme`) carries its own small union:
`CriticalWarning: NVME_HEALTH_INFO_LOG_0` = `union { Anonymous: NVME_HEALTH_INFO_LOG_0_0
{ _bitfield: u8 }, AsUchar: u8 }`; the counters (`DataUnitRead`, `PowerOnHours`,
`UnsafeShutdowns`, `MediaErrors`, `ErrorInfoLogEntryCount`, …) are 16-byte little-endian
arrays, `Temperature: [u8; 2]`, `TemperatureSensor1..8: u16`.

## (d) wmi crate — verified facts

- **Latest version: 0.18.4** (published 2026-03-27, not yanked). The session prompt's
  "0.18+" is **real**: 0.18.0 (2025-11-01), 0.18.1 (2026-01-31), 0.18.2 (2026-02-12),
  0.18.3 (2026-02-23), 0.18.4 (2026-03-27). ~7.68M total downloads. URLs:
  `https://crates.io/crates/wmi`, `https://docs.rs/wmi/0.18.4/wmi/index.html` (HTTP 200).
- **License: MIT OR Apache-2.0** (verified in crates.io API + LICENSE files in archive) —
  passes the repo deny.toml allowlist.
- **MSRV: none declared** (`rust_version = None` in the crates.io API). However the crate
  uses **edition 2024** (Cargo.toml), which requires **Rust >= 1.85**. Repo's pinned 1.100.1
  satisfies this. No CI MSRV job found (its CI runs `dtolnay/rust-toolchain@stable`).
- **`COMLibrary` is GONE in 0.18.x.** Verified by grepping the entire 0.18.4 archive: zero
  matches. The prompt's `WMIConnection::new(COMLibrary::new()?)` pattern is the **old
  (<= 0.17) API** — in 0.17.3, `with_namespace_path(namespace_path: &str, com_lib:
  COMLibrary)` takes two args (verified in the 0.17.3 archive). In 0.18.4:
  - `WMIConnection::new() -> WMIResult<Self>` — no arguments, defaults to `ROOT\CIMV2`;
    auto-initializes COM via `CoIncrementMTAUsage()` if not already initialized (COM is NOT
    uninitialized on drop; on `target_vendor = "win7"` the caller must init COM manually).
  - `WMIConnection::with_namespace_path(namespace_path: &str) -> WMIResult<Self>` — **one**
    argument; doc example in-source uses exactly `"ROOT\\Microsoft\\Windows\\Storage"`.
  - `WMIConnection` is `Clone + Debug` but **`!Send`** (`PhantomData<*mut ()>`): one
    connection per thread; document this for Tauri usage (create per query or on the
    worker thread).
  - `set_proxy_blanket(&self, auth_level: AuthLevel) -> WMIResult<()>` — needed for
    privileged namespaces (e.g. BitLocker's `ROOT\CIMV2\Security\MicrosoftVolumeEncryption`
    with `AuthLevel::PktPrivacy`).
- **Synchronous query API** (query.rs:301, 333):
  `pub fn raw_query<T>(&self, query: impl AsRef<str>) -> WMIResult<Vec<T>> where T:
  de::DeserializeOwned` — yes, `Result<Vec<T>, WMIError>`. Plus `query<T>()` (WQL inferred
  from the struct's `#[serde(rename = "Win32_X")]`), `filtered_query`, `get`, `get_by_path`,
  `associators`, `notification`/`filtered_notification` (event iterator),
  `exec_class_method`/`exec_instance_method`.
- **Async support: built-in, not a feature flag** — `async_raw_query`, `async_query`,
  `async_filtered_query` etc. exist unconditionally, backed by the `futures` crate (works
  with any executor; its own docs test with both async-std and tokio).
- **Error type: `WMIError`** (thiserror, `#[non_exhaustive]`), `WMIResult<T> = Result<T,
  WMIError>`. Relevant variants: `HResultError { hres: i32 }` (there is
  `impl From<windows::core::Error> for WMIError` mapping to it), `ConvertError(u16)`,
  `ConvertVariantError(String)`, `SerdeError(String)`, `ResultEmpty`,
  `NullPointerResult`, `InvalidDeserializationVariantError(String)`. Full list in
  `src/utils.rs` of the archive.
- **Deserialization pattern (verified from source + docs)**: `#[derive(Deserialize)]` on a
  DTO, `#[serde(rename = "Win32_DiskDrive")]` to name the WMI class (enables
  `query::<T>()` WQL inference), `#[serde(rename_all = "PascalCase")]` to map snake_case
  Rust fields to WMI property names; nullable WMI properties are `Option<T>` — the crate's
  deserializer maps `Variant::Null`/`Variant::Empty` to `visit_none` (variant_de.rs:60).
  Nested objects (e.g. `target_instance`) deserialize as nested DTOs; `WMIDateTime`
  (chrono wrapper, default feature) / `WMIOffsetDateTime` (time feature) for WMI datetime
  strings; `WMIDuration` for intervals; untyped fallback is
  `Vec<HashMap<String, Variant>>`.
- **Namespace support**: `with_namespace_path("ROOT\\Microsoft\\Windows\\Storage")` — exactly
  the MSFT_PhysicalDisk/MSFT_Volume namespace we need. Verified in the crate's own doc
  examples.
- **Dependency chain (target `cfg(windows)` only; verified from Cargo.toml.orig)**:
  `windows-core >=0.59, <0.63`; `windows >=0.59, <0.63` with features `Win32_Foundation,
  Win32_Security, Win32_System_Com, Win32_System_Ole, Win32_System_Rpc, Win32_System_Wmi,
  Win32_System_Variant`; `serde 1.0` (+derive); `futures 0.3`; `thiserror ^2`; `log 0.4`;
  optional `chrono 0.4` (default feature) or `time 0.3` (`--no-default-features
  --features time`). Its own Cargo.lock pins windows 0.62.2 / windows-core 0.62.2 /
  serde 1.0.228 — **the same versions the repo already pins**, so adding wmi introduces
  **no duplicate `windows` crate** (semver range `>=0.59,<0.63` unifies on the repo's
  0.62.2). Its CI has an explicit compatibility matrix testing windows **0.59.0 / 0.60.0 /
  0.61.1 / 0.62.2** — 0.62.2 is a tested configuration.
- **Serde requirement: `serde = "1.0"` with derive** — no conflict with the repo's serde
  1.0.229 (wmi's own lock uses 1.0.228; cargo will unify to one 1.0.x).
- **Windows-only**: all its dependencies are under `[target.'cfg(target_os = "windows")']`.
  docs.rs builds it by cross-compiling for `x86_64-pc-windows-msvc` (its
  `[package.metadata.docs.rs]`). Whether `cargo check` of wmi succeeds on a Linux host with
  the windows deps absent is **UNVERIFIED** (not tested here); regardless, the repo pattern
  is to declare it under `[target.'cfg(windows)'.dependencies]` exactly as it already does
  for `windows`, which keeps Linux default-member builds (diskwizard-core/ipc/testkit)
  untouched.

## (e) Comparison: (a) wmi crate + serde DTOs vs (b) raw windows-crate WMI

Facts only — decision belongs to Agent F.

| Dimension | (a) `wmi` crate 0.18.4 + serde DTOs | (b) raw `windows` 0.62.2 WMI (IWbemServices::ExecQuery) |
|---|---|---|
| New Cargo features on `windows` | none (its windows features come via wmi's own dep) | `Win32_System_Com`, `Win32_System_Wmi`, `Win32_System_Ole`, `Win32_System_Variant`, `Win32_System_Rpc` (+ existing Foundation/Security) |
| New crates in graph | wmi, futures (+ futures-core/task/util/channel/sink/io/macro), reuses existing serde/thiserror/log/chrono; windows unifies at 0.62.2 (wmi range `>=0.59,<0.63`, CI-tested at 0.62.2) | none beyond the existing `windows` crate (which the repo already pins) |
| windows-version duplication risk | none (verified: same 0.62.2 range; wmi's own lock = windows 0.62.2) | none |
| Query + decode | `raw_query::<T>("SELECT ... FROM MSFT_PhysicalDisk")` one-liner into typed DTOs; `Option<T>` nullables, nested DTOs, datetime wrappers | manual: `CoCreateInstance(WbemLocator)` → `ConnectServer` → `ExecQuery` → `IEnumWbemClassObject::Next` loop → `IWbemClassObject::Get(..., *mut VARIANT, ...)` → hand-unpack each VARIANT per its `vt` tag |
| VARIANT unpacking | done by the crate (its `Variant` enum + serde) — `Variant::Null/Empty → visit_none` verified | ~200+ lines of unsafe match arms on VARIANT union; `IWbemClassObject::Get` additionally requires the Com+Ole+Variant triple feature cfg |
| Async | built-in `async_raw_query`/`async_query` (futures-based) | manual `ExecQueryAsync` + `IWbemObjectSink` COM callback implementation (implement `IWbemObjectSink_Impl` via windows-core) — significantly more unsafe code |
| COM init/lifecycle | automatic (`CoIncrementMTAUsage` on first use; win7 target requires manual init); `!Send` connection, Clone; `set_proxy_blanket` exposed | full manual control: `CoInitializeEx` per thread, `CoInitializeSecurity` once, `CoSetProxyBlanket`, `CoUninitialize` |
| Error surface | `WMIError` (thiserror, non_exhaustive; `HResultError{hres}` with `From<windows::core::Error>`) — integrates with repo's thiserror 2.x | `windows_core::Error`/`HRESULT` directly |
| Licensing | wmi MIT OR Apache-2.0; deps all MIT OR Apache-2.0 (futures/log/chrono/time/serde/thiserror) — passes deny.toml | windows MIT OR Apache-2.0 — passes |
| MSRV | edition 2024 → needs Rust >= 1.85 (no declared MSRV); repo's 1.100.1 OK | windows 0.62.2 declares rust-version 1.82 |
| Linux CI (repo default-members) | windows-only dep; declare under `[target.'cfg(windows)'.dependencies]` — Linux default-member builds unaffected; testing on Linux requires trait/seam abstraction (same as existing raw.rs pattern) | same — the windows dep is already cfg-gated in the repo; the WMI call sites would need the same seam |
| Control/maturity trade-off | one more dependency layer; upstream active (5 releases in 2026, maintainer ohadravid); mid-level API (`exec_query`, `IWbemClassWrapper`) still exposes raw-ish access if needed | zero new deps; maximum control; all the COM plumbing is ours to own, test and get wrong (security blanket, BSTR lifetimes, VARIANT freeing) |

## (f) deny.toml constraints (read from `/home/z/my-project/repos/DiskWizard/deny.toml`)

- `[licenses] allow`: MIT, MIT-0, Apache-2.0, Apache-2.0 WITH LLVM-exception, BSD-2-Clause,
  BSD-3-Clause, Unicode-3.0, Unicode-DFS-2016, Zlib, CC0-1.0, 0BSD, MPL-2.0;
  `confidence-threshold = 0.93`. **wmi (MIT OR Apache-2.0) and every dependency it would
  add (futures suite, log, chrono/time — all MIT OR Apache-2.0) pass this allowlist.**
  `windows`/`windows-core` (MIT OR Apache-2.0) already pass today.
- `[advisories]`: `version = 2`, `yanked = "deny"` — all proposed versions are non-yanked
  (verified via the versions API).
- `[bans]`: `multiple-versions = "warn"` (duplicates only warn — the tree already carries
  thiserror 1.0.69 + 2.0.21 and would at worst warn again, e.g. if some transitive dep
  wants an older futures/chrono than the repo's existing 0.4.45); `wildcards = "deny"` —
  wmi and deps publish concrete versions, no wildcard (`*`) requirements; `deny = []`,
  no crate names banned.
- `[sources]`: crates.io registry only — wmi and deps are crates.io-published, fine.
- New packages cargo-deny would check if wmi is adopted: `wmi`, `futures`,
  `futures-channel`, `futures-core`, `futures-io`, `futures-macro`, `futures-sink`,
  `futures-task`, `futures-util` (chrono/log/serde/thiserror/windows already in tree).

## (g) Gaps / UNVERIFIED

1. **`IOCTL_ATA_PASS_THROUGH_EX` does not exist** in windows 0.62.2 (the prompt's name is
   wrong); only `IOCTL_ATA_PASS_THROUGH` and `IOCTL_ATA_PASS_THROUGH_DIRECT` (IscsiDisc).
   If some guide references "IOCTL_ATA_PASS_THROUGH_EX", it means the EX *struct* +
   `IOCTL_ATA_PASS_THROUGH`.
2. **wmi on a Linux host**: whether `cargo check` of the wmi crate itself succeeds on
   Linux (its docs.rs build cross-compiles for Windows) — UNVERIFIED; mitigation is the
   repo's existing `[target.'cfg(windows)'.dependencies]` pattern.
3. **wmi MSRV**: not declared anywhere findable (no `rust-version`, no CI MSRV job); only
   the edition-2024 floor (>= 1.85) is inferable — exact tested MSRV UNVERIFIED.
4. **Pre-0.62 STORAGE_PROPERTY_QUERY shape** (the "0.58 union change" claim): UNVERIFIED —
   only the 0.62.2 shape (plain struct, trailing `[u8; 1]`, no union, no
   ProtocolSpecificData field) is verified here.
5. `CanTryInto` was named in the session prompt as a windows-core trait — it does **not
   exist in windows-core 0.62.2** (only `CanInto`, `Interface`, `Param` were verified).
6. Whether the `Wmi` namespace classes the SMART design wants (`MSFT_PhysicalDisk` health
   fields, `MSFT_StorageReliabilityCounter` etc.) are queryable from
   `ROOT\Microsoft\Windows\Storage` with default credentials is an Agent-B/C runtime
   concern, not verifiable from crate metadata.
