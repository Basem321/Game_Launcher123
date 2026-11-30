#Requires -RunAsAdministrator
param([Parameter(Mandatory = $true)][string]$SignalDir)
$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent $PSScriptRoot
$installDir = Join-Path $env:ProgramFiles 'RadialGuard'
$dataDir = Join-Path $env:ProgramData 'RadialGuard'
$serviceName = 'RadialGuard'
$serviceNames = @('BITS', 'wuauserv', 'UsoSvc')
$doKeyPath = 'SOFTWARE\Policies\Microsoft\Windows\DeliveryOptimization'
$serviceKeyPath = 'SYSTEM\CurrentControlSet\Services\RadialGuard'
$binaries = @('guard-service.exe', 'guard-cli.exe', 'guard-agent.exe')
$dataFiles = @('config.json', 'catalog.json', 'profiles.json', 'journal.json', 'journal.json.tmp', 'guard-service.log')
$cli = Join-Path $installDir 'guard-cli.exe'
$restoreErrors = [Collections.Generic.List[string]]::new()
$snapshotReady = $false
$gameStartedSeen = $false
$finished = $false

function Write-Signal([string]$name, $value) {
    [IO.File]::WriteAllText((Join-Path $SignalDir $name), ($value | ConvertTo-Json -Depth 10), [Text.UTF8Encoding]::new($false))
}
function Wait-Signal([string]$name, [int]$seconds) {
    $path = Join-Path $SignalDir $name
    $until = [DateTime]::UtcNow.AddSeconds($seconds)
    while (-not (Test-Path -LiteralPath $path)) {
        if (Test-Path -LiteralPath (Join-Path $SignalDir 'abort')) { throw 'Operator requested safe abort.' }
        if ([DateTime]::UtcNow -gt $until) { throw "Timed out waiting for $name." }
        Start-Sleep -Milliseconds 250
    }
    Get-Content -LiteralPath $path -Raw | ConvertFrom-Json
}
function Get-ServiceOriginal([string]$name) {
    $svc = Get-CimInstance Win32_Service -Filter "Name='$name'" -ErrorAction Stop
    if (-not $svc) { throw "Required service is absent: $name" }
    $key = [Microsoft.Win32.Registry]::LocalMachine.OpenSubKey("SYSTEM\CurrentControlSet\Services\$name")
    try {
        $values = @($key.GetValueNames())
        [pscustomobject]@{ Name=$name; State=$svc.State; Start=[int]$key.GetValue('Start'); DelayedExists=($values -contains 'DelayedAutoStart'); Delayed=if($values -contains 'DelayedAutoStart'){[int]$key.GetValue('DelayedAutoStart')}else{$null} }
    } finally { $key.Dispose() }
}
function Get-DoOriginal([string]$name) {
    $key = [Microsoft.Win32.Registry]::LocalMachine.OpenSubKey($doKeyPath)
    if (-not $key) { return [pscustomobject]@{Name=$name;KeyExists=$false;Exists=$false;Kind=$null;Value=$null} }
    try {
        $names = @($key.GetValueNames())
        if ($names -notcontains $name) { return [pscustomobject]@{Name=$name;KeyExists=$true;Exists=$false;Kind=$null;Value=$null} }
        [pscustomobject]@{Name=$name;KeyExists=$true;Exists=$true;Kind=$key.GetValueKind($name).ToString();Value=$key.GetValue($name,$null,[Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames)}
    } finally { $key.Dispose() }
}
function Invoke-GuardCli([string[]]$arguments) {
    $old = $ErrorActionPreference
    try { $ErrorActionPreference='Continue'; $output=& $cli @arguments 2>&1; $code=$LASTEXITCODE }
    finally { $ErrorActionPreference=$old }
    [pscustomobject]@{ExitCode=$code;Text=($output -join [Environment]::NewLine)}
}
function Restore-Step([string]$label, [scriptblock]$action) {
    try { & $action; Write-Host "RESTORE OK: $label" }
    catch { $restoreErrors.Add("$label : $($_.Exception.Message)"); Write-Host "RESTORE FAILED: $label : $($_.Exception.Message)" }
}

if (-not (Test-Path -LiteralPath $SignalDir)) { throw 'Signal directory does not exist.' }
$tempRoot = [IO.Path]::GetFullPath($env:TEMP).TrimEnd('\') + '\'
if (-not ([IO.Path]::GetFullPath($SignalDir).StartsWith($tempRoot,[StringComparison]::OrdinalIgnoreCase))) { throw 'Signal directory must be under TEMP.' }
if (Get-Process -Name guard-agent -ErrorAction SilentlyContinue) { throw 'Close guard-agent before starting this test.' }
if (Test-Path -LiteralPath (Join-Path $dataDir 'journal.json')) { throw 'Existing journal found; refusing to overwrite it.' }
$backupRoot = Join-Path $env:TEMP ('RadialGuard-M35-P04-Snapshot-' + [guid]::NewGuid().ToString('N'))
$backupBin = Join-Path $backupRoot 'bin'; $backupData = Join-Path $backupRoot 'data'
New-Item -ItemType Directory -Path $backupBin,$backupData -Force | Out-Null
$transcript = Join-Path $SignalDir 'elevated-transcript.log'
Start-Transcript -Path $transcript | Out-Null
try {
    $guardOriginal = Get-ServiceOriginal $serviceName
    $serviceOriginals = @($serviceNames | ForEach-Object { Get-ServiceOriginal $_ })
    $doOriginals = @('DODownloadMode','DOMaxUploadBandwidth' | ForEach-Object { Get-DoOriginal $_ })
    $binaryOriginals = @(); foreach($name in $binaries){$path=Join-Path $installDir $name;Copy-Item $path (Join-Path $backupBin $name);$binaryOriginals += [pscustomobject]@{Name=$name;Hash=(Get-FileHash $path).Hash;Sddl=(Get-Acl $path).Sddl}}
    $fileOriginals = @(); foreach($name in $dataFiles){$path=Join-Path $dataDir $name;$exists=Test-Path $path;if($exists){Copy-Item $path (Join-Path $backupData $name)};$fileOriginals += [pscustomobject]@{Name=$name;Exists=$exists;Hash=if($exists){(Get-FileHash $path).Hash}else{$null};Sddl=if($exists){(Get-Acl $path).Sddl}else{$null}}}
    $serviceRegBackup = Join-Path $backupRoot 'RadialGuard.reg'
    & reg.exe export "HKLM\$serviceKeyPath" $serviceRegBackup /y | Out-Null
    if ($LASTEXITCODE -ne 0) { throw 'Could not snapshot RadialGuard service registry.' }
    $original = [ordered]@{service=$guardOriginal;services=$serviceOriginals;do=$doOriginals;programdata_sddl=(Get-Acl $dataDir).Sddl;install_sddl=(Get-Acl $installDir).Sddl;binaries=$binaryOriginals;data_files=$fileOriginals;service_reg=$serviceRegBackup}
    [IO.File]::WriteAllText((Join-Path $backupRoot 'original-state.json'),($original|ConvertTo-Json -Depth 10),[Text.UTF8Encoding]::new($false))
    $snapshotReady = $true
    Write-Host "ORIGINAL SNAPSHOT: $backupRoot"

    & (Join-Path $PSScriptRoot 'install.ps1') -SourceDir (Join-Path $repo 'target\release')
    if ((Get-Service $serviceName).Status -ne 'Running') { throw 'RadialGuard did not start after install.' }
    $safeProfiles = [ordered]@{profiles=[ordered]@{balanced=[ordered]@{inherits=$null;services=@('BITS','wuauserv','UsoSvc');suspend_apps=@();throttle_apps=@();restore_delay_s=30;detect_delay_s=8}};user_protected=@();user_throttles=@()}
    [IO.File]::WriteAllText((Join-Path $dataDir 'profiles.json'),($safeProfiles|ConvertTo-Json -Depth 7),[Text.UTF8Encoding]::new($false))
    $idle = Invoke-GuardCli @('status')
    if ($idle.Text -notmatch '(?i)active\s*:\s*false' -or $idle.Text -match '(?i)rollback_pending\s*:\s*true') { throw "Service is not idle after install: $($idle.Text)" }
    Write-Signal 'ready.json' ([pscustomobject]@{Status='ready';IdleStatus=$idle.Text;Snapshot=$backupRoot;InstalledHashes=@($binaries|ForEach-Object{(Get-FileHash (Join-Path $installDir $_)).Hash});Profile='balanced: BITS,wuauserv,UsoSvc; no app suspend/throttle'})
    $start = Wait-Signal 'session-started.json' 600; $gameStartedSeen = $true
    $statusAtStart = Invoke-GuardCli @('status')
    $journalPath = Join-Path $dataDir 'journal.json'
    if (-not (Test-Path $journalPath) -or $statusAtStart.Text -notmatch '(?i)active\s*:\s*true') { throw 'GameStarted was signaled but active status or journal.json was absent.' }
    $journalAtStart = Get-Content $journalPath -Raw | ConvertFrom-Json
    Write-Signal 'session-snapshot.json' ([pscustomobject]@{ObservedUtc=[DateTime]::UtcNow.ToString('o');Signal=$start;Status=$statusAtStart.Text;Journal=$journalAtStart})
    $exit = Wait-Signal 'game-exit.json' 900
    $exitUtc = [DateTime]::Parse($exit.GameExitUtc).ToUniversalTime()
    Start-Sleep -Seconds 30
    $after30 = Invoke-GuardCli @('status')
    $journalExists = Test-Path -LiteralPath $journalPath
    $journalAfter30 = if($journalExists){Get-Content $journalPath -Raw|ConvertFrom-Json}else{$null}
    $passed30 = ($after30.Text -match '(?i)active\s*:\s*false' -and $after30.Text -match '(?i)rollback_pending\s*:\s*false' -and -not $journalExists)
    Write-Signal 'after30.json' ([pscustomobject]@{GameExitUtc=$exitUtc.ToString('o');ObservedUtc=[DateTime]::UtcNow.ToString('o');ElapsedSeconds=[math]::Round(([DateTime]::UtcNow-$exitUtc).TotalSeconds,1);Status=$after30.Text;JournalExists=$journalExists;Journal=$journalAfter30;Passed=$passed30})
    $closed = Wait-Signal 'finished.json' 180
    $finished = $true
    if (Get-Process -Name guard-agent -ErrorAction SilentlyContinue) { throw 'guard-agent must be stopped before restoring its binary.' }
    Write-Signal 'probe-result.json' ([pscustomobject]@{Passed=$passed30;Game='launcher-selected non-anti-cheat candidate';FinishSignal=$closed})
} catch {
    Write-Host "P0.4 PROBE ERROR: $($_.Exception.Message)"
    Write-Signal 'probe-error.json' ([pscustomobject]@{Error=$_.Exception.Message;GameStartedSeen=$gameStartedSeen;Snapshot=$backupRoot})
} finally {
    $agentPresent = [bool](Get-Process -Name guard-agent -ErrorAction SilentlyContinue)
    $safeToRestore = (-not $gameStartedSeen -or $finished) -and -not $agentPresent
    if ($snapshotReady -and $safeToRestore) {
        if (Get-Service $serviceName -ErrorAction SilentlyContinue) {
            $status=Invoke-GuardCli @('status')
            if ($status.Text -match '(?i)active\s*:\s*true') { $off=Invoke-GuardCli @('off'); Write-Host "SAFE OFF BEFORE RESTORE: $($off.Text)" }
            Restore-Step 'stop RadialGuard' {Stop-Service $serviceName -Force -ErrorAction Stop;(Get-Service $serviceName).WaitForStatus('Stopped',[TimeSpan]::FromSeconds(20))}
        }
        Restore-Step 'ProgramData directory ACL' {$a=[Security.AccessControl.DirectorySecurity]::new();$a.SetSecurityDescriptorSddlForm($original.programdata_sddl);Set-Acl $dataDir $a}
        Restore-Step 'install directory ACL' {$a=[Security.AccessControl.DirectorySecurity]::new();$a.SetSecurityDescriptorSddlForm($original.install_sddl);Set-Acl $installDir $a}
        foreach($svc in $serviceOriginals){Restore-Step "service $($svc.Name) start/delayed/running state" {$startName=@{0='boot';1='system';2='auto';3='demand';4='disabled'}[[int]$svc.Start];$out=& sc.exe config $svc.Name start= $startName 2>&1;if(($out -join ' ') -match '(?i)access denied' -or $LASTEXITCODE -ne 0){throw "sc config failed for $($svc.Name)"};$key=[Microsoft.Win32.Registry]::LocalMachine.OpenSubKey("SYSTEM\CurrentControlSet\Services\$($svc.Name)",$true);try{if($svc.DelayedExists){$key.SetValue('DelayedAutoStart',[int]$svc.Delayed,[Microsoft.Win32.RegistryValueKind]::DWord)}else{$key.DeleteValue('DelayedAutoStart',$false)}}finally{$key.Dispose()};if($svc.State -eq 'Running'){Start-Service $svc.Name;(Get-Service $svc.Name).WaitForStatus('Running',[TimeSpan]::FromSeconds(20))}else{Stop-Service $svc.Name -Force -ErrorAction SilentlyContinue;(Get-Service $svc.Name).WaitForStatus('Stopped',[TimeSpan]::FromSeconds(20))}}}
        Restore-Step 'Delivery Optimization policy values' {$key=[Microsoft.Win32.Registry]::LocalMachine.CreateSubKey($doKeyPath);try{foreach($v in $doOriginals){if($v.Exists){$key.SetValue($v.Name,$v.Value,[Microsoft.Win32.RegistryValueKind]$v.Kind)}else{$key.DeleteValue($v.Name,$false)}};$empty=$key.GetValueNames().Count -eq 0 -and $key.GetSubKeyNames().Count -eq 0}finally{$key.Dispose()};if(-not ($doOriginals|Where-Object KeyExists|Select-Object -First 1) -and $empty){[Microsoft.Win32.Registry]::LocalMachine.DeleteSubKey($doKeyPath,$false)}}
        foreach($r in $fileOriginals){if($r.Name -eq 'guard-service.log'){continue};Restore-Step "ProgramData $($r.Name)" {$p=Join-Path $dataDir $r.Name;if($r.Exists){Copy-Item (Join-Path $backupData $r.Name) $p -Force;$a=[Security.AccessControl.FileSecurity]::new();$a.SetSecurityDescriptorSddlForm($r.Sddl);Set-Acl $p $a}elseif(Test-Path $p){[IO.File]::Delete($p)}}}
        foreach($name in $binaries){$r=$binaryOriginals|Where-Object Name -eq $name;Restore-Step $name {$p=Join-Path $installDir $name;Copy-Item (Join-Path $backupBin $name) $p -Force;$a=[Security.AccessControl.FileSecurity]::new();$a.SetSecurityDescriptorSddlForm($r.Sddl);Set-Acl $p $a}}
        Restore-Step 'RadialGuard service registry' {& reg.exe import $serviceRegBackup|Out-Null;if($LASTEXITCODE -ne 0){throw 'reg import failed.'}}
        Restore-Step 'original RadialGuard running state' {if($guardOriginal.State -eq 'Running'){Start-Service $serviceName;(Get-Service $serviceName).WaitForStatus('Running',[TimeSpan]::FromSeconds(20))}else{Stop-Service $serviceName -Force -ErrorAction SilentlyContinue}}
        $logOriginal=$fileOriginals|Where-Object Name -eq 'guard-service.log';Restore-Step 'guard-service.log after startup' {$p=Join-Path $dataDir 'guard-service.log';if($logOriginal.Exists){Copy-Item (Join-Path $backupData 'guard-service.log') $p -Force;$a=[Security.AccessControl.FileSecurity]::new();$a.SetSecurityDescriptorSddlForm($logOriginal.Sddl);Set-Acl $p $a}elseif(Test-Path $p){[IO.File]::Delete($p)}}
        Restore-Step 'live restore read-back' {foreach($r in $binaryOriginals){$p=Join-Path $installDir $r.Name;if((Get-FileHash $p).Hash -ne $r.Hash -or (Get-Acl $p).Sddl -ne $r.Sddl){throw "Binary mismatch: $($r.Name)"}};foreach($r in $fileOriginals){$p=Join-Path $dataDir $r.Name;if((Test-Path $p) -ne $r.Exists){throw "Data existence mismatch: $($r.Name)"};if($r.Exists -and ((Get-FileHash $p).Hash -ne $r.Hash -or (Get-Acl $p).Sddl -ne $r.Sddl)){throw "Data mismatch: $($r.Name)"}};foreach($svc in $serviceOriginals){$actual=Get-ServiceOriginal $svc.Name;if(($actual|ConvertTo-Json -Compress) -ne ($svc|ConvertTo-Json -Compress)){throw "Service mismatch: $($svc.Name)"}};foreach($v in $doOriginals){$actual=Get-DoOriginal $v.Name;if(($actual|ConvertTo-Json -Compress) -ne ($v|ConvertTo-Json -Compress)){throw "DO policy mismatch: $($v.Name)"}};if((Get-Acl $dataDir).Sddl -ne $original.programdata_sddl -or (Get-Acl $installDir).Sddl -ne $original.install_sddl -or (Get-Service $serviceName).Status.ToString() -ne $guardOriginal.State){throw 'Directory ACL or guard service state mismatch.'};Write-Host 'LIVE RESTORE VERIFICATION PASS.'}
    } elseif ($snapshotReady) {
        Write-Signal 'restore-blocked.json' ([pscustomobject]@{Reason='Game exit/finished confirmation is missing or guard-agent is still running; snapshot preserved and no binary restore was attempted.';Snapshot=$backupRoot})
        Write-Host "RESTORE BLOCKED; PRESERVED SNAPSHOT: $backupRoot"
    }
    try { Stop-Transcript | Out-Null } catch {}
    if ($restoreErrors.Count -gt 0) { Write-Signal 'restore-failed.json' $restoreErrors }
    elseif ($snapshotReady -and $safeToRestore) { Write-Signal 'restore-passed.json' ([pscustomobject]@{Snapshot=$backupRoot;Status='restored and read back'}) }
    Write-Signal 'done.json' ([pscustomobject]@{ExitCode=if($restoreErrors.Count){1}else{0};Errors=$restoreErrors;Snapshot=$backupRoot;Transcript=$transcript})
}
