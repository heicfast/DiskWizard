# SMART-PLAN — Hybrid SMART subsystem: dispatch, fallback, availability matrix, IPC contract

Agent F, Phase 0 cross-reference plan. Date: 2026-12-02. Status: **GATE
DOCUMENT** — no implementation code lands before this is pushed (validation
gate 1). Inputs: the five Phase-0 sheets produced this session
(`PRODUCT-HEALTH-SURFACE.md`, `REF-NVME-LOG.md`, `REF-ATA-SMART.md`,
`REF-WMI-COUNTERS.md`, `REF-RUST-CRATES.md`), each fact verified against
fetched learn.microsoft.com pages or shipped crate sources (windows 0.62.2 /
wmi 0.18.4 tarballs). Where the session prompt's assumptions disagreed with
the verified record, the record wins and the correction is named below.

Sandbox honesty: this sandbox is Linux. Windows-real-hardware evidence comes
from the repository's GitHub Windows runners (`ci.yml` windows job,
`e2e.yml`, `device-e2e.yml` — real Azure disks) plus a runbook for the
user's test machine. Anything not yet exercised on hardware is marked
PENDING, never fabricated.

---

## 0. Corrections to the session prompt (from verified research)

| # | Session prompt said | Verified reality (source) |
|---|---|---|
| C1 | NVME_HEALTH_INFO_LOG is in winioctl.h / `Win32::System::Ioctl` | It is **nvme.h** / `windows::Win32::Storage::Nvme` (feature `Win32_Storage_Nvme`); the winioctl URL 404s (REF-NVME-LOG §0.1) |
| C2 | Field names `CompositeTemperature`, `HostWriteCommands`, `PowerCycles`, `MediaAndDataIntegrityErrors`, `NumberOfErrorLogEntries`, `Reserved[32]` | Real names: `Temperature[2]`, `HostWrittenCommands`, `PowerCycle`, `MediaErrors`, `ErrorInfoLogEntryCount`, `Reserved0[26]`+`Reserved1[296]` (REF-NVME-LOG §0.2) |
| C3 | `MSFT_PhysicalDisk.GetReliabilityCounter()` method | **No such method** on MSFT_PhysicalDisk (methods table + MOF source checked). The documented route is the association classes `MSFT_PhysicalDiskToStorageReliabilityCounter` / `MSFT_DiskToStorageReliabilityCounter`; the PowerShell cmdlet is pipeline-parameter-only (REF-WMI-COUNTERS §2) |
| C4 | BusType 7=NVMe | **17=NVMe, 7=USB, 11=SATA, 10=SAS** (REF-WMI-COUNTERS §2; windows crate `BusTypeNvme(17)` — REF-RUST-CRATES §b) |
| C5 | HealthStatus 4=Unknown | **5=Unknown** (0 Healthy, 1 Warning, 2 Unhealthy) (REF-WMI-COUNTERS §2) |
| C6 | ManufactureDate is DMTF datetime | It is a **String** "Year: 2011 Week: 33" (REF-WMI-COUNTERS §1) |
| C7 | `wmi` crate: `WMIConnection::new(COMLibrary::new()?)` | **COMLibrary is gone in 0.18.x**. 0.18.4 API: `WMIConnection::with_namespace_path("ROOT\\Microsoft\\Windows\\Storage")` (one arg), `raw_query::<T>() -> WMIResult<Vec<T>>`; connection is `!Send` (REF-RUST-CRATES §d) |
| C8 | `IOCTL_ATA_PASS_THROUGH_EX` for USB bridges | The IOCTL constant **does not exist** — it is `IOCTL_ATA_PASS_THROUGH` (or `_DIRECT`) + the `ATA_PASS_THROUGH_EX` **struct**, feature `Win32_Storage_IscsiDisc` (REF-RUST-CRATES §b) |
| C9 | SMART thresholds readable alongside attributes | Threshold response layout (0xD1) is **undocumented by Microsoft**; thresholds will be `None` unless a genuine 0xD1 read parses (REF-ATA-SMART §6) |
| C10 | SMART_READ_DATA constant available | **Absent from windows 0.62.2** — define locally (0xD0) with citation; SMART_CMD (0xB0) and the cylinder constants 0x4F/0xC2 DO exist in the crate (REF-ATA-SMART §2) |
| C11 | Windows 7 in the OS matrix | Storage WMI namespace is **Windows 8+**; and the repo's ROADMAP already records that current stable Rust cannot target Win7 (tier-3). Win7 column = truthful "not supported by the toolchain / namespace absent" (REF-WMI-COUNTERS §4; docs/ROADMAP.md) |
| C12 | `SENDCMDINPARAMS` output is "SENDCMDOUTPARAMS followed by the 512-byte table" | True, with the documented sizing rule: output buffer ≥ `sizeof(SENDCMDOUTPARAMS) - 1 + 512` bytes; SENDCMDOUTPARAMS is packed(1) (REF-ATA-SMART §1-3) |

