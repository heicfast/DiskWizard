# phase3.ps1 — quick format: after phase 2, format the volume (Windows quick
# format) and prove the engine scans a freshly formatted NTFS volume cleanly:
# no crash, no phantom files, an honest near-empty result. Recovering
# pre-format data requires deep scan — deliberately deferred (docs/ROADMAP.md).

param(
  [Parameter(Mandatory)][string]$VhdPath,
  [Parameter(Mandatory)][int]$SizeMB,
  [Parameter(Mandatory)][string]$DwE2eExe,
  [Parameter(Mandatory)][string]$ResultsDir
)

. "$PSScriptRoot/common.ps1"

$disk = Mount-DwVhd -VhdPath $VhdPath -SizeMB $SizeMB
$dev = "\\.\PhysicalDrive$($disk.Number)"

New-Item -ItemType Directory -Path $ResultsDir -Force | Out-Null
$scanOut = Join-Path $ResultsDir 'scan-after-format.json'

# Find the volume on the disk and quick-format it (Format-Volume without
# -Full is a quick format).
$part = Get-Partition -DiskNumber $disk.Number |
  Where-Object { $_.Type -notin @('Reserved', 'System') } |
  Select-Object -First 1
if (-not $part) { throw 'no data partition found on the attached VHD' }
$vol = $part | Get-Volume
if (-not $vol -or -not $vol.DriveLetter) { throw 'partition has no drive letter to format' }
Write-Host "phase3: quick-formatting $($vol.DriveLetter): (was $($vol.FileSystem) label $($vol.FileSystemLabel))"
Format-Volume -DriveLetter $vol.DriveLetter -FileSystem NTFS -NewFileSystemLabel 'DWDATA2' -Force -Confirm:$false | Out-Null

# Scan the freshly formatted volume through the raw device.
# Flush first: the quick format's final state must reach the disk before the
# raw-device read (same cache-coherency rule as phases 1-2; the scan reads
# beneath the volume cache).
Write-VolumeCache -DriveLetter $vol.DriveLetter
Write-Host "phase3: scan $dev after quick format"
& $DwE2eExe 'scan' '--device' $dev '--out' $scanOut
if ($LASTEXITCODE -ne 0) { throw "dw-e2e scan failed with exit code $LASTEXITCODE" }

$scan = Get-Content -Path $scanOut -Raw | ConvertFrom-Json
$summary = $scan.summary
Write-Host ("phase3: records {0}, live {1}, deleted {2}, unused {3}, corrupt {4}, torn {5}" -f $summary.total_records, $summary.live, $summary.deleted, $summary.unused, $summary.corrupt, $summary.torn)

# No user file may survive a quick format in the MFT walk (metadata records
# are all $-prefixed or directories; anything else would be a phantom).
# The ported listing filters (the reference's FUN_18001acc0 @ :21186-21189
# system-flag/NULL-name/$-prefix rules, commit 143f466) drop "System Volume
# Information" itself, so Windows' own mount artifacts under it (e.g.
# WPSettings.dat, created between format and scan) surface as lost-root
# orphans ("File Path Lost/<name>") instead of SVI-pathed files — the
# reference's own orphan semantics for children of filtered parents.
# Observed on device-e2e run 46798738685: the quick format zeroes the user
# records (no manifest file reappears — the walk's zeroed-record count
# collapses to all-zero slots), and the only lost-root orphan is the
# post-format Windows artifact. Those orphans are not resurrected user
# files; the manifest-path phantoms this check guards against stay caught.
$phantom = @($scan.nodes | Where-Object {
    -not $_.is_directory -and $_.path -and
    ($_.path -notlike '$*') -and
    ($_.path -notlike 'System Volume Information*') -and
    ($_.path -notlike 'File Path Lost/*')
  })
if ($phantom.Count -ne 0) {
  $phantom | ForEach-Object { Write-Host "phantom: $($_.path)" }
  throw "quick format must reset the MFT-visible user file set (found $($phantom.Count))"
}

Dismount-DwVhd -VhdPath $VhdPath
Remove-Item -Path $VhdPath -Force
Write-Host 'phase3: PASS — engine scans a quick-formatted volume cleanly (deep-scan recovery deferred by design, docs/ROADMAP.md)'
