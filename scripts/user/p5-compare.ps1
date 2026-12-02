$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

function Get-NormalizedName([string] $Name) {
    $lower = $Name.Trim().ToLowerInvariant()
    $normalized = [regex]::Replace($lower, '[\s._\\/:-]+', ' ')
    return [regex]::Replace($normalized, '\s+', ' ').Trim()
}

function Get-NameHash12([string] $Name) {
    $bytes = [Text.Encoding]::UTF8.GetBytes($Name)
    $sha = [Security.Cryptography.SHA256]::Create()
    try {
        return [BitConverter]::ToString($sha.ComputeHash($bytes)).Replace('-', '').Substring(0, 12)
    }
    finally {
        $sha.Dispose()
    }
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
        'app_id' { return ([string]$Game.SteamAppId).Trim() }
    }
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
    $csharpBySource = @{}
    $rustBySource = @{}
    foreach ($game in $csharpGames) {
        Add-ToGroups $csharpGroups $game
        $source = ([string]$game.Source).Trim()
        if (-not $csharpBySource.ContainsKey($source)) { $csharpBySource[$source] = 0 }
        $csharpBySource[$source]++
    }
    foreach ($game in $rustGames) {
        Add-ToGroups $rustGroups $game
        $source = ([string]$game.Source).Trim()
        if (-not $rustBySource.ContainsKey($source)) { $rustBySource[$source] = 0 }
        $rustBySource[$source]++
    }

    $differences = [System.Collections.Generic.List[object]]::new()
    $fieldCounts = @{ provider = 0; 'install-present' = 0; 'exe-present' = 0; app_id = 0 }
    $matched = 0
    $onlyCsharp = 0
    $onlyRust = 0
    $lnkMatched = 0
    $lnkOnlyCsharp = 0
    $lnkOnlyRust = 0
    $keys = @($csharpGroups.Keys) + @($rustGroups.Keys) | Sort-Object -Unique
    foreach ($key in $keys) {
        $left = @($csharpGroups[$key] | Sort-Object Source, UniqueId)
        $right = @($rustGroups[$key] | Sort-Object Source, UniqueId)
        $pairs = [Math]::Min($left.Count, $right.Count)
        $matched += $pairs
        for ($index = 0; $index -lt $pairs; $index++) {
            $leftGame = $left[$index]
            $rightGame = $right[$index]
            if (([string]$leftGame.LaunchTarget).EndsWith('.lnk', [StringComparison]::OrdinalIgnoreCase) -and
                ([string]$rightGame.LaunchTarget).EndsWith('.lnk', [StringComparison]::OrdinalIgnoreCase)) {
                $lnkMatched++
            }
            foreach ($field in @('provider', 'install-present', 'exe-present', 'app_id')) {
                $a = Get-FieldValue $leftGame $field
                $b = Get-FieldValue $rightGame $field
                if ($a -ne $b) {
                    $fieldCounts[$field]++
                    $provider = if ($field -eq 'provider') { "$($leftGame.Source)->$($rightGame.Source)" } else { [string]$leftGame.Source }
                    $differences.Add([pscustomobject]@{ provider = $provider; field = $field; name_sha256_12 = Get-NameHash12 $key })
                }
            }
        }
        for ($index = $pairs; $index -lt $left.Count; $index++) {
            $onlyCsharp++
            if (([string]$left[$index].LaunchTarget).EndsWith('.lnk', [StringComparison]::OrdinalIgnoreCase)) { $lnkOnlyCsharp++ }
            $differences.Add([pscustomobject]@{ provider = [string]$left[$index].Source; field = 'only-csharp'; name_sha256_12 = Get-NameHash12 $key })
        }
        for ($index = $pairs; $index -lt $right.Count; $index++) {
            $onlyRust++
            if (([string]$right[$index].LaunchTarget).EndsWith('.lnk', [StringComparison]::OrdinalIgnoreCase)) { $lnkOnlyRust++ }
            $differences.Add([pscustomobject]@{ provider = [string]$right[$index].Source; field = 'only-rust'; name_sha256_12 = Get-NameHash12 $key })
        }
    }

    $report = [ordered]@{
        status = 'COMPLETE'
        counts = [ordered]@{
            csharp_total = $csharpGames.Count
            rust_total = $rustGames.Count
            matched = $matched
            only_csharp = $onlyCsharp
            only_rust = $onlyRust
            lnk_csharp_total = @($csharpGames | Where-Object { ([string]$_.LaunchTarget).EndsWith('.lnk', [StringComparison]::OrdinalIgnoreCase) }).Count
            lnk_rust_total = @($rustGames | Where-Object { ([string]$_.LaunchTarget).EndsWith('.lnk', [StringComparison]::OrdinalIgnoreCase) }).Count
            lnk_matched = $lnkMatched
            lnk_only_csharp = $lnkOnlyCsharp
            lnk_only_rust = $lnkOnlyRust
            csharp_by_provider = $csharpBySource
            rust_by_provider = $rustBySource
            field_differences = $fieldCounts
        }
        differences = @($differences)
    }
    $json = ConvertTo-Json -InputObject $report -Depth 8
    $reportPath = Join-Path $repo 'docs\BUILD_REPORTS\P5_compare.json'
    [IO.File]::WriteAllText($reportPath, $json + [Environment]::NewLine, [Text.UTF8Encoding]::new($false))
}
catch {
    if ($env:RADIAL_P5_DIAGNOSTICS -eq '1') {
        [Console]::Error.WriteLine("P5 comparison failed; type=$($_.Exception.GetType().Name); line=$($_.InvocationInfo.ScriptLineNumber)")
    }
    else {
        [Console]::Error.WriteLine('P5 comparison failed; raw snapshot data was not written.')
    }
    exit 1
}
