; OpenDesk Terminal installer (NSIS), built on Linux by
; scripts/package-windows-cross.sh. It upgrades in place, including on
; top of the Inno Setup one (opentern.iss), and leaves %APPDATA%\opentern
; alone. Text is Spanish: this build is for the owner only.
Unicode true
!include MUI2.nsh
!include LogicLib.nsh
!include x64.nsh
Name "OpenDesk Terminal"
OutFile "${OUT}"
RequestExecutionLevel user
SetCompressor /SOLID lzma
InstallDir "$LOCALAPPDATA\Programs\Opentern"
VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "OpenDesk Terminal"
VIAddVersionKey "FileDescription" "OpenDesk Terminal (instalador)"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" "MIT License"
!define MUI_ICON "${WORK}/opentern.ico"
!define MUI_UNICON "${WORK}/opentern.ico"
!define MUI_FINISHPAGE_RUN "$INSTDIR\opentern.exe"
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "Spanish"
!define INNO "Software\Microsoft\Windows\CurrentVersion\Uninstall\{6B43380A-7DA8-43A5-98A1-57609724C945}_is1"
!define OWN "Software\Microsoft\Windows\CurrentVersion\Uninstall\OpenDeskTerminal"
Var Inno

Function .onInit
  ${IfNot} ${RunningX64}
    MessageBox MB_OK|MB_ICONSTOP "OpenDesk Terminal necesita Windows de 64 bits." /SD IDOK
    Abort
  ${EndIf}
  SetRegView 64
  ; The official installer's folder, when that version is there: the
  ; update goes on top of it and its uninstaller keeps working.
  ReadRegStr $Inno HKCU "${INNO}" "InstallLocation"
  ${If} $Inno != ""
    StrCpy $INSTDIR $Inno
  ${EndIf}
FunctionEnd

Section
  SetRegView 64
  SetOutPath "$INSTDIR"
  ; A running copy holds the file: ask, never kill it.
  retry:
  ClearErrors
  ${If} ${FileExists} "$INSTDIR\opentern.exe"
    Delete "$INSTDIR\opentern.exe"
    ${If} ${Errors}
      MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "OpenDesk Terminal está abierta. Ciérrala y pulsa Reintentar." /SD IDCANCEL IDRETRY retry
      Abort "Instalación cancelada: la versión anterior sigue en su sitio."
    ${EndIf}
  ${EndIf}
  File "${WORK}/opentern.exe"
  File "/oname=LICENSE.txt" "${SRC}/LICENSE"
  File "${SRC}/README.md"
  File "${SRC}/THIRD-PARTY-LICENSES.txt"
  CreateShortCut "$SMPROGRAMS\OpenDesk Terminal.lnk" "$INSTDIR\opentern.exe"
  ${If} $Inno == ""
    WriteUninstaller "$INSTDIR\desinstalar.exe"
    WriteRegStr HKCU "${OWN}" "DisplayName" "OpenDesk Terminal"
    WriteRegStr HKCU "${OWN}" "DisplayVersion" "${VERSION}"
    WriteRegStr HKCU "${OWN}" "DisplayIcon" "$INSTDIR\opentern.exe"
    WriteRegStr HKCU "${OWN}" "InstallLocation" "$INSTDIR"
    WriteRegStr HKCU "${OWN}" "UninstallString" '"$INSTDIR\desinstalar.exe"'
  ${EndIf}
SectionEnd

Section Uninstall
  SetRegView 64
  Delete "$INSTDIR\opentern.exe"
  Delete "$INSTDIR\LICENSE.txt"
  Delete "$INSTDIR\README.md"
  Delete "$INSTDIR\THIRD-PARTY-LICENSES.txt"
  Delete "$INSTDIR\desinstalar.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\OpenDesk Terminal.lnk"
  DeleteRegKey HKCU "${OWN}"
SectionEnd
