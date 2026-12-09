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
    [string]$UserSid
)
$ErrorActionPreference = 'Stop'

$svcName    = 'RadialGuard'
$installDir = Join-Path $env:ProgramFiles 'RadialGuard'
$dataDir    = Join-Path $env:ProgramData  'RadialGuard'
$svcSrc     = Join-Path $SourceDir 'guard-service.exe'
$cliSrc     = Join-Path $SourceDir 'guard-cli.exe'
$agentSrc   = Join-Path $SourceDir 'guard-agent.exe'
$uiSrc      = Join-Path $SourceDir 'launcher-ui.exe'
$agentExe   = Join-Path $installDir 'guard-agent.exe'

if (-not (Test-Path $svcSrc)) { throw "Missing $svcSrc (build with: cargo build --workspace --release)" }
if (-not (Test-Path $cliSrc)) { throw "Missing $cliSrc (build with: cargo build --workspace --release)" }
if (-not (Test-Path $agentSrc)) { throw "Missing $agentSrc; RadialGuard requires its interactive agent." }

function Resolve-AllowedUserSid {
    if (-not [string]::IsNullOrWhiteSpace($UserSid)) {
        try { return ([System.Security.Principal.SecurityIdentifier]::new($UserSid)).Value }
        catch { throw "Invalid -UserSid '$UserSid': $($_.Exception.Message)" }
    }

    try {
        $csUser = (Get-CimInstance Win32_ComputerSystem -ErrorAction Stop).UserName
        if ($csUser) {
            $nt = [System.Security.Principal.NTAccount]::new($csUser)
            return $nt.Translate([System.Security.Principal.SecurityIdentifier]).Value
        }
    } catch {
        throw "Could not resolve the interactive desktop user SID. Re-run install.ps1 with -UserSid '<user SID>'."
    }
    throw "No interactive desktop user was found. Re-run install.ps1 with -UserSid '<user SID>'."
}

function Stop-InstalledAgent {
    $expectedPath = [System.IO.Path]::GetFullPath($agentExe)
    $matches = @(Get-CimInstance Win32_Process -Filter "Name = 'guard-agent.exe'" -ErrorAction Stop |
        Where-Object { $_.ExecutablePath -and ([System.IO.Path]::GetFullPath($_.ExecutablePath) -ieq $expectedPath) })
    foreach ($processInfo in $matches) {
        $current = Get-CimInstance Win32_Process -Filter "ProcessId = $($processInfo.ProcessId)" -ErrorAction Stop
        if ($current -and $current.ExecutablePath -and
            ([System.IO.Path]::GetFullPath($current.ExecutablePath) -ieq $expectedPath)) {
            Stop-Process -Id $processInfo.ProcessId -Force -ErrorAction Stop
        }
    }
    $deadline = (Get-Date).AddSeconds(5)
    do {
        $remaining = @(Get-CimInstance Win32_Process -Filter "Name = 'guard-agent.exe'" -ErrorAction Stop |
            Where-Object { $_.ExecutablePath -and ([System.IO.Path]::GetFullPath($_.ExecutablePath) -ieq $expectedPath) })
        if ($remaining.Count -eq 0) { return ($matches.Count -gt 0) }
        Start-Sleep -Milliseconds 200
    } while ((Get-Date) -lt $deadline)
    throw "Refusing upgrade: installed guard-agent is still running (PID $($remaining[0].ProcessId))."
}

$userSid = Resolve-AllowedUserSid
$existingSvc = Get-Service $svcName -ErrorAction SilentlyContinue
$existingServiceWasRunning = $existingSvc -and $existingSvc.Status -eq 'Running'
$existingAgentWasRunning = $false
trap {
    $failure = $_
    if ($existingServiceWasRunning) {
        try { & sc.exe start $svcName 2>&1 | Out-Null } catch { }
    }
    if ($existingAgentWasRunning -and (Test-Path -LiteralPath $agentExe)) {
        try { Start-Process -FilePath $agentExe -WorkingDirectory $installDir -WindowStyle Hidden } catch { }
    }
    throw $failure
}

# Stop existing installation cleanly before overwriting binaries
$existingCli = Join-Path $installDir 'guard-cli.exe'
$existingAgentWasRunning = Stop-InstalledAgent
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

# Copy binaries into Program Files
New-Item -ItemType Directory -Force -Path $installDir | Out-Null
Copy-Item $svcSrc (Join-Path $installDir 'guard-service.exe') -Force
Copy-Item $cliSrc (Join-Path $installDir 'guard-cli.exe') -Force
Copy-Item $agentSrc $agentExe -Force
$uiInstalled = $false
if (Test-Path $uiSrc) {
    Copy-Item $uiSrc (Join-Path $installDir 'launcher-ui.exe') -Force
    $uiInstalled = $true
}

# Create %ProgramData%\RadialGuard with admin/SYSTEM-only write ACL
New-Item -ItemType Directory -Force -Path $dataDir | Out-Null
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

$cfgObj = @{
    allowed_user_sid = $userSid
    install_dir      = $installDir
}
$cfgJson = $cfgObj | ConvertTo-Json -Depth 3
[System.IO.File]::WriteAllText((Join-Path $dataDir 'config.json'), $cfgJson, [System.Text.UTF8Encoding]::new($false))

# Register the agent for this user's logon. Never write into the elevated installer's HKCU.
$runKey = "Registry::HKEY_USERS\$userSid\Software\Microsoft\Windows\CurrentVersion\Run"
if (-not (Test-Path -LiteralPath "Registry::HKEY_USERS\$userSid")) {
    throw "The selected user's registry hive is not loaded. Sign in as that user or provide a loaded user's -UserSid."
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
$binPath = "`"$(Join-Path $installDir 'guard-service.exe')`""
if (-not $existingSvc) {
    $out = sc.exe create $svcName binPath= $binPath start= delayed-auto DisplayName= "Radial Guard Service" 2>&1
    if ($LASTEXITCODE -ne 0) { throw "sc create failed: $out" }
} else {
    $out = sc.exe config $svcName binPath= $binPath start= delayed-auto DisplayName= "Radial Guard Service" 2>&1
    if ($LASTEXITCODE -ne 0) { throw "sc config failed: $out" }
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
Start-Process -FilePath $agentExe -WorkingDirectory $installDir -WindowStyle Hidden
Write-Host "Installed $svcName -> Status=$($svc.Status)"
Write-Host "InstallDir : $installDir"
Write-Host "DataDir    : $dataDir (write access: SYSTEM/Administrators only)"
Write-Host "AllowedSID : $userSid"
