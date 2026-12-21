#Requires -RunAsAdministrator
<#
.SYNOPSIS  Uninstalls RadialGuard service and binaries after restoring active Guard state.
#>
param(
    [switch]$PurgeData
)
$ErrorActionPreference = 'Stop'

$svcName    = 'RadialGuard'
$installDir = Join-Path $env:ProgramFiles 'RadialGuard'
$dataDir    = Join-Path $env:ProgramData  'RadialGuard'
$cliExe     = Join-Path $installDir 'guard-cli.exe'
$agentExe   = Join-Path $installDir 'guard-agent.exe'
$journalPath = Join-Path $dataDir 'journal.json'

function Get-InstalledAgentProcesses {
    $expectedPath = [System.IO.Path]::GetFullPath($agentExe)
    $matches = [System.Collections.Generic.List[object]]::new()
    foreach ($processInfo in @(Get-CimInstance Win32_Process -Filter "Name = 'guard-agent.exe'" -ErrorAction Stop)) {
        if (-not $processInfo.ExecutablePath) {
            throw "Cannot verify the image path for guard-agent PID $($processInfo.ProcessId); refusing to remove installed files."
        }
        $actualPath = [System.IO.Path]::GetFullPath($processInfo.ExecutablePath)
        if ($actualPath -ieq $expectedPath) { $matches.Add($processInfo) }
    }
    return $matches.ToArray()
}

function Stop-InstalledAgent {
    foreach ($processInfo in @(Get-InstalledAgentProcesses)) {
        $current = Get-CimInstance Win32_Process -Filter "ProcessId = $($processInfo.ProcessId)" -ErrorAction Stop
        if ($current -and $current.ExecutablePath -and
            ([System.IO.Path]::GetFullPath($current.ExecutablePath) -ieq [System.IO.Path]::GetFullPath($agentExe))) {
            Stop-Process -Id $processInfo.ProcessId -Force -ErrorAction Stop
        }
    }

    $deadline = (Get-Date).AddSeconds(5)
    do {
        $remaining = @(Get-InstalledAgentProcesses)
        if ($remaining.Count -eq 0) { return }
        Start-Sleep -Milliseconds 200
    } while ((Get-Date) -lt $deadline)

    throw "Refusing uninstall: installed guard-agent is still running (PID $($remaining[0].ProcessId))."
}

function Assert-NoJournal {
    if (Test-Path -LiteralPath $journalPath) {
        throw "Refusing uninstall: rollback journal remains at $journalPath; preserve service and data until recovery completes."
    }
}

# BUG-128/129: resolve the configured user SID best-effort FIRST (a
# corrupt/missing config must not wedge uninstall after the service
# is gone); fall back to the interactive user, else skip hive cleanup.
$allowedSid = $null
$cfgPath = Join-Path $dataDir 'config.json'
if (Test-Path -LiteralPath $cfgPath) {
    try {
        $installedConfig = Get-Content -LiteralPath $cfgPath -Raw | ConvertFrom-Json -ErrorAction Stop
        $allowedSid = [System.Security.Principal.SecurityIdentifier]::new([string]$installedConfig.allowed_user_sid).Value
    } catch {
        Write-Warning "Could not parse $cfgPath ($($_.Exception.Message)); falling back to the interactive user for registry cleanup."
    }
}
if (-not $allowedSid) {
    try {
        $csUser = (Get-CimInstance Win32_ComputerSystem -ErrorAction Stop).UserName
        if ($csUser) {
            $allowedSid = ([System.Security.Principal.NTAccount]::new($csUser)).Translate([System.Security.Principal.SecurityIdentifier]).Value
        }
    } catch {
        Write-Warning "Could not resolve interactive user SID; per-user registry cleanup will be skipped."
    }
}

function Stop-InstalledUi {
    $expectedPath = [System.IO.Path]::GetFullPath((Join-Path $installDir 'launcher-ui.exe'))
    foreach ($processInfo in @(Get-CimInstance Win32_Process -Filter "Name = 'launcher-ui.exe'" -ErrorAction Stop)) {
        if ($processInfo.ExecutablePath -and
            ([System.IO.Path]::GetFullPath($processInfo.ExecutablePath) -ieq $expectedPath)) {
            try { Stop-Process -Id $processInfo.ProcessId -Force -ErrorAction Stop } catch {
                Write-Warning "Could not stop launcher-ui PID $($processInfo.ProcessId): $($_.Exception.Message)"
            }
        }
    }
}

