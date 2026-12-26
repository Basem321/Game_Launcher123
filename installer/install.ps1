# Admin elevation is enforced below (with an explicit exception for -TestMode
# against isolated temp directories) instead of a static #Requires attribute.
<#
.SYNOPSIS  Installs Radial Launcher and RadialGuard service into Program Files.
.DESCRIPTION
  1) Backs up the 4 current exes, stages the new 4 exes, and moves them into place.
  2) On ANY failure after replacement starts (or before), restores previous binaries
     (or removes incomplete fresh-install copies) and restores prior service/agent state.
  3) Creates %ProgramData%\RadialGuard with restrictive ACLs and config.json.
  4) Repairs broken/mispointed Radial shortcuts and recreates verified ones only after
     launcher-ui.exe is confirmed present, then registers/starts RadialGuard.
#>
param(
    [string]$SourceDir = (Join-Path (Split-Path -Parent $PSScriptRoot) 'target\release'),
    [string]$UserSid,
    [switch]$HardenService,
    # Isolated dry-run / test hooks (never passed by production Inno Setup).
    [string]$InstallDirOverride = '',
    [string]$DataDirOverride = '',
    [string[]]$ShortcutDirsOverride = @(),
    [string]$TaskbarPinDirOverride = '',
    [switch]$SimulatePostMoveFailure,
    [switch]$TestMode
)
$ErrorActionPreference = 'Stop'

if (-not $TestMode) {
    $principal = New-Object Security.Principal.WindowsPrincipal([Security.Principal.WindowsIdentity]::GetCurrent())
    if (-not $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
        throw 'install.ps1 requires Administrator elevation (use -TestMode only for isolated temp-dir dry runs).'
    }
}
if ($SimulatePostMoveFailure -and -not $TestMode) {
    throw '-SimulatePostMoveFailure is permitted only together with -TestMode.'
}

$svcName    = 'RadialGuard'
$installDir = if ($InstallDirOverride) { $InstallDirOverride } else { Join-Path $env:ProgramFiles 'RadialGuard' }
$dataDir    = if ($DataDirOverride)    { $DataDirOverride }    else { Join-Path $env:ProgramData  'RadialGuard' }
$uiExe      = Join-Path $installDir 'launcher-ui.exe'
$agentExe   = Join-Path $installDir 'guard-agent.exe'
$binNames   = @('guard-service.exe', 'guard-cli.exe', 'guard-agent.exe', 'launcher-ui.exe')

if ($TestMode) {
    $realDir = [System.IO.Path]::GetFullPath((Join-Path $env:ProgramFiles 'RadialGuard'))
    if ([string]::IsNullOrWhiteSpace($InstallDirOverride) -or
        ([System.IO.Path]::GetFullPath($installDir) -ieq $realDir)) {
        throw '-TestMode requires a -InstallDirOverride outside the real Program Files install.'
    }
}

foreach ($required in @('guard-service.exe', 'guard-cli.exe', 'guard-agent.exe', 'launcher-ui.exe')) {
    $src = Join-Path $SourceDir $required
    if (-not (Test-Path -LiteralPath $src -PathType Leaf)) {
        throw "Missing $src (build with: cargo build --workspace --release; launcher-ui.exe is mandatory)"
    }
}
$uiInstalled = $true

