; Per-user installer: no administrator rights, no services, no drivers.
; Build:  makensis /DVERSION=1.0.0 /DEXE=path\to\DynamicHub.exe installer\hub.nsi
; Silent: Setup.exe /S            install or upgrade
;         Uninstall.exe /S        remove the program, keep user data
;         Uninstall.exe /S /PURGE also remove settings and history
Unicode true
!include "MUI2.nsh"
!include "FileFunc.nsh"
!include "LogicLib.nsh"
!include "x64.nsh"
!include "WinVer.nsh"
!include "..\assets\brand.nsh"
!ifndef VERSION
  !error "Pass /DVERSION=x.y.z"
!endif
!ifndef OUT
  !define OUT "..\dist\${ID}-${VERSION}-setup.exe"
!endif
!define UNKEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\${ID}"
!define RUNKEY "Software\Microsoft\Windows\CurrentVersion\Run"

Name "${PRODUCT}"
OutFile "${OUT}"
InstallDir "$LOCALAPPDATA\Programs\${ID}"
InstallDirRegKey HKCU "Software\${ID}" "InstallDir"
RequestExecutionLevel user
SetCompressor /SOLID lzma
ManifestDPIAware true
BrandingText "${PRODUCT} ${VERSION}"
VIProductVersion "${VERSION}.0"
VIAddVersionKey ProductName "${PRODUCT}"
VIAddVersionKey CompanyName "${PUBLISHER}"
VIAddVersionKey FileDescription "${PRODUCT} Setup"
VIAddVersionKey FileVersion "${VERSION}"
VIAddVersionKey ProductVersion "${VERSION}"
VIAddVersionKey LegalCopyright "Copyright (c) 2026 ${PUBLISHER}"

!define MUI_ICON "..\assets\app.ico"
!define MUI_UNICON "..\assets\app.ico"
!define MUI_WELCOMEFINISHPAGE_BITMAP "..\assets\installer-side.bmp"
!define MUI_UNWELCOMEFINISHPAGE_BITMAP "..\assets\installer-side.bmp"
!define MUI_HEADERIMAGE
!define MUI_HEADERIMAGE_BITMAP "..\assets\installer-head.bmp"
!define MUI_ABORTWARNING
!define MUI_LANGDLL_REGISTRY_ROOT HKCU
!define MUI_LANGDLL_REGISTRY_KEY "Software\${ID}"
!define MUI_LANGDLL_REGISTRY_VALUENAME "InstallerLanguage"
!define MUI_FINISHPAGE_RUN "$INSTDIR\${ID}.exe"
!define MUI_FINISHPAGE_RUN_TEXT "$(L_RUN)"

; The Turkish texts that come with NSIS have spelling mistakes, so these are our own.
!define MUI_COMPONENTSPAGE_NODESC
!define MUI_WELCOMEPAGE_TEXT "$(L_WELCOME)"
!insertmacro MUI_PAGE_WELCOME
!define MUI_PAGE_HEADER_TEXT "$(L_DIR)"
!define MUI_PAGE_HEADER_SUBTEXT "$(L_DIR_SUB)"
!insertmacro MUI_PAGE_DIRECTORY
!define MUI_PAGE_HEADER_SUBTEXT "$(L_PARTS_SUB)"
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_TITLE "$(L_DONE)"
!define MUI_FINISHPAGE_TEXT "$(L_DONE_TEXT)"
!insertmacro MUI_PAGE_FINISH
!define MUI_PAGE_HEADER_TEXT "$(L_UNPARTS)"
!define MUI_PAGE_HEADER_SUBTEXT "$(L_UNPARTS_SUB)"
!insertmacro MUI_UNPAGE_COMPONENTS
!define MUI_PAGE_HEADER_SUBTEXT "$(L_UNRUN_SUB)"
!define MUI_INSTFILESPAGE_FINISHHEADER_TEXT "$(L_UNDONE)"
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "Turkish"
!insertmacro MUI_RESERVEFILE_LANGDLL

