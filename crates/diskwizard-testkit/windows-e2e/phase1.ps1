# phase1.ps1 — MBR VHD: real seeding, real deletions (permanent, recycle-bin,
# folder), then the engine scans + recovers through \\.\PhysicalDriveN.
# Every expectation is enforced by dw-e2e's exit code; the manifest is the
# ground truth (SHA-256 measured after writing, never assumed).

param(
  [Parameter(Mandatory)][string]$VhdPath,
  [Parameter(Mandatory)][int]$SizeMB,
  [Parameter(Mandatory)][string]$DwE2eExe,
  [Parameter(Mandatory)][string]$ResultsDir
)

. "$PSScriptRoot/common.ps1"

$info = New-DwVhd -VhdPath $VhdPath -SizeMB $SizeMB -PartitionStyle MBR -DriveLetter 'Y'
$root = "$($info.Letter):\"
$dev = "\\.\PhysicalDrive$($info.DiskNumber)"

New-Item -ItemType Directory -Path $ResultsDir -Force | Out-Null
$scanOut = Join-Path $ResultsDir 'scan.json'
$resultsOut = Join-Path $ResultsDir 'results.json'
$recovered = Join-Path $ResultsDir 'recovered'
$manifestPath = Join-Path $ResultsDir 'manifest.json'

# --- seed: categories, sizes, real fragmentation, folder structure ---
$entries = @()
$entries += New-DwSeedFile -RootPath $root -RelPath 'readme.txt' -SizeBytes 24 -Seed 1001
$entries += New-DwSeedFile -RootPath $root -RelPath 'config.json' -SizeBytes 312 -Seed 1002
$entries += New-DwSeedFile -RootPath $root -RelPath 'notes.md' -SizeBytes 780 -Seed 1003
$entries += New-DwSeedFile -RootPath $root -RelPath 'docs/report.txt' -SizeBytes 300KB -Seed 1101
$entries += New-DwSeedFile -RootPath $root -RelPath 'docs/draft.txt' -SizeBytes 45KB -Seed 1102
$entries += New-DwSeedFile -RootPath $root -RelPath 'photos/pic_001.jpg' -SizeBytes 400KB -Seed 1201
$entries += New-DwSeedFile -RootPath $root -RelPath 'photos/pic_002.jpg' -SizeBytes 180KB -Seed 1202
$entries += New-DwSeedFile -RootPath $root -RelPath 'photos/pic_004.jpg' -SizeBytes 220KB -Seed 1203
$entries += New-DwFragSet -RootPath $root -RelPaths @('media/frag1.bin', 'media/frag2.bin', 'media/frag3.bin') -EachBytes 2MB -Seed 1300
$entries += New-DwSeedFile -RootPath $root -RelPath 'media/film.mp4' -SizeBytes 12MB -Seed 1301
$entries += New-DwSeedFile -RootPath $root -RelPath 'media/clip.mp4' -SizeBytes 4MB -Seed 1302
$entries += New-DwSeedFile -RootPath $root -RelPath 'media/archive.zip' -SizeBytes 5MB -Seed 1303
$entries += New-DwSeedFile -RootPath $root -RelPath 'trash/old_notes.txt' -SizeBytes 100 -Seed 1401
$entries += New-DwSeedFile -RootPath $root -RelPath 'trash/pic_005.jpg' -SizeBytes 500KB -Seed 1402
Write-DwManifest -Entries $entries -Path $manifestPath

# --- deletions: the REAL filesystem does the work ---
# ORDER MATTERS: the recycle-bin delete CREATES new MFT records ($R/$I files
# in $Recycle.Bin), and a freed record is prime reuse material — deleting a
# file and then recycling another can steal the first one's MFT record,
# making it unrecoverable via MFT scan (record reuse is real filesystem
# behavior, not an engine bug; proven at run 46526525092: trash/old_notes.txt
# 'not-found' because the recycle $R write reused its record). So: recycle
# FIRST, then the permanent deletes — after which nothing creates records.

