<#
.SYNOPSIS
  Measures A/B ICMP latency statistics (n, min, mean, median, P95, max, stdev, loss) without admin rights.
#>
param(
    [string]$Target = '1.1.1.1',
    [int]$Count = 30,
    [string]$Label = 'baseline'
)
$ErrorActionPreference = 'Stop'

$rtts = [System.Collections.Generic.List[double]]::new()
$lost = 0
$pinger = [System.Net.NetworkInformation.Ping]::new()
try {
    for ($i = 0; $i -lt $Count; $i++) {
        try {
            $reply = $pinger.Send($Target, 2000)
            if ($reply.Status -eq [System.Net.NetworkInformation.IPStatus]::Success) {
                $rtts.Add([double]$reply.RoundtripTime)
            } else {
                $lost++
            }
        } catch {
            $lost++
        }
        Start-Sleep -Milliseconds 150
    }
} finally {
    $pinger.Dispose()
}

$n = $Count
$lossPct = [math]::Round(($lost / [math]::Max(1, $n)) * 100.0, 2)
if ($rtts.Count -eq 0) {
    [PSCustomObject]@{ Label = $Label; Target = $Target; n = $n; min = $null; mean = $null; median = $null; P95 = $null; max = $null; stdev = $null; loss_pct = $lossPct }
    exit 0
}

$sorted = $rtts | Sort-Object
$min = [math]::Round($sorted[0], 2)
$max = [math]::Round($sorted[$sorted.Count - 1], 2)
$mean = [math]::Round(($sorted | Measure-Object -Average).Average, 2)
$mid = [int][math]::Floor($sorted.Count / 2)
$median = if ($sorted.Count % 2 -eq 0) { [math]::Round(($sorted[$mid - 1] + $sorted[$mid]) / 2.0, 2) } else { [math]::Round($sorted[$mid], 2) }
$p95Idx = [math]::Min($sorted.Count - 1, [int][math]::Ceiling($sorted.Count * 0.95) - 1)
$p95 = [math]::Round($sorted[$p95Idx], 2)
$variance = ($sorted | ForEach-Object { [math]::Pow($_ - $mean, 2) } | Measure-Object -Average).Average
$stdev = [math]::Round([math]::Sqrt($variance), 2)

[PSCustomObject]@{
    Label    = $Label
    Target   = $Target
    n        = $n
    min      = $min
    mean     = $mean
    median   = $median
    P95      = $p95
    max      = $max
    stdev    = $stdev
    loss_pct = $lossPct
}
