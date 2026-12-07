#Requires -RunAsAdministrator
<#
.SYNOPSIS
  Live rollback verification for QoS ActiveStore, registry, powercfg, and the
  crash journal. Uses notepad.exe as the dummy game and curl.exe as the dummy
  throttled app; no real game or anti-cheat process is opened.

.DESCRIPTION
  1) Normal session: add a user throttle, start Guard, verify QoS + registry +
     journal, then Off and verify LIFO restoration.
  2) Crash: repeat the session, force-kill guard-service.exe, wait for SCM
     restart, and verify startup recovery restored everything.
  3) Power: write a synthetic CoreParking journal record, set CPMINCORES=90 as a
     fixture, force-kill/restart, and verify the actuator restored the original
     AC value from the journal.
  Writes docs\BUILD_REPORTS\live\rollback-<timestamp>.json and a transcript.
#>
param(
    [string]$RepoRoot = (Split-Path -Parent (Split-Path -Parent $PSScriptRoot))
)
$ErrorActionPreference = 'Stop'
$liveDir = Join-Path $RepoRoot 'docs\BUILD_REPORTS\live'
New-Item -ItemType Directory -Force -Path $liveDir | Out-Null
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$logPath = Join-Path $liveDir "rollback-$stamp.log"
Start-Transcript -Path $logPath -Force | Out-Null

$dataDir = Join-Path $env:ProgramData 'RadialGuard'
$journalPath = Join-Path $dataDir 'journal.json'
$profilesPath = Join-Path $dataDir 'profiles.json'
$cli = Join-Path $env:ProgramFiles 'RadialGuard\guard-cli.exe'
$doKey = 'HKLM:\SOFTWARE\Policies\Microsoft\Windows\DeliveryOptimization'
$qosName = 'RG_Throttle_curl'
$notepad = $null
$profilesExisted = Test-Path -LiteralPath $profilesPath
$profilesBackup = Join-Path $liveDir "profiles-before-rollback-$stamp.json"
$profilesClean = Join-Path $liveDir "profiles-clean-$stamp.json"
$checks = [System.Collections.Generic.List[object]]::new()

function Add-Check([string]$Name, [bool]$Pass, [string]$Detail) {
    $checks.Add([PSCustomObject]@{ check = $Name; pass = $Pass; detail = $Detail })
    $label = if ($Pass) { 'PASS' } else { 'FAIL' }
    Write-Host "[$label] $Name : $Detail"
}

function Get-RegValue([string]$Key, [string]$Name) {
    $item = Get-ItemProperty -LiteralPath $Key -Name $Name -ErrorAction SilentlyContinue
    if ($null -eq $item) { return $null }
    return $item.$Name
}

function Get-QosPolicy([string]$Name) {
    return Get-NetQosPolicy -Name $Name -PolicyStore ActiveStore -ErrorAction SilentlyContinue
}

function Get-ServicePid {
    return (Get-CimInstance Win32_Service -Filter "Name='RadialGuard'").ProcessId
}

function Wait-ServiceRunning([int]$TimeoutSeconds = 60) {
    $deadline = (Get-Date).AddSeconds($TimeoutSeconds)
    do {
        $svc = Get-CimInstance Win32_Service -Filter "Name='RadialGuard'"
        if ($svc.State -eq 'Running') { return $svc }
        Start-Sleep -Milliseconds 500
    } while ((Get-Date) -lt $deadline)
    throw "RadialGuard did not return to Running within $TimeoutSeconds seconds"
}

function Wait-QosPolicy([string]$Name, [bool]$Present, [int]$TimeoutSeconds = 5) {
    $deadline = (Get-Date).AddSeconds($TimeoutSeconds)
    do {
        $policy = Get-QosPolicy $Name
        if (($null -ne $policy) -eq $Present) { return $policy }
        Start-Sleep -Milliseconds 500
    } while ((Get-Date) -lt $deadline)
    return (Get-QosPolicy $Name)
}

function Stop-GuardService {
    $svc = Get-Service RadialGuard -ErrorAction Stop
    for ($attempt = 1; $attempt -le 3; $attempt++) {
        $svc.Refresh()
        if ($svc.Status -eq 'Stopped') { return }
        # The SCM rejects a stop while startup/recovery work is settling.
        Start-Sleep -Seconds 3
        try {
            Stop-Service RadialGuard -Force -ErrorAction Stop
        } catch {
            $inner = $_.Exception.InnerException
            $detail = if ($inner) { $inner.Message } else { $_.Exception.Message }
            Write-Warning "stop attempt $attempt failed: $detail"
        }
        $deadline = (Get-Date).AddSeconds(25)
        do {
            Start-Sleep -Milliseconds 500
            $svc.Refresh()
        } while ($svc.Status -ne 'Stopped' -and (Get-Date) -lt $deadline)
        if ($svc.Status -eq 'Stopped') { return }
    }
    throw "RadialGuard did not stop (Status=$($svc.Status))"
}

