#Requires -RunAsAdministrator
<#
.SYNOPSIS  Spike 04 Part B — Test New-NetQosPolicy (ActiveStore) vs raw registry on Win11 Home.
.DESCRIPTION
  Raw registry QoS + gpupdate was already measured and showed no throttling (ratio 1.23 DL, 1.05 UL).
  This tests whether NetQos ActiveStore throttles powershell.exe (200 Kbps) immediately without gpupdate,
  both inbound (1MB download) and outbound (512KB upload), then removes the temporary policy.
#>
$ErrorActionPreference = 'Continue'
$root = Split-Path -Parent $PSScriptRoot
$out  = Join-Path $root 'results'
New-Item -ItemType Directory -Force -Path $out | Out-Null
$log  = Join-Path $out 'spike04-netqos.txt'
Remove-Item $log -ErrorAction SilentlyContinue

function Log($msg) {
    $ts = Get-Date -Format 'HH:mm:ss'
    $line = "$ts  $msg"
    Write-Host $line
    Add-Content -Path $log -Value $line
}

$dlUrl   = 'https://speed.cloudflare.com/__down?bytes=1048576'
$ulUrl   = 'https://speed.cloudflare.com/__up'
$tmpFile = Join-Path $env:TEMP 'rg_qos_test2.bin'
$polName = 'RadialGuardSpikeActiveTest'

function MeasureXfer([string]$Label) {
    $dlKbps = -1
    $ulKbps = -1
    try {
        $sw = [System.Diagnostics.Stopwatch]::StartNew()
        Invoke-WebRequest -Uri $dlUrl -OutFile $tmpFile -UseBasicParsing -TimeoutSec 90
        $sw.Stop()
        $bytes  = (Get-Item $tmpFile).Length
        $dlKbps = [math]::Round(($bytes * 8.0) / ($sw.Elapsed.TotalSeconds * 1000.0), 1)
        Remove-Item $tmpFile -ErrorAction SilentlyContinue
        Log "$Label [DL]  1MB in $([math]::Round($sw.Elapsed.TotalSeconds,2))s = $dlKbps Kbps"
    } catch {
        Log "$Label [DL]  FAILED: $_"
    }
    try {
        $payload = New-Object byte[] (512 * 1024)
        $sw = [System.Diagnostics.Stopwatch]::StartNew()
        $null = Invoke-WebRequest -Uri $ulUrl -Method Post -Body $payload -ContentType 'application/octet-stream' -UseBasicParsing -TimeoutSec 90
        $sw.Stop()
        $ulKbps = [math]::Round(($payload.Length * 8.0) / ($sw.Elapsed.TotalSeconds * 1000.0), 1)
        Log "$Label [UL]  512KB in $([math]::Round($sw.Elapsed.TotalSeconds,2))s = $ulKbps Kbps"
    } catch {
        Log "$Label [UL]  FAILED: $_"
    }
    return [pscustomobject]@{ DownloadKbps = $dlKbps; UploadKbps = $ulKbps }
}

$base = MeasureXfer 'BASELINE'

try {
    Log 'Creating NetQosPolicy in ActiveStore (200000 bps = 200 Kbps for powershell.exe)...'
    $pol = New-NetQosPolicy -Name $polName -AppPathNameMatchCondition 'powershell.exe' -ThrottleRateActionBitsPerSecond 200000 -PolicyStore ActiveStore -ErrorAction Stop
    Log "Policy created: Name=$($pol.Name) ThrottleRateActionBitsPerSecond=$($pol.ThrottleRateActionBitsPerSecond)"
    Start-Sleep 2
    $act = MeasureXfer 'ACTIVESTORE_NO_GPUPDATE'
    if ($base.DownloadKbps -gt 0 -and $act.DownloadKbps -gt 0) {
        Log "RATIO [DL] = $([math]::Round($act.DownloadKbps / $base.DownloadKbps, 2))"
    }
    if ($base.UploadKbps -gt 0 -and $act.UploadKbps -gt 0) {
        Log "RATIO [UL] = $([math]::Round($act.UploadKbps / $base.UploadKbps, 2))"
    }
} catch {
    Log "New-NetQosPolicy failed: $_"
} finally {
    Remove-NetQosPolicy -Name $polName -PolicyStore ActiveStore -Confirm:$false -ErrorAction SilentlyContinue
    Remove-Item $tmpFile -ErrorAction SilentlyContinue
    $left = Get-NetQosPolicy -Name $polName -PolicyStore ActiveStore -ErrorAction SilentlyContinue
    Log "CLEANUP  ActiveStore policy present=$($null -ne $left)"
}
