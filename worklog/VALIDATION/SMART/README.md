# SMART validation evidence (Task 12)

Per-disk evidence: raw IOCTL behavior, parsed SmartData, PowerShell /
smartctl cross-checks. Populated from the smart-e2e.yml artifact
(dw-smart-results/) after each run on real Windows runners
(Azure NVMe/SCSI disks). The user's test machine runbook (T16) covers
the classes runners lack: USB-bridged, SD, SATA HDD.

STATUS: PENDING first run — the smart-e2e workflow ships with this
commit; its artifact is the next session's first input. Nothing here is
fabricated; empty = not yet run.