LangString L_WELCOME ${LANG_ENGLISH} "This will install ${PRODUCT} for your user account. No administrator rights are needed.$\r$\n$\r$\nClick Next to continue."
LangString L_WELCOME ${LANG_TURKISH} "${PRODUCT}, kullanıcı hesabınıza kurulacak. Yönetici izni gerekmez.$\r$\n$\r$\nDevam etmek için İleri düğmesine basın."
LangString L_DIR ${LANG_ENGLISH} "Choose a folder"
LangString L_DIR ${LANG_TURKISH} "Klasör seçimi"
LangString L_DIR_SUB ${LANG_ENGLISH} "Choose where to install ${PRODUCT}."
LangString L_DIR_SUB ${LANG_TURKISH} "${PRODUCT} uygulamasının kurulacağı klasörü seçin."
LangString L_PARTS_SUB ${LANG_ENGLISH} "Choose what to install."
LangString L_PARTS_SUB ${LANG_TURKISH} "Kurmak istediğiniz bileşenleri seçin."
LangString L_DONE ${LANG_ENGLISH} "${PRODUCT} is installed"
LangString L_DONE ${LANG_TURKISH} "${PRODUCT} kuruldu"
LangString L_DONE_TEXT ${LANG_ENGLISH} "Click Finish to close this window."
LangString L_DONE_TEXT ${LANG_TURKISH} "Bu pencereyi kapatmak için Bitir düğmesine basın."
LangString L_UNPARTS ${LANG_ENGLISH} "Uninstall ${PRODUCT}"
LangString L_UNPARTS ${LANG_TURKISH} "${PRODUCT} uygulamasını kaldır"
LangString L_UNPARTS_SUB ${LANG_ENGLISH} "Choose what to remove."
LangString L_UNPARTS_SUB ${LANG_TURKISH} "Kaldırmak istediğiniz bileşenleri seçin."
LangString L_UNRUN_SUB ${LANG_ENGLISH} "Please wait while ${PRODUCT} is removed."
LangString L_UNRUN_SUB ${LANG_TURKISH} "${PRODUCT} kaldırılırken lütfen bekleyin."
LangString L_UNDONE ${LANG_ENGLISH} "Uninstall complete"
LangString L_UNDONE ${LANG_TURKISH} "Kaldırma tamamlandı"
LangString L_APP ${LANG_ENGLISH} "Program and Start menu entry"
LangString L_APP ${LANG_TURKISH} "Program ve Başlat menüsü girdisi"
LangString L_DESK ${LANG_ENGLISH} "Desktop shortcut"
LangString L_DESK ${LANG_TURKISH} "Masaüstü kısayolu"
LangString L_AUTO ${LANG_ENGLISH} "Start with Windows"
LangString L_AUTO ${LANG_TURKISH} "Windows ile başlat"
LangString L_DATA ${LANG_ENGLISH} "Also delete my settings and history"
LangString L_DATA ${LANG_TURKISH} "Ayarlarımı ve geçmişimi de sil"
LangString L_RUN ${LANG_ENGLISH} "Start ${PRODUCT} now"
LangString L_RUN ${LANG_TURKISH} "${PRODUCT} uygulamasını şimdi başlat"
LangString L_OS ${LANG_ENGLISH} "${PRODUCT} needs 64-bit Windows 10 (version 1809) or newer."
LangString L_OS ${LANG_TURKISH} "${PRODUCT} için 64 bit Windows 10 (sürüm 1809) veya daha yenisi gerekir."
LangString L_BUSY ${LANG_ENGLISH} "${PRODUCT} is still running. Close it from the tray icon and try again."
LangString L_BUSY ${LANG_TURKISH} "${PRODUCT} hâlâ çalışıyor. Tepsi simgesinden kapatıp yeniden deneyin."

