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

function Invoke-Download {
    param([string]$Url, [int]$DurationSeconds)
    $client = [System.Net.Http.HttpClient]::new()
    $client.Timeout = [TimeSpan]::FromSeconds(30)
    $total = 0L
    $deadline = [DateTime]::UtcNow.AddSeconds($DurationSeconds)
    try {
        while ([DateTime]::UtcNow -lt $deadline) {
            $response = $client.GetAsync($Url, [System.Net.Http.HttpCompletionOption]::ResponseHeadersRead).GetAwaiter().GetResult()
            $response.EnsureSuccessStatusCode() | Out-Null
            $stream = $response.Content.ReadAsStreamAsync().GetAwaiter().GetResult()
            $buffer = [byte[]]::new(65536)
            try {
                while ([DateTime]::UtcNow -lt $deadline) {
                    $read = $stream.Read($buffer, 0, $buffer.Length)
                    if ($read -le 0) { break }
                    $total += $read
                }
            } finally { $stream.Dispose(); $response.Dispose() }
        }
    } finally { $client.Dispose() }
    $total
}

function Invoke-Upload {
    param([string]$Url, [int]$PayloadBytes, [int]$DurationSeconds)
    $client = [System.Net.Http.HttpClient]::new()
    $client.Timeout = [TimeSpan]::FromSeconds(30)
    $payload = [byte[]]::new($PayloadBytes)
    ([System.Random]::new()).NextBytes($payload)
    $total = 0L
    $deadline = [DateTime]::UtcNow.AddSeconds($DurationSeconds)
    try {
        while ([DateTime]::UtcNow -lt $deadline) {
            $content = [System.Net.Http.ByteArrayContent]::new($payload)
            $response = $client.PostAsync($Url, $content).GetAwaiter().GetResult()
            $response.EnsureSuccessStatusCode() | Out-Null
            $total += $PayloadBytes
            $response.Dispose()
        }
    } finally { $client.Dispose() }
    $total
}

$jobs = [System.Collections.Generic.List[object]]::new()
if ($Direction -in @('download', 'both')) {
    $jobs.Add((Start-Job -ScriptBlock ${function:Invoke-Download} -ArgumentList "$base/__down?bytes=$DownloadBytes", $DurationSeconds | ForEach-Object { @{ Kind = 'download'; Job = $_ } }))
}
if ($Direction -in @('upload', 'both')) {
    $jobs.Add((Start-Job -ScriptBlock ${function:Invoke-Upload} -ArgumentList "$base/__up", $UploadBytes, $DurationSeconds | ForEach-Object { @{ Kind = 'upload'; Job = $_ } }))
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
