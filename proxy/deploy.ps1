#Requires -Version 5.1
<#
.SYNOPSIS
  Deploys the optional Radial Launcher media proxy (Cloudflare Worker) and,
  when the key environment variables are set, uploads them as Worker secrets.
.DESCRIPTION
  Reads secrets only from environment variables and pipes them to
  `wrangler secret put` on stdin. Values are never printed, logged, or
  written to disk. Requires an authenticated Wrangler session
  (`wrangler login` or CLOUDFLARE_API_TOKEN) and Node.js.
.EXAMPLE
  $env:IGDB_CLIENT_ID = '...'; $env:IGDB_CLIENT_SECRET = '...'; $env:STEAMGRIDDB_API_KEY = '...'
  powershell -ExecutionPolicy Bypass -File .\proxy\deploy.ps1
#>
param(
    [switch]$DeployOnly,
    [string]$Wrangler = 'wrangler'
)
$ErrorActionPreference = 'Stop'
$proxyDir = $PSScriptRoot

function Invoke-Wrangler([string[]]$Arguments, [string]$StdinValue) {
    $psi = [System.Diagnostics.ProcessStartInfo]::new()
    $psi.FileName = $Wrangler
    $psi.Arguments = ($Arguments -join ' ')
    $psi.WorkingDirectory = $proxyDir
    $psi.UseShellExecute = $false
    $psi.RedirectStandardOutput = $true
    $psi.RedirectStandardError = $true
    $psi.RedirectStandardInput = $true
    $proc = [System.Diagnostics.Process]::Start($psi)
    if ($null -ne $StdinValue) {
        $proc.StandardInput.WriteLine($StdinValue)
    }
    $proc.StandardInput.Close()
    $out = $proc.StandardOutput.ReadToEnd()
    $err = $proc.StandardError.ReadToEnd()
    $proc.WaitForExit()
    if ($proc.ExitCode -ne 0) {
        # Wrangler error output never contains secret values because secrets
        # are only ever written to stdin.
        throw "wrangler $($Arguments -join ' ') failed ($($proc.ExitCode)): $err"
    }
    return $out
}

if (-not (Get-Command $Wrangler -ErrorAction SilentlyContinue)) {
    throw "Wrangler was not found ('$Wrangler'). Install it with: npm install -g wrangler, then run: wrangler login"
}
if (-not (Test-Path (Join-Path $proxyDir 'wrangler.toml'))) {
    throw "proxy\wrangler.toml is missing next to deploy.ps1"
}

Write-Host "Deploying media proxy worker from $proxyDir ..." -ForegroundColor Cyan
$deployOut = Invoke-Wrangler @('deploy') $null
Write-Host $deployOut

$secrets = [ordered]@{
    IGDB_CLIENT_ID       = $env:IGDB_CLIENT_ID
    IGDB_CLIENT_SECRET   = $env:IGDB_CLIENT_SECRET
    STEAMGRIDDB_API_KEY  = $env:STEAMGRIDDB_API_KEY
    RADIAL_PROXY_TOKEN   = $env:RADIAL_PROXY_TOKEN
}
$configured = @()
if (-not $DeployOnly) {
    foreach ($name in $secrets.Keys) {
        $value = $secrets[$name]
        if ([string]::IsNullOrWhiteSpace($value)) {
            Write-Host "Skipping secret $name (environment variable is empty)." -ForegroundColor DarkGray
            continue
        }
        [void](Invoke-Wrangler @('secret', 'put', $name) $value)
        $configured += $name
        Write-Host "Uploaded Worker secret: $name" -ForegroundColor DarkGray
    }
}

if ($configured.Count -eq 0 -and -not $DeployOnly) {
    Write-Warning "No secret environment variables were set; the worker is deployed but cannot resolve games until IGDB/SteamGridDB secrets are added."
} else {
    Write-Host "Configured secrets: $($configured -join ', ')"
}
Write-Host ""
Write-Host "Next steps:" -ForegroundColor Cyan
Write-Host "  1. Copy the deployed base URL printed above (https://radial-launcher-media.<subdomain>.workers.dev)."
Write-Host "  2. Launcher: Settings -> Media Proxy URL (and optional token), or install with:"
Write-Host "     installer\install.ps1 -MediaProxyUrl 'https://radial-launcher-media.<subdomain>.workers.dev'"
Write-Host "  3. Health check: GET <base>/health -> {""ok"":true}"
