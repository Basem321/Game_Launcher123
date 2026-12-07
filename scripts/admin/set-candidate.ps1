#Requires -RunAsAdministrator
<#
.SYNOPSIS
  Enables, disables, or inspects one adaptive tuning candidate for calibration.
  This is the exact command pair passed to adaptive-tuning-ab.ps1.

.DESCRIPTION
  Every mutation records the original value first, and Disable restores it:
  - dscp_game / dscp_offender: NetQoS ActiveStore policy (DSCP 46 / 8).
  - tcp_ack: HKLM interface TcpAckFrequency=1.
  - core_parking: active AC scheme CPMINCORES=100 via PowrProf.
  No other key, value, or policy is ever touched.

.EXAMPLE
  powershell -ExecutionPolicy Bypass -File .\scripts\admin\set-candidate.ps1 -Candidate tcp_ack -Action Enable
#>
param(
    [Parameter(Mandatory = $true)]
    [ValidateSet('dscp_game', 'dscp_offender', 'tcp_ack', 'core_parking')]
    [string]$Candidate,
    [ValidateSet('Enable', 'Disable', 'Status')]
    [string]$Action = 'Status',
    [string]$Exe = 'curl.exe',
    [string]$StateDir = (Join-Path $env:ProgramData 'RadialGuard\calibration')
)
$ErrorActionPreference = 'Stop'
$tcpAckValueName = 'TcpAckFrequency'

function Write-Step([string]$Message) {
    Write-Host "[$Candidate/$Action] $Message"
}

function Get-ActiveInterfaceGuid {
    $config = Get-NetIPConfiguration | Where-Object { $null -ne $_.IPv4DefaultGateway } | Select-Object -First 1
    if ($config -and $config.NetAdapter) { return [string]$config.NetAdapter.InterfaceGuid }
    $adapter = Get-NetAdapter | Where-Object Status -eq 'Up' | Sort-Object InterfaceMetric | Select-Object -First 1
    if (-not $adapter) { throw 'No active network adapter was found.' }
    return [string]$adapter.InterfaceGuid
}

function Get-DscpPolicyName {
    switch ($Candidate) {
        'dscp_game' { return 'RadialGuardCalibDscpGame' }
        'dscp_offender' { return 'RadialGuardCalibDscpOffender' }
        default { throw "No DSCP policy for $Candidate" }
    }
}

function Get-DscpValue {
    if ($Candidate -eq 'dscp_game') { return 46 }
    return 8
}