---

## 1. Architecture — one unified model, three providers, truthful provenance

```
                    ┌─────────────────────────────────────────────┐
                    │  crates/diskwizard-core/src/smart/          │
                    │  SmartData (unified, all-Option, serde)     │
                    │  SmartSource provenance enum                │
                    │  pure parsers (no Win32):                   │
                    │   nvme_log.rs  parse_nvme_health_log(&[u8]) │
                    │   ata.rs      parse_ata_smart_table(&[u8])  │
                    │   merge.rs    merge(base, wmi) -> composite │
                    └───────────────▲─────────────────────────────┘
                                    │ parsed structs
        ┌───────────────────────────┼──────────────────────────────┐
        │ cfg(windows) providers (diskwizard-core/src/smart/win/)  │
        │  nvme.rs   IOCTL_STORAGE_QUERY_PROPERTY → NVMe health log│
        │  ata.rs    SMART_RCV_DRIVE_DATA (0xB0/D0) → attr table   │
        │  wmi.rs    wmi crate → MSFT_* reliability counters      │
        │  query.rs  orchestrator: dispatch + fallback + merge     │
        └───────────────────────────┴──────────────────────────────┘
```

**Key rule (why the parsers are pure Rust):** every byte-level parser runs
on Linux in `cargo test` against synthetic/captured buffers — the same
discipline as the NTFS engine (AGENTS.md architecture paragraph). The Win32
call sites stay thin, `cfg(windows)`, and are compile-verified from Linux
via `scripts/dev/check-windows.sh` (proven this session) and exercised for
real on the Windows runners.

### 1.1 Unified model — `SmartData`

Lives in `crates/diskwizard-core/src/smart/mod.rs`, pure Rust, serde
Serialize+Deserialize (round-trip testable in bridge.rs per CONTRIBUTING
rule 10). Every field `Option<T>`: a missing field is a truthful `None`,
never zero. Field list follows the session prompt's Phase-1 struct with the
research corrections applied (u16 Kelvin sensors as `Option<[u16; 8]>`;
wear `Option<u8>` 0-100; `HealthStatus` enum Healthy/Warning/Critical/
Unknown; `SmartSource` enum IoctlNvme/IoctlAta/Wmi/Composite).

**Provenance is field-granular, not just struct-granular.** A parallel
`FieldSource` map (`HashMap<String, SmartSource>` keyed by field name,
built by the merge layer) records which provider produced each non-None
field; the UI renders it per section and per tile ("NVMe health log",
"ATA SMART", "WMI reliability counter"). The struct-level `source` remains
the summary (Composite when >1 provider contributed).

**Cross-provider field derivation (all cited, no invention):**
- `wear_percent`: NVMe → `100 - PercentageUsed` only when
  `PercentageUsed <= 100` (NVMe spec: 100 = expected end-of-life; values
  above are valid device states meaning "exceeded", wear stays None);
  WMI → `Wear` (UInt8 %). ATA → **None** (attribute 231/177/233 are
  vendor-specific; presented raw in `ata_attributes`, never interpreted).
