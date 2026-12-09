#Requires -RunAsAdministrator
<#
.SYNOPSIS
  Elevated full live verification for RadialGuard service, installer, and rollback safety.
.DESCRIPTION
  Purpose:
    1) Verify RadialGuard service installation/ACL/startup state (install.ps1).
    2) Verify Kernel-Process ETW session is NOT running when guard_enabled=false & 0 subscribers.
    3) Verify clean uninstall refusal while journal.json exists and is locked.
  When no journal.json exists, the script creates a synthetic valid empty journal for
  the duration of the lock test and removes it afterwards. This exercises the
  uninstall-lock branch on a clean install without activating Guard. If a real
  journal exists it is left untouched. The installed guard-agent is restarted if
  the refused uninstall attempt stopped it.
  Exact commands:
    powershell -ExecutionPolicy Bypass -File .\scripts\elevated\verify-all.ps1
  Changes made:
    Installs/restarts RadialGuard under %ProgramFiles%\RadialGuard and %ProgramData%\RadialGuard,
    runs read-only logman/sc checks, briefly creates and removes a synthetic journal.json,
    and writes summary to docs/BUILD_REPORTS/live/verify-all.txt.
  Rollback steps:
    Run: powershell -ExecutionPolicy Bypass -File .\installer\uninstall.ps1
    Or re-run .\installer\install.ps1 to restore the service.
#>
param(
    [string]$RepoRoot
)
$ErrorActionPreference = 'Stop'
if (-not $RepoRoot) {
    $RepoRoot = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
}
$RepoRoot = (Resolve-Path -LiteralPath $RepoRoot).Path

$liveDir = Join-Path $RepoRoot 'docs\BUILD_REPORTS\live'
New-Item -ItemType Directory -Force -Path $liveDir | Out-Null
$outFile = Join-Path $liveDir 'verify-all.txt'
$lines = [System.Collections.Generic.List[string]]::new()
$lines.Add("RadialGuard Elevated Verification - $(Get-Date -Format 'o')")
$failed = $false

# 1. Install / update service from Release artifacts
& (Join-Path $RepoRoot 'installer\install.ps1') -SourceDir (Join-Path $RepoRoot 'target\release')
$svc = Get-Service 'RadialGuard'
$lines.Add("Service Status: $($svc.Status)")
if ($svc.Status -ne 'Running') { $failed = $true }

# 2. Check Kernel-Process ETW session is stopped when idle (C2 / P3b)
$etwOut = & logman.exe query 'RadialGuardKernelProcess' 2>&1
$etwRunning = ($LASTEXITCODE -eq 0) -and (($etwOut -join "`n") -match 'Running')
$lines.Add("RadialGuardKernelProcess running while idle: $etwRunning (expected: False)")
if ($etwRunning) { $failed = $true }

# 3. Verify journal.json lock guard on uninstall
$journalPath = Join-Path $env:ProgramData 'RadialGuard\journal.json'
$agentExe = Join-Path $env:ProgramFiles 'RadialGuard\guard-agent.exe'

function Test-InstalledAgent {
    $expected = [System.IO.Path]::GetFullPath($agentExe)
    $found = @(Get-CimInstance Win32_Process -Filter "Name = 'guard-agent.exe'" -ErrorAction Stop |
        Where-Object { $_.ExecutablePath -and ([System.IO.Path]::GetFullPath($_.ExecutablePath) -ieq $expected) })
    return ($found.Count -gt 0)
}

$agentWasRunning = Test-InstalledAgent
$journalExisted = Test-Path -LiteralPath $journalPath
$lockStream = $null
try {
    if (-not $journalExisted) {
        $probe = [ordered]@{
            schema      = 1
            session_id  = 'uninstall-lock-probe'
            started_utc = (Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ssZ')
            profile     = 'probe'
            game        = [ordered]@{ pid = $null; exe = 'probe.exe' }
            state       = 'open'
            changes     = @()
        } | ConvertTo-Json -Depth 5
        [System.IO.File]::WriteAllText($journalPath, $probe, [System.Text.UTF8Encoding]::new($false))
        $lines.Add('Journal before uninstall-lock check: absent -> synthetic journal created')
    } else {
        $lines.Add('Journal before uninstall-lock check: present (left untouched)')
    }

    $lockStream = [System.IO.File]::Open(
        $journalPath,
        [System.IO.FileMode]::Open,
        [System.IO.FileAccess]::ReadWrite,
        [System.IO.FileShare]::None)

    try {
        $uninstallOutput = & (Join-Path $RepoRoot 'installer\uninstall.ps1') 2>&1 | Out-String
        $lines.Add('Uninstall while journal locked: UNEXPECTED SUCCESS')
        $lines.Add("  output: $($uninstallOutput.Trim())")
        $failed = $true
    } catch {
        $reason = $_.Exception.Message
        if ($reason -match 'rollback journal remains') {
            $lines.Add("Uninstall while journal locked: refused ($reason)")
        } else {
            $lines.Add("Uninstall while journal locked: refused for an unexpected reason: $reason")
            $failed = $true
        }
    }
} finally {
    if ($lockStream) {
        $lockStream.Close()
        $lockStream.Dispose()
    }
    if (-not $journalExisted -and (Test-Path -LiteralPath $journalPath)) {
        Remove-Item -LiteralPath $journalPath -Force
        $lines.Add('Synthetic journal removed: True')
    }
    if ($agentWasRunning) {
        Start-Sleep -Seconds 1
        if (-not (Test-InstalledAgent) -and (Test-Path -LiteralPath $agentExe)) {
            Start-Process -FilePath $agentExe -WorkingDirectory (Split-Path -Parent $agentExe) -WindowStyle Hidden
            Start-Sleep -Seconds 2
        }
        $lines.Add("guard-agent running after check: $(Test-InstalledAgent)")
        if (-not (Test-InstalledAgent)) { $failed = $true }
    }
}

$lines.Add("Result: $(if ($failed) { 'FAIL' } else { 'PASS' })")
$lines | Set-Content -Path $outFile -Encoding UTF8
Write-Host "Wrote verification output to $outFile"
if ($failed) { exit 1 }
