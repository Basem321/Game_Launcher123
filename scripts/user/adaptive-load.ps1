<#
.SYNOPSIS
  Generates sustained HTTP upload / download load for adaptive calibration.
  Prints measured bytes per second. No administrator rights needed.

.EXAMPLE
  powershell -ExecutionPolicy Bypass -File .\scripts\user\adaptive-load.ps1 `
    -Direction both -DurationSeconds 60
#>
param(
    [ValidateSet('upload', 'download', 'both')]
    [string]$Direction = 'both',
    [int]$DurationSeconds = 60,
    [string]$UrlBase = 'https://speed.cloudflare.com',
    [int]$DownloadBytes = 26214400,
    [int]$UploadBytes = 10485760
)
$ErrorActionPreference = 'Stop'
$base = $UrlBase.TrimEnd('/')
$curl = (Get-Command curl.exe -ErrorAction Stop).Source

function Invoke-Download {
    param([string]$Curl, [string]$Url, [int]$DurationSeconds)
    $total = 0L
    $deadline = [DateTime]::UtcNow.AddSeconds($DurationSeconds)
    while ([DateTime]::UtcNow -lt $deadline) {
        $remaining = [math]::Max(1, [int][math]::Ceiling(($deadline - [DateTime]::UtcNow).TotalSeconds))
        $out = & $Curl -sS --noproxy '*' --max-time $remaining -o NUL -w '%{size_download}' $Url 2>$null
        if ($out -match '^\d+$') { $total += [int64]$out }
        elseif ($LASTEXITCODE -ne 0) { break }
    }
    $total
}

function Invoke-Upload {
    param([string]$Curl, [string]$Url, [int]$PayloadBytes, [int]$DurationSeconds)
    $temp = [System.IO.Path]::GetTempFileName()
    $payload = [byte[]]::new($PayloadBytes)
    ([System.Random]::new()).NextBytes($payload)
    [System.IO.File]::WriteAllBytes($temp, $payload)
    $total = 0L
    $deadline = [DateTime]::UtcNow.AddSeconds($DurationSeconds)
    try {
        while ([DateTime]::UtcNow -lt $deadline) {
            $remaining = [math]::Max(1, [int][math]::Ceiling(($deadline - [DateTime]::UtcNow).TotalSeconds))
            $out = & $Curl -sS --noproxy '*' --max-time $remaining -o NUL -w '%{size_upload}' -X POST --data-binary "@$temp" $Url 2>$null
            if ($out -match '^\d+$') { $total += [int64]$out }
            elseif ($LASTEXITCODE -ne 0) { break }
        }
    } finally {
        Remove-Item -LiteralPath $temp -Force -ErrorAction SilentlyContinue
    }
    $total
}

$jobs = [System.Collections.Generic.List[object]]::new()
if ($Direction -in @('download', 'both')) {
    $jobs.Add(@{ Kind = 'download'; Job = (Start-Job -ScriptBlock ${function:Invoke-Download} -ArgumentList @($curl, "$base/__down?bytes=$DownloadBytes", $DurationSeconds)) })
}
if ($Direction -in @('upload', 'both')) {
    $jobs.Add(@{ Kind = 'upload'; Job = (Start-Job -ScriptBlock ${function:Invoke-Upload} -ArgumentList @($curl, "$base/__up", $UploadBytes, $DurationSeconds)) })
}

$started = Get-Date
$results = foreach ($entry in $jobs) {
    $bytes = Receive-Job -Job $entry.Job -Wait -AutoRemoveJob
    $elapsed = [math]::Max(1.0, ((Get-Date) - $started).TotalSeconds)
    [PSCustomObject]@{
        direction = $entry.Kind
        bytes = $bytes
        seconds = [math]::Round($elapsed, 2)
        bytes_per_second = [math]::Round($bytes / $elapsed, 0)
    }
}
$results | Format-Table -AutoSize | Out-Host
$results