- `media_errors`: NVMe → `MediaErrors` u128→u64 with bounds check
  (saturate at u64::MAX with the fact recorded, never silently truncate
  below); ATA → `Reallocated(5) + CurrentPending(197) + OfflineUncorrectable(198)`
  summed raw values, marked with the derivation in the provenance detail;
  WMI → None (WMI has read/write error counters instead).
- `temperature_c`: NVMe composite `Temperature` Kelvin − 273
  (REF-NVME-LOG §5: docs' worked example "subtract 273"); ATA attribute
  194 (or 190 as fallback when 194 absent — both are the documented
  temperature attributes; the choice is recorded in provenance); WMI
  `Temperature` (Celsius, UInt8).
- `health_status` (priority order): NVMe `CriticalWarning != 0` →
  Warning/Critical by bit (bits: 0 AvailableSpaceLow, 1
  TemperatureThreshold, 2 ReliabilityDegraded → Warning; 3 ReadOnly, 4
  VolatileMemoryBackupDeviceFailed → Critical per the docs' severity
  language — recorded as interpretation, the bitfield itself is displayed
  verbatim too); ATA → attribute status logic ONLY as "Warning when
  reallocated/pending/uncorrectable > 0" (conservative, documented in the
  matrix; never a green percentage); WMI → PhysicalDisk HealthStatus
  enum (0/1/2/5). When no provider yields a status → Unknown.
- **No synthetic health score.** The existing UI's
  `healthScore = max(88, 100−wear)` fabrication (health-page.tsx:100-106)
  is REMOVED. The gauge is replaced by a status badge + real values.

### 1.2 Error model — `SmartError` (diskwizard-core::smart)

Typed, thiserror, mapped 1:1 onto the connector's existing code strings
(CONTRIBUTING rule 6 — Rust may emit only codes in the TS union):

| Rust variant | ConnectorErrorCode | Meaning |
|---|---|---|
| DeviceNotFound { device_id } | `device-gone` | id not in the registry |
| AccessDenied { operation } | `device-permission` | ERROR_ACCESS_DENIED — elevation required (ADR-0002) |
| TransportUnsupported { bus, reason } | `health-unavailable` | no provider applies / all failed for this transport — the reason string carries the per-path failure chain |
| ParseFailed { field, detail } | `engine-parse` | buffer shorter than layout / structurally invalid — parse boundary, never a guess |

`unsupported_reason` on SmartData (a non-error state) covers "the device
enumerates and shows, but this transport exposes no SMART data" — e.g.
SD card readers. That is a **success** returning sparse SmartData with
`health_status: Unknown`, not an Err.

---

## 2. Dispatch strategy

### 2.1 Probe order per device

```
enumerate every \\.\PhysicalDrive0..31 that opens            (existing seam, state.rs)
for each device:
  1. STORAGE_ADAPTER_DESCRIPTOR (StorageAdapterProperty)  → BusType     [cheapest probe, REF-NVME-LOG §3]
  2. IOCTL path by bus type:
       BusTypeNvme(17)        → NVMe health log query (§2.2)
       BusTypeAta(3)/Sata(11)/Scsi/Raid/Usb(7)/Sas(10)/SD → ATA SMART_RCV_DRIVE_DATA (§2.3)
  3. WMI path (§3) — ALWAYS run for enrichment AND fallback:
       - merge non-null reliability-counter fields (temperature, wear,
         power-on hours, error counts, start/stop, load/unload, latencies)
       - merge PhysicalDisk identity (FriendlyName, Model on MSFT_Disk,
         SerialNumber, FirmwareVersion) when the IOCTL descriptor lacked it
  4. merge (pure fn): IOCTL fields win on conflict (fresher, transport-direct);
     WMI fills None fields only; every merge records provenance
  5. if BOTH paths errored → SmartData { unsupported_reason: the failure chain,
     health_status: Unknown } — device still listed (never disappears)
```

