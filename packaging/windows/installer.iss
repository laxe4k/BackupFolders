; Installeur Windows (Inno Setup 6) — compilé par la CI :
;   ISCC /DAppVersion=x.y.z /DSourceExe=chemin\backupfolders.exe /DOutputName=nom packaging\windows\installer.iss
; Installation par utilisateur (pas d'admin) dans %LOCALAPPDATA%\Programs\BackupFolders :
; l'appli peut ainsi se mettre à jour toute seule en relançant cet installeur en silencieux.

#define AppName "Backup Folders"
#define AppExe "backupfolders.exe"
#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif
#ifndef SourceExe
  #define SourceExe "..\..\target\release\backupfolders.exe"
#endif
#ifndef OutputName
  #define OutputName "backupfolders-windows-x64-setup"
#endif
#ifndef OutputDir
  #define OutputDir "..\..\dist"
#endif

[Setup]
AppId={{B7E2C4A1-5D3F-4C8E-9A61-2F0D8B3E7C15}
AppName={#AppName}
AppVersion={#AppVersion}
AppVerName={#AppName} {#AppVersion}
AppPublisher=Laxe4k
AppPublisherURL=https://github.com/laxe4k/BackupFolders
AppUpdatesURL=https://github.com/laxe4k/BackupFolders/releases
DefaultDirName={autopf}\BackupFolders
DisableProgramGroupPage=yes
DisableDirPage=auto
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
SetupIconFile=..\..\assets\logo.ico
UninstallDisplayIcon={app}\{#AppExe}
UninstallDisplayName={#AppName}
OutputDir={#OutputDir}
OutputBaseFilename={#OutputName}
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
CloseApplications=force
RestartApplications=no

[Languages]
Name: "french"; MessagesFile: "compiler:Languages\French.isl"
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "{#SourceExe}"; DestDir: "{app}"; DestName: "{#AppExe}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\{#AppName}"; Filename: "{app}\{#AppExe}"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\{#AppExe}"; Tasks: desktopicon

[Run]
; Installation normale : case « Lancer » en fin d'assistant.
; Mise à jour silencieuse : relance seulement si l'appli a passé /RELAUNCH=1.
Filename: "{app}\{#AppExe}"; Description: "{cm:LaunchProgram,{#AppName}}"; Flags: nowait postinstall; Check: ShouldLaunch

[Code]
function ShouldLaunch: Boolean;
begin
  Result := (not WizardSilent) or (ExpandConstant('{param:RELAUNCH|0}') = '1');
end;
