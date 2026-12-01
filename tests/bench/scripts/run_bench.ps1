# run_bench.ps1 — DiskWizard realistic benchmark scenario runner (T4–T8).
# One scenario per invocation: VHD create/attach/format -> realistic seed
# corpus -> decay (deletion/format/corruption/overwrite) -> clean detach ->
# engine-independent ground-truth checks through the VHD file -> dw-e2e CLI
# capture (plan/scan/recover) -> ipc-bench capture -> env capture.
# Ground truth is the seed manifest + cluster-offset checks; NEVER the
# engine's own output (worklog/SCENARIOS.md, worklog/METRICS.md).
param(
  [Parameter(Mandatory)][string]$Scenario,
  [Parameter(Mandatory)][string]$WorkDir,       # scratch (VHD lives here)
  [Parameter(Mandatory)][string]$OutDir,        # artifacts out
  [Parameter(Mandatory)][string]$DwExe,         # dw-e2e.exe
  [Parameter(Mandatory)][string]$IpcExe,        # ipc-bench.exe
  [int]$SizeMB = 2048,
  [int]$CorruptRecords = 9,                     # mft_record_damage: records 24..(24+N-1)
  [switch]$KeepVhd                              # compress+keep VHD for reference jobs
)
$ErrorActionPreference = 'Stop'
$repoRoot = Split-Path (Split-Path (Split-Path $PSScriptRoot -Parent) -Parent) -Parent  # scripts -> bench -> tests -> repo
$common = Join-Path $repoRoot 'crates\diskwizard-testkit\windows-e2e\common.ps1'
if (-not (Test-Path $common)) { throw "bench: common.ps1 missing at $common" }
. $common

# ---- corpus spec (SCENARIOS.md §1: 233 files / ~908 MB, 4 tiers) ----------
$script:MAGIC = @{
  jpg='FFD8FFE0'; png='89504E47'; heic='000000146674797068656963'; cr2='49492A00100000004352'
  nef='49492A00000000004E4546'; arw='49492A0000000000415257'; tif='49492A00'; pdf='25504446'
  docx='504B0304'; xlsx='504B0304'; pptx='504B0304'; zip='504B0304'; sevenz='377ABCAF271C'
  rar='526172211A0700'; mp3='49443303'; wav='52494646'; flac='664C6143'; mp4='000000146674797069736F6D'
  mov='000000146674797071742020'; avi='52494646'; mkv='1A45DFA3'; db='53514C69746520666F726D61742033'
  txt=''; json=''; md=''; py=''; rs=''; ts=''; csv=''; ini=''; dll='4D5A9000'
}
# tier -> @{ count; minKB; maxKB } — sizes drawn deterministically per index.
$script:Tiers = @{
  small = @{ n = 78; min = 1;    max = 4 }
  mid   = @{ n = 125; min = 5;   max = 1024 }
  large = @{ n = 26;  min = 1024; max = 51200 }
  huge  = @{ n = 4;   min = 51200; max = 51200 }
}
# category -> files: ext pool + relative dir + tier mix (approx SCENARIOS.md)
$script:CatSpec = @(
  @{ cat='images';    exts=@('jpg','png','heic','cr2','nef','arw','tif'); dir='DCIM\100CANON'; small=10; mid=40; large=8 }
  @{ cat='images';    exts=@('jpg','png'); dir='Photos\旅行_2026'; small=4; mid=12; large=2 }
  @{ cat='video';     exts=@('mp4','mov','avi','mkv'); dir='media'; small=2; mid=8; large=12 }
  @{ cat='video';     exts=@('mp4','mov'); dir='media'; huge=2 }
  @{ cat='documents'; exts=@('pdf','docx','xlsx','pptx'); dir='Documents\Work\2026\Q4\Reports'; small=8; mid=30; large=4 }
  @{ cat='documents'; exts=@('pdf','docx'); dir='Documents\Personal'; small=6; mid=14; large=2 }
  @{ cat='archives';  exts=@('zip','sevenz','rar'); dir='Backups_2026-11'; small=6; mid=16; large=6 }
  @{ cat='audio';     exts=@('mp3','flac','wav'); dir='audio'; small=4; mid=12; large=6 }
  @{ cat='code';      exts=@('py','rs','ts','json','csv','md'); dir='code\proj\src\deep\nested'; small=24; mid=6; large=0 }
  @{ cat='sqlite';    exts=@('db'); dir='db'; small=2; mid=4; large=1 }
  @{ cat='system';    exts=@('dll','txt','ini'); dir='systemish'; small=6; mid=5; large=0 }
  @{ cat='other';     exts=@('txt','log','md','jpg'); dir='杂項\misc'; small=6; mid=8; large=1 }
  @{ cat='images';    exts=@('tif','jpg'); dir='scans'; huge=2 }
  @{ cat='audio';     exts=@('wav'); dir='audio'; huge=1 }
)
$script:EmptyDirs = @('empty_01','empty_02','Photos\旅行_2026\空','Documents\Work\2025','code\legacy','media\old','杂項\空目录')
$script:LongDir = 'L1dir\L2dir\L3dir\L4dir\L5dir\L6dir\L7dir\L8dir'  # 8 levels + long names > 260 chars

