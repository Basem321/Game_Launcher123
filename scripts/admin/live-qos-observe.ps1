#Requires -RunAsAdministrator
<#
.SYNOPSIS
  Elevated live checks that need the system view: the adaptive QoS policies in
  the WMI ActiveStore, and the tunnel-adapter stand-down path.
.DESCRIPTION
  1) QoS: runs a synthetic download session and records every RG_* ActiveStore
     policy while the controller throttles and suspends, then confirms the
     policy is gone after Off.
  2) Tunnel: temporarily renames the disconnected TAP-Windows adapter so its
     friendly name matches the tunnel list, confirms the controller stands down
     with the VPN external cause, then restores the original name.
  No game, anti-cheat process, or protected app is involved.
.OUTPUTS
  docs\BUILD_REPORTS\adaptive\qos-observe-<stamp>.json
  docs\BUILD_REPORTS\adaptive\tunnel-adapter-<stamp>.json
#>
param(
    [string]$RepoRoot = (Split-Path -Parent (Split-Path -Parent $PSScriptRoot)),
    [string]$AdapterName = 'Ethernet 2',
    [string]$TunnelAlias = 'TAP-Windows VPN',
    [int]$DurationSeconds = 90,
    [switch]$SkipQos,
    [switch]$SkipTunnel
)
$ErrorActionPreference = 'Stop'
$outDir = Join-Path $RepoRoot 'docs\BUILD_REPORTS\adaptive'
New-Item -ItemType Directory -Force -Path $outDir | Out-Null
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$cli = Join-Path $env:ProgramFiles 'RadialGuard\guard-cli.exe'
if (-not (Test-Path $cli)) { throw "guard-cli not found at $cli" }

function Get-Status {
    return (& $cli status-json | Out-String) | ConvertFrom-Json
}

function Get-RgPolicies {
    # Static profile throttles are RG_Throttle_<exe>; adaptive actions applied by
    # the controller are RadialGuard-adaptive-<action-id>.
    return @(Get-NetQosPolicy -PolicyStore ActiveStore -ErrorAction SilentlyContinue |
        Where-Object { $_.Name -like 'RG_*' -or $_.Name -like 'RadialGuard-*' } |
        ForEach-Object { "$($_.Name)/throttle=$($_.ThrottleRate)/dscp=$($_.DSCPAction)" })
}

function Wait-Idle {
    for ($i = 0; $i -lt 20; $i++) {
        if (-not (Get-Status).active) { return }
        Start-Sleep -Milliseconds 500
    }
    throw 'session did not stop'
}

$checks = @()
function Add-Check {
    param([string]$Name, [bool]$Pass, [string]$Detail)
    $script:checks += [pscustomobject]@{ check = $Name; pass = $Pass; detail = $Detail }
    $tag = if ($Pass) { 'PASS' } else { 'FAIL' }
    Write-Host "[$tag] $Name : $Detail"
}