ATA passthrough via `IOCTL_ATA_PASS_THROUGH` + `ATA_PASS_THROUGH_EX`
(feature `Win32_Storage_IscsiDisc`) is implemented as the **USB/SAT
fallback within step 2** when `SMART_RCV_DRIVE_DATA` fails on a
USB/SCSI-bus device (community-documented need, REF-ATA-SMART §8 — the
"USB bridges need ATA passthrough" claim itself is marked for on-hardware
verification, not asserted as fact).

### 2.2 NVMe health log query (IOCTL)

Single buffer, trailing-array pattern (REF-RUST-CRATES §c — 0.62.2
`STORAGE_PROPERTY_QUERY` has NO union; the protocol data follows the
header in the same allocation):

- Input: `STORAGE_PROPERTY_QUERY { PropertyId:
  StorageDeviceProtocolSpecificProperty(50), QueryType:
  PropertyStandardQuery }` immediately followed by
  `STORAGE_PROTOCOL_SPECIFIC_DATA { ProtocolType: ProtocolTypeNvme(3),
  DataType: NVMeDataTypeLogPage(2), ProtocolDataRequestValue:
  NVME_LOG_PAGE_HEALTH_INFO(2), ProtocolDataRequestSubValue: 0,
  ProtocolDataOffset: size_of::<STORAGE_PROTOCOL_SPECIFIC_DATA>(),
  ProtocolDataLength: 512 }`. Buffer length = 8 + 40 + 512.
- Output: same buffer rewritten; the 512-byte NVME_HEALTH_INFO_LOG begins
  at `ProtocolDataOffset` bytes into the STORAGE_PROTOCOL_SPECIFIC_DATA
  (REF-NVME-LOG §2, Working-with-NVMe page pattern).
- Parse with the pure parser from the byte slice; every field via checked
  reads; u128 counters (`DataUnitRead` [u8;16] LE etc.) → u64 with
  bounds check. Kelvin → Celsius on `Temperature` and each non-zero
  `TemperatureSensor1..8` (0 = sensor not implemented, stays None).
- `critical_warning` exposed raw (bitfield) AND decoded to named flags
  for the UI; both are real data.

### 2.3 ATA SMART attributes (IOCTL)

- `SMART_RCV_DRIVE_DATA` (0x0007C088 — CTL_CODE verified, REF-ATA-SMART §1)
  with `SENDCMDINPARAMS { irDriveRegs: IDEREGS { bCommandReg: SMART_CMD
  (0xB0, crate const), bFeaturesReg: SMART_READ_DATA (0xD0, local const
  with citation), bCylLowReg: SMART_CYL_LOW (0x4F), bCylHighReg:
  SMART_CYL_HI (0xC2) }, bDriveNumber: disk number, cBufferSize: 512 }`.
- Output buffer ≥ `sizeof(SENDCMDOUTPARAMS) - 1 + 512` = 528 bytes
  (packed(1) — the crate struct is `#[repr(packed)]`; we never take
  references into it, only `ptr::addr_of` / copies — SAFETY comment in
  code, per CONTRIBUTING "Every unsafe block carries a SAFETY comment").
- The 512-byte table: attributes start at offset 2, 30 entries × 12 bytes
  (id, flags LE u16, current, worst, raw[6] LE, reserved), terminator =
  id 0 (ATA-spec/community-documented layout — REF-ATA-SMART §4, cited).
- Known IDs get names (5/9/12/187/194/196/197/198/199 + 190 airflow);
  ALL attributes (known and unknown) are preserved in `ata_attributes`
  with raw bytes for verbatim display. Thresholds: None unless a real
  0xD1 read parses (C9).
- Buffer health checks: version word sanity (non-zero, common values
  recorded), driver status `bDriverError == 0` else ParseFailed/Transport.