function New-BenchRng([int]$Seed) { [System.Random]::new(1000000 + $Seed) }

function Write-BenchFile {
  # deterministic bytes: magic prefix + seeded PRNG body; pins mtime; returns nothing
  param([string]$Path, [string]$Ext, [long]$SizeBytes, [int]$Seed, [datetime]$MTime)
  $dir = Split-Path $Path -Parent
  if ($dir -and -not (Test-Path $dir)) { New-Item -ItemType Directory -Path $dir -Force | Out-Null }
  $rng = New-BenchRng $Seed
  $fs = [System.IO.FileStream]::new($Path, 'Create', 'Write', 'None')
  try {
    $hex = $script:MAGIC[$Ext]
    if ($hex) { $b = [byte[]]::new($hex.Length / 2); for ($i = 0; $i -lt $b.Length; $i++) { $b[$i] = [Convert]::ToByte($hex.Substring($i * 2, 2), 16) }; $fs.Write($b, 0, $b.Length) }
    $chunk = [byte[]]::new(1MB); [long]$rem = $SizeBytes - ($hex.Length / 2)
    while ($rem -gt 0) { $n = [int][Math]::Min($rem, $chunk.Length); $rng.NextBytes($chunk); $fs.Write($chunk, 0, $n); $rem -= $n }
  } finally { $fs.Dispose() }
  [System.IO.File]::SetLastWriteTimeUtc($Path, $MTime.ToUniversalTime())
}

function Get-FirstLcn([string]$Path) {
  # engine-independent extent probe: first cluster of the file on THIS volume
  try {
    $layout = fsutil file layout $Path 2>$null
    foreach ($ln in $layout) { if ($ln -match 'lcn:\s*(\d+)') { return [long]$Matches[1] } }
  } catch {}
  return -1
}

