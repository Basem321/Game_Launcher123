#Requires -RunAsAdministrator
<#
.SYNOPSIS  End-to-end M1 verification: install, idle RAM, dry-run, A/B ping vs BITS download, and kill-9 recovery.
#>
param(
    [string]$TestJobName = 'RadialGuardM1Test',
    [string]$TemporaryDownloadPath = (Join-Path $env:TEMP ("radialguard_m1_bits_test-" + [guid]::NewGuid().ToString('N') + ".bin"))
)
$ErrorActionPreference = 'Continue'
$root = Split-Path -Parent $PSScriptRoot
$cli  = Join-Path $env:ProgramFiles 'RadialGuard\guard-cli.exe'
$svcName = 'RadialGuard'
$catalogServices = @('DoSvc', 'BITS', 'wuauserv', 'UsoSvc', 'InstallService')
$doRegPath = 'HKLM:\SOFTWARE\Policies\Microsoft\Windows\DeliveryOptimization'

function Log($msg) {
    $ts = Get-Date -Format 'HH:mm:ss'
    Write-Host "$ts  $msg"
}

function Invoke-GuardCli([string[]]$CliArgs) {
    $output = & $cli @CliArgs 2>&1
    $exitCode = $LASTEXITCODE
    $text = $output -join [Environment]::NewLine
    if ($text -match '(?i)access denied') {
        throw "STOP: guard-cli reported Access denied: $text"
    }
    if ($exitCode -ne 0) {
        throw "guard-cli $($CliArgs -join ' ') failed (exit $exitCode): $text"
    }
    return $output
}

function Get-ServiceSnapshot {
    $snap = @{}
    foreach ($name in $catalogServices) {
        $cim = Get-CimInstance Win32_Service -Filter "Name='$name'" -ErrorAction SilentlyContinue
        if ($cim) {
            $regPath = "HKLM:\SYSTEM\CurrentControlSet\Services\$name"
            $delayed = (Get-ItemProperty -Path $regPath -Name DelayedAutostart -ErrorAction SilentlyContinue).DelayedAutostart
            $snap[$name] = [pscustomobject]@{
                Name      = $name
                State     = $cim.State
                StartMode = $cim.StartMode
                Delayed   = if ($null -eq $delayed) { 0 } else { [int]$delayed }
            }
        }
    }
    return $snap
}

function Get-DoRegSnapshot {
    $props = Get-ItemProperty -Path $doRegPath -ErrorAction SilentlyContinue
    return [pscustomobject]@{
        DODownloadMode       = if ($props) { $props.DODownloadMode } else { $null }
        DOMaxUploadBandwidth = if ($props) { $props.DOMaxUploadBandwidth } else { $null }
    }
}

function Measure-PingStats($target = '1.1.1.1', $count = 15) {
    $raw = ping.exe -n $count $target
    $times = @()
    foreach ($line in $raw) {
        if ($line -match 'time[=<](\d+)ms') {
            $times += [int]$Matches[1]
        }
    }
    if ($times.Count -eq 0) {
        return [pscustomobject]@{ Count = 0; Min = -1; Avg = -1; Max = -1; P95 = -1; Loss = $count }
    }
    $sorted = $times | Sort-Object
    $p95Idx = [math]::Min($sorted.Count - 1, [math]::Floor($sorted.Count * 0.95))
    $avg = [math]::Round(($times | Measure-Object -Average).Average, 1)
    return [pscustomobject]@{
        Count = $times.Count
        Min   = $sorted[0]
        Avg   = $avg
        Max   = $sorted[-1]
        P95   = $sorted[$p95Idx]
        Loss  = $count - $times.Count
    }
}

Log "===== STEP 1: Install RadialGuard ====="
& (Join-Path $PSScriptRoot 'install.ps1')
if ($LASTEXITCODE -ne 0) { throw "install.ps1 failed" }

