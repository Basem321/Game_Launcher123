#Requires -RunAsAdministrator
<#
.SYNOPSIS
  Runs the approved adaptive tuning A/B matrix and gates only candidates whose
  measured p95 improvement clears the 10% threshold.

.DESCRIPTION
  For each candidate (tcp_ack, dscp_offender, dscp_game, core_parking):
  - Runs scripts\user\adaptive-tuning-ab.ps1 with randomized on/off rounds.
  - Enables/disables the candidate through scripts\admin\set-candidate.ps1.
  - Calls scripts\admin\calibrate-tuning.ps1 -Apply only when the report has
    at least 3 rounds and every measured target improves by >= 10%.
  Every candidate is disabled again in the final cleanup.
  No game or anti-cheat process is started or touched.
#>
param(
    [string]$RepoRoot = (Split-Path -Parent (Split-Path -Parent $PSScriptRoot)),
    [int]$Rounds = 3,
    [int]$DurationSeconds = 30,
    [string[]]$Targets = @('192.168.1.1', '1.1.1.1'),
    [string]$Candidates = 'tcp_ack,dscp_offender,dscp_game,core_parking',
    # Archives and removes an existing gate before the run so a candidate that
    # no longer passes cannot stay enabled through gate merging.
    [switch]$ResetGate
)
$ErrorActionPreference = 'Stop'
$liveDir = Join-Path $RepoRoot 'docs\BUILD_REPORTS\live'
$abDir = Join-Path $RepoRoot 'docs\BUILD_REPORTS\adaptive'
New-Item -ItemType Directory -Force -Path $liveDir, $abDir | Out-Null
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$logPath = Join-Path $liveDir "ab-$stamp.log"
Start-Transcript -Path $logPath -Force | Out-Null

if ($ResetGate) {
    $gatePath = Join-Path $env:ProgramData 'RadialGuard\tuning_gate.json'
    if (Test-Path -LiteralPath $gatePath) {
        $archive = Join-Path $liveDir "gate-before-$stamp.json"
        Copy-Item -LiteralPath $gatePath -Destination $archive -Force
        Remove-Item -LiteralPath $gatePath -Force
        Write-Host "ResetGate: archived $gatePath to $archive and removed it"
    } else {
        Write-Host 'ResetGate: no existing tuning_gate.json'
    }
}

$cli = Join-Path $env:ProgramFiles 'RadialGuard\guard-cli.exe'
$abScript = Join-Path $RepoRoot 'scripts\user\adaptive-tuning-ab.ps1'
$setCandidate = Join-Path $RepoRoot 'scripts\admin\set-candidate.ps1'
$gateScript = Join-Path $RepoRoot 'scripts\admin\calibrate-tuning.ps1'
foreach ($path in @($cli, $abScript, $setCandidate, $gateScript)) {
    if (-not (Test-Path -LiteralPath $path)) { throw "Missing $path" }
}

$loads = @{
    tcp_ack = 'upload'
    dscp_offender = 'upload'
    dscp_game = 'none'
    core_parking = 'none'
}
$results = [System.Collections.Generic.List[object]]::new()

function Disable-Candidate([string]$Name) {
    try {
        & $setCandidate -Candidate $Name -Action Disable | Out-Null
    } catch {
        Write-Warning "cleanup disable $Name failed: $($_.Exception.Message)"
    }
}

try {
    & $cli off 2>&1 | Out-Host
    foreach ($name in ($Candidates -split ',')) {
        $name = $name.Trim()
        if (-not $loads.ContainsKey($name)) { throw "Unknown candidate '$name'" }
        $started = Get-Date
        # BUG-138: escape single quotes in the repo path for the
        # single-quoted command strings built below.
        $setCandidateSq = $setCandidate -replace "'", "''"
        $enable = "& '$setCandidateSq' -Candidate $name -Action Enable"
        $disable = "& '$setCandidateSq' -Candidate $name -Action Disable"
        $outcome = [PSCustomObject]@{
            candidate = $name
            load = $loads[$name]
            rounds = $Rounds
            report = $null
            worst_improvement_pct = $null
            gated = $false
            error = $null
        }
        try {
            Write-Host "=== A/B $name (load=$($loads[$name]), rounds=$Rounds) ==="
            & $abScript -Candidate $name -Rounds $Rounds -DurationSeconds $DurationSeconds `
                -WarmupSeconds 5 -Targets $Targets -Load $loads[$name] `
                -EnableCommand $enable -DisableCommand $disable -OutputDir $abDir
            $report = Get-ChildItem -LiteralPath $abDir -Filter "tuning-$name-*.json" |
                Where-Object { $_.LastWriteTime -ge $started } |
                Sort-Object LastWriteTime | Select-Object -Last 1
            if (-not $report) { throw "No A/B report was produced for $name" }
            $outcome.report = $report.FullName
            $parsed = Get-Content -LiteralPath $report.FullName -Raw | ConvertFrom-Json
            $summary = @($parsed.summary)
            $worst = ($summary | Measure-Object -Property improvement_pct -Minimum).Minimum
            $outcome.worst_improvement_pct = $worst
            if ([int]$parsed.rounds -ge 3 -and $null -ne $worst -and [double]$worst -ge 10.0) {
                & $gateScript -ReportPath $report.FullName -Apply
                $outcome.gated = $true
                Write-Host "GATED $name (worst target improvement $worst%)"
            } else {
                Write-Host "NOT GATED $name (worst target improvement $worst%)"
            }
        } catch {
            $outcome.error = $_.Exception.Message
            Write-Warning "A/B $name failed: $($outcome.error)"
        } finally {
            Disable-Candidate $name
            $results.Add($outcome)
        }
    }
} finally {
    foreach ($name in ($Candidates -split ',')) { Disable-Candidate $name.Trim() }
    $summaryFile = Join-Path $liveDir "ab-summary-$stamp.json"
    [PSCustomObject]@{
        generated_at = (Get-Date).ToString('o')
        targets = $Targets
        rounds = $Rounds
        duration_seconds = $DurationSeconds
        log = $logPath
        results = @($results)
    } | ConvertTo-Json -Depth 8 | Set-Content -LiteralPath $summaryFile -Encoding UTF8
    $results | Format-Table -AutoSize | Out-Host
    Write-Host "Wrote $summaryFile"
    Stop-Transcript | Out-Null
}
