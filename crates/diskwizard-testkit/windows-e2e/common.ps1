# common.ps1 — shared helpers for the Windows device-level E2E phases.
#
# Runs on windows-latest runners (elevated): creates FIXED-size VHDs via
# diskpart (fixed layout is linear — the corruption phase can address disk
# bytes through the file), partitions + formats REAL NTFS volumes with
# Windows, and seeds/deletes files through the real filesystem. The engine
# then scans \\.\PhysicalDriveN through its own raw-device layer and
# partition parser — no image files anywhere in these phases.

$ErrorActionPreference = 'Stop'

function Invoke-DwDiskpart {
  param([string]$Script)
  $tmp = Join-Path $env:RUNNER_TEMP ("dw-diskpart-{0}.txt" -f ([Guid]::NewGuid().ToString('N').Substring(0, 8)))
  Set-Content -Path $tmp -Value $Script -Encoding Ascii
  $out = diskpart /s $tmp 2>&1 | Out-String
  Write-Host $out
  Remove-Item -Path $tmp -Force -ErrorAction SilentlyContinue
}

function Get-DwVhdDisk {
  param([int]$SizeMB)
  for ($i = 0; $i -lt 15; $i++) {
    $disk = Get-Disk |
      Where-Object { $_.BusType -eq 'File Backed Virtual' -and $_.Size -eq ($SizeMB * 1MB) } |
      Select-Object -First 1
    if ($disk) { return $disk }
    Start-Sleep -Seconds 1
  }
  throw "attached VHD of $SizeMB MB not found via Get-Disk (BusType 'File Backed Virtual')"
}

function New-DwVhd {
  param(
    [Parameter(Mandatory)][string]$VhdPath,
    [Parameter(Mandatory)][int]$SizeMB,
    [Parameter(Mandatory)][ValidateSet('MBR', 'GPT')][string]$PartitionStyle,
    [Parameter(Mandatory)][string]$DriveLetter
  )
  # TRIM on delete would defeat the entire deleted-file-recovery
  # validation: the runner's NTFS sends UNMAP for freed clusters, the VHD
  # stack deallocates those pages in the backing file, and every deleted
  # file's extents read back as zeros — proven in the phase-1 artifact of
  # run 46529066159 (every deleted non-resident file recovered as
  # exactly-sized zero buffers while every live file was byte-identical;
  # the resident 100 B file survived because resident data lives in the
  # MFT record). disabledeletenotify stops Windows from sending trims for
  # deletions after the switch (fsutil behavior docs) — the harness must
  # guarantee the on-disk state is the state the manifest expects.
  fsutil behavior set disabledeletenotify 1 | Out-Null
  $trimState = (fsutil behavior query disabledeletenotify) -join ' '
  Write-Host "phase: delete-trim disabled for the VHD lifecycle ($trimState)"
  if (Test-Path $VhdPath) { Remove-Item -Path $VhdPath -Force }
  $dir = Split-Path $VhdPath -Parent
  if (-not (Test-Path $dir)) { New-Item -ItemType Directory -Path $dir -Force | Out-Null }
  Invoke-DwDiskpart @"
create vdisk file="$VhdPath" type=fixed maximum=$SizeMB
select vdisk file="$VhdPath"
attach vdisk
"@
  $disk = Get-DwVhdDisk -SizeMB $SizeMB
  if ($disk.PartitionStyle -eq 'RAW') {
    Initialize-Disk -Number $disk.Number -PartitionStyle $PartitionStyle
  }
  $part = New-Partition -DiskNumber $disk.Number -UseMaximumSize -DriveLetter $DriveLetter[0]
  Format-Volume -Partition $part -FileSystem NTFS -NewFileSystemLabel 'DWDATA' -Confirm:$false | Out-Null
  Write-Host "phase: VHD $VhdPath -> PhysicalDrive$($disk.Number) ($PartitionStyle), letter $($DriveLetter[0]):"
  return @{ DiskNumber = $disk.Number; Letter = $DriveLetter[0] }
}

function Dismount-DwVhd {
  param([Parameter(Mandatory)][string]$VhdPath)
  Invoke-DwDiskpart @"
select vdisk file="$VhdPath"
detach vdisk
"@
}