Log "===== STEP 2: Idle RAM Measurement (3s settle) ====="
Start-Sleep 3
$proc = Get-Process -Name 'guard-service' -ErrorAction SilentlyContinue
if ($proc) {
    $cimProc = Get-CimInstance Win32_Process -Filter "ProcessId=$($proc.Id)"
    $privWsMB = [math]::Round($cimProc.WorkingSetSize / 1MB, 2)
    $privBytesMB = [math]::Round($proc.PrivateMemorySize64 / 1MB, 2)
    $wsMB = [math]::Round($proc.WorkingSet64 / 1MB, 2)
    Log ("PID=$($proc.Id)  WorkingSet=${wsMB}MB  PrivateBytes=${privBytesMB}MB  CimWS=${privWsMB}MB")
    # Also read perf counter Private Working Set
    try {
        $pws = (Get-Counter "\Process(guard-service)\Working Set - Private" -ErrorAction Stop).CounterSamples[0].CookedValue
        Log ("PerfCounter PrivateWorkingSet=$([math]::Round($pws / 1MB, 2))MB")
    } catch {}
}

Log "===== STEP 3: Dry-Run ====="
Invoke-GuardCli @('dry-run', '--profile', 'balanced')

Log "===== STEP 4: Baseline Snapshot ====="
$baselineSvc = Get-ServiceSnapshot
$baselineReg = Get-DoRegSnapshot
foreach ($k in $catalogServices) {
    $s = $baselineSvc[$k]
    if ($s) { Log ("BASELINE  $($s.Name): State=$($s.State) StartMode=$($s.StartMode) Delayed=$($s.Delayed)") }
}
Log ("BASELINE  DO Reg: DODownloadMode=$($baselineReg.DODownloadMode) DOMaxUploadBandwidth=$($baselineReg.DOMaxUploadBandwidth)")

Log "===== STEP 5: On/Status/Off Cycle ====="
Invoke-GuardCli @('on', '--profile', 'balanced', '--exe-hint', 'test-game.exe')
Invoke-GuardCli @('status')
$activeSvc = Get-ServiceSnapshot
$activeReg = Get-DoRegSnapshot
foreach ($k in $catalogServices) {
    $s = $activeSvc[$k]
    if ($s) { Log ("ACTIVE    $($s.Name): State=$($s.State) StartMode=$($s.StartMode) Delayed=$($s.Delayed)") }
}
Log ("ACTIVE    DO Reg: DODownloadMode=$($activeReg.DODownloadMode) DOMaxUploadBandwidth=$($activeReg.DOMaxUploadBandwidth)")
Invoke-GuardCli @('off')

Log "===== STEP 6: A/B Ping Test (BITS 25MB download) ====="
Remove-Item $TemporaryDownloadPath -Force -ErrorAction SilentlyContinue
$pingIdle = Measure-PingStats '1.1.1.1' 12
Log ("PING [IDLE / NO DOWNLOAD]   min=$($pingIdle.Min)ms avg=$($pingIdle.Avg)ms p95=$($pingIdle.P95)ms max=$($pingIdle.Max)ms loss=$($pingIdle.Loss)")

