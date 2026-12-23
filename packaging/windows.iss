; The Windows installer. After `cargo build --release` and packaging/third-party-notices.py:
;   ISCC /DVersion=1.2.3 packaging\windows.iss    -> target\TipGG-OBS-Windows.exe

[Setup]
AppId=co.tipgg.obs-plugin
AppName=TipGG for OBS Studio
AppVersion={#Version}
AppPublisher=TipGG
AppPublisherURL=https://tipgg.co
; Where OBS looks for plugins, wherever OBS itself is installed.
DefaultDirName={commonappdata}\obs-studio\plugins\tipgg
DisableDirPage=yes
DisableProgramGroupPage=yes
PrivilegesRequired=admin
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
; OBS holds this mutex while it runs. Setup asks the streamer to close OBS and never closes it itself.
AppMutex=OBSStudioCore
CloseApplications=no
SourceDir=..
OutputDir=target
OutputBaseFilename=TipGG-OBS-Windows
WizardStyle=modern

[Files]
Source: "target\release\tipgg.dll"; DestDir: "{app}\bin\64bit"; Flags: ignoreversion
Source: "LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion
Source: "target\THIRD-PARTY-NOTICES.txt"; DestDir: "{app}"; Flags: ignoreversion

[Messages]
SetupAppRunningError=OBS Studio is open.%n%nClose OBS, then click OK to continue, or Cancel to exit.
UninstallAppRunningError=OBS Studio is open.%n%nClose OBS, then click OK to continue, or Cancel to exit.
FinishedLabelNoIcons=TipGG is installed. Open OBS; the panel is under Docks > TipGG.
