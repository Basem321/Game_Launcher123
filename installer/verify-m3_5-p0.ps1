#Requires -RunAsAdministrator
# Elevated, reversible P0 check; tray is launched separately as the unelevated user.
param()
$ErrorActionPreference = 'Stop'
$installDir = Join-Path $env:ProgramFiles 'RadialGuard'
$dataDir = Join-Path $env:ProgramData 'RadialGuard'
$serviceName = 'RadialGuard'
$systemServices = @('DoSvc', 'BITS', 'wuauserv', 'UsoSvc')
$restoreServiceNames = @('BITS', 'wuauserv', 'UsoSvc') # DoSvc stays policy-only.
$dataFiles = @('config.json', 'catalog.json', 'profiles.json', 'journal.json', 'journal.json.tmp', 'guard-service.log')
$binaries = @('guard-service.exe', 'guard-cli.exe', 'guard-agent.exe')
$doKeyPath = 'SOFTWARE\Policies\Microsoft\Windows\DeliveryOptimization'
$serviceKeyPath = 'SYSTEM\CurrentControlSet\Services\RadialGuard'
$cli = Join-Path $installDir 'guard-cli.exe'; $agent = Join-Path $installDir 'guard-agent.exe'
$testJobName = 'RadialGuardM35_' + [guid]::NewGuid().ToString('N')
$downloadPath = Join-Path $env:TEMP ($testJobName + '.bin')
function Get-ServiceOriginal([string]$name) {
    $service = Get-CimInstance Win32_Service -Filter "Name='$name'" -ErrorAction Stop
    if (-not $service) { throw "Required service is absent: $name" }
    $key = [Microsoft.Win32.Registry]::LocalMachine.OpenSubKey("SYSTEM\CurrentControlSet\Services\$name")
    if (-not $key) { throw "Service registry key is absent: $name" }
    try {
        $names = @($key.GetValueNames())
        return [pscustomobject]@{ Name = $name; State = $service.State; Start = [int]$key.GetValue('Start'); DelayedExists = $names -contains 'DelayedAutoStart'; Delayed = if ($names -contains 'DelayedAutoStart') { [int]$key.GetValue('DelayedAutoStart') } else { $null } }
    } finally { $key.Dispose() }
}
function Get-DoValueOriginal([string]$name) {
    $key = [Microsoft.Win32.Registry]::LocalMachine.OpenSubKey($doKeyPath)
    if (-not $key) { return [pscustomobject]@{ Name = $name; KeyExists = $false; Exists = $false; Kind = $null; Value = $null } }
    try {
        $names = @($key.GetValueNames())
        if ($names -notcontains $name) {
            return [pscustomobject]@{ Name = $name; KeyExists = $true; Exists = $false; Kind = $null; Value = $null }
        }
        return [pscustomobject]@{
            Name = $name
            KeyExists = $true
            Exists = $true
            Kind = $key.GetValueKind($name).ToString()
            Value = $key.GetValue($name, $null, [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames)
        }
    } finally { $key.Dispose() }
}
function Restore-Step([string]$label, [scriptblock]$action) {
    try { & $action; Write-Host "RESTORE OK: $label" }
    catch {
        $script:restoreErrors.Add("$label : $($_.Exception.Message)")
        Write-Host "RESTORE FAILED: $label : $($_.Exception.Message)"
    }
}
function Invoke-GuardCli([string[]]$arguments) {
    $previousErrorActionPreference = $ErrorActionPreference
    try { $ErrorActionPreference = 'Continue'; $output = & $cli @arguments 2>&1; $code = $LASTEXITCODE }
    finally { $ErrorActionPreference = $previousErrorActionPreference }
    $text = $output -join [Environment]::NewLine
    if ($text -match '(?i)access denied') { throw "STOP: guard-cli reported Access denied: $text" }
    return [pscustomobject]@{ ExitCode = $code; Text = $text }
}
if (Get-Process -Name 'guard-agent' -ErrorAction SilentlyContinue) {
    throw 'Close the existing Radial Guard tray agent before running; no system changes were made.'
}
if (-not (Get-Service $serviceName -ErrorAction SilentlyContinue)) { throw 'RadialGuard must already be installed.' }
if (Test-Path -LiteralPath (Join-Path $dataDir 'journal.json')) {
    throw 'An existing journal is present; review it before testing. No system changes were made.'
}
foreach ($name in $binaries) {
    if (-not (Test-Path -LiteralPath (Join-Path $installDir $name))) { throw "Installed binary missing: $name" }
}
$backupRoot = Join-Path $env:TEMP ('RadialGuard-M35-P0-' + [guid]::NewGuid().ToString('N'))
$backupBin = Join-Path $backupRoot 'bin'; $backupData = Join-Path $backupRoot 'data'
$transcript = Join-Path $env:TEMP ('RadialGuard-M35-P0-' + (Get-Date -Format 'yyyyMMdd-HHmmss') + '.log')
$snapshotReady = $false; $restoreErrors = [System.Collections.Generic.List[string]]::new()
New-Item -ItemType Directory -Path $backupBin, $backupData -Force | Out-Null
Start-Transcript -Path $transcript | Out-Null
try {
    $serviceOriginals = @($systemServices | ForEach-Object { Get-ServiceOriginal $_ })
    $doOriginals = @('DODownloadMode', 'DOMaxUploadBandwidth') | ForEach-Object { Get-DoValueOriginal $_ }
    $guardServiceOriginal = Get-ServiceOriginal $serviceName
    $fileOriginals = @()
    foreach ($name in $binaries) {
        $path = Join-Path $installDir $name
        Copy-Item -LiteralPath $path -Destination (Join-Path $backupBin $name)
        $fileOriginals += [pscustomobject]@{ Name = $name; Sddl = (Get-Acl -LiteralPath $path).Sddl }
    }
    $dataOriginals = @()
    foreach ($name in $dataFiles) {
        $path = Join-Path $dataDir $name
        $exists = Test-Path -LiteralPath $path
        if ($exists) { Copy-Item -LiteralPath $path -Destination (Join-Path $backupData $name) }
        $dataOriginals += [pscustomobject]@{ Name = $name; Exists = $exists; Sddl = if ($exists) { (Get-Acl -LiteralPath $path).Sddl } else { $null } }
    }
    $serviceRegBackup = Join-Path $backupRoot 'RadialGuard-service.reg'
    & reg.exe export "HKLM\$serviceKeyPath" $serviceRegBackup /y | Out-Null
    if ($LASTEXITCODE -ne 0) { throw 'Could not export the current RadialGuard service configuration.' }
    $snapshot = [ordered]@{
        captured_utc = [DateTime]::UtcNow.ToString('o')
        guard_service = $guardServiceOriginal
        services = $serviceOriginals
        delivery_optimization = $doOriginals
        service_key_export = $serviceRegBackup
        programdata_sddl = (Get-Acl -LiteralPath $dataDir).Sddl
        install_sddl = (Get-Acl -LiteralPath $installDir).Sddl
        binaries = $fileOriginals
        data_files = $dataOriginals
    }
    [IO.File]::WriteAllText((Join-Path $backupRoot 'original-state.json'), ($snapshot | ConvertTo-Json -Depth 8), [Text.UTF8Encoding]::new($false))
    Write-Host "ORIGINAL STATE SAVED BEFORE CHANGES: $(Join-Path $backupRoot 'original-state.json')"
    foreach ($svc in $serviceOriginals) {
        Write-Host "ORIGINAL SERVICE $($svc.Name): Start=$($svc.Start) DelayedExists=$($svc.DelayedExists) Delayed=$($svc.Delayed) State=$($svc.State)"
    }
    foreach ($value in $doOriginals) {
        Write-Host "ORIGINAL DO POLICY $($value.Name): KeyExists=$($value.KeyExists) Exists=$($value.Exists) Kind=$($value.Kind) Value=$($value.Value)"
    }
    $snapshotReady = $true
    # Temporary test profile: allowed service targets only; no DoSvc SCM call, app suspend, or app throttle.
    $safeProfiles = [ordered]@{
        profiles = [ordered]@{
            balanced = [ordered]@{
                inherits = $null
                services = @('BITS', 'wuauserv', 'UsoSvc')
                suspend_apps = @()
                throttle_apps = @()
                restore_delay_s = 30
                detect_delay_s = 8
            }
        }
        user_protected = @()
        user_throttles = @()
    }
    [IO.File]::WriteAllText((Join-Path $dataDir 'profiles.json'), ($safeProfiles | ConvertTo-Json -Depth 6), [Text.UTF8Encoding]::new($false))
    Write-Host 'TEMP PROFILE: services=BITS,wuauserv,UsoSvc; suspend_apps=[]; throttle_apps=[]; DO registry policies remain in test scope.'
    & (Join-Path $PSScriptRoot 'verify-m1.ps1') -TestJobName $testJobName -TemporaryDownloadPath $downloadPath
    if ((Get-Service $serviceName).Status -ne 'Running') { throw 'RadialGuard did not return to Running after verify-m1.' }
    if (Test-Path -LiteralPath $downloadPath) { throw 'M1 left its uniquely named temporary download file behind.' }
    $missingService = 'RadialGuard_M35_Missing_' + [guid]::NewGuid().ToString('N')
    if (Get-Service $missingService -ErrorAction SilentlyContinue) { throw 'Synthetic missing service unexpectedly exists.' }
    $journal = [ordered]@{
        schema = 1
        session_id = 'm35-synthetic-unrestorable'
        started_utc = [DateTime]::UtcNow.ToString('yyyy-MM-ddTHH:mm:ssZ')
        profile = 'balanced'
        game = [ordered]@{ pid = 0; exe = 'synthetic-probe.exe' }
        state = 'open'
        changes = @([ordered]@{ type = 'service'; name = $missingService; original_start = 'auto'; was_running = $true })
    }
    [IO.File]::WriteAllText((Join-Path $dataDir 'journal.json'), ($journal | ConvertTo-Json -Depth 6), [Text.UTF8Encoding]::new($false))
    Restart-Service -Name $serviceName -Force
    (Get-Service $serviceName).WaitForStatus('Running', [TimeSpan]::FromSeconds(20))
    $recover = Invoke-GuardCli @('recover')
    Write-Host "RECOVER RETRY EXIT=$($recover.ExitCode) OUTPUT=$($recover.Text)"
    if ($recover.Text -notmatch 'ROLLBACK_PENDING' -or -not (Test-Path -LiteralPath (Join-Path $dataDir 'journal.json'))) {
        throw 'Expected failed recovery to retain the synthetic journal.'
    }
    $status = Invoke-GuardCli @('status')
    Write-Host "GUARD-CLI STATUS: $($status.Text)"
    if ($status.ExitCode -ne 0 -or $status.Text -notmatch '(?i)rollback_pending\s*:\s*true') { throw 'guard-cli status did not report rollback_pending=true.' }
    $newSession = Invoke-GuardCli @('on', '--profile', 'balanced', '--pid', '0', '--exe', 'synthetic-probe.exe')
    Write-Host "NEW SESSION EXIT=$($newSession.ExitCode) OUTPUT=$($newSession.Text)"
    if ($newSession.ExitCode -eq 0 -or $newSession.Text -notmatch 'ROLLBACK_PENDING') { throw 'New session was not rejected while rollback remained pending.' }
    Write-Host "TRAY CHECK: In a separate NON-ELEVATED PowerShell run: & `"$agent`""
    Write-Host 'Confirm the tray icon is the yellow warning icon and its menu says ROLLBACK PENDING; then type AMBER here.'
    if ((Read-Host 'Tray confirmation') -ne 'AMBER') { throw 'Tray amber confirmation was not provided.' }
    $force = Invoke-GuardCli @('recover', '--force-clear')
    Write-Host "FORCE CLEAR EXIT=$($force.ExitCode) OUTPUT=$($force.Text)"
    if ($force.ExitCode -ne 0 -or (Test-Path -LiteralPath (Join-Path $dataDir 'journal.json'))) { throw 'Explicit force-clear did not clear the synthetic journal.' }
    $after = Invoke-GuardCli @('status')
    Write-Host "STATUS AFTER FORCE CLEAR: $($after.Text)"
    if ($after.Text -match '(?i)rollback_pending\s*:\s*true') { throw 'rollback_pending remained true after force-clear.' }
    Write-Host 'Close the tray agent using its Exit Agent menu so the original binary can be restored.'
    if ((Read-Host 'Type CLOSED after exiting the agent') -ne 'CLOSED') { throw 'Tray agent was not confirmed closed.' }
    if (Get-Process -Name 'guard-agent' -ErrorAction SilentlyContinue) { throw 'guard-agent is still running; close it before restoration.' }
    Write-Host 'P0 LIVE PROBE REACHED END; system restoration runs next.'
}
finally {
    if ($snapshotReady) {
        if (Get-Process -Name 'guard-agent' -ErrorAction SilentlyContinue) {
            Write-Host 'The agent is still running; exit it from the tray now to permit binary restoration.'
            [void](Read-Host 'Press Enter after exiting the agent')
        }
        Restore-Step 'temporary M1 BITS job and download file' {
            Import-Module BitsTransfer -ErrorAction Stop
            $jobs = Get-BitsTransfer -Name $testJobName -ErrorAction SilentlyContinue
            if ($jobs) { Remove-BitsTransfer -BitsJob $jobs -ErrorAction Stop }
            if (Test-Path -LiteralPath $downloadPath) { [IO.File]::Delete($downloadPath) }
        }
        Restore-Step 'stop RadialGuard before restoring its executable' { Stop-Service -Name $serviceName -Force -ErrorAction Stop; (Get-Service $serviceName).WaitForStatus('Stopped', [TimeSpan]::FromSeconds(20)) }
        Restore-Step 'ProgramData directory ACL' { $acl = [System.Security.AccessControl.DirectorySecurity]::new(); $acl.SetSecurityDescriptorSddlForm($snapshot.programdata_sddl); Set-Acl -LiteralPath $dataDir -AclObject $acl }
        Restore-Step 'RadialGuard install directory ACL' { $acl = [System.Security.AccessControl.DirectorySecurity]::new(); $acl.SetSecurityDescriptorSddlForm($snapshot.install_sddl); Set-Acl -LiteralPath $installDir -AclObject $acl }
        foreach ($record in $dataOriginals) {
            Restore-Step "ProgramData\$($record.Name)" {
                $path = Join-Path $dataDir $record.Name
                if ($record.Exists) {
                    Copy-Item -LiteralPath (Join-Path $backupData $record.Name) -Destination $path -Force
                    $acl = [System.Security.AccessControl.FileSecurity]::new()
                    $acl.SetSecurityDescriptorSddlForm($record.Sddl)
                    Set-Acl -LiteralPath $path -AclObject $acl
                } elseif (Test-Path -LiteralPath $path) { [IO.File]::Delete($path) }
            }
        }
        foreach ($name in $binaries) {
            $record = $fileOriginals | Where-Object Name -eq $name
            Restore-Step $name {
                if ($name -eq 'guard-agent.exe' -and (Get-Process -Name 'guard-agent' -ErrorAction SilentlyContinue)) {
                    throw 'guard-agent is still running; its original binary was not overwritten.'
                }
                $path = Join-Path $installDir $name
                Copy-Item -LiteralPath (Join-Path $backupBin $name) -Destination $path -Force
                $acl = [System.Security.AccessControl.FileSecurity]::new()
                $acl.SetSecurityDescriptorSddlForm($record.Sddl)
                Set-Acl -LiteralPath $path -AclObject $acl
            }
        }
        Restore-Step 'RadialGuard service registry configuration' { & reg.exe import $serviceRegBackup | Out-Null; if ($LASTEXITCODE -ne 0) { throw 'reg import failed' } }
        Restore-Step 'DeliveryOptimization policy values' {
            $key = [Microsoft.Win32.Registry]::LocalMachine.CreateSubKey($doKeyPath)
            try {
                foreach ($value in $doOriginals) {
                    if ($value.Exists) { $key.SetValue($value.Name, $value.Value, [Microsoft.Win32.RegistryValueKind]$value.Kind) }
                    else { $key.DeleteValue($value.Name, $false) }
                }
                $empty = $key.GetValueNames().Count -eq 0 -and $key.GetSubKeyNames().Count -eq 0
            } finally { $key.Dispose() }
            if (-not ($doOriginals | Where-Object KeyExists | Select-Object -First 1) -and $empty) {
                [Microsoft.Win32.Registry]::LocalMachine.DeleteSubKey($doKeyPath, $false)
            }
        }
        foreach ($svc in $serviceOriginals | Where-Object { $restoreServiceNames -contains $_.Name }) {
            Restore-Step "service $($svc.Name) start type, DelayedAutoStart, and running state" {
                $startName = @{ 0 = 'boot'; 1 = 'system'; 2 = 'auto'; 3 = 'demand'; 4 = 'disabled' }[[int]$svc.Start]
                if (-not $startName) { throw "Unknown original SCM Start value $($svc.Start)" }
                $scOutput = & sc.exe config $svc.Name start= $startName 2>&1
                $scText = $scOutput -join [Environment]::NewLine
                if ($scText -match '(?i)access denied') { throw "Access denied restoring $($svc.Name): $scText" }
                if ($LASTEXITCODE -ne 0) { throw "sc config failed for $($svc.Name)" }
                $key = [Microsoft.Win32.Registry]::LocalMachine.OpenSubKey("SYSTEM\CurrentControlSet\Services\$($svc.Name)", $true)
                try {
                    if ($svc.DelayedExists) { $key.SetValue('DelayedAutoStart', [int]$svc.Delayed, [Microsoft.Win32.RegistryValueKind]::DWord) }
                    else { $key.DeleteValue('DelayedAutoStart', $false) }
                } finally { $key.Dispose() }
                if ($svc.State -eq 'Running') { Start-Service -Name $svc.Name -ErrorAction Stop; (Get-Service $svc.Name).WaitForStatus('Running', [TimeSpan]::FromSeconds(20)) }
                else {
                    Stop-Service -Name $svc.Name -Force -ErrorAction SilentlyContinue
                    (Get-Service $svc.Name).WaitForStatus('Stopped', [TimeSpan]::FromSeconds(20))
                }
            }
        }
        Restore-Step 'RadialGuard original running state' {
            if ($guardServiceOriginal.State -eq 'Running') { Start-Service -Name $serviceName -ErrorAction Stop; (Get-Service $serviceName).WaitForStatus('Running', [TimeSpan]::FromSeconds(20)) }
            else { Stop-Service -Name $serviceName -Force -ErrorAction SilentlyContinue }
    }
    Restore-Step 'verify restored values by live reads' {
            foreach ($name in $systemServices) {
                $actual = Get-ServiceOriginal $name
                $expected = $serviceOriginals | Where-Object Name -eq $name
                if (($actual | ConvertTo-Json -Compress) -ne ($expected | ConvertTo-Json -Compress)) { throw "Service state mismatch after restore: $name" }
            }
            $verifyReg = Join-Path $backupRoot 'RadialGuard-service-verify.reg'; & reg.exe export "HKLM\$serviceKeyPath" $verifyReg /y | Out-Null
            if ($LASTEXITCODE -ne 0 -or (Get-FileHash $verifyReg).Hash -ne (Get-FileHash $serviceRegBackup).Hash) { throw 'RadialGuard service registry differs from its saved export.' }
            foreach ($value in $doOriginals) {
                $actual = Get-DoValueOriginal $value.Name
                if (($actual | ConvertTo-Json -Compress) -ne ($value | ConvertTo-Json -Compress)) { throw "Delivery Optimization policy mismatch after restore: $($value.Name)" }
            }
            foreach ($record in $dataOriginals) {
                $path = Join-Path $dataDir $record.Name
                if ($record.Name -eq 'guard-service.log') {
                    if ($record.Exists) {
                        if (-not (Test-Path -LiteralPath $path)) { throw 'guard-service.log is missing after restore.' }
                        $savedBytes = [IO.File]::ReadAllBytes((Join-Path $backupData $record.Name))
                        $currentBytes = [IO.File]::ReadAllBytes($path)
                        if ($currentBytes.Length -lt $savedBytes.Length -or [Convert]::ToBase64String($currentBytes, 0, $savedBytes.Length) -ne [Convert]::ToBase64String($savedBytes)) { throw 'guard-service.log saved prefix changed.' }
                        if ((Get-Acl $path).Sddl -ne $record.Sddl) { throw 'guard-service.log ACL mismatch.' }
                        Write-Host 'LIVE RESTORE READBACK: guard-service.log original bytes and ACL match; service startup entries were appended.'
                    } else { Write-Host 'LIVE RESTORE READBACK: original guard-service.log was absent; runtime log creation is expected.' }
                    continue
                }
                if ((Test-Path -LiteralPath $path) -ne $record.Exists) { throw "ProgramData file existence mismatch: $($record.Name)" }
                if ($record.Exists -and ((Get-FileHash $path).Hash -ne (Get-FileHash (Join-Path $backupData $record.Name)).Hash -or (Get-Acl $path).Sddl -ne $record.Sddl)) { throw "ProgramData file bytes or ACL mismatch: $($record.Name)" }
            }
            foreach ($record in $fileOriginals) {
                $path = Join-Path $installDir $record.Name
                if ((Get-FileHash $path).Hash -ne (Get-FileHash (Join-Path $backupBin $record.Name)).Hash -or (Get-Acl $path).Sddl -ne $record.Sddl) { throw "Installed binary bytes or ACL mismatch: $($record.Name)" }
            }
            if ((Get-Acl $dataDir).Sddl -ne $snapshot.programdata_sddl -or (Get-Acl $installDir).Sddl -ne $snapshot.install_sddl) { throw 'Installation or ProgramData directory ACL mismatch after restore.' }
            Write-Host 'LIVE RESTORE VERIFICATION PASS: services, DO values, tracked file bytes/ACLs, and directory ACLs match the saved snapshot.'
        }
    }
    try { Stop-Transcript | Out-Null } catch {}
    if ($restoreErrors.Count -eq 0 -and $snapshotReady) {
        $tempRoot = [IO.Path]::GetFullPath($env:TEMP).TrimEnd('\') + '\'
        $resolvedBackup = [IO.Path]::GetFullPath($backupRoot)
        if ($resolvedBackup.StartsWith($tempRoot, [StringComparison]::OrdinalIgnoreCase) -and (Split-Path -Leaf $resolvedBackup).StartsWith('RadialGuard-M35-P0-')) {
            Remove-Item -LiteralPath $resolvedBackup -Recurse -Force
        } else { Write-Host "PRESERVED SNAPSHOT (path verification failed): $resolvedBackup" }
    } elseif ($snapshotReady) {
        Write-Host "RESTORE ERRORS: $($restoreErrors -join ' | ')"
        Write-Host "PRESERVED ORIGINAL SNAPSHOT FOR MANUAL RECOVERY: $backupRoot"
    }
    Write-Host "TRANSCRIPT: $transcript"
}
