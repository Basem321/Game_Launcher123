# Builds the Rust workspace (Release) and stages dist\Setup.exe sources.
# If Inno Setup 6 (ISCC.exe) is available, also compiles dist\Setup.exe;
# otherwise it warns loudly and leaves the staged binaries in dist\stage.
# -MediaProxyUrl defaults to the deployed free-plan media Worker (not a secret).
# Every build embeds a unique build stamp and passes a versioned AppVersion so
# Add/Remove Programs and --self-test can distinguish builds.
param(
    [string]$MediaProxyUrl = $env:RADIAL_MEDIA_PROXY_URL
)
$ErrorActionPreference = 'Stop'
$root = $PSScriptRoot
$buildStart = Get-Date
$buildStartUtc = $buildStart.ToUniversalTime()

if ([string]::IsNullOrWhiteSpace($MediaProxyUrl)) {
    $MediaProxyUrl = 'https://radial-media.kmr402050.workers.dev'
}
$env:RADIAL_MEDIA_PROXY_URL = $MediaProxyUrl.Trim()
Write-Host "Baking public media Worker URL into the release build: $env:RADIAL_MEDIA_PROXY_URL (not a secret)." -ForegroundColor DarkGray

# Build stamp: short git commit + -dirty when working tree has changes + date.
$gitSha = 'nogit'
try {
    $gitOut = & git -C $root rev-parse --short HEAD 2>$null
    if ($LASTEXITCODE -eq 0 -and $gitOut) { $gitSha = ([string]$gitOut).Trim() }
} catch { }
$dirtySuffix = ''
try {
    $statusOut = & git -C $root status --porcelain 2>$null
    if ($statusOut) { $dirtySuffix = '-dirty' }
} catch { }
$dateStamp = $buildStart.ToString('yyyyMMdd.HHmm')
$buildStamp = "$gitSha$dirtySuffix-$dateStamp"
$env:RADIAL_BUILD_STAMP = $buildStamp
Write-Host "Build stamp: $buildStamp" -ForegroundColor Cyan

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
$stagedHashes = @{}
foreach ($exeName in 'launcher-ui.exe', 'guard-service.exe', 'guard-cli.exe', 'guard-agent.exe') {
    $srcExe = Join-Path $root "target\release\$exeName"
    $dstExe = Join-Path $stageDir $exeName
    if (-not (Test-Path -LiteralPath $srcExe -PathType Leaf)) { throw "Missing Rust binary: $srcExe" }
    Copy-Item -LiteralPath $srcExe -Destination $dstExe -Force
    $srcHash = (Get-FileHash -LiteralPath $srcExe -Algorithm SHA256).Hash
    $dstHash = (Get-FileHash -LiteralPath $dstExe -Algorithm SHA256).Hash
    if ($srcHash -ne $dstHash) {
        throw "Staged SHA-256 mismatch for $exeName ($dstHash != $srcHash); refusing to stage stale/tampered binary."
    }
    $stagedHashes[$exeName] = $dstHash
    Write-Host "Staged + SHA256 verified: dist\stage\$exeName" -ForegroundColor DarkGray
}

# Confirm the staged launcher binary actually embeds this build's stamp.
# launcher-ui is windows_subsystem=windows in release, so capture stdout via
# ProcessStartInfo (never bare '&', which returns immediately for GUI exes).
$psi = [System.Diagnostics.ProcessStartInfo]::new()
$psi.FileName = Join-Path $stageDir 'launcher-ui.exe'
$psi.Arguments = '--self-test'
$psi.UseShellExecute = $false
$psi.RedirectStandardOutput = $true
$psi.RedirectStandardError = $true
$stProc = [System.Diagnostics.Process]::new()
$stProc.StartInfo = $psi
[void]$stProc.Start()
$outTask = $stProc.StandardOutput.ReadToEndAsync()
$errTask = $stProc.StandardError.ReadToEndAsync()
$exited = $stProc.WaitForExit(20000)
if (-not $exited) { $stProc.Kill(); throw 'Staged launcher-ui.exe --self-test timed out (20s)' }
if ($stProc.ExitCode -ne 0) { throw "Staged launcher-ui.exe --self-test failed ($($stProc.ExitCode)): $($errTask.Result)" }
$selfTestRaw = $outTask.Result
$selfTest = $selfTestRaw | ConvertFrom-Json
if ($selfTest.buildStamp -ne $buildStamp) {
    throw "Staged launcher-ui.exe build stamp '$($selfTest.buildStamp)' != '$buildStamp' (stale binary cache). Refusing to package."
}

# App version: Cargo.toml base + date stamp (unique per build minute).
$baseVersion = '0.1.0'
$cargoToml = Join-Path $root 'crates\launcher-ui\Cargo.toml'
$versionMatch = Select-String -Path $cargoToml -Pattern '^version\s*=\s*"([^"]+)"' | Select-Object -First 1
if ($versionMatch) { $baseVersion = $versionMatch.Matches[0].Groups[1].Value }
$appVersion = "$baseVersion-$dateStamp"
$appVerName = "Radial Launcher $appVersion ($buildStamp)"
$versionInfoVersion = "$baseVersion." + $buildStart.ToString('HHmm')

$buildInfo = [ordered]@{
    build_stamp       = $buildStamp
    app_version       = $appVersion
    app_ver_name      = $appVerName
    media_proxy_url   = $env:RADIAL_MEDIA_PROXY_URL
    built_utc         = $buildStartUtc.ToString('o')
    migration_version = [int]$selfTest.migrationVersion
    sha256            = $stagedHashes
}
$buildInfo | ConvertTo-Json -Depth 4 | Set-Content -LiteralPath (Join-Path $root 'dist\build-info.json') -Encoding UTF8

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
    Write-Host "Compiling Setup.exe with $iscc (version $appVersion)..." -ForegroundColor Cyan
    & $iscc "/DAppVersion=$appVersion" "/DAppVerName=$appVerName" "/DVersionInfoVersion=$versionInfoVersion" (Join-Path $root 'installer\RadialSetup.iss')
    if ($LASTEXITCODE -ne 0) { throw "Inno Setup compile failed ($LASTEXITCODE)" }
    $setupPath = Join-Path $root 'dist\Setup.exe'
    if (-not (Test-Path -LiteralPath $setupPath)) { throw "ISCC reported success but $setupPath is missing." }
    if ((Get-Item -LiteralPath $setupPath).LastWriteTime -lt $buildStart) {
        throw "dist\Setup.exe timestamp predates this build; refusing to report a stale installer."
    }
    $setupMB = [math]::Round((Get-Item $setupPath).Length / 1MB, 2)
    Write-Host "Successfully built: $setupPath ($setupMB MB, version $appVersion)" -ForegroundColor Green
} else {
    Write-Warning "Inno Setup (ISCC.exe) not found; dist\Setup.exe was NOT built. Staged binaries are in dist\stage - install Inno Setup 6 and re-run build.ps1, or set INNO_ISCC to its path."
}