# 1) recycle-bin delete; verified honestly, with a recorded-reason fallback
#    if the shell recycle API is unavailable in the headless session.
try {
  Add-Type -AssemblyName Microsoft.VisualBasic
  [Microsoft.VisualBasic.FileIO.FileSystem]::DeleteFile(
    (Join-Path $root 'photos/pic_004.jpg'),
    [Microsoft.VisualBasic.FileIO.UIOption]::OnlyErrorDialogs,
    [Microsoft.VisualBasic.FileIO.RecycleOption]::SendToRecycleBin)
  if (Test-Path (Join-Path $root 'photos/pic_004.jpg')) {
    throw 'SendToRecycleBin returned but the file still exists'
  }
  Set-DwExpect -Entries $entries -Path 'photos/pic_004.jpg' -Expect 'recycle'
  Write-Host 'delete: recycle-bin API moved pic_004.jpg to $Recycle.Bin (expect: recycle)'
}
catch {
  Write-Host "WARNING: recycle API unavailable in this session ($($_.Exception.Message)); recording the reason and falling back to a permanent delete (expect: deleted). No result is faked."
  if (Test-Path (Join-Path $root 'photos/pic_004.jpg')) {
    Remove-Item -LiteralPath (Join-Path $root 'photos/pic_004.jpg') -Force
  }
  Set-DwExpect -Entries $entries -Path 'photos/pic_004.jpg' -Expect 'deleted'
}

# 2) permanent delete (Shift+Delete semantics)
Remove-Item -LiteralPath (Join-Path $root 'trash/old_notes.txt') -Force
Set-DwExpect -Entries $entries -Path 'trash/old_notes.txt' -Expect 'deleted'

# 3) folder delete: the whole media/ tree and its children
Remove-Item -LiteralPath (Join-Path $root 'media') -Recurse -Force
foreach ($e in $entries) {
  # OS-deleted non-resident files: this storage may trim freed
  # extents (see the surgical-delete section below) - identical bytes
  # OR an exactly-sized all-zero buffer pass; anything else fails.
  if ($e.path -like 'media/*') { $e.expect = 'deleted-or-trimmed' }
}

# 4) second permanent delete
Remove-Item -LiteralPath (Join-Path $root 'trash/pic_005.jpg') -Force
Set-DwExpect -Entries $entries -Path 'trash/pic_005.jpg' -Expect 'deleted-or-trimmed'

Write-DwManifest -Entries $entries -Path $manifestPath

# --- validate through the RAW DEVICE (partition parser + engine) ---
# --- flush the volume cache before ANY raw-device read ---
# Volume writes (seeding + deletions) live in the volume's write-back cache;
# \\.\PhysicalDriveN reads the disk BENEATH that cache. Without an explicit
# flush the scan reads the format-time state — proven on run 46524023960:
# the record-0 dump showed $MFT real_size 16384 B = exactly the 16
# format-time records, on a volume the seeding had just grown past 40
# records. Write-VolumeCache flushes the cache to disk first.
Write-VolumeCache -DriveLetter $info.Letter

# --- surgical deleted-file scenario (byte-identical proof, trim-proof) ---
# This runner's storage returns zeroed reads for freed extents even with
# NTFS DisableDeleteNotify=1 set before the mount (the setting is boot-time
# here - empirically proven on runs 46529066159 and 46531558524: every
# OS-deleted non-resident file recovered as an exactly-sized all-zero
# buffer while live files stayed byte-identical and the resident deleted
# file survived inside its MFT record). To still PROVE byte-identical
# deleted-record recovery on real NTFS hardware, one file is deleted
# surgically: with the VHD detached, clear its MFT record's in-use bit
# (flags byte at record offset 22) directly through the VHD file, AND free
# its clusters in $Bitmap - the exact on-disk state a real deletion leaves
# (in-use bit clear + $Bitmap bits clear). No OS delete happens, so no trim
# can occur and the bytes stay on disk. Clearing the $Bitmap bits matters
# since the reference viability model (NTFSSearchDLL FUN_18001acc0 @
# :21190-21263, worklog/REF-NTFS.md §6) destroys deleted records whose
# every run is still claimed - leaving the bits allocated would mark the
# surgical victim destroyed instead of deleted. The manifest then REQUIRES
# byte-identical recovery of that record.
$scanPre = Join-Path $ResultsDir 'scan-pre.json'
Write-Host "phase1: scan (attached, to locate the record) $dev"
& $DwE2eExe 'scan' '--device' $dev '--out' $scanPre
if ($LASTEXITCODE -ne 0) { throw "dw-e2e scan failed with exit code $LASTEXITCODE" }
$scan1 = Get-Content -Path $scanPre -Raw | ConvertFrom-Json
$target = @($scan1.nodes | Where-Object { $_.name -eq 'report.txt' }) | Select-Object -First 1
if (-not $target) { throw 'report.txt not found in the pre-surgical scan' }
$bitmapRuns = @($scan1.volume.bitmap_data)
if ($bitmapRuns.Count -eq 0) { throw 'scan output carries no $Bitmap data locations - cannot simulate a real deletion' }

