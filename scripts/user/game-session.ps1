<#
.SYNOPSIS
  User-run helper to measure guard-agent/guard-service status before, during, and after a real game session.
#>
param(
    [string]$CliExe = "$env:ProgramFiles\RadialGuard\guard-cli.exe",
    [string]$Label = 'session'
)
$ErrorActionPreference = 'Stop'

if (-not (Test-Path $CliExe)) {
    throw "guard-cli.exe not found at $CliExe"
}

Write-Host "=== Guard Status ($Label) ==="
& $CliExe status
Write-Host "=== Baseline Ping ($Label) ==="
& (Join-Path $PSScriptRoot 'ping-ab.ps1') -Label $Label -Count 20