### 2.4 Why IOCTL first (and what each path uniquely provides)

| Field | NVMe IOCTL | ATA IOCTL | WMI counters |
|---|---|---|---|
| model/serial/firmware | descriptor+identify | descriptor | MSFT_Disk/PhysicalDisk |
| temperature | ✔ composite+8 sensors | ✔ attr 194/190 | ✔ (+TemperatureMax) |
| wear | ✔ 100−PercentageUsed | ✘ (vendor raw) | ✔ Wear |
| power_on_hours | ✔ u128 | ✔ attr 9 raw | ✔ (UInt16 cap 65535) |
| power_cycles | ✔ u128 | ✔ attr 12 raw | ✘ (start/stop cycles ≈ different semantic — HDD spindle) |
| media_errors | ✔ | ✔ 5+197+198 (derived) | ✘ |
| read/write errors uncorrected | ✘ | ✘ | ✔ UInt64 |
| unsafe_shutdowns | ✔ | ✘ | ✘ |
| available_spare | ✔ | ✘ | ✘ |
| critical_warning | ✔ | ✘ | ✘ |
| data units read/written | ✔ | ✘ (attr 241/242 vendor-ish → raw only) | ✘ |
| latencies (read/write/flush max) | ✘ | ✘ | ✔ (ms) |
| start/stop + load/unload cycles | ✘ | ✔ raw 193-ish (vendor) | ✔ documented counters |

The dispatch tries IOCTL first for detail and freshness; WMI always runs
to fill the gaps (error counters, TemperatureMax, latencies) and to cover
transports where the direct path fails (RAID volumes, some USB bridges).

---

## 3. WMI path (wmi crate 0.18.4)

- Namespace: `ROOT\Microsoft\Windows\Storage`, connection per query call
  (connection is `!Send`, C7) — created on the calling thread inside the
  command handler; no long-lived connection in AppState.
- Queries (raw_query, serde DTOs, Option<T> nullables):
  1. `SELECT * FROM MSFT_PhysicalDisk` → DeviceId (string disk number),
     FriendlyName, SerialNumber, BusType (17/11/10/7…), MediaType
     (3 HDD/4 SSD/5 SCM), HealthStatus, SpindleSpeed, Size.
  2. `SELECT * FROM MSFT_Disk` → Number, Model, FirmwareVersion,
     SerialNumber (identity enrichment; MSFT_PhysicalDisk lacks Model — C3).
  3. Reliability counters via the **documented association route**:
     `SELECT * FROM MSFT_PhysicalDiskToStorageReliabilityCounter` (REF-WMI-
     COUNTERS §2) joining Antecedent/Dependent object paths; PLUS a direct
     `SELECT * FROM MSFT_StorageReliabilityCounter` attempt (its
     enumerability is UNVERIFIED — the code tries association first, falls
     back to direct query, records which route succeeded in provenance;
     both failing = WMI path contributes nothing, truthfully).
  4. Counter DTO: every documented property (Temperature, TemperatureMax,
     Wear, PowerOnHours, StartStopCycleCount(Max), LoadUnloadCycleCount(Max),
     ReadErrorsTotal/Corrected/Uncorrected, WriteErrors*, ReadLatencyMax,
     WriteLatencyMax, FlushLatencyMax, ManufactureDate String) — mapped
     into SmartData + a `wmi_counters` extension section for the fields
     with no SmartData home (latencies, start/stop, load/unload,
     manufacture date) so nothing the API offers is silently dropped.
- COM init: automatic in 0.18.4 (`CoIncrementMTAUsage` when needed); on
  failure → WMI path reports its error into the chain (never panics).
- Privileges: PhysicalDrive handles are admin-gated (CreateFileW docs);
  the WMI reads' elevation need is community-reported only (REF-WMI-
  COUNTERS §4) — the app already runs requireAdministrator (ADR-0002),
  so both paths run elevated in the shipped app; recorded in the matrix.

