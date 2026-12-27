; The installer (NSIS). scripts/installer.sh builds it and says what goes in: VERSION, APP (the program) and OUT (the
; setup).
;
; It installs for the current user, without administrator rights, and replaces an installed version in place. The
; switches, the folder and the registry entries are those of the installers up to 0.1.4, because their updater starts
; this one:
;
;   /S         shows nothing                /UPDATE    leaves the shortcuts as they are
;   /P         shows only the progress      /R         starts CaseControl when done (with /S or /P),
;   /NS        makes no shortcuts           /ARGS ...  with these arguments
;   /D=folder  comes last, without quotes
;
; PRODUCT and ID can be given too: a trial under another name never touches an installed CaseControl.

Unicode true
ManifestDPIAware true
ManifestDPIAwareness PerMonitorV2
RequestExecutionLevel user
SetCompressor /SOLID lzma

!define /ifndef PRODUCT "CaseControl"
!define /ifndef ID "de.maximiliankielholz.casecontrol"
!define EXE "casecontrol-desktop.exe"
!define PUBLISHER "maximiliankielholz"
!define HOME "Software\${PUBLISHER}"
!define UNINSTALL "Software\Microsoft\Windows\CurrentVersion\Uninstall\${PRODUCT}"

!include MUI2.nsh
!include FileFunc.nsh
!include Win\COM.nsh
!include Win\Propkey.nsh
!include Win\RestartManager.nsh

Name "${PRODUCT}"
OutFile "${OUT}"
BrandingText " "
InstallDir "$LOCALAPPDATA\${PRODUCT}"
InstallDirRegKey HKCU "${HOME}\${PRODUCT}" ""

VIProductVersion "${VERSION}.0"
VIAddVersionKey ProductName "${PRODUCT}"
VIAddVersionKey FileDescription "${PRODUCT} Setup"
VIAddVersionKey FileVersion "${VERSION}"
VIAddVersionKey ProductVersion "${VERSION}"
VIAddVersionKey LegalCopyright "GPL-2.0-or-later"

Var Passive
Var Update
Var NoShortcuts
Var DataBox
Var DeleteData

; ---- pages

!define MUI_ICON "..\icons\icon.ico"
!define MUI_UNICON "..\icons\icon.ico"
!define MUI_WELCOMEFINISHPAGE_BITMAP "side.bmp"
!define MUI_WELCOMEPAGE_TEXT "This installs ${PRODUCT} for your account and needs no administrator rights.$\r$\n$\r$\nIf ${PRODUCT} is running, it lets go of your devices and closes first. Your settings and profiles stay."

!define MUI_PAGE_CUSTOMFUNCTION_PRE SkipIfPassive
!insertmacro MUI_PAGE_WELCOME
!define MUI_PAGE_CUSTOMFUNCTION_PRE SkipIfPassive
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_RUN
!define MUI_FINISHPAGE_RUN_FUNCTION Start
; the box for the read-me makes the desktop shortcut
!define MUI_FINISHPAGE_SHOWREADME
!define MUI_FINISHPAGE_SHOWREADME_TEXT "Create desktop shortcut"
!define MUI_FINISHPAGE_SHOWREADME_FUNCTION DesktopShortcut
!define MUI_PAGE_CUSTOMFUNCTION_PRE SkipIfPassive
!insertmacro MUI_PAGE_FINISH

UninstPage custom un.Confirm un.Confirmed
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE English

; ---- helpers

; Sets `var` to 1 if the switch was given, else to 0.
!macro ReadSwitch switch var
  ClearErrors
  ${GetOptions} $CMDLINE "${switch}" ${var}
  ${If} ${Errors}
    StrCpy ${var} 0
  ${Else}
    StrCpy ${var} 1
  ${EndIf}
!macroend

; Ends a running CaseControl the way Windows does for updates, so it lets go of the devices first.
!macro CloseApp
  !insertmacro RestartManager_StartSession $R0
  ${If} $R0 != ""
    !insertmacro RestartManager_RegisterFile $R0 "$INSTDIR\${EXE}"
    System::Call 'RSTRTMGR::RmGetList(i R0, *i .r1, *i 0r2, p 0, *i .r3) i .r0'
    ${If} $0 = 234 ; ERROR_MORE_DATA: somebody runs it
      ${IfNot} ${Silent}
      ${AndIf} $Passive = 0
      ${AndIf} ${Cmd} `MessageBox MB_OKCANCEL|MB_ICONINFORMATION "${PRODUCT} is running and will be closed." IDCANCEL`
        !insertmacro RestartManager_EndSession $R0
        Abort
      ${EndIf}
      DetailPrint "Closing ${PRODUCT}..."
      !insertmacro RestartManager_Shutdown $R0
    ${EndIf}
    !insertmacro RestartManager_EndSession $R0
  ${EndIf}
!macroend

