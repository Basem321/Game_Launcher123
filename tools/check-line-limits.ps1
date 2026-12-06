<#
.SYNOPSIS
    Verifies that no Rust or non-vendored JS source file under crates/ reaches 300+ lines.
#>
[CmdletBinding()]
param(
    [int]$MaxLines = 299
)

$ErrorActionPreference = 'Stop'
$repoRoot = Split-Path -Parent $PSScriptRoot
$cratesDir = Join-Path $repoRoot 'crates'

$violations = Get-ChildItem -Path $cratesDir -Include *.rs,*.js -Recurse |
    Where-Object {
        $_.Name -ne 'hls.min.js' -and
        $_.FullName -notmatch '\\gen\\|\\target\\'
    } |
    ForEach-Object {
        $count = (Get-Content -LiteralPath $_.FullName).Count
        if ($count -gt $MaxLines) {
            [PSCustomObject]@{
                Lines = $count
                Path  = $_.FullName.Substring($repoRoot.Length + 1)
            }
        }
    }

if ($violations) {
    $violations | Format-Table -AutoSize | Out-String | Write-Error
    exit 1
}

Write-Output "PASS: All Rust and non-vendored JS files under crates/ are <= $MaxLines lines."
