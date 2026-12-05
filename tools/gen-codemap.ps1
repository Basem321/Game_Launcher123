<#
.SYNOPSIS
  Generates docs/CODEMAP.md for C# application and Rust workspace source files.
#>
param(
    [string]$SourceDir = "$PSScriptRoot\..\src",
    [string]$CratesDir = "$PSScriptRoot\..\crates",
    [string]$OutputFile = "$PSScriptRoot\..\docs\CODEMAP.md"
)

$root = (Resolve-Path "$PSScriptRoot\..").Path
$files = @(
    Get-ChildItem -Path $SourceDir -Filter *.cs -Recurse |
        Where-Object { $_.FullName -notmatch '\\(bin|obj|artifacts)\\' }
    Get-ChildItem -Path $CratesDir -Filter *.rs -Recurse |
        Where-Object {
            $_.FullName -match '\\src\\' -and
            $_.FullName -notmatch '\\(target|artifacts|tests)\\'
        }
) | Sort-Object FullName

$lines = [System.Collections.Generic.List[string]]::new()
$lines.Add('# Codebase Map (CODEMAP)')
$lines.Add('')
$csCount = @($files | Where-Object Extension -eq '.cs').Count
$rsCount = @($files | Where-Object Extension -eq '.rs').Count
$lines.Add("Generated on: $(Get-Date -Format 'yyyy-MM-dd HH:mm:ss') (C# source: $csCount; Rust source: $rsCount)")
$lines.Add('')
$lines.Add('| File | Lines | Purpose | Key Public APIs |')
$lines.Add('| :--- | :---: | :--- | :--- |')

foreach ($file in $files) {
    $rel = $file.FullName.Substring($root.Length).TrimStart('\', '/').Replace('\', '/')
    $content = Get-Content $file.FullName
    $lineCount = $content.Count
    $summary = ''

    if ($file.Extension -eq '.cs') {
        for ($i = 0; $i -lt [Math]::Min($content.Count, 30); $i++) {
            if ($content[$i] -match '<summary>(.*?)(</summary>)?$') {
                $summary = $matches[1].Trim()
                break
            }
        }
        $publicApis = @($content | Select-String -Pattern '^\s*public\s+(static\s+|sealed\s+|abstract\s+)?(class|interface|enum|struct|record)\s+([A-Za-z0-9_]+)' |
            ForEach-Object { $_.Matches[0].Groups[3].Value })
    } else {
        for ($i = 0; $i -lt [Math]::Min($content.Count, 24); $i++) {
            if ($content[$i] -match '^\s*//!?\s*(.+)$') {
                $summary = $matches[1].Trim()
                if ($summary) { break }
            }
            if ($content[$i].Trim() -and $content[$i] -notmatch '^\s*(//|/\*|\*)') { break }
        }
        $publicApis = @($content | Select-String -Pattern '^\s*pub(?:\([^)]*\))?\s+(?:(?:async|unsafe|const)\s+)*(?:fn|struct|enum|trait|type|mod)\s+([A-Za-z0-9_]+)' |
            ForEach-Object { $_.Matches[0].Groups[1].Value })
    }

    if ([string]::IsNullOrWhiteSpace($summary)) { $summary = $file.BaseName }
    $apiText = ($publicApis | Select-Object -Unique | Select-Object -First 5) -join ', '
    if ([string]::IsNullOrWhiteSpace($apiText)) { $apiText = '-' }
    $cleanSummary = $summary.Replace('|', '-').Trim()
    $lines.Add("| ``$rel`` | $lineCount | $cleanSummary | ``$apiText`` |")
}

$parent = Split-Path $OutputFile
if (-not (Test-Path $parent)) { New-Item -ItemType Directory -Path $parent -Force | Out-Null }
Set-Content -Path $OutputFile -Value $lines -Encoding utf8
Write-Host "Generated CODEMAP with $csCount C# and $rsCount Rust files at: $OutputFile" -ForegroundColor Green