; Sets $3 to 1 if the shortcut `link` starts this CaseControl, else to 0. Uses $0 to $2.
!macro IsOurs link
  StrCpy $3 0
  !insertmacro ComHlpr_CreateInProcInstance ${CLSID_ShellLink} ${IID_IShellLink} r0 ""
  ${If} $0 P<> 0
    ${IUnknown::QueryInterface} $0 '("${IID_IPersistFile}", .r1)'
    ${If} $1 P<> 0
      ${IPersistFile::Load} $1 '("${link}", ${STGM_READ})'
      ${IShellLink::GetPath} $0 '(.r2, ${NSIS_MAX_STRLEN}, 0, 4)' ; SLGP_RAWPATH
      ${If} $2 == "$INSTDIR\${EXE}"
        StrCpy $3 1
      ${EndIf}
      ${IUnknown::Release} $1 ""
    ${EndIf}
    ${IUnknown::Release} $0 ""
  ${EndIf}
!macroend

; Makes a shortcut in `folder` that shares its button in the taskbar with the running app. Leaves one that is ours alone.
!macro MakeShortcut folder
  !insertmacro IsOurs "${folder}\${PRODUCT}.lnk"
  ${If} $3 = 0
    CreateShortcut "${folder}\${PRODUCT}.lnk" "$INSTDIR\${EXE}"
    !insertmacro ComHlpr_CreateInProcInstance ${CLSID_ShellLink} ${IID_IShellLink} r0 ""
    ${If} $0 P<> 0
      ${IUnknown::QueryInterface} $0 '("${IID_IPersistFile}", .r1)'
      ${If} $1 P<> 0
        ${IPersistFile::Load} $1 '("${folder}\${PRODUCT}.lnk", ${STGM_READWRITE})'
        ${IUnknown::QueryInterface} $0 '("${IID_IPropertyStore}", .r2)'
        ${If} $2 P<> 0
          System::Call 'OLEAUT32::SysAllocString(w "${ID}") p .r3'
          System::Call '*${SYSSTRUCT_PROPERTYKEY}(${PKEY_AppUserModel_ID}) p .r4'
          System::Call '*${SYSSTRUCT_PROPVARIANT}(${VT_BSTR},, p r3) p .r5'
          ${IPropertyStore::SetValue} $2 '($4, $5)'
          ${IPropertyStore::Commit} $2 ""
          System::Call 'OLEAUT32::SysFreeString(p r3)'
          System::Free $4
          System::Free $5
          ${IUnknown::Release} $2 ""
          ${IPersistFile::Save} $1 '("${folder}\${PRODUCT}.lnk", 1)'
        ${EndIf}
        ${IUnknown::Release} $1 ""
      ${EndIf}
      ${IUnknown::Release} $0 ""
    ${EndIf}
  ${EndIf}
!macroend

; Removes our shortcut from `folder`, and from the Start menu and the taskbar if it is pinned there.
!macro RemoveShortcut folder
  !insertmacro IsOurs "${folder}\${PRODUCT}.lnk"
  ${If} $3 = 1
    !insertmacro ComHlpr_CreateInProcInstance ${CLSID_StartMenuPin} ${IID_IStartMenuPinnedList} r0 ""
    ${If} $0 P<> 0
      System::Call 'SHELL32::SHCreateItemFromParsingName(ws, p 0, g "${IID_IShellItem}", *p 0r1)' "${folder}\${PRODUCT}.lnk"
      ${If} $1 P<> 0
        ${IStartMenuPinnedList::RemoveFromList} $0 '(r1)'
        ${IUnknown::Release} $1 ""
      ${EndIf}
      ${IUnknown::Release} $0 ""
    ${EndIf}
    Delete "${folder}\${PRODUCT}.lnk"
  ${EndIf}
!macroend

; ---- installing

Function .onInit
  !insertmacro ReadSwitch "/P" $Passive
  !insertmacro ReadSwitch "/UPDATE" $Update
  !insertmacro ReadSwitch "/NS" $NoShortcuts
FunctionEnd

Function SkipIfPassive
  ${If} $Passive = 1
    Abort
  ${EndIf}
FunctionEnd

Function DesktopShortcut
  !insertmacro MakeShortcut "$DESKTOP"
FunctionEnd

Function Start
  Exec '"$INSTDIR\${EXE}"'
FunctionEnd

