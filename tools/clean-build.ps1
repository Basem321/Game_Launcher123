<#
.SYNOPSIS
  Removes Rust and .NET temporary build/test caches to reclaim disk space.
#>
$root = Split-Path -Parent $PSScriptRoot
$paths = @(
    (Join-Path $root 'target'),
    (Join-Path $root 'artifacts\bin'),
    (Join-Path $root 'artifacts\obj'),
    (Join-Path $root 'artifacts\test-data'),
    (Join-Path $root 'artifacts\publish'),
    (Join-Path $root 'artifacts\rust-app')
)

foreach ($path in $paths) {
    if (Test-Path $path) {
        Remove-Item -Recurse -Force $path -ErrorAction SilentlyContinue
        Write-Host "Removed: $path"
    }
}

$total = (Get-ChildItem $root -Recurse -Force -File -ErrorAction SilentlyContinue | Measure-Object Length -Sum).Sum
Write-Host ("Remaining workspace size: {0:N2} MB" -f ($total / 1MB))
