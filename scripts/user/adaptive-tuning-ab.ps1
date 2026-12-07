<#
.SYNOPSIS
  Randomized A/B measurement for one tuning candidate. Writes a measurement
  report only; it never writes tuning_gate.json or changes system settings
  itself. The owner supplies the exact enable/disable commands.

.EXAMPLE
  powershell -ExecutionPolicy Bypass -File .\scripts\user\adaptive-tuning-ab.ps1 `
    -Candidate tcp_ack -Rounds 3 `
    -EnableCommand 'powershell -ExecutionPolicy Bypass -File .\scripts\admin\set-candidate.ps1 -Candidate tcp_ack -Enable' `
    -DisableCommand 'powershell -ExecutionPolicy Bypass -File .\scripts\admin\set-candidate.ps1 -Candidate tcp_ack -Disable'
#>
param(
    [ValidateSet('dscp_game', 'dscp_offender', 'tcp_ack', 'core_parking')]
    [string]$Candidate = 'tcp_ack',
    [int]$Rounds = 3,
    [int]$DurationSeconds = 30,
    [int]$WarmupSeconds = 8,
    [string[]]$Targets = @('1.1.1.1'),
    [string]$GameHost = '',
    [ValidateSet('none', 'upload', 'download', 'both')]
    [string]$Load = 'none',
    [string]$UrlBase = 'https://speed.cloudflare.com',
    [string]$EnableCommand = '',
    [string]$DisableCommand = '',
    [string]$OutputDir = ''
)
$ErrorActionPreference = 'Stop'
if (-not $EnableCommand -or -not $DisableCommand) {
    throw 'EnableCommand and DisableCommand are required; this script never changes settings itself.'
}
$root = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
if (-not $OutputDir) { $OutputDir = Join-Path $root 'docs/BUILD_REPORTS/adaptive' }
New-Item -ItemType Directory -Force -Path $OutputDir | Out-Null
$rttScript = Join-Path $PSScriptRoot 'adaptive-rtt.ps1'
$loadScript = Join-Path $PSScriptRoot 'adaptive-load.ps1'

function Measure-Arm {
    param([string]$Arm, [int]$Round)
    $label = "$Candidate-$Arm-r$Round"
    $loadJob = $null
    if ($Load -ne 'none') {
        $loadJob = Start-Job -FilePath $loadScript -ArgumentList @(
            '-Direction', $Load, '-DurationSeconds', ($DurationSeconds + $WarmupSeconds), '-UrlBase', $UrlBase
        )
        Start-Sleep -Seconds $WarmupSeconds
    }
    $rttFile = Join-Path $OutputDir "tuning-$label.json"
    $rttArgs = @('-Targets') + $Targets + @(
        '-Label', $label, '-DurationSeconds', $DurationSeconds, '-OutputFile', $rttFile
    )
    if ($GameHost) { $rttArgs += @('-GameHost', $GameHost) }
    & powershell -ExecutionPolicy Bypass -File $rttScript @rttArgs | Out-Null
    if ($loadJob) { Receive-Job -Job $loadJob -Wait -AutoRemoveJob | Out-Null }
    $rtt = Get-Content -LiteralPath $rttFile -Raw | ConvertFrom-Json
    [PSCustomObject]@{ arm = $Arm; round = $Round; targets = $rtt.targets }
}

$measurements = [System.Collections.Generic.List[object]]::new()
for ($round = 1; $round -le $Rounds; $round++) {
    $order = if ((Get-Random -Minimum 0 -Maximum 2) -eq 0) { @('off', 'on') } else { @('on', 'off') }
    foreach ($arm in $order) {
        if ($arm -eq 'on') { Invoke-Expression $EnableCommand } else { Invoke-Expression $DisableCommand }
        Start-Sleep -Seconds 2
        $measurements.Add((Measure-Arm -Arm $arm -Round $round))
        Write-Host "Measured $Candidate $arm round $round"
    }
}
Invoke-Expression $DisableCommand

$targetNames = $measurements | ForEach-Object { $_.targets.target } | Select-Object -Unique
$summary = foreach ($target in $targetNames) {
    $off = @($measurements | Where-Object { $_.arm -eq 'off' } | ForEach-Object {
        ($_.targets | Where-Object target -eq $target).p95_ms
    } | Where-Object { $null -ne $_ })
    $on = @($measurements | Where-Object { $_.arm -eq 'on' } | ForEach-Object {
        ($_.targets | Where-Object target -eq $target).p95_ms
    } | Where-Object { $null -ne $_ })
    if ($off.Count -eq 0 -or $on.Count -eq 0) { continue }
    $offP95 = ($off | Measure-Object -Average).Average
    $onP95 = ($on | Measure-Object -Average).Average
    [PSCustomObject]@{
        target = $target
        off_p95_ms = [math]::Round($offP95, 2)
        on_p95_ms = [math]::Round($onP95, 2)
        improvement_pct = if ($offP95 -gt 0) {
            [math]::Round((($offP95 - $onP95) / $offP95) * 100.0, 2)
        } else { 0.0 }
    }
}

$report = [PSCustomObject]@{
    generated_at = (Get-Date).ToString('o')
    candidate = $Candidate
    rounds = $Rounds
    duration_seconds = $DurationSeconds
    load = $Load
    url_base = $UrlBase
    enable_command = $EnableCommand
    disable_command = $DisableCommand
    summary = @($summary)
    measurements = @($measurements)
}
$reportFile = Join-Path $OutputDir ("tuning-$Candidate-" + (Get-Date -Format 'yyyyMMdd-HHmmss') + '.json')
$report | ConvertTo-Json -Depth 10 | Set-Content -LiteralPath $reportFile -Encoding UTF8
$report.summary | Format-Table -AutoSize | Out-Host
Write-Host "Wrote $reportFile"
Write-Host "To gate $Candidate only after reviewing the numbers, run (admin):"
Write-Host "  powershell -ExecutionPolicy Bypass -File .\scripts\admin\calibrate-tuning.ps1 -ReportPath '$reportFile' -Apply"
