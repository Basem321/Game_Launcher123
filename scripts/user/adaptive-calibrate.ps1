<#
.SYNOPSIS
  Orchestrates adaptive Guard calibration phases: idle, upload, download,
  both, with and without the Guard controller. Writes RTT JSON + a summary.

.DESCRIPTION
  This script only measures. It never writes `tuning_gate.json` and never
  changes registry, DSCP, power, or process settings itself. Guard phases call
  the exact commands the owner passes in `-GuardOnCommand` / `-GuardOffCommand`
  (for example a `guard-cli` game-start/off pair).

.EXAMPLE
  powershell -ExecutionPolicy Bypass -File .\scripts\user\adaptive-calibrate.ps1 `
    -GameHost 203.0.113.10 -DurationSeconds 60
#>
param(
    [string[]]$Targets = @('1.1.1.1'),
    [string]$GameHost = '',
    [int]$DurationSeconds = 60,
    [int]$WarmupSeconds = 8,
    [ValidateSet('none', 'upload', 'download', 'both')]
    [string[]]$Loads = @('none', 'upload', 'download', 'both'),
    [string]$UrlBase = 'https://speed.cloudflare.com',
    [string]$GuardOnCommand = '',
    [string]$GuardOffCommand = '',
    [string]$OutputDir = ''
)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
if (-not $OutputDir) {
    $OutputDir = Join-Path $root 'docs/BUILD_REPORTS/adaptive'
}
New-Item -ItemType Directory -Force -Path $OutputDir | Out-Null

$states = @([PSCustomObject]@{ Name = 'guard-off'; On = $false })
if ($GuardOnCommand) {
    $states += [PSCustomObject]@{ Name = 'guard-on'; On = $true }
}

$rttScript = Join-Path $PSScriptRoot 'adaptive-rtt.ps1'
$loadScript = Join-Path $PSScriptRoot 'adaptive-load.ps1'
$runs = [System.Collections.Generic.List[object]]::new()

foreach ($state in $states) {
    if ($state.On) {
        Write-Host "Starting Guard phase: $GuardOnCommand"
        Invoke-Expression $GuardOnCommand
        Start-Sleep -Seconds 2
    }
    foreach ($load in $Loads) {
        $label = "$($state.Name)-$load"
        $loadJob = $null
        if ($load -ne 'none') {
            $loadJob = Start-Job -FilePath $loadScript -ArgumentList @(
                '-Direction', $load, '-DurationSeconds', ($DurationSeconds + $WarmupSeconds), '-UrlBase', $UrlBase
            )
            Start-Sleep -Seconds $WarmupSeconds
        }
        $rttFile = Join-Path $OutputDir "rtt-$label.json"
        $rttArgs = @('-Targets') + $Targets + @(
            '-Label', $label, '-DurationSeconds', $DurationSeconds, '-OutputFile', $rttFile
        )
        if ($GameHost) { $rttArgs += @('-GameHost', $GameHost) }
        & powershell -ExecutionPolicy Bypass -File $rttScript @rttArgs | Out-Null

        $loadResult = $null
        if ($loadJob) {
            $loadResult = Receive-Job -Job $loadJob -Wait -AutoRemoveJob
            Remove-Job -Job $loadJob -Force -ErrorAction SilentlyContinue
        }
        $rtt = if (Test-Path -LiteralPath $rttFile) {
            Get-Content -LiteralPath $rttFile -Raw | ConvertFrom-Json
        } else { $null }
        $runs.Add([PSCustomObject]@{
            label = $label
            guard = $state.Name
            load = $load
            load_result = $loadResult
            targets = $rtt.targets
        })
        Write-Host "Completed $label"
    }
    if ($state.On -and $GuardOffCommand) {
        Write-Host "Stopping Guard phase: $GuardOffCommand"
        Invoke-Expression $GuardOffCommand
        Start-Sleep -Seconds 2
    }
}

$report = [PSCustomObject]@{
    generated_at = (Get-Date).ToString('o')
    duration_seconds = $DurationSeconds
    warmup_seconds = $WarmupSeconds
    url_base = $UrlBase
    game_host = $GameHost
    guard_on_command = $GuardOnCommand
    guard_off_command = $GuardOffCommand
    runs = $runs
}
$reportFile = Join-Path $OutputDir ("calibration-" + (Get-Date -Format 'yyyyMMdd-HHmmss') + '.json')
$report | ConvertTo-Json -Depth 10 | Set-Content -LiteralPath $reportFile -Encoding UTF8
Write-Host "Wrote $reportFile"
Write-Host 'Tuning remains disabled; only scripts/admin/calibrate-tuning.ps1 may write tuning_gate.json.'
