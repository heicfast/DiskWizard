# phase2.ps1 — GPT VHD: seed, learn the MFT record number of a chosen file
# with our own engine, detach, corrupt exactly that record through the VHD
# file (a fixed VHD stores disk bytes linearly), re-attach and prove: the
# target is gone and every survivor still recovers byte-identical.

param(
  [Parameter(Mandatory)][string]$VhdPath,
  [Parameter(Mandatory)][int]$SizeMB,
  [Parameter(Mandatory)][string]$DwE2eExe,
  [Parameter(Mandatory)][string]$ResultsDir
)

. "$PSScriptRoot/common.ps1"

$info = New-DwVhd -VhdPath $VhdPath -SizeMB $SizeMB -PartitionStyle GPT -DriveLetter 'Z'
$root = "$($info.Letter):\"
$dev = "\\.\PhysicalDrive$($info.DiskNumber)"

New-Item -ItemType Directory -Path $ResultsDir -Force | Out-Null
$scan1 = Join-Path $ResultsDir 'scan-before-corruption.json'
$scan2 = Join-Path $ResultsDir 'scan-after-corruption.json'
$resultsOut = Join-Path $ResultsDir 'results.json'
$recovered = Join-Path $ResultsDir 'recovered'
$manifestPath = Join-Path $ResultsDir 'manifest.json'

# --- seed ---
$entries = @()
$entries += New-DwSeedFile -RootPath $root -RelPath 'readme.txt' -SizeBytes 24 -Seed 2001
$entries += New-DwSeedFile -RootPath $root -RelPath 'docs/budget.xlsx' -SizeBytes 800KB -Seed 2101
$entries += New-DwSeedFile -RootPath $root -RelPath 'photos/hero.png' -SizeBytes 1MB -Seed 2201
$entries += New-DwSeedFile -RootPath $root -RelPath 'media/talk.mp4' -SizeBytes 8MB -Seed 2301
$entries += New-DwSeedFile -RootPath $root -RelPath 'data/survey.csv' -SizeBytes 250KB -Seed 2401
$entries += New-DwFragSet -RootPath $root -RelPaths @('data/frag-a.bin', 'data/frag-b.bin') -EachBytes 1MB -Seed 2500
$entries += New-DwSeedFile -RootPath $root -RelPath 'crash-target.bin' -SizeBytes 1MB -Seed 2601
Write-DwManifest -Entries $entries -Path $manifestPath

# --- learn the target's MFT record with the engine itself ---
# --- flush the volume cache before ANY raw-device read ---
# Volume writes (seeding + deletions) live in the volume's write-back cache;
# \\.\PhysicalDriveN reads the disk BENEATH that cache. Without an explicit
# flush the scan reads the format-time state — proven on run 46524023960:
# the record-0 dump showed $MFT real_size 16384 B = exactly the 16
# format-time records, on a volume the seeding had just grown past 40
# records. Write-VolumeCache flushes the cache to disk first.
Write-VolumeCache -DriveLetter $info.Letter

Write-Host "phase2: scan (attached) $dev -> $scan1"
& $DwE2eExe 'scan' '--device' $dev '--out' $scan1
if ($LASTEXITCODE -ne 0) { throw "dw-e2e scan failed with exit code $LASTEXITCODE" }

$scan = Get-Content -Path $scan1 -Raw | ConvertFrom-Json
$node = @($scan.nodes | Where-Object { $_.name -eq 'crash-target.bin' }) | Select-Object -First 1
if (-not $node) { throw 'crash-target.bin not found in the pre-corruption scan' }
Write-Host ("phase2: crash-target.bin is MFT record {0} (mft_byte_offset {1}, record_size {2}, partition_offset {3})" -f $node.record, $scan.volume.mft_byte_offset, $scan.volume.record_size, $scan.volume.partition_offset_bytes)

# --- detach and corrupt exactly that record through the VHD file ---
Dismount-DwVhd -VhdPath $VhdPath
$offset = [long]$scan.volume.partition_offset_bytes + [long]$scan.volume.mft_byte_offset + [long]$node.record * [long]$scan.volume.record_size
$recordSize = [int]$scan.volume.record_size
$garbage = [byte[]]::new($recordSize)
for ($i = 0; $i -lt $garbage.Length; $i++) { $garbage[$i] = 0xEE }
$fs = [System.IO.FileStream]::new($VhdPath, 'Open', 'ReadWrite', 'ReadWrite')
try {
  $null = $fs.Seek($offset, 'Begin')
  $fs.Write($garbage, 0, $garbage.Length)
}
finally { $fs.Dispose() }
Write-Host ("phase2: corrupted {0} bytes at VHD byte offset {1} (the target's MFT record)" -f $recordSize, $offset)

Set-DwExpect -Entries $entries -Path 'crash-target.bin' -Expect 'gone'
Write-DwManifest -Entries $entries -Path $manifestPath

# --- re-attach (disk number may differ) and validate ---
$disk = Mount-DwVhd -VhdPath $VhdPath -SizeMB $SizeMB
$dev2 = "\\.\PhysicalDrive$($disk.Number)"
Write-Host "phase2: scan (after corruption) $dev2"
& $DwE2eExe 'scan' '--device' $dev2 '--out' $scan2
if ($LASTEXITCODE -ne 0) { throw "dw-e2e scan failed with exit code $LASTEXITCODE" }

Write-Host 'phase2: recover + byte-verify survivors, target must be gone'
& $DwE2eExe 'recover' '--device' $dev2 '--manifest' $manifestPath '--out-dir' $recovered '--results' $resultsOut
if ($LASTEXITCODE -ne 0) { throw "dw-e2e recover FAILED expectations (exit $LASTEXITCODE) — see $resultsOut" }

Dismount-DwVhd -VhdPath $VhdPath
Write-Host 'phase2: PASS — GPT VHD, single-record MFT corruption, survivors byte-identical, target proven gone'