# ---- 1) ActiveStore QoS during a real download session ------------------
$qosResult = [pscustomobject]@{ generated_at = (Get-Date).ToString('o'); checks = @(); failed = 0; samples = @() }
$qosFile = Join-Path $outDir "qos-observe-$stamp.json"
if (-not $SkipQos) {
& $cli off 2>&1 | Out-Null
Wait-Idle
$qosSamples = [System.Collections.Generic.List[object]]::new()
$began = Get-Date
$job = Start-Job -ScriptBlock {
    param($Seconds)
    $end = (Get-Date).AddSeconds($Seconds)
    $total = 0L
    while ((Get-Date) -lt $end) {
        $left = [math]::Max(5, [int][math]::Ceiling(($end - (Get-Date)).TotalSeconds))
        $out = & "$env:SystemRoot\System32\curl.exe" -sS --noproxy '*' --max-time $left `
            -o NUL -w '%{size_download}' 'https://speed.cloudflare.com/__down?bytes=26214400' 2>$null
        if ("$out" -match '^\d+$') { $total += [int64]$out }
        Start-Sleep -Milliseconds 200
    }
    $total
} -ArgumentList $DurationSeconds
Start-Sleep -Milliseconds 1500
& $cli on --profile balanced --exe-hint notepad.exe | Out-Null

$sawThrottlePolicy = $false
$sawSuspend = $false
$deadline = (Get-Date).AddSeconds($DurationSeconds + 20)
while ((Get-Date) -lt $deadline) {
    $status = Get-Status
    $adaptive = $status.adaptive
    $policies = Get-RgPolicies
    $kinds = @($adaptive.actions | ForEach-Object { $_.kind })
    if ($policies.Count -gt 0) { $sawThrottlePolicy = $true }
    if ($kinds -contains 'suspend') { $sawSuspend = $true }
    $qosSamples.Add([pscustomobject]@{
            t_s          = [math]::Round(((Get-Date) - $began).TotalSeconds, 1)
            current_ms   = $adaptive.current_ms
            kinds        = $kinds -join ','
            rg_policies  = @($policies)
        })
    if ($sawSuspend -and $qosSamples.Count -gt 6) { break }
    Start-Sleep -Milliseconds 2000
}
$loadBytes = Receive-Job $job -Wait -ErrorAction SilentlyContinue | Select-Object -Last 1
Stop-Job $job -ErrorAction SilentlyContinue
Remove-Job $job -Force -ErrorAction SilentlyContinue
& $cli off 2>&1 | Out-Null
Wait-Idle
$afterPolicies = Get-RgPolicies

$adaptivePolicies = @($qosSamples | ForEach-Object { $_.rg_policies } | Where-Object { $_ -like 'RadialGuard-adaptive-*' } | Sort-Object -Unique)
$staticPolicies = @($qosSamples | ForEach-Object { $_.rg_policies } | Where-Object { $_ -like 'RG_*' } | Sort-Object -Unique)
Add-Check 'adaptive ActiveStore policy observed during the incident' ($adaptivePolicies.Count -gt 0) "adaptive=$(($adaptivePolicies) -join ',') static=$(($staticPolicies) -join ',')"
Add-Check 'stage 2 suspension reached' $sawSuspend "kinds=$(($qosSamples | ForEach-Object { $_.kinds } | Where-Object { $_ } | Sort-Object -Unique) -join ',')"
Add-Check 'no RG_* policy left after Off' ($afterPolicies.Count -eq 0) "after=$($afterPolicies -join ',')"

$qosResult = [pscustomobject]@{
    generated_at = (Get-Date).ToString('o')
    load_bytes   = $loadBytes
    checks       = $checks
    failed       = @($checks | Where-Object { -not $_.pass }).Count
    samples      = $qosSamples
}
$qosResult | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath $qosFile -Encoding UTF8
}

# ---- 2) tunnel adapter stand-down --------------------------------------
$tunnelChecks = @()
if ($SkipTunnel) {
    "skipping tunnel probe" | Out-Host
    return
}
$originalName = $AdapterName
$renamed = $false
$standDown = $null
try {
    $adapter = Get-NetAdapter -Name $AdapterName -ErrorAction Stop
    $originalName = $adapter.Name
    Rename-NetAdapter -Name $AdapterName -NewName $TunnelAlias -ErrorAction Stop
    $renamed = $true
    Start-Sleep -Seconds 2
    & $cli off 2>&1 | Out-Null
    Wait-Idle
    & $cli on --profile balanced --exe-hint notepad.exe | Out-Null
    # Poll: the stand-down note appears on the first controller tick that sees
    # the tunnel adapter, and the telemetry sampler runs once per second.
    $sawAdaptive = $false
    for ($i = 0; $i -lt 20; $i++) {
        Start-Sleep -Milliseconds 1000
        $status = Get-Status
        if ($null -ne $status.adaptive) { $sawAdaptive = $true }
        $standDown = $status.adaptive.external_cause
        if ($standDown) { break }
    }
    & $cli off 2>&1 | Out-Null
    Wait-Idle
    $tunnelChecks += [pscustomobject]@{
        check  = 'renamed adapter is visible to Windows'
        pass   = ((Get-NetAdapter -Name $TunnelAlias -ErrorAction SilentlyContinue) -ne $null)
        detail = "name=$TunnelAlias"
    }
    # NetworkInterface.Description exposes the device description, not the
    # connection alias, so the rename can only be checked through Get-NetAdapter.
    $tunnelChecks += [pscustomobject]@{
        check  = 'adaptive report present during the probe'
        pass   = $sawAdaptive
        detail = "adaptive=$sawAdaptive"
    }
    $tunnelChecks += [pscustomobject]@{
        check  = 'controller stands down on an active tunnel name'
        pass   = ($standDown -match 'VPN|tunnel')
        detail = "external_cause=$standDown"
    }
    $tunnelChecks += [pscustomobject]@{
        check  = 'stand-down takes no action'
        pass   = (@($status.adaptive.actions).Count -eq 0)
        detail = "actions=$(@($status.adaptive.actions).Count)"
    }
}
catch {
    $tunnelChecks += [pscustomobject]@{ check = 'tunnel rename fixture'; pass = $false; detail = $_.Exception.Message }
}
finally {
    if ($renamed) {
        Rename-NetAdapter -Name $TunnelAlias -NewName $originalName -ErrorAction SilentlyContinue
        Start-Sleep -Seconds 1
        $tunnelChecks += [pscustomobject]@{
            check  = 'adapter name restored'
            pass   = ((Get-NetAdapter -Name $originalName -ErrorAction SilentlyContinue) -ne $null)
            detail = "name=$originalName"
        }
    }
    & $cli off 2>&1 | Out-Null
}

$tunnelResult = [pscustomobject]@{
    generated_at = (Get-Date).ToString('o')
    checks       = $tunnelChecks
    failed       = @($tunnelChecks | Where-Object { -not $_.pass }).Count
}
$tunnelFile = Join-Path $outDir "tunnel-adapter-$stamp.json"
$tunnelResult | ConvertTo-Json -Depth 4 | Set-Content -LiteralPath $tunnelFile -Encoding UTF8
foreach ($entry in $tunnelChecks) {
    $tag = if ($entry.pass) { 'PASS' } else { 'FAIL' }
    Write-Host "[$tag] $($entry.check) : $($entry.detail)"
}
Write-Host "wrote $qosFile"
Write-Host "wrote $tunnelFile"
$failed = $qosResult.failed + $tunnelResult.failed
if ($failed -gt 0) { exit 1 }
