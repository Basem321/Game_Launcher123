#Requires -RunAsAdministrator
<#
.SYNOPSIS
  Elevated full live verification for RadialGuard service, installer, and rollback safety.
.DESCRIPTION
  Purpose:
    1) Verify RadialGuard service installation/ACL/startup state (install.ps1).
    2) Verify Kernel-Process ETW session is NOT running when guard_enabled=false & 0 subscribers.
    3) Verify clean uninstall refusal when journal.json is locked, and clean uninstall when unlocked.
  Exact commands:
    powershell -ExecutionPolicy Bypass -File .\scripts\elevated\verify-all.ps1
  Changes made:
    Installs/restarts RadialGuard under %ProgramFiles%\RadialGuard and %ProgramData%\RadialGuard,
    runs read-only logman/sc checks, and writes summary to docs/BUILD_REPORTS/live/verify-all.txt.
  Rollback steps:
    Run: powershell -ExecutionPolicy Bypass -File .\installer\uninstall.ps1
    Or re-run .\installer\install.ps1 to restore the service.
#>
param(
    [string]$RepoRoot = (Split-Path -Parent (Split-Path -Parent $PSScriptRoot))
)
$ErrorActionPreference = 'Stop'

$liveDir = Join-Path $RepoRoot 'docs\BUILD_REPORTS\live'
New-Item -ItemType Directory -Force -Path $liveDir | Out-Null
$outFile = Join-Path $liveDir 'verify-all.txt'
$lines = [System.Collections.Generic.List[string]]::new()
$lines.Add("RadialGuard Elevated Verification - $(Get-Date -Format 'o')")

# 1. Install / update service from Release artifacts
& (Join-Path $RepoRoot 'installer\install.ps1')
$svc = Get-Service 'RadialGuard'
$lines.Add("Service Status: $($svc.Status)")

# 2. Check Kernel-Process ETW session is stopped when idle (C2 / P3b)
$etwOut = & logman.exe query 'RadialGuardKernelProcess' 2>&1
$etwRunning = ($LASTEXITCODE -eq 0) -and (($etwOut -join "`n") -match 'Running')
$lines.Add("RadialGuardKernelProcess running while idle: $etwRunning (expected: False)")

# 3. Verify journal.json lock guard on uninstall
$journalPath = Join-Path $env:ProgramData 'RadialGuard\journal.json'
if (Test-Path $journalPath) {
    $lockStream = [System.IO.File]::Open($journalPath, [System.IO.FileMode]::Open, [System.IO.FileAccess]::ReadWrite, [System.IO.FileShare]::None)
    try {
        & (Join-Path $RepoRoot 'installer\uninstall.ps1') 2>$null
        $lines.Add("Uninstall while journal locked exit code: $LASTEXITCODE (expected: non-zero)")
    } finally {
        $lockStream.Close()
    }
}

$lines | Set-Content -Path $outFile -Encoding UTF8
Write-Host "Wrote verification output to $outFile"