function Restart-GuardService {
    Stop-GuardService
    Start-Service RadialGuard -ErrorAction Stop
    Wait-ServiceRunning | Out-Null
    Start-Sleep -Seconds 4
}

function Restart-ServiceAfterCrash {
    $beforePid = Get-ServicePid
    if (-not $beforePid) { throw 'RadialGuard service PID was not available' }
    Stop-Process -Id $beforePid -Force
    Start-Sleep -Seconds 1
    $svc = Wait-ServiceRunning
    Start-Sleep -Seconds 4
    $after = Get-CimInstance Win32_Service -Filter "Name='RadialGuard'"
    if ($after.ProcessId -eq $beforePid) { throw 'RadialGuard PID did not change after the simulated crash' }
    return [PSCustomObject]@{ before_pid = $beforePid; after_pid = $after.ProcessId }
}

function Get-CoreParkingValue {
    return [RgLivePower]::Read()
}

function Set-CoreParkingValue([uint32]$Value) {
    [RgLivePower]::Write($Value)
}

if (-not ('RgLivePower' -as [type])) {
    Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class RgLivePower {
    private static readonly Guid SubProcessor = new Guid("54533251-82be-4824-96c1-47b60b740d00");
    private static readonly Guid CoreParkingMinCores = new Guid("0cc5b647-c1df-4637-891a-dec35c318583");
    [DllImport("powrprof.dll", SetLastError = true)] private static extern uint PowerGetActiveScheme(IntPtr root, out IntPtr scheme);
    [DllImport("powrprof.dll", SetLastError = true)] private static extern uint PowerReadACValueIndex(IntPtr root, ref Guid scheme, ref Guid sub, ref Guid setting, out uint value);
    [DllImport("powrprof.dll", SetLastError = true)] private static extern uint PowerWriteACValueIndex(IntPtr root, ref Guid scheme, ref Guid sub, ref Guid setting, uint value);
    [DllImport("powrprof.dll", SetLastError = true)] private static extern uint PowerSetActiveScheme(IntPtr root, ref Guid scheme);
    [DllImport("kernel32.dll")] private static extern IntPtr LocalFree(IntPtr memory);
    private static Guid ActiveScheme() {
        IntPtr pointer;
        uint result = PowerGetActiveScheme(IntPtr.Zero, out pointer);
        if (result != 0) { throw new Exception("PowerGetActiveScheme failed: " + result); }
        try { return (Guid)Marshal.PtrToStructure(pointer, typeof(Guid)); }
        finally { LocalFree(pointer); }
    }
    public static uint Read() {
        Guid scheme = ActiveScheme();
        Guid sub = SubProcessor;
        Guid setting = CoreParkingMinCores;
        uint value;
        uint result = PowerReadACValueIndex(IntPtr.Zero, ref scheme, ref sub, ref setting, out value);
        if (result != 0) { throw new Exception("PowerReadACValueIndex failed: " + result); }
        return value;
    }
    public static void Write(uint value) {
        Guid scheme = ActiveScheme();
        Guid sub = SubProcessor;
        Guid setting = CoreParkingMinCores;
        uint result = PowerWriteACValueIndex(IntPtr.Zero, ref scheme, ref sub, ref setting, value);
        if (result != 0) { throw new Exception("PowerWriteACValueIndex failed: " + result); }
        result = PowerSetActiveScheme(IntPtr.Zero, ref scheme);
        if (result != 0) { throw new Exception("PowerSetActiveScheme failed: " + result); }
    }
}
'@
}

