# SMART-REMAINING — integration map for finishing the SMART line (T10–T13)

Agent A research sheet, read-only pass. Date: 2026-12-02. Scope: everything
between the landed core subsystem (commits 85674d0, 4d41da0, 4f69cc6,
7228d75) and a shipped, validated, UI-visible SMART surface. No product code
was touched. Every claim cites `file:line` from the working tree at HEAD
7228d75. `UNRESOLVED` marks a fact this pass could not establish.

---

## 0. Current module state — exact public API surface

All landed code lives in `crates/diskwizard-core/src/smart/`; the module is
declared pure-Rust (mod.rs:1-14), exported as `pub mod smart` from core
lib.rs:16. **Nothing outside the smart module references it yet** (rg
`diskwizard_core::smart|smart::dispatch_all` → no matches in src-tauri,
diskwizard-ipc, or testkit). The subsystem is an island; T10 is the bridge.

### 0.1 `smart/mod.rs` — model types (all `#[serde(rename_all = "camelCase")]`)

- `enum BusType` (mod.rs:40-50): `Nvme, Sata, Sas, Ata, Usb, Sd, Raid, Virtual, Unknown`.
- `enum HealthStatus` (mod.rs:57-62): `Healthy, Warning, Critical, Unknown` — wire names `healthy|warning|critical|unknown`.
- `enum SmartSource` (mod.rs:69-74): `IoctlNvme, IoctlAta, Wmi, Composite` — wire `ioctlNvme|ioctlAta|wmi|composite` (pinned mod.rs:371-381).
- `struct AtaAttribute` (mod.rs:82-100): `id: u8, flags: u16, current/worst/threshold: Option<u8>, raw: u64, raw_bytes: [u8;6], name: Option<String>`.
- `struct NvmeHealthLog` (mod.rs:107-132): `critical_warning: u8, temperature_kelvin: u16, available_spare_percent/available_spare_threshold_percent/percentage_used: u8`, 128-bit counters as `data_units_read/data_units_written/host_read_commands/host_write_commands/controller_busy_time_minutes/power_cycles/power_on_hours/unsafe_shutdowns/media_errors/error_info_log_entry_count: u64`, `warning_/critical_composite_temperature_time_minutes: u32`, `temperature_sensors_kelvin: [Option<u16>; 8]`.
- `struct WmiCounters` (mod.rs:140-158): temperature_max_c, start_stop_cycle_count(+max), load_unload_cycle_count(+max), read/write errors total/corrected/uncorrected (u64), read/write/flush latency max ms, `manufacture_date: Option<String>` — every field Option.
- `struct SmartData` (mod.rs:165-212): `device_id: String`; identity `model/serial/firmware: Option<String>`, `bus_type: Option<BusType>`; telemetry `temperature_c/temperature_max_c: Option<u8>`, `wear_percent: Option<u8>` (0-100 remaining life), `power_on_hours/power_cycles: Option<u64>`, `health_status: Option<HealthStatus>`, `media_errors/read_errors_uncorrected/write_errors_uncorrected: Option<u64>`, `critical_warning: Option<u8>`, `available_spare_percent: Option<u8>`, `data_units_read/data_units_written/unsafe_shutdowns: Option<u64>`; whole payloads `ata_attributes: Option<Vec<AtaAttribute>>`, `nvme_health_log: Option<NvmeHealthLog>`, `wmi_counters: Option<WmiCounters>`; `source: SmartSource`, `provenance: BTreeMap<String, SmartSource>` (camelCase wire field-name keys), `unsupported_reason: Option<String>`.
- `SmartData::unsupported(device_id, reason)` (mod.rs:219-247): all-None + `health_status: Some(Unknown)` + reason — the "device still appears" state.
- `pub fn kelvin_to_celsius(u16) -> Option<u8>` (mod.rs:254-256); `pub fn counter_u128_to_u64(&[u8;16]) -> u64` (mod.rs:262-273, saturating).
- `pub const KNOWN_ATA_ATTRIBUTES: &[(u8, &str)]` (mod.rs:278-291, 12 named ids); `pub fn known_ata_name(u8)` (mod.rs:294-299).
- Wire-shape self-test `wire_shape_serializes_camel_case` (mod.rs:346-356) already pins `deviceId/healthStatus/unsupportedReason`.

