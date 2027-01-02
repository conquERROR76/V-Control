; V-Control Windows Setup Script (Inno Setup 6)
; Pass /DAppVersion=x.y.z via ISCC.exe to override version.

#ifndef AppVersion
  #define AppVersion "0.0.10"
#endif

[Setup]
AppId={{9E8B5A4C-2D1F-4B7A-8C3E-5F1A6D9B2C4E}
AppName=V-Control
AppVersion={#AppVersion}
AppVerName=V-Control {#AppVersion}
AppPublisher=bykyo
AppPublisherURL=https://github.com/conquERROR76/V-Control
AppSupportURL=https://github.com/conquERROR76/V-Control/issues
AppUpdatesURL=https://github.com/conquERROR76/V-Control/releases
VersionInfoVersion={#AppVersion}.0
VersionInfoCompany=bykyo
VersionInfoProductName=V-Control
VersionInfoDescription=V-Control Setup (HP Victus & OMEN)
DefaultDirName={autopf}\V-Control
DisableDirPage=yes
DefaultGroupName=V-Control
DisableProgramGroupPage=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
PrivilegesRequired=admin
WizardStyle=modern
WizardImageFile=wizard-sidebar.bmp
WizardSmallImageFile=wizard-small.bmp
SetupIconFile=..\crates\vcontrol-ui\assets\vcontrol.ico
UninstallDisplayIcon={app}\vcontrol-ui.exe
UninstallDisplayName=V-Control
LicenseFile=..\LICENSE
OutputDir=..\dist
OutputBaseFilename=V-Control-v{#AppVersion}-Setup
Compression=lzma2/ultra64
SolidCompression=yes
CloseApplications=yes
RestartApplications=no
ShowLanguageDialog=auto
UsedUserAreasWarning=no

[Languages]
Name: "tr"; MessagesFile: "compiler:Languages\Turkish.isl"
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "de"; MessagesFile: "compiler:Languages\German.isl"
Name: "ru"; MessagesFile: "compiler:Languages\Russian.isl"
Name: "ar"; MessagesFile: "compiler:Languages\Arabic.isl"
Name: "sl"; MessagesFile: "compiler:Languages\Slovenian.isl"
Name: "es"; MessagesFile: "compiler:Languages\Spanish.isl"
Name: "pt"; MessagesFile: "compiler:Languages\Portuguese.isl"
Name: "ptbr"; MessagesFile: "compiler:Languages\BrazilianPortuguese.isl"
Name: "fr"; MessagesFile: "compiler:Languages\French.isl"

[CustomMessages]
; Default / English
TaskDesktop=Create a desktop shortcut
TaskAutostart=Start minimized to system tray with Windows
InstallingServices=Installing and starting VControlSvc and VControlWatchdog services...
LaunchApp=Launch V-Control

; Turkish
tr.TaskDesktop=Masaüstü kısayolu oluştur
tr.TaskAutostart=Windows ile birlikte sistem tepsisinde başlat
tr.InstallingServices=VControlSvc ve VControlWatchdog arka plan servisleri kuruluyor ve başlatılıyor...
tr.LaunchApp=V-Control uygulamasını başlat

[Tasks]
Name: "desktopicon"; Description: "{cm:TaskDesktop}"; GroupDescription: "{cm:AdditionalIcons}"
Name: "autostart"; Description: "{cm:TaskAutostart}"; GroupDescription: "{cm:AdditionalIcons}"; Check: AllowAutoStart

[Files]
Source: "..\dist\V-Control\vcontrol-ui.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\dist\V-Control\vcontrol-service.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\dist\V-Control\vcontrol-watchdog.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\dist\V-Control\vcontrol_vcam.dll"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\dist\V-Control\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\dist\V-Control\HALL.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\dist\V-Control\LAB.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\dist\V-Control\HP-BLOATWARE.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\dist\V-Control\SERVICE.md"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\V-Control"; Filename: "{app}\vcontrol-ui.exe"; WorkingDir: "{app}"; Comment: "V-Control — HP Victus & OMEN"; AppUserModelID: "bykyo.VControl"
Name: "{autodesktop}\V-Control"; Filename: "{app}\vcontrol-ui.exe"; WorkingDir: "{app}"; Comment: "V-Control — HP Victus & OMEN"; AppUserModelID: "bykyo.VControl"; Tasks: desktopicon

[Registry]
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "V-Control"; ValueData: """{app}\vcontrol-ui.exe"" --minimized"; Flags: uninsdeletevalue; Tasks: autostart; Check: AllowAutoStart

[Run]
Filename: "{app}\vcontrol-service.exe"; Parameters: "install"; StatusMsg: "{cm:InstallingServices}"; Flags: runhidden waituntilterminated
Filename: "{app}\vcontrol-ui.exe"; Description: "{cm:LaunchApp}"; Flags: nowait postinstall skipifsilent runasoriginaluser; Check: AllowAutoStart

[UninstallRun]
Filename: "{app}\vcontrol-service.exe"; Parameters: "uninstall"; RunOnceId: "VControlUninstallServices"; Flags: runhidden waituntilterminated

[Code]
function AllowAutoStart(): Boolean;
var
  Path, Json: String;
  Data: AnsiString;
begin
  Path := ExpandConstant('{commonappdata}\V-Control\lifecycle.json');
  Result := not FileExists(Path);
  if Result or not LoadStringFromFile(Path, Data) then
    Exit;
  Json := String(Data);
  StringChangeEx(Json, ' ', '', True);
  StringChangeEx(Json, #9, '', True);
  StringChangeEx(Json, #10, '', True);
  StringChangeEx(Json, #13, '', True);
  Result := Pos('"user_shutdown":true', Json) = 0;
end;

procedure StopRunningComponents();
var
  ResultCode: Integer;
  WatchdogStopCode: Integer;
  ServiceStopCode: Integer;
  I: Integer;
begin
  // Terminate running UI so vcontrol-ui.exe and vcontrol_vcam.dll are not locked
  Exec(ExpandConstant('{sys}\taskkill.exe'), '/F /IM vcontrol-ui.exe', '', SW_HIDE, ewWaitUntilTerminated, ResultCode);

  // Stop Watchdog first, then main service
  WatchdogStopCode := -1;
  ServiceStopCode := -1;
  Exec(ExpandConstant('{sys}\sc.exe'), 'stop VControlWatchdog', '', SW_HIDE, ewWaitUntilTerminated, WatchdogStopCode);
  Exec(ExpandConstant('{sys}\sc.exe'), 'stop VControlSvc', '', SW_HIDE, ewWaitUntilTerminated, ServiceStopCode);

  // Wait up to ~3 seconds for services to release file locks if either service existed and was running
  if (WatchdogStopCode = 0) or (ServiceStopCode = 0) then
  begin
    for I := 1 to 6 do
    begin
      Sleep(500);
    end;
  end
  else
  begin
    Sleep(500);
  end;
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  StopRunningComponents();
  Result := '';
end;

function InitializeUninstall(): Boolean;
begin
  StopRunningComponents();
  Result := True;
end;
