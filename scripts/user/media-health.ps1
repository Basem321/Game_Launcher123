# Prints a read-only JSON media health summary from the launcher binary.
# Usage: powershell -ExecutionPolicy Bypass -File .\scripts\user\media-health.ps1 [-Exe <launcher-ui.exe>] [-OutFile <path>]
param(
    [string]$Exe = '',
    [string]$OutFile = ''
)
$ErrorActionPreference = 'Stop'

if (-not $Exe) {
    $root = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
    foreach ($candidate in @(
        (Join-Path $root 'dist\stage\launcher-ui.exe'),
        (Join-Path $root 'target\release\launcher-ui.exe'),
        (Join-Path $env:ProgramFiles 'RadialGuard\launcher-ui.exe')
    )) {
        if (Test-Path -LiteralPath $candidate) { $Exe = $candidate; break }
    }
}
if (-not $Exe -or -not (Test-Path -LiteralPath $Exe)) {
    throw "launcher-ui.exe not found. Build with 'cargo build --workspace --release' or pass -Exe <path>."
}

$json = & $Exe --media-health
if ($LASTEXITCODE -ne 0) { throw "launcher-ui --media-health failed ($LASTEXITCODE)" }
$text = ($json -join [Environment]::NewLine).Trim()
try { $data = $text | ConvertFrom-Json } catch { throw "launcher-ui --media-health did not return valid JSON." }

if ($OutFile) {
    $dir = Split-Path -Parent $OutFile
    if ($dir) { New-Item -ItemType Directory -Force -Path $dir | Out-Null }
    [System.IO.File]::WriteAllText($OutFile, $text, [System.Text.UTF8Encoding]::new($false))
    Write-Host "Media health JSON written to $OutFile"
}

Write-Host "Media health (read-only; no keys or secret URLs are included):"
Write-Host "  Data dir            : $($data.dataDir)"
Write-Host "  Library games       : $($data.libraryGames)"
Write-Host "  Card originals      : $($data.artworkOriginals) (sidecars $($data.artworkSidecars), fail records $($data.cardFailRecords))"
Write-Host "  Wide hero cached    : $($data.heroCached) (active backoff retries: $($data.heroBackoffActive))"
Write-Host "  Providers configured: IGDB=$($data.providers.igdbConfigured) SteamGridDB=$($data.providers.steamGridDbConfigured) MediaProxy=$($data.providers.mediaProxyConfigured)"
if ($data.heroRetries.Count -gt 0) {
    Write-Host "  Pending hero retries:"
    foreach ($retry in $data.heroRetries) {
        Write-Host "    $($retry.stem): kind=$($retry.kind) attempts=$($retry.attempts) longCache=$($retry.longCache)"
    }
}
Write-Host "  Retry policy        : backoff $($data.retryPolicy.backoffMinutes -join '/') min, cap $($data.retryPolicy.capMinutes) min; 429/network long cache=$($data.retryPolicy.rateLimitedOrNetworkLongCache)"
