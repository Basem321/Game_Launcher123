<#
.SYNOPSIS
  Samples Private Working Set and Total Working Set (MB) by process name.
.EXAMPLE
  powershell -ExecutionPolicy Bypass -File .\scripts\user\mem-sample.ps1
#>
param(
    [string[]]$ProcessNames = @('guard-service', 'guard-agent', 'launcher-ui', 'RadialLauncher'),
    [int]$Samples = 1,
    [int]$IntervalSeconds = 1
)
$ErrorActionPreference = 'Stop'

for ($i = 1; $i -le $Samples; $i++) {
    $ts = (Get-Date).ToString('o')
    $perf = Get-CimInstance Win32_PerfFormattedData_PerfProc_Process -ErrorAction SilentlyContinue
    foreach ($name in $ProcessNames) {
        $procs = @(Get-Process -Name $name -ErrorAction SilentlyContinue)
        if ($procs.Count -eq 0) {
            Write-Output ("[{0}] {1}: not running" -f $ts, $name)
            continue
        }
        $privTotal = 0.0
        $wsTotal = 0.0
        foreach ($p in $procs) {
            $wsTotal += ($p.WorkingSet64 / 1MB)
            $row = $perf | Where-Object { $_.IDProcess -eq $p.Id } | Select-Object -First 1
            if ($row -and $null -ne $row.WorkingSetPrivate) {
                $privTotal += ([double]$row.WorkingSetPrivate / 1MB)
            }
        }
        Write-Output ("[{0}] {1} (count={2}): PrivateWS={3:F2} MB, TotalWS={4:F2} MB" -f $ts, $name, $procs.Count, $privTotal, $wsTotal)
    }
    if ($i -lt $Samples) { Start-Sleep -Seconds $IntervalSeconds }
}
