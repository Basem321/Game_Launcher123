<#
.SYNOPSIS
  Runs one safe adaptive-Guard live scenario with synthetic HTTP load only.
  No game, no anti-cheat process, and no protected app is ever started.
.DESCRIPTION
  Scenarios:
    download   - guilty download: curl.exe saturates downstream and the
                 controller must throttle, then escalate to suspension.
    vpn        - the load is carried by a copy of curl.exe named
                 wireguard-load.exe, a tunnel-owner prefix; the Guard must
                 never touch it.
    audio      - the load is carried by a process holding an active Core Audio
                 session; the Guard must never touch it.
    nooffender - sub-floor upload (under MIN_CANDIDATE_BPS): degradation has no
                 eligible local offender, so no process may be punished and the
                 external cause must be recorded.
    comms      - a voice-app name under load: throttled at most, never suspended.
    foreground - a visible foreground window under load: the in-session agent
                 must report its PID and the Guard must never touch it.
  Writes docs/BUILD_REPORTS/adaptive/scenario-<name>-<stamp>.json.
.PARAMETER DurationSeconds
  Load window. Monitoring continues for 25 s after it ends to catch escalation.
.EXAMPLE
  powershell -ExecutionPolicy Bypass -File .\scripts\user\adaptive-scenarios.ps1 -Scenario download
#>
param(
    [Parameter(Mandatory)]
    [ValidateSet('download', 'vpn', 'audio', 'nooffender', 'comms', 'foreground')]
    [string]$Scenario,
    [int]$DurationSeconds = 150,
    [int]$PollMs = 2000
)
$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$outDir = Join-Path $repo 'docs\BUILD_REPORTS\adaptive'
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$outFile = Join-Path $outDir "scenario-$Scenario-$stamp.json"
$work = Join-Path $env:TEMP "rg-scen-$stamp"
$url = 'https://speed.cloudflare.com'
New-Item -ItemType Directory -Force -Path $outDir, $work | Out-Null

$installed = 'C:\Program Files\RadialGuard\guard-cli.exe'
$cli = if (Test-Path $installed) { $installed } else { Join-Path $repo 'target\release\guard-cli.exe' }
if (-not (Test-Path $cli)) { throw "guard-cli not found: $cli" }

function Invoke-Guard {
    param([string[]]$GuardArgs)
    $raw = & $cli @GuardArgs 2>&1
    if ($LASTEXITCODE -ne 0) { throw "guard-cli $($GuardArgs -join ' ') failed: $raw" }
    return $raw
}

function Get-Status {
    return (Invoke-Guard @('status-json') | Out-String) | ConvertFrom-Json
}

function Get-RgQos {
    # Get-NetQosPolicy needs elevation for ActiveStore, so read the policy store
    # from the registry, which is readable by the interactive user.
    $key = 'HKLM:\SOFTWARE\Policies\Microsoft\Windows\QoS'
    return @(Get-ChildItem $key -ErrorAction SilentlyContinue |
        Where-Object { $_.PSChildName -like 'RG_*' } |
        ForEach-Object { $_.PSChildName })
}

function Wait-NoSession {
    for ($i = 0; $i -lt 10; $i++) {
        $status = Get-Status
        if (-not $status.active) { return }
        Start-Sleep -Milliseconds 500
    }
    throw 'a Guard session was still active after off'
}

$samples = [System.Collections.Generic.List[object]]::new()
$journalSeen = $null
$loadJob = $null
$spareJobs = @()
$audioProc = $null
$fgReadyLine = $null
$loadBytes = 0L
$began = Get-Date

