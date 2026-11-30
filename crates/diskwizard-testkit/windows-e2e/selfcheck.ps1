# selfcheck.ps1 — verify the Windows raw-device read path (seek + read) on
# every run, against a synthetic image opened through the `\\.\` device
# namespace. This is the regression guard for the ReadFile-pointer bug found
# on run 46498702569 (probe(0) advanced the handle pointer; the partition read
# then returned sector 1 — the engine now seeks before every read).

param(
  [Parameter(Mandatory)][string]$DwE2eExe
)

. "$PSScriptRoot/common.ps1"

$d = Join-Path $env:RUNNER_TEMP 'dw-selfcheck'
New-Item -ItemType Directory -Path $d -Force | Out-Null
& $DwE2eExe 'seed' '--dir' $d
if ($LASTEXITCODE -ne 0) { throw "dw-e2e seed failed with exit code $LASTEXITCODE" }

$dev = '\\?\' + (Join-Path $d 'image.raw')
Write-Host "selfcheck: plan via the raw-device file path $dev"
& $DwE2eExe 'plan' '--device' $dev
if ($LASTEXITCODE -ne 0) {
  throw "dw-e2e plan via $dev failed with exit code $LASTEXITCODE — raw-device read path regression"
}

& $DwE2eExe 'scan' '--device' $dev '--out' (Join-Path $d 'scan.json')
if ($LASTEXITCODE -ne 0) { throw "dw-e2e scan via $dev failed with exit code $LASTEXITCODE" }
& $DwE2eExe 'recover' '--device' $dev '--manifest' (Join-Path $d 'manifest.json') '--out-dir' (Join-Path $d 'recovered') '--results' (Join-Path $d 'results.json')
if ($LASTEXITCODE -ne 0) { throw "dw-e2e recover via $dev failed with exit code $LASTEXITCODE" }

Write-Host 'selfcheck: PASS — Windows raw-device read path (seek before read) verified end to end'