### 0.2 `smart/query.rs` — pure dispatch/merge

- `struct DirectProbe` (query.rs:20-35): `bus_type, nvme_log, ata_attributes, identity: (Option<String>×3), device_number: Option<u32>, failures: Vec<String>`.
- `struct WmiProbe` (query.rs:41-52): model/serial/firmware/bus_type/is_ssd/health_status/temperature_c/power_on_hours/wear_percent + `counters: WmiCounters`.
- `pub trait SmartProviders` (query.rs:57-66): `physical_drive_paths() -> Vec<String>`, `probe_direct(&str) -> DirectProbe`, `probe_wmi() -> Result<BTreeMap<u32, WmiProbe>>`.
- `pub fn assemble(device_id: &str, direct: &DirectProbe, wmi: Option<&WmiProbe>) -> SmartData` (query.rs:119): merge rules — IOCTL wins, WMI fills None gaps, per-field provenance (query.rs:133-263), source summary (query.rs:275-281), unsupported-reason chain (query.rs:283-296).
- `pub fn dispatch_all(p: &dyn SmartProviders) -> Result<Vec<SmartData>>` (query.rs:314-324): enumerates every path, WMI `unwrap_or_default()` survives layer failure (query.rs:316), every drive appears.
- **The only `impl SmartProviders` in the tree are test fixtures** (query.rs:552 `SyntheticProviders`, query.rs:644 `WmiDead`). There is **no production Windows provider struct** — T10 must write it (see §5 gap G1).

### 0.3 parsers (pure, Linux-tested)

- `smart/nvme_log.rs`: `pub const NVME_HEALTH_LOG_BYTES` (nvme_log.rs:16), `pub fn parse_nvme_health_log(&[u8]) -> Result<NvmeHealthLog>` (nvme_log.rs:85) — checked accessors, short buffer → `Error::Parse` (nvme_log.rs:86-91).
- `smart/ata.rs`: `pub const ATA_SMART_TABLE_BYTES/ATA_ATTRIBUTE_CAPACITY` (ata.rs:17-21), `pub fn parse_ata_smart_table(&[u8]) -> Result<Vec<AtaAttribute>>` (ata.rs:46), `pub fn derived_media_errors` (ata.rs:102, ids 5|197|198), `pub fn raw_power_on_hours` (ata.rs:113, attr 9), `pub fn raw_temperature` (ata.rs:120, attr 194/190).

### 0.4 cfg(windows) providers

- `smart/win.rs` (mod.rs:26-27 gates it): `query_bus_type(path) -> Result<Option<BusType>>` (win.rs:133, STORAGE_ADAPTER_DESCRIPTOR, BusType@offset 25 derivation win.rs:171-189), `query_device_number(path) -> Result<u32>` (win.rs:195, IOCTL_STORAGE_GET_DEVICE_NUMBER), `query_device_descriptor(path) -> Result<(vendor, product, revision)>` (win.rs:215), `query_nvme_health_log(path) -> Result<NvmeHealthLog>` (win.rs:262, single-buffer 560-byte STORAGE_PROTOCOL_SPECIFIC_DATA recipe), `query_ata_smart_table(path, drive_number: u8) -> Result<Vec<AtaAttribute>>` (win.rs:339, SMART_RCV_DRIVE_DATA with locally-defined SMART_READ_DATA 0xD0, win.rs:29-34). Handle discipline: `DriveHandle` + Drop (win.rs:59-99); errors all `Error::Windows` with HRESULT.
- `smart/wmi.rs` (mod.rs:29-30 gates it): `pub const STORAGE_NAMESPACE` (wmi.rs:29), `pub struct WmiDeviceData` (wmi.rs:110-130, includes friendly_name/is_ssd/size_bytes/disk_number that WmiProbe lacks), `pub fn query_storage_wmi() -> Result<BTreeMap<u32, WmiDeviceData>>` (wmi.rs:183) — 4 raw_query calls: MSFT_PhysicalDisk, MSFT_Disk, association class, MSFT_StorageReliabilityCounter (wmi.rs:195-219); association-then-direct join by DeviceId (wmi.rs:221-301). Uses `WMIConnection::with_namespace_path` one-arg 0.18.4 API (wmi.rs:192), matching the module doc claim (wmi.rs:5-10).

