#Requires -RunAsAdministrator
<#
.SYNOPSIS  M3 verification: installs guard-service with ETW+ICMP telemetry, measures overhead, and verifies synthetic download attribution.
#>
$ErrorActionPreference = 'Continue'
$cli = Join-Path $env:ProgramFiles 'RadialGuard\guard-cli.exe'

function Log($msg) {
    Write-Host "$(Get-Date -Format 'HH:mm:ss')  $msg"
}

Log "===== STEP 1: Install updated guard-service with M3 Telemetry ====="
& (Join-Path $PSScriptRoot 'install.ps1')
if ($LASTEXITCODE -ne 0) { throw "install.ps1 failed" }

Log "===== STEP 2: Measure Telemetry Idle Overhead (5s settle) ====="
Start-Sleep 5
$p0 = Get-Process -Name 'guard-service'
$cpu0 = $p0.CPU
Start-Sleep 5
$p1 = Get-Process -Name 'guard-service'
$cpu1 = $p1.CPU
$cpuPct = [math]::Round((($cpu1 - $cpu0) / 5.0 / $env:NUMBER_OF_PROCESSORS) * 100.0, 3)
$pws = [math]::Round(((Get-Counter "\Process(guard-service)\Working Set - Private").CounterSamples[0].CookedValue) / 1MB, 2)
Log ("guard-service.exe PID=$($p1.Id)  PrivateWorkingSet=${pws}MB  WorkingSet=$([math]::Round($p1.WorkingSet64/1MB,2))MB  CPU=${cpuPct}%")

Log "===== STEP 3: Baseline Metrics (Idle) ====="
& $cli metrics

Log "===== STEP 4: Synthetic Download Attribution Test (curl.exe 25MB) ====="
$tmpFile = Join-Path $env:TEMP ("radialguard_m3_curl-" + [guid]::NewGuid().ToString('N') + ".bin")
Remove-Item $tmpFile -Force -ErrorAction SilentlyContinue
$curl = Start-Process -FilePath 'curl.exe' -ArgumentList "-s -o `"$tmpFile`" `"https://speed.cloudflare.com/__down?bytes=25000000`"" -PassThru -WindowStyle Hidden
try {
    Start-Sleep 3
    Log "Metrics during curl.exe (PID=$($curl.Id)) download:"
    & $cli metrics
} finally {
    if ($curl -and -not $curl.HasExited) { Stop-Process -Id $curl.Id -Force -ErrorAction SilentlyContinue }
    Remove-Item $tmpFile -Force -ErrorAction SilentlyContinue
}
