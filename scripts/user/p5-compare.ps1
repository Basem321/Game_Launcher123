$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

function Get-NormalizedName([string] $Name) {
    $lower = $Name.Trim().ToLowerInvariant()
    $normalized = [regex]::Replace($lower, '[\s._\\/:\-]+', ' ')
    return [regex]::Replace($normalized, '\s+', ' ').Trim()
}

function Add-ToGroups([hashtable] $Groups, [object] $Game) {
    $key = Get-NormalizedName ([string]$Game.Name)
    if (-not $Groups.ContainsKey($key)) {
        $Groups[$key] = [System.Collections.Generic.List[object]]::new()
    }
    $Groups[$key].Add($Game)
}

function Get-FieldValue([object] $Game, [string] $Field) {
    switch ($Field) {
        'provider' { return ([string]$Game.Source).Trim().ToLowerInvariant() }
        'install-present' { return -not [string]::IsNullOrWhiteSpace([string]$Game.InstallDir) }
        'exe-present' { return -not [string]::IsNullOrWhiteSpace([string]$Game.ExePath) }
        'appid' { return ([string]$Game.SteamAppId).Trim() }
    }
}

function Get-ReasonCode([string] $Provider, [string] $Field) {
    if ($Provider -eq 'FolderScan' -and $Field -like 'only-*') { return 'FOLDER_EXCLUSION_RULE' }
    if ($Provider -eq 'Registry' -and $Field -like 'only-*') { return 'OTHER' }
    return 'OTHER'
}

try {
    $repo = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
    $dotnetDll = Join-Path $repo 'artifacts\bin\RadialLauncher\release\RadialLauncher.dll'
    $rustExe = Join-Path $repo 'target\release\discovery-snapshot.exe'
    if (-not (Test-Path -LiteralPath $dotnetDll) -or -not (Test-Path -LiteralPath $rustExe)) {
        throw 'Release snapshot runners are missing.'
    }

    $csharpLines = @(& dotnet $dotnetDll --discovery-snapshot 2>$null)
    $csharpExit = $LASTEXITCODE
    $rustLines = @(& $rustExe 2>$null)
    $rustExit = $LASTEXITCODE
    if ($csharpExit -ne 0 -or $rustExit -ne 0) { throw 'A discovery runner failed.' }

    $csharpGames = @((($csharpLines -join [Environment]::NewLine) | ConvertFrom-Json))
    $rustGames = @((($rustLines -join [Environment]::NewLine) | ConvertFrom-Json))
    $csharpGroups = @{}
    $rustGroups = @{}
    foreach ($game in $csharpGames) { Add-ToGroups $csharpGroups $game }
    foreach ($game in $rustGames) { Add-ToGroups $rustGroups $game }

    $counts = @{}
    $keys = @($csharpGroups.Keys) + @($rustGroups.Keys) | Sort-Object -Unique
    foreach ($key in $keys) {
        $left = @($csharpGroups[$key] | Sort-Object Source, UniqueId)
        $right = @($rustGroups[$key] | Sort-Object Source, UniqueId)
        $pairs = [Math]::Min($left.Count, $right.Count)
        for ($index = 0; $index -lt $pairs; $index++) {
            foreach ($field in @('provider', 'install-present', 'exe-present', 'appid')) {
                if ((Get-FieldValue $left[$index] $field) -ne (Get-FieldValue $right[$index] $field)) {
                    $provider = if ($field -eq 'provider') { 'provider' } else { [string]$left[$index].Source }
                    $reason = Get-ReasonCode $provider $field
                    $groupKey = "$provider|$field|$reason"
                    if (-not $counts.ContainsKey($groupKey)) { $counts[$groupKey] = 0 }
                    $counts[$groupKey]++
                }
            }
        }
        for ($index = $pairs; $index -lt $left.Count; $index++) {
            $provider = [string]$left[$index].Source
            $field = 'only-csharp'
            $reason = Get-ReasonCode $provider $field
            $groupKey = "$provider|$field|$reason"
            if (-not $counts.ContainsKey($groupKey)) { $counts[$groupKey] = 0 }
            $counts[$groupKey]++
        }
        for ($index = $pairs; $index -lt $right.Count; $index++) {
            $provider = [string]$right[$index].Source
            $field = 'only-rust'
            $reason = Get-ReasonCode $provider $field
            $groupKey = "$provider|$field|$reason"
            if (-not $counts.ContainsKey($groupKey)) { $counts[$groupKey] = 0 }
            $counts[$groupKey]++
        }
    }

    $report = @(
        foreach ($groupKey in ($counts.Keys | Sort-Object)) {
            $parts = $groupKey.Split('|')
            [pscustomobject]@{
                provider = $parts[0]
                field = $parts[1]
                reason_code = $parts[2]
                count = $counts[$groupKey]
            }
        }
    )
    $json = ConvertTo-Json -InputObject $report -Depth 3
    $reportPath = Join-Path $repo 'docs\BUILD_REPORTS\P5_compare.json'
    [IO.File]::WriteAllText($reportPath, $json + [Environment]::NewLine, [Text.UTF8Encoding]::new($false))
}
catch {
    [Console]::Error.WriteLine('P5 comparison failed; raw snapshot data was not written.')
    exit 1
}