# Ensure BITS is running and start an async download
$bitsJob = $null
try {
    Start-Service BITS -ErrorAction Stop
    Import-Module BitsTransfer -ErrorAction Stop
    $bitsJob = Start-BitsTransfer -Source 'https://speed.cloudflare.com/__down?bytes=25000000' -Destination $TemporaryDownloadPath -Asynchronous -DisplayName $TestJobName -ErrorAction Stop
    Start-Sleep 2
    $pingA = Measure-PingStats '1.1.1.1' 15
    Log ("PING [A: GUARD OFF + BITS]  min=$($pingA.Min)ms avg=$($pingA.Avg)ms p95=$($pingA.P95)ms max=$($pingA.Max)ms loss=$($pingA.Loss)")

    Invoke-GuardCli @('on', '--profile', 'balanced', '--exe-hint', 'test-game.exe') | Out-Null
    Start-Sleep 2
    $pingB = Measure-PingStats '1.1.1.1' 15
    Log ("PING [B: GUARD ON]          min=$($pingB.Min)ms avg=$($pingB.Avg)ms p95=$($pingB.P95)ms max=$($pingB.Max)ms loss=$($pingB.Loss)")
    Invoke-GuardCli @('off') | Out-Null
} finally {
    if ($bitsJob) { Remove-BitsTransfer -BitsJob $bitsJob -ErrorAction SilentlyContinue }
    Get-BitsTransfer -Name $TestJobName -ErrorAction SilentlyContinue | Remove-BitsTransfer -ErrorAction SilentlyContinue
    Remove-Item $TemporaryDownloadPath -Force -ErrorAction SilentlyContinue
    $bitsBaseline = $baselineSvc['BITS']
    $bitsCurrent = Get-Service BITS
    if ($bitsBaseline.State -eq 'Stopped' -and $bitsCurrent.Status -ne 'Stopped') {
        Stop-Service BITS -Force -ErrorAction Stop
        (Get-Service BITS).WaitForStatus('Stopped', [TimeSpan]::FromSeconds(20))
    } elseif ($bitsBaseline.State -eq 'Running' -and $bitsCurrent.Status -ne 'Running') {
        Start-Service BITS -ErrorAction Stop
        (Get-Service BITS).WaitForStatus('Running', [TimeSpan]::FromSeconds(20))
    }
    $bitsRestored = (Get-ServiceSnapshot)['BITS']
    $bitsMatch = ($bitsBaseline.State -eq $bitsRestored.State) -and ($bitsBaseline.StartMode -eq $bitsRestored.StartMode) -and ($bitsBaseline.Delayed -eq $bitsRestored.Delayed)
    Log ("BITS RESTORED: State=$($bitsRestored.State) StartMode=$($bitsRestored.StartMode) Delayed=$($bitsRestored.Delayed) Match=$bitsMatch")
    if (-not $bitsMatch) { throw 'BITS did not return to its recorded baseline after the download test.' }
}

Log "===== STEP 7: Kill-9 Recovery Test ====="
Invoke-GuardCli @('on', '--profile', 'balanced', '--exe-hint', 'test-game.exe')
$svcPid = (Get-Process -Name 'guard-service').Id
Log "Killing guard-service.exe (PID=$svcPid) with taskkill /F..."
taskkill.exe /F /PID $svcPid
Log "Waiting 6s for SCM failure-action restart + journal rollback..."
Start-Sleep 6
$svcState = (Get-Service $svcName).Status
Log "Service Status after crash: $svcState"
Invoke-GuardCli @('status')
$restoredSvc = Get-ServiceSnapshot
$restoredReg = Get-DoRegSnapshot
$allMatch = $true
foreach ($k in $catalogServices) {
    $b = $baselineSvc[$k]
    $r = $restoredSvc[$k]
    if ($b -and $r) {
        $match = ($b.State -eq $r.State) -and ($b.StartMode -eq $r.StartMode) -and ($b.Delayed -eq $r.Delayed)
        if (-not $match) { $allMatch = $false }
        Log ("RESTORED  $($r.Name): State=$($r.State) StartMode=$($r.StartMode) Delayed=$($r.Delayed) Match=$match")
    }
}
$regMatch = ($baselineReg.DODownloadMode -eq $restoredReg.DODownloadMode) -and ($baselineReg.DOMaxUploadBandwidth -eq $restoredReg.DOMaxUploadBandwidth)
if (-not $regMatch) { $allMatch = $false }
Log ("RESTORED  DO Reg: DODownloadMode=$($restoredReg.DODownloadMode) DOMaxUploadBandwidth=$($restoredReg.DOMaxUploadBandwidth) Match=$regMatch")
Log ("OVERALL KILL-9 ROLLBACK MATCH: $allMatch")
if (-not $allMatch) { throw 'Kill-9 recovery did not restore the recorded service and Delivery Optimization baselines.' }
Log 'KILL-9 VERIFICATION PASS: service state/start type and Delivery Optimization values match baseline.'

Log "===== STEP 8: Service Log Tail ====="
$logFile = Join-Path $env:ProgramData 'RadialGuard\guard-service.log'
if (Test-Path $logFile) {
    Get-Content $logFile -Tail 30
}
