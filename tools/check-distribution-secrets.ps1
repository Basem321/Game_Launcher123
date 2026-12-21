# Distribution build guard: refuses to build a public release while
# developer-local compile-time API keys are non-empty in Secrets.rs.
# The script checks only whether string literals are empty; it never prints
# or logs key values.
param(
    [string]$SecretsPath = (Join-Path (Split-Path -Parent $PSScriptRoot) 'crates\media\src\Secrets.rs')
)
$ErrorActionPreference = 'Stop'

if (-not (Test-Path -LiteralPath $SecretsPath)) {
    Write-Host "Distribution secrets check: no compile-time Secrets.rs present (OK)."
    exit 0
}

$content = Get-Content -LiteralPath $SecretsPath -Raw
$pattern = '(?m)^\s*pub\s+const\s+([A-Za-z0-9_]+)\s*:\s*&str\s*=\s*"([^"]*)"\s*;'
$matches = [regex]::Matches($content, $pattern)
if ($matches.Count -eq 0) {
    Write-Host "Distribution secrets check: no compile-time key constants found (OK)."
    exit 0
}

$nonEmpty = @()
foreach ($match in $matches) {
    if ($match.Groups[2].Value.Trim().Length -gt 0) {
        $nonEmpty += $match.Groups[1].Value
    }
}
if ($nonEmpty.Count -gt 0) {
    [Console]::Error.WriteLine(
        "Distribution build refused: compile-time API keys are non-empty in crates\media\src\Secrets.rs (" +
        ($nonEmpty -join ', ') +
        "). Remove them from Secrets.rs; provider keys live only in the online media Worker (wrangler secret put)."
    )
    exit 1
}
Write-Host "Distribution secrets check passed: all compile-time key constants are empty."
exit 0
