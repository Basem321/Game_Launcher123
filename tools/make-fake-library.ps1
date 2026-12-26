<#
.SYNOPSIS
  Creates or removes a self-contained fake game library for reproducing
  first-install discovery and media bugs without real games or touching
  the user's Desktop or real game folders.

.EXAMPLE
  powershell -ExecutionPolicy Bypass -File .\tools\make-fake-library.ps1
  powershell -ExecutionPolicy Bypass -File .\tools\make-fake-library.ps1 -Root C:\Temp\radial-fake-lib
  powershell -ExecutionPolicy Bypass -File .\tools\make-fake-library.ps1 -Root C:\Temp\radial-fake-lib -Remove
#>
param(
    [string]$Root = (Join-Path $env:TEMP 'radial-fake-library'),
    [switch]$Remove
)
$ErrorActionPreference = 'Stop'

if ($Remove) {
    if (Test-Path -LiteralPath $Root) {
        Remove-Item -LiteralPath $Root -Recurse -Force
        Write-Output "Removed fake library: $Root"
    } else {
        Write-Output "Fake library does not exist: $Root"
    }
    exit 0
}

# Safety guard: refuse to write into Desktop or standard game/system dirs.
$resolved = [System.IO.Path]::GetFullPath($Root).TrimEnd('\')
$forbidden = @(
    [Environment]::GetFolderPath('Desktop'),
    [Environment]::GetFolderPath('CommonDesktopDirectory'),
    [Environment]::GetFolderPath('ProgramFiles'),
    [Environment]::GetFolderPath('ProgramFilesX86'),
    [Environment]::GetFolderPath('Windows')
) | Where-Object { $_ } | ForEach-Object { [System.IO.Path]::GetFullPath($_).TrimEnd('\') }

foreach ($f in $forbidden) {
    if ($resolved.Equals($f, [StringComparison]::OrdinalIgnoreCase)) {
        throw "Refusing to create fake library at forbidden root: $resolved"
    }
}

if (Test-Path -LiteralPath $resolved) {
    Remove-Item -LiteralPath $resolved -Recurse -Force
}

$desktopDir = Join-Path $resolved 'Desktop'
$gamesDir   = Join-Path $desktopDir 'Games'
New-Item -ItemType Directory -Force -Path $gamesDir | Out-Null

# Compile a tiny dummy exe (exits immediately, appends its own path to dummy-runs.log).
$srcPath = Join-Path $resolved 'dummy.cs'
$stubExe = Join-Path $resolved 'dummy.exe'
@'
using System;
using System.IO;
class Program {
    static int Main(string[] args) {
        try {
            string exe = System.Reflection.Assembly.GetExecutingAssembly().Location;
            string log = Path.Combine(Path.GetDirectoryName(exe), "dummy-runs.log");
            File.AppendAllText(log, DateTime.UtcNow.ToString("o") + " " + exe + Environment.NewLine);
        } catch { }
        return 0;
    }
}
'@ | Set-Content -LiteralPath $srcPath -Encoding ASCII

$csc = Join-Path $env:WINDIR 'Microsoft.NET\Framework64\v4.0.30319\csc.exe'
if (-not (Test-Path -LiteralPath $csc)) {
    throw "csc.exe not found at $csc"
}
& $csc /nologo /target:exe /optimize+ "/out:$stubExe" "$srcPath"
if ($LASTEXITCODE -ne 0 -or -not (Test-Path -LiteralPath $stubExe)) {
    throw "Failed to compile dummy.exe (exit $LASTEXITCODE)"
}
Remove-Item -LiteralPath $srcPath -Force

function Copy-DummyExe([string]$DestPath) {
    $parent = Split-Path -Parent $DestPath
    New-Item -ItemType Directory -Force -Path $parent | Out-Null
    Copy-Item -LiteralPath $stubExe -Destination $DestPath -Force
}

function Write-EmptyFile([string]$Path) {
    $parent = Split-Path -Parent $Path
    New-Item -ItemType Directory -Force -Path $parent | Out-Null
    [System.IO.File]::WriteAllBytes($Path, [byte[]]@())
}

function New-Shortcut([string]$LnkPath, [string]$TargetPath) {
    $shell = New-Object -ComObject WScript.Shell
    $sc = $shell.CreateShortcut($LnkPath)
    $sc.TargetPath = $TargetPath
    $sc.WorkingDirectory = Split-Path -Parent $TargetPath
    $sc.Save()
}

function New-SteamUrl([string]$UrlPath, [string]$AppId) {
    $parent = Split-Path -Parent $UrlPath
    New-Item -ItemType Directory -Force -Path $parent | Out-Null
    $content = "[InternetShortcut]`r`nURL=steam://rungameid/$AppId`r`n"
    [System.IO.File]::WriteAllText($UrlPath, $content, [System.Text.Encoding]::ASCII)
}

# 1. Games\Mouth washing\Mouth washing.exe (with steam_api64.dll evidence)
$mouthDir = Join-Path $gamesDir 'Mouth washing'
Copy-DummyExe (Join-Path $mouthDir 'Mouth washing.exe')
Write-EmptyFile (Join-Path $mouthDir 'steam_api64.dll')

# 2. Games\Cyberpunk 2077\REDprelauncher.exe + bin\x64\Cyberpunk2077.exe + .lnk to stub
$cpDir = Join-Path $gamesDir 'Cyberpunk 2077'
$cpStub = Join-Path $cpDir 'REDprelauncher.exe'
Copy-DummyExe $cpStub
Copy-DummyExe (Join-Path $cpDir 'bin\x64\Cyberpunk2077.exe')
Write-EmptyFile (Join-Path $cpDir 'steam_api64.dll')
Write-EmptyFile (Join-Path $cpDir 'bin\x64\steam_api64.dll')
New-Shortcut (Join-Path $desktopDir 'RED prelauncher.lnk') $cpStub

# 3. Games\Radial Launcher\launcher-ui.exe (dummy, NEVER our real binary) + .lnk
$rlDir = Join-Path $gamesDir 'Radial Launcher'
$rlExe = Join-Path $rlDir 'launcher-ui.exe'
Copy-DummyExe $rlExe
Write-EmptyFile (Join-Path $rlDir 'steam_api64.dll')
New-Shortcut (Join-Path $desktopDir 'Radial Launcher.lnk') $rlExe

# 4. Steam .url shortcuts: Borderlands 2 (49520) and BODYCAM (2406770)
New-SteamUrl (Join-Path $desktopDir 'Borderlands 2.url') '49520'
New-SteamUrl (Join-Path $desktopDir 'BODYCAM.url') '2406770'

# 5. Controls that must keep working:
#    a) Normal game
$ctrlDir = Join-Path $gamesDir 'Example Normal Game'
Copy-DummyExe (Join-Path $ctrlDir 'ExampleNormalGame.exe')
Write-EmptyFile (Join-Path $ctrlDir 'steam_api64.dll')

#    b) TLauncher with launcher_profiles.json and versions folder
$tlDir = Join-Path $gamesDir 'TLauncher'
Copy-DummyExe (Join-Path $tlDir 'TLauncher.exe')
[System.IO.File]::WriteAllText((Join-Path $tlDir 'launcher_profiles.json'), '{}', [System.Text.Encoding]::UTF8)
New-Item -ItemType Directory -Force -Path (Join-Path $tlDir 'versions') | Out-Null

# Remove the staging copy at root so only game folders hold dummy copies.
Remove-Item -LiteralPath $stubExe -Force

Write-Output "Created fake library at: $resolved"
Write-Output "Desktop scan root:       $desktopDir"
Write-Output "Games container root:    $gamesDir"
