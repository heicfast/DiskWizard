# SMART validation evidence — Windows CI runner (commit 2c55ae4, 2026-12-02)

Runs: smart-e2e 46841797418 (success), ci 46839532634-class (success; all
29 `smart::` unit tests green on the windows job — test list in the run
log). Artifact `dw-smart-results` extracted into this directory.

## Runner hardware (measured, not assumed)

The windows-latest runner's disks are **Azure "Msft Virtual Disk" SAS
devices (161 GB, 2 disks)** — virtual disks with **no SMART capability**:
smartctl 7.5 states "SMART support is: Unavailable - device lacks SMART
capability" and PowerShell's Get-StorageReliabilityCounter returns
zero/empty counters for both. Both independent tools AGREE — which is
itself a cross-check of the ground truth.

## What this run proves on real Windows

1. **The full pipeline executes on real hardware without panic or
   fabrication.** Every Windows-target path ran: physical-drive
   enumeration, CreateFileW opens, IOCTL probes, the hybrid dispatch,
   WMI queries against the real `root\Microsoft\Windows\Storage`
   namespace, and the merge.
2. **The honesty contract held on real (SMART-less) hardware**: the
   bridge test (`list_health_devices_is_honest_per_platform...`) passed
   with the runner's real disks present — virtual disks with no SMART
   surface produced truthful rows (status from WMI `Healthy`, telemetry
   fields None), exactly the "every disk appears, nothing fabricated"
   rule. The earlier CI iteration that expected all-Unknown actually
   caught the real WMI path returning Healthy for these disks — real
   end-to-end data through dispatch → WMI → merge → IPC.
3. **WMI provider works on real Windows**: MSFT_PhysicalDisk rows
   (DeviceId 0/1, SAS bus, Healthy) and the reliability-counter
   association query executed against the live namespace.
4. **The 29 smart unit tests green on the runner**, including
   `sendcmd_in_params_layout_is_pinned_byte_by_byte` — the
   SENDCMDINPARAMS register layout is pinned byte-by-byte on both Linux
   and Windows CI.
5. **smartctl cross-check executed** (7.5 installed via choco) — its
   "lacks SMART capability" verdict matches PowerShell and matches what
   our dispatch truthfully reports for these devices.

## What this run does NOT prove (staying honest)

- **No NVMe health log was parsed on hardware here** — the runner's
  disks are SAS virtual disks, not NVMe. The NVMe path is
  layout-verified (REF-NVME-LOG offset table + 4 unit tests) and
  compile-verified, but a real-NVMe parse needs either an NVMe-capable
  runner image or the user's test machine (T16 runbook).
- **No ATA attribute table was read from a real ATA/SATA disk** — same
  reason. The parser is pinned against synthetic documented-layout
  buffers; the IOCTL input layout is byte-pinned; on-hardware read is
  T16.
- **USB-bridged / SD / SATA-HDD classes**: Azure runners have none —
  PENDING the user's test machine (T16-TEST-MACHINE-RUNBOOK.md).

## Files

- `ground-truth-disks.txt`, `ground-truth-physicaldisks.txt`,
  `ground-truth-counters.txt` — PowerShell ground truth (Get-Disk,
  Get-PhysicalDisk, Get-StorageReliabilityCounter).
- `smartctl-pd0..8.txt` — smartctl per-drive output (pd0/pd1: virtual
  disk, no SMART; pd2..pd8: no such device).
- `smartctl-install.log` — choco install of smartmontools 7.5.
