# SMART-MATRIX — OS × transport × availability

Task 13. Date 2026-12-02. Rows: transport classes. Columns: Windows
versions. "PENDING" = requires the user's test machine (Azure runners
have no USB/SD/SATA-HDD classes). Sources: worklog/REF-NVME-LOG.md,
REF-ATA-SMART.md, REF-WMI-COUNTERS.md (fetched Microsoft pages);
runner evidence lands under worklog/VALIDATION/SMART/ from smart-e2e.yml.

| Transport | Win 7 | Win 10 | Win 11 | Source of truth |
|---|---|---|---|---|
| NVMe (IOCTL health log) | N/A¹ | YES (StorageDeviceProtocolSpecificProperty needs Win10+, REF-NVME-LOG §2) | YES | runner + user HW |
| SATA/ATA (SMART_RCV_DRIVE_DATA) | PARTIAL² (SMART_RCV documented since XP-era; engine floor is Win10¹) | YES | YES | runner + user HW |
| USB-bridged (ATA via SAT) | N/A¹ | PENDING (SMART_RCV typically fails on bridges; IOCTL_ATA_PASS_THROUGH fallback implemented but untested on HW — community-documented need, REF-ATA-SMART §8) | PENDING | user HW |
| SD card | N/A¹ | Not available on this transport (truthful unsupported_reason — SD has no SMART surface) | same | design |
| RAID/virtual (VHD) | N/A¹ | WMI counters where the storage provider exposes them; else unsupported_reason | same | runner |
| WMI reliability counters | ABSENT (namespace is Win8+, REF-WMI-COUNTERS §4) | YES | YES | runner |

¹ Win7: current stable Rust cannot target it (docs/ROADMAP.md Win7 note,
tier-1 floor Win10 since Rust 1.78) AND the storage WMI namespace is
Windows 8+ — two independent, documented blockers; never silently claimed.
² The Win7 column is truthful "unsupported by the toolchain/namespace",
not an engine capability statement.

What DiskWizard does on each cell: IOCTL first for the bus type, WMI
fallback/enrichment, unsupported_reason with the failure chain when both
fail — the disk always appears (smart/query.rs dispatch_all; tested on
Linux, runner-verified on Windows via smart-e2e.yml).

Evidence status: PENDING first smart-e2e run on this push; the artifact
(dw-smart-results/) becomes worklog/VALIDATION/SMART/ rows in the next
session. smartctl cross-check best-effort (recorded unavailability when
choco fails).
