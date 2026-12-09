<#
.SYNOPSIS
  Verifies that a non-elevated user cannot create an additional instance of the
  RadialGuard named pipes (pipe squatting).
.DESCRIPTION
  Attempts to create NamedPipeServerStream instances with the service pipe names.
  A standard user token lacks FILE_CREATE_PIPE_INSTANCE on the service SDDL, so
  every attempt must fail with access denied. Run from a non-elevated session.
  Writes evidence to docs/BUILD_REPORTS/live/pipe-squat-<stamp>.json.
.EXAMPLE
  powershell -ExecutionPolicy Bypass -File .\scripts\user\verify-pipe-squat.ps1
#>
[CmdletBinding()]
param(
    [string]$RepoRoot,
    [string[]]$PipeNames = @('RadialGuard', 'RadialGuardEvents', 'RadialGuardAgent')
)
$ErrorActionPreference = 'Stop'
if (-not $RepoRoot) {
    $RepoRoot = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
}

$identity = [Security.Principal.WindowsIdentity]::GetCurrent()
$principal = New-Object Security.Principal.WindowsPrincipal($identity)
if ($principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
    throw 'Run this check from a non-elevated (medium-integrity) session; an elevated admin token is not representative.'
}

$present = @(Get-ChildItem -LiteralPath '\\.\pipe\' -ErrorAction Stop | ForEach-Object { $_.Name })
foreach ($name in $PipeNames) {
    if ($present -notcontains $name) {
        throw "Pipe '$name' is not present. Start RadialGuard and guard-agent before running this check."
    }
}

$results = foreach ($name in $PipeNames) {
    $server = $null
    $blocked = $false
    $errorType = $null
    $errorMessage = $null
    try {
        $server = New-Object System.IO.Pipes.NamedPipeServerStream(
            $name,
            [System.IO.Pipes.PipeDirection]::InOut,
            1,
            [System.IO.Pipes.PipeTransmissionMode]::Byte,
            [System.IO.Pipes.PipeOptions]::None)
        $errorType = 'SQUAT_SUCCEEDED'
        $errorMessage = 'A second pipe instance was created.'
    } catch {
        $blocked = $true
        $inner = $_.Exception
        while ($inner.InnerException) { $inner = $inner.InnerException }
        $errorType = $inner.GetType().Name
        $errorMessage = $inner.Message
    } finally {
        if ($server) { $server.Dispose() }
    }
    [pscustomobject]@{
        pipe = "\\.\pipe\$name"
        blocked = $blocked
        error_type = $errorType
        error_message = $errorMessage
    }
}

$failed = @($results | Where-Object { -not $_.blocked })
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$liveDir = Join-Path $RepoRoot 'docs\BUILD_REPORTS\live'
New-Item -ItemType Directory -Force -Path $liveDir | Out-Null
$outPath = Join-Path $liveDir "pipe-squat-$stamp.json"

[pscustomobject]@{
    check = 'Pipe squatting (non-elevated user)'
    generated_at = (Get-Date).ToString('o')
    user = 'non-elevated-user'
    elevated_admin = $false
    pipes = @($results)
    passed = ($failed.Count -eq 0)
} | ConvertTo-Json -Depth 4 | Set-Content -LiteralPath $outPath -Encoding UTF8

$results | Format-Table -AutoSize
Write-Output "Evidence: $outPath"
if ($failed.Count -ne 0) { exit 1 }