# BUG-128: roll back via the service FIRST. The agent is stopped only
# after every refusal gate has passed, so a refused uninstall leaves
# a working agent (it supplies the audio/foreground exclusions).
$svc = Get-Service -Name $svcName -ErrorAction SilentlyContinue
if ($svc -and $svc.Status -eq 'Running') {
    if (-not (Test-Path -LiteralPath $cliExe)) {
        throw "Refusing uninstall: $cliExe is missing, so active Guard state cannot be rolled back safely."
    }
    Write-Host 'Rolling back any active Guard changes...'
    & $cliExe off
    if ($LASTEXITCODE -ne 0) {
        throw "Refusing uninstall: guard-cli off failed with exit code $LASTEXITCODE; preserving service and data."
    }
}

Assert-NoJournal

Stop-InstalledAgent
Stop-InstalledUi

if ($svc) {
    $currentService = Get-Service -Name $svcName -ErrorAction Stop
    if ($currentService.Status -ne 'Stopped') {
        $stopOutput = & sc.exe stop $svcName 2>&1
        $stopExitCode = $LASTEXITCODE
        $deadline = (Get-Date).AddSeconds(8)
        do {
            Start-Sleep -Milliseconds 300
            $currentService = Get-Service -Name $svcName -ErrorAction Stop
            if ($currentService.Status -eq 'Stopped') { break }
        } while ((Get-Date) -lt $deadline)

        if ($currentService.Status -ne 'Stopped') {
            throw "Refusing uninstall: RadialGuard did not stop (Status=$($currentService.Status), sc exit=$stopExitCode, output=$stopOutput)."
        }
    }

    Assert-NoJournal
    # P-05 rollback: undo optional -HardenService sidtype/privs before deletion.
    & sc.exe sidtype $svcName unrestricted 2>&1 | Out-Null
    $deleteOutput = & sc.exe delete $svcName 2>&1
    if ($LASTEXITCODE -ne 0) {
        throw "Failed to delete RadialGuard service (exit=$LASTEXITCODE): $deleteOutput"
    }
    Write-Host "Service deleted: $deleteOutput"
} else {
    Write-Host "Service $svcName not installed."
}

Assert-NoJournal

# Per-user registry cleanup: best-effort warnings, never a wedge
# (the service is already deleted at this point â€” BUG-129).
if ($allowedSid) {
    try {
        $runKey = "Registry::HKEY_USERS\$allowedSid\Software\Microsoft\Windows\CurrentVersion\Run"
        if (Test-Path -LiteralPath $runKey) {
            Remove-ItemProperty -LiteralPath $runKey -Name 'RadialGuardAgent' -ErrorAction SilentlyContinue
        }
        foreach ($shellKey in @(
            'Software\Classes\Directory\shell\RadialLauncher',
            'Software\Classes\Directory\Background\shell\RadialLauncher',
            'Software\Classes\lnkfile\shell\RadialLauncher'
        )) {
            $shellKeyPath = "Registry::HKEY_USERS\$allowedSid\$shellKey"
            if (Test-Path -LiteralPath $shellKeyPath) {
                Remove-Item -LiteralPath $shellKeyPath -Recurse -Force -ErrorAction Stop
            }
        }
    } catch {
        Write-Warning "Per-user registry cleanup incomplete: $($_.Exception.Message)"
    }
}

# BUG-129: remove only our known files. Never recursively delete the
# install dir from inside uninstall.ps1 â€” Inno owns unins*.exe and
# the directory itself (deleting it here aborted mid-way on locks
# and made retries silently skip this script).
foreach ($known in @('guard-service.exe', 'guard-cli.exe', 'guard-agent.exe', 'launcher-ui.exe', 'RadialGuard.Install.ps1', 'RadialGuard.Uninstall.ps1')) {
    $knownPath = Join-Path $installDir $known
    if (Test-Path -LiteralPath $knownPath) {
        try {
            Remove-Item -LiteralPath $knownPath -Force -ErrorAction Stop
        } catch {
            Write-Warning "Could not remove $knownPath : $($_.Exception.Message)"
        }
    }
}
try {
    Remove-Item -LiteralPath $installDir -Force -ErrorAction Stop
    Write-Host "Removed $installDir"
} catch {
    Write-Host "Left $installDir in place (not empty or locked; Inno removes registered files)."
}

if ($PurgeData -and (Test-Path -LiteralPath $dataDir)) {
    Assert-NoJournal
    Remove-Item -LiteralPath $dataDir -Recurse -Force -ErrorAction Stop
    Write-Host "Purged $dataDir"
}
