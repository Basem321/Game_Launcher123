#Requires -RunAsAdministrator
<#
.SYNOPSIS  Spike 08 helper — Start/stop RadialGuardSpike service around manual VALORANT test.
.DESCRIPTION
  Pass -Action Start to register + start RadialGuardSpike (does NOT touch VALORANT or Vanguard),
  or -Action Stop to record logs, stop, delete, and verify cleanup.
#>
param(
    [Parameter(Mandatory)][ValidateSet('Start', 'Stop')]
    [string]$Action
)
$ErrorActionPreference = 'Stop'
$root   = Split-Path -Parent $PSScriptRoot
$out    = Join-Path $root 'results'
New-Item -ItemType Directory -Force -Path $out | Out-Null
$log    = Join-Path $out 'spike08.txt'
$svcName = 'RadialGuardSpike'
$svcExe  = Join-Path $root 'target\release\spike01-service.exe'
$svcLog  = 'C:\ProgramData\RadialGuardSpike.log'

function Log($msg) { $ts = Get-Date -Format 'HH:mm:ss'; "$ts  $msg" | Tee-Object -FilePath $log -Append }

if ($Action -eq 'Start') {
    Remove-Item $log -ErrorAction SilentlyContinue
    Remove-Item $svcLog -ErrorAction SilentlyContinue
    sc.exe create $svcName binPath= "`"$svcExe`"" start= delayed-auto | Out-Null
    sc.exe start $svcName | Out-Null
    Start-Sleep 3
    $svc = Get-Service $svcName
    $vgc = Get-Service vgc -ErrorAction SilentlyContinue
    Log "STARTED  $svcName Status=$($svc.Status) | vgc Status=$($vgc.Status)"
} else {
    $vgc = Get-Service vgc -ErrorAction SilentlyContinue
    Log "PRE-STOP  $svcName Status=$((Get-Service $svcName -ErrorAction SilentlyContinue).Status) | vgc Status=$($vgc.Status)"
    sc.exe stop $svcName 2>$null | Out-Null
    Start-Sleep 2
    sc.exe delete $svcName 2>$null | Out-Null
    if (Test-Path $svcLog) {
        Get-Content $svcLog | ForEach-Object { Log "  svc: $_" }
        Remove-Item $svcLog -ErrorAction SilentlyContinue
    }
    $after = Get-Service $svcName -ErrorAction SilentlyContinue
    Log "CLEANED UP  $svcName exists=$($null -ne $after)"
}