---

## 4. Enumeration & correlation (Phase 4)

- Existing seam kept: `enumerate_physical()` probes `\\.\PhysicalDrive0..31`
  (PRODUCT-HEALTH-SURFACE §1). Additions, in the same pass:
  - `IOCTL_STORAGE_GET_DEVICE_NUMBER` per opened drive → authoritative
    `STORAGE_DEVICE_NUMBER.DeviceNumber` (join key, not string parsing).
  - `STORAGE_DEVICE_DESCRIPTOR` (StorageDeviceProperty query) → VendorId/
    ProductId/Revision strings + BusType — replaces the fabricated
    `"Physical Disk (PhysicalDriveN)"` model string and the empty serial
    (PRODUCT-HEALTH-SURFACE §1/§4) with real identity where the OS
    exposes it; when the descriptor carries no strings, the WMI
    MSFT_Disk/MSFT_PhysicalDisk identity fills in; both absent → None
    rendered as "—", never a placeholder.
- Correlation chain: `\\.\PhysicalDriveN` → IOCTL device number →
  `MSFT_PhysicalDisk.DeviceId` (string of the number) → association →
  counter instance. Numbers are not stable across reboots (documented) —
  correlation is rebuilt per query, never cached across sessions.
- **Every disk appears.** A drive with zero SMART sources stays in the
  list with `health_status: Unknown` + `unsupported_reason`. The
  "fully denied" elevation signature (existing `device-permission` typed
  error) is preserved unchanged.

---

## 5. IPC contract (Phase 5) — extends the existing connector contract

New commands (snake_case, verb-first, camelCase args — CONTRIBUTING rule 7):

```text
get_smart_data(device_id: String) -> SmartData            // throws SmartError codes
list_health_devices() -> Vec<HealthDevice>                // every physical disk
```

- `HealthDevice { device: Device-shaped summary (id, model, serial,
  capacity, busType, mediaType), smart: SmartData }` — one call powers
  the whole page (list + detail), keeping the UI to a single round trip.
- The existing `get_health(device_id) -> DiskHealth` command and its DTO
  are **retained for compatibility** during the transition and reimplemented
  on top of the same subsystem (real data, same shape, `attributes` =
  ATA table when present); the UI's Health page moves to the new
  commands. Mock connector's `getHealth` stays for the UI test suite
  (dev-gated, VITE_CONNECTOR=mock — no mock in release, AGENTS.md).
