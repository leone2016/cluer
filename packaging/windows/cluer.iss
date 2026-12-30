; Instalador de Cluer para Windows (Inno Setup 6). Lo llama build.ps1:
;   iscc /DAppVersion=<tag> /DWinVersion=<a.b.c.d> /DStage=<carpeta> /DOutDir=<carpeta> cluer.iss
; Instala para el usuario (sin pedir administrador), con acceso directo y desinstalador.

#ifndef AppVersion
  #define AppVersion "dev"
#endif
#ifndef OutName
  #define OutName "cluer-dev-windows-x64-setup"
#endif
#ifndef WinVersion
  #define WinVersion "0.0.0.0"
#endif

[Setup]
; No cambiar nunca: así Windows sabe que una versión nueva actualiza la anterior.
AppId={{6B8C2E0A-4F1D-4C55-9C1E-7A3D2B9F0C11}
AppName=Cluer
AppVersion={#AppVersion}
AppVerName=Cluer {#AppVersion}
VersionInfoVersion={#WinVersion}
AppPublisher=Cluer
AppPublisherURL=https://github.com/leone2016/cluer
DefaultDirName={autopf}\Cluer
DefaultGroupName=Cluer
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir={#OutDir}
OutputBaseFilename={#OutName}
SetupIconFile={#Stage}\cluer.ico
UninstallDisplayIcon={app}\cluer.ico
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern

[Languages]
Name: "es"; MessagesFile: "compiler:Languages\Spanish.isl"
Name: "en"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "{#Stage}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{group}\Cluer"; Filename: "{app}\bin\cluer.exe"; IconFilename: "{app}\cluer.ico"
Name: "{autodesktop}\Cluer"; Filename: "{app}\bin\cluer.exe"; IconFilename: "{app}\cluer.ico"; Tasks: desktopicon

[Run]
; La caché de lectores de imágenes de GTK lleva rutas absolutas: se escribe para esta carpeta.
Filename: "{app}\bin\gdk-pixbuf-query-loaders.exe"; Parameters: "--update-cache"; Flags: runhidden
Filename: "{app}\bin\cluer.exe"; Description: "{cm:LaunchProgram,Cluer}"; Flags: nowait postinstall skipifsilent

[UninstallDelete]
Type: files; Name: "{app}\lib\gdk-pixbuf-2.0\2.10.0\loaders.cache"
