# T16 — Clean Windows install & test-machine runbook (user hardware)

The Linux sandbox cannot install on physical hardware; these steps are
yours. Every result belongs in this folder as evidence.

1. Download the v0.1.0-dev.1 release (installer + checksums.txt) from
   GitHub Releases. Verify SHA-256 (Get-FileHash). The signature is a
   self-signed DEV cert — SmartScreen will warn (expected).
2. Install on a CLEAN Windows machine (VM or spare box), launch
   (requireAdministrator manifest — the elevation prompt is expected).
3. Disk Health page: exercise EVERY drive. Record per drive:
   - screenshot of the page,
   - the data-source chips shown (NVMe log / ATA S.M.A.R.T. / WMI),
   - any "not available on this transport" reasons.
4. Cross-check on the same machine:
   `Get-PhysicalDisk | Get-StorageReliabilityCounter` and smartctl
   (smartmontools) — values must match DiskWizard's display exactly.
5. Classes runners cannot cover (Azure has none): USB-bridged drive,
   SD card, SATA HDD — each is a matrix row pending YOUR evidence.
6. Report failures as GitHub issues with the screenshots; the
   unsupported_reason strings carry the per-path failure chain.
