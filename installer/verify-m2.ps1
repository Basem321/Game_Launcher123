#Requires -RunAsAdministrator
<#
.SYNOPSIS  M2 verification: installs/updates binaries (including guard-agent.exe) and measures combined RAM (< 15 MB).
#>
$ErrorActionPreference = 'Continue'
$installDir = Join-Path $env:ProgramFiles 'RadialGuard'
$agentExe   = Join-Path $installDir 'guard-agent.exe'
$cliExe     = Join-Path $installDir 'guard-cli.exe'

function Log($msg) {
    Write-Host "$(Get-Date -Format 'HH:mm:ss')  $msg"
}

Log "===== STEP 1: Stop existing guard-agent if running & install ====="
Get-Process -Name 'guard-agent' -ErrorAction SilentlyContinue | Stop-Process -Force
& (Join-Path $PSScriptRoot 'install.ps1')
if ($LASTEXITCODE -ne 0) { throw "install.ps1 failed" }

Log "===== STEP 2: Start guard-agent.exe (non-elevated or current session) ====="
if (-not (Test-Path $agentExe)) { throw "Missing $agentExe" }
$agentProc = Start-Process -FilePath $agentExe -PassThru
Start-Sleep 4

Log "===== STEP 3: Measure Combined Private Working Set (< 15 MB budget) ====="
$svcPws   = [math]::Round(((Get-Counter "\Process(guard-service)\Working Set - Private").CounterSamples[0].CookedValue) / 1MB, 2)
$agentPws = [math]::Round(((Get-Counter "\Process(guard-agent)\Working Set - Private").CounterSamples[0].CookedValue) / 1MB, 2)
$totalPws = [math]::Round($svcPws + $agentPws, 2)

$svcProc   = Get-Process -Name 'guard-service'
$agentInfo = Get-Process -Name 'guard-agent'
Log ("guard-service.exe : PID=$($svcProc.Id)   PrivateWorkingSet=${svcPws}MB  WorkingSet=$([math]::Round($svcProc.WorkingSet64/1MB,2))MB")
Log ("guard-agent.exe   : PID=$($agentInfo.Id)  PrivateWorkingSet=${agentPws}MB  WorkingSet=$([math]::Round($agentInfo.WorkingSet64/1MB,2))MB")
Log ("COMBINED PrivateWorkingSet = ${totalPws}MB  (Budget < 15.0MB -> Pass=$($totalPws -lt 15.0))")

Log "===== STEP 4: Verify IPC status & clean up ====="
& $cliExe status
Stop-Process -Id $agentProc.Id -Force -ErrorAction SilentlyContinue
Log "Stopped guard-agent.exe cleanly."
