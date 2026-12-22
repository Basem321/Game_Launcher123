; Radial Launcher — single Setup.exe installer (Inno Setup 6).
;
; Why Inno Setup instead of Tauri bundling/WiX MSI: the proven install.ps1 /
; uninstall.ps1 logic stays the single source of truth for service creation,
; ACLs, and refusal-to-uninstall-while-journal-open behavior.
; Tauri/WiX would duplicate that logic in a second installer definition and
; tie installation to the UI bundle instead of the whole Rust workspace.
;
; One elevation: PrivilegesRequired=admin covers file copy, %ProgramData% ACLs,
; service registration, and the per-user Run/shell keys (written for the
; interactive user recorded in config.json, never the installer's own hive).
; The RadialGuard service remains a separate LocalSystem process registered
; by install.ps1. No signing, no auto-update (by design).
;
; Build: build.ps1 stages binaries into dist\stage, then compiles this script
; to dist\Setup.exe (requires Inno Setup 6; override with /DStageDir= or
; /DAppVersion=).

#ifndef AppVersion
#define AppVersion "0.1.0"
#endif
#ifndef StageDir
#define StageDir "..\dist\stage"
#endif

[Setup]
AppId={{8E4A2C1D-5F6B-4A7E-9C3D-2B1A0F8E6D54}
AppName=Radial Launcher
AppVersion={#AppVersion}
AppPublisher=Radial Launcher
DefaultDirName={autopf}\RadialGuard
DefaultGroupName=Radial Launcher
DisableProgramGroupPage=yes
PrivilegesRequired=admin
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.17763
OutputDir=..\dist
OutputBaseFilename=Setup
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
CloseApplications=yes
UninstallDisplayName=Radial Launcher
SetupIconFile=..\crates\launcher-ui\icons\icon.ico
UninstallDisplayIcon={app}\launcher-ui.exe

; BUG-126: payloads extract to a TEMP staging dir, never directly into
; {app}. install.ps1 (ssPostInstall) stops the running service/agent
; and validates the journal BEFORE it copies anything over {app}, so
; an upgrade can never overwrite binaries under a running service.
[Files]
Source: "{#StageDir}\launcher-ui.exe"; DestDir: "{tmp}\RadialGuardStage"; Flags: ignoreversion
Source: "{#StageDir}\guard-service.exe"; DestDir: "{tmp}\RadialGuardStage"; Flags: ignoreversion
Source: "{#StageDir}\guard-cli.exe"; DestDir: "{tmp}\RadialGuardStage"; Flags: ignoreversion
Source: "{#StageDir}\guard-agent.exe"; DestDir: "{tmp}\RadialGuardStage"; Flags: ignoreversion
Source: "install.ps1"; DestDir: "{tmp}\RadialGuardStage"; DestName: "RadialGuard.Install.ps1"; Flags: ignoreversion
Source: "uninstall.ps1"; DestDir: "{app}"; DestName: "RadialGuard.Uninstall.ps1"; Flags: ignoreversion

; Desktop shortcut so users can start the launcher without browsing to
; %ProgramFiles%\RadialGuard. Checked by default on a fresh install; upgrades
; keep the user's previous choice (checkedonce). In silent mode Inno performs
; every task that is not flagged unchecked, so unattended installs still get it.
; {autodesktop} resolves to the all-users desktop because PrivilegesRequired=admin,
; so the icon appears for every account and Inno removes it on uninstall.
[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: checkedonce

[Icons]
Name: "{group}\Radial Launcher"; Filename: "{app}\launcher-ui.exe"; IconFilename: "{app}\launcher-ui.exe"; Comment: "Radial Launcher"
Name: "{autodesktop}\Radial Launcher"; Filename: "{app}\launcher-ui.exe"; IconFilename: "{app}\launcher-ui.exe"; Comment: "Radial Launcher"; Tasks: desktopicon

[Code]
function WebView2RuntimePresent: Boolean;
var
  Version: String;
begin
  Result := RegQueryStringValue(HKLM,
    'SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}',
    'pv', Version);
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  Result := '';
  if not WebView2RuntimePresent then
    MsgBox('The Microsoft Edge WebView2 Runtime was not detected. ' +
      'Radial Launcher needs it to display its UI. If the launcher window ' +
      'stays blank, install the Evergreen WebView2 Runtime from Microsoft ' +
      'and then start Radial Launcher again.', mbInformation, MB_OK);
end;

function RunPowerShellScript(const ScriptPath, Params: String): Integer;
var
  ResultCode: Integer;
begin
  ResultCode := 0;
  // BUG-125: absolute inbox PowerShell path - a bare 'powershell.exe'
  // would resolve next to the downloaded Setup.exe first (plantable
  // by a standard user) and run elevated instead of the system copy.
  if not Exec(ExpandConstant('{sys}\WindowsPowerShell\v1.0\powershell.exe'),
      '-NoProfile -ExecutionPolicy Bypass -File "' + ScriptPath + '" ' + Params,
      '', SW_SHOWNORMAL, ewWaitUntilTerminated, ResultCode) then
    Result := 1
  else
    Result := ResultCode;
end;

procedure CurStepChanged(CurStep: TSetupStep);
var
  Script: String;
  Code: Integer;
begin
  if CurStep = ssPostInstall then
  begin
    Script := ExpandConstant('{tmp}\RadialGuardStage\RadialGuard.Install.ps1');
    Code := RunPowerShellScript(Script, '-SourceDir "' + ExpandConstant('{tmp}\RadialGuardStage') + '"');
    if Code <> 0 then
    begin
      MsgBox('RadialGuard installation step failed (exit code ' + IntToStr(Code) + '). ' +
        'install.ps1 stops the existing service before replacing any files in the install folder, ' +
        'so a failure before that point leaves the previous installation untouched. ' +
        'See the error above, then re-run Setup or uninstall Radial Launcher.', mbError, MB_OK);
      Abort;
    end;
  end;
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  Script: String;
  Code: Integer;
begin
  if CurUninstallStep = usUninstall then
  begin
    Script := ExpandConstant('{app}\RadialGuard.Uninstall.ps1');
    if FileExists(Script) then
    begin
      Code := RunPowerShellScript(Script, '');
      if Code <> 0 then
      begin
        MsgBox('Uninstall was refused by RadialGuard.Uninstall.ps1 (exit code ' +
          IntToStr(Code) + '). No installed files were removed yet; ' +
          'finish the pending Guard rollback, then run uninstall again.', mbError, MB_OK);
        Abort;
      end;
    end;
  end;
end;
