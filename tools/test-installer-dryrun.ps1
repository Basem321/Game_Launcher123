# Isolated temp-dir dry-run tests for installer/install.ps1 backup/rollback and
# shortcut cleanup. Never touches Program Files, services, or real user folders.
[CmdletBinding()]
param()
$ErrorActionPreference = 'Stop'

$installer = Join-Path (Split-Path -Parent $PSScriptRoot) 'installer\install.ps1'
$root = Join-Path ([System.IO.Path]::GetTempPath()) ('radial-inst-test-' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Force -Path $root | Out-Null
$bins = @('guard-service.exe', 'guard-cli.exe', 'guard-agent.exe', 'launcher-ui.exe')
$fakeSid = 'S-1-5-21-1234567890-1234567890-1234567890-1001'
$failures = New-Object System.Collections.Generic.List[string]

function Assert-True([bool]$Cond, [string]$Msg) {
    if (-not $Cond) { $script:failures.Add($Msg); Write-Host "FAIL: $Msg" -ForegroundColor Red }
    else { Write-Host "PASS: $Msg" -ForegroundColor Green }
}

function New-BinSet([string]$dir, [string]$tag) {
    New-Item -ItemType Directory -Force -Path $dir | Out-Null
    foreach ($b in $bins) {
        [System.IO.File]::WriteAllText((Join-Path $dir $b), "$tag-$b", [System.Text.Encoding]::ASCII)
    }
}

function Read-BinText([string]$dir, [string]$b) {
    $p = Join-Path $dir $b
    if (-not (Test-Path -LiteralPath $p)) { return '<MISSING>' }
    return [System.IO.File]::ReadAllText($p)
}

function Set-Lnk([string]$path, [string]$target, [string]$workDir = '') {
    New-Item -ItemType Directory -Force -Path (Split-Path -Parent $path) | Out-Null
    $shell = New-Object -ComObject WScript.Shell
    $lnk = $shell.CreateShortcut($path)
    $lnk.TargetPath = $target
    if ($workDir) { $lnk.WorkingDirectory = $workDir }
    $lnk.Save()
}

function Get-Lnk([string]$path) {
    $shell = New-Object -ComObject WScript.Shell
    $lnk = $shell.CreateShortcut($path)
    return [pscustomobject]@{ Target = $lnk.TargetPath; WorkDir = $lnk.WorkingDirectory; Icon = $lnk.IconLocation }
}

try {
    # Scenario A: upgrade failure AFTER binary move restores all 4 previous exes
    # and keeps an already-valid canonical shortcut intact.
    $srcOld = Join-Path $root 'src-old'
    $srcNew = Join-Path $root 'src-new'
    New-BinSet $srcOld 'OLD'
    New-BinSet $srcNew 'NEW'
    $instA = Join-Path $root 'instA'
    $dataA = Join-Path $root 'dataA'
    $deskA = Join-Path $root 'deskA'
    $pinsA = Join-Path $root 'pinsA'
    New-BinSet $instA 'OLD'
    $uiA = Join-Path $instA 'launcher-ui.exe'
    Set-Lnk (Join-Path $deskA 'Radial Launcher.lnk') $uiA

    $threw = $false
    try {
        & $installer -SourceDir $srcNew -UserSid $fakeSid -TestMode `
            -InstallDirOverride $instA -DataDirOverride $dataA `
            -ShortcutDirsOverride @($deskA) -TaskbarPinDirOverride $pinsA `
            -SimulatePostMoveFailure | Out-Null
    } catch {
        $threw = $true
        Write-Host "Expected simulated failure: $($_.Exception.Message)"
    }
    Assert-True $threw 'Scenario A: post-move failure threw'
    $allOld = $true
    foreach ($b in $bins) { if ((Read-BinText $instA $b) -ne "OLD-$b") { $allOld = $false } }
    Assert-True $allOld 'Scenario A: all 4 previous exes restored after post-move failure'
    $lnkA = Get-Lnk (Join-Path $deskA 'Radial Launcher.lnk')
    Assert-True ($lnkA.Target -ieq $uiA) 'Scenario A: existing canonical shortcut NOT deleted on failed upgrade'
    $stagingLeft = @(Get-ChildItem -LiteralPath $instA -Force -Directory | Where-Object Name -Like '.staging-*')
    Assert-True ($stagingLeft.Count -eq 0) 'Scenario A: staging temp dir cleaned up'

    # Scenario B: fresh-install post-move failure removes incomplete new exes
    # and leaves no broken shortcut behind.
    $instB = Join-Path $root 'instB'
    $dataB = Join-Path $root 'dataB'
    $deskB = Join-Path $root 'deskB'
    $threwB = $false
    try {
        & $installer -SourceDir $srcNew -UserSid $fakeSid -TestMode `
            -InstallDirOverride $instB -DataDirOverride $dataB `
            -ShortcutDirsOverride @($deskB) -TaskbarPinDirOverride (Join-Path $root 'pinsB') `
            -SimulatePostMoveFailure | Out-Null
    } catch { $threwB = $true }
    Assert-True $threwB 'Scenario B: fresh post-move failure threw'
    $nonePlaced = $true
    foreach ($b in $bins) { if (Test-Path -LiteralPath (Join-Path $instB $b)) { $nonePlaced = $false } }
    Assert-True $nonePlaced 'Scenario B: incomplete fresh binaries removed on rollback'
    Assert-True (-not (Test-Path -LiteralPath (Join-Path $deskB 'Radial Launcher.lnk'))) 'Scenario B: no broken fresh shortcut left behind'

    # Scenario C: successful run cleans mispointed/broken named shortcuts and
    # broken pins across multiple desktop folders, but never unrelated items
    # or valid canonical pins.
    $instC = Join-Path $root 'instC'
    $dataC = Join-Path $root 'dataC'
    $desk1 = Join-Path $root 'public-desktop'
    $desk2 = Join-Path $root 'user-personal-desktop'
    $pinsC = Join-Path $root 'pinsC'
    $uiC = Join-Path $instC 'launcher-ui.exe'
    Set-Lnk (Join-Path $desk1 'Radial Launcher.lnk') (Join-Path $root 'old-missing-dir\launcher-ui.exe')
    Set-Lnk (Join-Path $desk1 'RadialGuard.lnk') (Join-Path $root 'nowhere\launcher-ui.exe')
    Set-Lnk (Join-Path $desk1 'Other Game.lnk') (Join-Path $root 'missing-game.exe')
    Set-Lnk (Join-Path $desk2 'Radial Launcher.lnk') (Join-Path $root 'another-old-dir\launcher-ui.exe')
    Set-Lnk (Join-Path $pinsC 'Radial Launcher.lnk') (Join-Path $root 'old-pin\launcher-ui.exe')
    Set-Lnk (Join-Path $pinsC 'Spotify.lnk') (Join-Path $root 'missing-spotify.exe')
    # Real Windows File Explorer.lnk is a shell PIDL shortcut with an empty TargetPath;
    # install.ps1 must NEVER delete it or any other non-Radial pin with empty TargetPath.
    Set-Lnk (Join-Path $pinsC 'File Explorer.lnk') ''
    Set-Lnk (Join-Path $pinsC 'Windows Shell App.lnk') ''

    & $installer -SourceDir $srcNew -UserSid $fakeSid -TestMode `
        -InstallDirOverride $instC -DataDirOverride $dataC `
        -ShortcutDirsOverride @($desk1, $desk2) -TaskbarPinDirOverride $pinsC | Out-Null

    $allNew = $true
    foreach ($b in $bins) { if ((Read-BinText $instC $b) -ne "NEW-$b") { $allNew = $false } }
    Assert-True $allNew 'Scenario C: all 4 new exes placed in install dir'
    foreach ($d in @($desk1, $desk2)) {
        $lnk = Get-Lnk (Join-Path $d 'Radial Launcher.lnk')
        Assert-True ($lnk.Target -ieq $uiC) "Scenario C: canonical shortcut target correct in $d"
        Assert-True ($lnk.WorkDir -ieq $instC) "Scenario C: shortcut WorkingDirectory set in $d"
        Assert-True ($lnk.Icon -like "$uiC*") "Scenario C: shortcut IconLocation set in $d"
    }
    Assert-True (-not (Test-Path -LiteralPath (Join-Path $desk1 'RadialGuard.lnk'))) 'Scenario C: broken legacy RadialGuard.lnk removed'
    Assert-True (Test-Path -LiteralPath (Join-Path $desk1 'Other Game.lnk')) 'Scenario C: unrelated shortcut never deleted'
    Assert-True (-not (Test-Path -LiteralPath (Join-Path $pinsC 'Radial Launcher.lnk'))) 'Scenario C: broken Radial Launcher taskbar pin removed'
    Assert-True (Test-Path -LiteralPath (Join-Path $pinsC 'Spotify.lnk')) 'Scenario C: unrelated broken taskbar pin untouched'
    Assert-True (Test-Path -LiteralPath (Join-Path $pinsC 'File Explorer.lnk')) 'Scenario C: File Explorer.lnk (empty TargetPath PIDL pin) untouched'
    Assert-True (Test-Path -LiteralPath (Join-Path $pinsC 'Windows Shell App.lnk')) 'Scenario C: unrelated empty-target shell pin untouched'

    # Valid canonical taskbar pin must survive: seed it and run once more.
    Set-Lnk (Join-Path $pinsC 'RadialGuard.lnk') $uiC
    & $installer -SourceDir $srcNew -UserSid $fakeSid -TestMode `
        -InstallDirOverride $instC -DataDirOverride $dataC `
        -ShortcutDirsOverride @($desk1) -TaskbarPinDirOverride $pinsC | Out-Null
    Assert-True (Test-Path -LiteralPath (Join-Path $pinsC 'RadialGuard.lnk')) 'Scenario C: valid canonical taskbar pin never deleted'

    # Mispointed shortcut pointing to a DIFFERENT existing launcher-ui.exe path:
    $otherDir = Join-Path $root 'other-install'
    New-Item -ItemType Directory -Force -Path $otherDir | Out-Null
    $otherUi = Join-Path $otherDir 'launcher-ui.exe'
    [System.IO.File]::WriteAllText($otherUi, 'OTHER')
    Set-Lnk (Join-Path $desk1 'Radial Launcher.lnk') $otherUi
    & $installer -SourceDir $srcNew -UserSid $fakeSid -TestMode `
        -InstallDirOverride $instC -DataDirOverride $dataC `
        -ShortcutDirsOverride @($desk1) -TaskbarPinDirOverride $pinsC | Out-Null
    Assert-True ((Get-Lnk (Join-Path $desk1 'Radial Launcher.lnk')).Target -ieq $uiC) 'Scenario D: shortcut to different launcher-ui.exe path re-pointed to canonical'
}
finally {
    if (Test-Path -LiteralPath $root) {
        Remove-Item -LiteralPath $root -Recurse -Force -ErrorAction SilentlyContinue
    }
}

if ($failures.Count -gt 0) {
    Write-Error ("Installer dry-run tests failed: " + ($failures -join ' | '))
    exit 1
}
Write-Host 'ALL INSTALLER DRY-RUN TESTS PASSED'
exit 0
