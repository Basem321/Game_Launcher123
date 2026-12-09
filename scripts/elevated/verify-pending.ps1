#Requires -RunAsAdministrator
<#
.SYNOPSIS
  Runs the pending elevated live checks for P9-LIVE-01, P2-LIVE-01, and N-01 in
  one administrator session and writes a combined summary.
.DESCRIPTION
  Requires Release binaries under target\release. The script only orchestrates the
  existing checks; each check writes its own evidence under docs/BUILD_REPORTS/live/.
  Pass/fail is decided from each check's evidence file, not from $LASTEXITCODE,
  because the child scripts do not all set an explicit exit code.
  The uninstall-lock branch in verify-all.ps1 runs only when
  %ProgramData%\RadialGuard\journal.json exists, so the summary records whether it
  was present before the run.
.EXAMPLE
  cargo build --workspace --release
  powershell -ExecutionPolicy Bypass -File .\scripts\elevated\verify-pending.ps1
#>
[CmdletBinding()]
param(
    [string]$RepoRoot
)
$ErrorActionPreference = 'Stop'
if (-not $RepoRoot) {
    $RepoRoot = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
}

$target = Join-Path $RepoRoot 'target\release'
foreach ($exe in @('guard-service.exe', 'guard-cli.exe', 'guard-agent.exe')) {
    $path = Join-Path $target $exe
    if (-not (Test-Path -LiteralPath $path)) {
        throw "Missing $path. Build first: cargo build --workspace --release"
    }
}

$liveDir = Join-Path $RepoRoot 'docs\BUILD_REPORTS\live'
New-Item -ItemType Directory -Force -Path $liveDir | Out-Null
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$outFile = Join-Path $liveDir "verify-pending-$stamp.txt"
$journal = Join-Path $env:ProgramData 'RadialGuard\journal.json'
$journalPresent = Test-Path -LiteralPath $journal

$lines = [System.Collections.Generic.List[string]]::new()
$lines.Add("RadialGuard pending elevated verification - $(Get-Date -Format 'o')")
$lines.Add("journal.json present before run: $journalPresent")
if (-not $journalPresent) {
    $lines.Add('NOTE: verify-all.ps1 will skip the uninstall-lock branch because journal.json is absent.')
}
$failures = 0

function Read-Evidence([string]$Path) {
    if (Test-Path -LiteralPath $Path) {
        return (Get-Content -LiteralPath $Path -Raw)
    }
    return $null
}

# 1. P9-LIVE-01: install / ETW idle / uninstall lock
$lines.Add('=== P9-LIVE-01 (verify-all) ===')
try {
    & (Join-Path $RepoRoot 'scripts\elevated\verify-all.ps1')
    $lines.Add("script_exit_code: $LASTEXITCODE")
    $text = Read-Evidence (Join-Path $liveDir 'verify-all.txt')
    if (-not $text) {
        $failures++
        $lines.Add('FAIL: verify-all.txt is missing')
    } else {
        foreach ($needle in @('Service Status: Running', 'RadialGuardKernelProcess running while idle: False')) {
            if ($text -match [regex]::Escape($needle)) {
                $lines.Add("PASS: $needle")
            } else {
                $failures++
                $lines.Add("FAIL: missing '$needle'")
            }
        }
        if ($journalPresent) {
            $match = [regex]::Match($text, 'Uninstall while journal locked exit code:\s*(\d+)')
            if (-not $match.Success) {
                $failures++
                $lines.Add('FAIL: uninstall-lock evidence line is missing')
            } elseif ([int]$match.Groups[1].Value -eq 0) {
                $failures++
                $lines.Add('FAIL: uninstall did not refuse a locked journal')
            } else {
                $lines.Add("PASS: uninstall refused a locked journal (exit $($match.Groups[1].Value))")
            }
        } else {
            $lines.Add('SKIP: uninstall-lock branch (journal.json absent)')
        }
    }
} catch {
    $failures++
    $lines.Add("ERROR: $($_.Exception.Message)")
}

# 2. P2-LIVE-01: 120 s idle telemetry
$lines.Add('=== P2-LIVE-01 (idle telemetry) ===')
try {
    $p2Output = & (Join-Path $RepoRoot 'scripts\elevated\p2-verify-idle-telemetry.ps1') 2>&1
    $p2Output | ForEach-Object { $lines.Add("  $_") }
    $evidenceLine = @($p2Output | Where-Object { $_ -match '^Evidence:\s*(.+)$' } | Select-Object -Last 1)
    if ($evidenceLine.Count -eq 0) {
        $failures++
        $lines.Add('FAIL: the evidence path was not reported')
    } else {
        $evidencePath = ($evidenceLine[0] -replace '^Evidence:\s*', '').Trim()
        $text = Read-Evidence $evidencePath
        if ($text -match 'Result: PASS') {
            $lines.Add('PASS: Result: PASS')
        } else {
            $failures++
            $lines.Add('FAIL: evidence is missing or not PASS')
        }
    }
} catch {
    $failures++
    $lines.Add("ERROR: $($_.Exception.Message)")
}

# 3. N-01: HKLM key create / restore / delete-if-empty
$lines.Add('=== N-01 (registry key create/rollback) ===')
try {
    $n1Output = & (Join-Path $RepoRoot 'scripts\elevated\verify-registry-key-create.ps1') 2>&1
    $n1Output | ForEach-Object { $lines.Add("  $_") }
    $text = Read-Evidence (Join-Path $liveDir 'verify-registry-key-create.txt')
    if ($text -match '^PASS:') {
        $lines.Add('PASS: registry key create/rollback')
    } else {
        $failures++
        $lines.Add('FAIL: evidence is missing or not PASS')
    }
} catch {
    $failures++
    $lines.Add("ERROR: $($_.Exception.Message)")
}

$lines.Add("failures: $failures")
$lines | Set-Content -LiteralPath $outFile -Encoding UTF8
Write-Host "Summary: $outFile"
if ($failures -ne 0) { exit 1 }
