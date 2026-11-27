#Requires -RunAsAdministrator
<#
.SYNOPSIS  Spike 02 — Stop/restore DoSvc and BITS with exact original start type.
.DESCRIPTION
  Records original registry Start + DelayedAutostart + Status, logs exact sc.exe output/exit codes,
  tests disable + stop + 10s wait (proving Windows doesn't restart while disabled),
  then restores exact original values and verifies.
#>
$ErrorActionPreference = 'Continue'
$root = Split-Path -Parent $PSScriptRoot   # spikes/
$out  = Join-Path $root 'results'
New-Item -ItemType Directory -Force -Path $out | Out-Null
$log  = Join-Path $out 'spike02.txt'
Remove-Item $log -ErrorAction SilentlyContinue

function Log($msg) {
    $ts = Get-Date -Format 'HH:mm:ss'
    $line = "$ts  $msg"
    Write-Host $line
    Add-Content -Path $log -Value $line
}

function RunSc([string[]]$ScArgs) {
    $res = & sc.exe @ScArgs 2>&1
    $code = $LASTEXITCODE
    $flat = (($res | ForEach-Object { "$_" }) -join ' ').Trim()
    Log "  sc $($ScArgs -join ' ') -> exit=$code | $flat"
    return $code
}

function Test-ServiceCycle([string]$svcName) {
    Log "--- Testing service: $svcName ---"
    $regPath     = "HKLM:\SYSTEM\CurrentControlSet\Services\$svcName"
    $origStart   = (Get-ItemProperty $regPath).Start
    $origDelayed = (Get-ItemProperty $regPath).DelayedAutostart
    $origStatus  = (Get-Service $svcName).Status
    Log "ORIGINAL  Start=$origStart  Delayed=$origDelayed  Status=$origStatus"

    try {
        if ($origStatus -ne 'Running') {
            $null = RunSc @('config', $svcName, 'start=', 'demand')
            Start-Sleep 1
            $null = RunSc @('start', $svcName)
            Start-Sleep 3
            Log "AFTER DEMAND+START  Start=$((Get-ItemProperty $regPath).Start)  Status=$((Get-Service $svcName).Status)"
        }

        $null = RunSc @('config', $svcName, 'start=', 'disabled')
        $null = RunSc @('stop', $svcName)
        Start-Sleep 3
        Log "AFTER DISABLE+STOP  Start=$((Get-ItemProperty $regPath).Start)  Status=$((Get-Service $svcName).Status)"

        Start-Sleep 10
        Log "AFTER 10s WAIT  Status=$((Get-Service $svcName).Status)  (should be Stopped)"
    }
    finally {
        switch ($origStart) {
            2 { $null = RunSc @('config', $svcName, 'start=', 'auto') }
            3 { $null = RunSc @('config', $svcName, 'start=', 'demand') }
            4 { $null = RunSc @('config', $svcName, 'start=', 'disabled') }
        }
        if ($null -ne $origDelayed) {
            Set-ItemProperty -Path $regPath -Name 'DelayedAutostart' -Value $origDelayed -Type DWord -ErrorAction SilentlyContinue
        }
        if ($origStatus -eq 'Running') {
            $null = RunSc @('start', $svcName)
            Start-Sleep 2
        }

        $finalStart   = (Get-ItemProperty $regPath).Start
        $finalDelayed = (Get-ItemProperty $regPath).DelayedAutostart
        $finalStatus  = (Get-Service $svcName).Status
        $ok = ($finalStart -eq $origStart) -and ($finalDelayed -eq $origDelayed) -and ($finalStatus -eq $origStatus)
        Log "RESTORED  Start=$finalStart  Delayed=$finalDelayed  Status=$finalStatus  Match=$ok"
    }
}

Test-ServiceCycle 'DoSvc'
Test-ServiceCycle 'BITS'
