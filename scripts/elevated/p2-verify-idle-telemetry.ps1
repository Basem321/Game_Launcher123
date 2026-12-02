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
$backupPath = Join-Path $env:TEMP "radialguard-service-$stamp.backup.exe"
$evidencePath = Join-Path $evidenceDir "P2_idle_telemetry_$stamp.txt"

if (-not (Test-Path -LiteralPath $serviceBinary)) { throw 'Installed service binary is missing.' }
if (-not (Test-Path -LiteralPath $cliBinary)) { throw 'Installed guard-cli binary is missing.' }
$beforeStatus = (& $cliBinary status 2>&1 | Out-String)
if ($LASTEXITCODE -ne 0) { throw 'Could not read Guard status before the live check.' }
if ($beforeStatus -match 'active\s*:\s*True' -or $beforeStatus -match 'rollback_pending\s*:\s*True') {
    throw 'Guard must be inactive with no rollback pending before this check.'
}

$service = Get-Service -Name $serviceName
$wasRunning = $service.Status -eq 'Running'
$oldLogLineCount = if (Test-Path -LiteralPath $logPath) { [IO.File]::ReadAllLines($logPath).Length } else { 0 }
$backupCreated = $false
$newBinaryInstalled = $false
$probeLines = @()
New-Item -ItemType Directory -Path $evidenceDir -Force | Out-Null

try {
    Copy-Item -LiteralPath $serviceBinary -Destination $backupPath
    $backupCreated = $true
    if ($wasRunning) {
        Stop-Service -Name $serviceName
        (Get-Service -Name $serviceName).WaitForStatus('Stopped', [TimeSpan]::FromSeconds(30))
    }
    Copy-Item -LiteralPath $BinaryPath -Destination $serviceBinary -Force
    $newBinaryInstalled = $true
    Start-Service -Name $serviceName
    (Get-Service -Name $serviceName).WaitForStatus('Running', [TimeSpan]::FromSeconds(30))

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
        if ((Get-Service -Name $serviceName).Status -eq 'Running') {
            sc.exe stop $serviceName | Out-Null
            (Get-Service -Name $serviceName).WaitForStatus('Stopped', [TimeSpan]::FromSeconds(30))
        }
        Copy-Item -LiteralPath $backupPath -Destination $serviceBinary -Force
    }
    if ($wasRunning -and (Get-Service -Name $serviceName).Status -ne 'Running') {
        Start-Service -Name $serviceName
        (Get-Service -Name $serviceName).WaitForStatus('Running', [TimeSpan]::FromSeconds(30))
    } elseif (-not $wasRunning -and (Get-Service -Name $serviceName).Status -eq 'Running') {
        Stop-Service -Name $serviceName
        (Get-Service -Name $serviceName).WaitForStatus('Stopped', [TimeSpan]::FromSeconds(30))
    }
    if (Test-Path -LiteralPath $backupPath) { Remove-Item -LiteralPath $backupPath -Force }
}

Write-Output "Evidence: $evidencePath"
if ($probeLines.Count -ne 0) { exit 1 }