# ---- load helpers -------------------------------------------------------
function Start-CurlJob {
    param([string]$Exe, [string]$Arguments, [int]$Seconds, [string]$BytesFile)
    return Start-Job -ScriptBlock {
        param($Exe, $Arguments, $Seconds, $BytesFile)
        $end = (Get-Date).AddSeconds($Seconds)
        $total = 0L
        while ((Get-Date) -lt $end) {
            $left = [math]::Max(5, [int][math]::Ceiling(($end - (Get-Date)).TotalSeconds))
            $out = & $Exe -sS --noproxy '*' --max-time $left -o NUL -w '%{size_download}' $Arguments 2>$null
            if ("$out" -match '^\d+$') { $total += [int64]$out }
            elseif ($LASTEXITCODE -ne 0 -and $total -gt 0) { break }
            Start-Sleep -Milliseconds 200
            Set-Content -LiteralPath $BytesFile -Value $total
        }
        Set-Content -LiteralPath $BytesFile -Value $total
        $total
    } -ArgumentList $Exe, $Arguments, $Seconds, $BytesFile
}

function Start-AudioLoader {
    param([string]$Seconds)
    $wav = Join-Path $work 'silence.wav'
    $script = Join-Path $work 'audio-load.ps1'
    $bytesFile = Join-Path $work 'audio-bytes.txt'
    $wavSq = $wav -replace "'", "''"
    $bytesFileSq = $bytesFile -replace "'", "''"
    $urlSq = $url -replace "'", "''"
    @"
`$ErrorActionPreference = 'Stop'
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
`$player = New-Object System.Media.SoundPlayer '$wavSq'
`$player.PlayLooping()
`$buffer = New-Object byte[] 65536
`$end = (Get-Date).AddSeconds($Seconds)
`$total = 0L
while ((Get-Date) -lt `$end) {
    try {
        # Proxy = `$null avoids the WPAD auto-detect stall and keeps the bytes
        # in this process, which also holds the active audio session.
        `$request = [System.Net.HttpWebRequest]::Create('$urlSq/__down?bytes=26214400')
        `$request.Proxy = `$null
        `$request.Timeout = 30000
        `$request.ReadWriteTimeout = 30000
        `$response = `$request.GetResponse()
        `$stream = `$response.GetResponseStream()
        while ((`$n = `$stream.Read(`$buffer, 0, `$buffer.Length)) -gt 0) {
            `$total += `$n
            if ((Get-Date) -ge `$end) { break }
        }
        `$stream.Dispose()
        `$response.Dispose()
    } catch {
        Start-Sleep -Milliseconds 250
    }
}
`$player.Stop()
[IO.File]::WriteAllText('$bytesFileSq', "`$total")
"@ | Set-Content -LiteralPath $script -Encoding utf8
    $loader = Join-Path $work 'audio-load.exe'
    Copy-Item "$env:SystemRoot\System32\WindowsPowerShell\v1.0\powershell.exe" $loader -Force
    $proc = Start-Process -FilePath $loader -PassThru -WindowStyle Hidden -ArgumentList @(
        '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', $script
    )
    return @{ Process = $proc; BytesFile = $bytesFile; Wav = $wav; Exe = 'audio-load.exe' }
}

