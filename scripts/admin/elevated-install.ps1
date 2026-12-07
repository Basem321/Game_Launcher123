#Requires -RunAsAdministrator
<#
.SYNOPSIS
  Elevates once to install the current release build of RadialGuard and record
  the installed binary identity for the live calibration report.

.DESCRIPTION
  Runs installer\install.ps1 from the repository, then writes:
  - docs\BUILD_REPORTS\live\install-<timestamp>.log (transcript)
  - docs\BUILD_REPORTS\live\install-state.json (service state + SHA256)
  No tuning gate is written and no game process is touched.
#>
param(
    [string]$RepoRoot = (Split-Path -Parent (Split-Path -Parent $PSScriptRoot))
)
$ErrorActionPreference = 'Stop'
$liveDir = Join-Path $RepoRoot 'docs\BUILD_REPORTS\live'
New-Item -ItemType Directory -Force -Path $liveDir | Out-Null
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$logPath = Join-Path $liveDir "install-$stamp.log"
Start-Transcript -Path $logPath -Force | Out-Null

try {
    $installer = Join-Path $RepoRoot 'installer\install.ps1'
    $sourceDir = Join-Path $RepoRoot 'target\release'
    if (-not (Test-Path -LiteralPath $installer)) { throw "Missing $installer" }
    if (-not (Test-Path -LiteralPath (Join-Path $sourceDir 'guard-service.exe'))) {
        throw "Missing release binary in $sourceDir (run cargo build --workspace --release)"
    }
    & $installer -SourceDir $sourceDir
    Start-Sleep -Seconds 3

    $svc = Get-CimInstance Win32_Service -Filter "Name='RadialGuard'"
    $exe = Join-Path $env:ProgramFiles 'RadialGuard\guard-service.exe'
    $cli = Join-Path $env:ProgramFiles 'RadialGuard\guard-cli.exe'
    $state = [PSCustomObject]@{
        installed_at = (Get-Date).ToString('o')
        service_state = $svc.State
        service_start_name = $svc.StartName
        service_exe = $exe
        service_sha256 = (Get-FileHash -LiteralPath $exe -Algorithm SHA256).Hash
        cli_sha256 = (Get-FileHash -LiteralPath $cli -Algorithm SHA256).Hash
        source_dir = $sourceDir
        log = $logPath
    }
    $stateFile = Join-Path $liveDir 'install-state.json'
    $state | ConvertTo-Json -Depth 4 | Set-Content -LiteralPath $stateFile -Encoding UTF8
    $state | Format-List | Out-Host
    Write-Host "Wrote $stateFile"
}
finally {
    Stop-Transcript | Out-Null
}