function Mount-DwVhd {
  # Re-attach an existing VHD (disk number may differ from the first attach).
  param([Parameter(Mandatory)][string]$VhdPath, [Parameter(Mandatory)][int]$SizeMB)
  Invoke-DwDiskpart @"
select vdisk file="$VhdPath"
attach vdisk
"@
  return Get-DwVhdDisk -SizeMB $SizeMB
}

function New-DwSeedFile {
  # One seeded binary file; returns its manifest entry (sha measured, never
  # assumed — the manifest IS the ground truth).
  param(
    [Parameter(Mandatory)][string]$RootPath,
    [Parameter(Mandatory)][string]$RelPath,
    [Parameter(Mandatory)][long]$SizeBytes,
    [Parameter(Mandatory)][int]$Seed
  )
  $p = Join-Path $RootPath ($RelPath -replace '/', '\')
  $dir = Split-Path $p -Parent
  if ($dir -and -not (Test-Path $dir)) { New-Item -ItemType Directory -Path $dir -Force | Out-Null }
  $rng = [System.Random]::new($Seed)
  $chunk = [byte[]]::new(1MB)
  $fs = [System.IO.FileStream]::new($p, 'Create', 'Write', 'None')
  try {
    [long]$remaining = $SizeBytes
    while ($remaining -gt 0) {
      $n = [int][Math]::Min($remaining, $chunk.Length)
      $rng.NextBytes($chunk)
      $fs.Write($chunk, 0, $n)
      $remaining -= $n
    }
  }
  finally { $fs.Dispose() }
  return [pscustomobject]@{
    path   = $RelPath
    size   = $SizeBytes
    sha256 = (Get-FileHash -Path $p -Algorithm SHA256).Hash.ToLowerInvariant()
    expect = 'live'
  }
}

function New-DwFragSet {
  # Interleaved appends: N files written in round-robin 1 MiB chunks, so NTFS
  # must interleave their extents — real multi-run fragmentation.
  param(
    [Parameter(Mandatory)][string]$RootPath,
    [Parameter(Mandatory)][string[]]$RelPaths,
    [Parameter(Mandatory)][long]$EachBytes,
    [Parameter(Mandatory)][int]$Seed
  )
  $streams = @()
  foreach ($rel in $RelPaths) {
    $p = Join-Path $RootPath ($rel -replace '/', '\')
    $dir = Split-Path $p -Parent
    if ($dir -and -not (Test-Path $dir)) { New-Item -ItemType Directory -Path $dir -Force | Out-Null }
    $streams += [System.IO.FileStream]::new($p, 'Create', 'Write', 'None')
  }
  $rng = [System.Random]::new($Seed)
  $chunk = [byte[]]::new(1MB)
  try {
    [long]$written = 0
    while ($written -lt $EachBytes) {
      $n = [int][Math]::Min(1MB, $EachBytes - $written)
      $rng.NextBytes($chunk)
      foreach ($s in $streams) { $s.Write($chunk, 0, $n) }
      $written += $n
    }
  }
  finally {
    foreach ($s in $streams) { $s.Dispose() }
  }
  $entries = @()
  foreach ($rel in $RelPaths) {
    $p = Join-Path $RootPath ($rel -replace '/', '\')
    $entries += [pscustomobject]@{
      path   = $rel
      size   = $EachBytes
      sha256 = (Get-FileHash -Path $p -Algorithm SHA256).Hash.ToLowerInvariant()
      expect = 'live'
    }
  }
  return $entries
}

function Write-DwManifest {
  param([Parameter(Mandatory)]$Entries, [Parameter(Mandatory)][string]$Path)
  @{ entries = $Entries } | ConvertTo-Json -Depth 5 | Set-Content -Path $Path -Encoding utf8
  Write-Host "manifest: $Path ($(@($Entries).Count) entries)"
}

function Read-DwManifest {
  param([Parameter(Mandatory)][string]$Path)
  return (Get-Content -Path $Path -Raw | ConvertFrom-Json).entries
}

function Set-DwExpect {
  param([Parameter(Mandatory)]$Entries, [Parameter(Mandatory)][string]$Path, [Parameter(Mandatory)][string]$Expect)
  $hit = $false
  foreach ($e in $Entries) {
    if ($e.path -eq $Path) {
      $e.expect = $Expect
      $hit = $true
    }
  }
  if (-not $hit) { throw "manifest entry not found: $Path" }
}