function Assert-InteractiveUserSid([string]$sid) {
    # BUG-127: well-known service/system SIDs are never the interactive desktop user.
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

# BUG-137: launch the agent in the interactive session via the shell, never
# from the elevated installer's token.
function Start-AgentForInteractiveUser {
    try {
        $shell = New-Object -ComObject Shell.Application
        $shell.ShellExecute($agentExe, '', $installDir, 'open', 0)
    } catch {
        Write-Warning "Could not start guard-agent in the interactive session ($($_.Exception.Message)); it will start at next logon via the Run key."
    }
}

# BUG-138: exact raw argument string for sc.exe via ProcessStartInfo.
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

# ProfileList ProfileImagePath of the interactive SID (never the elevated
# installer's $HOME or $env:USERPROFILE when the accounts differ).
function Get-InteractiveUserShellPaths([string]$sid) {
    $desktop = $null
    $pinDir  = $null
    if (-not [string]::IsNullOrWhiteSpace($sid)) {
        try {
            $key = "HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\ProfileList\$sid"
            $profile = [Environment]::ExpandEnvironmentVariables([string](Get-ItemPropertyValue -LiteralPath $key -Name ProfileImagePath -ErrorAction Stop))
            if (-not [string]::IsNullOrWhiteSpace($profile)) {
                $desktop = Join-Path $profile 'Desktop'
                $pinDir  = Join-Path $profile 'AppData\Roaming\Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar'
            }
        } catch {
            Write-Warning "Could not read ProfileList ProfileImagePath for SID $sid ($($_.Exception.Message)); skipping personal Desktop/pins."
        }
    }
    return [pscustomobject]@{ Desktop = $desktop; PinDir = $pinDir }
}

function Get-ShortcutTarget([object]$shell, [string]$lnkPath) {
    try {
        $sc = $shell.CreateShortcut($lnkPath)
        if ([string]::IsNullOrWhiteSpace($sc.TargetPath)) { return $null }
        return [Environment]::ExpandEnvironmentVariables([string]$sc.TargetPath)
    } catch {
        return $null
    }
}

# Named Radial shortcuts are broken/mispointed when their target is missing or
# is not the canonical launcher-ui.exe. Taskbar pins are ONLY removed when
# proven to belong to Radial AND their target is missing (never touch shell/PIDL
# pins such as File Explorer.lnk whose TargetPath is empty, never valid
# canonical pins, and never unrelated pins).
function Test-RadialShortcutNeedsCleanup([object]$shell, [string]$path, [string]$canonicalExe, [bool]$isPin) {
    $name = [System.IO.Path]::GetFileName($path)
    $target = Get-ShortcutTarget $shell $path
    if ($isPin) {
        $isRadialName = $name -in @('Radial Launcher.lnk', 'RadialGuard.lnk')
        if ([string]::IsNullOrWhiteSpace($target)) {
            return $isRadialName
        }
        try { $targetFull = [System.IO.Path]::GetFullPath($target) } catch { return $isRadialName }
        $leaf = [System.IO.Path]::GetFileName($targetFull)
        $isOurs = $isRadialName -or ($leaf -ieq 'launcher-ui.exe')
        return ($isOurs -and -not (Test-Path -LiteralPath $targetFull -PathType Leaf))
    }
    if ([string]::IsNullOrWhiteSpace($target)) { return $true }
    try { $targetFull = [System.IO.Path]::GetFullPath($target) } catch { return $true }
    $sameCanonical = $targetFull -ieq [System.IO.Path]::GetFullPath($canonicalExe)
    return (-not $sameCanonical) -or (-not (Test-Path -LiteralPath $targetFull -PathType Leaf))
}

function Invoke-RadialShortcutRepair {
    param([string]$CanonicalExe, [string]$TargetInstallDir, [string]$Sid)
    $shell = New-Object -ComObject WScript.Shell
    $names = @('Radial Launcher.lnk', 'RadialGuard.lnk')

    if ($ShortcutDirsOverride.Count -gt 0) {
        $namedDirs = @($ShortcutDirsOverride)
        $pinDirs   = if ($TaskbarPinDirOverride) { @($TaskbarPinDirOverride) } else { @() }
    } else {
        $userPaths = Get-InteractiveUserShellPaths $Sid
        $namedDirs = @(
            [Environment]::GetFolderPath('CommonDesktopDirectory'),
            (Join-Path ([Environment]::GetFolderPath('CommonPrograms')) 'Radial Launcher'),
            $userPaths.Desktop
        ) | Where-Object { -not [string]::IsNullOrWhiteSpace($_) } | Select-Object -Unique
        $pinDirs = @()
        if ($TaskbarPinDirOverride) { $pinDirs = @($TaskbarPinDirOverride) }
        elseif ($userPaths.PinDir)  { $pinDirs = @($userPaths.PinDir) }
    }

    # Pass 1: remove broken/mispointed named shortcuts and broken pins only.
    foreach ($dir in $namedDirs) {
        foreach ($n in $names) {
            $p = Join-Path $dir $n
            if ((Test-Path -LiteralPath $p -PathType Leaf) -and
                (Test-RadialShortcutNeedsCleanup $shell $p $CanonicalExe $false)) {
                Remove-Item -LiteralPath $p -Force -ErrorAction Stop
                Write-Host "Removed broken/mispointed shortcut: $p"
            }
        }
    }
    foreach ($dir in $pinDirs) {
        if (-not (Test-Path -LiteralPath $dir -PathType Container)) { continue }
        foreach ($lnk in @(Get-ChildItem -LiteralPath $dir -Filter '*.lnk' -File -ErrorAction SilentlyContinue)) {
            if (Test-RadialShortcutNeedsCleanup $shell $lnk.FullName $CanonicalExe $true) {
                Remove-Item -LiteralPath $lnk.FullName -Force -ErrorAction Stop
                Write-Host "Removed broken Taskbar pin: $($lnk.FullName)"
            }
        }
    }

    # Pass 2: recreate ONLY after verifying the new canonical binary exists.
    if (-not (Test-Path -LiteralPath $CanonicalExe -PathType Leaf)) {
        throw "Verified launcher-ui.exe missing at $CanonicalExe; refusing to create shortcuts."
    }
    $script:createdShortcuts = @()
    foreach ($dir in $namedDirs) {
        New-Item -ItemType Directory -Force -Path $dir | Out-Null
        $targets = @((Join-Path $dir 'Radial Launcher.lnk'))
        # Recreate RadialGuard.lnk only if that legacy name existed in this folder.
        if ($names[1] -and (Test-Path -LiteralPath (Join-Path $dir 'RadialGuard.lnk'))) {
            $targets += (Join-Path $dir $names[1])
        }
        foreach ($lnkPath in $targets) {
            $lnk = $shell.CreateShortcut($lnkPath)
            $lnk.TargetPath = $CanonicalExe
            $lnk.WorkingDirectory = $TargetInstallDir
            $lnk.IconLocation = "$CanonicalExe,0"
            $lnk.Description = 'Radial Launcher'
            $lnk.Save()
            $script:createdShortcuts += $lnkPath
        }
    }
}

# $UserSid resolution stays required for real installs; tests pass a dummy valid SID.
if (-not $TestMode -or -not [string]::IsNullOrWhiteSpace($UserSid)) {
    $userSid = Resolve-AllowedUserSid
} else {
    $userSid = $null
}
$existingSvc = if ($TestMode) { $null } else { Get-Service $svcName -ErrorAction SilentlyContinue }
$existingServiceWasRunning = $existingSvc -and $existingSvc.Status -eq 'Running'
$existingAgentWasRunning = $false
$script:moveStarted = $false
$script:serviceCreated = $false
$script:backedUpNames = @()
$script:createdShortcuts = @()
$backupDir = Join-Path ([System.IO.Path]::GetTempPath()) ('RadialGuard-backup-' + [guid]::NewGuid().ToString('N'))

trap {
    $failure = $_
    if ($script:moveStarted) {
        Write-Warning "Failure after binary replacement started; rolling back binaries in $installDir."
        foreach ($bin in $binNames) {
            $dst = Join-Path $installDir $bin
            $bak = Join-Path $backupDir $bin
            try {
                if ($script:backedUpNames -contains $bin) {
                    if (Test-Path -LiteralPath $dst) { Remove-Item -LiteralPath $dst -Force -ErrorAction SilentlyContinue }
                    Copy-Item -LiteralPath $bak -Destination $dst -Force -ErrorAction Stop
                } elseif (Test-Path -LiteralPath $dst) {
                    Remove-Item -LiteralPath $dst -Force -ErrorAction SilentlyContinue
                }
            } catch { Write-Warning "Binary rollback of $bin failed: $($_.Exception.Message)" }
        }
    }
    if (-not $TestMode) {
        if ($script:serviceCreated -and -not $existingSvc) {
            try { & sc.exe delete $svcName 2>&1 | Out-Null } catch { }
        }
        if ($existingServiceWasRunning) {
            try { & sc.exe start $svcName 2>&1 | Out-Null } catch { }
        }
        if ($existingAgentWasRunning -and (Test-Path -LiteralPath $agentExe)) {
            try { Start-AgentForInteractiveUser } catch { }
        }
    }
    # Never delete shortcuts pointing at a restored canonical binary; remove
    # only shortcuts this run created that now point at a missing file.
    if (-not (Test-Path -LiteralPath $uiExe -PathType Leaf)) {
        foreach ($p in $script:createdShortcuts) {
            if (Test-Path -LiteralPath $p -PathType Leaf) {
                Remove-Item -LiteralPath $p -Force -ErrorAction SilentlyContinue
            }
        }
    }
    if (Test-Path -LiteralPath $backupDir) {
        Remove-Item -LiteralPath $backupDir -Recurse -Force -ErrorAction SilentlyContinue
    }
    throw $failure
}

$existingCli = Join-Path $installDir 'guard-cli.exe'
if (-not $TestMode) {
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
}

# Stage into a sibling temp dir and back up existing binaries before moving.
New-Item -ItemType Directory -Force -Path $installDir | Out-Null
New-Item -ItemType Directory -Force -Path $backupDir | Out-Null
foreach ($bin in $binNames) {
    $existingBin = Join-Path $installDir $bin
    if (Test-Path -LiteralPath $existingBin -PathType Leaf) {
        Copy-Item -LiteralPath $existingBin -Destination (Join-Path $backupDir $bin) -Force
        $script:backedUpNames += $bin
    }
}
$stageDir = Join-Path $installDir (".staging-" + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Force -Path $stageDir | Out-Null
try {
    foreach ($bin in $binNames) {
        Copy-Item -LiteralPath (Join-Path $SourceDir $bin) -Destination (Join-Path $stageDir $bin) -Force
    }
    $script:moveStarted = $true
    foreach ($bin in $binNames) {
        $staged = Join-Path $stageDir $bin
        if (Test-Path -LiteralPath $staged) {
            Move-Item -LiteralPath $staged -Destination (Join-Path $installDir $bin) -Force
        }
    }
    if (-not (Test-Path -LiteralPath $uiExe -PathType Leaf)) {
        throw "launcher-ui.exe is missing after binary move into $installDir."
    }
    if ($SimulatePostMoveFailure) {
        throw "Simulated post-move failure (test hook)."
    }
} finally {
    if (Test-Path -LiteralPath $stageDir) {
        Remove-Item -LiteralPath $stageDir -Recurse -Force -ErrorAction SilentlyContinue
    }
}

if (-not $TestMode) {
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
}

# Create data dir and config.json (ACL/owner hardening skipped only in -TestMode).
New-Item -ItemType Directory -Force -Path $dataDir | Out-Null
if (-not $TestMode) {
    if ((Get-Item -LiteralPath $dataDir -Force).LinkType) {
        throw "Refusing install: $dataDir is a reparse point; remove it and retry."
    }
    $acl = Get-Acl $dataDir
    $acl.SetAccessRuleProtection($true, $false)
    $inherit = [System.Security.AccessControl.InheritanceFlags]'ContainerInherit,ObjectInherit'
    $prop    = [System.Security.AccessControl.PropagationFlags]::None
    $allow   = [System.Security.AccessControl.AccessControlType]::Allow
    foreach ($rule in @(
        [System.Security.AccessControl.FileSystemAccessRule]::new('NT AUTHORITY\SYSTEM', 'FullControl', $inherit, $prop, $allow),
        [System.Security.AccessControl.FileSystemAccessRule]::new('BUILTIN\Administrators', 'FullControl', $inherit, $prop, $allow),
        [System.Security.AccessControl.FileSystemAccessRule]::new('BUILTIN\Users', 'ReadAndExecute', $inherit, $prop, $allow)
    )) { $acl.SetAccessRule($rule) }
    $acl.SetOwner([System.Security.Principal.SecurityIdentifier]::new('S-1-5-18'))
    Set-Acl -Path $dataDir -AclObject $acl
    $ownerSid = (Get-Acl $dataDir).GetOwner([System.Security.Principal.SecurityIdentifier]).Value
    if ($ownerSid -ne 'S-1-5-18') { throw "Failed to set $dataDir owner to SYSTEM (owner=$ownerSid)" }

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
}

if (-not $TestMode) {
    # BUG-127: config.json is written only AFTER the target hive validated.
    $runKey = "Registry::HKEY_USERS\$userSid\Software\Microsoft\Windows\CurrentVersion\Run"
    if (-not (Test-Path -LiteralPath "Registry::HKEY_USERS\$userSid")) {
        throw "The selected user's registry hive is not loaded. Sign in as that user or provide a loaded user's -UserSid."
    }
}
$cfgObj = @{
    allowed_user_sid = $userSid
    install_dir      = $installDir
}
$cfgJson = $cfgObj | ConvertTo-Json -Depth 3
[System.IO.File]::WriteAllText((Join-Path $dataDir 'config.json'), $cfgJson, [System.Text.UTF8Encoding]::new($false))

# Verify shortcuts and clean broken pins before later service/registry steps.
Invoke-RadialShortcutRepair -CanonicalExe $uiExe -TargetInstallDir $installDir -Sid $userSid

if (-not $TestMode) {
    $runKey = "Registry::HKEY_USERS\$userSid\Software\Microsoft\Windows\CurrentVersion\Run"
    New-Item -Path $runKey -Force | Out-Null
    $agentCommand = '"' + $agentExe + '"'
    New-ItemProperty -Path $runKey -Name 'RadialGuardAgent' -Value $agentCommand -PropertyType String -Force | Out-Null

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

    $binPathQuoted = '"' + (Join-Path $installDir 'guard-service.exe') + '"'
    if (-not $existingSvc) {
        $scResult = Invoke-Sc "create $svcName binPath= $binPathQuoted start= delayed-auto DisplayName= `"Radial Guard Service`""
        if ($scResult.ExitCode -ne 0) { throw "sc create failed: $($scResult.Output)" }
        $script:serviceCreated = $true
    } else {
        $scResult = Invoke-Sc "config $svcName binPath= $binPathQuoted start= delayed-auto DisplayName= `"Radial Guard Service`""
        if ($scResult.ExitCode -ne 0) { throw "sc config failed: $($scResult.Output)" }
    }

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
    $failureOut = & sc.exe failure $svcName reset= 60 actions= restart/2000/restart/2000/restart/5000 2>&1
    if (($failureOut -join [Environment]::NewLine) -match '(?i)access denied') { throw "STOP: sc failure reported Access denied: $failureOut" }
    if ($LASTEXITCODE -ne 0) { throw "sc failure configuration failed: $failureOut" }

    $startOut = sc.exe start $svcName 2>&1
    if ($LASTEXITCODE -ne 0) { throw "sc start failed: $startOut" }

    Start-Sleep 2
    $svc = Get-Service $svcName
    Start-AgentForInteractiveUser
    Write-Host "Installed $svcName -> Status=$($svc.Status)"
} else {
    Write-Host "TestMode: skipped service, process-kill, ACL and registry mutations."
}

if (Test-Path -LiteralPath $backupDir) {
    Remove-Item -LiteralPath $backupDir -Recurse -Force -ErrorAction SilentlyContinue
}
Write-Host "InstallDir : $installDir"
Write-Host "DataDir    : $dataDir"
if ($userSid) { Write-Host "AllowedSID : $userSid" }
