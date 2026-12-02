#Requires -RunAsAdministrator
<#
.SYNOPSIS  Uninstalls RadialGuard service and binaries (rolls back active Guard state first).
#>
param(
    [switch]$PurgeData
)
$ErrorActionPreference = 'Continue'

$svcName    = 'RadialGuard'
$installDir = Join-Path $env:ProgramFiles 'RadialGuard'
$dataDir    = Join-Path $env:ProgramData  'RadialGuard'
$cliExe     = Join-Path $installDir 'guard-cli.exe'

$svc = Get-Service $svcName -ErrorAction SilentlyContinue
if ($svc) {
    if ($svc.Status -eq 'Running' -and (Test-Path $cliExe)) {
        Write-Host 'Rolling back any active Guard changes...'
        & $cliExe off 2>$null
        if ($LASTEXITCODE -ne 0) {
            Write-Error "Refusing uninstall: guard-cli off failed with exit code $LASTEXITCODE; preserving journal."
            exit 1
        }
    }
    $journalPath = Join-Path $dataDir 'journal.json'
    if (Test-Path $journalPath) {
        try {
            $fs = [System.IO.File]::Open($journalPath, [System.IO.FileMode]::Open, [System.IO.FileAccess]::ReadWrite, [System.IO.FileShare]::None)
            $fs.Close()
        } catch {
            Write-Error "Refusing uninstall: $journalPath is still open or locked."
            exit 1
        }
    }
    if ($svc.Status -ne 'Stopped') {
        sc.exe stop $svcName | Out-Null
        $deadline = (Get-Date).AddSeconds(8)
        while ((Get-Date) -lt $deadline) {
            if ((Get-Service $svcName -ErrorAction SilentlyContinue).Status -eq 'Stopped') { break }
            Start-Sleep -Milliseconds 300
        }
    }
    $delOut = sc.exe delete $svcName 2>&1
    Write-Host "Service deleted: $delOut"
} else {
    Write-Host "Service $svcName not installed."
}

if (Test-Path $installDir) {
    Remove-Item $installDir -Recurse -Force -ErrorAction SilentlyContinue
    Write-Host "Removed $installDir"
}

if ($PurgeData -and (Test-Path $dataDir)) {
    Remove-Item $dataDir -Recurse -Force -ErrorAction SilentlyContinue
    Write-Host "Purged $dataDir"
}
