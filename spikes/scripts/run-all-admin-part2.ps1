#Requires -RunAsAdministrator
<#
.SYNOPSIS  Admin Part 2b: runs fixed Spike 02 (DoSvc + BITS), NetQos ActiveStore test, and Spike 05 (ETW with logman cleanup).
#>
$ErrorActionPreference = 'Continue'
$root   = $PSScriptRoot | Split-Path -Parent   # spikes/
$out    = Join-Path $root 'results'
New-Item -ItemType Directory -Force -Path $out | Out-Null
$log    = Join-Path $out 'admin-part2b.txt'
$etwLog = Join-Path $out 'spike05.txt'
Remove-Item $log -ErrorAction SilentlyContinue
Remove-Item $etwLog -ErrorAction SilentlyContinue

function Log($msg) {
    $ts = Get-Date -Format 'HH:mm:ss'
    $line = "$ts  $msg"
    Write-Host $line
    Add-Content -Path $log -Value $line
}

Log '===== SPIKE 02: DoSvc + BITS (fixed RunSc) ====='
& (Join-Path $PSScriptRoot 'spike02-dosvc.ps1')

Log '===== SPIKE 04b: NetQos ActiveStore ====='
& (Join-Path $PSScriptRoot 'spike04-qos-throttle.ps1')

Log '===== SPIKE 05: ETW (clearing stale session first) ====='
$stopPre = logman stop RadialGuardSpikeETW -ets 2>&1
Log "  pre-clean stale ETW: $($stopPre -join ' ')"

$etwExe = Join-Path $root 'target\release\spike05-etw.exe'
$tmp    = Join-Path $env:TEMP 'rg_etw_traffic.bin'
$dlJob  = Start-Job -ScriptBlock {
    param($outPath)
    Start-Sleep 3
    try {
        Invoke-WebRequest -Uri 'https://speed.cloudflare.com/__down?bytes=524288' -OutFile $outPath -UseBasicParsing -TimeoutSec 20
        Remove-Item $outPath -ErrorAction SilentlyContinue
    } catch {}
} -ArgumentList $tmp

$etwOut = & $etwExe 2>&1
$etwOut | ForEach-Object {
    "$($_)" | Out-File -FilePath $etwLog -Append -Encoding utf8
    Log "  $($_)"
}
Wait-Job $dlJob -Timeout 15 | Out-Null
Remove-Job $dlJob -Force -ErrorAction SilentlyContinue
Remove-Item $tmp -ErrorAction SilentlyContinue

$stopPost = logman stop RadialGuardSpikeETW -ets 2>&1
Log "  post-clean ETW check: $($stopPost -join ' ')"

Log '===== VERIFY BASELINE ====='
$snap = Get-Content (Join-Path $root 'baseline_snapshot.json') | ConvertFrom-Json
foreach ($s in $snap.services) {
    $cur = Get-ItemProperty "HKLM:\SYSTEM\CurrentControlSet\Services\$($s.name)" -ErrorAction SilentlyContinue
    $curStatus = (Get-Service $s.name -ErrorAction SilentlyContinue).Status
    $startMatch = ($cur.Start -eq $s.start_reg) -and ($cur.DelayedAutostart -eq $s.delayed_autostart)
    Log "  $($s.name): Start=$($cur.Start) (orig=$($s.start_reg)) Delayed=$($cur.DelayedAutostart) (orig=$($s.delayed_autostart)) Status=$curStatus (orig=$($s.status)) StartMatch=$startMatch"
}
$doPolicy = Get-ItemProperty 'HKLM:\SOFTWARE\Policies\Microsoft\Windows\DeliveryOptimization' -ErrorAction SilentlyContinue
Log "  DODownloadMode=$($doPolicy.DODownloadMode) (orig=$($snap.delivery_optimization_policy.DODownloadMode)) DOMaxUploadBandwidth=$($doPolicy.DOMaxUploadBandwidth)"
$spikeQoS = Test-Path 'HKLM:\SOFTWARE\Policies\Microsoft\Windows\QoS\RadialGuardSpikeTest'
Log "  Spike QoS key exists=$spikeQoS (should be False)"
$spikeSvc = Get-Service 'RadialGuardSpike' -ErrorAction SilentlyContinue
Log "  RadialGuardSpike service exists=$($null -ne $spikeSvc) (should be False)"

Log '===== PART 2B COMPLETE ====='
