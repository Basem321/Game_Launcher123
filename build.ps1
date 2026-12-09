# Builds optimized RadialLauncher.exe (.NET 8 Windows x64)
$ErrorActionPreference = 'Stop'
$root = $PSScriptRoot

Write-Host "Building optimized RadialLauncher (.NET 8 Windows x64)..." -ForegroundColor Cyan

# App icon: generate once, reuse forever
$icon = Join-Path $root 'assets\app.ico'
if (-not (Test-Path $icon)) {
    $makeIcon = Join-Path $root 'tools\make-icon.ps1'
    if (Test-Path $makeIcon) { & $makeIcon }
}

$csproj = Join-Path $root 'RadialLauncher.csproj'

# Publish to an isolated output folder. Publishing into the project root can delete
# source assets because the project directory also becomes the publish directory.
$publishDir = Join-Path $root 'bin\publish\win-x64'
New-Item -ItemType Directory -Path $publishDir -Force | Out-Null
dotnet publish $csproj -c Release -r win-x64 --no-self-contained -p:PublishSingleFile=true -o $publishDir

if ($LASTEXITCODE -ne 0) { throw "Build failed ($LASTEXITCODE)" }

# Copy the finished distribution back to the expected launch folder without
# removing files that are also project source assets.
Copy-Item -Path (Join-Path $publishDir '*') -Destination $root -Recurse -Force

# Clean up temporary publish staging directory to keep disk space lean
Remove-Item -Recurse -Force (Join-Path $root 'bin') -ErrorAction SilentlyContinue

# Clean up any stray XML docs or PDBs if generated
Get-ChildItem $root -Filter '*.xml' -File | Where-Object { $_.Name -like 'Microsoft.Web.WebView2*' } | Remove-Item -Force -ErrorAction SilentlyContinue
Get-ChildItem $root -Filter 'RadialLauncher.pdb' -File | Remove-Item -Force -ErrorAction SilentlyContinue

$exePath = Join-Path $root 'RadialLauncher.exe'
$sizeMB = [math]::Round((Get-Item $exePath).Length / 1MB, 2)
Write-Host "Successfully built: $exePath ($sizeMB MB)" -ForegroundColor Green

# --- Rust workspace + single-file Setup.exe (Phase 5) ---
Write-Host "Building Rust workspace (Release)..." -ForegroundColor Cyan
cargo build --workspace --release
if ($LASTEXITCODE -ne 0) { throw "Rust build failed ($LASTEXITCODE)" }

$stageDir = Join-Path $root 'dist\stage'
New-Item -ItemType Directory -Path $stageDir -Force | Out-Null
foreach ($exeName in 'launcher-ui.exe', 'guard-service.exe', 'guard-cli.exe', 'guard-agent.exe') {
    $srcExe = Join-Path $root "target\release\$exeName"
    if (-not (Test-Path $srcExe)) { throw "Missing Rust binary: $srcExe" }
    Copy-Item $srcExe (Join-Path $stageDir $exeName) -Force
    Write-Host "Staged: dist\stage\$exeName" -ForegroundColor DarkGray
}

# App version comes from the launcher-ui package (single source of truth).
$version = '0.1.0'
$cargoToml = Join-Path $root 'crates\launcher-ui\Cargo.toml'
$versionMatch = Select-String -Path $cargoToml -Pattern '^version\s*=\s*"([^"]+)"' | Select-Object -First 1
if ($versionMatch) { $version = $versionMatch.Matches[0].Groups[1].Value }

# Compile dist\Setup.exe when Inno Setup 6 is available (PATH, $env:INNO_ISCC,
# or the default install locations). Absence is loud, never silent.
$iscc = $null
if ($env:INNO_ISCC -and (Test-Path $env:INNO_ISCC)) { $iscc = $env:INNO_ISCC }
if (-not $iscc) {
    $isccCmd = Get-Command ISCC.exe -ErrorAction SilentlyContinue
    if ($isccCmd) { $iscc = $isccCmd.Source }
}
if (-not $iscc) {
    foreach ($candidate in @(
        (Join-Path $env:ProgramFiles 'Inno Setup 6\ISCC.exe'),
        (Join-Path ${env:ProgramFiles(x86)} 'Inno Setup 6\ISCC.exe')
    )) {
        if (Test-Path $candidate) { $iscc = $candidate; break }
    }
}

if ($iscc) {
    Write-Host "Compiling Setup.exe with $iscc (version $version)..." -ForegroundColor Cyan
    & $iscc "/DAppVersion=$version" (Join-Path $root 'installer\RadialSetup.iss')
    if ($LASTEXITCODE -ne 0) { throw "Inno Setup compile failed ($LASTEXITCODE)" }
    $setupPath = Join-Path $root 'dist\Setup.exe'
    $setupMB = [math]::Round((Get-Item $setupPath).Length / 1MB, 2)
    Write-Host "Successfully built: $setupPath ($setupMB MB)" -ForegroundColor Green
} else {
    Write-Warning "Inno Setup (ISCC.exe) not found; dist\Setup.exe was NOT built. Staged binaries are in dist\stage - install Inno Setup 6 and re-run build.ps1, or set INNO_ISCC to its path."
}
