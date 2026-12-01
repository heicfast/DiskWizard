# CI-ENVIRONMENT — what a GitHub-hosted windows-latest runner can and cannot do for NTFS-on-VHD benchmarking, and the chosen orchestration mechanism

Date: 2026-12-01. Agent E (Phase-0 audit, benchmarking session). Repo HEAD `b27fb7e`
(`fix(device-e2e): deleted-extent trims + case-insensitive recycle paths`), working tree
clean. All repo citations are `file:line` against this HEAD. All external claims cite a
URL fetched 2026-12-01. Items that could not be confirmed by repo evidence or fetched docs
are marked **to verify on first run** — nothing below is guessed.

Evidence base, in priority order:

1. **The repo's own working device-e2e** — `.github/workflows/device-e2e.yml` +
   `crates/diskwizard-testkit/windows-e2e/{common,phase1,phase2,phase3,selfcheck}.ps1`.
   This workflow creates FIXED VHDs with diskpart, attaches them, formats real NTFS
   volumes with Windows, seeds and deletes real files, corrupts an MFT record through the
   detached VHD file, re-attaches, and scans `\\.\PhysicalDriveN` — all on
   `windows-latest`. The phase scripts cite real run IDs where each behavior was proven
   (46524023960, 46526525092, 46529066159; see §2, §4, §7). This is the primary proof of
   capability, stronger than any marketing doc: the commands ran green in CI.
2. GitHub docs (runner specs, limits, billing, security hardening) — fetched, quoted.
3. `actions/runner-images` software lists for Ubuntu 24.04, Windows 2022 and Windows 2025.
   Note: `windows-latest` currently resolves to **windows-2025-vs2026 / Windows Server
   2025 Datacenter 10.0.26100, Azure eastus2** — captured from the run-46511191010 log
   archive, `worklog/PERF-BASELINE.md:33-34`. Both the 2022 and 2025 readmes were checked.

**Headline decision (justification in §2):** the orchestration mechanism is **diskpart
`create vdisk type=fixed` + `attach/detach vdisk` + the Storage-module cmdlets
(Initialize-Disk / New-Partition / Format-Volume)** on `windows-latest`, VHD handed to
Linux jobs as a workflow artifact, converted to raw there with `qemu-img` (qemu-utils via
apt). `New-VHD` / `Mount-VHD` (Hyper-V module) are **not available on GitHub-hosted
runners** and are documented here as impossible (§2, §7).

---

## 1. Runner hardware reality

