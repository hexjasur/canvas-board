; Installer for one user, no administrator rights needed.
; makensis -DVERSION=0.2.0 -DEXE=target\release\canvas-board-native.exe -DOUT=setup.exe installer.nsi
; Silent: setup.exe /S

Unicode true
!include MUI2.nsh
!include LogicLib.nsh

!define NAME "Canvas Board"
!define FILE "canvas-board-native.exe"
!define KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\CanvasBoardNative"
!define VERB "Software\Classes\Directory\shell\CanvasBoardNative"

Name "${NAME}"
OutFile "${OUT}"
InstallDir "$LOCALAPPDATA\Programs\${NAME}"
InstallDirRegKey HKCU "${KEY}" "InstallLocation"
RequestExecutionLevel user
SetCompressor /SOLID lzma
VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "${NAME}"
VIAddVersionKey "FileDescription" "${NAME} setup"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" ""

!define MUI_ICON "..\src-tauri\icons\icon.ico"
!define MUI_UNICON "..\src-tauri\icons\icon.ico"
!define MUI_COMPONENTSPAGE_NODESC
!define MUI_FINISHPAGE_RUN "$INSTDIR\${FILE}"
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "Uzbek"

LangString DESKTOP ${LANG_ENGLISH} "Desktop shortcut"
LangString DESKTOP ${LANG_UZBEK} "Ish stolida yorliq"
LangString EXPLORER ${LANG_ENGLISH} "Right-click a folder: Open in ${NAME}"
LangString EXPLORER ${LANG_UZBEK} "Papka menyusida: ${NAME} da ochish"
LangString OPENIN ${LANG_ENGLISH} "Open in ${NAME}"
LangString OPENIN ${LANG_UZBEK} "${NAME} da ochish"

; A copy in the tray keeps the .exe locked. Layouts are saved before it hides,
; so ending it loses nothing.
!macro STOP
  nsExec::Exec 'taskkill /F /IM ${FILE}'
  Pop $0
  ${If} $0 == 0
    Sleep 700
  ${EndIf}
!macroend

Section "${NAME}"
  SectionIn RO
  !insertmacro STOP
  SetOutPath "$INSTDIR"
  File "/oname=${FILE}" "${EXE}"
  WriteUninstaller "$INSTDIR\uninstall.exe"
  CreateShortcut "$SMPROGRAMS\${NAME}.lnk" "$INSTDIR\${FILE}"
  WriteRegStr HKCU "${KEY}" "DisplayName" "${NAME} (native)"
  WriteRegStr HKCU "${KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${KEY}" "DisplayIcon" "$INSTDIR\${FILE}"
  WriteRegStr HKCU "${KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${KEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKCU "${KEY}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
  WriteRegDWORD HKCU "${KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${KEY}" "NoRepair" 1
SectionEnd

Section "$(DESKTOP)"
  CreateShortcut "$DESKTOP\${NAME}.lnk" "$INSTDIR\${FILE}"
SectionEnd

Section "$(EXPLORER)"
  WriteRegStr HKCU "${VERB}" "" "$(OPENIN)"
  WriteRegStr HKCU "${VERB}" "Icon" "$INSTDIR\${FILE}"
  WriteRegStr HKCU "${VERB}\command" "" '"$INSTDIR\${FILE}" "%1"'
SectionEnd

Section "Uninstall"
  !insertmacro STOP
  Delete "$INSTDIR\${FILE}"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\${NAME}.lnk"
  Delete "$DESKTOP\${NAME}.lnk"
  DeleteRegKey HKCU "${KEY}"
  DeleteRegKey HKCU "${VERB}"
  ; tabs and positions in %APPDATA%\canvas-board-native stay
SectionEnd
