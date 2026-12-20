<#
.SYNOPSIS
  Owner-run Lower the Ping! direct-vs-relay UDP echo measurement (A/B).
.DESCRIPTION
  Invokes the launcher's built-in Measure path (100-1000 alternating samples
  per path) and appends the result to lower_ping_results.json. Requires the
  launcher to be configured with an imported, fingerprint-confirmed relay
  peer and lower_ping_remote enabled. Never run automatically by tests or CI.
  No ping improvement is claimed unless the stored results show it.
#>
param(
    [Parameter(Mandatory = $true)][string]$TargetHost,
    [Parameter(Mandatory = $true)][int]$TargetPort,
    [ValidateRange(100, 1000)][int]$Samples = 100,
    [string]$LauncherExe = "$env:ProgramFiles\RadialGuard\launcher-ui.exe"
)
$ErrorActionPreference = 'Stop'
if (-not (Test-Path -LiteralPath $LauncherExe)) {
    throw "launcher-ui.exe not found at $LauncherExe (pass -LauncherExe)."
}
$output = & $LauncherExe --lower-ping-ab "${TargetHost}:${TargetPort}" --samples $Samples
$exitCode = $LASTEXITCODE
$output | Write-Output
if ($exitCode -ne 0) { throw "Lower the Ping! A/B measurement failed (exit $exitCode)." }
$resultPath = Join-Path $env:APPDATA 'RadialLauncher\lower_ping_results.json'
if (Test-Path -LiteralPath $resultPath) {
    Write-Host "Stored measurements: $resultPath" -ForegroundColor Green
} else {
    Write-Warning "No lower_ping_results.json found at $resultPath"
}
