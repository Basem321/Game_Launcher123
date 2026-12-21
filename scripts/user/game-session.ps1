<#
.SYNOPSIS
  User-run helper that records Guard status and ping before/during/after a
  real game session as JSON that feeds docs/STATUS.md.
.DESCRIPTION
  Emits one JSON object to stdout (and optionally -OutFile). Gameplay memory
  and ping A/B measurements remain LIVE-PENDING until the owner runs this on
  a real game session; no result is invented here.
#>
param(
    [string]$CliExe = "$env:ProgramFiles\RadialGuard\guard-cli.exe",
    [string]$Label = 'session',
    [string]$OutFile = ''
)
$ErrorActionPreference = 'Stop'

if (-not (Test-Path -LiteralPath $CliExe)) {
    throw "guard-cli.exe not found at $CliExe"
}

$guardStatus = @(& $CliExe status 2>&1 | ForEach-Object { "$_" }) -join "`n"
$pingScript = Join-Path $PSScriptRoot 'ping-ab.ps1'
$pingOutput = @()
if (Test-Path -LiteralPath $pingScript) {
    $pingOutput = @(& $pingScript -Label $Label -Count 20 2>&1 | ForEach-Object { "$_" })
}
$result = [ordered]@{
    schema = 1
    label = $Label
    recordedAtUtc = (Get-Date).ToUniversalTime().ToString('o')
    status = 'LIVE-PENDING'
    guardStatus = $guardStatus
    pingAb = $pingOutput
    gameplayMemory = 'LIVE-PENDING'
    pingAbStatus = 'LIVE-PENDING'
    note = 'Owner-run session evidence; never produced by automated tests.'
}
$json = $result | ConvertTo-Json -Depth 5
if ($OutFile) {
    $dir = Split-Path -Parent $OutFile
    if ($dir -and -not (Test-Path -LiteralPath $dir)) { New-Item -ItemType Directory -Force -Path $dir | Out-Null }
    [System.IO.File]::WriteAllText($OutFile, $json, [System.Text.UTF8Encoding]::new($false))
}
$json
