#Requires -RunAsAdministrator
<#
.SYNOPSIS  Installs RadialGuard Windows service and CLI into Program Files.
.DESCRIPTION
  1) Copies guard-service.exe and guard-cli.exe to %ProgramFiles%\RadialGuard.
  2) Creates %ProgramData%\RadialGuard with ACL: SYSTEM/Administrators FullControl, Users ReadOnly.
  3) Records the interactive user's SID + install_dir in %ProgramData%\RadialGuard\config.json.
  4) Registers RadialGuard (delayed-auto + failure restart actions) and starts it.
#>
param(
    [string]$SourceDir = (Join-Path (Split-Path -Parent $PSScriptRoot) 'target\release'),
    [string]$UserSid,
    [switch]$HardenService,
    # Optional: preconfigure the Media Proxy base URL for the target user.
    # Leave empty (default) to keep the launcher's Settings value. After
    # deploying proxy/ (Cloudflare Worker), pass the deployed base URL, e.g.
    #   -MediaProxyUrl 'https://radial-launcher-media.<subdomain>.workers.dev'
    # This is a documented placeholder only: the repository ships no live proxy.
    [string]$MediaProxyUrl = ''
)
$ErrorActionPreference = 'Stop'

$svcName    = 'RadialGuard'
$installDir = Join-Path $env:ProgramFiles 'RadialGuard'
$dataDir    = Join-Path $env:ProgramData  'RadialGuard'
$svcSrc     = Join-Path $SourceDir 'guard-service.exe'
$cliSrc     = Join-Path $SourceDir 'guard-cli.exe'
$agentSrc   = Join-Path $SourceDir 'guard-agent.exe'
$uiSrc      = Join-Path $SourceDir 'launcher-ui.exe'
$helperSrc  = Join-Path $SourceDir 'lower-ping-helper.exe'
$wintunSrc  = Join-Path $SourceDir 'wintun.dll'
$agentExe   = Join-Path $installDir 'guard-agent.exe'

if (-not (Test-Path $svcSrc)) { throw "Missing $svcSrc (build with: cargo build --workspace --release)" }
if (-not (Test-Path $cliSrc)) { throw "Missing $cliSrc (build with: cargo build --workspace --release)" }
if (-not (Test-Path $agentSrc)) { throw "Missing $agentSrc; RadialGuard requires its interactive agent." }

function Assert-InteractiveUserSid([string]$sid) {
    # BUG-127: well-known service/system SIDs are format-valid but are
    # never the interactive desktop user the pipe ACL must name.
    if ($sid -in @('S-1-5-18', 'S-1-5-19', 'S-1-5-20', 'S-1-5-7', 'S-1-5-8', 'S-1-5-11', 'S-1-5-3')) {
        throw "Refusing to configure pipe ACL for well-known SID '$sid'; provide the interactive user's SID with -UserSid."
    }
    return $sid
}

function Resolve-AllowedUserSid {
    if (-not [string]::IsNullOrWhiteSpace($UserSid)) {
        try { return Assert-InteractiveUserSid ([System.Security.Principal.SecurityIdentifier]::new($UserSid)).Value }
        catch { throw "Invalid -UserSid '$UserSid': $($_.Exception.Message)" }
    }

    try {
        $csUser = (Get-CimInstance Win32_ComputerSystem -ErrorAction Stop).UserName
        if ($csUser) {
            $nt = [System.Security.Principal.NTAccount]::new($csUser)
            return Assert-InteractiveUserSid $nt.Translate([System.Security.Principal.SecurityIdentifier]).Value
        }
    } catch {
        throw "Could not resolve the interactive desktop user SID. Re-run install.ps1 with -UserSid '<user SID>'."
    }
    throw "No interactive desktop user was found. Re-run install.ps1 with -UserSid '<user SID>'."
}

# BUG-137: start the agent in the interactive session via the shell
# (not from the elevated installer token, which would run it in the
# wrong account/session and squat the agent pipe for the real user).
function Start-AgentForInteractiveUser {
    try {
        $shell = New-Object -ComObject Shell.Application
        $shell.ShellExecute($agentExe, '', $installDir, 'open', 0)
    } catch {
        Write-Warning "Could not start guard-agent in the interactive session ($($_.Exception.Message)); it will start at next logon via the Run key."
    }
}

