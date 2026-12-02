# Session Prompt — Real SMART Subsystem, Disk Health UI Rewire & First Development Release

Archived token-redacted per the worklog protocol. The original prompt carried a
GitHub token inline; it is replaced with `[REDACTED]` here. Tokens live in env /
git config only, never in the repository.

Role: Senior systems engineer (25+ years), Windows storage APIs, SMART / NVMe
health monitoring, Rust systems programming, Tauri 2 IPC, production release
engineering.

Mission: Implement real, production-grade SMART support in DiskWizard using a
hybrid approach: Win32 IOCTLs via the `windows` crate for NVMe health logs and
ATA SMART attributes, plus WMI via the `wmi` crate for reliability counters
(temperature, wear, power-on hours, error counts) from
`MSFT_StorageReliabilityCounter`. Rewire the existing simulated Disk Health UI
to consume real data. Ship the first development release for real Windows
device testing.

Repo: https://github.com/heicfast/DiskWizard (auth token via env/git config
only — `[REDACTED]`).

Ground rules:

- Read the entire repository end to end with parallel agents before changing
  anything. Every API claim is a Microsoft documentation citation. Every
  capability claim is a measured result on real hardware. No hallucination. No
  fake values.

Phase 0 — parallel read, then plan. Six agents:

- A — Product state: every device-enumeration code path, every IPC surface,
  every simulated/health-related UI component, every mock value currently
  rendered. → worklog/PRODUCT-HEALTH-SURFACE.md
- B — NVMe health log spec: NVME_HEALTH_INFO_LOG structure fields and offsets
  (CriticalWarning bitfield, Temperature in Kelvin, AvailableSpare,
  PercentageUsed, DataUnitRead/Written, PowerCycles, PowerOnHours, MediaErrors,
  ErrorInfoLogEntryCount, Warning/Critical temperature times, per-sensor
  temps), verified against Microsoft's documented NVME_HEALTH_INFO_LOG
  structure. → worklog/REF-NVME-LOG.md
- C — ATA SMART attribute spec: attribute IDs (5 Reallocated, 9 Power-On
  Hours, 194 Temperature, 197 Current Pending, 198 Offline Uncorrectable, 199
  UDMA CRC), the 12-byte attribute entry structure, the threshold structure,
  SMART_RCV_DRIVE_DATA IOCTL input/output layout
  (SENDCMDINPARAMS/SENDCMDOUTPARAMS). → worklog/REF-ATA-SMART.md
- D — WMI reliability counter: every property of
  MSFT_StorageReliabilityCounter — Temperature, TemperatureMax, Wear,
  PowerOnHours, ReadErrorsTotal/Corrected/Uncorrected,
  WriteErrorsTotal/Corrected/Uncorrected, StartStopCycleCount(Max),
  LoadUnloadCycleCount(Max), ManufactureDate, Read/Write/FlushLatencyMax —
  with UInt8/UInt32/UInt64 types. → worklog/REF-WMI-COUNTERS.md
- E — Rust crate capabilities: windows crate features
  (Win32_Storage_FileSystem, Win32_System_Ioctl, Win32_System_IO for
  DeviceIoControl), wmi crate (0.18+) API for raw_query/query against
  root\Microsoft\Windows\Storage; feature flags, COM initialization
  requirements, async options. → worklog/REF-RUST-CRATES.md
- F — Cross-reference plan: hybrid dispatch strategy, which disk class uses
  which path, fallback chain, per-field availability matrix, exact IPC
  contract for the UI. → worklog/SMART-PLAN.md

Phase 1 — unified hybrid SMART data model: every field Option<T>; a missing
field is a truthful None, never zero. Every field carries source provenance
(IoctlNvme / IoctlAta / Wmi / Composite) so the UI can display "from NVMe
health log" vs "from WMI reliability counter" truthfully.

Phase 2 — IOCTL path: open \\.\PhysicalDriveN with CreateFileW (GENERIC_READ,
FILE_SHARE_READ | FILE_SHARE_WRITE, OPEN_EXISTING), one handle per device per
operation, close on every path. NVMe health log via IOCTL_STORAGE_QUERY_PROPERTY
(StorageDeviceProtocolSpecificProperty, ProtocolTypeNvme,
NVMeDataTypeLogPage, NVME_LOG_PAGE_HEALTH_INFO 0x02), parsed as
NVME_HEALTH_INFO_LOG: CriticalWarning bitfield, Temperature Kelvin → Celsius
(K − 273), AvailableSpare/Threshold, PercentageUsed (wear = 100 −
PercentageUsed), 128-bit little-endian counters with u128 parsing and bounds
checks, Warning/CriticalCompositeTemperatureTime, TemperatureSensor1..8 (0 =
not implemented). ATA SMART attributes via SMART_RCV_DRIVE_DATA (0x0007C088):
SENDCMDINPARAMS with bCommandReg = SMART_CMD (0xB0), bFeaturesReg =
SMART_READ_DATA (0xD0); output SENDCMDOUTPARAMS + 512-byte attribute table;
12-byte entries (ID, flags, current, worst, raw 6-byte, reserved); known IDs
named (5, 9, 194, 197, 198, 199), unknown attributes preserved verbatim. On
failure (USB bridge, RAID, NVMe): fall through to WMI or report
unsupported_reason — never fake a result. Every parse boundary returns Result;
no unwrap() on device data.

