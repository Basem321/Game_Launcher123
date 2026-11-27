#Requires -RunAsAdministrator
<#
.SYNOPSIS  Spike 03 — Delivery Optimization registry policy test.
.DESCRIPTION
  Temporarily starts DoSvc (preserving & restoring exact original Start/DelayedAutostart/Status),
  tests whether DODownloadMode and DOMaxUploadBandwidth registry policies take effect
  immediately on a running DoSvc or require a DoSvc restart, and verifies removal.
#>
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$out  = Join-Path $root 'results'
New-Item -ItemType Directory -Force -Path $out | Out-Null
$log  = Join-Path $out 'spike03.txt'
Remove-Item $log -ErrorAction SilentlyContinue

function Log($msg) { $ts = Get-Date -Format 'HH:mm:ss'; "$ts  $msg" | Tee-Object -FilePath $log -Append }

$policyPath = 'HKLM:\SOFTWARE\Policies\Microsoft\Windows\DeliveryOptimization'
$svcName    = 'DoSvc'
$svcRegPath = "HKLM:\SYSTEM\CurrentControlSet\Services\$svcName"

# ---- Record originals ----
$origStart   = (Get-ItemProperty $svcRegPath).Start
$origDelayed = (Get-ItemProperty $svcRegPath).DelayedAutostart
$origStatus  = (Get-Service $svcName).Status

$origProps = Get-ItemProperty $policyPath -ErrorAction SilentlyContinue
$origMode  = $origProps.DODownloadMode
$origBW    = $origProps.DOMaxUploadBandwidth

Log "ORIGINAL SVC  Start=$origStart  Delayed=$origDelayed  Status=$origStatus"
Log "ORIGINAL POL  DODownloadMode=$origMode  DOMaxUploadBandwidth=$origBW"

try {
    # Ensure DoSvc is running so we can observe live policy updates
    if ($origStart -eq 4) {
        sc.exe config $svcName start= demand | Out-Null
    }
    if ((Get-Service $svcName).Status -ne 'Running') {
        sc.exe start $svcName | Out-Null
        Start-Sleep 3
    }
    $snapBefore = Get-DeliveryOptimizationPerfSnap
    Log "BEFORE POLICY CHANGE  DoSvc=$($((Get-Service $svcName).Status))  DownloadMode=$($snapBefore.DownloadMode)  UploadRatePct=$($snapBefore.UploadRatePct)"

    # ---- Change DODownloadMode to 99 (Simple / no P2P) and DOMaxUploadBandwidth to 0 ----
    if (-not (Test-Path $policyPath)) { New-Item -Path $policyPath -Force | Out-Null }
    Set-ItemProperty $policyPath -Name 'DODownloadMode' -Value 99 -Type DWord
    Set-ItemProperty $policyPath -Name 'DOMaxUploadBandwidth' -Value 0 -Type DWord
    Start-Sleep 3

    $snapImmediate = Get-DeliveryOptimizationPerfSnap
    Log "IMMEDIATE (no DoSvc restart)  DownloadMode=$($snapImmediate.DownloadMode)  UploadRatePct=$($snapImmediate.UploadRatePct)"

    # ---- Restart DoSvc and check again ----
    sc.exe stop $svcName 2>$null | Out-Null
    Start-Sleep 2
    sc.exe start $svcName | Out-Null
    Start-Sleep 3
    $snapRestarted = Get-DeliveryOptimizationPerfSnap
    Log "AFTER DoSvc RESTART  DownloadMode=$($snapRestarted.DownloadMode)  UploadRatePct=$($snapRestarted.UploadRatePct)"

    # ---- Test policy removal (back to origMode=0, remove DOMaxUploadBandwidth) ----
    if ($null -ne $origMode) {
        Set-ItemProperty $policyPath -Name 'DODownloadMode' -Value $origMode -Type DWord
    } else {
        Remove-ItemProperty $policyPath -Name 'DODownloadMode' -ErrorAction SilentlyContinue
    }
    Remove-ItemProperty $policyPath -Name 'DOMaxUploadBandwidth' -ErrorAction SilentlyContinue
    Start-Sleep 2
    $snapRemovedImmediate = Get-DeliveryOptimizationPerfSnap
    Log "AFTER POLICY REMOVE (no restart)  DownloadMode=$($snapRemovedImmediate.DownloadMode)"

    sc.exe stop $svcName 2>$null | Out-Null
    Start-Sleep 2
    sc.exe start $svcName | Out-Null
    Start-Sleep 3
    $snapRemovedRestarted = Get-DeliveryOptimizationPerfSnap
    Log "AFTER POLICY REMOVE (+ restart)  DownloadMode=$($snapRemovedRestarted.DownloadMode)"
}
finally {
    # ---- Restore policy ----
    if ($null -ne $origMode) {
        Set-ItemProperty $policyPath -Name 'DODownloadMode' -Value $origMode -Type DWord
    } else {
        Remove-ItemProperty $policyPath -Name 'DODownloadMode' -ErrorAction SilentlyContinue
    }
    if ($null -ne $origBW) {
        Set-ItemProperty $policyPath -Name 'DOMaxUploadBandwidth' -Value $origBW -Type DWord
    } else {
        Remove-ItemProperty $policyPath -Name 'DOMaxUploadBandwidth' -ErrorAction SilentlyContinue
    }

    # ---- Restore DoSvc ----
    if ($origStatus -ne 'Running') {
        sc.exe stop $svcName 2>$null | Out-Null
        Start-Sleep 2
    }
    switch ($origStart) {
        2 { sc.exe config $svcName start= auto     | Out-Null }
        3 { sc.exe config $svcName start= demand   | Out-Null }
        4 { sc.exe config $svcName start= disabled | Out-Null }
    }
    if ($null -ne $origDelayed) {
        Set-ItemProperty -Path $svcRegPath -Name 'DelayedAutostart' -Value $origDelayed -Type DWord
    }
    if ($origStatus -eq 'Running' -and (Get-Service $svcName).Status -ne 'Running') {
        sc.exe start $svcName 2>$null | Out-Null
    }

    $finalProps = Get-ItemProperty $policyPath -ErrorAction SilentlyContinue
    $finalSvc   = Get-ItemProperty $svcRegPath
    $finalStat  = (Get-Service $svcName).Status
    $okPol = ($finalProps.DODownloadMode -eq $origMode) -and ($finalProps.DOMaxUploadBandwidth -eq $origBW)
    $okSvc = ($finalSvc.Start -eq $origStart) -and ($finalSvc.DelayedAutostart -eq $origDelayed) -and ($finalStat -eq $origStatus)
    Log "RESTORED POL  DODownloadMode=$($finalProps.DODownloadMode)  DOMaxUploadBandwidth=$($finalProps.DOMaxUploadBandwidth)  Match=$okPol"
    Log "RESTORED SVC  Start=$($finalSvc.Start)  Delayed=$($finalSvc.DelayedAutostart)  Status=$finalStat  Match=$okSvc"
}