# BUG-138: raw argument string for sc.exe — PS 5.1 native re-quoting of
# embedded quotes in binPath is fragile; ProcessStartInfo is exact.
function Invoke-Sc([string]$Arguments) {
    $psi = [System.Diagnostics.ProcessStartInfo]::new()
    $psi.FileName = Join-Path $env:SystemRoot 'System32\sc.exe'
    $psi.Arguments = $Arguments
    $psi.UseShellExecute = $false
    $psi.RedirectStandardOutput = $true
    $psi.RedirectStandardError = $true
    $proc = [System.Diagnostics.Process]::Start($psi)
    $out = $proc.StandardOutput.ReadToEnd()
    $proc.WaitForExit()
    return @{ ExitCode = $proc.ExitCode; Output = $out }
}

# Stops every process with this image name, not just the installed path:
# a stray dist\stage agent holds Local\RadialGuardAgentMutex and blocks the
# installed agent, and a running launcher-ui locks its binary and its
# single-instance mutex against the freshly installed app.
function Stop-RunningProcesses([string]$name) {
    $matches = @(Get-CimInstance Win32_Process -Filter "Name = '$name'" -ErrorAction Stop)
    foreach ($processInfo in $matches) {
        Stop-Process -Id $processInfo.ProcessId -Force -ErrorAction SilentlyContinue
    }
    $deadline = (Get-Date).AddSeconds(5)
    do {
        $remaining = @(Get-CimInstance Win32_Process -Filter "Name = '$name'" -ErrorAction Stop)
        if ($remaining.Count -eq 0) { return ($matches.Count -gt 0) }
        Start-Sleep -Milliseconds 200
    } while ((Get-Date) -lt $deadline)
    throw "Refusing upgrade: $name is still running (PID $($remaining[0].ProcessId))."
}

$userSid = Resolve-AllowedUserSid
$existingSvc = Get-Service $svcName -ErrorAction SilentlyContinue
$existingServiceWasRunning = $existingSvc -and $existingSvc.Status -eq 'Running'
$existingAgentWasRunning = $false
# BUG-127: only auto-restart on failure when no binary replacement has
# begun (old binaries intact); mid-replacement failures stay stopped
# with the journal intact for the next startup recovery.
$script:moveStarted = $false
trap {
    $failure = $_
    if ($existingServiceWasRunning -and -not $script:moveStarted) {
        try { & sc.exe start $svcName 2>&1 | Out-Null } catch { }
    }
    if ($existingAgentWasRunning -and -not $script:moveStarted -and (Test-Path -LiteralPath $agentExe)) {
        try { Start-AgentForInteractiveUser } catch { }
    }
    throw $failure
}

# Stop existing installation cleanly before overwriting binaries
$existingCli = Join-Path $installDir 'guard-cli.exe'
$existingAgentWasRunning = Stop-RunningProcesses 'guard-agent.exe'
[void](Stop-RunningProcesses 'launcher-ui.exe')
if ($existingSvc) {
    if ($existingSvc.Status -eq 'Running' -and (Test-Path $existingCli)) {
        $offOutput = & $existingCli off 2>&1
        $offText = $offOutput -join [Environment]::NewLine
        if ($offText -match '(?i)access denied') { throw "STOP: guard-cli off reported Access denied: $offText" }
        if ($LASTEXITCODE -ne 0) { throw "guard-cli off failed; installation stopped to preserve the current journal: $offText" }
    }
    $stopOutput = & sc.exe stop $svcName 2>&1
    $stopText = $stopOutput -join [Environment]::NewLine
    if ($stopText -match '(?i)access denied') { throw "STOP: sc stop reported Access denied: $stopText" }
    if ($LASTEXITCODE -ne 0 -and (Get-Service $svcName).Status -eq 'Running') {
        throw "sc stop failed; refusing to overwrite a running service: $stopText"
    }
    Start-Sleep 2
    $deadline = (Get-Date).AddSeconds(30)
    do {
        $stopped = Get-Service $svcName
        if ($stopped.Status -eq 'Stopped') { break }
        Start-Sleep -Milliseconds 500
    } while ((Get-Date) -lt $deadline)
    if ($stopped.Status -ne 'Stopped') { throw "RadialGuard did not stop (Status=$($stopped.Status)); refusing to overwrite binaries." }
}