; Asks the running program to close (it saves its state) and waits until its
; file can be replaced. Never terminates it by force.
!macro CloseApp un
Function ${un}CloseApp
  IfFileExists "$INSTDIR\${ID}.exe" 0 done
  ExecWait '"$INSTDIR\${ID}.exe" --quit'
  StrCpy $1 0
  again:
    ClearErrors
    FileOpen $0 "$INSTDIR\${ID}.exe" a
    IfErrors 0 free
    IntOp $1 $1 + 1
    Sleep 250
    IntCmp $1 40 0 again
    MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "$(L_BUSY)" /SD IDCANCEL IDRETRY retry
    SetErrorLevel 3
    Abort
  retry:
    StrCpy $1 0
    Goto again
  free:
    FileClose $0
  done:
FunctionEnd
!macroend
!insertmacro CloseApp ""
!insertmacro CloseApp "un."

Function .onInit
  !insertmacro MUI_LANGDLL_DISPLAY
  ${IfNot} ${RunningX64}
  ${OrIfNot} ${AtLeastBuild} 17763
    MessageBox MB_ICONSTOP "$(L_OS)" /SD IDOK
    SetErrorLevel 2
    Abort
  ${EndIf}
FunctionEnd

Section "$(L_APP)" SecApp
  SectionIn RO
  Call CloseApp
  SetOutPath "$INSTDIR"
  File "/oname=${ID}.exe" "${EXE}"
  File "/oname=LICENSE.txt" "..\LICENSE"
  File "/oname=LICENSES.md" "..\THIRD-PARTY-NOTICES.md"
  File "..\assets\LICENSE-lucide.txt"
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  CreateShortcut "$SMPROGRAMS\${PRODUCT}.lnk" "$INSTDIR\${ID}.exe"
  WriteRegStr HKCU "Software\${ID}" "InstallDir" "$INSTDIR"
  WriteRegStr HKCU "${UNKEY}" "DisplayName" "${PRODUCT}"
  WriteRegStr HKCU "${UNKEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNKEY}" "Publisher" "${PUBLISHER}"
  WriteRegStr HKCU "${UNKEY}" "URLInfoAbout" "${SUPPORT_URL}"
  WriteRegStr HKCU "${UNKEY}" "DisplayIcon" "$INSTDIR\${ID}.exe"
  WriteRegStr HKCU "${UNKEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNKEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegStr HKCU "${UNKEY}" "QuietUninstallString" '"$INSTDIR\Uninstall.exe" /S'
  WriteRegDWORD HKCU "${UNKEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNKEY}" "NoRepair" 1
  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  IntFmt $0 "0x%08X" $0
  WriteRegDWORD HKCU "${UNKEY}" "EstimatedSize" "$0"
SectionEnd

Section /o "$(L_DESK)" SecDesk
  CreateShortcut "$DESKTOP\${PRODUCT}.lnk" "$INSTDIR\${ID}.exe"
SectionEnd

Section /o "$(L_AUTO)" SecAuto
  WriteRegStr HKCU "${RUNKEY}" "${ID}" '"$INSTDIR\${ID}.exe" --startup'
SectionEnd

Function un.onInit
  !insertmacro MUI_UNGETLANGUAGE
FunctionEnd

Section "un.${PRODUCT}"
  SectionIn RO
  Call un.CloseApp
  Delete "$INSTDIR\${ID}.exe"
  Delete "$INSTDIR\LICENSE.txt"
  Delete "$INSTDIR\LICENSES.md"
  Delete "$INSTDIR\LICENSE-lucide.txt"
  Delete "$INSTDIR\Uninstall.exe"
  ; Not recursive: files put here by someone else are left alone.
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\${PRODUCT}.lnk"
  Delete "$DESKTOP\${PRODUCT}.lnk"
  DeleteRegValue HKCU "${RUNKEY}" "${ID}"
  DeleteRegKey HKCU "${UNKEY}"
  DeleteRegKey HKCU "Software\${ID}"
SectionEnd

Section /o "un.$(L_DATA)" UnData
  RMDir /r "$LOCALAPPDATA\${ID}"
SectionEnd

Section "-un.PurgeSwitch"
  ${GetParameters} $0
  ClearErrors
  ${GetOptions} $0 "/PURGE" $1
  ${IfNot} ${Errors}
    RMDir /r "$LOCALAPPDATA\${ID}"
  ${EndIf}
SectionEnd