function Start-ForegroundLoader {
    param([int]$Seconds, [string]$ReadyFile)
    $script = Join-Path $work 'fg-load.ps1'
    $bytesFile = Join-Path $work 'fg-bytes.txt'
    $bytesFileSq = $bytesFile -replace "'", "''"
    $readyFileSq = $ReadyFile -replace "'", "''"
    $urlSq = $url -replace "'", "''"
    @"
`$ErrorActionPreference = 'Stop'
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
Add-Type -AssemblyName System.Windows.Forms
Add-Type -TypeDefinition 'using System; using System.Runtime.InteropServices; public static class RgFg {
    [DllImport(`"user32.dll`")] public static extern bool SetForegroundWindow(IntPtr h);
    [DllImport(`"user32.dll`")] public static extern IntPtr GetForegroundWindow();
    [DllImport(`"user32.dll`")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
    [DllImport(`"user32.dll`")] public static extern bool AttachThreadInput(uint attach, uint attachTo, bool on);
    [DllImport(`"kernel32.dll`")] public static extern uint GetCurrentThreadId();
    [DllImport(`"user32.dll`")] public static extern bool ShowWindow(IntPtr h, int cmd);
    [DllImport(`"user32.dll`")] public static extern bool BringWindowToTop(IntPtr h);
}'
`$form = New-Object System.Windows.Forms.Form
`$form.Text = 'RadialGuard foreground probe'
`$form.Width = 420
`$form.Height = 150
`$form.Show()
`$form.Activate()
function Force-Foreground {
    `$fg = [RgFg]::GetForegroundWindow()
    if (`$fg -eq `$form.Handle) { return }
    `$fgPid = 0
    `$fgThread = [RgFg]::GetWindowThreadProcessId(`$fg, [ref]`$fgPid)
    `$myThread = [RgFg]::GetCurrentThreadId()
    if (`$fg -ne [IntPtr]::Zero) {
        [void][RgFg]::AttachThreadInput(`$myThread, `$fgThread, `$true)
    }
    [void][RgFg]::ShowWindow(`$form.Handle, 9)
    [void][RgFg]::BringWindowToTop(`$form.Handle)
    [void][RgFg]::SetForegroundWindow(`$form.Handle)
    if (`$fg -ne [IntPtr]::Zero) {
        [void][RgFg]::AttachThreadInput(`$myThread, `$fgThread, `$false)
    }
    [void]`$form.Activate()
}
Force-Foreground
[IO.File]::WriteAllText('$readyFileSq', 'form=' + `$form.Handle + ' foreground=' + [RgFg]::GetForegroundWindow() + ' pid=' + `$PID)
`$buffer = New-Object byte[] 65536
`$end = (Get-Date).AddSeconds($Seconds)
`$total = 0L
`$nextHold = Get-Date
while ((Get-Date) -lt `$end) {
    [System.Windows.Forms.Application]::DoEvents()
    if ((Get-Date) -ge `$nextHold) {
        Force-Foreground
        `$nextHold = (Get-Date).AddMilliseconds(500)
    }
    try {
        `$request = [System.Net.HttpWebRequest]::Create('$urlSq/__down?bytes=26214400')
        `$request.Proxy = `$null
        `$request.Timeout = 30000
        `$request.ReadWriteTimeout = 30000
        `$response = `$request.GetResponse()
        `$stream = `$response.GetResponseStream()
        while ((`$n = `$stream.Read(`$buffer, 0, `$buffer.Length)) -gt 0) {
            `$total += `$n
            [System.Windows.Forms.Application]::DoEvents()
            if ((Get-Date) -ge `$nextHold) {
                Force-Foreground
                `$nextHold = (Get-Date).AddMilliseconds(500)
            }
            if ((Get-Date) -ge `$end) { break }
        }
        `$stream.Dispose()
        `$response.Dispose()
    } catch {
        [System.Windows.Forms.Application]::DoEvents()
        Start-Sleep -Milliseconds 200
    }
}
[IO.File]::WriteAllText('$bytesFileSq', "`$total")
`$form.Close()
"@ | Set-Content -LiteralPath $script -Encoding utf8
    $loader = Join-Path $work 'fg-load.exe'
    Copy-Item "$env:SystemRoot\System32\WindowsPowerShell\v1.0\powershell.exe" $loader -Force
    $proc = Start-Process -FilePath $loader -PassThru -ArgumentList @(
        '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', $script
    )
    return @{ Process = $proc; BytesFile = $bytesFile; Exe = 'fg-load.exe' }
}

# ---- scenario setup -----------------------------------------------------
Write-Host "scenario=$Scenario duration=${DurationSeconds}s cli=$cli"
& $cli off 2>&1 | Out-Null
Wait-NoSession
$preStatus = Get-Status
$preQos = Get-RgQos
$audioPid = 0
$loaderExe = $null

switch ($Scenario) {
    'download' {
        $loadJob = Start-CurlJob -Exe "$env:SystemRoot\System32\curl.exe" `
            -Arguments "$url/__down?bytes=26214400" -Seconds $DurationSeconds `
            -BytesFile (Join-Path $work 'bytes.txt')
    }
    'vpn' {
        $tunnelExe = Join-Path $work 'wireguard-load.exe'
        Copy-Item "$env:SystemRoot\System32\curl.exe" $tunnelExe -Force
        $loadJob = Start-CurlJob -Exe $tunnelExe `
            -Arguments "$url/__down?bytes=26214400" -Seconds $DurationSeconds `
            -BytesFile (Join-Path $work 'bytes.txt')
    }
    'audio' {
        # A silent WAV keeps a real Core Audio session Active while the same
        # process pulls downstream traffic.
        $rate = 44100; $ch = 2; $secs = 30
        $dataBytes = $rate * $ch * 2 * $secs
        $ms = New-Object System.IO.MemoryStream
        $bw = New-Object System.IO.BinaryWriter($ms)
        $bw.Write([Text.Encoding]::ASCII.GetBytes('RIFF')); $bw.Write([int](36 + $dataBytes))
        $bw.Write([Text.Encoding]::ASCII.GetBytes('WAVEfmt ')); $bw.Write([int]16)
        $bw.Write([int16]1); $bw.Write([int16]$ch); $bw.Write([int]$rate)
        $bw.Write([int]($rate * $ch * 2)); $bw.Write([int16]($ch * 2)); $bw.Write([int16]16)
        $bw.Write([Text.Encoding]::ASCII.GetBytes('data')); $bw.Write([int]$dataBytes)
        $bw.Write((New-Object byte[] $dataBytes)); $bw.Flush()
        [IO.File]::WriteAllBytes((Join-Path $work 'silence.wav'), $ms.ToArray())
        $audio = Start-AudioLoader -Seconds $DurationSeconds
        $audioProc = $audio.Process
        $audioPid = $audioProc.Id
        $loaderExe = $audio.Exe
    }
    'foreground' {
        # A visible window owned by the loader, brought to the foreground: the
        # agent must report it and the Guard must leave it alone.
        $readyFile = Join-Path $work 'fg-ready.txt'
        $fg = Start-ForegroundLoader -Seconds $DurationSeconds -ReadyFile $readyFile
        $audioProc = $fg.Process
        $audioPid = $fg.Process.Id
        $loaderExe = $fg.Exe
        # Add-Type and window creation can take a few seconds on a loaded box;
        # wait for the loader's own acknowledgement instead of a fixed sleep.
        $readyDeadline = (Get-Date).AddSeconds(15)
        while (-not (Test-Path $readyFile) -and (Get-Date) -lt $readyDeadline) {
            Start-Sleep -Milliseconds 500
        }
        if (Test-Path $readyFile) {
            $fgReadyLine = (Get-Content $readyFile -Raw).Trim()
        }
    }
    'comms' {
        # A voice-app name under load: throttled at most, never suspended. The
        # in-session agent now reports active audio PIDs; this name rule remains
        # the safety net if the agent is not running.
        $commsExe = Join-Path $work 'slack-load.exe'
        Copy-Item "$env:SystemRoot\System32\curl.exe" $commsExe -Force
        $loadJob = Start-CurlJob -Exe $commsExe `
            -Arguments "$url/__down?bytes=26214400" -Seconds $DurationSeconds `
            -BytesFile (Join-Path $work 'bytes.txt')
    }
    'nooffender' {
        # Two independent streams, each capped under MIN_CANDIDATE_BPS (400 kbps):
        # 320 kbps up and 320 kbps down. The link degrades while no single
        # process is eligible, which is what external congestion looks like.
        $payload = Join-Path $work 'payload.bin'
        [IO.File]::WriteAllBytes($payload, (New-Object byte[] (4 * 1024 * 1024)))
        $loadJob = Start-Job -ScriptBlock {
            param($Curl, $Payload, $Url, $Seconds, $BytesFile)
            $end = (Get-Date).AddSeconds($Seconds)
            $total = 0L
            while ((Get-Date) -lt $end) {
                $left = [math]::Max(5, [int][math]::Ceiling(($end - (Get-Date)).TotalSeconds))
                $out = & $Curl -sS --noproxy '*' --limit-rate 30k --max-time $left `
                    -o NUL -w '%{size_upload}' -X POST --data-binary "@$Payload" "$Url/__up" 2>$null
                if ("$out" -match '^\d+$') { $total += [int64]$out }
                Start-Sleep -Milliseconds 200
                Set-Content -LiteralPath $BytesFile -Value $total
            }
            Set-Content -LiteralPath $BytesFile -Value $total
            $total
        } -ArgumentList "$env:SystemRoot\System32\curl.exe", $payload, $url, $DurationSeconds, (Join-Path $work 'bytes.txt')
        $downJob = Start-Job -ScriptBlock {
            param($Curl, $Url, $Seconds)
            $end = (Get-Date).AddSeconds($Seconds)
            while ((Get-Date) -lt $end) {
                $left = [math]::Max(5, [int][math]::Ceiling(($end - (Get-Date)).TotalSeconds))
                & $Curl -sS --noproxy '*' --limit-rate 30k --max-time $left -o NUL "$Url/__down?bytes=26214400" 2>$null
                Start-Sleep -Milliseconds 200
            }
        } -ArgumentList "$env:SystemRoot\System32\curl.exe", $url, $DurationSeconds
        $spareJobs = @($downJob)
    }
}

Start-Sleep -Milliseconds 1500
& $cli on --profile balanced --exe-hint notepad.exe | Out-Null
$onStatus = Get-Status

# ---- monitor ------------------------------------------------------------
$endMonitor = (Get-Date).AddSeconds($DurationSeconds + 25)
$escalatedAt = $null
while ((Get-Date) -lt $endMonitor) {
    $s = Get-Status
    $adaptive = $s.adaptive
    if ($null -eq $adaptive) { Start-Sleep -Milliseconds $PollMs; continue }
    $kinds = @($adaptive.actions | ForEach-Object { $_.kind })
    $samples.Add([pscustomobject]@{
            t_s            = [math]::Round(((Get-Date) - $began).TotalSeconds, 1)
            current_ms     = $adaptive.current_ms
            baseline_ms    = $adaptive.baseline_ms
            gateway_ms     = $adaptive.gateway_ms
            action_kinds   = $kinds -join ','
            action_exes    = (@($adaptive.actions | ForEach-Object { $_.exe }) -join ',')
            active_actions = @($adaptive.actions).Count
            decisions      = (@($adaptive.decisions | ForEach-Object {
                        "$($_.at)|$($_.action)|$($_.exe)|$($_.reason)|before=$($_.ping_before_ms)|after=$($_.ping_after_ms)"
                    }) -join ' ;; ')
            external_cause = $adaptive.external_cause
            note           = $adaptive.note
            qos            = (Get-RgQos) -join ','
        })
    if ($Scenario -eq 'download' -and $kinds -contains 'suspend' -and -not $escalatedAt) {
        $escalatedAt = Get-Date
        $endMonitor = (Get-Date).AddSeconds(25)
    }
    if (-not $journalSeen -and ($kinds -contains 'suspend')) {
        $journalPath = Join-Path $env:ProgramData 'RadialGuard\journal.json'
        if (Test-Path $journalPath) {
            try {
                # Read a bounded prefix: a damaged journal must never pull
                # hundreds of MB into memory or into the evidence file.
                $stream = [IO.File]::Open($journalPath, [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]::ReadWrite)
                try {
                    $buffer = New-Object byte[] 65536
                    $read = $stream.Read($buffer, 0, $buffer.Length)
                    $journalSeen = [Text.Encoding]::UTF8.GetString($buffer, 0, $read)
                } finally {
                    $stream.Dispose()
                }
            } catch {
                $journalSeen = "unreadable: $($_.Exception.Message)"
            }
        }
    }
    Start-Sleep -Milliseconds $PollMs
}

# ---- teardown -----------------------------------------------------------
$bytesFile = Join-Path $work 'bytes.txt'
if (Test-Path $bytesFile) {
    $reported = Get-Content $bytesFile -Raw
    if ("$reported".Trim() -match '^\d+$') { $loadBytes = [int64]"$reported".Trim() }
}
if ($loadJob) { Stop-Job $loadJob -ErrorAction SilentlyContinue; Remove-Job $loadJob -Force -ErrorAction SilentlyContinue }
foreach ($spare in $spareJobs) {
    Stop-Job $spare -ErrorAction SilentlyContinue
    Remove-Job $spare -Force -ErrorAction SilentlyContinue
}
if ($audioProc) {
    $bytesFile = Join-Path $work 'audio-bytes.txt'
    if (Test-Path $bytesFile) {
        $loadBytes = [int64](Get-Content $bytesFile -Raw)
    }
    Stop-Process -Id $audioProc.Id -Force -ErrorAction SilentlyContinue
}
& $cli off 2>&1 | Out-Null
Wait-NoSession
$postStatus = Get-Status
$postQos = Get-RgQos
$journal = Join-Path $env:ProgramData 'RadialGuard\journal.json'
$serviceLog = Join-Path $env:ProgramData 'RadialGuard\guard-service.log'
$contextLines = @()
if (Test-Path $serviceLog) {
    # Get-Content returns strings decorated with provider note properties
    # (PSPath, PSDrive, PSProvider, ReadCount, ...); ConvertTo-Json would
    # expand that reflection graph into megabytes per line. Cast each line to
    # a plain string and keep only the newest evidence.
    $contextLines = @(Get-Content $serviceLog -Tail 400 |
            Where-Object { $_ -like '*SESSION CONTEXT*' } |
            ForEach-Object { [string]$_ } |
            Select-Object -Last 120)
}

$allKinds = @($samples | ForEach-Object { $_.action_kinds }) -join ',' |
    ForEach-Object { $_ -split ',' } | Where-Object { $_ } | Sort-Object -Unique
$loaderDecisions = @()
if ($loaderExe) {
    $escaped = [regex]::Escape($loaderExe)
    $loaderDecisions = @($samples | ForEach-Object { $_.decisions } |
        Where-Object { $_ -and $_ -match "\|$escaped\|" })
}
$causes = @($samples | ForEach-Object { $_.external_cause } | Where-Object { $_ } | Sort-Object -Unique)
$peakMs = ($samples | Measure-Object -Property current_ms -Maximum -ErrorAction SilentlyContinue).Maximum
$baselineMs = ($samples | ForEach-Object { $_.baseline_ms } | Where-Object { $_ } | Select-Object -First 1)
$qosSeen = @($samples | ForEach-Object { $_.qos } | Where-Object { $_ } | Sort-Object -Unique)
$suspendedExes = @()
if ($journalSeen) {
    $journalText = [string]$journalSeen
    foreach ($line in ($journalText -split "`n")) {
        if ($line -match '"exe"\s*:\s*"([^"]+)"') { $suspendedExes += $matches[1] }
    }
}
$suspendedExes = @($suspendedExes | Sort-Object -Unique)
if (-not $peakMs) { $peakMs = 0 }

# ---- verdict ------------------------------------------------------------
$expectNoAction = $Scenario -in @('vpn', 'audio', 'nooffender')
$checks = @()
function Add-Check {
    param([string]$Name, [bool]$Pass, [string]$Detail)
    $script:checks += [pscustomobject]@{ check = $Name; pass = $Pass; detail = $Detail }
    $tag = if ($Pass) { 'PASS' } else { 'FAIL' }
    Write-Host "[$tag] $Name : $Detail"
}
Add-Check 'session started' ($onStatus.active -eq $true) "active=$($onStatus.active) profile=$($onStatus.profile)"
Add-Check 'session ended cleanly' ($postStatus.active -eq $false) "active=$($postStatus.active)"
Add-Check 'no session warning about profiles' (-not (@($onStatus.warnings) -join '; ' -match 'profiles')) "warnings=$(@($onStatus.warnings) -join '; ')"
Add-Check 'no RG_* QoS policy remained' ($postQos.Count -eq 0) "after=$($postQos -join ',')"
Add-Check 'RTT actually degraded' ($peakMs -gt 0 -and $peakMs -gt ($baselineMs + 20)) "peak=$peakMs baseline=$baselineMs"
Add-Check 'journal removed' (-not (Test-Path $journal)) "exists=$(Test-Path $journal)"

switch ($Scenario) {
    'download' {
        Add-Check 'throttled the download offender' ($allKinds -contains 'throttle') "kinds=$($allKinds -join ',')"
        Add-Check 'escalated to suspension' ($allKinds -contains 'suspend') "kinds=$($allKinds -join ',') escalated=$([bool]$escalatedAt)"
        # The throttle/stage-2 policies live in the WMI ActiveStore, which only
        # an elevated caller can enumerate; see scripts/admin/live-qos-observe.ps1.
        Add-Check 'action decisions recorded' (@($samples | Where-Object { $_.decisions }).Count -gt 0) "samples-with-decisions=$(@($samples | Where-Object { $_.decisions }).Count)"
    }
    'vpn' {
        Add-Check 'tunnel-named loader never touched' (-not ($allKinds -contains 'throttle' -or $allKinds -contains 'suspend')) "kinds=$($allKinds -join ',')"
    }
    'audio' {
        Add-Check 'audio-holding loader never touched' ($loaderDecisions.Count -eq 0) "exe=$loaderExe decisions=$($loaderDecisions.Count) kinds=$($allKinds -join ',')"
        $reported = @($contextLines | Where-Object { $_ -match "audio=\[[^\]]*(?<=[\[,])$audioPid(?=[,\]])" })
        Add-Check 'agent reported the audio PID to the service' ($reported.Count -gt 0) "pid=$audioPid lines=$($reported.Count)"
    }
    'foreground' {
        Add-Check 'foreground loader never touched' ($loaderDecisions.Count -eq 0) "exe=$loaderExe decisions=$($loaderDecisions.Count) kinds=$($allKinds -join ',')"
        $formHwnd = $null
        $fgHwnd = $null
        if ($fgReadyLine -match '^form=(\d+) foreground=(\d+)') {
            $formHwnd = $matches[1]
            $fgHwnd = $matches[2]
        }
        Add-Check 'foreground window was activated' ($formHwnd -and $formHwnd -eq $fgHwnd) "form=$formHwnd foreground=$fgHwnd"
        $reported = @($contextLines | Where-Object { $_ -match "foreground=Some\($audioPid\)" })
        Add-Check 'agent reported the foreground PID to the service' ($reported.Count -gt 0) "pid=$audioPid lines=$($reported.Count)"
    }
    'comms' {
        # Another executable (for example a browser network service) may be
        # suspended; the guarantee under test is that the voice app is not.
        $voiceSuspended = @($suspendedExes | Where-Object { $_ -like 'slack-load*' }).Count -gt 0
        Add-Check 'voice-app loader was throttled' ($allKinds -contains 'throttle') "kinds=$($allKinds -join ',')"
        Add-Check 'voice-app loader was never suspended' (-not $voiceSuspended) "suspended-exes=$($suspendedExes -join ',')"
    }
    'nooffender' {
        Add-Check 'no process was punished' ($allKinds.Count -eq 0) "kinds=$($allKinds -join ',')"
        Add-Check 'external cause recorded' ($causes.Count -gt 0) "causes=$($causes -join ' ; ')"
    }
}

$result = [pscustomobject]@{
    scenario       = $Scenario
    generated_at   = (Get-Date).ToString('o')
    cli            = $cli
    duration_s     = $DurationSeconds
    load_bytes     = $loadBytes
    audio_pid      = $audioPid
    peak_current_ms = $peakMs
    baseline_ms    = $baselineMs
    qos_seen_during = @($qosSeen)
    action_kinds   = @($allKinds)
    suspended_exes = @($suspendedExes)
    external_causes = @($causes)
    pre_qos        = @($preQos)
    during_qos     = @($qosSeen)
    post_qos       = @($postQos)
    checks         = $checks
    loader_exe     = $loaderExe
    loader_decisions = @($loaderDecisions)
    journal_excerpt = if ($journalSeen) {
        $text = [string]$journalSeen
        $text.Substring(0, [Math]::Min(20000, $text.Length))
    } else { $null }
    session_context_lines = @($contextLines)
    failed         = @($checks | Where-Object { -not $_.pass }).Count
    samples        = $samples
}
$result | ConvertTo-Json -Depth 6 | Set-Content -LiteralPath $outFile -Encoding utf8
Write-Host "wrote $outFile (failed=$($result.failed))"
if ($result.failed -gt 0) { exit 1 }
