#Requires -RunAsAdministrator
[CmdletBinding()]
param(
    [string]$BinaryPath
)

$ErrorActionPreference = 'Stop'
$repoRoot = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
if (-not $BinaryPath) {
    $BinaryPath = Join-Path $repoRoot 'target\release\guard-service.exe'
}
$BinaryPath = (Resolve-Path $BinaryPath).Path
$serviceName = 'RadialGuard'
$installDir = Join-Path $env:ProgramFiles 'RadialGuard'
$serviceBinary = Join-Path $installDir 'guard-service.exe'
$cliBinary = Join-Path $installDir 'guard-cli.exe'
$logPath = Join-Path $env:ProgramData 'RadialGuard\guard-service.log'
$evidenceDir = Join-Path $repoRoot 'docs\BUILD_REPORTS\live'
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$backupPath = Join-Path $env:TEMP ("radialguard-service-" + [guid]::NewGuid().ToString('N') + ".backup.exe")
$evidencePath = Join-Path $evidenceDir "P2_idle_telemetry_$stamp.txt"

function Get-ServiceState {
    $out = & sc.exe query $serviceName 2>&1 | Out-String
    if ($LASTEXITCODE -ne 0) { return $null }
    $m = [regex]::Match($out, 'STATE\s*:\s*(\d+)')
    if ($m.Success) { return [int]$m.Groups[1].Value }
    return $null
}

function Wait-ServiceState([int]$Target, [int]$TimeoutSeconds) {
    $deadline = (Get-Date).AddSeconds($TimeoutSeconds)
    do {
        $state = Get-ServiceState
        if ($state -eq $Target) { return }
        Start-Sleep -Milliseconds 500
    } while ((Get-Date) -lt $deadline)
    throw "Service $serviceName did not reach state $Target within $TimeoutSeconds s (current: $(Get-ServiceState))."
}

function Stop-GuardService {
    if ((Get-ServiceState) -eq 1) { return }
    $out = & sc.exe stop $serviceName 2>&1 | Out-String
    if ($LASTEXITCODE -ne 0 -and $LASTEXITCODE -ne 1062) {
        throw "sc stop failed ($LASTEXITCODE): $out"
    }
    Wait-ServiceState 1 60
}

function Start-GuardService {
    if ((Get-ServiceState) -eq 4) { return }
    $out = & sc.exe start $serviceName 2>&1 | Out-String
    if ($LASTEXITCODE -ne 0 -and $LASTEXITCODE -ne 1056) {
        throw "sc start failed ($LASTEXITCODE): $out"
    }
    Wait-ServiceState 4 60
}

if (-not (Test-Path -LiteralPath $serviceBinary)) { throw 'Installed service binary is missing.' }
if (-not (Test-Path -LiteralPath $cliBinary)) { throw 'Installed guard-cli binary is missing.' }
$beforeStatus = (& $cliBinary status 2>&1 | Out-String)
if ($LASTEXITCODE -ne 0) { throw 'Could not read Guard status before the live check.' }
if ($beforeStatus -match 'active\s*:\s*True' -or $beforeStatus -match 'rollback_pending\s*:\s*True') {
    throw 'Guard must be inactive with no rollback pending before this check.'
}

$wasRunning = (Get-ServiceState) -eq 4
$oldLogLineCount = if (Test-Path -LiteralPath $logPath) { [IO.File]::ReadAllLines($logPath).Length } else { 0 }
$backupCreated = $false
$newBinaryInstalled = $false
$probeLines = @()
New-Item -ItemType Directory -Path $evidenceDir -Force | Out-Null

try {
    Copy-Item -LiteralPath $serviceBinary -Destination $backupPath
    $backupCreated = $true
    if ($wasRunning) {
        Stop-GuardService
    }
    Copy-Item -LiteralPath $BinaryPath -Destination $serviceBinary -Force
    # BUG-135: verify the copied binary is exactly the built one before
    # trusting it as the LocalSystem service (repo dirs are user-writable).
    $srcHash = (Get-FileHash -LiteralPath $BinaryPath -Algorithm SHA256).Hash
    $dstHash = (Get-FileHash -LiteralPath $serviceBinary -Algorithm SHA256).Hash
    if ($srcHash -ne $dstHash) { throw "Installed service binary hash mismatch (source $srcHash, installed $dstHash); aborting live check." }
    Write-Host "Verified installed guard-service.exe SHA256 matches build: $srcHash"
    $newBinaryInstalled = $true
    Start-GuardService

    $startedAt = Get-Date
    Start-Sleep -Seconds 120
    $afterLines = if (Test-Path -LiteralPath $logPath) { [IO.File]::ReadAllLines($logPath) } else { @() }
    if ($afterLines.Length -lt $oldLogLineCount) { throw 'Service log was truncated during the live check.' }
    $newLines = @($afterLines | Select-Object -Skip $oldLogLineCount)
    if (-not ($newLines | Where-Object { $_ -match 'RadialGuard service RUNNING' })) {
        throw 'No service startup line was appended; the idle log measurement is inconclusive.'
    }
    $probeLines = @($newLines | Where-Object { $_ -match 'TELEMETRY ICMP_PROBE' })
    $afterStatus = (& $cliBinary status 2>&1 | Out-String)
    if ($LASTEXITCODE -ne 0) { throw 'Could not read Guard status after the live check.' }
    if ($afterStatus -match 'active\s*:\s*True' -or $afterStatus -match 'rollback_pending\s*:\s*True') {
        throw 'Guard became active or rollback-pending during the idle check.'
    }

    @(
        'P2 idle telemetry live check',
        "Start time: $($startedAt.ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ssZ'))",
        'Duration seconds: 120',
        "ICMP probe log lines: $($probeLines.Count)",
        'Expected ICMP probe log lines: 0',
        "Result: $(if ($probeLines.Count -eq 0) { 'PASS' } else { 'FAIL' })"
    ) | Set-Content -LiteralPath $evidencePath -Encoding UTF8
    if ($probeLines.Count -ne 0) { throw 'ICMP probes were recorded while the service was idle.' }
}
finally {
    if ($newBinaryInstalled -and $backupCreated) {
        if ((Get-ServiceState) -ne 1) {
            try { Stop-GuardService } catch { Write-Warning "Restore stop failed: $($_.Exception.Message)" }
        }
        Copy-Item -LiteralPath $backupPath -Destination $serviceBinary -Force
    }
    if ($wasRunning) {
        try { Start-GuardService } catch { Write-Warning "Restore start failed: $($_.Exception.Message)" }
    } else {
        try { Stop-GuardService } catch { Write-Warning "Restore stop failed: $($_.Exception.Message)" }
    }
    if (Test-Path -LiteralPath $backupPath) { Remove-Item -LiteralPath $backupPath -Force }
}

Write-Output "Evidence: $evidencePath"
if ($probeLines.Count -ne 0) { exit 1 }
