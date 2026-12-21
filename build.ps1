# Builds the Rust workspace (Release) and stages dist\Setup.exe sources.
# If Inno Setup 6 (ISCC.exe) is available, also compiles dist\Setup.exe;
# otherwise it warns loudly and leaves the staged binaries in dist\stage.
# -MediaProxyUrl (or RADIAL_MEDIA_PROXY_URL) bakes the public media Worker
# URL into release builds; it is not a secret and may be empty.
param(
    [string]$MediaProxyUrl = $env:RADIAL_MEDIA_PROXY_URL
)
$ErrorActionPreference = 'Stop'
$root = $PSScriptRoot

if (-not [string]::IsNullOrWhiteSpace($MediaProxyUrl)) {
    $env:RADIAL_MEDIA_PROXY_URL = $MediaProxyUrl.Trim()
    Write-Host "Baking public media Worker URL into the release build (not a secret)." -ForegroundColor DarkGray
}

# Public distribution builds must not embed developer API keys. With
# RADIAL_DISTRIBUTION=1 the build fails if compile-time key defaults are
# non-empty (only names are reported; values are never printed or read out).
if ($env:RADIAL_DISTRIBUTION -eq '1') {
    & (Join-Path $root 'tools\check-distribution-secrets.ps1')
    if ($LASTEXITCODE -ne 0) {
        throw "Distribution secrets check failed; refusing to build a distribution artifact with embedded API keys."
    }
    node (Join-Path $root 'tools\check-committed-secrets.mjs')
    if ($LASTEXITCODE -ne 0) {
        throw "Committed key-like secret detected; refusing to build a distribution artifact."
    }
}

Write-Host "Building Rust workspace (Release)..." -ForegroundColor Cyan
cargo build --workspace --release --locked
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
        (Join-Path ${env:ProgramFiles(x86)} 'Inno Setup 6\ISCC.exe'),
        (Join-Path $env:LOCALAPPDATA 'Programs\Inno Setup 6\ISCC.exe')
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
