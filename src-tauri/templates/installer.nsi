Unicode true
ManifestDPIAware true
; Add in `dpiAwareness` `PerMonitorV2` to manifest for Windows 10 1607+ (note this should not affect lower versions since they should be able to ignore this and pick up `dpiAware` `true` set by `ManifestDPIAware true`)
; Currently undocumented on NSIS's website but is in the Docs folder of source tree, see
; https://github.com/kichik/nsis/blob/5fc0b87b819a9eec006df4967d08e522ddd651c9/Docs/src/attributes.but#L286-L300
; https://github.com/tauri-apps/tauri/pull/10106
ManifestDPIAwareness PerMonitorV2

!if "{{compression}}" == "none"
  SetCompress off
!else
  ; Set the compression algorithm. We default to LZMA.
  SetCompressor /SOLID "{{compression}}"
!endif

; Keep above !include to stay ahead of any plugin command
; see https://github.com/tauri-apps/tauri/pull/15422#discussion_r3289239624
{{#if signed_plugins_path}}
!addplugindir "{{signed_plugins_path}}"
{{/if}}

!include MUI2.nsh
!include FileFunc.nsh
!include x64.nsh
!include WordFunc.nsh
!include nsDialogs.nsh
!include "utils.nsh"
!include "FileAssociation.nsh"
!include "Win\COM.nsh"
!include "Win\Propkey.nsh"
!include "StrFunc.nsh"
${StrCase}
${StrLoc}

; Comment out for release builds - macros and helpers stay in the project.
; !define DEBUG_UPGRADE

; Bisection: 0=normal, 1=noop SetFixedInstallDir, 2=noop DisableInstallDirEdit,
;            3=noop PageLeaveReinstall, 4=omit MUI_PAGE_DIRECTORY, 5=omit MUI_PAGE_STARTMENU
!define DEBUG_STAGE 0

!ifdef DEBUG_UPGRADE
  !macro DsbDebugPrint msg
    DetailPrint "DEBUG: ${msg}"
  !macroend
  !macro DsbDebugLog msg
    Push $DebugLine
    StrCpy $DebugLine "${msg}"
    Call DsbDebugWriteLine
    Pop $DebugLine
    DetailPrint "DEBUG: ${msg}"
  !macroend
  !macro DsbDebugLogUpgradeState
    !insertmacro DsbDebugLog "  VersionCompareResult=$VersionCompareResult UpdateMode=$UpdateMode InstalledVersion=$InstalledVersion NewVersion=${VERSION}"
  !macroend
  !macro DsbDebugCheckPlugin label
    IfErrors 0 +3
      !insertmacro DsbDebugLog "PLUGIN FAILED: ${label}"
      ClearErrors
  !macroend
!else
  !macro DsbDebugPrint msg
  !macroend
  !macro DsbDebugLog msg
  !macroend
  !macro DsbDebugLogUpgradeState
  !macroend
  !macro DsbDebugCheckPlugin label
  !macroend
!endif

Var LogStartTick
Var ValidationFailures
; Declared before hooks so Functions in hooks.nsh can reference $UpdateMode.
Var UpdateMode

{{#if installer_hooks}}
!include "{{installer_hooks}}"
{{/if}}

!define WEBVIEW2APPGUID "{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}"

!define MANUFACTURER "{{manufacturer}}"
!define PRODUCTNAME "{{product_name}}"
!define VERSION "{{version}}"
!define VERSIONWITHBUILD "{{version_with_build}}"
!define HOMEPAGE "{{homepage}}"
!define INSTALLMODE "{{install_mode}}"
!define LICENSE "{{license}}"
!define INSTALLERICON "{{installer_icon}}"
!define SIDEBARIMAGE "{{sidebar_image}}"
!define HEADERIMAGE "{{header_image}}"
!define UNINSTALLERICON "{{uninstaller_icon}}"
!define UNINSTALLERHEADERIMAGE "{{uninstaller_header_image}}"
!define MAINBINARYNAME "{{main_binary_name}}"
!define MAINBINARYSRCPATH "{{main_binary_path}}"
!define BUNDLEID "{{bundle_id}}"
!define COPYRIGHT "{{copyright}}"
!define OUTFILE "{{out_file}}"
!define ARCH "{{arch}}"
!define ADDITIONALPLUGINSPATH "{{additional_plugins_path}}"
!define ALLOWDOWNGRADES "{{allow_downgrades}}"
!define DISPLAYLANGUAGESELECTOR "{{display_language_selector}}"
!define INSTALLWEBVIEW2MODE "{{install_webview2_mode}}"
!define WEBVIEW2INSTALLERARGS "{{webview2_installer_args}}"
!define WEBVIEW2BOOTSTRAPPERPATH "{{webview2_bootstrapper_path}}"
!define WEBVIEW2INSTALLERPATH "{{webview2_installer_path}}"
!define MINIMUMWEBVIEW2VERSION "{{minimum_webview2_version}}"
!define UNINSTKEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\${PRODUCTNAME}"
!define MANUKEY "Software\${MANUFACTURER}"
!define MANUPRODUCTKEY "${MANUKEY}\${PRODUCTNAME}"
!define UNINSTALLERSIGNCOMMAND "{{uninstaller_sign_cmd}}"
!define ESTIMATEDSIZE "{{estimated_size}}"
!define STARTMENUFOLDER "{{start_menu_folder}}"

Var PassiveMode
Var NoShortcutMode
Var WixMode
Var OldMainBinaryName
Var VersionCompareResult
Var InstalledVersion
Var DebugFile
Var DebugLine
Var DebugTimeBuf

Name "${PRODUCTNAME}"
BrandingText "${COPYRIGHT}"
OutFile "${OUTFILE}"

; ARCH-001: DevStackBox always installs to C:\devstackbox
; PLACEHOLDER_INSTALL_DIR is kept so the perMachine RestorePreviousInstallLocation
; comparison in utils.nsh does not error; the real path is set below and in .onInit.
!define PLACEHOLDER_INSTALL_DIR "placeholder\${PRODUCTNAME}"
InstallDir "C:\devstackbox"

VIProductVersion "${VERSIONWITHBUILD}"
VIAddVersionKey "ProductName" "${PRODUCTNAME}"
VIAddVersionKey "FileDescription" "${PRODUCTNAME}"
VIAddVersionKey "LegalCopyright" "${COPYRIGHT}"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "ProductVersion" "${VERSION}"

# additional plugins
!addplugindir "${ADDITIONALPLUGINSPATH}"

; Uninstaller signing command
!if "${UNINSTALLERSIGNCOMMAND}" != ""
  !uninstfinalize '${UNINSTALLERSIGNCOMMAND}'
!endif

; Handle install mode, `perUser`, `perMachine` or `both`
!if "${INSTALLMODE}" == "perMachine"
  RequestExecutionLevel admin
!endif

!if "${INSTALLMODE}" == "currentUser"
  RequestExecutionLevel user
!endif

!if "${INSTALLMODE}" == "both"
  !define MULTIUSER_MUI
  !define MULTIUSER_INSTALLMODE_INSTDIR "${PRODUCTNAME}"
  !define MULTIUSER_INSTALLMODE_COMMANDLINE
  !if "${ARCH}" == "x64"
    !define MULTIUSER_USE_PROGRAMFILES64
  !else if "${ARCH}" == "arm64"
    !define MULTIUSER_USE_PROGRAMFILES64
  !endif
  !define MULTIUSER_INSTALLMODE_DEFAULT_REGISTRY_KEY "${UNINSTKEY}"
  !define MULTIUSER_INSTALLMODE_DEFAULT_REGISTRY_VALUENAME "CurrentUser"
  !define MULTIUSER_INSTALLMODEPAGE_SHOWUSERNAME
  !define MULTIUSER_INSTALLMODE_FUNCTION RestorePreviousInstallLocation
  !define MULTIUSER_EXECUTIONLEVEL Highest
  !include MultiUser.nsh
!endif

; Installer icon
!if "${INSTALLERICON}" != ""
  !define MUI_ICON "${INSTALLERICON}"
!endif

; Installer sidebar image
!if "${SIDEBARIMAGE}" != ""
  !define MUI_WELCOMEFINISHPAGE_BITMAP "${SIDEBARIMAGE}"
!endif

; Enable header images for installer and uninstaller pages when either image is configured.
!if "${HEADERIMAGE}" != ""
  !define MUI_HEADERIMAGE
!else if "${UNINSTALLERHEADERIMAGE}" != ""
  !define MUI_HEADERIMAGE
!endif

; Installer header image
!if "${HEADERIMAGE}" != ""
  !define MUI_HEADERIMAGE_BITMAP "${HEADERIMAGE}"
!endif

; Uninstaller header image
!if "${UNINSTALLERHEADERIMAGE}" != ""
  !define MUI_HEADERIMAGE_UNBITMAP "${UNINSTALLERHEADERIMAGE}"
!endif

; Uninstaller icon
!if "${UNINSTALLERICON}" != ""
  !define MUI_UNICON "${UNINSTALLERICON}"
!endif

; Define registry key to store installer language
!define MUI_LANGDLL_REGISTRY_ROOT "HKCU"
!define MUI_LANGDLL_REGISTRY_KEY "${MANUPRODUCTKEY}"
!define MUI_LANGDLL_REGISTRY_VALUENAME "Installer Language"

; Installer pages, must be ordered as they appear
; 1. Welcome Page
!define MUI_PAGE_CUSTOMFUNCTION_PRE SkipIfPassive
!insertmacro MUI_PAGE_WELCOME

; 2. License Page (if defined)
!if "${LICENSE}" != ""
  !define MUI_PAGE_CUSTOMFUNCTION_PRE SkipIfPassive
  !insertmacro MUI_PAGE_LICENSE "${LICENSE}"
!endif

; 3. Install mode (if it is set to `both`)
!if "${INSTALLMODE}" == "both"
  !define MUI_PAGE_CUSTOMFUNCTION_PRE SkipIfPassive
  !insertmacro MULTIUSER_PAGE_INSTALLMODE
!endif

; 4. Custom page to ask user if he wants to reinstall/uninstall
;    only if a previous installation was detected
Var ReinstallPageCheck
Page custom PageReinstall PageLeaveReinstall
Function PageReinstall
  !insertmacro DsbDebugLog "PageReinstall entered"
  ; Uninstall previous WiX installation if exists.
  ;
  ; A WiX installer stores the installation info in registry
  ; using a UUID and so we have to loop through all keys under
  ; `HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall`
  ; and check if `DisplayName` and `Publisher` keys match ${PRODUCTNAME} and ${MANUFACTURER}
  ;
  ; This has a potential issue that there maybe another installation that matches
  ; our ${PRODUCTNAME} and ${MANUFACTURER} but wasn't installed by our WiX installer,
  ; however, this should be fine since the user will have to confirm the uninstallation
  ; and they can chose to abort it if doesn't make sense.
  StrCpy $0 0
  wix_loop:
    EnumRegKey $1 HKLM "SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall" $0
    StrCmp $1 "" wix_loop_done ; Exit loop if there is no more keys to loop on
    IntOp $0 $0 + 1
    ReadRegStr $R0 HKLM "SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\$1" "DisplayName"
    ReadRegStr $R1 HKLM "SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\$1" "Publisher"
    StrCmp "$R0$R1" "${PRODUCTNAME}${MANUFACTURER}" 0 wix_loop
    ReadRegStr $R0 HKLM "SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\$1" "UninstallString"
    ${StrCase} $R1 $R0 "L"
    ${StrLoc} $R0 $R1 "msiexec" ">"
    StrCmp $R0 0 0 wix_loop_done
    StrCpy $WixMode 1
    StrCpy $R6 "SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\$1"
    Goto compare_version
  wix_loop_done:

  ; Check if there is an existing installation, if not, abort the reinstall page.
  ; Prefer SHCTX (respects install mode); fall back to HKLM then HKCU so a prior
  ; SetShellVarContext current (e.g. debug logging) cannot hide a perMachine install.
  ReadRegStr $R0 SHCTX "${UNINSTKEY}" ""
  ReadRegStr $R1 SHCTX "${UNINSTKEY}" "UninstallString"
  ${If} "$R0$R1" == ""
    ReadRegStr $R0 HKLM "${UNINSTKEY}" ""
    ReadRegStr $R1 HKLM "${UNINSTKEY}" "UninstallString"
  ${EndIf}
  ${If} "$R0$R1" == ""
    ReadRegStr $R0 HKCU "${UNINSTKEY}" ""
    ReadRegStr $R1 HKCU "${UNINSTKEY}" "UninstallString"
  ${EndIf}
  !insertmacro DsbDebugLog "PageReinstall detect: default=$R0 UninstallString=$R1 WixMode=$WixMode"
  ${If} "$R0$R1" == ""
    !insertmacro DsbDebugLog "PageReinstall Abort: no existing install"
    Abort
  ${EndIf}

  ; Compare this installar version with the existing installation
  ; and modify the messages presented to the user accordingly
  compare_version:
  StrCpy $R4 "$(older)"
  ${If} $WixMode = 1
    ReadRegStr $R0 HKLM "$R6" "DisplayVersion"
  ${Else}
    ReadRegStr $R0 SHCTX "${UNINSTKEY}" "DisplayVersion"
    ${If} $R0 == ""
      ReadRegStr $R0 HKLM "${UNINSTKEY}" "DisplayVersion"
    ${EndIf}
    ${If} $R0 == ""
      ReadRegStr $R0 HKCU "${UNINSTKEY}" "DisplayVersion"
    ${EndIf}
  ${EndIf}
  ${IfThen} $R0 == "" ${|} StrCpy $R4 "$(unknown)" ${|}

  StrCpy $InstalledVersion $R0
  Call DsbDebugLogRegistryInfo
  nsis_tauri_utils::SemverCompare "${VERSION}" $InstalledVersion
  Pop $R0
  StrCpy $VersionCompareResult $R0
  !insertmacro DsbDebugLogUpgradeState
  !insertmacro DsbDebugCheckPlugin "SemverCompare"
  ; Reinstalling the same version
  ${If} $R0 = 0
    StrCpy $R1 "$(alreadyInstalledLong)"
    StrCpy $R2 "$(addOrReinstall)"
    StrCpy $R3 "$(uninstallApp)"
    !insertmacro MUI_HEADER_TEXT "$(alreadyInstalled)" "$(chooseMaintenanceOption)"
  ; Upgrading - in-place update, no uninstall choice
  ${ElseIf} $R0 = 1
    StrCpy $UpdateMode 1
    StrCpy $R1 "$(upgradeDetected)"
    !insertmacro MUI_HEADER_TEXT "$(upgradeHeader)" "$(upgradeSubHeader)"
  ; Downgrading
  ${ElseIf} $R0 = -1
    StrCpy $R1 "$(newerVersionInstalled)"
    StrCpy $R2 "$(uninstallBeforeInstalling)"
    !if "${ALLOWDOWNGRADES}" == "true"
      StrCpy $R3 "$(dontUninstall)"
    !else
      StrCpy $R3 "$(dontUninstallDowngrade)"
    !endif
    !insertmacro MUI_HEADER_TEXT "$(alreadyInstalled)" "$(choowHowToInstall)"
  ${Else}
    Abort
  ${EndIf}

  ; Skip showing the page if passive
  ;
  ; Note that we don't call this earlier at the begining
  ; of this function because we need to populate some variables
  ; related to current installed version if detected and whether
  ; we are downgrading or not.
  ${If} $PassiveMode = 1
    Call PageLeaveReinstall
  ${Else}
    nsDialogs::Create 1018
    Pop $R4
    !insertmacro DsbDebugCheckPlugin "nsDialogs::Create"
    ${IfThen} $(^RTL) = 1 ${|} nsDialogs::SetRTL $(^RTL) ${|}

    ${NSD_CreateLabel} 0 0 100% 24u $R1
    Pop $R1

    ${If} $VersionCompareResult = 1
      ${NSD_SetFocus} $R1
    ${Else}
    ${NSD_CreateRadioButton} 30u 50u -30u 8u $R2
    Pop $R2
    ${NSD_OnClick} $R2 PageReinstallUpdateSelection

    ${NSD_CreateRadioButton} 30u 70u -30u 8u $R3
    Pop $R3
    !if "${ALLOWDOWNGRADES}" == "false"
      ${IfThen} $VersionCompareResult = -1 ${|} EnableWindow $R3 0 ${|}
    !endif
    ${NSD_OnClick} $R3 PageReinstallUpdateSelection

    ${If} $ReinstallPageCheck <> 2
      SendMessage $R2 ${BM_SETCHECK} ${BST_CHECKED} 0
    ${Else}
      SendMessage $R3 ${BM_SETCHECK} ${BST_CHECKED} 0
    ${EndIf}

    ${NSD_SetFocus} $R2
    ${EndIf}
    nsDialogs::Show
    !insertmacro DsbDebugCheckPlugin "nsDialogs::Show"
  ${EndIf}
  !insertmacro DsbDebugLog "PageReinstall leaving"
FunctionEnd
Function PageReinstallUpdateSelection
  !insertmacro DsbDebugLog "PageReinstallUpdateSelection entered"
  ${NSD_GetState} $R2 $R1
  !insertmacro DsbDebugCheckPlugin "NSD_GetState R2"
  ${If} $R1 == ${BST_CHECKED}
    StrCpy $ReinstallPageCheck 1
  ${Else}
    StrCpy $ReinstallPageCheck 2
  ${EndIf}
  !insertmacro DsbDebugLog "PageReinstallUpdateSelection leaving"
FunctionEnd
Function PageLeaveReinstall
  !insertmacro DsbDebugLog "PageLeaveReinstall entered"
  !insertmacro DsbDebugLogUpgradeState
!if "${DEBUG_STAGE}" == "3"
  !insertmacro DsbDebugLog "PageLeaveReinstall leaving (noop stage 3)"
  Return
!endif

  ; Upgrade: always in-place update - never touch radio controls
  StrCmp $VersionCompareResult 1 reinst_done
  StrCmp $UpdateMode 1 reinst_done

  ${NSD_GetState} $R2 $R1
  !insertmacro DsbDebugCheckPlugin "NSD_GetState R2"

  ; If migrating from Wix, always uninstall
  ${If} $WixMode = 1
    Goto reinst_uninstall
  ${EndIf}

  ; $R0 holds whether same(0)/upgrading(1)/downgrading(-1) version
  StrCpy $R0 $VersionCompareResult
  ; $R1 holds the radio buttons state:
  ;   1 => first choice was selected
  ;   0 => second choice was selected
  ${If} $R0 = 0 ; Same version, proceed
    ${If} $R1 = 1              ; User chose to add/reinstall
      Goto reinst_done
    ${Else}                    ; User chose to uninstall
      Goto reinst_uninstall
    ${EndIf}
  ${ElseIf} $R0 = 1 ; Upgrading
    ${If} $R1 = 1              ; User chose to uninstall
      Goto reinst_uninstall
    ${Else}
      Goto reinst_done         ; User chose NOT to uninstall
    ${EndIf}
  ${ElseIf} $R0 = -1 ; Downgrading
    ${If} $R1 = 1              ; User chose to uninstall
      Goto reinst_uninstall
    ${Else}
      Goto reinst_done         ; User chose NOT to uninstall
    ${EndIf}
  ${EndIf}

  reinst_uninstall:
    StrCpy $INSTDIR "C:\devstackbox"
    Call DsbStopServicesBeforeUpgrade
    HideWindow
    ClearErrors

    ${If} $WixMode = 1
      ReadRegStr $R1 HKLM "$R6" "UninstallString"
      ExecWait '$R1' $0
    ${Else}
      ReadRegStr $4 SHCTX "${MANUPRODUCTKEY}" ""
      ReadRegStr $R1 SHCTX "${UNINSTKEY}" "UninstallString"
      ${IfThen} $UpdateMode = 1 ${|} StrCpy $R1 "$R1 /UPDATE" ${|} ; append /UPDATE
      ${IfThen} $PassiveMode = 1 ${|} StrCpy $R1 "$R1 /P" ${|} ; append /P
      StrCpy $R1 "$R1 _?=$4" ; append uninstall directory
      ExecWait '$R1' $0
    ${EndIf}

    BringToFront

    ${IfThen} ${Errors} ${|} StrCpy $0 2 ${|} ; ExecWait failed, set fake exit code

    ${If} $0 <> 0
    ${OrIf} ${FileExists} "$INSTDIR\${MAINBINARYNAME}.exe"
      ; User cancelled wix uninstaller? return to select un/reinstall page
      ${If} $WixMode = 1
      ${AndIf} $0 = 1602
        Abort
      ${EndIf}

      ; User cancelled NSIS uninstaller? return to select un/reinstall page
      ${If} $0 = 1
        Abort
      ${EndIf}

      ; Other erros? show generic error message and return to select un/reinstall page
      MessageBox MB_ICONEXCLAMATION "$(unableToUninstall)"
      Abort
    ${EndIf}
  reinst_done:
  !insertmacro DsbDebugLog "PageLeaveReinstall leaving"
FunctionEnd

; 5. Choose install directory page
; ARCH-001: DevStackBox installs to C:\devstackbox - show the path read-only.
!define MUI_DIRECTORYPAGE_TEXT_TOP "Choose the installation location"
!define MUI_DIRECTORYPAGE_TEXT "DevStackBox installs to a fixed location. Your projects and services expect this path."
!define MUI_PAGE_CUSTOMFUNCTION_PRE SetFixedInstallDir
!define MUI_PAGE_CUSTOMFUNCTION_SHOW DisableInstallDirEdit
!if "${DEBUG_STAGE}" != "4"
!insertmacro MUI_PAGE_DIRECTORY
!endif
!undef MUI_PAGE_CUSTOMFUNCTION_PRE
!undef MUI_PAGE_CUSTOMFUNCTION_SHOW

; 6. Start menu shortcut page
Var AppStartMenuFolder
!if "${STARTMENUFOLDER}" != ""
  !define MUI_PAGE_CUSTOMFUNCTION_PRE SkipIfPassive
  !define MUI_STARTMENUPAGE_DEFAULTFOLDER "${STARTMENUFOLDER}"
!else
  !define MUI_PAGE_CUSTOMFUNCTION_PRE Skip
!endif
!if "${DEBUG_STAGE}" != "5"
!insertmacro MUI_PAGE_STARTMENU Application $AppStartMenuFolder
!endif

; Local HTTPS is provisioned in the original interactive user's context.
Var EnableLocalHttps
Var LocalHttpsCheckbox
Page custom LocalHttpsPage LocalHttpsLeave
Function LocalHttpsPage
  ${IfThen} $PassiveMode = 1 ${|} Abort ${|}
  nsDialogs::Create 1018
  Pop $0
  ${NSD_CreateLabel} 0 0 100% 48u "DevStackBox can prepare trusted HTTPS for localhost automatically. A private certificate authority is created for your Windows account. Its certificates are trusted by your browsers on this computer."
  Pop $0
  ${NSD_CreateCheckbox} 0 58u 100% 20u "Set up trusted local HTTPS (recommended)"
  Pop $LocalHttpsCheckbox
  ${If} $EnableLocalHttps == ""
    ${NSD_Check} $LocalHttpsCheckbox
  ${Else}
    ${NSD_SetState} $LocalHttpsCheckbox $EnableLocalHttps
  ${EndIf}
  ${NSD_CreateLabel} 0 90u 100% 45u "DevStackBox sets up HTTPS when you first open the app. Windows may ask you to trust a certificate. Check Apache > HTTPS for the result."
  Pop $0
  nsDialogs::Show
FunctionEnd
Function LocalHttpsLeave
  ${NSD_GetState} $LocalHttpsCheckbox $EnableLocalHttps
FunctionEnd

; 7. Installation page
!insertmacro MUI_PAGE_INSTFILES

; 8. Finish page
;
; Don't auto jump to finish page after installation page,
; because the installation page has useful info that can be used debug any issues with the installer.
!define MUI_FINISHPAGE_NOAUTOCLOSE
; Use show readme button in the finish page as a button create a desktop shortcut
!define MUI_FINISHPAGE_SHOWREADME
!define MUI_FINISHPAGE_SHOWREADME_TEXT "$(createDesktop)"
!define MUI_FINISHPAGE_SHOWREADME_FUNCTION CreateOrUpdateDesktopShortcut
; Show run app after installation.
!define MUI_FINISHPAGE_RUN
!define MUI_FINISHPAGE_RUN_FUNCTION RunMainBinary
!define MUI_PAGE_CUSTOMFUNCTION_PRE SkipIfPassive
!insertmacro MUI_PAGE_FINISH

Function RunMainBinary
  nsis_tauri_utils::RunAsUser "$INSTDIR\${MAINBINARYNAME}.exe" ""
FunctionEnd

; Uninstaller Pages
; 1. Custom options page - choose what to keep
Var KeepUserDataCheckbox
Var KeepUserDataCheckboxState
Var KeepWwwCheckbox
Var KeepWwwCheckboxState

UninstPage custom un.UninstallOptionsShow un.UninstallOptionsLeave

Function un.UninstallOptionsShow
  ${IfThen} $PassiveMode = 1 ${|} Abort ${|}

  !insertmacro MUI_HEADER_TEXT "$(unOptionsTitle)" "$(unOptionsSubTitle)"

  nsDialogs::Create 1018
  Pop $0
  ${IfThen} $(^RTL) = 1 ${|} nsDialogs::SetRTL $(^RTL) ${|}

  ${NSD_CreateCheckbox} 0 0u 100% 12u "$(unKeepWebsites)"
  Pop $KeepWwwCheckbox
  SendMessage $KeepWwwCheckbox ${BM_SETCHECK} ${BST_CHECKED} 0

  ${NSD_CreateLabel} 0 16u 100% 12u "$(unKeepWebsitesPath)"
  Pop $R0

  ${NSD_CreateCheckbox} 0 36u 100% 12u "$(unKeepAppData)"
  Pop $KeepUserDataCheckbox
  SendMessage $KeepUserDataCheckbox ${BM_SETCHECK} ${BST_CHECKED} 0

  ${NSD_CreateLabel} 0 52u 100% 90u "$(unKeepAppDataDesc)"
  Pop $R0

  nsDialogs::Show
FunctionEnd

Function un.UninstallOptionsLeave
  SendMessage $KeepWwwCheckbox ${BM_GETCHECK} 0 0 $KeepWwwCheckboxState
  SendMessage $KeepUserDataCheckbox ${BM_GETCHECK} 0 0 $KeepUserDataCheckboxState
FunctionEnd

; 2. Confirm uninstall page
!define MUI_PAGE_CUSTOMFUNCTION_PRE un.SkipIfPassive
!insertmacro MUI_UNPAGE_CONFIRM

; 2. Uninstalling Page
!insertmacro MUI_UNPAGE_INSTFILES

;Languages
{{#each languages}}
!insertmacro MUI_LANGUAGE "{{this}}"
{{/each}}
!insertmacro MUI_RESERVEFILE_LANGDLL
{{#each language_files}}
  !include "{{this}}"
{{/each}}

; DevStackBox uninstaller strings (after MUI_LANGUAGE so ${LANG_ENGLISH} is defined)
LangString unOptionsTitle ${LANG_ENGLISH} "Uninstall ${PRODUCTNAME}"
LangString unOptionsSubTitle ${LANG_ENGLISH} "Choose what to keep after uninstalling DevStackBox."
LangString unKeepWebsites ${LANG_ENGLISH} "Keep websites"
LangString unKeepWebsitesPath ${LANG_ENGLISH} "C:\devstackbox\www"
LangString unKeepAppData ${LANG_ENGLISH} "Keep application data"
LangString unKeepAppDataDesc ${LANG_ENGLISH} "Application data includes:$\r$\n$\r$\n- MySQL databases$\r$\n- Configuration files$\r$\n- Logs$\r$\n- SSL certificates$\r$\n$\r$\nLocation:$\r$\n%LOCALAPPDATA%\devstackbox"
LangString upgradeDetected ${LANG_ENGLISH} "Existing installation detected.$\r$\n$\r$\nDevStackBox will be upgraded to version ${VERSION}."
LangString upgradeHeader ${LANG_ENGLISH} "Update DevStackBox"
LangString upgradeSubHeader ${LANG_ENGLISH} "Click Next to upgrade, or Cancel to exit."

!ifdef DEBUG_UPGRADE
Function DsbDebugFormatLocalTime
  Push $0
  Push $1
  Push $2
  Push $3
  Push $4
  Push $5
  Push $6
  ; FileFunc GetTime - day, month, year, weekday, hour, minute, second
  ; No System::Call (avoids System.dll AV from $9/$R9 mismatch)
  ${GetTime} "" "L" $0 $1 $2 $3 $4 $5 $6
  StrCpy $DebugTimeBuf "$2-$1-$0 $4:$5:$6"
  Pop $6
  Pop $5
  Pop $4
  Pop $3
  Pop $2
  Pop $1
  Pop $0
FunctionEnd

Function DsbDebugWriteOnePath
  Pop $R9
  Push $DebugFile
  ClearErrors
  FileOpen $DebugFile $R9 a
  IfErrors write_one_done
  FileSeek $DebugFile 0 END
  FileWrite $DebugFile "$DebugTimeBuf $DebugLine$\r$\n"
  FileClose $DebugFile
  write_one_done:
  Pop $DebugFile
FunctionEnd

Function DsbDebugWriteLine
  Push $R8
  Call DsbDebugFormatLocalTime
  ; 1) Install dir - most reliable on upgrade tests
  CreateDirectory "C:\devstackbox"
  StrCpy $R9 "C:\devstackbox\install-debug.log"
  Push $R9
  Call DsbDebugWriteOnePath
  ; 2) Beside setup exe
  StrCpy $R9 "$EXEDIR\devstackbox-install-debug.log"
  Push $R9
  Call DsbDebugWriteOnePath
  ; 3) LOCALAPPDATA via env - never SetShellVarContext (that flips SHCTX to HKCU
  ;    and breaks PageReinstall / perMachine registry reads)
  ReadEnvStr $R8 "LOCALAPPDATA"
  StrCmp $R8 "" debug_write_temp
  CreateDirectory "$R8\devstackbox"
  StrCpy $R9 "$R8\devstackbox\install-debug.log"
  Push $R9
  Call DsbDebugWriteOnePath
  debug_write_temp:
  ; 4) TEMP
  StrCpy $R9 "$TEMP\devstackbox-install-debug.log"
  Push $R9
  Call DsbDebugWriteOnePath
  Pop $R8
FunctionEnd

Function DsbDebugWriteSessionHeader
  Push $R9
  Push $R8
  Push $DebugFile
  Call DsbDebugFormatLocalTime
  StrCpy $0 0
  header_loop:
    StrCmp $0 0 header_instdir
    StrCmp $0 1 header_exedir
    StrCmp $0 2 header_local
    StrCmp $0 3 header_temp
    Goto header_done
  header_instdir:
    CreateDirectory "C:\devstackbox"
    StrCpy $R9 "C:\devstackbox\install-debug.log"
    Goto header_write
  header_exedir:
    StrCpy $R9 "$EXEDIR\devstackbox-install-debug.log"
    Goto header_write
  header_local:
    ReadEnvStr $R8 "LOCALAPPDATA"
    StrCmp $R8 "" header_next
    CreateDirectory "$R8\devstackbox"
    StrCpy $R9 "$R8\devstackbox\install-debug.log"
    Goto header_write
  header_temp:
    StrCpy $R9 "$TEMP\devstackbox-install-debug.log"
  header_write:
    ClearErrors
    FileOpen $DebugFile $R9 a
    IfErrors header_next
    FileSeek $DebugFile 0 END
    FileWrite $DebugFile "$\r$\n================================================$\r$\n"
    FileWrite $DebugFile "DevStackBox Installer Debug$\r$\n"
    FileWrite $DebugFile "Version: ${VERSION}$\r$\n"
    FileWrite $DebugFile "Time: $DebugTimeBuf$\r$\n"
    FileWrite $DebugFile "EXEDIR: $EXEDIR$\r$\n"
    FileWrite $DebugFile "DEBUG_STAGE=${DEBUG_STAGE}$\r$\n"
    FileWrite $DebugFile "================================================$\r$\n"
    FileClose $DebugFile
  header_next:
    IntOp $0 $0 + 1
    Goto header_loop
  header_done:
  Pop $DebugFile
  Pop $R8
  Pop $R9
FunctionEnd

Function DsbDebugLogRegistryInfo
  Push $DebugLine
  ReadRegStr $R0 SHCTX "${UNINSTKEY}" "DisplayName"
  ReadRegStr $R1 SHCTX "${UNINSTKEY}" "Publisher"
  ReadRegStr $R2 SHCTX "${UNINSTKEY}" "InstallLocation"
  ReadRegStr $R3 SHCTX "${UNINSTKEY}" "UninstallString"
  ReadRegStr $R4 SHCTX "${UNINSTKEY}" "QuietUninstallString"
  StrCpy $DebugLine "  Registry DisplayName=$R0"
  Call DsbDebugWriteLine
  StrCpy $DebugLine "  Registry Publisher=$R1"
  Call DsbDebugWriteLine
  StrCpy $DebugLine "  Registry DisplayVersion=$InstalledVersion"
  Call DsbDebugWriteLine
  StrCpy $DebugLine "  Registry InstallLocation=$R2"
  Call DsbDebugWriteLine
  StrCpy $DebugLine "  Registry UninstallString=$R3"
  Call DsbDebugWriteLine
  StrCpy $DebugLine "  Registry QuietUninstallString=$R4"
  Call DsbDebugWriteLine
  Pop $DebugLine
FunctionEnd
!else
Function DsbDebugWriteLine
FunctionEnd
Function DsbDebugWriteSessionHeader
FunctionEnd
Function DsbDebugLogRegistryInfo
FunctionEnd
!endif

Function .onInit
  ; Only LocalHttpsLeave records a user choice. Unattended installs leave it unset.
  StrCpy $EnableLocalHttps ""
  !ifdef DEBUG_UPGRADE
    ; Inline bootstrap - no helpers, no System::Call - proves .onInit ran
    ClearErrors
    CreateDirectory "C:\devstackbox"
    FileOpen $DebugFile "C:\devstackbox\install-debug.log" a
    IfErrors bootstrap_done
    FileSeek $DebugFile 0 END
    FileWrite $DebugFile "BOOTSTRAP ${VERSION} DEBUG_STAGE=${DEBUG_STAGE}$\r$\n"
    FileClose $DebugFile
    bootstrap_done:
    Push $DebugLine
    StrCpy $DebugLine ".onInit bootstrap (first instruction)"
    Call DsbDebugWriteLine
    Pop $DebugLine
    Call DsbDebugWriteSessionHeader
  !endif
  ${GetOptions} $CMDLINE "/P" $PassiveMode
  ${IfNot} ${Errors}
    StrCpy $PassiveMode 1
  ${EndIf}

  ${GetOptions} $CMDLINE "/NS" $NoShortcutMode
  ${IfNot} ${Errors}
    StrCpy $NoShortcutMode 1
  ${EndIf}

  ${GetOptions} $CMDLINE "/UPDATE" $UpdateMode
  ${IfNot} ${Errors}
    StrCpy $UpdateMode 1
  ${EndIf}

  !if "${DISPLAYLANGUAGESELECTOR}" == "true"
    !insertmacro MUI_LANGDLL_DISPLAY
  !endif

  !insertmacro SetContext

  ; ARCH-001: force install dir unconditionally so RestorePreviousInstallLocation
  ; (called via MULTIUSER_INSTALLMODE_FUNCTION inside SetContext) cannot override it.
  StrCpy $INSTDIR "C:\devstackbox"


  !if "${INSTALLMODE}" == "both"
    !insertmacro MULTIUSER_INIT
  !endif
FunctionEnd


Section EarlyChecks
  ; Abort silent installer if downgrades is disabled
  !if "${ALLOWDOWNGRADES}" == "false"
  ${If} ${Silent}
    ; If downgrading
    ${If} $R0 = -1
      System::Call 'kernel32::AttachConsole(i -1)i.r0'
      ${If} $0 <> 0
        System::Call 'kernel32::GetStdHandle(i -11)i.r0'
        System::call 'kernel32::SetConsoleTextAttribute(i r0, i 0x0004)' ; set red color
        FileWrite $0 "$(silentDowngrades)"
      ${EndIf}
      Abort
    ${EndIf}
  ${EndIf}
  !endif

SectionEnd

Section WebView2
  ; Check if Webview2 is already installed and skip this section
  ${If} ${RunningX64}
    ReadRegStr $4 HKLM "SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\${WEBVIEW2APPGUID}" "pv"
  ${Else}
    ReadRegStr $4 HKLM "SOFTWARE\Microsoft\EdgeUpdate\Clients\${WEBVIEW2APPGUID}" "pv"
  ${EndIf}
  ${If} $4 == ""
    ReadRegStr $4 HKCU "SOFTWARE\Microsoft\EdgeUpdate\Clients\${WEBVIEW2APPGUID}" "pv"
  ${EndIf}

  ${If} $4 == ""
    ; Webview2 installation
    ;
    ; Skip if updating
    ${If} $UpdateMode <> 1
      !if "${INSTALLWEBVIEW2MODE}" == "downloadBootstrapper"
        Delete "$TEMP\MicrosoftEdgeWebview2Setup.exe"
        DetailPrint "$(webview2Downloading)"
        NSISdl::download "https://go.microsoft.com/fwlink/p/?LinkId=2124703" "$TEMP\MicrosoftEdgeWebview2Setup.exe"
        Pop $0
        ${If} $0 == "success"
          DetailPrint "$(webview2DownloadSuccess)"
        ${Else}
          DetailPrint "$(webview2DownloadError)"
          Abort "$(webview2AbortError)"
        ${EndIf}
        StrCpy $6 "$TEMP\MicrosoftEdgeWebview2Setup.exe"
        Goto install_webview2
      !endif

      !if "${INSTALLWEBVIEW2MODE}" == "embedBootstrapper"
        Delete "$TEMP\MicrosoftEdgeWebview2Setup.exe"
        File "/oname=$TEMP\MicrosoftEdgeWebview2Setup.exe" "${WEBVIEW2BOOTSTRAPPERPATH}"
        DetailPrint "$(installingWebview2)"
        StrCpy $6 "$TEMP\MicrosoftEdgeWebview2Setup.exe"
        Goto install_webview2
      !endif

      !if "${INSTALLWEBVIEW2MODE}" == "offlineInstaller"
        Delete "$TEMP\MicrosoftEdgeWebView2RuntimeInstaller.exe"
        File "/oname=$TEMP\MicrosoftEdgeWebView2RuntimeInstaller.exe" "${WEBVIEW2INSTALLERPATH}"
        DetailPrint "$(installingWebview2)"
        StrCpy $6 "$TEMP\MicrosoftEdgeWebView2RuntimeInstaller.exe"
        Goto install_webview2
      !endif

      Goto webview2_done

      install_webview2:
        DetailPrint "$(installingWebview2)"
        ; $6 holds the path to the webview2 installer
        ExecWait "$6 ${WEBVIEW2INSTALLERARGS} /install" $1
        ${If} $1 = 0
          DetailPrint "$(webview2InstallSuccess)"
        ${Else}
          DetailPrint "$(webview2InstallError)"
          Abort "$(webview2AbortError)"
        ${EndIf}
      webview2_done:
    ${EndIf}
  ${Else}
    !if "${MINIMUMWEBVIEW2VERSION}" != ""
      ${VersionCompare} "${MINIMUMWEBVIEW2VERSION}" "$4" $R0
      ${If} $R0 = 1
        update_webview:
          DetailPrint "$(installingWebview2)"
          ${If} ${RunningX64}
            ReadRegStr $R1 HKLM "SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate" "path"
          ${Else}
            ReadRegStr $R1 HKLM "SOFTWARE\Microsoft\EdgeUpdate" "path"
          ${EndIf}
          ${If} $R1 == ""
            ReadRegStr $R1 HKCU "SOFTWARE\Microsoft\EdgeUpdate" "path"
          ${EndIf}
          ${If} $R1 != ""
            ; Chromium updater docs: https://source.chromium.org/chromium/chromium/src/+/main:docs/updater/user_manual.md
            ; Modified from "HKEY_LOCAL_MACHINE\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\Microsoft EdgeWebView\ModifyPath"
            ExecWait `"$R1" /install appguid=${WEBVIEW2APPGUID}&needsadmin=true` $1
            ${If} $1 = 0
              DetailPrint "$(webview2InstallSuccess)"
            ${Else}
              MessageBox MB_ICONEXCLAMATION|MB_ABORTRETRYIGNORE "$(webview2InstallError)" IDIGNORE ignore IDRETRY update_webview
              Quit
              ignore:
            ${EndIf}
          ${EndIf}
      ${EndIf}
    !endif
  ${EndIf}
SectionEnd

Section Install
  !insertmacro DsbDebugLog "Section Install entered"
  SetOutPath $INSTDIR

  ; PREINSTALL checks for running processes before changing files.
  DetailPrint "Checking whether DevStackBox is running..."

  !ifmacrodef NSIS_HOOK_PREINSTALL
    !insertmacro NSIS_HOOK_PREINSTALL
  !endif

  !insertmacro LogPhase 2 7 "Installing application files"

  DetailPrint "Installing DevStackBox application..."
  ; Copy main executable
  File "${MAINBINARYSRCPATH}"

  DetailPrint ""
  DetailPrint "Creating directory structure..."
  ; Copy resources
  {{#each resources_dirs}}
    CreateDirectory "$INSTDIR\\{{this}}"
  {{/each}}

  DetailPrint ""
  DetailPrint "Installing Apache, MySQL, PHP, and phpMyAdmin..."
  {{#each resources}}
  !if "{{this.[1]}}" != "desktop.owner"
    File /a "/oname={{this.[1]}}" "{{@key}}"
  !endif
  {{/each}}

  DetailPrint ""
  DetailPrint "Installing runtime binaries..."
  ; Copy external binaries
  {{#each binaries}}
    File /a "/oname={{this}}" "{{@key}}"
  {{/each}}

  DetailPrint ""

  !insertmacro LogPhase 3 7 "Validating installation"
  !insertmacro ValidateInstallation

  ; Create file associations
  {{#each file_associations as |association| ~}}
    {{#each association.ext as |ext| ~}}
       !insertmacro APP_ASSOCIATE "{{ext}}" "{{or association.name ext}}" "{{association-description association.description ext}}" "$INSTDIR\${MAINBINARYNAME}.exe,0" "Open with ${PRODUCTNAME}" "$INSTDIR\${MAINBINARYNAME}.exe $\"%1$\""
    {{/each}}
  {{/each}}

  ; Register deep links
  {{#each deep_link_protocols as |protocol| ~}}
    WriteRegStr SHCTX "Software\Classes\\{{protocol}}" "URL Protocol" ""
    WriteRegStr SHCTX "Software\Classes\\{{protocol}}" "" "URL:${BUNDLEID} protocol"
    WriteRegStr SHCTX "Software\Classes\\{{protocol}}\DefaultIcon" "" "$\"$INSTDIR\${MAINBINARYNAME}.exe$\",0"
    WriteRegStr SHCTX "Software\Classes\\{{protocol}}\shell\open\command" "" "$\"$INSTDIR\${MAINBINARYNAME}.exe$\" $\"%1$\""
  {{/each}}

  ; Create uninstaller
  WriteUninstaller "$INSTDIR\uninstall.exe"

  ; Save $INSTDIR in registry for future installations
  WriteRegStr SHCTX "${MANUPRODUCTKEY}" "" $INSTDIR

  !if "${INSTALLMODE}" == "both"
    ; Save install mode to be selected by default for the next installation such as updating
    ; or when uninstalling
    WriteRegStr SHCTX "${UNINSTKEY}" $MultiUser.InstallMode 1
  !endif

  ; Remove old main binary if it doesn't match new main binary name
  ReadRegStr $OldMainBinaryName SHCTX "${UNINSTKEY}" "MainBinaryName"
  ${If} $OldMainBinaryName != ""
  ${AndIf} $OldMainBinaryName != "${MAINBINARYNAME}.exe"
    Delete "$INSTDIR\$OldMainBinaryName"
  ${EndIf}

  ; Save current MAINBINARYNAME for future updates
  WriteRegStr SHCTX "${UNINSTKEY}" "MainBinaryName" "${MAINBINARYNAME}.exe"

  ; Registry information for add/remove programs
  WriteRegStr SHCTX "${UNINSTKEY}" "DisplayName" "${PRODUCTNAME}"
  WriteRegStr SHCTX "${UNINSTKEY}" "DisplayIcon" "$\"$INSTDIR\${MAINBINARYNAME}.exe$\""
  WriteRegStr SHCTX "${UNINSTKEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr SHCTX "${UNINSTKEY}" "Publisher" "${MANUFACTURER}"
  WriteRegStr SHCTX "${UNINSTKEY}" "InstallLocation" "$\"$INSTDIR$\""
  WriteRegStr SHCTX "${UNINSTKEY}" "UninstallString" "$\"$INSTDIR\uninstall.exe$\""
  WriteRegDWORD SHCTX "${UNINSTKEY}" "NoModify" "1"
  WriteRegDWORD SHCTX "${UNINSTKEY}" "NoRepair" "1"

  ${GetSize} "$INSTDIR" "/M=uninstall.exe /S=0K /G=0" $0 $1 $2
  IntOp $0 $0 + ${ESTIMATEDSIZE}
  IntFmt $0 "0x%08X" $0
  WriteRegDWORD SHCTX "${UNINSTKEY}" "EstimatedSize" "$0"

  !if "${HOMEPAGE}" != ""
    WriteRegStr SHCTX "${UNINSTKEY}" "URLInfoAbout" "${HOMEPAGE}"
    WriteRegStr SHCTX "${UNINSTKEY}" "URLUpdateInfo" "${HOMEPAGE}"
    WriteRegStr SHCTX "${UNINSTKEY}" "HelpLink" "${HOMEPAGE}"
  !endif

  !ifmacrodef NSIS_HOOK_POSTINSTALL
    !insertmacro NSIS_HOOK_POSTINSTALL
  !endif

  ; Create start menu shortcut
  !insertmacro LogPhase 5 7 "Creating shortcuts"
  !insertmacro MUI_STARTMENU_WRITE_BEGIN Application
    Call CreateOrUpdateStartMenuShortcut
  !insertmacro MUI_STARTMENU_WRITE_END

  ; Create desktop shortcut for silent and passive installers
  ; because finish page will be skipped
  ${If} $PassiveMode = 1
  ${OrIf} ${Silent}
    Call CreateOrUpdateDesktopShortcut
  ${EndIf}

  !insertmacro LogPhase 6 7 "Finalizing installation"

  !insertmacro LogPhase 7 7 "Summary"
  !insertmacro InstallSummary
  !insertmacro LogDuration
  ; Both Finish and /R must run only after the installation is unlocked.
  !insertmacro DsbReleaseInstallation

  ; Auto close this page for passive mode
  ${If} $PassiveMode = 1
    SetAutoClose true
  ${EndIf}
SectionEnd

Function .onInstSuccess
  ; Check for `/R` flag only in silent and passive installers because
  ; GUI installer has a toggle for the user to (re)start the app
  ${If} $PassiveMode = 1
  ${OrIf} ${Silent}
    ${GetOptions} $CMDLINE "/R" $R0
    ${IfNot} ${Errors}
      ${GetOptions} $CMDLINE "/ARGS" $R0
      nsis_tauri_utils::RunAsUser "$INSTDIR\${MAINBINARYNAME}.exe" "$R0"
    ${EndIf}
  ${EndIf}
FunctionEnd

Function un.onInit
  !insertmacro SetContext

  !if "${INSTALLMODE}" == "both"
    !insertmacro MULTIUSER_UNINIT
  !endif

  !insertmacro MUI_UNGETLANGUAGE

  ; ARCH-001: Force uninstaller to always operate on C:\devstackbox.
  ; The uninstaller reads $INSTDIR from the registry at startup.
  ; If a previous install wrote Program Files into the registry, the
  ; uninstaller would silently target the wrong directory without this override.
  StrCpy $INSTDIR "C:\devstackbox"

  ${GetOptions} $CMDLINE "/P" $PassiveMode
  ${IfNot} ${Errors}
    StrCpy $PassiveMode 1
  ${EndIf}

  ${GetOptions} $CMDLINE "/UPDATE" $UpdateMode
  ${IfNot} ${Errors}
    StrCpy $UpdateMode 1
  ${EndIf}

  ; ARCH-001: Safe defaults when confirm page is skipped (passive/silent) or
  ; before the user clicks Uninstall on the confirm page.
  StrCpy $KeepWwwCheckboxState 1
  StrCpy $KeepUserDataCheckboxState 1
FunctionEnd

Section Uninstall

  !insertmacro UninstallBegin

  !insertmacro LogPhase 1 8 "Checking application"

  !insertmacro LogPhase 2 8 "Checking services and file locks"
  !insertmacro RequireIdleInstallation

  !insertmacro LogPhase 3 8 "Preserving user data"
  !insertmacro PreserveWebsiteFolder

  !insertmacro LogPhase 4 8 "Removing application files"

  !insertmacro CleanFileAssociationsBegin

  ; Delete app associations
  {{#each file_associations as |association| ~}}
    {{#each association.ext as |ext| ~}}
      !insertmacro APP_UNASSOCIATE "{{ext}}" "{{or association.name ext}}"
    {{/each}}
  {{/each}}

  ; Delete deep links
  {{#each deep_link_protocols as |protocol| ~}}
    ReadRegStr $R7 SHCTX "Software\Classes\\{{protocol}}\shell\open\command" ""
    ${If} $R7 == "$\"$INSTDIR\${MAINBINARYNAME}.exe$\" $\"%1$\""
      DeleteRegKey SHCTX "Software\Classes\\{{protocol}}"
    ${EndIf}
  {{/each}}

  !insertmacro CleanFileAssociationsEnd

  !insertmacro DeleteInstallFiles

  {{#each resources_ancestors}}
  RMDir /REBOOTOK "$INSTDIR\\{{this}}"
  {{/each}}
  RMDir /REBOOTOK "$INSTDIR"

  !insertmacro LogPhase 5 8 "Removing application data"
  !insertmacro DeleteUserData

  !insertmacro LogPhase 6 8 "Cleaning shortcuts"
  !insertmacro CleanShortcutsUninstall

  !insertmacro LogPhase 7 8 "Cleaning registry"
  !insertmacro CleanRegistryUninstall

  !insertmacro LogPhase 8 8 "Finalizing"
  !insertmacro UninstallSummary
  !insertmacro LogDuration

  !ifmacrodef NSIS_HOOK_POSTUNINSTALL
    !insertmacro NSIS_HOOK_POSTUNINSTALL
  !endif

  ; Auto close if passive mode or updating
  ${If} $PassiveMode = 1
  ${OrIf} $UpdateMode = 1
    SetAutoClose true
  ${EndIf}
SectionEnd

Function RestorePreviousInstallLocation
  ReadRegStr $4 SHCTX "${MANUPRODUCTKEY}" ""
  StrCmp $4 "" +2 0
    StrCpy $INSTDIR $4
FunctionEnd

Function Skip
  Abort
FunctionEnd

Function SkipIfPassive
  !insertmacro DsbDebugLog "SkipIfPassive entered"
  ${IfThen} $PassiveMode = 1  ${|} Abort ${|}
  !insertmacro DsbDebugLog "SkipIfPassive leaving"
FunctionEnd
Function un.SkipIfPassive
  ${IfThen} $PassiveMode = 1  ${|} Abort ${|}
FunctionEnd

; ARCH-001: force install dir to C:\devstackbox (directory page is shown read-only).
Function SetFixedInstallDir
  !insertmacro DsbDebugLog "SetFixedInstallDir entered"
  !insertmacro DsbDebugLogUpgradeState
!if "${DEBUG_STAGE}" == "1"
  !insertmacro DsbDebugLog "SetFixedInstallDir leaving (noop stage 1)"
  Return
!endif
  StrCpy $INSTDIR "C:\devstackbox"
  !insertmacro DsbDebugLog "SetFixedInstallDir leaving"
FunctionEnd

Function DisableInstallDirEdit
  !insertmacro DsbDebugLog "DisableInstallDirEdit entered"
!if "${DEBUG_STAGE}" == "2"
  !insertmacro DsbDebugLog "DisableInstallDirEdit leaving (noop stage 2)"
  Return
!endif
  ; MUI sets $HWNDPARENT to the directory page dialog - do not use FindWindow
  GetDlgItem $0 $HWNDPARENT 1006
  StrCmp $0 0 disable_dir_done
  EnableWindow $0 0
  GetDlgItem $0 $HWNDPARENT 1019
  StrCmp $0 0 disable_dir_done
  EnableWindow $0 0
  disable_dir_done:
  !insertmacro DsbDebugLog "DisableInstallDirEdit leaving"
FunctionEnd

Function CreateOrUpdateStartMenuShortcut
  ; We used to use product name as MAINBINARYNAME
  ; migrate old shortcuts to target the new MAINBINARYNAME
  StrCpy $R0 0

  !insertmacro IsShortcutTarget "$SMPROGRAMS\$AppStartMenuFolder\${PRODUCTNAME}.lnk" "$INSTDIR\$OldMainBinaryName"
  Pop $0
  ${If} $0 = 1
    !insertmacro SetShortcutTarget "$SMPROGRAMS\$AppStartMenuFolder\${PRODUCTNAME}.lnk" "$INSTDIR\${MAINBINARYNAME}.exe"
    StrCpy $R0 1
  ${EndIf}

  !insertmacro IsShortcutTarget "$SMPROGRAMS\${PRODUCTNAME}.lnk" "$INSTDIR\$OldMainBinaryName"
  Pop $0
  ${If} $0 = 1
    !insertmacro SetShortcutTarget "$SMPROGRAMS\${PRODUCTNAME}.lnk" "$INSTDIR\${MAINBINARYNAME}.exe"
    StrCpy $R0 1
  ${EndIf}

  ${If} $R0 = 1
    Return
  ${EndIf}

  ; Skip creating shortcut if in update mode or no shortcut mode
  ; but always create if migrating from wix
  ${If} $WixMode = 0
    ${If} $UpdateMode = 1
    ${OrIf} $NoShortcutMode = 1
      Return
    ${EndIf}
  ${EndIf}

  !if "${STARTMENUFOLDER}" != ""
    CreateDirectory "$SMPROGRAMS\$AppStartMenuFolder"
    CreateShortcut "$SMPROGRAMS\$AppStartMenuFolder\${PRODUCTNAME}.lnk" "$INSTDIR\${MAINBINARYNAME}.exe"
    !insertmacro SetLnkAppUserModelId "$SMPROGRAMS\$AppStartMenuFolder\${PRODUCTNAME}.lnk"
  !else
    CreateShortcut "$SMPROGRAMS\${PRODUCTNAME}.lnk" "$INSTDIR\${MAINBINARYNAME}.exe"
    !insertmacro SetLnkAppUserModelId "$SMPROGRAMS\${PRODUCTNAME}.lnk"
  !endif
FunctionEnd

Function CreateOrUpdateDesktopShortcut
  ; We used to use product name as MAINBINARYNAME
  ; migrate old shortcuts to target the new MAINBINARYNAME
  !insertmacro IsShortcutTarget "$DESKTOP\${PRODUCTNAME}.lnk" "$INSTDIR\$OldMainBinaryName"
  Pop $0
  ${If} $0 = 1
    !insertmacro SetShortcutTarget "$DESKTOP\${PRODUCTNAME}.lnk" "$INSTDIR\${MAINBINARYNAME}.exe"
    Return
  ${EndIf}

  ; Skip creating shortcut if in update mode or no shortcut mode
  ; but always create if migrating from wix
  ${If} $WixMode = 0
    ${If} $UpdateMode = 1
    ${OrIf} $NoShortcutMode = 1
      Return
    ${EndIf}
  ${EndIf}

  CreateShortcut "$DESKTOP\${PRODUCTNAME}.lnk" "$INSTDIR\${MAINBINARYNAME}.exe"
  !insertmacro SetLnkAppUserModelId "$DESKTOP\${PRODUCTNAME}.lnk"
FunctionEnd
