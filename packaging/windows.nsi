; The Windows installer; package.sh --installers runs this with makensis, on any system.
Unicode true
!include MUI2.nsh
!include LogicLib.nsh
!include x64.nsh

!define UNINSTALL_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\co.tipgg.obs-plugin"

Name "TipGG for OBS Studio"
OutFile "..\target\TipGG-OBS-Windows.exe"
RequestExecutionLevel admin
ManifestDPIAware true
SetCompressor /SOLID lzma
AllowSkipFiles off

!define MUI_FINISHPAGE_TITLE "TipGG is installed"
!define MUI_FINISHPAGE_TEXT "Open OBS. The panel is under Docks > TipGG."
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

; OBS holds this mutex while it runs, and Windows locks the plugin's file. The streamer closes OBS, never this.
!macro WaitForObs
  ${Do}
    System::Call 'kernel32::OpenMutex(i 0x100000, i 0, t "OBSStudioCore") p .r0'
    ${If} $0 P= 0
      ${ExitDo}
    ${EndIf}
    System::Call 'kernel32::CloseHandle(p r0)'
    MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "OBS Studio is open. Close it, then click Retry." /SD IDCANCEL IDRETRY +2
    Abort
  ${Loop}
!macroend

Function .onInit
  ${IfNot} ${RunningX64}
    MessageBox MB_OK|MB_ICONSTOP "TipGG for OBS Studio needs 64-bit Windows." /SD IDOK
    Abort
  ${EndIf}
  !insertmacro WaitForObs
  SetShellVarContext all
  SetRegView 64
  ; Where OBS looks for plugins, wherever OBS itself is installed.
  StrCpy $INSTDIR "$APPDATA\obs-studio\plugins\tipgg"
FunctionEnd

Function un.onInit
  !insertmacro WaitForObs
  SetRegView 64
FunctionEnd

Section
  SetOutPath "$INSTDIR\bin\64bit"
  File "..\target\x86_64-pc-windows-gnu\release\tipgg.dll"
  SetOutPath "$INSTDIR"
  File /oname=LICENSE.txt "..\LICENSE"
  File "..\target\THIRD-PARTY-NOTICES.txt"
  WriteUninstaller "$INSTDIR\uninstall.exe"
  WriteRegStr HKLM "${UNINSTALL_KEY}" "DisplayName" "TipGG for OBS Studio"
  WriteRegStr HKLM "${UNINSTALL_KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKLM "${UNINSTALL_KEY}" "Publisher" "TipGG"
  WriteRegStr HKLM "${UNINSTALL_KEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegDWORD HKLM "${UNINSTALL_KEY}" "NoModify" 1
  WriteRegDWORD HKLM "${UNINSTALL_KEY}" "NoRepair" 1
SectionEnd

Section Uninstall
  Delete "$INSTDIR\bin\64bit\tipgg.dll"
  RMDir "$INSTDIR\bin\64bit"
  RMDir "$INSTDIR\bin"
  Delete "$INSTDIR\LICENSE.txt"
  Delete "$INSTDIR\THIRD-PARTY-NOTICES.txt"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
  DeleteRegKey HKLM "${UNINSTALL_KEY}"
SectionEnd