function Invoke-BenchCorpus {
  # builds the realistic corpus; returns manifest entries (ground truth)
  param([string]$Root, [string]$PartOffset, [int]$ClusterSize)
  $entries = @(); $i = 0
  $base = [datetime]::new(2026, 10, 1, 9, 0, 0, [System.DateTimeKind]::Utc)
  foreach ($spec in $script:CatSpec) {
    foreach ($tier in @('small', 'mid', 'large', 'huge')) {
      $n = $spec[$tier]; if (-not $n) { continue }
      for ($k = 0; $k -lt $n; $k++) {
        $i++
        $t = $script:Tiers[$tier]
        $rng = New-BenchRng (7000 + $i)
        $kb = $rng.Next($t.min, $t.max + 1); if ($tier -eq 'huge') { $kb = $t.min }
        $size = [long]$kb * 1KB
        if ($tier -eq 'huge') { $size = switch ($i % 4) { 0 {150MB} 1 {120MB} 2 {90MB} default {60MB} } }
        $ext = $spec.exts[$rng.Next($spec.exts.Count)]
        $name = "$($spec.cat)_$('{0:d3}' -f $i).$ext"
        $rel = "$($spec.dir)\$name"
        $p = Join-Path $Root $rel
        Write-BenchFile -Path $p -Ext $ext -SizeBytes $size -Seed (9000 + $i) -MTime $base.AddMinutes(37 * $i)
        $entries += [pscustomobject]@{
          path = ($rel -replace '\\', '/'); category = $spec.cat; ext = $ext; size = $size
          sha256 = (Get-FileHash -Path $p -Algorithm SHA256).Hash.ToLowerInvariant()
          mtime = $base.AddMinutes(37 * $i).ToString('o')
          head32 = ((Get-Content -Path $p -AsByteStream -TotalCount 32 | ForEach-Object { $_.ToString('x2') }) -join '')
          lcn = (Get-FirstLcn $p); fragmented = $false; attrs = ''
        }
      }
    }
  }
  # fragmentation: interleave the three biggest media files (New-DwFragSet round-robin)
  $fragRel = @('media\frag_media_1.bin', 'media\frag_media_2.bin', 'media\frag_media_3.bin')
  $fragEntries = New-DwFragSet -RootPath $Root -RelPaths $fragRel -EachBytes 6MB -Seed 31337
  foreach ($e in $fragEntries) {
    $e | Add-Member -NotePropertyName category -NotePropertyValue 'other'
    $e | Add-Member -NotePropertyName ext -NotePropertyValue 'bin'
    $e | Add-Member -NotePropertyName mtime -NotePropertyValue $base.ToString('o')
    $e | Add-Member -NotePropertyName head32 -NotePropertyValue ''
    $e | Add-Member -NotePropertyName lcn -NotePropertyValue (Get-FirstLcn (Join-Path $Root ($e.path -replace '/', '\')))
    $e | Add-Member -NotePropertyName fragmented -NotePropertyValue $true
    $e | Add-Member -NotePropertyName attrs -NotePropertyValue ''
    $entries += $e
  }
  # attributes (deterministic slices of the manifest; hard links + sparse excluded from victims)
  $hl = 0
  for ($j = 0; $j -lt $entries.Count; $j++) {
    $e = $entries[$j]; $p = Join-Path $Root ($e.path -replace '/', '\')
    # Deterministic attribute slices — the modulo classes COLLIDE by design:
    # j=83 is BOTH %20==3 (read-only) and %19==7 (ADS); j=243 is read-only and
    # %29==11 (sparse range); hard-link aliases share the inode of an
    # already-flagged original. Writing an ADS or a sparse range to a
    # READ-ONLY file fails ('Could not open the alternate data stream' —
    # observed at media/video_084.mp4 on runs 46553481004 and 46552094854),
    # so every write-class attribute is guarded: clear read-only if set,
    # write, restore — the recorded attrs stay the ground truth.
    if ($j % 20 -eq 3) { Set-ItemProperty $p -Name IsReadOnly -Value $true; $e.attrs += 'R' }
    if ($j % 23 -eq 5) { $f = Get-Item $p -Force; $f.Attributes += [IO.FileAttributes]::Hidden; $e.attrs += 'H' }
    if ($j % 19 -eq 7) {
      $ro = (Get-Item $p -Force).IsReadOnly
      if ($ro) { Set-ItemProperty $p -Name IsReadOnly -Value $false }
      Set-Content -Path $p -Stream 'bench_ads' -Value 'ads-payload-0123456789'
      if ($ro) { Set-ItemProperty $p -Name IsReadOnly -Value $true }
      $e.attrs += 'A'
    }
    if ($j % 29 -eq 11) {
      $ro = (Get-Item $p -Force).IsReadOnly
      if ($ro) { Set-ItemProperty $p -Name IsReadOnly -Value $false }
      fsutil sparse setflag $p | Out-Null
      fsutil sparse setrange $p 0 4096 | Out-Null
      if ($ro) { Set-ItemProperty $p -Name IsReadOnly -Value $true }
      $e.attrs += 'S'
    }
    if ($j % 15 -eq 9) { compact /c /f /q $p 2>$null | Out-Null; $e.attrs += 'C' }
    if ($hl -lt 12 -and $j % 17 -eq 4 -and $e.ext -in @('jpg','png')) {
      $alias = "Backups_2026-11\alias_$hl`_$(Split-Path $p -Leaf)"
      try { New-Item -ItemType HardLink -Path (Join-Path $Root $alias) -Target $p | Out-Null; $hl++
        $entries += [pscustomobject]@{ path = ($alias -replace '\\', '/'); category = $e.category; ext = $e.ext; size = $e.size
          sha256 = $e.sha256; mtime = $e.mtime; head32 = $e.head32; lcn = $e.lcn; fragmented = $false; attrs = 'L' } } catch {}
    }
  }
  foreach ($d in $script:EmptyDirs) { New-Item -ItemType Directory -Path (Join-Path $Root $d) -Force | Out-Null }
  # long-path file (> 260 chars) via .NET
  $lp = Join-Path $Root $script:LongDir
  $lpName = 'a_really_long_file_name_padding_padding_padding_padding_padding_padding_padding_padding_padding_final.txt'
  New-Item -ItemType Directory -Path $lp -Force | Out-Null
  try {
    $fs = [System.IO.FileStream]::new("\\?\$((Join-Path $Root "$script:LongDir\$lpName"))", 'Create')
    $b = [Text.Encoding]::UTF8.GetBytes('long-path content — 2026 benchmark'); $fs.Write($b, 0, $b.Length); $fs.Dispose()
    $entries += [pscustomobject]@{ path = (($script:LongDir + '\' + $lpName) -replace '\\', '/'); category = 'other'; ext = 'txt'
      size = 38; sha256 = ''; mtime = $base.ToString('o'); head32 = ''; lcn = -1; fragmented = $false; attrs = 'P' }
    $lpAbs = Join-Path $Root "$script:LongDir\$lpName"
    $entries[-1].sha256 = (Get-FileHash -LiteralPath "\\?\$lpAbs" -Algorithm SHA256).Hash.ToLowerInvariant()
  } catch { Write-Host "warn: long-path file failed: $_" }
  return , $entries
}

# ---- victim selection (deterministic; hard links/sparse excluded) ----------
function Get-BenchVictims($Entries) {
  $victims = @()
  for ($j = 0; $j -lt $Entries.Count; $j++) {
    $e = $Entries[$j]
    if ($e.attrs -match '[LS]') { continue }        # hard links + sparse: excluded (SCENARIOS §1.5)
    if ($j % 7 -eq 3 -and $victims.Count -lt 34) { $victims += $e }
  }
  return $victims
}

# ---- decay: one function per scenario, executed on the MOUNTED volume ------
function Invoke-BenchDecay {
  param([string]$Scenario, [string]$Root, [string]$VhdPath, $Entries, [int]$DiskNumber, [string]$DriveLetter)
  $victims = Get-BenchVictims $Entries
  $decayed = @()
  switch ($Scenario) {
    'recent_permanent_delete' { foreach ($v in $victims) { Remove-Item -LiteralPath (Join-Path $Root ($v.path -replace '/', '\')) -Force; $decayed += $v.path } }
    'recycle_bin_delete' {
      Add-Type -AssemblyName Microsoft.VisualBasic
      foreach ($v in ($victims | Select-Object -First 8)) {
        [Microsoft.VisualBasic.FileIO.FileSystem]::DeleteFile((Join-Path $Root ($v.path -replace '/', '\')), 'OnlyErrorDialogs', 'SendToRecycleBin')
        $decayed += $v.path
      }
    }
    'delete_folder_with_contents' {
      $folder = (Join-Path $Root 'Photos\旅行_2026')
      $decayed = @($Entries | Where-Object { $_.path -like 'Photos/旅行_2026/*' } | ForEach-Object { $_.path })
      Remove-Item -LiteralPath $folder -Recurse -Force
    }
    'quick_format' { Format-Volume -DriveLetter $DriveLetter[0] -FileSystem NTFS -NewFileSystemLabel 'DWDATA' -Confirm:$false | Out-Null; $decayed = $Entries | ForEach-Object { $_.path } }
    'full_format' {
      # A true full format is BLOCKED on the runner's VHD stack both ways:
      # Format-Volume -Full -> CIM 'Not Supported', and format.com /P:1 ->
      # 'Formatting thinly provisioned volume Y: without quick format is
      # not allowed' (runs 46580923554 and 46582857972 g1). The equivalent
      # decay is performed honestly instead: a quick format (fresh
      # filesystem, old MFT gone) followed by a zero-fill of every free
      # cluster — the /P:1 semantics: nothing of the old content survives.
      Format-Volume -DriveLetter $DriveLetter[0] -FileSystem NTFS -NewFileSystemLabel 'DWDATA' -Confirm:$false | Out-Null
      $vol = Get-Volume -DriveLetter $DriveLetter[0]
      $zpath = Join-Path $Root 'dw_zero_fill.tmp'
      $zfs = [System.IO.FileStream]::new($zpath, 'Create', 'Write', 'None')
      try {
        $zero = [byte[]]::new(4MB); [long]$written = 0
        [long]$target = [math]::Max([long]0, $vol.SizeRemaining - 1MB)   # 1 MB slack for FS metadata growth
        while ($written -lt $target) {
          $n = [int][Math]::Min([long]$zero.Length, $target - $written)
          $zfs.Write($zero, 0, $n); $written += $n
        }
        Write-Host ("bench: full_format zero-fill wrote {0:N0} B over the quick-formatted free space" -f $written)
      } catch [System.IO.IOException] {
        Write-Host "bench: full_format zero-fill stopped on volume-full (target reached)"
      } finally { $zfs.Dispose() }
      Remove-Item -LiteralPath $zpath -Force
      $decayed = $Entries | ForEach-Object { $_.path }
    }
    'delete_partition' {
      # remove the partition entry; VHD data bytes remain (probe/parse downstream)
      $decayed = $victims | ForEach-Object { $_.path }
      $script:PartitionDeleted = $true   # handled after detach by caller
    }
    'mft_record_damage' { foreach ($v in $victims) { Remove-Item -LiteralPath (Join-Path $Root ($v.path -replace '/', '\')) -Force; $decayed += $v.path }; $script:MftDamage = $true }
    'overwrite_50' { $decayed = Invoke-BenchOverwrite -Root $Root -Entries $Entries -Victims $victims -TargetPct 50 }
    'overwrite_80' { $decayed = Invoke-BenchOverwrite -Root $Root -Entries $Entries -Victims $victims -TargetPct 80 }
    'overwrite_100' { $decayed = Invoke-BenchOverwrite -Root $Root -Entries $Entries -Victims $victims -TargetPct 100 }
    'partial_overwrite' {
      foreach ($v in $victims) { Remove-Item -LiteralPath (Join-Path $Root ($v.path -replace '/', '\')) -Force; $decayed += $v.path }
      $script:PartialOverwrite = $true
    }
    'healthy_live' { $decayed = @() }
    'empty' { $decayed = @() }
    default { throw "unknown scenario: $Scenario" }
  }
  return @{ decayed = $decayed; victims = ($victims | ForEach-Object { $_.path }) }
}

function Invoke-BenchOverwrite {
  # realistic decay: after deleting victims, write NEW random files until the
  # volume is TargetPct% full, then delete them (users rarely notice at once).
  param([string]$Root, $Entries, $Victims, [int]$TargetPct)
  # victims are deleted FIRST (that is the scenario: their clusters are then
  # reused by the new fill files — realistic cluster-reuse decay); the fill
  # loop then grows the volume to the target fullness.
  foreach ($v in $Victims) { Remove-Item -LiteralPath (Join-Path $Root ($v.path -replace '/', '\')) -Force }
  $vol = Get-Volume -DriveLetter $Root[0]
  $freeTarget = [math]::Floor($vol.Size * (100 - $TargetPct) / 100)
  $toFill = $vol.SizeRemaining - $freeTarget
  New-Item -ItemType Directory -Path (Join-Path $Root 'decay') -Force | Out-Null
  $i = 0; $bytes = [long]0
  # A 2 GB volume with the ~1 GB corpus already sits at the 50% mark:
  # overwrite_50 legitimately has nothing to fill — recorded honestly,
  # never a crash (run 46580923554 g2 died on Remove-Item of a
  # never-created decay directory).
  if ($toFill -gt 0) {
    while ($bytes -lt $toFill) {
      $sz = [math]::Min(20MB, $toFill - $bytes); if ($sz -lt 1MB) { $sz = [math]::Max(1MB, $sz) }
      $p = Join-Path $Root "decay\fill_$('{0:d4}' -f $i).bin"
      try {
        Write-BenchFile -Path $p -Ext '' -SizeBytes $sz -Seed (31300 + $i) -MTime ([datetime]::UtcNow)
      } catch [System.IO.IOException] {
        # the fill files' own metadata (MFT records, $LogFile growth)
        # consumes space while filling: hitting volume-full means the
        # target fullness is REACHED — recorded, never a crash (run
        # 46582857972 g2 overwrite_100: 'There is not enough space on
        # the disk').
        break
      }
      $bytes += $sz; $i++
    }
  }
  Write-Host ("bench: overwrite target={0}%: to-fill={1:N0} B, wrote {2} fill file(s) / {3:N0} B" -f $TargetPct, [math]::Max([long]0, $toFill), $i, $bytes)
  Remove-Item -LiteralPath (Join-Path $Root 'decay') -Recurse -Force
  return @($Victims | ForEach-Object { $_.path })
}

# ---- ground truth: engine-independent cluster checks through the VHD ------
function Invoke-GroundTruth {
  # reads each victim's first cluster THROUGH the detached VHD file and
  # classifies content presence: intact / decayed / zeroed(trim) / unknown.
  param([string]$VhdPath, $Entries, [string]$DecayJson, [long]$PartOffset, [int]$ClusterSize)
  $decay = $DecayJson | ConvertFrom-Json
  $victimSet = @{}
  foreach ($p in ($decay.victims + $decay.decayed)) { $victimSet[$p] = $true }
  $byPath = @{}; foreach ($e in $Entries) { $byPath[$e.path] = $e }
  $fs = [System.IO.File]::OpenRead($VhdPath)
  $out = @{}; $trimUnmap = $false
  try {
    foreach ($path in $victimSet.Keys) {
      $e = $byPath[$path]
      if (-not $e) { $out[$path] = 'not-in-manifest'; continue }
      if ($e.lcn -lt 0) { $out[$path] = 'no-lcn'; continue }
      $off = $PartOffset + [long]$e.lcn * $ClusterSize
      try { $fs.Position = $off } catch { $out[$path] = 'seek-failed'; continue }
      $buf = [byte[]]::new([Math]::Min(32, $e.size)); $n = $fs.Read($buf, 0, $buf.Length)
      $hex = ($buf[0..($n - 1)] | ForEach-Object { $_.ToString('x2') }) -join ''
      if ($n -gt 0 -and ($buf | Where-Object { $_ -ne 0 }).Count -eq 0) { $out[$path] = 'zeroed'; $trimUnmap = $true }
      elseif ($e.head32 -and $hex.StartsWith($e.head32.Substring(0, [Math]::Min(16, $hex.Length)))) { $out[$path] = 'intact' }
      elseif ($hex.StartsWith('decab1e')) { $out[$path] = 'decayed' }
      else { $out[$path] = 'unknown' }
    }
  } finally { $fs.Dispose() }
  return @{ clusters = $out; trim_unmap = $trimUnmap }
}

# ---- helpers needing the detached VHD ---------------------------------------
function diskpart-clean-partition {
  param([string]$VhdPath)
  Invoke-DwDiskpart @"
select vdisk file="$VhdPath"
attach vdisk
select disk $script:DiskNum
"@
  # remove partition entry via diskpart (data bytes untouched in the file)
  $disk = Get-DwVhdDisk -SizeMB $script:SizeMB
  $p = Get-Partition -DiskNumber $disk.Number -ErrorAction SilentlyContinue | Select-Object -First 1
  if ($p) { Remove-Partition -DiskNumber $disk.Number -PartitionNumber $p.PartitionNumber -Confirm:$false }
  Dismount-DwVhd -VhdPath $VhdPath
}

function Invoke-MftDamage {
  # corrupt a documented record range with random bytes, through the VHD file
  param([string]$VhdPath, [int]$FirstRecord, [int]$Count, [long]$PartOffset, [int]$ClusterSize)
  $fs = [System.IO.File]::Open($VhdPath, 'Open', 'ReadWrite')
  try {
    # NTFS boot sector at partition start; MFT cluster LCN at 0x30 (8B); record
    # size at 0x40 is a SIGNED byte: values >= 0x80 are two's-complement
    # negatives meaning 2^(-v) BYTES per record (0xF6 = -10 -> 2^10 = 1024),
    # non-negative values mean v CLUSTERS per record. The old decode computed
    # 2^(v - 0x80) = 2^118 for 0xF6, seeking Position to ~8E+36 ('Arithmetic
    # operation resulted in an overflow' — run 46578209564). Cluster offset
    # uses the measured cluster size, not a hardcoded 8-sector assumption.
    $fs.Position = $PartOffset; $boot = [byte[]]::new(512); [void]$fs.Read($boot, 0, 512)
    $mftLcn = [BitConverter]::ToInt64($boot, 0x30)
    $rb = $boot[0x40]
    if ($rb -ge 0x80) { $recSize = [long][Math]::Pow(2, 256 - $rb) } else { $recSize = [long]$rb * $ClusterSize }
    if ($recSize -le 0) { throw "mft-damage: nonsensical record size $recSize (boot byte 0x$($rb.ToString('x2')))" }
    $mftOff = $PartOffset + $mftLcn * [long]$ClusterSize
    if ($mftOff -lt $PartOffset -or $mftOff -gt $fs.Length) { throw "mft-damage: MFT offset $mftOff outside the VHD ($($fs.Length))" }
    $rng = New-BenchRng 666
    for ($r = 0; $r -lt $Count; $r++) {
      $fs.Position = $mftOff + ($FirstRecord + $r) * $recSize
      $b = [byte[]]::new($recSize); $rng.NextBytes($b); $fs.Write($b, 0, $b.Length)
    }
    Write-Host "mft-damage: records $FirstRecord..$($FirstRecord + $Count - 1) at 0x$mftOff"
  } finally { $fs.Dispose() }
}

function Invoke-PartialOverwrite {
  # overwrite the first N sectors of each victim's extents through the VHD
  param([string]$VhdPath, $Entries, [long]$PartOffset, [int]$ClusterSize, [int]$Sectors)
  $fs = [System.IO.File]::Open($VhdPath, 'Open', 'ReadWrite')
  try {
    $decay = Get-Content (Join-Path $scDir 'decay.json') -Raw | ConvertFrom-Json
    foreach ($path in $decay.decayed) {
      $e = $Entries | Where-Object { $_.path -eq $path } | Select-Object -First 1
      if (-not $e -or $e.lcn -lt 0) { continue }
      $fs.Position = $PartOffset + [long]$e.lcn * $ClusterSize
      $b = [byte[]]::new($ClusterSize * [Math]::Ceiling($Sectors / 8))
      (New-BenchRng 777).NextBytes($b); $fs.Write($b, 0, $b.Length)
    }
  } finally { $fs.Dispose() }
}

# ---- main -------------------------------------------------------------------
$scDir = Join-Path $OutDir $Scenario
New-Item -ItemType Directory -Path $scDir -Force | Out-Null
$vhd = Join-Path $WorkDir "bench_$Scenario.vhd"
$logDir = Join-Path $scDir 'logs'; New-Item -ItemType Directory -Path $logDir -Force | Out-Null
$t0 = [datetime]::UtcNow
$info = $null
try {
  $info = New-DwVhd -VhdPath $vhd -SizeMB $SizeMB -PartitionStyle MBR -DriveLetter 'Y'
  $root = "$($info.Letter):\"
  $part = Get-Partition -DiskNumber $info.DiskNumber | Select-Object -First 1
  $clusterSize = 4096
  try { $clusterSize = [int](fsutil fsinfo ntfsInfo $root | Where-Object { $_ -match 'Bytes Per Cluster\s*:\s*(\d+)' } | ForEach-Object { $Matches[1] }) } catch {}
  Write-Host "bench: scenario=$Scenario disk=$($info.DiskNumber) cluster=$clusterSize partOffset=$($part.Offset)"

  $entries = Invoke-BenchCorpus -Root $root -PartOffset $part.Offset -ClusterSize $clusterSize
  Write-DwManifest -Entries $entries -Path (Join-Path $scDir 'manifest.json')

  $decay = Invoke-BenchDecay -Scenario $Scenario -Root $root -VhdPath $vhd -Entries $entries -DiskNumber $info.DiskNumber -DriveLetter 'Y'
  $decay | ConvertTo-Json -Depth 4 | Set-Content (Join-Path $scDir 'decay.json') -Encoding utf8
}
finally {
  if ($info) { Dismount-DwVhd -VhdPath $vhd }
}
# clean-detach contract: FAIL on any leftover file-backed disk
$leftover = @(Get-Disk | Where-Object { $_.BusType -eq 'File Backed Virtual' })
if ($leftover.Count -gt 0) { throw "UNCLEAN DETACH: $($leftover.Count) file-backed disk(s) remain" }

# post-detach VHD-file surgery for scenarios that need it
if ($script:PartitionDeleted) { diskpart-clean-partition -VhdPath $vhd }
if ($script:MftDamage) { Invoke-MftDamage -VhdPath $vhd -FirstRecord 24 -Count $CorruptRecords -PartOffset $part.Offset -ClusterSize $clusterSize }
if ($script:PartialOverwrite) { Invoke-PartialOverwrite -VhdPath $vhd -Entries $entries -PartOffset $part.Offset -ClusterSize $clusterSize -Sectors 8 }

# engine-independent ground truth + expected outcome
$gt = Invoke-GroundTruth -VhdPath $vhd -Entries $entries -DecayJson (Get-Content (Join-Path $scDir 'decay.json') -Raw) -PartOffset $part.Offset -ClusterSize $clusterSize
$expected = @{ scenario = $Scenario; trim_unmap = $gt.trim_unmap; partition_offset = $part.Offset; cluster_size = $clusterSize
  damaged_records = $(if ($script:MftDamage) { 24..(24 + $CorruptRecords - 1) } else { @() }); files = @{} }
foreach ($e in $entries) {
  $c = $gt.clusters[$e.path]
  $status = 'live'
  if ($gt.clusters.ContainsKey($e.path)) {
    switch ($c) {
      'intact'  { $status = 'recoverable-content-present' }
      'zeroed'  { $status = 'lost-trim-unmap' }
      'decayed' { $status = 'lost-cluster-reuse' }
      'unknown' { $status = 'unknown' }
      default   { $status = $c }
    }
  }
  $expected.files[$e.path] = $status
}
$expected | ConvertTo-Json -Depth 6 | Set-Content (Join-Path $scDir 'expected-outcome.json') -Encoding utf8

# dw-e2e expectations from the ground truth: the CLI run must ATTEMPT
# recovery of every deleted record. The manifest was written at seed time,
# when every file was live — dw-e2e defaults a missing expect to 'live',
# marks every deleted record wrong-state, and recovers NOTHING deleted,
# hollowing out the whole benchmark (recall would measure live files only).
# recycle_bin_delete moves the bytes under $RECYCLE.BIN (the 'recycle'
# class locates the $R twin by content); intact deleted clusters require
# byte-identical recovery; zeroed/decayed/unknown clusters are still
# attempted via 'deleted-or-trimmed' — the metrics score every outcome
# honestly from the recovered bytes, never from dw-e2e's exit code.
foreach ($e in $entries) {
  $isDecayed = $decay.decayed -contains $e.path
  $c = $gt.clusters[$e.path]
  $expect = if (-not $isDecayed) { 'live' }
  elseif ($Scenario -eq 'recycle_bin_delete') { 'recycle' }
  elseif ($c -eq 'intact') { 'deleted' }
  else { 'deleted-or-trimmed' }
  $e | Add-Member -NotePropertyName expect -NotePropertyValue $expect -Force
}
Write-DwManifest -Entries $entries -Path (Join-Path $scDir 'manifest.json')

# DiskWizard CLI path: plan -> scan -> recover against the detached VHD file
$dev = "\\?\$vhd"
$planLog = Join-Path $logDir 'dw-plan.txt'
$planJson = & $DwExe plan --device $dev 2>&1 | Tee-Object -FilePath $planLog
$partIndex = 0
try { $pj = ($planJson | Where-Object { $_ -match '^\s*\{' } | Select-Object -Last 1) | ConvertFrom-Json; $partIndex = $pj.partition_index } catch {}
$scanMs = [System.Diagnostics.Stopwatch]::StartNew()
& $DwExe scan --device $dev --partition $partIndex --out (Join-Path $scDir 'scan.json') *> (Join-Path $logDir 'dw-scan.txt')
$scanMs.Stop()
$recMs = [System.Diagnostics.Stopwatch]::StartNew()
& $DwExe recover --device $dev --partition $partIndex --manifest (Join-Path $scDir 'manifest.json') --out-dir (Join-Path $scDir 'recovered') --results (Join-Path $scDir 'results.json') *> (Join-Path $logDir 'dw-recover.txt')
$recMs.Stop()
# hash every recovered file (engine-independent content verification)
$hashes = @{}
$recDir = Join-Path $scDir 'recovered'
if (Test-Path $recDir) {
  Get-ChildItem $recDir -File -Recurse | ForEach-Object {
    $rel = $_.FullName.Substring($recDir.Length + 1) -replace '\\', '/'
    $hashes[$rel] = (Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
  }
}
@{ scan_ms = $scanMs.Elapsed.TotalMilliseconds; recover_ms = $recMs.Elapsed.TotalMilliseconds; recovered_hashes = $hashes } |
  ConvertTo-Json -Depth 4 | Set-Content (Join-Path $scDir 'cli-timings.json') -Encoding utf8

# IPC path (same engine behind the UI's connector; event stream recorded)
& $IpcExe --device $dev --out (Join-Path $scDir 'ipc-results.json') *> (Join-Path $logDir 'ipc-bench.txt')
if ($LASTEXITCODE -ne 0) { Write-Host "WARN: ipc-bench exited $LASTEXITCODE (see logs)" }

# environment capture
$env = @{ scenario = $Scenario; runner_os = 'windows'; cpu = (Get-CimInstance Win32_Processor).Name
  cores = $ENV:NUMBER_OF_PROCESSORS; ram_gb = [math]::Round((Get-CimInstance Win32_ComputerSystem).TotalPhysicalMemory / 1GB, 1)
  vhd_sha256 = (Get-FileHash $vhd -Algorithm SHA256).Hash.ToLowerInvariant(); vhd_size = (Get-Item $vhd).Length
  started_utc = $t0.ToString('o'); finished_utc = ([datetime]::UtcNow).ToString('o') }
$env | ConvertTo-Json | Set-Content (Join-Path $scDir 'env.json') -Encoding utf8

# manifest self-hash (T4: the manifest is versioned and hashed)
$mh = (Get-FileHash (Join-Path $scDir 'manifest.json') -Algorithm SHA256).Hash.ToLowerInvariant()
@{ manifest_sha256 = $mh; scenario = $Scenario } | ConvertTo-Json | Set-Content (Join-Path $scDir 'manifest-hash.json') -Encoding utf8

if ($KeepVhd) {
  # bounded artifact: compress the (2 GB) VHD for the reference-tool job
  $z = Join-Path $scDir "bench_$Scenario.vhd.zip"
  & 7z a -tzip -mx=1 $z $vhd 2>&1 | Select-Object -Last 2 | Out-Null
  if (-not (Test-Path $z)) { Compress-Archive -Path $vhd -DestinationPath $z -CompressionLevel Fastest }
  Remove-Item $vhd -Force
} else { Remove-Item $vhd -Force }
Write-Host "bench: DONE $Scenario -> $scDir"
