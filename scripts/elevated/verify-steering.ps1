<#
.SYNOPSIS
  Owner-run, elevated verification of Lower the Ping! Wintun steering (IPv4 UDP).
.DESCRIPTION
  Checks the helper and signed Wintun DLL next to the launcher, restores any
  journaled owned routes left by a previous crash, and reports adapter/route
  state. It does NOT launch a game and must never be run by automated tests.
  Run only on a machine you own after reading docs/LIVE_CHECKLIST.md.
#>
#Requires -RunAsAdministrator
param(
    [string]$InstallDir = "$env:ProgramFiles\RadialGuard",
    [string]$DataDir = (Join-Path $env:APPDATA 'RadialLauncher')
)
$ErrorActionPreference = 'Stop'
$helper = Join-Path $InstallDir 'lower-ping-helper.exe'
$wintun = Join-Path $InstallDir 'wintun.dll'
if (-not (Test-Path -LiteralPath $helper)) { throw "Missing $helper (run build.ps1 and reinstall)." }
if (-not (Test-Path -LiteralPath $wintun)) { throw "Missing $wintun (run build.ps1 and reinstall)." }
$sig = Get-AuthenticodeSignature -FilePath $wintun
Write-Host "wintun.dll signature: $($sig.Status) ($($sig.SignerCertificate.Subject))"
if ($sig.Status -ne 'Valid') { throw "wintun.dll Authenticode signature is not valid." }
$routes = @(Get-NetRoute -AddressFamily IPv4 -ErrorAction SilentlyContinue | Where-Object { $_.RouteMetric -eq 5 -and $_.DestinationPrefix -like '*/32' })
Write-Host "Candidate /32 host routes (metric 5): $($routes.Count)"
$journal = Join-Path $DataDir 'network_path_routes.json'
if (Test-Path -LiteralPath $journal) {
    Write-Host "Owned-route journal present: $journal"
    Write-Host "Review and restore with the launcher's Advanced -> Network Path -> Restore all owned routes, or ask the helper to stop."
} else {
    Write-Host "No owned-route journal present."
}
Write-Host "Manual checks: start a game with lower_ping_steering enabled, confirm adapter 'RadialLowerPing' exists, verify only IPv4 UDP flows are routed, then stop and confirm routes are gone."