# Copy binaries into Program Files, staged in a sibling temp dir and
# moved into place only after the graceful stop above succeeded, so a
# copy failure never leaves a half-overwritten install (BUG-126/127).
New-Item -ItemType Directory -Force -Path $installDir | Out-Null
$stageDir = Join-Path $installDir (".staging-" + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Force -Path $stageDir | Out-Null
try {
    Copy-Item $svcSrc (Join-Path $stageDir 'guard-service.exe') -Force
    Copy-Item $cliSrc (Join-Path $stageDir 'guard-cli.exe') -Force
    Copy-Item $agentSrc (Join-Path $stageDir 'guard-agent.exe') -Force
    $uiInstalled = Test-Path $uiSrc
    if ($uiInstalled) {
        Copy-Item $uiSrc (Join-Path $stageDir 'launcher-ui.exe') -Force
    }
    if (Test-Path $helperSrc) { Copy-Item $helperSrc (Join-Path $stageDir 'lower-ping-helper.exe') -Force }
    if (Test-Path $wintunSrc) { Copy-Item $wintunSrc (Join-Path $stageDir 'wintun.dll') -Force }
    $script:moveStarted = $true
    foreach ($bin in @('guard-service.exe', 'guard-cli.exe', 'guard-agent.exe', 'launcher-ui.exe', 'lower-ping-helper.exe', 'wintun.dll')) {
        $staged = Join-Path $stageDir $bin
        if (Test-Path -LiteralPath $staged) {
            Move-Item -LiteralPath $staged -Destination (Join-Path $installDir $bin) -Force
        }
    }
} finally {
    if (Test-Path -LiteralPath $stageDir) {
        Remove-Item -LiteralPath $stageDir -Recurse -Force -ErrorAction SilentlyContinue
    }
}
# Harden the install dir itself (BUG-130): SYSTEM/Admins full, Users read.
try {
    $installAcl = Get-Acl $installDir
    $installAcl.SetAccessRuleProtection($true, $false)
    $inheritNp = [System.Security.AccessControl.InheritanceFlags]'ContainerInherit,ObjectInherit'
    $propNp = [System.Security.AccessControl.PropagationFlags]::None
    $allowNp = [System.Security.AccessControl.AccessControlType]::Allow
    foreach ($rule in @(
        [System.Security.AccessControl.FileSystemAccessRule]::new('NT AUTHORITY\SYSTEM', 'FullControl', $inheritNp, $propNp, $allowNp),
        [System.Security.AccessControl.FileSystemAccessRule]::new('BUILTIN\Administrators', 'FullControl', $inheritNp, $propNp, $allowNp),
        [System.Security.AccessControl.FileSystemAccessRule]::new('BUILTIN\Users', 'ReadAndExecute', $inheritNp, $propNp, $allowNp)
    )) { $installAcl.SetAccessRule($rule) }
    Set-Acl -Path $installDir -AclObject $installAcl
} catch {
    Write-Warning "Could not harden install directory ACL on ${installDir}: $($_.Exception.Message)"
}

# Create %ProgramData%\RadialGuard with admin/SYSTEM-only write ACL
New-Item -ItemType Directory -Force -Path $dataDir | Out-Null
# BUG-130: refuse a pre-planted reparse point at the data root.
if ((Get-Item -LiteralPath $dataDir -Force).LinkType) {
    throw "Refusing install: $dataDir is a reparse point; remove it and retry."
}
$acl = Get-Acl $dataDir
$acl.SetAccessRuleProtection($true, $false) # disable inheritance, drop inherited rules
$inherit = [System.Security.AccessControl.InheritanceFlags]'ContainerInherit,ObjectInherit'
$prop    = [System.Security.AccessControl.PropagationFlags]::None
$allow   = [System.Security.AccessControl.AccessControlType]::Allow

foreach ($rule in @(
    [System.Security.AccessControl.FileSystemAccessRule]::new('NT AUTHORITY\SYSTEM', 'FullControl', $inherit, $prop, $allow),
    [System.Security.AccessControl.FileSystemAccessRule]::new('BUILTIN\Administrators', 'FullControl', $inherit, $prop, $allow),
    [System.Security.AccessControl.FileSystemAccessRule]::new('BUILTIN\Users', 'ReadAndExecute', $inherit, $prop, $allow)
)) {
    $acl.SetAccessRule($rule)
}
$acl.SetOwner([System.Security.Principal.SecurityIdentifier]::new('S-1-5-18'))
Set-Acl -Path $dataDir -AclObject $acl
$ownerSid = (Get-Acl $dataDir).GetOwner([System.Security.Principal.SecurityIdentifier]).Value
if ($ownerSid -ne 'S-1-5-18') { throw "Failed to set $dataDir owner to SYSTEM (owner=$ownerSid)" }

# BUG-130: re-harden pre-existing known files (a previous install's or
# a planted file's ACLs must not survive into the trusted set), and
# refuse reparse points on them.
foreach ($known in @('config.json', 'catalog.json', 'profiles.json', 'profiles.json.bak', 'journal.json', 'journal.json.bak', 'tuning_gate.json', 'adaptive_memory.json', 'adaptive_baseline.json')) {
    $knownPath = Join-Path $dataDir $known
    if (Test-Path -LiteralPath $knownPath) {
        if ((Get-Item -LiteralPath $knownPath -Force).LinkType) {
            throw "Refusing install: $knownPath is a reparse point; remove it and retry."
        }
        $fileAcl = Get-Acl $knownPath
        $fileAcl.SetAccessRuleProtection($true, $false)
        foreach ($rule in @(
            [System.Security.AccessControl.FileSystemAccessRule]::new('NT AUTHORITY\SYSTEM', 'FullControl', $allow),
            [System.Security.AccessControl.FileSystemAccessRule]::new('BUILTIN\Administrators', 'FullControl', $allow)
        )) { $fileAcl.SetAccessRule($rule) }
        Set-Acl -Path $knownPath -AclObject $fileAcl
    }
}

# Register the agent for this user's logon. Never write into the elevated installer's HKCU.
$runKey = "Registry::HKEY_USERS\$userSid\Software\Microsoft\Windows\CurrentVersion\Run"
if (-not (Test-Path -LiteralPath "Registry::HKEY_USERS\$userSid")) {
    throw "The selected user's registry hive is not loaded. Sign in as that user or provide a loaded user's -UserSid."
}

# BUG-127: config.json is written only AFTER the target hive validated.
$cfgObj = @{
    allowed_user_sid = $userSid
    install_dir      = $installDir
}
$cfgJson = $cfgObj | ConvertTo-Json -Depth 3
[System.IO.File]::WriteAllText((Join-Path $dataDir 'config.json'), $cfgJson, [System.Text.UTF8Encoding]::new($false))

# Optional Media Proxy URL placeholder: when the owner passes -MediaProxyUrl,
# merge MediaProxyUrl into the target user's settings.json without touching
# other fields. Empty (default) = no change. Never runs for the elevated
# installer's own profile; resolves the user's profile from their SID.
if (-not [string]::IsNullOrWhiteSpace($MediaProxyUrl)) {
    $proxyUrl = $MediaProxyUrl.Trim()
    if (-not ($proxyUrl -match '^https?://[^\s]+$')) {
        throw "Invalid -MediaProxyUrl '$MediaProxyUrl': expected an http(s) URL without spaces."
    }
    $profilePath = $null
    $profileKey = "Registry::HKEY_LOCAL_MACHINE\SOFTWARE\Microsoft\Windows NT\CurrentVersion\ProfileList\$userSid"
    if (Test-Path -LiteralPath $profileKey) {
        $profilePath = (Get-ItemProperty -LiteralPath $profileKey -Name ProfileImagePath -ErrorAction SilentlyContinue).ProfileImagePath
    }
    if (-not $profilePath -or -not (Test-Path -LiteralPath $profilePath)) {
        Write-Warning "Could not resolve the profile directory for $userSid; MediaProxyUrl was not written. Set it in the launcher's Settings instead."
    } else {
        $userDataDir = Join-Path $profilePath 'AppData\Roaming\RadialLauncher'
        $settingsFile = Join-Path $userDataDir 'settings.json'
        New-Item -ItemType Directory -Force -Path $userDataDir | Out-Null
        $settingsObj = @{}
        if (Test-Path -LiteralPath $settingsFile) {
            try {
                $parsed = Get-Content -LiteralPath $settingsFile -Raw | ConvertFrom-Json
                if ($parsed) {
                    foreach ($prop in $parsed.PSObject.Properties) { $settingsObj[$prop.Name] = $prop.Value }
                }
            } catch {
                Write-Warning "Existing settings.json could not be parsed; MediaProxyUrl was not written. Set it in the launcher's Settings instead."
                $settingsObj = $null
            }
        }
        if ($null -ne $settingsObj) {
            $settingsObj['MediaProxyUrl'] = $proxyUrl
            $settingsJson = $settingsObj | ConvertTo-Json -Depth 8
            [System.IO.File]::WriteAllText($settingsFile, $settingsJson, [System.Text.UTF8Encoding]::new($false))
            Write-Host "MediaProxyUrl preconfigured for $userSid in $settingsFile"
        }
    }
}
New-Item -Path $runKey -Force | Out-Null
$agentCommand = '"' + $agentExe + '"'
New-ItemProperty -Path $runKey -Name 'RadialGuardAgent' -Value $agentCommand -PropertyType String -Force | Out-Null

# Explorer "Open Radial Menu" entries for the same user (same values as
# launcher-ui --install). Written under HKEY_USERS\<sid>, never the
# elevated installer's HKCU.
if ($uiInstalled) {
    $uiExe = Join-Path $installDir 'launcher-ui.exe'
    foreach ($entry in @(
        @{ Key = 'Software\Classes\Directory\shell\RadialLauncher';          Arg = '%1' },
        @{ Key = 'Software\Classes\Directory\Background\shell\RadialLauncher'; Arg = '%V' },
        @{ Key = 'Software\Classes\lnkfile\shell\RadialLauncher';              Arg = '%1' }
    )) {
        $shellKeyPath = "Registry::HKEY_USERS\$userSid\$($entry.Key)"
        New-Item -Path $shellKeyPath -Force | Out-Null
        Set-ItemProperty -LiteralPath $shellKeyPath -Name '(default)' -Value 'Open Radial Menu' -Force
        Set-ItemProperty -LiteralPath $shellKeyPath -Name 'Icon' -Value $uiExe -Force
        $commandKeyPath = "$shellKeyPath\command"
        New-Item -Path $commandKeyPath -Force | Out-Null
        $openCommand = '"{0}" "--open" "{1}"' -f $uiExe, $entry.Arg
        Set-ItemProperty -LiteralPath $commandKeyPath -Name '(default)' -Value $openCommand -Force
    }
}

# Register and start service (delayed-auto + failure restart actions)
$binPathQuoted = '"' + (Join-Path $installDir 'guard-service.exe') + '"'
if (-not $existingSvc) {
    $scResult = Invoke-Sc "create $svcName binPath= $binPathQuoted start= delayed-auto DisplayName= `"Radial Guard Service`""
    if ($scResult.ExitCode -ne 0) { throw "sc create failed: $($scResult.Output)" }
} else {
    $scResult = Invoke-Sc "config $svcName binPath= $binPathQuoted start= delayed-auto DisplayName= `"Radial Guard Service`""
    if ($scResult.ExitCode -ne 0) { throw "sc config failed: $($scResult.Output)" }
}

# P-05 optional hardening (default off): restrict the service SID type and
# limit the service token to the privileges Guard actually needs. Rollback
# is handled in uninstall.ps1 before the service is deleted.
if ($HardenService) {
    $sidOut = & sc.exe sidtype $svcName restricted 2>&1
    if ($LASTEXITCODE -ne 0) { throw "sc sidtype hardening failed: $sidOut" }
    $privOut = & sc.exe privs $svcName SeChangeNotifyPrivilege/SeDebugPrivilege/SeImpersonatePrivilege 2>&1
    if ($LASTEXITCODE -ne 0) { throw "sc privs hardening failed: $privOut" }
    Write-Host "Service hardened: sidtype=restricted, privs=SeChangeNotifyPrivilege/SeDebugPrivilege/SeImpersonatePrivilege" -ForegroundColor DarkGray
}

$descriptionOut = & sc.exe description $svcName "Pauses or throttles background network hogs while a game is running." 2>&1
if (($descriptionOut -join [Environment]::NewLine) -match '(?i)access denied') { throw "STOP: sc description reported Access denied: $descriptionOut" }
if ($LASTEXITCODE -ne 0) { throw "sc description failed: $descriptionOut" }
# Failure actions: restart after 2s / 2s / 5s (counter resets after 60s)
$failureOut = & sc.exe failure $svcName reset= 60 actions= restart/2000/restart/2000/restart/5000 2>&1
if (($failureOut -join [Environment]::NewLine) -match '(?i)access denied') { throw "STOP: sc failure reported Access denied: $failureOut" }
if ($LASTEXITCODE -ne 0) { throw "sc failure configuration failed: $failureOut" }

$startOut = sc.exe start $svcName 2>&1
if ($LASTEXITCODE -ne 0) { throw "sc start failed: $startOut" }

Start-Sleep 2
$svc = Get-Service $svcName
Start-AgentForInteractiveUser
Write-Host "Installed $svcName -> Status=$($svc.Status)"
Write-Host "InstallDir : $installDir"
Write-Host "DataDir    : $dataDir (write access: SYSTEM/Administrators only)"
Write-Host "AllowedSID : $userSid"
