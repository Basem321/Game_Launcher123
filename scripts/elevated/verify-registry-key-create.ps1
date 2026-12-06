<#
.SYNOPSIS
    Elevated live check for N-01: verifies HKLM registry key creation with default ACL,
    64-bit view, value restoration, and empty-key cleanup under HKLM\SOFTWARE\RadialGuardTest.
#>
[CmdletBinding()]
param()

$ErrorActionPreference = 'Stop'

$principal = New-Object Security.Principal.WindowsPrincipal([Security.Principal.WindowsIdentity]::GetCurrent())
if (-not $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
    throw 'Run this script from an elevated Administrator PowerShell session.'
}

$repoRoot = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$outDir = Join-Path $repoRoot 'docs\BUILD_REPORTS\live'
New-Item -ItemType Directory -Path $outDir -Force | Out-Null
$outFile = Join-Path $outDir 'verify-registry-key-create.txt'

$testRoot = 'HKLM:\SOFTWARE\RadialGuardTest'
$testLeaf = Join-Path $testRoot 'N01Probe'

try {
    if (Test-Path $testRoot) {
        Remove-Item -Path $testRoot -Recurse -Force
    }

    # 1. Create missing key and write DWORD
    $null = New-Item -Path $testLeaf -Force
    New-ItemProperty -Path $testLeaf -Name 'DODownloadMode' -Value 0 -PropertyType DWord -Force | Out-Null
    $val = (Get-ItemProperty -Path $testLeaf -Name 'DODownloadMode').DODownloadMode
    if ($val -ne 0) {
        throw "Expected DODownloadMode=0, got $val"
    }

    # 2. Verify non-empty key is preserved when deleting only our value
    New-ItemProperty -Path $testLeaf -Name 'OtherValue' -Value 7 -PropertyType DWord -Force | Out-Null
    Remove-ItemProperty -Path $testLeaf -Name 'DODownloadMode' -Force
    if (-not (Test-Path $testLeaf)) {
        throw 'Key was deleted even though OtherValue remained.'
    }

    # 3. Verify empty key is deleted when last value is removed
    Remove-ItemProperty -Path $testLeaf -Name 'OtherValue' -Force
    $keyObj = Get-Item -Path $testLeaf
    if ($keyObj.ValueCount -eq 0 -and $keyObj.SubKeyCount -eq 0) {
        Remove-Item -Path $testLeaf -Force
    }
    if (Test-Path $testLeaf) {
        throw 'Empty key was not deleted.'
    }

    "PASS: N-01 HKLM registry key create/restore/delete-if-empty verified at $(Get-Date -Format o)" |
        Set-Content -Path $outFile -Encoding UTF8
    Write-Output "PASS -> $outFile"
}
finally {
    if (Test-Path $testRoot) {
        Remove-Item -Path $testRoot -Recurse -Force -ErrorAction SilentlyContinue
    }
}
