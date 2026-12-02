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
    [string]$SourceDir = (Join-Path (Split-Path -Parent $PSScriptRoot) 'target\release')
)
$ErrorActionPreference = 'Stop'

$svcName    = 'RadialGuard'
$installDir = Join-Path $env:ProgramFiles 'RadialGuard'
$dataDir    = Join-Path $env:ProgramData  'RadialGuard'
$svcSrc     = Join-Path $SourceDir 'guard-service.exe'
$cliSrc     = Join-Path $SourceDir 'guard-cli.exe'
$agentSrc   = Join-Path $SourceDir 'guard-agent.exe'
$uiSrc      = Join-Path $SourceDir 'launcher-ui.exe'

if (-not (Test-Path $svcSrc)) { throw "Missing $svcSrc (build with: cargo build --workspace --release)" }
if (-not (Test-Path $cliSrc)) { throw "Missing $cliSrc (build with: cargo build --workspace --release)" }

# Stop existing installation cleanly before overwriting binaries
$existingCli = Join-Path $installDir 'guard-cli.exe'
$existingSvc = Get-Service $svcName -ErrorAction SilentlyContinue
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
    $stopped = Get-Service $svcName
    if ($stopped.Status -ne 'Stopped') { throw "RadialGuard did not stop (Status=$($stopped.Status)); refusing to overwrite binaries." }
}

# Copy binaries into Program Files
New-Item -ItemType Directory -Force -Path $installDir | Out-Null
Copy-Item $svcSrc (Join-Path $installDir 'guard-service.exe') -Force
Copy-Item $cliSrc (Join-Path $installDir 'guard-cli.exe') -Force
if (Test-Path $agentSrc) {
    Copy-Item $agentSrc (Join-Path $installDir 'guard-agent.exe') -Force
}
if (Test-Path $uiSrc) {
    Copy-Item $uiSrc (Join-Path $installDir 'launcher-ui.exe') -Force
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
Set-Acl -Path $dataDir -AclObject $acl

# Resolve desktop user SID (prefer logged-in interactive console user, fallback to current identity)
$userSid = $null
try {
    $csUser = (Get-CimInstance Win32_ComputerSystem).UserName
    if ($csUser) {
        $nt = New-Object System.Security.Principal.NTAccount($csUser)
        $userSid = $nt.Translate([System.Security.Principal.SecurityIdentifier]).Value
    }
} catch {}
if (-not $userSid) {
    $userSid = [Security.Principal.WindowsIdentity]::GetCurrent().User.Value
}

$cfgObj = @{
    allowed_user_sid = $userSid
    install_dir      = $installDir
}
$cfgJson = $cfgObj | ConvertTo-Json -Depth 3
[System.IO.File]::WriteAllText((Join-Path $dataDir 'config.json'), $cfgJson, [System.Text.UTF8Encoding]::new($false))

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
Write-Host "Installed $svcName -> Status=$($svc.Status)"
Write-Host "InstallDir : $installDir"
Write-Host "DataDir    : $dataDir (write access: SYSTEM/Administrators only)"
Write-Host "AllowedSID : $userSid"
