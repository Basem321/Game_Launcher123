<#
.SYNOPSIS
  Generates docs/CODEMAP.md: one line per source file with purpose and primary public APIs.
#>
param(
    [string]$SourceDir = "$PSScriptRoot\..\src",
    [string]$OutputFile = "$PSScriptRoot\..\docs\CODEMAP.md"
)

$files = Get-ChildItem -Path $SourceDir -Filter *.cs -Recurse | Where-Object {
    $_.FullName -notmatch '\\(bin|obj|artifacts)\\'
} | Sort-Object FullName

$root = (Resolve-Path "$PSScriptRoot\..").Path
$lines = [System.Collections.Generic.List[string]]::new()
$lines.Add("# Codebase Map (CODEMAP)")
$lines.Add("")
$lines.Add("Generated on: $(Get-Date -Format 'yyyy-MM-dd HH:mm:ss')")
$lines.Add("")
$lines.Add("| File | Lines | Purpose | Key Public APIs |")
$lines.Add("| :--- | :---: | :--- | :--- |")

foreach ($file in $files) {
    $rel = $file.FullName.Substring($root.Length).TrimStart('\', '/').Replace('\', '/')
    $content = Get-Content $file.FullName
    $lineCount = $content.Count
    
    # Extract summary if present
    $summary = ""
    for ($i = 0; $i -lt [Math]::Min($content.Count, 30); $i++) {
        if ($content[$i] -match '<summary>(.*?)(</summary>)?$') {
            $summary = $matches[1].Trim()
            break
        }
    }
    if ([string]::IsNullOrWhiteSpace($summary)) {
        $summary = $file.BaseName
    }

    # Extract public types / methods
    $publicTypes = @($content | Select-String -Pattern '^\s*public\s+(static\s+|sealed\s+|abstract\s+)?(class|interface|enum|struct|record)\s+([A-Za-z0-9_]+)' | ForEach-Object { $_.Matches[0].Groups[3].Value })
    $typesStr = ($publicTypes -join ", ")
    if ([string]::IsNullOrWhiteSpace($typesStr)) { $typesStr = "-" }

    $cleanSummary = $summary.Replace('|', '-').Trim()
    $lines.Add("| ``$rel`` | $lineCount | $cleanSummary | ``$typesStr`` |")
}

$parent = Split-Path $OutputFile
if (-not (Test-Path $parent)) { New-Item -ItemType Directory -Path $parent -Force | Out-Null }
Set-Content -Path $OutputFile -Value $lines -Encoding utf8
Write-Host "Generated CODEMAP with $($files.Count) files at: $OutputFile" -ForegroundColor Green