Dismount-DwVhd -VhdPath $VhdPath
$flagOffset = [long]$scan1.volume.partition_offset_bytes + [long]$scan1.volume.mft_byte_offset + [long]$target.record * [long]$scan1.volume.record_size + 22
$partOff = [long]$scan1.volume.partition_offset_bytes
$fs = [System.IO.FileStream]::new($VhdPath, 'Open', 'ReadWrite', 'ReadWrite')
try {
  $null = $fs.Seek($flagOffset, 'Begin')
  $flags = $fs.ReadByte()
  if ($flags -lt 0) { throw 'cannot read the record flags byte' }
  if (($flags -band 1) -eq 0) { throw "record $($target.record) in-use bit already clear - unexpected" }
  $null = $fs.Seek($flagOffset, 'Begin')
  $fs.WriteByte([byte]($flags -band 0xFE))
  # Free each cluster of each run in $Bitmap: byte index = cluster / 8,
  # located inside the $Bitmap data segments (volume-absolute offsets),
  # bit = cluster % 8.
  $freed = [long]0
  foreach ($run in @($target.runs)) {
    if ($null -eq $run.lcn) { continue }  # sparse run: nothing to free
    for ($c = [long]$run.lcn; $c -lt ([long]$run.lcn + [long]$run.clusters); $c++) {
      $byteIndex = [math]::Floor($c / 8)
      $bit = [int]($c % 8)
      $local = [long]$byteIndex
      $abs = [long]-1
      foreach ($b in $bitmapRuns) {
        if ($local -lt [long]$b.bytes) { $abs = [long]$b.offset_bytes + $local; break }
        $local -= [long]$b.bytes
      }
      if ($abs -lt 0) { throw "cluster $c is beyond the $Bitmap data segments" }
      $vhdByte = $partOff + $abs
      $null = $fs.Seek($vhdByte, 'Begin')
      $v = $fs.ReadByte()
      if ($v -lt 0) { throw "cannot read `$Bitmap byte at VHD offset $vhdByte" }
      $null = $fs.Seek($vhdByte, 'Begin')
      $fs.WriteByte([byte]($v -band ((-bnot (1 -shl $bit)) -band 0xFF)))
      $freed++
    }
  }
  $fs.Flush()
}
finally { $fs.Dispose() }
Write-Host ("phase1: surgical delete - report.txt (record {0}) in-use bit cleared at VHD byte offset {1}; {2} clusters freed in `$Bitmap" -f $target.record, $flagOffset, $freed)
Set-DwExpect -Entries $entries -Path 'docs/report.txt' -Expect 'deleted'
Write-DwManifest -Entries $entries -Path $manifestPath

$disk = Mount-DwVhd -VhdPath $VhdPath -SizeMB $SizeMB
$dev = "\\.\PhysicalDrive$($disk.Number)"
Write-Host "phase1: remounted as $dev"

Write-Host "phase1: plan $dev"
& $DwE2eExe 'plan' '--device' $dev
if ($LASTEXITCODE -ne 0) { throw "dw-e2e plan failed with exit code $LASTEXITCODE" }

Write-Host "phase1: scan $dev"
& $DwE2eExe 'scan' '--device' $dev '--out' $scanOut
if ($LASTEXITCODE -ne 0) { throw "dw-e2e scan failed with exit code $LASTEXITCODE" }

Write-Host 'phase1: recover + byte-verify against the manifest'
& $DwE2eExe 'recover' '--device' $dev '--manifest' $manifestPath '--out-dir' $recovered '--results' $resultsOut
if ($LASTEXITCODE -ne 0) { throw "dw-e2e recover FAILED expectations (exit $LASTEXITCODE) — see $resultsOut" }

if (@(Get-ChildItem -LiteralPath (Join-Path $root '$Recycle.Bin') -Recurse -Filter '$R*' -ErrorAction SilentlyContinue).Count -gt 0) {
  Write-Host 'phase1: $Recycle.Bin holds $R twins (the recycle-moved data lives there, as expected)'
}

Dismount-DwVhd -VhdPath $VhdPath
Write-Host 'phase1: PASS — seeded MBR VHD, permanent/recycle/folder deletions, raw-device scan + byte-identical recovery'
