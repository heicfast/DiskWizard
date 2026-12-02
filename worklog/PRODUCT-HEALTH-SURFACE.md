# PRODUCT-HEALTH-SURFACE — DiskWizard disk-health / SMART / device-enumeration surface (Phase 0, Agent A)

Date: 2026-12-02. Scope: exhaustive factual inventory of the CURRENT health/SMART/device-enumeration surface. Every claim cites `file:line` that was read in this session. Absence claims are marked **ABSENT** and were verified by search. No code was changed.

Cross-references: the SMART session prompt (worklog/session-smart-implementation-prompt.md:1-60) defines this recon; Agents B–E write REF-NVME-LOG.md, REF-ATA-SMART.md, REF-WMI-COUNTERS.md, RUST-CRATES.md; Agent F writes SMART-PLAN.md.

---

## 1. Device enumeration paths (Rust)

### 1.1 The `DeviceDescriptor` (engine level)

`crates/diskwizard-core/src/device/mod.rs:18-26`:

```rust
pub struct DeviceDescriptor {
    pub id: String,
    pub path: String,
    pub size: u64,
    pub sector_size: u32,
    pub physical_sector_size: u32,
    pub kind: &'static str,
}
```

Field availability today:
- **size / sector sizes**: real — from `IOCTL_DISK_GET_DRIVE_GEOMETRY_EX` + `IOCTL_STORAGE_QUERY_PROPERTY`(StorageAccessAlignmentProperty), see `raw.rs:213-298` (`query_geometry`), fallback `GetFileSizeEx` for `\\?\` plain files (`raw.rs:302-314`).
- **model / serial / firmware: ABSENT.** No field exists; no `IOCTL_STORAGE_QUERY_PROPERTY` StorageDeviceProperty/StorageDeviceIdProperty query is made anywhere. The only STORAGE_PROPERTY_QUERY use is StorageAccessAlignmentProperty (raw.rs:263-265).
- **bus type: ABSENT.** Never queried (`STORAGE_BUS_TYPE`, ` STORAGE_ADAPTER_DESCRIPTOR`, `SetupDi*` all absent from the codebase).
- **`kind` values that exist** (a free `&'static str`, not an enum):
  - `"physical"` — `raw.rs:356` (RawDevice descriptor), also asserted in a test `mod.rs:349`.
  - `"image"` — `mod.rs:133` (ImageDevice descriptor).
  - `"partition"` — `mod.rs:193` (OffsetDevice rewrites the inner descriptor's kind).

### 1.2 Probe strategy

- `list_devices()` (`mod.rs:235-244`): Windows → `crate::device::raw::enumerate_physical_drives()`; non-Windows → `DeviceEnumeration::default()` (empty, "the honest platform state").
- `enumerate_physical_drives()` (`raw.rs:377-393`): brute-force probe `\\.\PhysicalDrive0 ..= \\.\PhysicalDrive31` — `PHYSICAL_DRIVE_PROBE_COUNT: u32 = 32` (`raw.rs:58`, doc `raw.rs:56-57`). Each probe is a full `RawDevice::open` (CreateFileW GENERIC_READ, share read|write, OPEN_EXISTING, flags 0 = buffered — `raw.rs:94-166`). NOTE: no SetupAPI/CM_Enum/`FindFirstVolumeW` device-object enumeration exists; drive *letters* are enumerated separately (see §1.5).
- Sector-size plausibility gate: power of two in 512..=65536 or the open fails with a typed `Error::Windows` (raw.rs:142-154).

### 1.3 Elevation / permission classification

- `ACCESS_DENIED_HRESULT: i32 = 0x8007_0005` (`mod.rs:34`), `is_access_denied(hresult)` (`mod.rs:37-39`).
- `DeviceEnumeration` (`mod.rs:43-58`): `descriptors: Vec<DeviceDescriptor>`, `denied: Vec<String>` (ERROR_ACCESS_DENIED paths — "the elevation signature"), `failed: Vec<(String,String)>` (every other failure, reported never swallowed).
- `fully_denied()` (`mod.rs:55-57`): empty descriptors + at least one denial = "process is not elevated".
- Classification happens in both probe loops: `raw.rs:383-389` (core) and `state.rs:84-94` (ipc). Unit-tested cross-platform at `mod.rs:324-355`.
- The elevation source of truth is the embedded `requireAdministrator` manifest: `src-tauri/windows-app-manifest.xml:28`, embedded via `src-tauri/build.rs:3-8` (`tauri_build::WindowsAttributes::app_manifest`), CI-verified in e2e.yml (`e2e.yml:38-57`, checks `target\release\diskwizard-app.exe` contains `requireAdministrator`).

### 1.4 The bridge's own enumeration — `enumerate_physical()` (ipc)

`crates/diskwizard-ipc/src/state.rs:66-120`. This is the path that actually feeds the UI (it bypasses `core::list_devices` — "one open per drive", state.rs:67-75 comment).

- Loops `0..PHYSICAL_DRIVE_PROBE_COUNT` itself (`state.rs:80`), calling `diskwizard_core::device::raw::RawDevice::open` directly (`state.rs:82`) and keeping the open handle (`open: Arc<dyn Device>`).
- Access-denied → `denied` list; other errors → `tracing::warn!` + skip (`state.rs:84-94`).
- Per drive builds `RegisteredDevice` (`state.rs:53-61`): `id`, `open` (the live device), `path`, `sector`, `label = friendly(path)` (i.e. `"PhysicalDrive3"`, `state.rs:122-125`), **`model = format!("{} ({})", kind_of(d.kind), friendly(&d.path))`** — literally `"Physical Disk (PhysicalDrive3)"` (`state.rs:104`, `kind_of` at `state.rs:127-133`). So the DTO "model" is fabricated from the kind + path, not a real model string.
- **Fully-denied → typed error**: `state.rs:108-118` returns `IpcError::with_reason_key("device-permission", "...requires elevation...", "errors.devicePermission")`. This is the only classification surfaced; partial denial (some drives open) is silently fine.
- `refresh_devices()` (`state.rs:238-245`): re-runs `enumerate_physical`, keeps `image:`-prefixed registered devices, replaces the physical set. `refresh_devices_if_needed()` (`state.rs:347-351`) re-enumerates on every `list_devices()` call.

### 1.5 Volume discovery

`discover_volumes()` (`state.rs:153-188`) — one implementation for physical drives and registered images:
1. If `partitions::probe_ntfs(dev, 0)` → single whole-disk volume `{prefix}:volume-0` (state.rs:158-168).
2. Else `partitions::parse_partitions` + `with_ntfs_probes`, keep entries with `p.ntfs == true` → `{prefix}:volume-{index}` (state.rs:170-187).

`RegisteredVolume` (`state.rs:43-51`): `id`, `partition_index: Option<usize>`, `offset`, `size`, `label` ("PhysicalDrive3 partition 2" style, state.rs:183), `fs = "ntfs"`, `used: Option<u64>`.

- `used` is REAL: `volume_used_bytes()` (`state.rs:137-145`) loads the NTFS `$Bitmap` via `ClusterBitmap::load` and computes `allocated_count * cluster_size`; None when the volume can't be opened.
- `PartitionEntry` fields available (`crates/diskwizard-core/src/partitions.rs:38-50`): `index`, `style` (Mbr|Gpt), `type_id` (MBR type byte hex or GPT GUID), `start_lba`, `size_lba`, `offset_bytes`, `size_bytes`, `ntfs: bool`.
- **Drive letters: ABSENT from bridge enumeration.** `Volume.letter` is always `None` for physical devices (`state.rs:320`). Letters exist only in `list_mount_points()` (`state.rs:1020-1077`, GetLogicalDrives + GetDiskFreeSpaceExW), which returns a separate `MountPoint` list that is NOT correlated to devices/volumes.
- Volumes are discovered only through partition-table NTFS boot probes; no volume-handle (`\\.\Volume{GUID}`) enumeration (deliberate — docs/WINDOWS-API.md:66-68).

### 1.6 What the Device DTO carries to the UI

`state.rs:286-338` (`AppState::list_devices`) → DTO `Device` (`dto.rs:35-47`):

| DTO field | Source today | Notes |
|---|---|---|
| `id` | `\\.\PhysicalDriveN` string (state.rs:99, d.id from raw.rs:351) | also used as `path` |
| `kind` | `"virtual"` if id starts `image:`, else `"internal"` (state.rs:294-299) | **usb/sd/optical are never produced by the real backend** (contract allows them, contract.ts:28) |
| `model` | `"Physical Disk (PhysicalDriveN)"` (state.rs:104) | fabricated label, not hardware model |
| `label` | `"PhysicalDriveN"` (state.rs:103) | `friendly()` basename |
| `serial` | `String::new()` (state.rs:302) | **always empty** from the real backend |
| `capacity.total_bytes` | `d.open.size()` (state.rs:305) | real |
| `capacity.used_bytes` | sum of NTFS $Bitmap-used per volume (state.rs:304, 323) | real, 0 when no volumes |
| `capacity.free_bytes` | total − used, saturating (state.rs:309) | computed |
| `status` | hardcoded `"ok"` (state.rs:312, 330) | never permission-denied/disconnected/locked at device level |
| `volumes[].letter` | always `None` (state.rs:320) | — |
| `volumes[].fs` | `"ntfs"` only (state.rs:321, 331 `quick_scan_available: v.fs == "ntfs"`) | — |
| `volumes[].sector_size` | `Some(d.sector)` (state.rs:332) | real logical sector |
| `can_scan_whole_disk` | hardcoded `true` (state.rs:335) | — |

`get_device_info` (state.rs:340-345) = `list_devices().find(id or volume-id)`, else `IpcError::new("device-gone", ...)`. `register_image` (state.rs:217-236) registers a real dd-style image (kind "virtual", model "Disk Image", sector 512).

---

## 2. IPC surface

### 2.1 Tauri commands (src-tauri/src/commands.rs), device/health/repair-related

Header comment: "36 ops, 37 commands — onScanProgress is a subscribe/unsubscribe pair" (commands.rs:1-2). All device/health/repair commands return `Result<T, AppError>` except the two void-shaped ones:

| Command | Line | Signature | Behavior |
|---|---|---|---|
| `list_devices` | commands.rs:45-48 | `fn(State<'_, Arc<AppState>>) -> Result<Vec<Device>, AppError>` | delegates `state.list_devices()` |
| `get_device_info` | commands.rs:50-56 | `fn(State, device_id: String) -> Result<Device, AppError>` | — |
| `refresh_devices` | commands.rs:58-61 | `fn(State) -> Result<Vec<Device>, AppError>` | refresh then re-list |
| `get_health` | commands.rs:306-317 | `fn(_state, _device_id: String) -> Result<DiskHealth, AppError>` | **always Err** `AppError::from(IpcError::new("health-unavailable", "S.M.A.R.T. reading is not part of the engine yet (docs/ROADMAP.md)"))` (commands.rs:313-316) |
| `dry_run_repair` | commands.rs:319-325 | `fn(State, device_id: String) -> Result<RepairDryRun, AppError>` | real: boot sector + backup DBR checks (state.rs:1102-1142) |
| `apply_repair` | commands.rs:327-339 | `fn(_state, _device_id, _options: serde_json::Value) -> Result<RepairedCount, AppError>` | **always Err** `not-implemented` (commands.rs:335-338) |
| `get_undo_log` | commands.rs:347-350 | `fn(_state, _device_id) -> Vec<RepairUndoEntry>` (no Result) | returns `Vec::new()` "no repairs were ever applied" |
| `undo_repairs` | commands.rs:352-361 | `fn(_state, _device_id) -> Result<RolledBack, AppError>` | **always Err** `not-implemented` |
| `get_driver_status` | commands.rs:371-381 | `fn() -> DriverStatus` | honest "no kernel driver" (installed=false, running=false) |
| `list_mount_points` | commands.rs:453-456 | `fn() -> Vec<MountPoint>` | real drive letters + free/total |

All 37 commands registered in `src-tauri/src/lib.rs:59-97` (`tauri::generate_handler![...]`). Wrapper structs `ScanStarted`/`SessionLoaded`/`RecoveryStarted`/`RepairedCount`/`RolledBack` each carry `#[serde(rename_all = "camelCase")]` (commands.rs:74-78, 213-217, 248-252, 341-345, 363-367).

### 2.2 Health DTOs (crates/diskwizard-ipc/src/dto.rs) — field by field

`SmartAttribute` (dto.rs:311-321), `#[serde(rename_all = "camelCase")]`:
- `id: u32`, `name: String`, `current: Option<u32>`, `worst: Option<u32>`, `threshold: Option<u32>`, `raw: u64`, `status: String`.

`DiskHealth` (dto.rs:323-336), same serde attr:
- `device_id: String`
- `status: String` (contract narrows to `'good' | 'caution' | 'bad'`, contract.ts:501)
- `temperature_c: Option<f64>`
- `power_on_hours: Option<u64>`
- `disk_class: String` (contract: `'ssd' | 'hdd' | 'unknown'`, contract.ts:518)
- `wear_percent: Option<f64>`
- `trim_enabled: Option<bool>`
- `reallocated_sectors: Option<u64>`
- `pending_sectors: Option<u64>`
- `attributes: Vec<SmartAttribute>`

Both are Serialize-only (no Deserialize) and are constructed nowhere in Rust except the error path — `DiskHealth` appears only at dto.rs:325, `SmartAttribute` at dto.rs:313/335 (grep-verified: no other construction sites in crates/ or src-tauri). Repair DTOs: `RepairFinding` (dto.rs:338-350, `where_` renamed to wire key `"where"` via `#[serde(rename = "where")]` dto.rs:345), `RepairDryRun` (dto.rs:352-358), `RepairUndoEntry` (dto.rs:360-371, same `where` rename at :367).

### 2.3 Error flow

- `IpcError` (`crates/diskwizard-ipc/src/lib.rs:27-55`): `{ code: String, message: String, reason_key: Option<String> }`; `new(code, message)`, `with_reason_key(code, message, reason_key)`, `not_available(msg)` = code `not-implemented`.
- `From<diskwizard_core::Error> for IpcError` (lib.rs:57-85) — the engine-code mapping table: `DestinationOverlapsSource`→`destination-overlap`(+`errors.destinationOverlap`), `Io`→`engine-io`, `Cancelled`→`engine-cancelled`, `Parse`/`Runlist`→`engine-parse`, `TornRecord`→`engine-torn-record`, `Device`→`engine-device`, `Limit`→`engine-limit`, `PermissionDenied`→`device-permission`(+`errors.devicePermission`), `Windows`→`engine-device`.
- `AppError` (src-tauri/src/lib.rs:22-44): wraps IpcError; serializes as `{kind: "ipc", code, message, reasonKey}` (the reason key surviving the boundary is audit N-03, lib.rs:17-21).
- Complete set of codes actually emitted by Rust today (grep over ipc/src): `unknown` (lock poisonings etc.), `device-gone` (state.rs:279, 344; results.rs), `device-permission` (state.rs:112, lib.rs:77-81), `scan-not-found` (state.rs:388), `scan-not-paused` (state.rs:399,410), `scan-not-running` (state.rs:396,421), `session-not-found` (state.rs:495,578), `session-corrupt` (state.rs:498-501,503-506), `destination-overlap`, `destination-invalid` (results.rs:667), `destination-unwritable` (results.rs:670), `out-of-space` (commands.rs:425-431), `preview-unsupported` (results.rs:516-519), `preview-too-large` (results.rs:522-529), `preview-missing-data` (results.rs:537-541), `not-implemented` (commands.rs:335-338, 357-360; results.rs:598 file repair; state.rs:1093 open_path off-Windows), `health-unavailable` (commands.rs:313), `engine-*` per the From table. **Codes defined in the TS union but never emitted by Rust**: `scan-scope-invalid`, `preview-damaged`, `preview-encrypted`, `preview-timeout`, `recovery-item-failed` (as command error; recovery item errors ride `RecoveryItem.error`), `repair-consent-required`, `repair-failed`.

### 2.4 UI-side tauri-connector mapping

`ui/src/connector/tauri/tauri-connector.ts`:
- Error-code allowlist `ERROR_CODES` (lines 46-77): the full 29-entry `ConnectorErrorCode` union copied verbatim; `wrapError` (93-109) maps a Rust `AppError` into `ConnectorError`, downgrading any code not in the list to `'unknown'` (lines 100-105), forwarding `reasonKey` when a string (105).
- `call<T>` (111-126): outside Tauri runtime throws typed `not-implemented` ("the real engine bridge requires the Tauri runtime…", 116-119) — so browser/tests never see simulated data.
- Devices domain (185-191): `listDevices` → `invoke('list_devices')`; `getDeviceInfo` → `get_device_info` with `{ deviceId }` (camelCase arg keys, snake_case command names — CONTRIBUTING.md rule 7); `refreshDevices` → `refresh_devices`; plus a client-side `deviceCache` Map (165-182) so volume ids resolve to owning devices.
- **Health (315-317): `getHealth: (deviceId) => call<DiskHealth>('get_health', { deviceId })`** — a pure pass-through; in the real backend it always rejects with `health-unavailable`.
- Repair (318-334): pass-throughs of `dry_run_repair` / `apply_repair` / `get_undo_log` / `undo_repairs`.
- Runtime detection: `isTauriRuntime()` checks `'__TAURI_INTERNALS__' in window` (ui/src/lib/runtime.ts:21-23).
- Connector selection: `ui/src/connector/index.ts` — `VITE_CONNECTOR === 'tauri' ? createTauriConnector() : MockConnector()` (lines 22-40).

---

## 3. UI health surface

### 3.1 Data flow

`ui/src/features/health/health-page.tsx` (541 lines) → `useHealth` (`ui/src/queries/health.ts:5-13`, react-query, `queryKeys.health(deviceId)` = `['health', deviceId]` at `ui/src/queries/client.ts:36`, staleTime 60 s, `retry: false`) → `connector.health.getHealth` → device list from `usePhysicalDevices` (`ui/src/hooks/use-physical-devices.ts:11-37`, filters `kind !== 'virtual'`, `?device=` URL param, falls back to first device; underlying `useDevices` at `ui/src/queries/devices.ts:5-9` → `connector.devices.listDevices`).

### 3.2 Every value rendered — real vs computed/fabricated

Device selector cards (health-page.tsx:143-207) — all REAL connector Device data: `d.label` (158, 187), `d.model` (190 — the fabricated-at-source `"Physical Disk (PhysicalDriveN)"` string, see §1.6), capacity bar from `usedBytes/totalBytes` clamped 2..100 (148-157), `formatDriveGb(free)/formatDriveGb(total)` (202), system-drive detection `v.letter === 'C'` (145 — **always false on the real backend because letter is always null**), bitlocker lookup `v.bitlocker` (146 — **undefined on the real backend; contract.ts:123 optional**).

Health telemetry card (223-439) — the fabricated/computed core, exact lines:

- **healthScore fabrication (the decision-critical lines), health-page.tsx:100-106**:
  ```ts
  const status = health.data?.status ?? 'good';
  const healthScore =
    status === 'good'
      ? Math.max(88, 100 - (health.data?.wearPercent ?? 4))
      : status === 'caution'
        ? 72
        : 38;
  ```
  The circular gauge renders `{healthScore}%` (271). Derived purely from `status` + `wearPercent` with hardcoded floors 88/72/38 and a default wear of 4.
- Ring geometry: `ringCircumference = 2π·34`, offset from healthScore (107-108, 264-265).
- Status chip: good/caution/bad → t('health.statusGood'/'statusCaution'/'statusBad') (289-294).
- Model + serial line: `{selectedDevice?.model ?? selectedDevice?.label}` (297) and `SN: {selectedDevice?.serial ?? '—'}` (300) — serial is real-position but empty-string from the backend (§1.6), so the real backend renders `SN: ` with an empty string (serial is `''`, not null, so `?? '—'` does not trigger).
- **Temperature tile (329-357)**: value `health.data.temperatureC != null ? formatInteger(...) °C : '—'` (340-342) — real field. But the mini-bar: color threshold `(health.data.temperatureC ?? 35) > 55` (348) and width `Math.min(100, Math.max(15, ((health.data.temperatureC ?? 36) / 75) * 100))%` (353) — **fallback constants 35 (color) and 36 (width)**.
- **Power-on hours (361-382)**: `powerOnHours` formatted + derived `${Math.floor(h/24)}d ${h%24}h` (377-379) — computed, no fallback fabrication.
- **Drive class tile (385-406)**: `diskClass === 'ssd' ? t('health.ssd') : 'hdd' ? t('health.hdd') : '—'` (396-401); subline `{selectedDevice?.volumes[0]?.fs ?? 'NTFS'} · 512B` (403) — **the `· 512B` is hardcoded** (real sector size is available on `Volume.sectorSize` but not used).
- **TRIM/Wear tile (409-437)**: SSD → trimEnabled tristate (420-425); HDD → `formatPercent(wearPercent / 100)` (426-428). Subline `{t('health.wear')}: {wearPercent != null ? formatPercent(...) : '2%'}` (430-434) — **the `'2%'` literal is the fabricated wear fallback**.
- **S.M.A.R.T. table (442-535)**: header count badge `health.data.attributes.length` (454); columns id (padStart(2,'0'), 491), name (494), current/worst/threshold `?? '—'` (497-503), raw via formatInteger (506), status chip ok→smartOk / failing→smartFailing / else '—' (519-528). All fields map 1:1 to `SmartAttribute`.
- Error state: `health.isError` renders EmptyState with `t('health.notAvailable')` + the raw error message (215-222) — this is what the REAL backend shows today (health-unavailable).
- Loading/empty states: skeletons (69-84, 210-214); empty device list → home.emptyTitle/emptyBody + refetch (86-98).
- Scan CTA: `handleScanSelectedDrive` navigates `/scan/{id}/live?scanId=...` (54-67, 315-323).

### 3.3 i18n keys used (health.*)

en.ts:378-407 / zh-CN.ts:370-397: `health.title`, `health.pickDisk`, `health.statusGood`, `health.statusCaution`, `health.statusBad`, `health.temperature`, `health.powerOnHours`, `health.class`, `health.ssd`, `health.hdd`, `health.trim`, `health.trimEnabled`, `health.trimDisabled`, `health.wear`, `health.smartTable`, `health.smartCol.{id,attribute,current,worst,threshold,raw,status}`, `health.smartOk`, `health.smartFailing`, `health.notAvailable` (en: 'Health data is not available for this device.'), `health.cautionNote`. Shared keys used: `home.refreshDevices` (129), `home.scanAction` (321), `home.emptyTitle`/`home.emptyBody` (91-92), `common.retry` (220), `errors.unknown` (63). Error reason keys: `errors.deviceGone` (en.ts:470), `errors.devicePermission` (en.ts:471). **No i18n key exists for a health-unavailable reason** (the typed error's message passes through untranslated, health-page.tsx:219).

### 3.4 Mock connector's getHealth fabrication

`ui/src/connector/mock/mock-connector.ts:1228-1357` (health domain):
- Latency simulation `await latency(280, 120)` (1230); unknown device → `connError('device-gone', ..., 'errors.deviceGone')` (1232).
- Deterministic RNG: `mulberry32(this.seed ^ device.serial.length ^ 0xea17)` (1233).
- `isSsd` heuristic: model contains 'ssd'/'evo' or `kind === 'usb'` (1234-1237).
- `caution` when `device.id === 'dev-data'` or scenario `bad-sectors`; `failing` when scenario `failing-disk` (1238-1239).
- Fabricated numbers: `temp = randBell(rng, 38, 10)` (1240), `hours = randBell(rng, 6400, 5200)` (1241), `reallocated`/`pending` per scenario (1242-1247).
- Attribute set (1259-1339): ids 5 (Reallocated Sectors Count), 9 (Power-On Hours), 10 (Spin Retry Count, null on SSD), 12 (Power Cycle Count), 177 (Wear Leveling Count, SSD only), 178 (Used Reserved Blocks, SSD only), 194 (Temperature), 196 (Reallocation Event Count, HDD only), 197 (Current Pending Sectors), 198 (Uncorrectable Sectors), 231 (SSD Life Left, SSD only). Failing rule: raw > 36 → 'failing' (e.g. 1267, 1315).
- Returned `DiskHealth` (1341-1355): `status` good/caution/bad, `wearPercent` SSD-only `min(99, max(2, randBell(24,20)))`, `trimEnabled` SSD-only `rng() > 0.15`, `reallocatedSectors`, `pendingSectors`.

Mock tests pinning this behavior: `ui/tests/connector-mock.test.ts:511-533` (field set, status values, failing-disk → reallocated > 1000). `ui/tests/reference-surfaces.test.tsx:77-78` renders HealthPage. Playwright: `ui/e2e/responsive.spec.ts:99-103`.

### 3.5 Mock fixtures' device set

`ui/src/connector/mock/fixtures.ts` — `fixturesFor(scenario)` (382-385) = scenario set + 2 virtual locations. Standard scenario (default, fixtures.ts:505-566):
- `dev-sys` — internal, model 'Samsung 970 EVO 500GB', label 'Windows (C:)', serial 'S4EWN0-500-33892', 149.45 GB total / 31.16 GB free (sysVolumeFixture, 285-318), vol-sys letter 'C', ntfs, bitlocker 'unlocked'.
- `dev-data` — internal, 'WD Blue 2TB', 'Temporary Storage (D:)', serial 'WD-2TB-71042', 150 GB/146.12 GB free, vol-data letter 'D', bitlocker 'locked' (509-541). (This is the device that triggers mock health 'caution', mock-connector.ts:1238.)
- `dev-usb` — usb, 'SanDisk Ultra 64GB', 'USB Drive (F:)', serial 'SD-64GB-22140', 60 GB, exfat (542-565).
- Location fixtures (329-380): `dev-recycle-bin`, `dev-desktop` — kind 'virtual', excluded from health picker by use-physical-devices.ts:21.
- Other scenarios: sd-card (dev-sdcard, SDXC Card 64 GB exfat, 389-415); btrfs-disk (dev-btrfs, WD Red Pro 4TB, 416-442); lost-partition (dev-lost, Seagate Barracuda 1TB + lostPartition hint, 443-476); large-ntfs (dev-large 2 TB + sys, 477-504).

---

## 4. Contract types (ui/src/connector/contract.ts)

- `HealthStatus = 'good' | 'caution' | 'bad'` (501).
- `SmartAttribute` (503-511): `id: number; name: string; current: number|null; worst: number|null; threshold: number|null; raw: number; status: 'ok'|'failing'|'unknown'`.
- `DiskHealth` (513-524): `deviceId; status: HealthStatus; temperatureC: number|null; powerOnHours: number|null; diskClass: 'ssd'|'hdd'|'unknown'; wearPercent: number|null; trimEnabled: boolean|null; reallocatedSectors: number|null; pendingSectors: number|null; attributes: readonly SmartAttribute[]`.
- `HealthDomain` (526-528): single op `getHealth(deviceId: string): Promise<DiskHealth>`.
- `ConnectorErrorCode` (56-86): 29 entries. Health-relevant: `'health-unavailable'` (84), `'not-implemented'` (85), `'device-gone'` (57), `'device-permission'` (58). Full list: device-gone, device-permission, engine-io, engine-cancelled, engine-parse, engine-torn-record, engine-device, engine-limit, scan-not-found, scan-not-paused, scan-not-running, scan-scope-invalid, session-corrupt, session-not-found, destination-overlap, destination-invalid, destination-unwritable, out-of-space, preview-unsupported, preview-too-large, preview-damaged, preview-encrypted, preview-timeout, preview-missing-data, recovery-item-failed, repair-consent-required, repair-failed, health-unavailable, not-implemented, unknown.
- Related device types: `DeviceKind = 'internal'|'usb'|'sd'|'optical'|'virtual'` (28); `DeviceStatus = 'ok'|'permission-denied'|'disconnected'|'locked'` (41); `Device` (92-106, incl. `canScanWholeDisk`, optional `isSourceOfActiveScan`); `Volume` (108-124, `letter: string|null`, `fs: VolumeFs`, optional `sectorSize`, `bitlocker`, `lostPartition`).
- `RecoveryConnector` (637-647): nine domains; `health` and `repair` are the two this work touches.
- The Rust DTO and TS type already agree field-for-field on DiskHealth/SmartAttribute (dto.rs:311-336 vs contract.ts:503-524) — the seam is ready; only the backend value production is missing.

### DTO round-trip test conventions (crates/diskwizard-ipc/tests/bridge.rs)

- File header (1-10): "No mocks: scans, queries, previews, sessions, and recovery all run the real engine" via `AppState` + `diskwizard_testkit::seed::write_seed` (setup, 11-18).
- **The wire-shape test is `wire_shapes_match_the_ts_contract_exactly` (bridge.rs:301-328)**: (a) deserializes the exact JSON the TS adapter sends — `{"kind":"nodes","nodeIds":["a","b"]}` and `{"kind":"all","filter":{"hideEmptyFiles":false}}` into `RecoverySelection` (309-320); (b) asserts serialized camelCase output byte-for-byte: `serde_json::to_string(&BadSectorRange{...}) == r#"{"startByte":1,"sizeBytes":2}"#` (322-327). Comment cites the historical `node_ids`/`nodeIds` breakage and CONTRIBUTING.md rule 10 (302-308).
- Convention for a new DTO: construct it in Rust, `serde_json::to_string`, compare to the exact camelCase JSON the TS side reads; for input DTOs, `from_str` the exact TS-produced JSON. Bridge tests also assert typed error codes, e.g. `preview-unsupported` for directories (234-240), `session-corrupt` (293-298), `scan-not-running`/`scan-not-paused` (91-102).
- No DiskHealth/SmartAttribute wire test exists today (grep: no DiskHealth reference in bridge.rs) — **ABSENT, and required by CONTRIBUTING rule 10 the moment get_health becomes real.**

---

## 5. Quality gates any change must pass

From AGENTS.md (root, 75 lines) and CONTRIBUTING.md (124 lines):

- **Naming** (CONTRIBUTING.md:10-66): crates `diskwizard-*` (15); IPC commands snake_case verb-first, identical on both sides of the wire — "Tauri 2 does not rename commands; only camelCase argument keys are converted" (34-37, rule 7); error codes kebab-case from the TS `ConnectorErrorCode` union — "Rust may emit a subset, may not invent codes outside it" (38-44, rule 6); product identity DiskWizard, identifier `com.heicfast.diskwizard` (62-65, rule 14); file names Rust snake_case / TS kebab-case (54-57, rule 12).
- **Serde camelCase rule for DTOs** (rule 9, 42-50): every type crossing the Tauri boundary carries `#[serde(rename_all = "camelCase")]` including nested structs and enum variant fields (`rename_all_fields`); `ui/src/connector/contract.ts` is the camelCase source of truth.
- **Wire-shape tests** (rule 10, 48-50): every DTO round-tripped in `crates/diskwizard-ipc/tests/bridge.rs` with the exact key spelling the TS adapter sends/reads.
- **docs/WINDOWS-API.md row-per-API rule** (CONTRIBUTING.md:104-111; AGENTS.md:43-45): "every call, its contract, error surface and privilege requirement is documented in docs/WINDOWS-API.md. New API ⇒ new docs row, in the same commit." Current table is docs/WINDOWS-API.md:37-47 (CreateFileW, SetFilePointerEx, ReadFile, DeviceIoControl ×2, GetFileSizeEx, CloseHandle, GetDiskFreeSpaceExW, GetLogicalDrives, explorer spawn). **A SMART implementation adds rows (IOCTL_STORAGE_QUERY_PROPERTY with StorageDeviceProperty/DeviceIdProperty, IOCTL_SCSI_PASS_THROUGH / SMART_RCV_DRIVE_DATA-equivalent, NVMe health log path, WMI if used) plus the constants table (49-56).**
- **check-windows.sh** (scripts/dev/check-windows.sh): `cargo check` + `cargo clippy -- -D warnings` for `-p diskwizard-core -p diskwizard-ipc -p diskwizard-testkit --target x86_64-pc-windows-msvc` (28-37); src-tauri only when `llvm-rc` is present (39-45). Required before push because Linux clippy cannot see cfg(windows) (CONTRIBUTING.md:102-107; AGENTS.md:41-43).
- **Lint rules** (CONTRIBUTING.md:83-100): no `unwrap()`/`expect()` in production paths (85-87); every `unsafe` carries a `// SAFETY:` comment naming invariants and the code maintaining them (88-89); no magic numbers — named constants with a source citation (90-93); `///` docs with `# Errors`/`# Panics` (95-96); dead code removed with evidence (97-98).
- **cargo deny** (CONTRIBUTING.md:99-100; deny.toml): licenses allowlist incl. MPL-2.0 (deliberate, tauri/wry transitively — deny.toml:30-39), advisories `version = 2`, `yanked = "deny"`, sources crates.io-only. **A new dependency (e.g. `wmi` crate) must clear this gate — its license must be in the allowlist.**
- **Other gates** (AGENTS.md:49-56 / CONTRIBUTING.md:71-81): `cargo fmt --all -- --check`; `cargo clippy --all-targets -- -D warnings`; `cargo test`; `pnpm --dir ui typecheck && test && build`; no mock in release (`VITE_CONNECTOR=tauri` build in CI, AGENTS.md:26-28); no TODO/FIXME markers; theme tokens only; strict TS (AGENTS.md:24-37).
- **UI architecture lint**: `invoke()` only under `src/connector/**` — ast-grep rule `ui/rules/no-raw-invoke.yml`; connector import only from `src/queries/**` + `src/connector/**` — `ui/rules/no-connector-import-outside-queries.yml`; feature isolation `target: './src/features/health', from: './src/features/!(health)'` in `ui/eslint.config.js:73-74`.
- **Worklog protocol** (AGENTS.md:68-77; CONTRIBUTING.md:118-124): append-only worklog.md, every claim carries a measurement/citation.
- **Session-file format is frozen** (state.rs:608-616): `SessionFile` mixes camelCase DTOs and snake_case engine nodes; casing changes are format changes and forbidden.

---

## 6. CI inventory (.github/workflows/*.yml)

Nine workflows. **No release/installer workflow exists today — ABSENT** (grep for `tauri build|tauri-action|nsis|bundle` across .github/workflows returns nothing). The e2e workflow builds the exe and uploads it as a raw test artifact (`e2e.yml:58-65`, name `e2e-logs`, path `target/release/*.exe`), but nothing produces an installer, signs anything, or creates a GitHub Release.

| Workflow | Trigger | Runner(s) | What it runs |
|---|---|---|---|
| ci.yml | push(main) + PR (ci.yml:2-5) | ubuntu-latest (10), windows-latest (29) | Linux: fmt --check, clippy -D warnings, cargo test, build --release, cargo-deny install + `cargo deny check` (14-27). Windows job mirrors fmt/clippy/test/build (29-39). |
| e2e.yml | push(main) + PR + dispatch (2-6) | windows-latest (14) | pnpm install; UI typecheck+test (mock connector, 25-29); **UI build with `VITE_CONNECTOR='tauri'`** (31-34); `cargo test --workspace`; `cargo build --release --workspace` (36-38); requireAdministrator manifest assertion on `target\release\diskwizard-app.exe` decoding UTF-16 + Latin-1 (38-57); upload exe artifact (58-65). |
| device-e2e.yml | push(main) + dispatch (2-5) | windows-latest (19), 45-min timeout | Builds `dw-e2e` release; selfcheck.ps1 (`\\?\` file-backed raw path); phase1 MBR VHD (create+attach via diskpart, real NTFS format, seed, permanent/recycle/folder deletions, raw-device scan + SHA-256-verified recovery); phase2 GPT VHD (engine-located MFT corruption, survivor recovery); phase3 quick format (clean rescan, zero phantoms); uploads results always (job comment 3-17; steps 21-47). VHD lifecycle helpers in crates/diskwizard-testkit/windows-e2e/common.ps1 (diskpart script at 14-16, Write-VolumeCache flush noted at phase1.ps1:96). |
| bench-smoke.yml | PR + dispatch (4-7) | windows-latest (10) + 2 ubuntu jobs (42, 69) | 3 scenarios (recent_permanent_delete, delete_folder_with_contents, mft_record_damage) via tests/bench/scripts/run_bench.ps1 with dw-e2e.exe + ipc-bench.exe; clean-detach check (Get-Disk BusType 'File Backed Virtual'); metrics vs baseline. |
| bench-regression.yml | push(main) (4-6) | windows-latest (9) | Same 3-scenario smoke subset vs tests/bench/baseline.json, fails beyond tolerance. |
| bench-full.yml | dispatch + nightly cron `0 3 * * *` (4-7) | windows-latest ×2 groups + ubuntu refs + metrics | Full 13-scenario matrix (g1/g2), reference tools on same image bytes (ubuntu), metrics + summary artifacts, 90-day retention. |
| bench-release.yml | **push tags `v*`** (4-6) | windows-latest (9), 150 min | Builds the TAGGED tree (testkit+ipc), runs the full 13-scenario matrix, uploads `bench-release-{tag}` + `bench-release-metrics-{tag}` artifacts, computes metrics vs baseline. **This is the only tag-triggered workflow, and it is benchmarks-only — a tag today produces NO installer and NO GitHub Release.** |
| fuzz.yml | push(main) + dispatch | ubuntu-latest | 60 s cargo-fuzz smoke per target (fuzz_mft_record, fuzz_attribute, fuzz_runlist) with nightly toolchain. |

### tauri.conf.json (src-tauri/tauri.conf.json)

- `productName: "DiskWizard"` (3), `version: "0.1.0"` (4), `identifier: "com.heicfast.diskwizard"` (5).
- build: `beforeDevCommand: pnpm --dir ../ui dev`, `devUrl: http://localhost:1420`, `beforeBuildCommand: pnpm --dir ../ui install && pnpm --dir ../ui build`, `frontendDist: ../ui/dist` (7-11).
- app window: title DiskWizard, 1280×800, min 960×600 (14-24); `security.csp: null` (26).
- **bundle: `active: true`, `targets: ["nsis"]`, `icon: ["icons/icon.ico", "icons/icon.png"]`** (26-30). So the bundler is pre-configured for NSIS but no CI step ever runs `tauri build`.
- **Signing config: ABSENT** — no `signingIdentity`, no Windows certificate thumbprint, no updater config, no `createUpdaterArtifacts` anywhere in tauri.conf.json.
- Icons exist: src-tauri/icons/{icon.ico, icon.png, 32x32.png, 128x128.png, 128x128@2x.png, 256x256.png, 1024x1024.png} (ls-verified).
- Capabilities: src-tauri/capabilities/default.json — windows ["main"], permissions ["core:default"] only.
- src-tauri crate: `diskwizard-app` (Cargo.toml:2), tauri 2.13.0 (12), tauri-build 2.8.0 (10), depends only on diskwizard-ipc (18-19 — "diskwizard-core intentionally NOT a direct dependency").
- Workspace: default-members exclude src-tauri (Linux cannot build it; root Cargo.toml:11-14); windows crate dep: core has features Win32_Storage_FileSystem, Win32_System_IO, Win32_System_Ioctl, Win32_Foundation, Win32_Security (core Cargo.toml:17-25); ipc has Win32_Storage_FileSystem only (ipc Cargo.toml:16-19). Toolchain pinned 1.100.1 (rust-toolchain.toml:4).
- **WMI/SMART/NVMe dependencies: ABSENT.** `grep -c '^name = "wmi"' Cargo.lock` = 0; no crate named smart/nvme; the only `windows` crate lock entry is the 0.62 line (Cargo.lock:3924). No `MSFT_StorageReliabilityCounter`, `SMART_RCV_DRIVE_DATA`, `IOCTL_SCSI_PASS_THROUGH`, `NVME_HEALTH_INFO_LOG` reference exists anywhere in crates/ or src-tauri (grep-verified).

---

## 7. "What must change" checklist (facts only; design is Agent F's)

### 7.1 Mocks / fabricated values to replace or re-source

1. `src-tauri/src/commands.rs:306-317` — `get_health` unconditionally returns `health-unavailable`; the single seam where real SMART data must be produced.
2. `crates/diskwizard-ipc/src/state.rs:104` — `model = format!("{} ({})", kind_of(d.kind), friendly(&d.path))`: the Device.model fabrication; real model/serial/firmware (StorageDeviceProperty/StorageDeviceIdProperty) must land in `RegisteredDevice` and flow to DTO `Device.model` (dto.rs:41) and `Device.serial` (dto.rs:42, currently `String::new()` at state.rs:302).
3. `ui/src/features/health/health-page.tsx:100-106` — healthScore formula (Math.max(88, 100−wear ?? 4) / 72 / 38) is UI-fabricated; needs a backend-sourced score or an honest derivation rule.
4. `health-page.tsx:348,353` — temperature fallbacks 35 (color threshold) and 36 (bar width denominator 75).
5. `health-page.tsx:430-434` — wear fallback literal `'2%'`.
6. `health-page.tsx:403` — hardcoded `· 512B` sector-size text (real value already on `Volume.sectorSize`, dto.rs:32).
7. `health-page.tsx:145-146` — `letter === 'C'` system-drive and bitlocker lookups are dead on the real backend (letter always None, state.rs:320; bitlocker never set).
8. `ui/src/connector/mock/mock-connector.ts:1228-1357` — the entire mock getHealth fabrication (must stay mock-only; release builds use tauri connector per AGENTS.md:26-28).
9. `state.rs:294-299` — Device.kind binary virtual/internal; contract supports usb/sd/optical (contract.ts:28) — bus type is the missing input (ABSENT today, §1.1).

### 7.2 DTO / contract seams to extend

- `DiskHealth` dto.rs:323-336 ↔ contract.ts:513-524 and `SmartAttribute` dto.rs:311-321 ↔ contract.ts:503-511 already align field-for-field; extend BOTH in lockstep (camelCase rule, CONTRIBUTING rule 9) with any new fields (e.g. firmware, bus type, NVMe-specific counters, per-field availability — all currently ABSENT).
- Wire-shape test must be added for DiskHealth/SmartAttribute in `crates/diskwizard-ipc/tests/bridge.rs` following `wire_shapes_match_the_ts_contract_exactly` (bridge.rs:301-328) — currently ABSENT for health.
- `Device` DTO (dto.rs:35-47) / `RegisteredDevice` (state.rs:53-61) need real model/serial (+ optionally firmware/bus) plumbing; `Volume.letter` (dto.rs:27) is a ready field that is always None (state.rs:320) — correlating `list_mount_points` (state.rs:1020-1077) letters to volumes is an open seam.
- Error-code surface: any new code must join the TS `ConnectorErrorCode` union (contract.ts:56-86) AND the `ERROR_CODES` allowlist (tauri-connector.ts:46-77) in the same commit (lib.rs:60-63 comment states this rule); `health-unavailable` currently in both (contract.ts:84, tauri-connector.ts:74).
- i18n: a `reasonKey` for health-unavailable does not exist (errors block en.ts:468-478 has no entry) — the error message currently renders untranslated (health-page.tsx:219).

### 7.3 Enumeration seams for correlation

- Physical-drive id is the raw path string `\\.\PhysicalDriveN` (raw.rs:351, state.rs:99) — the correlation key any SMART/IOCTL path must reuse; `get_health` receives `deviceId` which may be a device OR volume id (get_device_info resolution, state.rs:340-345) — volume→device resolution must be applied to health too (today's get_health ignores the id entirely).
- The probe loop to extend or hook: `enumerate_physical()` state.rs:79-107 (the one that keeps handles open) — geometry is already queried there via `RawDevice::open`; a second handle or an extension of `query_geometry` (raw.rs:213-298) is where StorageDeviceProperty/SMART/NVMe queries attach. `enumerate_physical_drives()` in raw.rs:377-393 is the core-level twin (currently only used by `list_devices()`, mod.rs:235-244, which the ipc crate does NOT call — state.rs:67-75 comment).
- `PHYSICAL_DRIVE_PROBE_COUNT = 32` (raw.rs:58) bounds the namespace; disk number N is available as the loop index (state.rs:80-81) for any disk-number-keyed API.
- windows-crate feature additions needed for any new IOCTL live in crates/diskwizard-core/Cargo.toml:17-25 / crates/diskwizard-ipc/Cargo.toml:16-19; **WMI would be a brand-new dependency** (ABSENT, §6) and must clear cargo-deny (§5).
- Every new Win32/WMI call requires: docs/WINDOWS-API.md row (same commit), SAFETY comment if unsafe, named constants with citations, check-windows.sh green, and the Windows CI legs (e2e.yml / device-e2e.yml) green.
- Release/installer: tauri.conf.json already targets NSIS (line 28) with icons present; a release workflow (tag-triggered, `v*` precedent in bench-release.yml:5-6) must be CREATED — none exists. Signing config ABSENT. Note `requireAdministrator` in the manifest (windows-app-manifest.xml:28) means any installer must carry the elevated manifest through the bundle step (e2e.yml:38-57 is the existing verification pattern to reuse).
