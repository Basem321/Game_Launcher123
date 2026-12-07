<#
.SYNOPSIS
  Samples ICMP RTT for gateways, the internet target, and the game host and
  reports median / P95 / P99 / jitter / spikes. No administrator rights needed.

.EXAMPLE
  powershell -ExecutionPolicy Bypass -File .\scripts\user\adaptive-rtt.ps1 `
    -Targets 1.1.1.1 -GameHost 203.0.113.10 -Label idle -DurationSeconds 60
#>
param(
    [string[]]$Targets = @('1.1.1.1'),
    [string]$GameHost = '',
    [string]$Label = 'idle',
    [int]$DurationSeconds = 60,
    [int]$IntervalMs = 1000,
    [double]$SpikeMs = 50.0,
    [int]$TimeoutMs = 1000,
    [string]$OutputFile = ''
)
$ErrorActionPreference = 'Stop'

$allTargets = [System.Collections.Generic.List[string]]::new()
foreach ($target in $Targets) {
    if ($target -and -not $allTargets.Contains($target)) { $allTargets.Add($target) }
}
if ($GameHost -and -not $allTargets.Contains($GameHost)) { $allTargets.Add($GameHost) }

function Get-Stats {
    param([string]$Target, [double[]]$Samples, [int]$Attempts, [double]$SpikeMs)
    if ($Samples.Count -eq 0) {
        return [PSCustomObject]@{
            label = $Label; target = $Target; attempts = $Attempts; samples = 0
            loss_pct = 100.0; median_ms = $null; mean_ms = $null; p95_ms = $null
            p99_ms = $null; max_ms = $null; stdev_ms = $null; jitter_ms = $null
            spikes = 0; samples_ms = @()
        }
    }
    $sorted = @($Samples | Sort-Object)
    $count = $sorted.Count
    $median = if ($count % 2 -eq 0) {
        ($sorted[[int]($count / 2) - 1] + $sorted[[int]($count / 2)]) / 2.0
    } else { $sorted[[int][math]::Floor($count / 2)] }
    $mean = ($sorted | Measure-Object -Average).Average
    $p95 = $sorted[[math]::Min($count - 1, [int][math]::Ceiling($count * 0.95) - 1)]
    $p99 = $sorted[[math]::Min($count - 1, [int][math]::Ceiling($count * 0.99) - 1)]
    $variance = ($sorted | ForEach-Object { [math]::Pow($_ - $mean, 2) } | Measure-Object -Average).Average
    $jitter = 0.0
    for ($i = 1; $i -lt $Samples.Count; $i++) {
        $jitter += [math]::Abs($Samples[$i] - $Samples[$i - 1])
    }
    if ($Samples.Count -gt 1) { $jitter = $jitter / ($Samples.Count - 1) }
    [PSCustomObject]@{
        label = $Label; target = $Target; attempts = $Attempts; samples = $count
        loss_pct = [math]::Round((($Attempts - $count) / [math]::Max(1, $Attempts)) * 100.0, 2)
        median_ms = [math]::Round($median, 2)
        mean_ms = [math]::Round($mean, 2)
        p95_ms = [math]::Round($p95, 2)
        p99_ms = [math]::Round($p99, 2)
        max_ms = [math]::Round($sorted[$count - 1], 2)
        stdev_ms = [math]::Round([math]::Sqrt($variance), 2)
        jitter_ms = [math]::Round($jitter, 2)
        spikes = @($sorted | Where-Object { $_ -gt ($median + $SpikeMs) }).Count
        samples_ms = @($Samples)
    }
}

$results = [System.Collections.Generic.List[object]]::new()
foreach ($target in $allTargets) {
    $samples = [System.Collections.Generic.List[double]]::new()
    $attempts = 0
    $pinger = [System.Net.NetworkInformation.Ping]::new()
    $deadline = [DateTime]::UtcNow.AddSeconds($DurationSeconds)
    try {
        while ([DateTime]::UtcNow -lt $deadline) {
            $attempts++
            try {
                $reply = $pinger.Send($target, $TimeoutMs)
                if ($reply.Status -eq [System.Net.NetworkInformation.IPStatus]::Success) {
                    $samples.Add([double]$reply.RoundtripTime)
                }
            } catch { }
            Start-Sleep -Milliseconds $IntervalMs
        }
    } finally { $pinger.Dispose() }
    $results.Add((Get-Stats -Target $target -Samples $samples.ToArray() -Attempts $attempts -SpikeMs $SpikeMs))
}

$report = [PSCustomObject]@{
    generated_at = (Get-Date).ToString('o')
    label = $Label
    duration_seconds = $DurationSeconds
    interval_ms = $IntervalMs
    targets = $results
}
if ($OutputFile) {
    $parent = Split-Path -Parent $OutputFile
    if ($parent) { New-Item -ItemType Directory -Force -Path $parent | Out-Null }
    $report | ConvertTo-Json -Depth 6 | Set-Content -LiteralPath $OutputFile -Encoding UTF8
}
$results | Format-Table -AutoSize | Out-Host
$results