$doOriginal = $null
$doHadKey = $false
$doFixtureApplied = $false
$cpuBefore = $null
try {
    if ($profilesExisted) {
        Copy-Item -LiteralPath $profilesPath -Destination $profilesBackup -Force
        $cfg = Get-Content -LiteralPath $profilesBackup -Raw | ConvertFrom-Json
        $cfg.user_protected = @($cfg.user_protected | Where-Object {
            $_.ToLowerInvariant() -ne 'curl.exe'
        })
        # BOM-free: the service's strict JSON parser rejects a UTF-8 BOM,
        # which would leave profiles unreadable and user throttles disabled.
        $cleanJson = $cfg | ConvertTo-Json -Depth 10
        [System.IO.File]::WriteAllText(
            $profilesClean, $cleanJson, [System.Text.UTF8Encoding]::new($false)
        )
        # Load the cleaned profiles before the session. Otherwise `curl.exe`
        # stays in the service's in-memory protected list and the planned user
        # throttle is skipped, leaving no QoS policy to verify.
        Copy-Item -LiteralPath $profilesClean -Destination $profilesPath -Force
        Restart-GuardService
        $startup = & $cli status-json | ConvertFrom-Json
        $startupWarnings = @($startup.warnings) -join '; '
        Add-Check 'startup: profiles parsed after clean reload' `
            (($null -ne $startup) -and (-not ($startupWarnings -match 'profiles'))) `
            "warnings=$startupWarnings"
        Write-Host 'Restarted RadialGuard with cleaned profiles'
    }
    $doHadKey = Test-Path -LiteralPath $doKey
    $doOriginal = Get-RegValue $doKey 'DODownloadMode'
    $doFixtureApplied = $false
    if ($null -eq $doOriginal -or $doOriginal -eq 0) {
        New-Item -Path $doKey -Force | Out-Null
        New-ItemProperty -LiteralPath $doKey -Name 'DODownloadMode' -PropertyType DWord -Value 1 -Force | Out-Null
        $doFixtureApplied = $true
    }
    $doBefore = Get-RegValue $doKey 'DODownloadMode'
    $cpuBefore = Get-CoreParkingValue
    Write-Host "Before: DODownloadMode=$doBefore (original=$doOriginal) CPMINCORES=$cpuBefore"
    & $cli off | Out-Host
    $notepad = Start-Process notepad.exe -PassThru
    Start-Sleep -Seconds 1

    # --- Normal session rollback -------------------------------------------
    & $cli add-throttle curl.exe 256 | Out-Host
    & $cli on --profile balanced --exe-hint notepad.exe | Out-Host
    Start-Sleep -Seconds 2
    $qosOn = Wait-QosPolicy $qosName $true
    $doOn = Get-RegValue $doKey 'DODownloadMode'
    $journalOn = Test-Path -LiteralPath $journalPath
    Add-Check 'normal: journal written before apply' $journalOn "journal=$journalPath"
    Add-Check 'normal: QoS ActiveStore policy applied' ($null -ne $qosOn) "policy=$qosName"
    Add-Check 'normal: registry value applied' ($doOn -eq 0) "DODownloadMode=$doOn"
    if ($journalOn) {
        $j = Get-Content -LiteralPath $journalPath -Raw | ConvertFrom-Json
        $changeTypes = @($j.changes | ForEach-Object { $_.type })
        $types = $changeTypes -join ','
        Write-Host "journal changes: $types"
        Add-Check 'normal: journal records registry and QoS before apply' `
            (($changeTypes -contains 'registry') -and ($changeTypes -contains 'qos_policy')) `
            "types=$types"
    }
    & $cli off | Out-Host
    Start-Sleep -Seconds 1
    $qosOff = Wait-QosPolicy $qosName $false
    $doOff = Get-RegValue $doKey 'DODownloadMode'
    $journalOff = Test-Path -LiteralPath $journalPath
    Add-Check 'normal: QoS removed on Off' ($null -eq $qosOff) "policy=$qosName"
    Add-Check 'normal: registry restored on Off' ($doOff -eq $doBefore) "before=$doBefore after=$doOff"
    Add-Check 'normal: journal removed on Off' (-not $journalOff) "journal=$journalPath"

    # --- Crash rollback -----------------------------------------------------
    & $cli on --profile balanced --exe-hint notepad.exe | Out-Host
    Start-Sleep -Seconds 2
    $qosCrash = Wait-QosPolicy $qosName $true
    $journalCrash = Test-Path -LiteralPath $journalPath
    Add-Check 'crash: session active with QoS' ($null -ne $qosCrash) "policy=$qosName"
    Add-Check 'crash: journal present before kill' $journalCrash "journal=$journalPath"
    $crash = Restart-ServiceAfterCrash
    Write-Host "service restart: PID $($crash.before_pid) -> $($crash.after_pid)"
    $qosAfterCrash = Wait-QosPolicy $qosName $false
    $doAfterCrash = Get-RegValue $doKey 'DODownloadMode'
    $journalAfterCrash = Test-Path -LiteralPath $journalPath
    Add-Check 'crash: QoS removed by startup recovery' ($null -eq $qosAfterCrash) "policy=$qosName"
    Add-Check 'crash: registry restored by startup recovery' ($doAfterCrash -eq $doBefore) "before=$doBefore after=$doAfterCrash"
    Add-Check 'crash: journal removed by startup recovery' (-not $journalAfterCrash) "journal=$journalPath"

    # --- Power journal crash rollback --------------------------------------
    $fixture = if ($cpuBefore -eq 90) { 91 } else { 90 }
    Set-CoreParkingValue ([uint32]$fixture)
    $fixtureRead = Get-CoreParkingValue
    Add-Check 'power: fixture value written' ($fixtureRead -eq $fixture) "fixture=$fixture read=$fixtureRead"
    $powerJournal = [ordered]@{
        schema = 1
        session_id = "live-power-rollback-$stamp"
        started_utc = (Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ssZ')
        profile = 'balanced'
        game = [ordered]@{ pid = $null; exe = 'notepad.exe' }
        state = 'open'
        changes = @([ordered]@{
            type = 'core_parking'
            original = [uint32]$cpuBefore
            action_id = 'live-power-test'
        })
    }
    $powerJson = $powerJournal | ConvertTo-Json -Depth 8
    [System.IO.File]::WriteAllText($journalPath, $powerJson, [System.Text.UTF8Encoding]::new($false))
    $crashPower = Restart-ServiceAfterCrash
    Write-Host "service restart: PID $($crashPower.before_pid) -> $($crashPower.after_pid)"
    $powerAfter = Get-CoreParkingValue
    $journalPowerAfter = Test-Path -LiteralPath $journalPath
    Add-Check 'power: CPMINCORES restored from journal' ($powerAfter -eq $cpuBefore) "before=$cpuBefore after=$powerAfter"
    Add-Check 'power: journal removed by startup recovery' (-not $journalPowerAfter) "journal=$journalPath"

    $logTail = Get-Content -LiteralPath (Join-Path $dataDir 'guard-service.log') -Tail 40
    $logTail | Out-Host
} catch {
    Add-Check 'harness' $false $_.Exception.Message
} finally {
    try {
        $svcNow = Get-Service RadialGuard -ErrorAction Stop
        if ($svcNow.Status -ne 'Running') { Start-Service RadialGuard }
    } catch { Write-Warning "final service start check failed: $($_.Exception.Message)" }
    try { & $cli off 2>&1 | Out-Host } catch { Write-Warning "final guard-cli off failed: $($_.Exception.Message)" }
    if ($doFixtureApplied) {
        try {
            if (-not $doHadKey) {
                Remove-Item -LiteralPath $doKey -Recurse -Force -ErrorAction SilentlyContinue
            } elseif ($null -ne $doOriginal) {
                Set-ItemProperty -LiteralPath $doKey -Name 'DODownloadMode' -Value ([uint32]$doOriginal) -Force
            } else {
                Remove-ItemProperty -LiteralPath $doKey -Name 'DODownloadMode' -ErrorAction SilentlyContinue
            }
        } catch { Write-Warning "registry fixture restore failed: $($_.Exception.Message)" }
    }
    if ($profilesExisted) {
        try {
            Copy-Item -LiteralPath $profilesClean -Destination $profilesPath -Force
            Restart-GuardService
        } catch { Write-Warning "profile cleanup/restart failed: $($_.Exception.Message)" }
    } else {
        Remove-Item -LiteralPath $profilesPath -Force -ErrorAction SilentlyContinue
        Remove-Item -LiteralPath "$profilesPath.bak" -Force -ErrorAction SilentlyContinue
    }
    if ($notepad -and -not $notepad.HasExited) { Stop-Process -Id $notepad.Id -Force -ErrorAction SilentlyContinue }
    try {
        $doFinal = Get-RegValue $doKey 'DODownloadMode'
        Add-Check 'cleanup: registry original value restored' ($doFinal -eq $doOriginal) "original=$doOriginal final=$doFinal"
        $cpmFinal = Get-CoreParkingValue
        Add-Check 'cleanup: CPMINCORES original value restored' ($cpmFinal -eq $cpuBefore) "original=$cpuBefore final=$cpmFinal"
    } catch { Write-Warning "final state check failed: $($_.Exception.Message)" }
    $failed = @($checks | Where-Object { -not $_.pass }).Count
    $summary = [PSCustomObject]@{
        generated_at = (Get-Date).ToString('o')
        log = $logPath
        do_before = $doBefore
        cpm_before = $cpuBefore
        checks = @($checks)
        failed = $failed
    }
    $summaryFile = Join-Path $liveDir "rollback-$stamp.json"
    $summary | ConvertTo-Json -Depth 8 | Set-Content -LiteralPath $summaryFile -Encoding UTF8
    Write-Host "Wrote $summaryFile; failed=$failed"
    Stop-Transcript | Out-Null
    if ($failed -gt 0) { exit 1 }
}