- `subscribe_smart_updates`: **deferred** — the reference product's
  health surface is on-demand (refresh button); auto-refresh at a sane
  default (60 s, matching the UI's existing staleTime) is a UI-level
  timer on `useHealth`-style queries, not a new IPC channel. Choice
  documented here; no invented event names.
- Errors: `SmartError` mapped to existing connector codes (§1.2 table);
  the UI renders reasonKey'd, themed, in-app error surfaces
  (EmptyState/Toast — no console, no shell, no system dialog).
- Wire-shape tests: SmartData/HealthDevice/AtaAttribute/NvmeSensors DTOs
  round-tripped in `crates/diskwizard-ipc/tests/bridge.rs` with exact
  camelCase keys (CONTRIBUTING rule 10). TS types added to
  `ui/src/connector/contract.ts`; no new ConnectorErrorCode values
  needed (all four map to existing codes).

## 5.1 UI rewire summary (detail lands with T11)

- Device cards: every physical disk, real model/serial (no fabricated
  strings), bus type badge, capacity (existing real data).
- Detail: status badge (Healthy/Warning/Critical/Unknown — no percentage
  gauge, C-removed healthScore), temperature tile (real or "—"),
  power-on hours, wear/spare (NVMe), error counters (WMI), per-attribute
  ATA table (verbatim raw values), NVMe log fields + sensor list,
  per-field provenance chips, "Not available on this transport" state
  with the failure-chain reason when unsupported_reason is set, refresh
  button + 60 s auto-refresh.

---

## 6. Validation plan (Phase 6) — Windows runners + user hardware

1. **Windows CI (ci.yml windows job / e2e.yml)**: unit tests for pure
   parsers already run on Linux; Windows-only integration tests
   (`cfg(windows)`, `#[ignore]`-gated to avoid bare-runner flakiness)
   exercise: descriptor query on PhysicalDrive0 (the runner's OS disk),
   NVMe log query when BusType==Nvme (Azure runners: data disks vary —
   the test asserts EITHER parsed data OR a typed unsupported reason,
   both are pass; fabricated values would be the only failure mode).
2. **New evidence runner (`smart-e2e.yml`, this session)**: a
   workflow_dispatch/push job on windows-latest that (a) enumerates the
   runner's real disks (Azure SCSI/NVMe), (b) dumps raw IOCTL buffers +
   parsed SmartData as JSON artifacts under dw-smart-results/, (c)
   cross-checks against `Get-StorageReliabilityCounter` /
   `Get-PhysicalDisk` PowerShell output on the same machine, (d) runs
   smartmontools' smartctl when installable (choco) for an independent
   comparison, recording availability truthfully if not installable.
   Evidence lands under `worklog/VALIDATION/SMART/` per-disk.
3. **OS matrix (T13, worklog/SMART-MATRIX.md)**: rows = NVMe / SATA SSD /
   SATA HDD / USB-bridged / SD / RAID-VHD; columns = Win7 (truthful:
   unsupported — C11), Win10, Win11; cells = what works, what the
   reference does, what DiskWizard does, with citations. Populated from
   runner evidence + the user's test machine runbook (T16) where runner
   hardware can't cover a class (USB-bridged, SD — Azure runners have
   none; those cells are PENDING until the user runs the dev build).
4. No-drive-omitted check: the smart-e2e runner asserts every
   Get-PhysicalDisk device appears in list_health_devices output.

## 7. Release plan (Phase 7) — first development release

- New workflow `release.yml`, tag-triggered `v*`: build the full
  workspace on windows-latest, `pnpm --dir ui build` with
  VITE_CONNECTOR=tauri, `cargo tauri build` (NSIS bundle — tauri.conf.json
  already targets nsis, PRODUCT-HEALTH-SURFACE §3), create a self-signed
  dev cert in the runner (New-SelfSignedCertificate), sign the installer
  (signtool, clearly labeled "DiskWizard development signing — not for
  production"), upload installer + SHA-256 checksums + the build log as
  the release artifact, publish a GitHub release with the mandated notes:
  "Development release for real-device testing. SMART support for NVMe,
  ATA, and WMI reliability counters. Install on a test machine; do not
  use on production data."
- Tag: `v0.1.0-dev.1` (workspace version is 0.1.0 — the repo has no
  prior tag scheme; dev-pre-release semantics documented in worklog).
- Clean-machine install (T16) is a runbook step for the user (PENDING
  until they run it); the runner can additionally install the NSIS
  package on a clean windows-latest VM to prove the installer itself
  works end-to-end.

## 8. Risks / open items (carried into implementation, each with its truth rule)

| Risk | Mitigation |
|---|---|
| wmi crate fails to compile under cfg(windows) on msvc target | check-windows.sh + Windows CI compile; wmi is CI-tested at windows 0.62.2 upstream (REF-RUST-CRATES §d) |
| Packed SENDCMDOUTPARAMS references | copies only, no &field into packed struct (SAFETY comment) |
| Azure runner disk classes: no USB/SD/NVMe guarantee | tests assert typed outcomes, not specific classes; matrix cells marked PENDING until user hardware |
| Direct WQL enumeration of counter class unverified | association-first with direct fallback; route recorded in provenance |
| Parallel sessions pushing to main (observed: T17 landed mid-session) | fetch+rebase before every push (worklog protocol), never force-push |
| Win7 claims | never claimed; matrix states toolchain + namespace limits with citations |