### 0.5 Linux fallback

There is none, by design: `smart::win`/`smart::wmi` are `cfg(windows)` (mod.rs:26-30); on Linux the trait + `assemble`/`dispatch_all` still compile and are unit-tested with synthetic probes (query.rs:326-660). A production provider on non-Windows would return zero paths → `dispatch_all` → empty Vec (query.rs:315). The IPC layer must decide what a non-Windows `get_smart_data` returns (see §1.5).

### 0.6 deps consistency check (mission item 11)

- Cargo.toml core declares `windows 0.62.2` features `Win32_Storage_FileSystem/Win32_System_IO/Win32_System_Ioctl/Win32_Foundation/Win32_Security/Win32_Storage_Nvme/Win32_Storage_IscsiDisc` (crates/diskwizard-core/Cargo.toml:22-30) and `wmi = "0.18.4"` (Cargo.toml:36). Cargo.lock pins `wmi 0.18.4` (Cargo.lock:4162-4164) and `windows 0.62.2` (Cargo.lock:3943-3945). ✅ consistent with commit 7228d75/4f69cc6 claims.
- `wmi.rs` module doc's API claims (COMLibrary gone, one-arg with_namespace_path, raw_query DTOs, !Send connection) are exactly what the code uses (wmi.rs:24, 192, 195-219). ✅
- `win.rs` module doc claims (handle discipline, no unwrap, Error::Windows) match the code (win.rs:1-9 vs 59-99, 94-97, 122-125). ✅
- One declared-but-unused feature: `Win32_Storage_IscsiDisc` is listed "verified" for ATA_PASS_THROUGH (Cargo.toml:19-22 comment) but **no ATA passthrough code exists** — `win.rs` never imports IscsiDisc; the USB/SAT fallback from SMART-PLAN.md:155-160 is unimplemented. Harmless (feature ahead of code) but must be either implemented in T10 or the comment trimmed. ⚠

---

## 1. T10 — IPC integration map

### 1.1 Files to touch

| File | Change |
|---|---|
| `crates/diskwizard-core/src/smart/win.rs` (or new `smart/provider.rs`, cfg(windows)) | **G1 blocker**: production `struct WindowsSmartProviders` implementing `SmartProviders` (query.rs:57-66): `physical_drive_paths` = `0..device::raw::PHYSICAL_DRIVE_PROBE_COUNT` (raw.rs:58, 32) as `\\.\PhysicalDriveN`; `probe_direct` calls `query_bus_type/query_device_descriptor/query_device_number/query_nvme_health_log/query_ata_smart_table` (win.rs:133/215/195/262/339), accumulating `failures` (query.rs:34); `probe_wmi` = `query_storage_wmi` (wmi.rs:183) converted `WmiDeviceData`→`WmiProbe` (query.rs:41-52 — fields friendly_name/size_bytes/disk_number have no WmiProbe home; convert the shared subset). |
| `crates/diskwizard-ipc/src/dto.rs` | Add `HealthDevice` DTO (see §1.3); re-export/reuse core `SmartData` (it is already Serialize+Deserialize camelCase, mod.rs:163-164) — single source of truth beats mirroring 24 fields. |
| `crates/diskwizard-ipc/src/state.rs` | Add `AppState::list_health_devices()` + `AppState::get_smart_data(&str)` next to `list_devices` (state.rs:286-345). Device-id space: physical = `\\.\PhysicalDriveN` (registry `RegisteredDevice.id` comes from `DeviceDescriptor.id` = path, raw.rs:349-352; state.rs:99), images = `image:<path>` (state.rs:220). SmartData.device_id from `dispatch_all` is the same `\\.\PhysicalDriveN` string (query.rs:318-321) — ids line up with zero mapping. |
| `src-tauri/src/commands.rs` | Two new `#[tauri::command]`s (see §1.2); **reimplement `get_health`** (commands.rs:306-317 today returns the `health-unavailable` stub) on top of the same subsystem per SMART-PLAN.md:301-306, or delete it — decision in §1.5. |
| `src-tauri/src/lib.rs` | Append both commands to `invoke_handler` (lib.rs:59-97 list; insertion beside `commands::get_health` at lib.rs:86 keeps the domain grouping). |
| `crates/diskwizard-ipc/tests/bridge.rs` | Round-trip tests (§1.6). |
| `commands.rs:1-10` header | Count claim "36 ops, 37 commands" must be updated in the same commit (CONTRIBUTING.md rule 15, stale-name hygiene). |