function Invoke-Dscp {
    $name = Get-DscpPolicyName
    $existing = Get-NetQosPolicy -Name $name -PolicyStore ActiveStore -ErrorAction SilentlyContinue
    if ($Action -eq 'Status') {
        [PSCustomObject]@{ candidate = $Candidate; enabled = ($null -ne $existing); policy = $name; dscp = Get-DscpValue }
        return
    }
    if ($null -ne $existing) {
        Remove-NetQosPolicy -Name $name -PolicyStore ActiveStore -Confirm:$false -ErrorAction Stop
        Write-Step "removed existing policy $name"
        if ($Action -eq 'Disable') {
            [PSCustomObject]@{ candidate = $Candidate; enabled = $false; policy = $name; dscp = Get-DscpValue }
            return
        }
    }
    if ($Action -eq 'Enable') {
        $app = if ($Candidate -eq 'dscp_game') { 'notepad.exe' } else { $Exe }
        New-NetQosPolicy -Name $name -PolicyStore ActiveStore -AppPathNameMatchCondition $app `
            -DSCPAction (Get-DscpValue) -Confirm:$false -ErrorAction Stop | Out-Null
        Write-Step "created policy $name for $app with DSCP $(Get-DscpValue)"
    }
    [PSCustomObject]@{
        candidate = $Candidate
        enabled = ($Action -eq 'Enable')
        policy = $name
        dscp = Get-DscpValue
    }
}

function Invoke-TcpAck {
    $guid = Get-ActiveInterfaceGuid
    $key = "HKLM:\SYSTEM\CurrentControlSet\Services\Tcpip\Parameters\Interfaces\$guid"
    if (-not (Test-Path -LiteralPath $key)) { throw "Interface registry key not found: $key" }
    $statePath = Join-Path $StateDir 'tcp_ack-state.json'
    $current = (Get-ItemProperty -LiteralPath $key -Name $tcpAckValueName -ErrorAction SilentlyContinue).$tcpAckValueName
    if ($Action -eq 'Status') {
        [PSCustomObject]@{
            candidate = $Candidate; enabled = ($current -eq 1); interface = $guid
            key = $key; value = $current
        }
        return
    }
    if ($Action -eq 'Enable') {
        if (-not (Test-Path -LiteralPath $statePath)) {
            New-Item -ItemType Directory -Force -Path $StateDir | Out-Null
            [PSCustomObject]@{
                key = $key; name = $tcpAckValueName
                existed = ($null -ne $current); value = $current; interface = $guid
            } | ConvertTo-Json | Set-Content -LiteralPath $statePath -Encoding UTF8
        }
        New-ItemProperty -LiteralPath $key -Name $tcpAckValueName -PropertyType DWord -Value 1 -Force | Out-Null
        Write-Step "set $tcpAckValueName=1 on $guid"
        [PSCustomObject]@{ candidate = $Candidate; enabled = $true; interface = $guid; value = 1 }
        return
    }
    if (-not (Test-Path -LiteralPath $statePath)) {
        Write-Step 'no saved original value; refusing to guess on Disable'
        [PSCustomObject]@{ candidate = $Candidate; enabled = ($current -eq 1); interface = $guid; value = $current; restored = $false }
        return
    }
    $saved = Get-Content -LiteralPath $statePath -Raw | ConvertFrom-Json
    if ($saved.existed) {
        New-ItemProperty -LiteralPath $saved.key -Name $saved.name -PropertyType DWord -Value ([uint32]$saved.value) -Force | Out-Null
    } else {
        Remove-ItemProperty -LiteralPath $saved.key -Name $saved.name -ErrorAction SilentlyContinue
    }
    Remove-Item -LiteralPath $statePath -Force
    Write-Step "restored original $tcpAckValueName (existed=$($saved.existed), value=$($saved.value))"
    [PSCustomObject]@{ candidate = $Candidate; enabled = $false; interface = $guid; restored = $true }
}

function Invoke-CoreParking {
    if (-not ('RgCalibrationPower' -as [type])) {
        Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class RgCalibrationPower {
    private static readonly Guid SubProcessor = new Guid("54533251-82be-4824-96c1-47b60b740d00");
    private static readonly Guid CoreParkingMinCores = new Guid("0cc5b647-c1df-4637-891a-dec35c318583");
    [DllImport("powrprof.dll", SetLastError = true)]
    private static extern uint PowerGetActiveScheme(IntPtr root, out IntPtr scheme);
    [DllImport("powrprof.dll", SetLastError = true)]
    private static extern uint PowerReadACValueIndex(IntPtr root, ref Guid scheme, ref Guid sub, ref Guid setting, out uint value);
    [DllImport("powrprof.dll", SetLastError = true)]
    private static extern uint PowerWriteACValueIndex(IntPtr root, ref Guid scheme, ref Guid sub, ref Guid setting, uint value);
    [DllImport("powrprof.dll", SetLastError = true)]
    private static extern uint PowerSetActiveScheme(IntPtr root, ref Guid scheme);
    [DllImport("kernel32.dll")]
    private static extern IntPtr LocalFree(IntPtr memory);
    private static Guid ActiveScheme() {
        IntPtr pointer;
        uint result = PowerGetActiveScheme(IntPtr.Zero, out pointer);
        if (result != 0) { throw new Exception("PowerGetActiveScheme failed: " + result); }
        try { return (Guid)Marshal.PtrToStructure(pointer, typeof(Guid)); }
        finally { LocalFree(pointer); }
    }
    public static uint Read() {
        Guid scheme = ActiveScheme();
        Guid sub = SubProcessor;
        Guid setting = CoreParkingMinCores;
        uint value;
        uint result = PowerReadACValueIndex(IntPtr.Zero, ref scheme, ref sub, ref setting, out value);
        if (result != 0) { throw new Exception("PowerReadACValueIndex failed: " + result); }
        return value;
    }
    public static void Write(uint value) {
        Guid scheme = ActiveScheme();
        Guid sub = SubProcessor;
        Guid setting = CoreParkingMinCores;
        uint result = PowerWriteACValueIndex(IntPtr.Zero, ref scheme, ref sub, ref setting, value);
        if (result != 0) { throw new Exception("PowerWriteACValueIndex failed: " + result); }
        result = PowerSetActiveScheme(IntPtr.Zero, ref scheme);
        if (result != 0) { throw new Exception("PowerSetActiveScheme failed: " + result); }
    }
}
'@
    }
    $statePath = Join-Path $StateDir 'core_parking-state.json'
    $current = [RgCalibrationPower]::Read()
    if ($Action -eq 'Status') {
        [PSCustomObject]@{ candidate = $Candidate; enabled = ($current -eq 100); value = $current }
        return
    }
    if ($Action -eq 'Enable') {
        if (-not (Test-Path -LiteralPath $statePath)) {
            New-Item -ItemType Directory -Force -Path $StateDir | Out-Null
            [PSCustomObject]@{ original = [uint32]$current } | ConvertTo-Json |
                Set-Content -LiteralPath $statePath -Encoding UTF8
        }
        [RgCalibrationPower]::Write(100)
        Write-Step 'set AC CPMINCORES=100'
        [PSCustomObject]@{ candidate = $Candidate; enabled = $true; value = 100 }
        return
    }
    if (-not (Test-Path -LiteralPath $statePath)) {
        Write-Step 'no saved original value; refusing to guess on Disable'
        [PSCustomObject]@{ candidate = $Candidate; enabled = ($current -eq 100); value = $current; restored = $false }
        return
    }
    $saved = Get-Content -LiteralPath $statePath -Raw | ConvertFrom-Json
    [RgCalibrationPower]::Write([uint32]$saved.original)
    Remove-Item -LiteralPath $statePath -Force
    Write-Step "restored original CPMINCORES=$($saved.original)"
    [PSCustomObject]@{ candidate = $Candidate; enabled = $false; restored = $true }
}

switch ($Candidate) {
    'dscp_game' { Invoke-Dscp }
    'dscp_offender' { Invoke-Dscp }
    'tcp_ack' { Invoke-TcpAck }
    'core_parking' { Invoke-CoreParking }
}
