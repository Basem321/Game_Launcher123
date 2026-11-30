#Requires -RunAsAdministrator
param([Parameter(Mandatory = $true)][string]$SignalDir)
$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent $PSScriptRoot
$installDir = Join-Path $env:ProgramFiles 'RadialGuard'
$dataDir = Join-Path $env:ProgramData 'RadialGuard'
$serviceName = 'RadialGuard'
$cli = Join-Path $installDir 'guard-cli.exe'
$agent = Join-Path $installDir 'guard-agent.exe'
$binaries = @('guard-service.exe', 'guard-cli.exe', 'guard-agent.exe')
$dataFiles = @('config.json', 'catalog.json', 'profiles.json', 'journal.json', 'journal.json.tmp', 'guard-service.log')
$serviceKeyPath = 'SYSTEM\CurrentControlSet\Services\RadialGuard'
$restoreErrors = [Collections.Generic.List[string]]::new()
$snapshotReady = $false

function Write-Signal([string]$name, $value) {
    [IO.File]::WriteAllText((Join-Path $SignalDir $name), ($value | ConvertTo-Json -Depth 8), [Text.UTF8Encoding]::new($false))
}
function Get-ServiceSnapshot {
    $svc = Get-Service $serviceName -ErrorAction Stop
    $cim = Get-CimInstance Win32_Service -Filter "Name='$serviceName'" -ErrorAction Stop
    $key = [Microsoft.Win32.Registry]::LocalMachine.OpenSubKey("SYSTEM\CurrentControlSet\Services\$serviceName")
    try {
        $values = @($key.GetValueNames())
        return [pscustomobject]@{ State=$svc.Status.ToString(); Start=[int]$key.GetValue('Start'); DelayedExists=($values -contains 'DelayedAutoStart'); Delayed=if($values -contains 'DelayedAutoStart'){[int]$key.GetValue('DelayedAutoStart')}else{$null}; ImagePath=$cim.PathName }
    } finally { $key.Dispose() }
}
function Invoke-GuardCli([string[]]$arguments) {
    $old = $ErrorActionPreference
    try { $ErrorActionPreference='Continue'; $output=& $cli @arguments 2>&1; $code=$LASTEXITCODE }
    finally { $ErrorActionPreference=$old }
    $text=$output -join [Environment]::NewLine
    if($text -match '(?i)access denied'){throw "STOP: guard-cli Access Denied: $text"}
    return [pscustomobject]@{ExitCode=$code;Text=$text}
}
function Wait-Signal([string]$name,[int]$seconds) {
    $path=Join-Path $SignalDir $name; $until=[DateTime]::UtcNow.AddSeconds($seconds)
    while(-not (Test-Path -LiteralPath $path)) {
        if(Test-Path -LiteralPath (Join-Path $SignalDir 'abort')){throw 'Operator requested safe abort.'}
        if([DateTime]::UtcNow -gt $until){throw "Timed out waiting for signal $name."}
        Start-Sleep -Milliseconds 250
    }
    Get-Content -LiteralPath $path -Raw | ConvertFrom-Json
}
function Restore-Step([string]$label,[scriptblock]$action) {
    try { & $action; Write-Host "RESTORE OK: $label" }
    catch { $restoreErrors.Add("$label : $($_.Exception.Message)"); Write-Host "RESTORE FAILED: $label : $($_.Exception.Message)" }
}
function Save-ForceClearEvidence {
    $path=Join-Path $dataDir 'guard-service.log'
    if(-not(Test-Path -LiteralPath $path)){throw 'Force-clear log is missing.'}
    $lines=Get-Content -LiteralPath $path
    $start=-1
    for($i=$lines.Count-1;$i -ge 0;$i--){if($lines[$i] -match 'FORCE CLEAR ignored journal BEGIN'){$start=$i;break}}
    if($start -lt 0){throw 'Force-clear journal block was not written to guard-service.log.'}
    $end=-1
    for($i=$start+1;$i -lt $lines.Count;$i++){if($lines[$i] -match 'FORCE CLEAR ignored journal END'){$end=$i;break}}
    if($end -lt 0){throw 'Force-clear journal block is incomplete in guard-service.log.'}
    $evidence=$lines[$start..$end] -join [Environment]::NewLine
    $evidencePath=Join-Path $SignalDir 'force-clear-log-evidence.txt'
    [IO.File]::WriteAllText($evidencePath,$evidence,[Text.UTF8Encoding]::new($false))
    Write-Signal 'force-clear-log-evidence.json' ([pscustomobject]@{Path=$evidencePath;Sha256=(Get-FileHash -LiteralPath $evidencePath).Hash;ContainsSyntheticJournal=($evidence -match 'm35-tray-synthetic')})
    if($evidence -notmatch 'm35-tray-synthetic'){throw 'Force-clear log did not contain the synthetic journal.'}
}