### 1.2 Command names (CONTRIBUTING.md rule 7: snake_case, verb-first, identical on both sides; only camelCase arg keys convert)

- `get_smart_data` — Rust `fn get_smart_data(state: State<'_, Arc<AppState>>, device_id: String) -> Result<SmartData, AppError>`; JS `invoke('get_smart_data', { deviceId })` (mirrors `get_device_info`, commands.rs:50-56 + tauri-connector.ts:171).
- `list_health_devices` — Rust `fn list_health_devices(state: ...) -> Result<Vec<HealthDevice>, AppError>`; no args (mirrors `list_devices`, commands.rs:45-48).

Both wrap in `ipr(...)` (commands.rs:21-23) so `IpcError → AppError → {kind, code, message, reasonKey}` (lib.rs:22-44) is automatic.

### 1.3 DTO shapes (camelCase per rule 9; `HealthDevice` per SMART-PLAN.md:298-300)

```rust
// dto.rs — alongside DiskHealth (dto.rs:325-336)
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HealthDevice {
    pub device_id: String,          // wire deviceId — the \\.\PhysicalDriveN registry id
    pub model: Option<String>,      // real identity; None → UI renders "—"
    pub serial: Option<String>,
    pub capacity_bytes: Option<u64>,
    pub bus_type: Option<diskwizard_core::smart::BusType>,
    pub is_ssd: Option<bool>,        // WMI media_type==4 (wmi.rs:272)
    pub smart: diskwizard_core::smart::SmartData,
}
```

Wire keys the TS adapter will read: `deviceId, model, serial, capacityBytes, busType, isSsd, smart` + the SmartData camelCase surface of §0.1 (own test mod.rs:346-356). `BusType/HealthStatus/SmartSource` enum variants serialize camelCase/lowercase already (mod.rs:38-74).

### 1.4 Error-code mapping table (actual types, not the planned SmartError)

SMART-PLAN.md:114-129 designed a `SmartError` — **it was never implemented**; providers use `diskwizard_core::Error` (error.rs:14-44) and the existing `From<Error> for IpcError` (ipc/lib.rs:57-85) already covers the mapping. T10 adds only the registry-level check:

