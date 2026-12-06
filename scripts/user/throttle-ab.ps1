<#
.SYNOPSIS
    A/B measurement script for M-03 (NetQoS outbound throttle impact on ping & jitter).
.DESCRIPTION
    Measures ICMP latency and P95 jitter across two 60-second phases:
      Phase A (Baseline): Guard OFF while a background uploader/updater runs.
      Phase B (Guard ON): Guard active with NetQoS ActiveStore throttle applied.
    Run from a non-admin session after `guard-cli` and `RadialGuard` service are installed.
#>
[CmdletBinding()]
param(
    [string]$TargetHost = '1.1.1.1',
    [int]$SamplesPerPhase = 30,
    [string]$CliPath = "$env:ProgramFiles\RadialGuard\guard-cli.exe"
)

$ErrorActionPreference = 'Stop'

function Measure-PingPhase([string]$Label) {
    $rtts = @()
    $lost = 0
    $ping = New-Object System.Net.NetworkInformation.Ping
    for ($i = 0; $i -lt $SamplesPerPhase; $i++) {
        $reply = $ping.Send($TargetHost, 1500)
        if ($reply.Status -eq 'Success') {
            $rtts += [double]$reply.RoundtripTime
        } else {
            $lost++
        }
        Start-Sleep -Seconds 1
    }
    $sorted = $rtts | Sort-Object
    $p95 = if ($sorted.Count -gt 0) { $sorted[[Math]::Floor(($sorted.Count - 1) * 0.95)] } else { -1 }
    $avg = if ($sorted.Count -gt 0) { ($sorted | Measure-Object -Average).Average } else { -1 }
    [PSCustomObject]@{
        Phase = $Label
        Sent = $SamplesPerPhase
        Lost = $lost
        AvgMs = [Math]::Round($avg, 2)
        P95Ms = [Math]::Round($p95, 2)
    }
}

& $CliPath off | Out-Null
$a = Measure-PingPhase 'A_Baseline_GuardOff'
Write-Output ($a | Format-Table -AutoSize | Out-String)
Write-Output 'Start a Guard session (e.g., guard-cli on <game.exe> balanced) and press Enter for Phase B...'
Read-Host | Out-Null
$b = Measure-PingPhase 'B_Throttled_GuardOn'
Write-Output ($b | Format-Table -AutoSize | Out-String)