if(-not (Test-Path -LiteralPath $SignalDir)){throw 'Signal directory does not exist.'}
$tempRoot=[IO.Path]::GetFullPath($env:TEMP).TrimEnd('\')+'\'
if(-not ([IO.Path]::GetFullPath($SignalDir).StartsWith($tempRoot,[StringComparison]::OrdinalIgnoreCase))){throw 'Signal directory must be under TEMP.'}
if(Get-Process -Name guard-agent -ErrorAction SilentlyContinue){throw 'Close Radial Guard Agent before starting this test.'}
if(Test-Path -LiteralPath (Join-Path $dataDir 'journal.json')){throw 'Existing journal found; refusing to overwrite it.'}
foreach($name in $binaries){if(-not(Test-Path -LiteralPath (Join-Path $installDir $name))){throw "Installed binary missing: $name"}}
$backupRoot=Join-Path $env:TEMP ('RadialGuard-M35-Tray-Snapshot-'+[guid]::NewGuid().ToString('N'))
$backupBin=Join-Path $backupRoot 'bin';$backupData=Join-Path $backupRoot 'data'
New-Item -ItemType Directory -Path $backupBin,$backupData -Force|Out-Null
$transcript=Join-Path $SignalDir 'elevated-transcript.log';Start-Transcript -Path $transcript|Out-Null
try {
    $serviceOriginal=Get-ServiceSnapshot
    $binaryOriginals=@();foreach($name in $binaries){$path=Join-Path $installDir $name;Copy-Item -LiteralPath $path -Destination (Join-Path $backupBin $name);$binaryOriginals+= [pscustomobject]@{Name=$name;Sddl=(Get-Acl $path).Sddl;Hash=(Get-FileHash $path).Hash}}
    $fileOriginals=@();foreach($name in $dataFiles){$path=Join-Path $dataDir $name;$exists=Test-Path -LiteralPath $path;if($exists){Copy-Item -LiteralPath $path -Destination (Join-Path $backupData $name)};$fileOriginals+=[pscustomobject]@{Name=$name;Exists=$exists;Sddl=if($exists){(Get-Acl $path).Sddl}else{$null};Hash=if($exists){(Get-FileHash $path).Hash}else{$null}}}
    $serviceRegBackup=Join-Path $backupRoot 'RadialGuard.reg';& reg.exe export "HKLM\$serviceKeyPath" $serviceRegBackup /y|Out-Null;if($LASTEXITCODE -ne 0){throw 'Could not snapshot RadialGuard service registry.'}
    $state=[ordered]@{service=$serviceOriginal;programdata_sddl=(Get-Acl $dataDir).Sddl;install_sddl=(Get-Acl $installDir).Sddl;binaries=$binaryOriginals;data_files=$fileOriginals;service_reg=$serviceRegBackup}
    [IO.File]::WriteAllText((Join-Path $backupRoot 'original-state.json'),($state|ConvertTo-Json -Depth 8),[Text.UTF8Encoding]::new($false));$snapshotReady=$true
    Write-Host "ORIGINAL SNAPSHOT: $backupRoot"

    & (Join-Path $PSScriptRoot 'install.ps1') -SourceDir (Join-Path $repo 'target\release')
    if((Get-Service $serviceName).Status -ne 'Running'){throw 'RadialGuard did not start after install.'}
    $missing='RadialGuard_M35_Missing_'+[guid]::NewGuid().ToString('N')
    $journal=[ordered]@{schema=1;session_id='m35-tray-synthetic';started_utc=[DateTime]::UtcNow.ToString('yyyy-MM-ddTHH:mm:ssZ');profile='balanced';game=[ordered]@{pid=0;exe='synthetic-probe.exe'};state='open';changes=@([ordered]@{type='service';name=$missing;original_start='auto';was_running=$true})}
    [IO.File]::WriteAllText((Join-Path $dataDir 'journal.json'),($journal|ConvertTo-Json -Depth 6),[Text.UTF8Encoding]::new($false))
    $recover=Invoke-GuardCli @('recover');if($recover.ExitCode -eq 0 -or $recover.Text -notmatch 'ROLLBACK_PENDING'){throw "Expected recover to retain synthetic journal: $($recover.Text)"}
    $status=Invoke-GuardCli @('status');if($status.ExitCode -ne 0 -or $status.Text -notmatch '(?i)rollback_pending\s*:\s*true'){throw 'Status did not show rollback_pending=true.'}
    $new=Invoke-GuardCli @('on','--profile','balanced','--pid','0','--exe','synthetic-probe.exe');if($new.ExitCode -eq 0 -or $new.Text -notmatch 'ROLLBACK_PENDING'){throw 'New session was not blocked.'}
    Write-Signal 'ready.json' ([pscustomobject]@{Status='pending';AgentPath=$agent;StatusOutput=$status.Text;Snapshot=$backupRoot})
    Write-Host 'Waiting for tray confirmation marker from the unelevated session.'
    [void](Wait-Signal 'amber.json' 300)
    $force=Invoke-GuardCli @('recover','--force-clear');if($force.ExitCode -ne 0 -or (Test-Path -LiteralPath (Join-Path $dataDir 'journal.json'))){throw "Force-clear failed: $($force.Text)"}
    Save-ForceClearEvidence
    $after=Invoke-GuardCli @('status');if($after.Text -match '(?i)rollback_pending\s*:\s*true'){throw 'Status remains pending after force-clear.'}
    Write-Signal 'cleared.json' ([pscustomobject]@{ForceClear=$force.Text;Status=$after.Text})
    Write-Host 'Waiting for the unelevated agent to exit.'
    [void](Wait-Signal 'closed.json' 120)
    if(Get-Process -Name guard-agent -ErrorAction SilentlyContinue){throw 'Agent process is still running.'}
    Write-Signal 'probe-passed.json' ([pscustomobject]@{Result='Synthetic recovery, pending status, blocked session, force-clear, and agent exit passed.'})
} catch {
    Write-Host "PROBE ERROR: $($_.Exception.Message)"
    throw
} finally {
    if($snapshotReady){
        if(Get-Process -Name guard-agent -ErrorAction SilentlyContinue){Stop-Process -Name guard-agent -Force -ErrorAction SilentlyContinue;Start-Sleep -Milliseconds 500}
        Restore-Step 'stop RadialGuard before file restore' {Stop-Service -Name $serviceName -Force -ErrorAction Stop;(Get-Service $serviceName).WaitForStatus('Stopped',[TimeSpan]::FromSeconds(20))}
        Restore-Step 'ProgramData directory ACL' {$a=[Security.AccessControl.DirectorySecurity]::new();$a.SetSecurityDescriptorSddlForm($state.programdata_sddl);Set-Acl $dataDir $a}
        Restore-Step 'install directory ACL' {$a=[Security.AccessControl.DirectorySecurity]::new();$a.SetSecurityDescriptorSddlForm($state.install_sddl);Set-Acl $installDir $a}
        foreach($record in $fileOriginals){if($record.Name -eq 'guard-service.log'){continue};Restore-Step "ProgramData $($record.Name)" {$path=Join-Path $dataDir $record.Name;if($record.Exists){Copy-Item (Join-Path $backupData $record.Name) $path -Force;$a=[Security.AccessControl.FileSecurity]::new();$a.SetSecurityDescriptorSddlForm($record.Sddl);Set-Acl $path $a}elseif(Test-Path $path){[IO.File]::Delete($path)}}}
        foreach($name in $binaries){$record=$binaryOriginals|Where-Object Name -eq $name;Restore-Step $name {$path=Join-Path $installDir $name;Copy-Item (Join-Path $backupBin $name) $path -Force;$a=[Security.AccessControl.FileSecurity]::new();$a.SetSecurityDescriptorSddlForm($record.Sddl);Set-Acl $path $a}}
        Restore-Step 'RadialGuard service registry' {& reg.exe import $serviceRegBackup|Out-Null;if($LASTEXITCODE -ne 0){throw 'reg import failed.'}}
        Restore-Step 'original RadialGuard service state' {if($serviceOriginal.State -eq 'Running'){Start-Service $serviceName -ErrorAction Stop;(Get-Service $serviceName).WaitForStatus('Running',[TimeSpan]::FromSeconds(20))}else{Stop-Service $serviceName -Force -ErrorAction SilentlyContinue}}
        $logOriginal=$fileOriginals|Where-Object Name -eq 'guard-service.log';Restore-Step 'ProgramData guard-service.log after service startup' {$path=Join-Path $dataDir 'guard-service.log';if($logOriginal.Exists){Copy-Item (Join-Path $backupData 'guard-service.log') $path -Force;$a=[Security.AccessControl.FileSecurity]::new();$a.SetSecurityDescriptorSddlForm($logOriginal.Sddl);Set-Acl $path $a}elseif(Test-Path $path){[IO.File]::Delete($path)}}
        Restore-Step 'live read-back of binaries, data files, ACLs, and service state' {
            foreach($r in $binaryOriginals){$p=Join-Path $installDir $r.Name;if((Get-FileHash $p).Hash -ne $r.Hash -or (Get-Acl $p).Sddl -ne $r.Sddl){throw "Binary mismatch: $($r.Name)"}}
            foreach($r in $fileOriginals){$p=Join-Path $dataDir $r.Name;if((Test-Path $p) -ne $r.Exists){throw "Data file existence mismatch: $($r.Name)"};if($r.Exists -and ((Get-FileHash $p).Hash -ne $r.Hash -or (Get-Acl $p).Sddl -ne $r.Sddl)){throw "Data file mismatch: $($r.Name)"}}
            if((Get-Acl $dataDir).Sddl -ne $state.programdata_sddl -or (Get-Acl $installDir).Sddl -ne $state.install_sddl -or (Get-Service $serviceName).Status.ToString() -ne $serviceOriginal.State){throw 'Directory ACL or service state mismatch.'}
            Write-Host 'LIVE RESTORE VERIFICATION PASS.'
        }
    }
    try{Stop-Transcript|Out-Null}catch{}
    if($restoreErrors.Count -gt 0){Write-Signal 'restore-failed.json' $restoreErrors;Write-Host "PRESERVED SNAPSHOT: $backupRoot"}
    elseif($snapshotReady){Write-Signal 'restore-passed.json' ([pscustomobject]@{Snapshot=$backupRoot;Status='restored and read back'})}
    Write-Signal 'done.json' ([pscustomobject]@{ExitCode=if($restoreErrors.Count){1}else{0};Errors=$restoreErrors;Snapshot=$backupRoot;Transcript=$transcript})
}