Phase 3 — WMI path: query root\Microsoft\Windows\Storage for
MSFT_StorageReliabilityCounter; map every documented property to the unified
model; use MSFT_PhysicalDisk to correlate DeviceId with the physical disk
number and MediaType for bus-type inference when IOCTL fails. WMI is fallback
AND enrichment (RAID/USB where IOCTL fails; error counters IOCTL cannot
provide). Dispatch: IOCTL first for the disk's bus type, then WMI, merge
non-null fields with correct provenance. If WMI also fails → SmartData with
unsupported_reason set — never a fabricated green percentage.

Phase 4 — device enumeration & correlation: every physical disk appears
(SetupDiGetClassDevs / IOCTL_STORAGE_GET_DEVICE_NUMBER / WMI
MSFT_PhysicalDisk). Correlate \\.\PhysicalDriveN →
STORAGE_DEVICE_NUMBER.DeviceNumber → MSFT_PhysicalDisk.DeviceId →
MSFT_StorageReliabilityCounter.DeviceId; model/serial/firmware from
STORAGE_DEVICE_DESCRIPTOR or IOCTL_STORAGE_QUERY_PROPERTY. A drive with no
SMART source still appears with health_status Unknown + truthful
unsupported_reason; a drive never disappears.

Phase 5 — UI rewire: commands get_smart_data(device_id) → SmartData and
list_health_devices() → Vec<HealthDevice>; optional subscribe_smart_updates
channel (cadence documented); error model Err(SmartError) with DeviceNotFound,
AccessDenied, TransportUnsupported { bus, reason }, ParseFailed { field }.
UI lists every physical disk; selecting shows that disk's real SMART data;
"Not available on this transport" when unsupported_reason present; per-
attribute detail for ATA, NVMe log fields where available; data source shown
truthfully; refresh button + optional auto-refresh; no visible console, shell,
or system dialog; premium themed in-app error surfaces.

Phase 6 — validation on real Windows: every disk class (NVMe, SATA SSD, SATA
HDD, USB-bridged, SD); capture raw IOCTL output + parsed SmartData + UI
display; compare against smartctl / Get-StorageReliabilityCounter where
available; Windows 7/10/11 differences documented in
worklog/SMART-MATRIX.md; no fabricated values, no fake green, no drive
omitted.

Phase 7 — first development release: tag (v0.1.0-dev.1 or the repo's scheme),
release workflow builds the Windows installer, signs with a self-signed dev
cert (clearly labeled development signing), uploads artifact with SHA-256
checksums. Release notes: "Development release for real-device testing. SMART
support for NVMe, ATA, and WMI reliability counters. Install on a test
machine; do not use on production data." Install on a clean Windows machine,
exercise Disk Health on every drive, capture evidence.

Rules: no fake values; no hallucination (every API behavior a Microsoft
citation; every struct offset verified; every WMI property type verified); no
shortcuts (no unwrap() on device data, no unsafe without documented
invariants, no silent fallbacks); no visible console/shell/system dialog;
correct provenance; no regression; token in env/git config only; push after
every coherent unit; never force-push; main green.

Validation gates (12) and deliverables (13) as enumerated in the session
prompt: Phase 0 sheets before code; unified model; IOCTL NVMe + ATA proven on
real Windows; WMI path proven; hybrid dispatch proven; every disk appears; UI
real data + truthful unsupported states; no fake values; OS matrix; evidence
on real hardware; development release tagged/built/installed; full Windows CI
green for the right reason; worklog.md chronological handoff with every SHA,
citation, validation, CI link.

TODOs T1–T20 as enumerated: clone/record/archive; six Phase 0 sheets;
SMART-PLAN.md gate; model; enumeration; NVMe IOCTL; ATA IOCTL; WMI; dispatch;
IPC; UI; real-hardware validation; matrix; CI sweep; release; clean install;
docs; final sweep; handoff.

Final reminder (verbatim intent): hybrid is the correct architecture — IOCTL
gives NVMe health logs and ATA attributes with the most detail; WMI gives
reliability counters, especially where IOCTL fails (RAID, USB); each covers
the other's gaps. One unified model, truthful provenance, no fake values.
Every disk appears. No hallucination. The release is development, labeled as
such, for real-device testing. Work long-horizon; commit and push often; main
green at every push.

Sandbox honesty note (added by the implementing agent, not in the original
prompt): the implementation sandbox is Linux. Windows-real-hardware evidence
is produced via the repository's Windows CI runners (real Azure disks) and a
runbook for the user's test machine; anything not yet run on real hardware is
marked PENDING, never fabricated.