Specs (fetched 2026-12-01 from
<https://docs.github.com/en/actions/reference/runners/github-hosted-runners>):

| Label (public repo) | CPU | RAM | Storage | Arch |
| --- | --- | --- | --- | --- |
| `windows-latest` / `windows-2025` / `windows-2022` | 4 | 16 GB | 14 GB SSD | x64 |
| `ubuntu-latest` / `ubuntu-24.04` | 4 | 16 GB | 14 GB SSD | x64 |

The repo is public (verified via API, `"private": false`, `worklog/PERF-BASELINE.md:42`),
so the 4-core/16 GB class applies and "use of the standard GitHub-hosted runners is free
and unlimited on public repositories" (same URL). For a private fork the same labels
shrink to 2-core/8 GB/14 GB SSD — worth remembering if the repo ever goes private.
Observed instance: Windows Server 2025 Datacenter, 4 vCPU, Azure VM, region eastus2
(`worklog/PERF-BASELINE.md:33-34`, run 46511191010 `system.txt`).

**Implications for benchmarking (the honest part):**

- Each run lands on a different Azure VM: "With the exception of single-CPU runners, each
  GitHub-hosted runner is a new virtual machine (VM) hosted by GitHub"
  (<https://docs.github.com/en/actions/using-github-hosted-runners/about-github-hosted-runners/about-github-hosted-runners>).
  Same nominal class, different physical silicon, different co-tenancy, different page-cache
  and antivirus state. **Absolute throughput and memory numbers carry runner-to-runner
  variance that we have not yet quantified** — `worklog/PERF-BASELINE.md:273-275` states
  exactly this ("run-to-run variance on Windows is therefore not yet quantifiable"; the
  9 runs it analyzed all failed before the phase steps). The first green bench run must
  produce ≥5 samples before any tolerance is fixed (**to verify on first run** — initial
  proposal: treat cross-run medians, gate on ±50% for absolute throughput, ±20% for
  ratios like rec/s per MiB/s of MFT, and gate strictly only on ratios and correctness
  counts, which are hardware-independent).
- The 14 GB SSD is the whole disk: Windows image + toolchains + cargo `target/` + the
  VHDs + recovered-file output all share it. Existing phases use 768 MB + 512 MB VHDs
  (`device-e2e.yml:33,38,43`). A bench matrix of several 2 GB fixed VHDs must be built
  and consumed **one scenario at a time, detached and deleted after each** — phase 3
  already deletes its VHD (`phase3.ps1:58`). Realistic budget: ~2 GB VHD + ≤4 GB
  `target/` + workspace; anything ≥7 GB total is flirting with disk exhaustion
  (**to verify on first run** what the free space actually is; capture `Get-PSDrive C`
  in the environment snapshot).
- **Per-run environment capture is mandatory**, not optional: OS build, runner image,
  region, disk free space, sector sizes, and the rust toolchain must be recorded in a
  machine-readable artifact next to every metric, or the numbers are uninterpretable when
  GitHub silently rolls the image (`windows-latest` already moved 2022→2025 during this
  project's lifetime, `worklog/PERF-BASELINE.md:33-34`). Concrete capture step for the
  windows job (modeled on what the run logs already expose):

  ```powershell
  [pscustomobject]@{
    image_os   = $env:ImageOS        # runner image env vars — to verify exact names on first run
    image_ver  = $env:ImageVersion
    os         = (Get-CimInstance Win32_OperatingSystem).Caption + ' ' + (Get-CimInstance Win32_OperatingSystem).Version
    cpu        = (Get-CimInstance Win32_Processor).Name
    cores      = (Get-CimInstance Win32_Processor).NumberOfLogicalProcessors
    ram_gb     = [math]::Round((Get-CimInstance Win32_ComputerSystem).TotalPhysicalMemory / 1GB, 1)
    git_sha    = (git rev-parse HEAD)
    rustc      = (rustc --version)
    disk_free  = (Get-PSDrive C).Free
  } | ConvertTo-Json | Set-Content "$env:RUNNER_TEMP\env-capture.json"
  ```

- Ubuntu leg: same 4-core/16 GB class; conversion and reference-tool runs there are
  cheap and stable (public-repo minutes are free; see §7 for private-repo cost).

## 2. VHD creation — New-VHD (Hyper-V) vs diskpart `create vdisk` (fixed vs dynamic)

**What the evidence says works on the hosted runner (this is the primary proof):**

- `diskpart /s <script>` execution works — `common.ps1:12-19` (`Invoke-DwDiskpart` writes
  the script to `$env:RUNNER_TEMP` and runs diskpart on it; every phase calls it).
- `create vdisk file="…" type=fixed maximum=$SizeMB` works — `common.ps1:56-60`:

  ```powershell
  Invoke-DwDiskpart @"
  create vdisk file="$VhdPath" type=fixed maximum=$SizeMB
  select vdisk file="$VhdPath"
  attach vdisk
  "@
  ```

  Exercised at 768 MB and 512 MB on every device-e2e run
  (`device-e2e.yml:33,38,43`; phases proven at runs 46524023960 / 46526525092 /
  46529066159, cited in `common.ps1:44-48`, `phase1.ps1:46-49`, `phase1.ps1:93-97`).
- The created disk is discoverable through the Storage module: `Get-Disk |
  Where-Object BusType -eq 'File Backed Virtual'` — `common.ps1:21-31` (`Get-DwVhdDisk`,
  with a 15 s poll loop; this also proves `Get-Disk` reports attached VHDs with that
  BusType on the hosted runner).

**What does NOT work on the hosted runner:**

- **The Hyper-V PowerShell module (`New-VHD`, `Mount-VHD`) is not installed.** The
  Windows 2022 image's PowerShell-module list contains no Hyper-V module (Az,
  AWSPowershell, DockerMsftProvider, MarkdownPS, Microsoft.Graph, Pester, PowerShellGet,
  PSScriptAnalyzer, PSWindowsUpdate, SqlServer, VSSetup — fetched from
  <https://github.com/actions/runner-images/blob/main/images/windows/Windows2022-Readme.md>);
  the word "Hyper-V" appears nowhere in the 2022 **or** 2025 readmes
  (<https://github.com/actions/runner-images/blob/main/images/windows/Windows2025-Readme.md>).
  Only the Windows features list shows "Windows Subsystem for Linux (WSLv1): Enabled".
  Nested virtualization itself — which enabling the Hyper-V role would require — is
  "technically possible while using runners, … not officially supported … experimental
  and done at your own risk" per
  <https://docs.github.com/en/actions/using-github-hosted-runners/about-github-hosted-runners/about-github-hosted-runners>.
  We must not build the bench on an unsupported capability. **Conclusion: `New-VHD` /
  `Mount-VHD` are IMPOSSIBLE on GitHub-hosted runners — as a documented, supported
  capability. to verify on first run** only in the trivial sense that
  `Get-Command New-VHD` will simply error; no one should spend a run on it.
- **Consequence for the session plan:** the plan's `New-VHD -Dynamic + Mount-VHD` recipe
  cannot be used. The honest substitute is exactly what the repo already runs: diskpart
  `create vdisk` + `attach vdisk` for lifecycle, and the **Storage module** (which IS
  installed — `Initialize-Disk` at `common.ps1:63`, `New-Partition` at `:65`,
  `Format-Volume` at `:66`, `Write-VolumeCache` at `phase1.ps1:98` all run green) for
  everything else. Note that `Mount-DiskImage`/`Dismount-DiskImage` are *Storage* module
  cmdlets, not Hyper-V ones — they are a plausible cleaner alternative to diskpart
  attach/detach and are worth one verification run, but diskpart is the already-proven
  path and stays the default (**to verify on first run** for Mount-DiskImage only).
- **A self-hosted Windows runner WOULD allow Hyper-V**: the Hyper-V feature can be
  enabled on a self-hosted box, giving `New-VHD -Dynamic`/`Mount-VHD`, VHDX with
  4 KB logical sectors, and VM-attached storage. That is the §7 trade-off, not a Phase-0
  requirement.

**Fixed vs dynamic — honest analysis:**

- *Determinism of layout:* a **fixed** VHD stores disk bytes linearly at file offset +
  a small footer — this is why `phase2.ps1:57-68` can compute
  `partition_offset + mft_byte_offset + record × record_size`, detach, and overwrite
  exactly one MFT record through the VHD **file** with a `FileStream`. A dynamic VHD
  adds a block allocation table and block bitmaps, so a logical byte offset has no
  constant file offset; the phase-2 corruption technique and any byte-level ground-truth
  injection would be impossible. The repo header states it explicitly: "fixed layout is
  linear — the corruption phase can address disk bytes through the file"
  (`common.ps1:3-5`).
- *Creation time:* `type=fixed` makes diskpart write the full image up front. At the
  proven sizes (768 MB, 512 MB) this has never been a problem in a 45-minute workflow
  (`device-e2e.yml:20`). At the bench size of **2 GB** expect seconds-to-low-tens-of-
  seconds on the SSD — **to verify on first run** (record creation wall time in the env
  capture; if it exceeds ~1 minute, drop to 1.5 GB). `type=expandable` (dynamic) is
  near-instant to create but buys nothing we can safely use (see next two points).
- *Sector-decay realism:* dynamic VHDs grow on write and, on delete+UNMAP, shrink or
  hole-punch — that mimics *some* SSD behavior (freed space reads back as zeros). But
  crucially, **the hosted runner's VHD stack honors UNMAP even for fixed VHDs**: the
  repo proved at run 46529066159 that "the runner's NTFS sends UNMAP for freed clusters,
  the VHD stack deallocates those pages in the backing file, and every deleted file's
  extents read back as zeros" (`common.ps1:41-48` — every deleted non-resident file
  recovered as exactly-sized zero buffers while live files were byte-identical). So
  TRIM-decay realism is available **independent of fixed/dynamic**, and is controlled
  with `fsutil behavior set disabledeletenotify 1` (`common.ps1:50`), which the harness
  must keep for every scenario whose ground truth expects deleted extents to survive.
  A dedicated "TRIM-realistic" scenario can deliberately leave it enabled as an honest
  negative control. Real NAND decay (charge leakage, read disturb, partial-page
  torture) is not representable on either type — §7.
- *Recommendation:* **`type=fixed`, 2 GB default, one scenario at a time** — the proven
  mechanism (`common.ps1:57`), with byte-linear ground-truth injection, deterministic
  layout, and creation time that existing runs already tolerate at 768 MB. Dynamic is
  rejected for the bench: it breaks phase-2-style byte addressing, makes layout depend
  on write history, and its speed advantage is irrelevant inside a 45-minute budget.
  Smaller smoke scenarios keep the existing 512–768 MB sizes
  (`device-e2e.yml:33,38,43`).

## 3. Attach / detach, drive letters, finding the volume, CLEAN DETACH enforcement

All of the following is proven by green runs, cited to line:

- **Attach:** diskpart `select vdisk file="…"` + `attach vdisk` — `common.ps1:56-60`
  (in `New-DwVhd`) and `common.ps1:82-86` (in `Mount-DwVhd`, re-attach; the disk number
  may differ, which `phase2.ps1:73-75` handles by re-querying).
- **Find the disk:** `Get-Disk | Where-Object { $_.BusType -eq 'File Backed Virtual' -and
  $_.Size -eq ($SizeMB * 1MB) }` with a 15 s retry loop — `common.ps1:21-31`. Matching on
  size is what disambiguates when more than one VHD is attached; in a bench matrix that
  runs **one VHD at a time** it is unambiguous.
- **Drive-letter assignment:** `New-Partition -DiskNumber … -UseMaximumSize -DriveLetter
  Y` — `common.ps1:65`. The existing phases use fixed letters `Y` (phase 1) and `Z`
  (phase 2) (`phase1.ps1:15`, `phase2.ps1:15`); collisions with runner letters (C:, D:)
  are avoided because hosted runners mount no other data drives.
- **Find the assigned volume for an already-attached disk** (needed when the letter is
  not chosen by us): `Get-Partition -DiskNumber $n` filtered to real data partitions,
  piped to `Get-Volume` — exactly `phase3.ps1:23-28`:

  ```powershell
  $part = Get-Partition -DiskNumber $disk.Number |
    Where-Object { $_.Type -notin @('Reserved', 'System') } | Select-Object -First 1
  $vol = $part | Get-Volume
  ```

- **Detach:** diskpart `select vdisk file="…"` + `detach vdisk` — `Dismount-DwVhd`,
  `common.ps1:71-77`. Proven after every phase (`phase1.ps1:116`, `phase2.ps1:84`,
  `phase3.ps1:57`), including detach-corrupt-re-attach cycles (`phase2.ps1:57,74`).
- **CLEAN-DETACH ENFORCEMENT (new for the bench):** the current phases detach on the
  happy path only — if a phase throws mid-scenario, the VHD stays attached and, more
  importantly for the bench, **the VHD file cannot be uploaded while attached** (and a
  leaked attach would poison any subsequent scenario on the same runner). The bench
  harness MUST detach in a `finally` block and then fail the job if anything is still
  attached. Exact check, appended to every scenario script:

  ```powershell
  $info = $null
  try {
    $info = New-DwVhd -VhdPath $VhdPath -SizeMB $SizeMB -PartitionStyle $Style -DriveLetter $Letter
    # … seed / delete / scan / recover …
  }
  finally {
    # always detach — even when the scenario body threw
    if (Test-Path $VhdPath) { Dismount-DwVhd -VhdPath $VhdPath -ErrorAction SilentlyContinue }
    # hard gate: zero file-backed disks may remain
    $leftover = @(Get-Disk | Where-Object BusType -eq 'File Backed Virtual')
    if ($leftover.Count -ne 0) {
      throw ("leftover attached VHD disks: " + ($leftover | ForEach-Object { "Disk$($_.Number)" }) -join ', ')
    }
    Get-Disk | Select-Object Number, BusType, Size, PartitionStyle |
      ConvertTo-Json | Set-Content (Join-Path $ResultsDir 'disk-state.json')
  }
  ```

  `Get-Disk` filtering on BusType is the proven query (`common.ps1:24-25`); failing the
  job on a non-empty result guarantees zero leftover mounts ever reach the artifact
  upload or the next matrix leg. Belt-and-braces second gate in the workflow YAML after
  all scenario steps: a one-line `pwsh` step that reruns the same `Get-Disk` count check
  and exits non-zero on leftovers — a leftover then fails the job visibly even if a
  scenario script forgot its `finally`. **to verify on first run**: that `Get-Disk` on a
  freshly booted runner reports zero `File Backed Virtual` disks (it must — nothing else
  attaches VHDs — but the assertion is what makes it a contract, not an assumption).

## 4. Format — Format-Volume, cluster sizes, full vs quick, sector-size capture

- **The proven formatter** (quick, default cluster size, NTFS):
  `Format-Volume -Partition $part -FileSystem NTFS -NewFileSystemLabel 'DWDATA'
  -Confirm:$false` — `common.ps1:66`. Quick re-format is proven in phase 3:
  `Format-Volume -DriveLetter … -FileSystem NTFS -NewFileSystemLabel 'DWDATA2' -Force
  -Confirm:$false` — `phase3.ps1:30` (with the code comment "Format-Volume without
  -Full is a quick format", `phase3.ps1:21-22`).
- **Cluster size:** `Format-Volume -AllocationUnitSize <UInt32>` (alias `ClusterSize`),
  per <https://learn.microsoft.com/en-us/powershell/module/storage/format-volume>. NTFS
  accepts 512, 1024, 2048, 4096 (default), 8192, 16384, 32768, 65536 — the bench
  scenario matrix should pin **4096 (default) as the baseline scenario**, plus **512**
  (worst-case small-cluster fragmentation/metadata amplification), **16384** (media-ish
  workload) and **65536** (fewest, largest clusters) as scenario variables. Values
  above 64K, if ever wanted, are **to verify on first run** (not needed for the initial
  matrix). Scenario per choice: 512 stresses MFT/runlist handling (more clusters per
  file → longer runlists); 64K stresses the bitmap and recovery throughput per file;
  4K is what 95% of real NTFS volumes use and anchors comparability with
  PERF-BASELINE's synthetic images.
- **Full format:** the exact parameter is the **`-Full` switch of `Format-Volume`** —
  "Performs a full format. A full format writes to every sector of the disk, takes much
  longer to perform than the default (quick) format, and is not recommended on storage
  that is thinly provisioned" (same MS Learn URL; Example 2 shows
  `Format-Volume -DriveLetter D -FileSystem FAT32 -Full -Force`, Example 4 shows
  `-AllocationUnitSize 8192`). There is no `/format:Full` parameter on Format-Volume.
  The alternative, `format.com /FS:NTFS /X /P:n`, is the legacy tool whose `/P:n` writes
  zeros over every sector n times — useful only if we need overwrite passes, which we do
  not (**to verify on first run** if a scenario ever needs it; prefer `Format-Volume
  -Full`).
  *Scenario semantics, honestly:* quick format (phase 3, `phase3.ps1:30`) = the realistic
  "user reformatted, MFT reset, residual data physically present" case — proven to
  produce a clean near-empty MFT walk (`phase3.ps1:47-55` phantom check). Full format
  writes every sector = an honest **negative control** (after it, deep scan must find
  nothing but zeros) — but note it interacts with TRIM: on the VHD stack a full format
  both writes zeros AND lets the stack deallocate, so nothing recoverable remains.
  Runtime at 2 GB is minutes-scale — **to verify on first run**; keep full-format in the
  nightly matrix only, not smoke.
- **Sector-size / NTFS geometry capture (mandatory per §1):** after every format, record

  ```powershell
  Get-Disk -Number $info.DiskNumber |
    Select-Object Number, BusType, LogicalSectorSize, PhysicalSectorSize, Size | ConvertTo-Json |
    Set-Content (Join-Path $ResultsDir 'disk.json')
  fsutil fsinfo ntfsInfo "$($info.Letter):" 2>&1 |
    Set-Content (Join-Path $ResultsDir 'ntfsinfo.txt')   # bytes-per-sector/cluster, MFT zones — to verify exact output shape on first run
  ```

  A VHD is always 512-byte logical sectors (the VHD format has no other option;
  4 KB-logical requires VHDX + `New-VHD -LogicalSectorSizeBytes 4096`, i.e. self-hosted
  — §7), so the disk.json is a contract assertion (512/512 expected) as much as a
  capture. `Get-Disk` on the attached VHD is proven (`common.ps1:24-25`).

## 5. Partition-delete scenario (leave data, remove the partition entry)

- **Mechanism (proven pieces):** with the VHD attached, `Remove-Partition -DiskNumber
  $n -PartitionNumber $m -Confirm:$false` (Storage module — the module is proven
  installed, §2), or diskpart `select disk n` / `select partition m` /
  `delete partition` via the proven `Invoke-DwDiskpart` wrapper (`common.ps1:12-19`).
  For GPT, delete only the **data** partition — never touch the Microsoft Reserved
  Partition; `phase3.ps1:23-25` already shows how to select exactly the data partition
  by type.
- **What it produces:** the partition entry vanishes from the MBR partition table (MBR
  scenario) or the GPT partition-entry array (GPT scenario), but **all bytes of the
  NTFS volume — boot sector, $MFT, $Bitmap, every file extent — remain on disk
  untouched**. The volume is now "lost": there is no partition table row pointing at it,
  the OS will not mount it, and a recovery tool must locate the NTFS boot sector by
  probing (the engine's "lost partition rescue" surface — UI heading
  `/lost partition rescue/`, `worklog.md:182`). The disk reads as RAW to Windows:
  `Get-Disk` shows `PartitionStyle : RAW` after the delete (the same RAW state
  `common.ps1:62` detects and initializes on a fresh VHD — the state, not the mechanism,
  is the proof). **to verify on first run**: the exact post-delete `Get-Disk` output
  (RAW vs GPT/MBR with a hole) — capture it in `disk-state.json` per §3; this is
  precisely the kind of real-filesystem behavior the device-e2e exists to pin down.
- **Bench value:** this is the one scenario that the image-file tests cannot fake
  honestly, because the engine's partition parser must find a volume with no table
  entry on a **real** device. The ground truth stays the phase-1 manifest (SHA-256
  measured at seed time, `common.ps1:89-120`): after partition deletion every `live`
  entry must still recover byte-identical through the raw device.

## 6. Raw image export for Linux-side reference tools

- **Windows side:** detach the VHD (`common.ps1:71-77`) and upload the **.vhd file
  itself** as a workflow artifact with `actions/upload-artifact@v4` — the exact pattern
  `device-e2e.yml:45-52` already uses (with `if: always()` so failure evidence
  uploads too). 7zip 26.06 is preinstalled on the Windows image if pre-compression is
  ever needed (Windows2022/Windows2025 readmes, Tools section); `upload-artifact` v4
  zips with zlib level 6 by default and supports `compression-level: 0..9` — for
  RNG-seeded payloads (incompressible) the action docs recommend level 0 "for
  significantly faster uploads" (<https://github.com/actions/upload-artifact>), while
  free-space zeros still benefit from ≥6. **to verify on first run**: actual VHD
  compressibility (mixed random-data + zero-space) and upload wall time at 2 GB; start
  with default level 6, drop to 0 if the upload dominates the job.
- **Ubuntu side:** qemu is **NOT preinstalled** on ubuntu-24.04 (no "qemu" entry
  anywhere in the image's software list —
  <https://github.com/actions/runner-images/blob/main/images/ubuntu/Ubuntu2404-Readme.md>).
  Install it and convert there:

  ```bash
  sudo apt-get install -y qemu-utils        # provides qemu-img
  qemu-img convert -f vpc -O raw scenario.vhd scenario.raw
  ```

  qemu documents VHD support as the `vpc` format ("QEMU also supports various other image
  file formats … including VMDK, VDI, **VHD (vpc)**, VHDX, qcow1 and QED … The main
  purpose of the block drivers for these formats is image conversion",
  <https://www.qemu.org/docs/master/tools/qemu-img.html>; conversion to raw is the
  documented path). qemu-img also reads `vhdx`, so a future self-hosted VHDX pipeline
  converts the same way. Do **not** try to run qemu-img on the Windows job: not
  preinstalled there either (both readmes), chocolatey *can* install it (Chocolatey
  2.7.5 is preinstalled, Windows readmes) but the ubuntu leg is cheaper and keeps
  Windows-job minutes for real NTFS work (§7 cost).
- **Do reference tools read VHD directly?** Autopsy (the GUI on top of TSK) documents
  "Virtual Hard Disk (*.vhd, *.VHDX)" as a supported datasource format
  (<https://sleuthkit.org/autopsy/docs/user-docs/4.22.0/ds_page.html>). The **TSK
  command-line tools** (mmls/fls/icat) document raw/dd images in the README
  (<https://github.com/sleuthkit/sleuthkit>) and do not document VHD — whether a bare
  `fls image.vhd` works is **to verify on first run**. The recommendation stands
  regardless: **convert to raw on ubuntu and feed every reference tool the raw image** —
  raw is the one format TSK, ntfs-3g, and every comparison script accepts uniformly,
  and `qemu-img convert -f vpc -O raw` is deterministic. ntfs-3g is also not
  preinstalled on ubuntu-24.04 (not in the apt list, same readme) —
  `sudo apt-get install -y ntfs-3g` when a mount-based cross-check is wanted.
- **Compression on ubuntu:** `p7zip-full` and `zip`/`unzip` are preinstalled
  (Ubuntu2404 readme apt list: "p7zip-full 16.02+transitional.1", "zip 3.0-13ubuntu0.2",
  "unzip 6.0-28ubuntu4.1") — use `7z a -mx=3` for result bundles if needed; artifacts
  are zipped by the action anyway.

## 7. What is NOT possible on hosted runners (each with the honest workaround)

| # | Not possible | Evidence | Honest workaround |
| --- | --- | --- | --- |
| 1 | **Hyper-V module (`New-VHD`, `Mount-VHD`)** — and hence the session plan's `New-VHD -Dynamic + Mount-VHD` recipe, dynamic VHDX, `New-VHD -LogicalSectorSizeBytes 4096` | No Hyper-V module in the image's PowerShell-module list (Windows2022/2025 readmes, §2); nested virtualization "not officially supported" (about-github-hosted-runners URL, §2) | **Already in the repo**: diskpart `create vdisk type=fixed` + `attach vdisk` (`common.ps1:56-60`) + Storage cmdlets. A self-hosted runner would allow Hyper-V — trade-off: full fidelity (dynamic VHD, 4K sectors, real Hyper-V mount semantics) vs zero maintenance; not required for the scenario matrix. |
| 2 | **Hardware TRIM against real NAND / true SSD sector decay** (charge leakage, read-disturb) | The runner disk is an Azure VM disk, not the target hardware; PERF-BASELINE.md:33-34 (Azure VM, eastus2). What IS real: the VHD stack honors UNMAP — freed extents read back zeros (run 46529066159, `common.ps1:40-52`) | Two honest scenario modes: `disabledeletenotify=1` (default; deleted data survives, recovery measurable — `common.ps1:50`) vs trim-enabled negative control (deleted non-resident data genuinely gone). Report "decay" only as software-observable UNMAP behavior; state in every bench report that NAND-level decay is out of scope. Self-hosted with a real SATA SSD would approximate it — nice-to-have only. |
| 3 | **4 KB-logical-sector volumes via VHD** | VHD format is 512-byte-only by spec; 4K logical needs VHDX created with `New-VHD -LogicalSectorSizeBytes 4096` (Hyper-V) | Test the engine's 4K path against raw image files (no device needed); keep devices at 512. Self-hosted for real 4K devices. |
| 4 | **Giant artifacts (~7 GB+)** | No per-artifact size cap is documented (upload-artifact README: only "500 artifacts per job" and quota/retention limits, <https://github.com/actions/upload-artifact>); the real limits are the **14 GB runner SSD** (§1) and upload wall time. Private repos hit plan storage quota (500 MB–50 GB, <https://docs.github.com/en/actions/reference/limits>) | Keep scenario VHDs ≤2 GB, one at a time, delete after upload (`phase3.ps1:58` pattern). Public-repo artifact storage is free (billing URL below). |
| 5 | **Guaranteed low-noise timing / clock authority** | Each job = a new, shared-hardware VM (about-github-hosted-runners, §1); no GitHub doc guarantees clock sync | Measure with monotonic clocks (Rust `std::time::Instant` — what dw-e2e already uses), gate on medians across ≥5 runs, gate on ratios; per-run env capture (§1). Absolute-throughput claims always carry "hosted-runner, hardware-class-only" caveats. Clock drift specifically: **to verify on first run** (record `w32tm /query /status` — no doc found either way). |
| 6 | **Nested virtualization / Hyper-V VMs inside the runner, WSL2** | "technically possible … not officially supported" (about URL); Windows images ship WSL **v1** only (Windows readmes) | Not needed by the matrix; everything runs on the host OS through real device paths. |
| 7 | **Free Windows minutes for private repos / uncapped concurrency** | Public repos: free and unlimited (specs URL, §1). Private: Windows 2-core **$0.010/min vs Linux $0.006/min** (~1.7×; <https://docs.github.com/en/billing/managing-billing-for-github-actions/about-billing-for-github-actions>); concurrency 20 (Free)–500 (Enterprise) jobs (<https://docs.github.com/en/actions/reference/limits>) | Repo is public → cost is a non-issue today; if it goes private, keep Windows jobs short (the 45-min timeout at `device-e2e.yml:20` is the ceiling, not the budget), push conversion/metrics to ubuntu legs. Job execution hard limit: 6 hours (limits URL). |

**Self-hosted verdict: NICE-TO-HAVE, not REQUIRED.** Every capability the scenario matrix
needs — real NTFS formatting, real deletion patterns (permanent / recycle-bin / folder,
proven at `phase1.ps1:54-86`), fragmentation (`common.ps1:122-163`), MFT-record
corruption (`phase2.ps1:57-68`), quick format (`phase3.ps1:30`), partition deletion (§5),
raw-device scans (`phase1.ps1:101-110`), artifact handoff to Linux — is **proven on the
hosted runner by the repo's own green runs**. A self-hosted runner buys only: Hyper-V
cmdlets, dynamic/4K VHDX, real-SSD decay, non-shared timing, >14 GB disks. None is on the
critical path; all are fidelity upgrades to revisit if the matrix grows a hardware-decay
axis. The cost side (maintenance, security surface of an always-on admin box) is not paid
for by the benchmark's needs.

## 8. Job topology recommendation for the bench workflows

Three chained jobs, one workflow, `needs:`-ordered:

```
windows-bench ──needs──> linux-reference ──needs──> metrics
```

1. **`windows-bench` (`runs-on: windows-latest`)** — the only place real NTFS exists:
   builds the release workspace (`cargo build --release`, as `device-e2e.yml:27`), then
   per scenario: diskpart fixed VHD (2 GB) → Initialize/New-Partition/Format-Volume with
   the scenario's parameters (§4) → seed + deletions with the proven helpers
   (`common.ps1:89-163`, `phase1.ps1:27-86`) → `Write-VolumeCache` before every raw read
   (`phase1.ps1:98`, cache-coherency rule proven at run 46524023960) → dw-e2e
   plan/scan/recover through `\\.\PhysicalDriveN` → **finally-block clean detach + zero
   leftover gate (§3)** → upload.
2. **`linux-reference` (`runs-on: ubuntu-latest`)** — downloads the VHD artifacts,
   `apt-get install -y qemu-utils`, `qemu-img convert -f vpc -O raw`, runs the reference
   tools (TSK mmls/fls/icat — **TSK build from source or apt `sleuthkit`; to verify
   package version on first run** — plus ntfs-3g cross-check if wanted), normalizes all
   outputs into one per-scenario JSON schema. Kept separate from the metrics job so a
   reference-tool crash never loses the Windows-side measurements (they are already
   safe as artifacts).
3. **`metrics` (`runs-on: ubuntu-latest`)** — downloads *all* scenario result artifacts,
   computes the metric set (records/s, effective MFT MiB/s, recovery B/s, peak RSS,
   per-category recovery rates — the PERF-BASELINE §5 gate metrics, now per scenario),
   compares against the committed baseline with the §1 tolerances, writes the
   regression-gate verdict into `$GITHUB_STEP_SUMMARY`, and uploads the bench report
   artifact. It runs on ubuntu because it is pure JSON math — free, fast, and
   hardware-independent, so gate logic is deterministic and rerunning it is cheap.

**Why this order:** Windows must come first because a real Windows NTFS volume is the
ground truth generator — nothing else in the chain can create the data. Linux must see
the VHD only as bytes (convert + reference tools), so it strictly needs Windows' output.
Metrics must see everything, so it is last and depends on both. A failure anywhere
still uploads partial artifacts (`if: always()`, the `device-e2e.yml:48` pattern) —
failure evidence is the next session's first input.

**Artifact naming (per scenario, unique names per matrix leg — v4 artifact names are
unique per run):** `bench-<scenario>-vhd` (the raw .vhd), `bench-<scenario>-results`
(scan.json, results.json, manifest.json, env-capture.json, disk.json, disk-state.json),
`bench-<scenario>-ref` (normalized reference-tool output), final
`bench-report-<run-number>`. Scenario slugs follow the matrix axes, e.g.
`quickdelete-4k`, `frag3-16k`, `partdelete-4k`, `fullfmt-4k`. Keep the manifest in every
results artifact — it is the ground truth the metrics job verifies against.

**Retention:** full bench artifacts 90 days (`retention-days: 90` — the public-repo
maximum; default is also 90,
<https://docs.github.com/en/repositories/managing-your-repositorys-settings-and-features/enabling-features-for-your-repository/managing-github-actions-settings-for-a-repository>);
smoke runs 7–14 days (`retention-days: 7`, bump to 14 for release-branch smoke) so
per-push storage noise stays bounded. `retention-days` is per-upload
(<https://docs.github.com/en/actions/using-workflows/storing-workflow-data-as-artifacts>).
Private-repo note: retention may extend to 400 days there (same URL) but storage quota
applies (§7 #4).

## 9. Action pinning policy

**The repo's existing convention** (all four workflows, read in full):

- `actions/checkout@v4` — `device-e2e.yml:22`, `ci.yml:12,31`, `e2e.yml:16`, `fuzz.yml:13`
- `actions/upload-artifact@v4` — `device-e2e.yml:49`, `e2e.yml:49`
- `pnpm/action-setup@v4` — `e2e.yml:17`; `actions/setup-node@v4` — `e2e.yml:20`
- **No Rust setup action at all** — the toolchain is pinned by `rust-toolchain.toml`
  (repo pin 1.100.1) and auto-installed by the runner's rustup with the minimal profile;
  components are added explicitly: `rustup component add rustfmt clippy`
  (`device-e2e.yml:25`, `ci.yml:15,32`; the auto-install behavior is documented at
  `device-e2e.yml:23-24` and `ci.yml:13-14`, observed on run 46481561215). There is no
  `dtjn/setup-rust` (or `dtolnay/rust-toolchain`) dependency to pin — keep it that way:
  the file-based pin is audit-visible in every PR diff and needs no third-party action.

**Recommendation:** follow the repo convention — **first-party actions pinned to the
major version tag (`@v4`)**, i.e. `actions/checkout@v4`, `actions/upload-artifact@v4`,
`actions/download-artifact@v4` (the one new action the bench needs), `actions/cache@v4`
if cargo caching ever matters (not currently used; Windows cold builds are the slow part
— **to verify on first run** whether a cache saves enough to be worth the 10 GB
repo-scoped cache quota, <https://docs.github.com/en/billing/managing-billing-for-github-actions/about-billing-for-github-actions>).
Honest counterpoint, stated for the record: GitHub's own security-hardening guidance
says "Pin actions to a full-length commit SHA" and "Pin actions to a tag only if you
trust the creator" (<https://docs.github.com/en/actions/security-for-github-actions/security-guides/security-hardening-for-github-actions>).
The delta is real but small for `actions/*` first-party actions, and switching the whole
repo to SHA pins is a separate, mechanical refactor (one PR, every workflow, SHAs from
the actions' release tags) — recommended as a fast-follow once the bench workflows
exist, not a Phase-0 blocker. Whatever is chosen, the bench workflows must match the
existing four workflows exactly: mixed conventions are worse than either one.

---

## Decision summary (the mechanism, one paragraph)

Orchestration = **diskpart fixed VHD + Storage cmdlets on windows-latest, proven by
device-e2e, handed off as versioned artifacts to an ubuntu leg that converts with
qemu-img (apt qemu-utils) and runs the reference tools, with a final ubuntu metrics job
gating on tolerances that absorb hosted-runner noise.** Clean detach is a hard contract
(`finally` + `Get-Disk` leftover gate, §3); every run captures its environment (§1);
`New-VHD`/`Mount-VHD`/NAND decay/4K-VHD are documented impossible-with-workarounds (§7);
self-hosted is explicitly nice-to-have. Open items marked **to verify on first run**:
2 GB fixed-VHD creation time, full-format runtime, artifact compression level,
Mount-DiskImage as an attach alternative, TSK-CLI-direct-VHD, `$env:ImageOS`/`ImageVersion`
names, post-partition-delete `Get-Disk` state, clock-drift capture, apt `sleuthkit`
version, first-run variance samples for tolerance calibration.
