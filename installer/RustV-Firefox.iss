#ifndef RustVVersion
  #define RustVVersion "0.8.0"
#endif
[Setup]
AppId={{0DAF0A32-3C2B-4E43-A0CE-7B9A7E9B01C8}
AppName=RustV Firefox
AppVersion={#RustVVersion}
AppVerName=RustV Firefox {#RustVVersion}
AppPublisher=RustV Project
AppPublisherURL=https://github.com/0ibro/RustV-Browser
AppSupportURL=https://github.com/0ibro/RustV-Browser
DefaultDirName={autopf}\RustV Firefox
DefaultGroupName=RustV Firefox
DisableProgramGroupPage=yes
ArchitecturesAllowed=x64
ArchitecturesInstallIn64BitMode=x64
PrivilegesRequired=admin
Uninstallable=yes
UninstallDisplayName=RustV Firefox
UninstallDisplayIcon={app}\RustV.exe,0
OutputDir=output
OutputBaseFilename=RustV-Firefox-Setup
Compression=lzma2/ultra64
SolidCompression=yes
WizardStyle=modern
SetupLogging=yes
CloseApplications=yes
CloseApplicationsFilter=RustV.exe
RestartApplications=no
UsePreviousAppDir=yes
VersionInfoVersion={#RustVVersion}.0
VersionInfoDescription=RustV Firefox with content transparency and a multi-profile manager
VersionInfoProductName=RustV Firefox
VersionInfoCompany=RustV Project
ChangesAssociations=no
[Languages]
Name: "russian"; MessagesFile: "compiler:Languages\Russian.isl"
Name: "english"; MessagesFile: "compiler:Default.isl"
[Tasks]
Name: "desktopicon"; Description: "Создать ярлык на рабочем столе"; GroupDescription: "Дополнительные ярлыки:"; Flags: unchecked
Name: "importprofile"; Description: "Импортировать профиль обычного Firefox, если он установлен"; GroupDescription: "Профиль RustV:"; Flags: unchecked
[Files]
Source: "payload\Firefox.msi"; DestDir: "{tmp}"; Flags: deleteafterinstall
Source: "payload\RustV.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "config\policies.json"; DestDir: "{app}\_RustV"; Flags: ignoreversion
Source: "scripts\Install-RustV.ps1"; DestDir: "{app}\_RustV"; Flags: ignoreversion
Source: "scripts\ProfileManager.ps1"; DestDir: "{app}\_RustV"; Flags: ignoreversion
Source: "config\autoconfig.js"; DestDir: "{app}\_RustV"; Flags: ignoreversion
Source: "config\rustv-autoconfig.js"; DestDir: "{app}\_RustV"; Flags: ignoreversion
Source: "README.txt"; DestDir: "{app}\_RustV"; Flags: ignoreversion
[Run]
Filename: "{sys}\WindowsPowerShell\v1.0\powershell.exe"; Parameters: "-NoLogo -NoProfile -ExecutionPolicy Bypass -File ""{app}\_RustV\Install-RustV.ps1"" -MsiPath ""{tmp}\Firefox.msi"" -InstallDir ""{app}"" -PolicyPath ""{app}\_RustV\policies.json"" -AutoConfigPath ""{app}\_RustV\autoconfig.js"" -RustVCfgPath ""{app}\_RustV\rustv-autoconfig.js"""; Flags: waituntilterminated runhidden; StatusMsg: "Установка Firefox и применение низкоресурсного профиля..."; Check: not WizardIsTaskSelected('importprofile')
Filename: "{sys}\WindowsPowerShell\v1.0\powershell.exe"; Parameters: "-NoLogo -NoProfile -ExecutionPolicy Bypass -File ""{app}\_RustV\Install-RustV.ps1"" -MsiPath ""{tmp}\Firefox.msi"" -InstallDir ""{app}"" -PolicyPath ""{app}\_RustV\policies.json"" -AutoConfigPath ""{app}\_RustV\autoconfig.js"" -RustVCfgPath ""{app}\_RustV\rustv-autoconfig.js"" -ImportOriginalProfile"; Flags: waituntilterminated runhidden; StatusMsg: "Установка Firefox и подготовка профиля..."; Check: WizardIsTaskSelected('importprofile')
Filename: "{app}\RustV.exe"; Description: "Запустить RustV Firefox"; Flags: postinstall nowait skipifsilent
[Icons]
Name: "{group}\RustV Firefox"; Filename: "{app}\RustV.exe"; WorkingDir: "{app}"
Name: "{group}\Удалить RustV Firefox"; Filename: "{uninstallexe}"
Name: "{autodesktop}\RustV Firefox"; Filename: "{app}\RustV.exe"; WorkingDir: "{app}"; Tasks: desktopicon
[UninstallRun]
Filename: "{app}\uninstall\helper.exe"; Parameters: "/S"; Flags: runhidden waituntilterminated skipifdoesntexist
[UninstallDelete]
Type: filesandordirs; Name: "{app}"