| Failure | Rust path today | ConnectorErrorCode (contract.ts:56-86) | Where produced in T10 |
|---|---|---|---|
| device id not in registry | — (new) | `device-gone` | state layer, same as get_device_info (state.rs:340-344) |
| every drive access-denied (elevation signature) | `Error::Windows{ACCESS_DENIED}` classified at state.rs:84-88, `Error::PermissionDenied` → ipc/lib.rs:77-81 | `device-permission` + reasonKey `errors.devicePermission` | preserved from enumerate_physical (state.rs:108-118) |
| NVMe/ATA buffer parse failure | `Error::Parse`/`Runlist` | `engine-parse` | ipc/lib.rs:72-73 |
| IOCTL/driver-status failures | `Error::Windows`/`Error::Device` | `engine-device` | ipc/lib.rs:75, 82 |
| transport exposes no SMART (SD card, image) | `SmartData::unsupported` (mod.rs:219-247) | **not an error** — success with `unsupportedReason` + `healthStatus:"unknown"` | assemble (query.rs:283-296) |
| non-Windows platform (dev on Linux) | — | `health-unavailable` (today's stub code, commands.rs:313-316) | recommended: keep the stub-shaped typed error when `cfg(not(windows))`, since no provider exists to even enumerate | 

No new `ConnectorErrorCode` values needed — all four planned SmartError codes map onto existing ones (SMART-PLAN.md:317-319). `tauri-connector.ts:46-77` ERROR_CODES whitelist already includes every code above, including `health-unavailable` (tauri-connector.ts:74).

### 1.5 Two decisions T10 must record in worklog.md

1. **`get_health` fate.** SMART-PLAN.md:301-306 says retain + reimplement on the subsystem "during the transition". Reimplementation notes: legacy `DiskHealth` (dto.rs:325-336 / contract.ts:513-524) has `diskClass/trimEnabled/reallocatedSectors/pendingSectors` with **no source in SmartData** — `is_ssd` exists only in WmiProbe (query.rs:46) and is never written into SmartData by `assemble` (query.rs:231-264); reallocated/pending would need attr 5/197 extraction from `ata_attributes`. UNRESOLVED: keep-and-map vs delete-and-rewire (recommended: keep returning the honest mapping only where a real source exists, else None).
2. **Non-Windows `list_health_devices`** returns the registry devices (images on Linux, state.rs:63-65 empty physical set) each with `SmartData::unsupported("no SMART surface on this platform/device")` — never a health-unavailable blanket error, so the page still lists the disks (SMART-PLAN.md:151-153 rule 5).

### 1.6 Bridge round-trip tests to add (CONTRIBUTING.md rule 10; pattern = bridge.rs:301-328)

1. `SmartData` full round-trip: `serde_json::to_string` → `from_str`, assert exact keys `deviceId, healthStatus:"unknown", unsupportedReason, provenance.{"temperatureC":"ioctlNvme"}, temperatureC:null` (camelCase pinning; extend the mod.rs:346-356 self-test into the cross-crate one).
2. `AtaAttribute` wire: `{"id":5,"flags":0,"current":100,"worst":100,"threshold":null,"raw":4,"rawBytes":[4,0,0,0,0,0],"name":"Reallocated Sectors Count"}` — `rawBytes` array and `name:null` for vendor ids (mod.rs:94-99).
3. `NvmeHealthLog` wire: `temperatureSensorsKelvin:[null,...×8]`, `percentageUsed`, `criticalWarning`.
4. `WmiCounters` wire incl. `manufactureDate` string (mod.rs:155-157).
5. `HealthDevice` wire: nested `smart` object; `busType:"nvme"`; `isSsd:true`.
6. If `get_health` is kept: `DiskHealth` wire pinning (never had one — bridge.rs only pins RecoverySelection/BadSectorRange, bridge.rs:301-328).
7. Linux-runnable behavior test: `AppState::get_smart_data` on a registered image id returns the unsupported state (reason string), `list_health_devices` lists it (uses `register_image` like bridge.rs:36-38 setup).

---

## 2. T11 — UI map

### 2.1 health-page.tsx rewire, point-by-point (ui/src/features/health/health-page.tsx)

Removed:
- **Synthetic health score** at health-page.tsx:101-106 (`status==='good' ? max(88, 100−wear) : 72 : 38`) and the gauge math ringCircumference/ringOffset (:107-108) + the circular SVG gauge (:239-274) — SMART-PLAN.md:110-112 mandates removal; no percentage gauge.
- Fabricated `'2%'` wear fallback at health-page.tsx:434 (the `: '2%'` else-branch) → `'—'`.
- Hard-coded `'512B'` at health-page.tsx:403 (real sector size exists on Volume.sectorSize, contract.ts:121).
- `SN:` from `selectedDevice.serial` (health-page.tsx:299-301) — Device.serial is always `""` from the registry (state.rs:302) → use `smart.serial` (WMI MSFT_Disk.SerialNumber, wmi.rs:58-59) with "—" fallback.

Added (data source: `smart = useSmartData(deviceId)` + `listHealthDevices` for cards; keep `useHealth` only if get_health is retained):
- Status badge: `smart.healthStatus` `healthy|warning|critical|unknown` (mod.rs:57-62) replacing the 3-way `good/caution/bad` (health-page.tsx:277-295); new i18n keys `health.statusUnknown` etc. (en.ts:381-383 currently has only Good/Caution/Poor).
- Temperature tile (existing markup health-page.tsx:328-358) fed by `smart.temperatureC`, max from `smart.temperatureMaxC` when present.
- Power-on hours tile (:360-382) from `smart.powerOnHours` (+ `powerCycles`).
- Class/wear tile (:384-437): `busType` badge, `wearPercent` (0-100 remaining), NVMe `availableSparePercent`; drop `trimEnabled` (no provider — see §5 R13).
- **ATA attribute table** (:441-535, existing Table): rows from `smart.ataAttributes` — add a `flags` column or keep 6-col; `threshold` renders `—` (always None, ata.rs:84-88 C9); `status` pill becomes honest: unknown ids get '—' not 'ok' (current mock logic mock-connector.ts:1259-1339 fabricates ok/failing; real table carries no threshold to compare against).
- **NVMe log card (new)**: criticalWarning bitfield + decoded flags (bits documented mod.rs:186-189), dataUnitsRead/Written, unsafeShutdowns, mediaErrors, sensor list from `temperatureSensorsKelvin`.
- **WMI counters card (new)**: read/write uncorrected, latencies, start/stop + load/unload cycles, manufactureDate verbatim (mod.rs:140-158).
- **Per-field provenance chips** from `smart.provenance` (mod.rs:201-207): chip per rendered field labelled `ioctlNvme / ioctlAta / wmi / composite`.
- **unsupported_reason state (new)**: when `smart.unsupportedReason` is set render the "Not available on this transport" EmptyState with the failure-chain reason (query.rs:283-296) — the disk card still listed (SMART-PLAN.md:329-331; session prompt session-smart-implementation-prompt.md:105-109).
- Refresh button stays (health-page.tsx:123-134); 60 s auto-refresh is a UI timer on the query (SMART-PLAN.md:307-311 — no new IPC channel).

### 2.2 Connector changes (ui/src/connector/contract.ts + tauri-connector.ts + mock-connector.ts)

- contract.ts: add TS mirrors `SmartData, AtaAttributeDto, NvmeHealthLog, WmiCounters, BusType, SmartSource, HealthDevice` (§0.1 shapes); extend `HealthDomain` (contract.ts:526-528) with `getSmartData(deviceId: string): Promise<SmartData>` and `listHealthDevices(): Promise<readonly HealthDevice[]>`. Keep `DiskHealth/SmartAttribute` (contract.ts:501-524) only if get_health is retained.
- tauri-connector.ts: `health.getSmartData: (deviceId) => call<SmartData>('get_smart_data', { deviceId })`, `listHealthDevices: async () => [...(await call<readonly HealthDevice[]>('list_health_devices'))]` — exact patterns tauri-connector.ts:315-317 and :345-347 (array-spread for readonly wire arrays).
- mock-connector.ts: **dev-gated by construction** — mock is only reachable when `VITE_CONNECTOR=mock` (default), never in release (connector/index.ts:17-31; AGENTS.md:26-28; e2e.yml:31-34 builds the shipped bundle with `VITE_CONNECTOR=tauri`). Requirements: deterministic synthetic `SmartData` per mock seed (rng pattern mock-connector.ts:1229-1356), including one device with `unsupportedReason` set + `healthStatus:'unknown'` (SD-card scenario) so the UI's unsupported state is test-covered; existing `getHealth` mock stays for the UI suite (SMART-PLAN.md:305-306).
- queries: `ui/src/queries/health.ts:5-13` add `useSmartData` (+ `refetchInterval: 60_000` if auto-refresh adopted); `queryKeys.health` already keyed by deviceId (queries/client.ts:36) — add `queryKeys.smartData` alongside.

### 2.3 Tests to keep green / extend

- `ui/tests/reference-surfaces.test.tsx:77-78` renders HealthPage and expects the "Disk health" heading — keep the heading, update assertions for removed gauge.
- `ui/tests/connector-mock.test.ts:511-530` (health & repair describe) — add mock `getSmartData/listHealthDevices` cases incl. the unsupported-state one.
- `ui/tests/route-fade.test.tsx:59` only navigates — unaffected.
- i18n parity (`ui/tests/i18n-parity.test.ts`) — every new `health.*` key must land in `en.ts` **and** `zh-CN.ts` (en.ts:378-407 is the current block).

---

## 3. T12 — smart-e2e.yml design (repo conventions: name → `on:` block → `permissions: contents: read` → windows-latest job → timeout-minutes → checkout@v4 → rustup component add → build → pwsh script steps → upload-artifact@v4 `if: always()`)

Modeled on device-e2e.yml:1-53 (the real-hardware precedent) and fuzz.yml's workflow_dispatch (fuzz.yml:1-7):

```yaml
name: smart-e2e
on:
  push:
    branches: [main]
  workflow_dispatch:
permissions:
  contents: read
jobs:
  windows-smart-e2e:
    runs-on: windows-latest
    timeout-minutes: 30
    steps:
      - uses: actions/checkout@v4
      - run: rustup component add rustfmt clippy          # ci.yml:32 / device-e2e.yml:25 precedent
      - name: Build dw-smart (release)
        run: cargo build --release -p diskwizard-testkit  # or a new bin; needs the T10 provider
      - name: "Enumerate real disks; dump raw IOCTL buffers + parsed SmartData as JSON"
        run: pwsh -File crates/diskwizard-testkit/windows-e2e/smart.ps1
             -DwSmartExe "target\release\dw-smart.exe" -ResultsDir "dw-smart-results"
      - name: "Cross-check: Get-PhysicalDisk + Get-StorageReliabilityCounter"
        # same PowerShell session, same machine (SMART-PLAN.md:348-349)
      - name: "Independent comparison: smartctl (choco install smartmontools)"
        # availability recorded truthfully when not installable (SMART-PLAN.md:349-351)
      - name: "No-drive-omitted gate"
        # assert every Get-PhysicalDisk device appears in list_health_devices output
        # (SMART-PLAN.md:360-361)
      - name: Upload smart-e2e results
        if: always()                                       # device-e2e.yml:47-52 failure-evidence rule
        uses: actions/upload-artifact@v4
        with:
          name: smart-e2e-results
          path: dw-smart-results/
```

Runner-vehicle decision (UNRESOLVED): extend `dw-e2e` with a `smart` subcommand (dw-e2e.rs:11-17 command list) or a sibling bin `dw-smart` in testkit — either way the binary calls the **production** `WindowsSmartProviders` from T10 (G1), never a test fixture. Evidence later lands under `worklog/VALIDATION/SMART/` per-disk (SMART-PLAN.md:352) — committed by the follow-up session; runners don't push. Note: Azure runners' data disks vary (SMART-PLAN.md:341-343) — assertions must accept "parsed data OR typed unsupported reason" as pass; fabricated values are the only failure mode.

---

## 4. T13 — OS matrix skeleton (worklog/SMART-MATRIX.md per SMART-PLAN.md:353-359)

| Device class \ OS | Windows 7 | Windows 10 | Windows 11 |
|---|---|---|---|
| **NVMe** | namespace absent → truthful unsupported (C11, SMART-PLAN.md:34) | IOCTL NVMe log + WMI counters — runner evidence (smart-e2e) | same as Win10 |
| **SATA SSD** | unsupported (toolchain + namespace) | SMART_RCV_DRIVE_DATA + WMI wear | same |
| **SATA HDD** | unsupported | ATA table + WMI counters | same |
| **USB-bridged** | unsupported | PENDING — needs user hardware; SAT fallback unimplemented (§5 G3) | PENDING |
| **SD card** | unsupported | expected `unsupportedReason` state (no SMART surface) — PENDING user hardware | PENDING |
| **RAID/VHD** | unsupported | WMI-only path expected — PENDING | PENDING |

Cell format per SMART-PLAN.md:356-359: what works / what the reference product does / what DiskWizard does, with citations (REF sheets) — reference-product column sources are already digested in SMART-PLAN §0–§3; cells stay PENDING until smart-e2e + user runbook (T16) evidence exists. Win7 column is the documented truthful-unsupported stance (C11; docs/ROADMAP.md toolchain limit).

---

## 5. Gaps / risks (each with file:line)

- **G1 (blocker, T10):** no production `impl SmartProviders` — only test fixtures (query.rs:552, 644). The whole IPC/UI line is unreachable until a `WindowsSmartProviders` wires win.rs:133/195/215/262/339 + wmi.rs:183 into the trait.
- **G2:** `SmartError` (SMART-PLAN.md:114-129) was never built; error surface is core `Error` (error.rs:14-44) → IpcError (ipc/lib.rs:57-85). Divergence to document: TransportUnsupported is a **success** with `unsupportedReason` (mod.rs:207-211, query.rs:283-296), not `health-unavailable`; the stub code (commands.rs:313-316) remains the only place emitting `health-unavailable`.
- **G3:** USB/SAT ATA-passthrough fallback (SMART-PLAN.md:155-160) unimplemented; `Win32_Storage_IscsiDisc` feature declared but unused (Cargo.toml:22-30 vs win.rs imports:13-27). USB-bridged matrix cells stay PENDING.
- **G4:** `WmiDeviceData` vs `WmiProbe` field skew (wmi.rs:110-130 vs query.rs:41-52): friendly_name, size_bytes, disk_number dropped in conversion; `is_ssd` reaches neither SmartData nor any DTO (assemble query.rs:231-264 never reads it) — decide its home in T10 (HealthDevice.isSsd per §1.3).
- **G5:** docs/WINDOWS-API.md table (docs/WINDOWS-API.md:37-47) has **no rows** for the new calls: WMI namespace queries (wmi.rs:192-219), IOCTL_STORAGE_QUERY_PROPERTY adapter/device/protocol-specific uses (win.rs:133-157, 215-255, 262-332), IOCTL_STORAGE_GET_DEVICE_NUMBER (win.rs:195-209), SMART_RCV_DRIVE_DATA (win.rs:339-380). CONTRIBUTING.md:108-111 requires the rows in the same commit.
- **G6:** BusType 15 is `Sd` in the adapter-descriptor domain (win.rs:186, mod.rs:35-36) but mapped `15|16 → Virtual` in the WMI domain (wmi.rs:143). Both cite their sheets; the unified enum makes this observable — cross-check on hardware in smart-e2e, record in the matrix.
- **G7:** state.rs still fabricates model `"Physical Disk (PhysicalDriveN)"` + empty serial (state.rs:104, :302) — SMART-PLAN.md:272-277 wanted descriptor/WMI identity in the Device listing. Core pieces exist (win.rs:215, wmi.rs:57-64) but state.rs was never touched — either enrich in T10 or render identity from SmartData in T11.
- **G8:** WMI power_on_hours is UInt16-capped (wmi.rs:89, widened at wmi.rs:280) — document in the matrix (SMART-PLAN.md:214 already notes the cap).
- **G9:** commands.rs:1-10 header counts + lib.rs:59-97 invoke_handler must be updated atomically with the new commands (rule 15, commands.rs:1-2 "36 ops, 37 commands").
- **G10:** health-page.tsx:101-106 synthetic score, :434 `'2%'` fallback, :403 `'512B'` — all fabricated values that must die in T11 (SMART-PLAN.md:110-112).
- **R11:** `trimEnabled` (dto.rs:332 / contract.ts:520) has no provider anywhere in the SMART stack — if get_health is kept it must be `None` (truthful), never simulated.
- **R12:** Legacy `DiskHealth.temperatureC` is `f64` (dto.rs:328) vs SmartData `Option<u8>` (mod.rs:171) — conversion point if get_health is reimplemented.
- **R13:** direct WQL enumeration of MSFT_StorageReliabilityCounter remains UNVERIFIED on real hardware (wmi.rs:12-20 comment; SMART-PLAN.md:390) — smart-e2e must record which route produced data.
- **R14:** UNRESOLVED — whether `wmi` crate compiles cleanly under msvc with the pinned windows 0.62.2 in this workspace (upstream CI says yes, REF-RUST-CRATES §d per Cargo.toml:31-35; not yet proven in-repo: no commit has built it on the Windows runner since 7228d75 — first ci.yml windows run post-landing is the proof).
