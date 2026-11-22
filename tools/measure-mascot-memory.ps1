param(
    [Parameter(Mandatory = $true)]
    [ValidateSet('baseline', 'active', 'post-dispose')]
    [string]$Phase,
    [string]$Profile = '',
    [int]$Samples = 1,
    [int]$IntervalSeconds = 1,
    [string]$OutputPath = (Join-Path $env:TEMP 'RadialLauncher-mascot-memory.csv')
)

$appData = [Environment]::GetFolderPath([Environment+SpecialFolder]::ApplicationData)
$expectedFolder = [IO.Path]::GetFullPath((Join-Path $appData 'RadialLauncher\WebView2\EBWebView'))
$types = @('launcher', 'browser', 'renderer', 'gpu', 'utility')
$phaseLabel = if ([string]::IsNullOrWhiteSpace($Profile)) { $Phase } else { "$Phase-$Profile" }

for ($sample = 0; $sample -lt $Samples; $sample++) {
    $processes = Get-CimInstance Win32_Process -Filter "Name='msedgewebview2.exe'"
    $rows = foreach ($process in $processes) {
        $command = $process.CommandLine
        $folderMatch = [regex]::Match($command, '--user-data-dir=(?:"([^"]+)"|(\S+))')
        if (-not $folderMatch.Success) { continue }
        $folder = if ($folderMatch.Groups[1].Success) { $folderMatch.Groups[1].Value } else { $folderMatch.Groups[2].Value }
        if (-not [string]::Equals([IO.Path]::GetFullPath($folder), $expectedFolder, [StringComparison]::OrdinalIgnoreCase)) { continue }

        $type = 'browser'
        if ($command -match '--type=([^\s]+)') {
            $type = switch ($matches[1]) {
                'renderer' { 'renderer' }
                'gpu-process' { 'gpu' }
                'utility' { 'utility' }
                'crashpad-handler' { 'utility' }
                default { 'utility' }
            }
        }
        $memory = Get-Process -Id $process.ProcessId -ErrorAction SilentlyContinue
        if ($memory) {
            [pscustomobject]@{
                Type = $type
                ProcessId = $process.ProcessId
                PrivateBytes = [int64]$memory.PrivateMemorySize64
                WorkingSetBytes = [int64]$memory.WorkingSet64
            }
        }
    }
    $launcher = Get-CimInstance Win32_Process -Filter "Name='RadialLauncher.exe'" |
        Where-Object { $_.CommandLine -match '--mascot-(hidden-test|lifecycle-hidden-test)' }
    $rows += foreach ($process in $launcher) {
        $memory = Get-Process -Id $process.ProcessId -ErrorAction SilentlyContinue
        if ($memory) {
            [pscustomobject]@{
                Type = 'launcher'
                ProcessId = $process.ProcessId
                PrivateBytes = [int64]$memory.PrivateMemorySize64
                WorkingSetBytes = [int64]$memory.WorkingSet64
            }
        }
    }

    $now = [DateTime]::UtcNow.ToString('o')
    $snapshot = foreach ($type in $types) {
        $group = @($rows | Where-Object Type -eq $type)
        [pscustomobject]@{
            Utc = $now
            Phase = $phaseLabel
            Type = $type
            Processes = $group.Count
            PrivateMiB = [math]::Round((($group | Measure-Object PrivateBytes -Sum).Sum / 1MB), 1)
            WorkingSetMiB = [math]::Round((($group | Measure-Object WorkingSetBytes -Sum).Sum / 1MB), 1)
            ProcessIds = ($group.ProcessId -join ';')
        }
    }

    $snapshot | Tee-Object -Variable written | Format-Table -AutoSize
    if (Test-Path -LiteralPath $OutputPath) { $written | Export-Csv -LiteralPath $OutputPath -NoTypeInformation -Append }
    else { $written | Export-Csv -LiteralPath $OutputPath -NoTypeInformation }
    if ($sample + 1 -lt $Samples) { Start-Sleep -Seconds $IntervalSeconds }
}
