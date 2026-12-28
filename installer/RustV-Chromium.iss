#ifndef RustVVersion
  #define RustVVersion "0.9.0"
#endif
[Setup]
AppId={{7B35D97D-6DF9-4FC4-9D80-B1C1730C9561}
AppName=RustV Browser
AppVersion={#RustVVersion}
AppVerName=RustV Browser {#RustVVersion}
AppPublisher=RustV Project
AppPublisherURL=https://github.com/0ibro/RustV-Browser
AppSupportURL=https://github.com/0ibro/RustV-Browser
DefaultDirName={localappdata}\Programs\RustV Browser
DefaultGroupName=RustV Browser
DisableProgramGroupPage=yes
ArchitecturesAllowed=x64
ArchitecturesInstallIn64BitMode=x64
PrivilegesRequired=lowest
Uninstallable=yes
UninstallDisplayName=RustV Browser
UninstallDisplayIcon={app}\RustV.exe,0
OutputDir=output
OutputBaseFilename=RustV-Browser-Setup
Compression=lzma2/ultra64
SolidCompression=yes
WizardStyle=modern
SetupLogging=yes
UsePreviousAppDir=yes
VersionInfoVersion={#RustVVersion}.0
VersionInfoDescription=RustV Browser powered by Chromium with a Rust process manager and memory saver
VersionInfoProductName=RustV Browser
VersionInfoCompany=RustV Project
ChangesAssociations=no
[Languages]
Name: "russian"; MessagesFile: "compiler:Languages\Russian.isl"
Name: "english"; MessagesFile: "compiler:Default.isl"
[Tasks]
Name: "desktopicon"; Description: "Создать ярлык на рабочем столе"; GroupDescription: "Дополнительные ярлыки:"; Flags: unchecked
[Files]
Source: "payload\RustV.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "payload\chromium\*"; DestDir: "{app}\Chromium"; Flags: recursesubdirs createallsubdirs ignoreversion
Source: "scripts\ProfileManager.ps1"; DestDir: "{app}\_RustV"; Flags: ignoreversion
Source: "extension\*"; DestDir: "{app}\_RustV\MemorySaver"; Flags: recursesubdirs createallsubdirs ignoreversion
Source: "README.txt"; DestDir: "{app}\_RustV"; Flags: ignoreversion
Source: "Chromium-Build.txt"; DestDir: "{app}\_RustV"; Flags: ignoreversion
[Icons]
Name: "{group}\RustV Browser"; Filename: "{app}\RustV.exe"; WorkingDir: "{app}"
Name: "{group}\Удалить RustV Browser"; Filename: "{uninstallexe}"
Name: "{autodesktop}\RustV Browser"; Filename: "{app}\RustV.exe"; WorkingDir: "{app}"; Tasks: desktopicon
[Run]
Filename: "{app}\RustV.exe"; Description: "Запустить RustV Browser"; Flags: postinstall nowait skipifsilent
[UninstallDelete]
Type: filesandordirs; Name: "{app}"