Section
  SetOutPath $INSTDIR
  !insertmacro CloseApp

  ; A program that just ended, or a virus scanner, can hold the file a little longer.
  SetOverwrite try
  again:
  ${For} $1 1 40
    ClearErrors
    File "/oname=${EXE}" "${APP}"
    ${IfNot} ${Errors}
      ${ExitFor}
    ${EndIf}
    Sleep 250
  ${Next}
  ${If} $1 > 40
    MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "$INSTDIR\${EXE} cannot be written. Close ${PRODUCT} and try again." /SD IDCANCEL IDRETRY again
    Abort "$INSTDIR\${EXE} cannot be written."
  ${EndIf}
  SetOverwrite on
  WriteUninstaller "$INSTDIR\uninstall.exe"

  ; the folder, for the next installer
  WriteRegStr HKCU "${HOME}\${PRODUCT}" "" $INSTDIR
  ; the entry in Windows' list of apps
  WriteRegStr HKCU "${UNINSTALL}" DisplayName "${PRODUCT}"
  WriteRegStr HKCU "${UNINSTALL}" DisplayIcon '"$INSTDIR\${EXE}"'
  WriteRegStr HKCU "${UNINSTALL}" DisplayVersion "${VERSION}"
  WriteRegStr HKCU "${UNINSTALL}" Publisher "${PUBLISHER}"
  WriteRegStr HKCU "${UNINSTALL}" InstallLocation '"$INSTDIR"'
  WriteRegStr HKCU "${UNINSTALL}" UninstallString '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKCU "${UNINSTALL}" MainBinaryName "${EXE}" ; read by the installers up to 0.1.4
  WriteRegDWORD HKCU "${UNINSTALL}" NoModify 1
  WriteRegDWORD HKCU "${UNINSTALL}" NoRepair 1
  ${GetSize} "$INSTDIR" "/M=*.exe /S=0K /G=0" $0 $1 $2
  WriteRegDWORD HKCU "${UNINSTALL}" EstimatedSize $0

  ; Versions up to 0.1.4 drew their window with WebView2, which kept its cache here. Nothing reads it any more.
  RMDir /r "$LOCALAPPDATA\${ID}\EBWebView"
  RMDir "$LOCALAPPDATA\${ID}"

  ${If} $Update = 0
  ${AndIf} $NoShortcuts = 0
    !insertmacro MakeShortcut "$SMPROGRAMS"
    ; the last page asks about the one on the desktop
    ${If} ${Silent}
    ${OrIf} $Passive = 1
      Call DesktopShortcut
    ${EndIf}
  ${EndIf}

  ${If} $Passive = 1
    SetAutoClose true
  ${EndIf}
SectionEnd

Function .onInstSuccess
  ${If} ${Silent}
  ${OrIf} $Passive = 1
    ClearErrors
    ${GetOptions} $CMDLINE "/R" $0
    ${IfNot} ${Errors}
      StrCpy $0 ""
      ${GetOptions} $CMDLINE "/ARGS" $0
      Exec '"$INSTDIR\${EXE}" $0'
    ${EndIf}
  ${EndIf}
FunctionEnd

; ---- uninstalling

Function un.onInit
  !insertmacro ReadSwitch "/P" $Passive
  !insertmacro ReadSwitch "/UPDATE" $Update
FunctionEnd

Function un.Confirm
  ${If} $Passive = 1
    Abort
  ${EndIf}
  !insertmacro MUI_HEADER_TEXT "Uninstall ${PRODUCT}" "Remove ${PRODUCT} from your computer."
  nsDialogs::Create 1018
  Pop $0
  ${NSD_CreateLabel} 0 0 100% 30u "${PRODUCT} will be removed from $INSTDIR. Your devices go back to their own lighting."
  Pop $0
  ${NSD_CreateCheckbox} 0 40u 100% 10u "Also delete my settings and profiles"
  Pop $DataBox
  GetDlgItem $0 $HWNDPARENT 1
  SendMessage $0 ${WM_SETTEXT} 0 "STR:$(^UninstallBtn)"
  nsDialogs::Show
FunctionEnd

Function un.Confirmed
  ${NSD_GetState} $DataBox $DeleteData
FunctionEnd

Section Uninstall
  ; The app cleans up after itself first (ADR 0001 #42, src/cleanup.rs): it asks a running CaseControl to quit, removes
  ; its tasks and gives devices the colours back that they had stored themselves. It takes a bounded time and never
  ; fails.
  ;
  ; Not when another version comes right after. An update says so. The installers up to 0.1.4 offer to uninstall first
  ; and then run the uninstaller where it is; otherwise it runs from a copy in the folder for temporary files.
  ${If} $Update = 0
  ${AndIf} $EXEDIR != $INSTDIR
  ${AndIf} ${FileExists} "$INSTDIR\${EXE}"
    DetailPrint "Cleaning up tasks and saved device colours..."
    StrCpy $0 ""
    ${If} ${Silent}
      StrCpy $0 " --no-prompt" ; leaves what needs administrator rights
    ${EndIf}
    ExecWait '"$INSTDIR\${EXE}" --uninstall-cleanup$0'
  ${EndIf}
  !insertmacro CloseApp

  ${For} $1 1 40
    Delete "$INSTDIR\${EXE}"
    ${IfNot} ${FileExists} "$INSTDIR\${EXE}"
      ${ExitFor}
    ${EndIf}
    Sleep 250
  ${Next}
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
  DeleteRegKey HKCU "${UNINSTALL}"

  ${If} $Update = 0
    !insertmacro RemoveShortcut "$SMPROGRAMS"
    !insertmacro RemoveShortcut "$DESKTOP"
    DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "${PRODUCT}"
    ${If} $DeleteData = 1
      RMDir /r "$APPDATA\${PRODUCT}"
      RMDir /r "$LOCALAPPDATA\${PRODUCT}"
      DeleteRegKey HKCU "${HOME}\${PRODUCT}"
      DeleteRegKey /ifempty HKCU "${HOME}"
    ${EndIf}
  ${EndIf}

  ${If} $Passive = 1
  ${OrIf} $Update = 1
    SetAutoClose true
  ${EndIf}
SectionEnd
