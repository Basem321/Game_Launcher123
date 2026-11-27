#Requires -RunAsAdministrator
<#
.SYNOPSIS  Master admin script: runs spikes 01-05 that need elevation.
.DESCRIPTION
  1) Registers + runs spike01-service, measures RAM (Working Set, Private Working Set, Private Bytes),
     tests stop & restart via sc.exe, cleans up
  2) Runs spike02-dosvc.ps1
  3) Runs spike03-do-policy.ps1
  4) Runs spike04-qos-throttle.ps1
  5) Runs spike05-etw binary
  6) Verifies baseline services & registry restored
  All output goes to spikes\results\.
#>
$ErrorActionPreference = 'Continue'
$root = $PSScriptRoot | Split-Path -Parent   # spikes/
$out  = Join-Path $root 'results'
New-Item -ItemType Directory -Force -Path $out | Out-Null
$masterLog = Join-Path $out 'admin-master.txt'
Remove-Item $masterLog -ErrorAction SilentlyContinue

function Log($msg) { $ts = Get-Date -Format 'HH:mm:ss'; "$ts  $msg" | Tee-Object -FilePath $masterLog -Append }

$svcExe = Join-Path $root 'target\release\spike01-service.exe'
$etwExe = Join-Path $root 'target\release\spike05-etw.exe'

function Measure-ServiceRam([string]$Phase) {
    $proc = Get-Process -Name 'spike01-service' -ErrorAction SilentlyContinue
    if ($proc) {
        $wsMB  = [math]::Round($proc.WorkingSet64 / 1MB, 2)
        $pbMB  = [math]::Round($proc.PrivateMemorySize64 / 1MB, 2)
        $pwsMB = 'N/A'
        try {
            $perf = Get-CimInstance Win32_PerfFormattedData_PerfProc_Process -Filter "IDProcess = $($proc.Id)" -ErrorAction SilentlyContinue
            if ($perf -and $null -ne $perf.WorkingSetPrivate) {
                $pwsMB = [math]::Round([double]$perf.WorkingSetPrivate / 1MB, 2)
            }
        } catch {}
        Log "  [$Phase] PID=$($proc.Id)  WorkingSet=${wsMB}MB  PrivateWorkingSet=${pwsMB}MB  PrivateBytes=${pbMB}MB"
    } else {
        Log "  [$Phase] Process spike01-service not found"
        sc.exe query RadialGuardSpike | ForEach-Object { Log "    $_" }
    }
}

# ============ SPIKE 01: Windows Service ============
Log '===== SPIKE 01: Windows Service ====='
$svcName = 'RadialGuardSpike'
$svcLog  = 'C:\ProgramData\RadialGuardSpike.log'
Remove-Item $svcLog -ErrorAction SilentlyContinue

try {
    $createOut = sc.exe create $svcName binPath= "`"$svcExe`"" start= delayed-auto 2>&1
    Log "sc create: $($createOut -join ' ')"
    $qcOut = sc.exe qc $svcName 2>&1
    $qcOut | ForEach-Object { Log "  $_" }

    $startOut = sc.exe start $svcName 2>&1
    Log "sc start #1: $($startOut -join ' ')"
    Start-Sleep 5
    Measure-ServiceRam 'IDLE #1 (5s)'

    $stopOut = sc.exe stop $svcName 2>&1
    Log "sc stop #1: $($stopOut -join ' ')"
    Start-Sleep 2
    $st1 = (Get-Service $svcName -ErrorAction SilentlyContinue).Status
    Log "  Status after stop #1: $st1"

    $start2Out = sc.exe start $svcName 2>&1
    Log "sc start #2 (restart): $($start2Out -join ' ')"
    Start-Sleep 4
    Measure-ServiceRam 'IDLE #2 (after restart)'

    $stop2Out = sc.exe stop $svcName 2>&1
    Log "sc stop #2: $($stop2Out -join ' ')"
    Start-Sleep 2
    if (Test-Path $svcLog) {
        Log '  Service log:'
        Get-Content $svcLog | ForEach-Object { Log "    $_" }
    }
} finally {
    sc.exe stop $svcName 2>$null | Out-Null
    Start-Sleep 1
    $delOut = sc.exe delete $svcName 2>&1
    Remove-Item $svcLog -ErrorAction SilentlyContinue
    Log "  Service cleaned up: $($delOut -join ' ')"
}

# ============ SPIKE 02: DoSvc ============
Log '===== SPIKE 02: DoSvc ====='
& (Join-Path $PSScriptRoot 'spike02-dosvc.ps1')

# ============ SPIKE 03: DO Policy ============
Log '===== SPIKE 03: DO Policy ====='
& (Join-Path $PSScriptRoot 'spike03-do-policy.ps1')

# ============ SPIKE 04: QoS Throttle ============
Log '===== SPIKE 04: QoS Throttle ====='
& (Join-Path $PSScriptRoot 'spike04-qos-throttle.ps1')

# ============ SPIKE 05: ETW ============
Log '===== SPIKE 05: ETW ====='
if (Test-Path $etwExe) {
    $etwOut = & $etwExe 2>&1
    $etwOut | ForEach-Object { Log "  $_" }
} else {
    Log "  ETW binary not found at $etwExe"
}

# ============ VERIFY BASELINE ============
Log '===== VERIFY BASELINE ====='
$snap = Get-Content (Join-Path $root 'baseline_snapshot.json') | ConvertFrom-Json
foreach ($s in $snap.services) {
    $cur = Get-ItemProperty "HKLM:\SYSTEM\CurrentControlSet\Services\$($s.name)" -ErrorAction SilentlyContinue
    $curStatus = (Get-Service $s.name -ErrorAction SilentlyContinue).Status
    $ok = ($cur.Start -eq $s.start_reg) -and ($cur.DelayedAutostart -eq $s.delayed_autostart) -and ($curStatus -eq $s.status)
    Log "  $($s.name): Start=$($cur.Start) (orig=$($s.start_reg)) Delayed=$($cur.DelayedAutostart) (orig=$($s.delayed_autostart)) Status=$curStatus (orig=$($s.status)) Match=$ok"
}
$doPolicy = Get-ItemProperty 'HKLM:\SOFTWARE\Policies\Microsoft\Windows\DeliveryOptimization' -ErrorAction SilentlyContinue
Log "  DODownloadMode=$($doPolicy.DODownloadMode) (orig=$($snap.delivery_optimization_policy.DODownloadMode)) DOMaxUploadBandwidth=$($doPolicy.DOMaxUploadBandwidth)"
$spikeQoS = Test-Path 'HKLM:\SOFTWARE\Policies\Microsoft\Windows\QoS\RadialGuardSpikeTest'
Log "  Spike QoS key exists=$spikeQoS (should be False)"
$spikeSvc = Get-Service 'RadialGuardSpike' -ErrorAction SilentlyContinue
Log "  RadialGuardSpike service exists=$($null -ne $spikeSvc) (should be False)"

Log '===== ALL ADMIN SPIKES COMPLETE ====='
