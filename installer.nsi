; Installer for one user, no administrator rights needed.
; makensis -DVERSION=2.0.0 -DEXE=target\release\canvas-board.exe -DOUT=setup.exe installer.nsi
; Silent: setup.exe /S
; From a running copy: setup.exe /S /UPDATE waits for it, replaces it and starts the new one

Unicode true
!include MUI2.nsh
!include LogicLib.nsh
!include FileFunc.nsh

!define NAME "Canvas Board"
!define FILE "Canvas Board.exe"
; name before 2.0.0
!define OLD "canvas-board-native.exe"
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

!define MUI_ICON "assets\icons\icon.ico"
!define MUI_UNICON "assets\icons\icon.ico"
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

Var UPDATE

Function .onInit
  ${GetParameters} $R0
  ClearErrors
  ${GetOptions} $R0 "/UPDATE" $R1
  ${If} ${Errors}
    StrCpy $UPDATE 0
  ${Else}
    StrCpy $UPDATE 1
  ${EndIf}
FunctionEnd

; A copy in the tray keeps the .exe locked. Layouts are saved before it hides,
; so ending it loses nothing.
!macro STOP
  nsExec::Exec 'taskkill /F /IM "${FILE}"'
  Pop $0
  nsExec::Exec 'taskkill /F /IM ${OLD}'
  Pop $1
  ${If} $1 == 0
    StrCpy $0 0
  ${EndIf}
  ${If} $0 == 0
    Sleep 700
  ${EndIf}
!macroend

Section "${NAME}"
  SectionIn RO
  ${If} $UPDATE == 1
    ; it is closing by itself
    Sleep 1500
  ${EndIf}
  !insertmacro STOP
  SetOutPath "$INSTDIR"
  File "/oname=${FILE}" "${EXE}"
  Delete "$INSTDIR\${OLD}"
  WriteUninstaller "$INSTDIR\uninstall.exe"
  CreateShortcut "$SMPROGRAMS\${NAME}.lnk" "$INSTDIR\${FILE}"
  WriteRegStr HKCU "${KEY}" "DisplayName" "${NAME}"
  WriteRegStr HKCU "${KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${KEY}" "DisplayIcon" "$INSTDIR\${FILE}"
  WriteRegStr HKCU "${KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${KEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKCU "${KEY}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
  WriteRegDWORD HKCU "${KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${KEY}" "NoRepair" 1
SectionEnd

Section "$(DESKTOP)"
  ; an update does not bring back a shortcut that was removed
  ${If} $UPDATE == 0
  ${OrIf} ${FileExists} "$DESKTOP\${NAME}.lnk"
    CreateShortcut "$DESKTOP\${NAME}.lnk" "$INSTDIR\${FILE}"
  ${EndIf}
SectionEnd

Section "$(EXPLORER)"
  ReadRegStr $1 HKCU "${VERB}\command" ""
  ${If} $UPDATE == 0
  ${OrIf} $1 != ""
    WriteRegStr HKCU "${VERB}" "" "$(OPENIN)"
    WriteRegStr HKCU "${VERB}" "Icon" "$INSTDIR\${FILE}"
    WriteRegStr HKCU "${VERB}\command" "" '"$INSTDIR\${FILE}" "%1"'
  ${EndIf}
SectionEnd

Section "-start again"
  ${If} $UPDATE == 1
    Exec '"$INSTDIR\${FILE}"'
  ${EndIf}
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
