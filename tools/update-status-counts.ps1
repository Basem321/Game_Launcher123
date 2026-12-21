<#
.SYNOPSIS
  Runs the automated test suites and writes their counts into docs/STATUS.md
  between the TEST_COUNTS markers. Never hand-edit the counts.
#>
param(
    [string]$StatusFile = "$PSScriptRoot\..\docs\STATUS.md"
)

$ErrorActionPreference = 'Stop'
$root = (Resolve-Path "$PSScriptRoot\..").Path
Push-Location $root
try {
    # Windows PowerShell 5.1 turns native stderr into terminating errors when
    # ErrorActionPreference is Stop; relax it around native commands and check
    # $LASTEXITCODE explicitly instead.
    $ErrorActionPreference = 'Continue'
    Write-Host 'Running cargo test --workspace --release ...'
    $rustOut = & cargo test --workspace --release 2>&1 | ForEach-Object { "$_" }
    if ($LASTEXITCODE -ne 0) { throw "cargo test failed with exit code $LASTEXITCODE" }
    $rustPassed = 0; $rustFailed = 0; $rustIgnored = 0
    foreach ($line in $rustOut) {
        if ($line -match 'test result: (?:ok|FAILED)\. (\d+) passed; (\d+) failed; (\d+) ignored') {
            $rustPassed += [int]$Matches[1]
            $rustFailed += [int]$Matches[2]
            $rustIgnored += [int]$Matches[3]
        }
    }
    if ($rustPassed -eq 0) { throw 'No Rust test results were parsed.' }

    Write-Host 'Running node --test tools/test-*.mjs ...'
    $nodeOut = & node --test (Get-ChildItem -Path (Join-Path $root 'tools') -Filter 'test-*.mjs' | ForEach-Object { $_.FullName }) 2>&1 | ForEach-Object { "$_" }
    if ($LASTEXITCODE -ne 0) { throw "node tests failed with exit code $LASTEXITCODE" }
    $jsPassed = 0; $jsFailed = 0
    foreach ($line in $nodeOut) {
        if ($line -match '^\s*# pass (\d+)') { $jsPassed = [int]$Matches[1] }
        if ($line -match '^\s*# fail (\d+)') { $jsFailed = [int]$Matches[1] }
    }
    if ($jsPassed -eq 0) { throw 'No JavaScript test results were parsed.' }
    $jsFiles = (Get-ChildItem -Path (Join-Path $root 'tools') -Filter 'test-*.mjs').Count

    $block = @(
        '| Suite | Passed | Failed | Ignored |',
        '|---|---:|---:|---:|',
        ('| Rust workspace (`cargo test --workspace --release`) | {0} | {1} | {2} |' -f $rustPassed, $rustFailed, $rustIgnored),
        ('| JavaScript contract tests (`node --test tools/test-*.mjs`, {0} files) | {1} | {2} | 0 |' -f $jsFiles, $jsPassed, $jsFailed),
        ('| **Total** | **{0}** | **{1}** | **{2}** |' -f ($rustPassed + $jsPassed), ($rustFailed + $jsFailed), $rustIgnored),
        '',
        ("Last generated: {0} local." -f (Get-Date -Format 'yyyy-MM-dd HH:mm'))
    ) -join "`n"

    $statusPath = (Resolve-Path $StatusFile).Path
    $text = [System.IO.File]::ReadAllText($statusPath)
    $pattern = '(?s)(<!-- TEST_COUNTS_START -->).*?(<!-- TEST_COUNTS_END -->)'
    if ($text -notmatch $pattern) { throw 'TEST_COUNTS markers not found in docs/STATUS.md' }
    $updated = [regex]::Replace($text, $pattern, { param($m) "$($m.Groups[1].Value)`n$block`n$($m.Groups[2].Value)" })
    [System.IO.File]::WriteAllText($statusPath, $updated, (New-Object System.Text.UTF8Encoding($false)))
    Write-Host "Updated $statusPath (Rust $rustPassed, JS $jsPassed)."
}
finally {
    Pop-Location
}
