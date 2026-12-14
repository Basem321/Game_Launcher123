#Requires -RunAsAdministrator
<#
.SYNOPSIS
  Validates one adaptive tuning A/B report and (only with -Apply) writes
  `%ProgramData%\RadialGuard\tuning_gate.json`. Requires administrator rights
  because the Guard data directory is ACL-protected.

.DESCRIPTION
  Fail-closed rules:
  - Candidate must be one of dscp_game, dscp_offender, tcp_ack, core_parking.
  - At least 3 rounds are required.
  - Every measured RTT target must improve by >= 10% (the hardcoded gate).
  - A missing/invalid report or any regression writes nothing.

.EXAMPLE
  powershell -ExecutionPolicy Bypass -File .\scripts\admin\calibrate-tuning.ps1 `
    -ReportPath .\docs\BUILD_REPORTS\adaptive\tuning-tcp_ack-20261206-120000.json -Apply
#>
param(
    [Parameter(Mandatory = $true)][string]$ReportPath,
    [string]$DataDir = (Join-Path $env:ProgramData 'RadialGuard'),
    [switch]$Apply
)
$ErrorActionPreference = 'Stop'
$allowed = @('dscp_game', 'dscp_offender', 'tcp_ack', 'core_parking')
$minRuns = 3
$minImprovement = 10.0

if (-not (Test-Path -LiteralPath $ReportPath)) { throw "Report not found: $ReportPath" }
$report = Get-Content -LiteralPath $ReportPath -Raw | ConvertFrom-Json
if ($report.candidate -notin $allowed) { throw "Candidate is not allowlisted: $($report.candidate)" }
if ([int]$report.rounds -lt $minRuns) { throw "Only $($report.rounds) rounds; $minRuns required" }
$summary = @($report.summary)
if ($summary.Count -eq 0) { throw 'Report has no RTT summary' }
$worst = ($summary | Measure-Object -Property improvement_pct -Minimum).Minimum
if ($null -eq $worst -or $worst -lt $minImprovement) {
    throw "Refusing to gate: worst target improvement $worst% is below $minImprovement%"
}

$gatePath = Join-Path $DataDir 'tuning_gate.json'
$gate = [PSCustomObject]@{
    dscp_game = $false
    dscp_offender = $false
    tcp_ack = $false
    core_parking = $false
    runs = [int]$report.rounds
    improvement_pct = [double]$worst
}
if (Test-Path -LiteralPath $gatePath) {
    $existing = Get-Content -LiteralPath $gatePath -Raw | ConvertFrom-Json
    foreach ($name in $allowed) {
        if ($existing.$name -eq $true) { $gate.$name = $true }
    }
    $gate.runs = [math]::Max([int]$existing.runs, [int]$report.rounds)
    $gate.improvement_pct = [math]::Max([double]$existing.improvement_pct, [double]$worst)
}
$gate.($report.candidate) = $true

Write-Host "Candidate: $($report.candidate)"
Write-Host "Rounds: $($report.rounds); worst target improvement: $worst%"
$gate | ConvertTo-Json | Out-Host
if (-not $Apply) {
    Write-Host "Dry run. Re-run with -Apply to write $gatePath"
    exit 0
}
New-Item -ItemType Directory -Force -Path $DataDir | Out-Null
# BUG-139: refuse to write the security gate into a directory whose
# ACL still grants write access to plain Users (unhardened/custom dir).
$dataAcl = Get-Acl $DataDir
$usersWrite = $dataAcl.Access | Where-Object {
    $_.IdentityReference -match 'Users' -and
    ($_.FileSystemRights -band [System.Security.AccessControl.FileSystemRights]::Write -ne 0 -or
     $_.FileSystemRights -band [System.Security.AccessControl.FileSystemRights]::FullControl -ne 0)
}
if ($usersWrite) { throw "Refusing to write tuning gate: $DataDir grants write access to Users; harden its ACL first (see installer/install.ps1)." }
if (Test-Path -LiteralPath $gatePath) {
    Copy-Item -LiteralPath $gatePath -Destination "$gatePath.bak" -Force
}
$temp = "$gatePath.tmp-" + [guid]::NewGuid().ToString('N')
# Windows PowerShell 5.1's -Encoding UTF8 writes a BOM. Write without one so
# the service's strict JSON parser reads the gate exactly as intended.
$json = $gate | ConvertTo-Json
[System.IO.File]::WriteAllText($temp, $json, [System.Text.UTF8Encoding]::new($false))
Move-Item -LiteralPath $temp -Destination $gatePath -Force
Write-Host "Wrote $gatePath (backup: $gatePath.bak if it existed)"
