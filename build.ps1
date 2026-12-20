# Builds the Rust workspace (Release) and stages dist\Setup.exe sources.
# If Inno Setup 6 (ISCC.exe) is available, also compiles dist\Setup.exe;
# otherwise it warns loudly and leaves the staged binaries in dist\stage.
$ErrorActionPreference = 'Stop'
$root = $PSScriptRoot

# Public distribution builds must not embed developer API keys. With
# RADIAL_DISTRIBUTION=1 the build fails if compile-time key defaults are
# non-empty (only names are reported; values are never printed or read out).
if ($env:RADIAL_DISTRIBUTION -eq '1') {
    & (Join-Path $root 'tools\check-distribution-secrets.ps1')
    if ($LASTEXITCODE -ne 0) {
        throw "Distribution secrets check failed; refusing to build a distribution artifact with embedded API keys."
    }
}

Write-Host "Building Rust workspace (Release)..." -ForegroundColor Cyan
cargo build --workspace --release --locked
if ($LASTEXITCODE -ne 0) { throw "Rust build failed ($LASTEXITCODE)" }

$stageDir = Join-Path $root 'dist\stage'
New-Item -ItemType Directory -Path $stageDir -Force | Out-Null
foreach ($exeName in 'launcher-ui.exe', 'guard-service.exe', 'guard-cli.exe', 'guard-agent.exe', 'lower-ping-helper.exe') {
    $srcExe = Join-Path $root "target\release\$exeName"
    if (-not (Test-Path $srcExe)) { throw "Missing Rust binary: $srcExe" }
    Copy-Item $srcExe (Join-Path $stageDir $exeName) -Force
    Write-Host "Staged: dist\stage\$exeName" -ForegroundColor DarkGray
}

# Pinned Wintun release (WireGuard LLC). The version and SHA-256 are fixed
# from the official release archive; a mismatch fails the build.
$wintunVersion = '0.14.1'
$wintunUrl = "https://www.wintun.net/builds/wintun-$wintunVersion.zip"
$wintunSha256 = '07c256185d6ee3652e09fa55c0b673e2624b565e02c4b9091c79ca7d2f24ef51'
$wintunDll = Join-Path $stageDir 'wintun.dll'
if (-not (Test-Path $wintunDll)) {
    $cacheDir = Join-Path $root 'dist\wintun-cache'
    New-Item -ItemType Directory -Path $cacheDir -Force | Out-Null
    $zipPath = Join-Path $cacheDir "wintun-$wintunVersion.zip"
    if (-not (Test-Path $zipPath)) {
        Invoke-WebRequest -Uri $wintunUrl -OutFile $zipPath -UseBasicParsing
    }
    $actualHash = (Get-FileHash $zipPath -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($actualHash -ne $wintunSha256) {
        throw "Wintun archive SHA-256 mismatch: expected $wintunSha256, got $actualHash. Refusing to bundle an unverified DLL."
    }
    $extractDir = Join-Path $cacheDir 'extract'
    if (Test-Path $extractDir) { Remove-Item $extractDir -Recurse -Force }
    Expand-Archive -Path $zipPath -DestinationPath $extractDir -Force
    $dllSource = Join-Path $extractDir 'wintun\bin\amd64\wintun.dll'
    if (-not (Test-Path $dllSource)) { throw "Wintun archive did not contain wintun\bin\amd64\wintun.dll" }
    $signature = Get-AuthenticodeSignature -FilePath $dllSource
    if ($signature.Status -ne 'Valid') {
        throw "Bundled wintun.dll Authenticode signature is not valid ($($signature.Status))."
    }
    Copy-Item $dllSource $wintunDll -Force
    Write-Host "Staged: dist\stage\wintun.dll (Wintun $wintunVersion, verified SHA-256 + Authenticode)" -ForegroundColor DarkGray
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
