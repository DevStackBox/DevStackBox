!define DSB_UPGRADE_STOP_SCRIPT "${__FILEDIR__}\stop-upgrade-services.ps1"
!define DSB_PMA_PRUNE_SCRIPT "${__FILEDIR__}\prune-phpmyadmin.ps1"
!define DSB_PMA_REPORT "${__FILEDIR__}\..\..\packaging\phpmyadmin-report.json"
; DevStackBox NSIS hooks - install/uninstall logging and cleanup

; ---------------------------------------------------------------------------
; Logging
; ---------------------------------------------------------------------------

!macro SetLogNormal
  SetDetailsPrint both
!macroend

; Restore point used after a temporary `SetDetailsPrint none` around a silent
; nsExec::Exec call. Kept as its own macro (rather than repeating the literal
; "SetDetailsPrint both" everywhere) so a future logging-mode change only
; needs to happen in one place.
!macro SetLogRestore
  SetDetailsPrint both
!macroend

!macro LogPhase current total message
  DetailPrint ""
  DetailPrint "[${current}/${total}] ${message}..."
!macroend

!macro LogPhaseEnd
  DetailPrint ""
!macroend

; Seconds-since-midnight for duration logging.
; Uses FileFunc GetTime - never System::Call (*$9 vs $R9 caused System.dll AV).
!macro DsbLocalTimeStamp outVar
  Push $0
  Push $1
  Push $2
  Push $3
  Push $4
  Push $5
  Push $6
  ${GetTime} "" "L" $0 $1 $2 $3 $4 $5 $6
  IntOp $0 $4 * 3600
  IntOp $1 $5 * 60
  IntOp $0 $0 + $1
  IntOp $0 $0 + $6
  StrCpy ${outVar} $0
  Pop $6
  Pop $5
  Pop $4
  Pop $3
  Pop $2
  Pop $1
  Pop $0
!macroend

!macro LogInfo message
  DetailPrint "${message}"
!macroend

!macro LogOk message
  DetailPrint "${message}"
!macroend

!macro LogWarn message
  DetailPrint "${message}"
!macroend

!macro LogFail message
  DetailPrint "${message}"
!macroend

!macro LogStartTimer
  !insertmacro DsbLocalTimeStamp $LogStartTick
!macroend

!macro LogDuration
  !insertmacro DsbLocalTimeStamp $R0
  IntOp $R0 $R0 - $LogStartTick
  IntCmp $R0 0 +3 0 +3
    IntOp $R0 $R0 + 86400
  IntCmp $R0 0 log_duration_less_than_one
  IntCmp $R0 1 log_duration_one
  DetailPrint ""
  DetailPrint "Duration: $R0 seconds"
  Goto log_duration_done
  log_duration_less_than_one:
  DetailPrint ""
  DetailPrint "Duration: less than 1 second"
  Goto log_duration_done
  log_duration_one:
  DetailPrint ""
  DetailPrint "Duration: 1 second"
  log_duration_done:
!macroend

!macro DsbExecSilent cmd
  ; NSIS splits macro args on commas - commands passed here must not contain literal commas.
  SetDetailsPrint none
  nsExec::Exec '${cmd}'
  Pop $0
  !insertmacro SetLogRestore
!macroend

!macro ResolveHttpdPath outVar
  ${If} ${FileExists} "$INSTDIR\apache\bin\httpd.exe"
    StrCpy ${outVar} "$INSTDIR\apache\bin\httpd.exe"
  ${Else}
    StrCpy ${outVar} "$INSTDIR\apache\httpd.exe"
  ${EndIf}
!macroend

!macro ResolveMysqldPath outVar
  ${If} ${FileExists} "$INSTDIR\mysql\bin\mysqld.exe"
    StrCpy ${outVar} "$INSTDIR\mysql\bin\mysqld.exe"
  ${Else}
    StrCpy ${outVar} "$INSTDIR\mysql\mysqld.exe"
  ${EndIf}
!macroend

!macro ResolvePhpPath outVar
  ${If} ${FileExists} "$INSTDIR\php\current\php.exe"
    StrCpy ${outVar} "$INSTDIR\php\current\php.exe"
  ${ElseIf} ${FileExists} "$INSTDIR\php\8.3\php.exe"
    StrCpy ${outVar} "$INSTDIR\php\8.3\php.exe"
  ${Else}
    StrCpy ${outVar} "$INSTDIR\php\php.exe"
  ${EndIf}
!macroend

; ---------------------------------------------------------------------------
!macro RequireIdleInstallation
  InitPluginsDir
  File /oname=$PLUGINSDIR\stop-upgrade-services.ps1 "${DSB_UPGRADE_STOP_SCRIPT}"
  DetailPrint "Checking running services and file locks..."
  nsExec::ExecToLog '"$SYSDIR\WindowsPowerShell\v1.0\powershell.exe" -NoLogo -NoProfile -NonInteractive -ExecutionPolicy Bypass -File "$PLUGINSDIR\stop-upgrade-services.ps1" -InstallDir "$INSTDIR"'
  Pop $R0
  ${If} $R0 != 0
    MessageBox MB_OK|MB_ICONSTOP "Setup cannot verify that DevStackBox is idle. Finish database work, close PHP terminals, stop Apache and MySQL, then quit DevStackBox from the tray and retry. Check setup details for locked files." /SD IDOK
    SetErrorLevel 1
    Abort
  ${EndIf}
!macroend

Function DsbStopServicesBeforeUpgrade
  !insertmacro RequireIdleInstallation
FunctionEnd

!macro StopServicesBeforeUpgrade
  Call DsbStopServicesBeforeUpgrade
!macroend

!macro ProtectWwwBeforeInstall
  ${If} ${FileExists} "$INSTDIR\www\*.*"
    DetailPrint "Preserving existing websites..."
    ${If} ${FileExists} "$INSTDIR\_www_preserve"
      DetailPrint "Upgrade stopped: _www_preserve contains a previous website backup. Restore or move it before retrying."
      SetErrorLevel 1
      Abort
    ${EndIf}
    ClearErrors
    Rename "$INSTDIR\www" "$INSTDIR\_www_preserve"
    ${If} ${Errors}
      DetailPrint "Upgrade stopped: could not preserve www. Close programs using the website folder and retry."
      SetErrorLevel 1
      Abort
    ${EndIf}
  ${EndIf}
!macroend

!macro RestoreWwwAfterInstall
  ${If} ${FileExists} "$INSTDIR\_www_preserve"
    ClearErrors
    RmDir /r "$INSTDIR\www"
    ${If} ${Errors}
      DetailPrint "Could not clear bundled www files. Existing websites remain in _www_preserve."
      SetErrorLevel 1
      Abort
    ${EndIf}
    Rename "$INSTDIR\_www_preserve" "$INSTDIR\www"
    ${If} ${Errors}
      DetailPrint "Could not restore www. Existing websites remain in _www_preserve."
      SetErrorLevel 1
      Abort
    ${EndIf}
    DetailPrint "Websites preserved."
  ${EndIf}
!macroend

; ---------------------------------------------------------------------------
!macro RenameWwwForKeep
  ${If} $KeepWwwCheckboxState = 1
  ${AndIf} $UpdateMode <> 1
    ${If} ${FileExists} "$INSTDIR\www"
      Rename "$INSTDIR\www" "$INSTDIR\_www_keep"
    ${EndIf}
  ${EndIf}
!macroend

!macro RestoreWwwAfterDelete
  ${If} $KeepWwwCheckboxState = 1
  ${AndIf} $UpdateMode <> 1
    ${If} ${FileExists} "$INSTDIR\_www_keep"
      Rename "$INSTDIR\_www_keep" "$INSTDIR\www"
    ${EndIf}
  ${EndIf}
!macroend

!macro PreserveWebsiteFolder
  ${If} $UpdateMode = 1
    DetailPrint "Update mode - preserving install layout."
  ${ElseIf} $KeepWwwCheckboxState = 1
    DetailPrint "Preserving websites..."
    DetailPrint "Websites preserved."
  ${Else}
    DetailPrint "Removing websites..."
    ${If} ${FileExists} "$INSTDIR\www"
      RmDir /r /REBOOTOK "$INSTDIR\www"
    ${EndIf}
    DetailPrint "Websites removed."
  ${EndIf}
!macroend

!macro RemoveInstallComponent folder displayName
  ${If} ${FileExists} "$INSTDIR\${folder}"
    DetailPrint "Removing ${displayName}..."
    RmDir /r /REBOOTOK "$INSTDIR\${folder}"
  ${EndIf}
!macroend

!macro DeleteInstallFiles
  ${If} $UpdateMode = 1
    DetailPrint "Update mode - skipping application file removal."
  ${Else}
    ${If} ${FileExists} "$INSTDIR\bin\manage-php-path.ps1"
      nsExec::ExecToLog 'powershell.exe -NoProfile -NonInteractive -ExecutionPolicy Bypass -File "$INSTDIR\bin\manage-php-path.ps1" -Action Uninstall -InstallRoot "$INSTDIR"'
      Pop $R0
      ${If} $R0 != 0
        DetailPrint "Could not remove the DevStackBox PATH entry. Remove only $INSTDIR\bin manually after uninstall."
      ${EndIf}
    ${EndIf}
    !insertmacro RenameWwwForKeep
    !insertmacro RemoveInstallComponent "apache" "Apache"
    !insertmacro RemoveInstallComponent "mysql" "MySQL"
    !insertmacro RemoveInstallComponent "php" "PHP"
    !insertmacro RemoveInstallComponent "phpmyadmin" "phpMyAdmin"
    !insertmacro RemoveInstallComponent "logs" "logs"
    !insertmacro RemoveInstallComponent "temp" "temp"
    !insertmacro RemoveInstallComponent "cache" "cache"
    !insertmacro RemoveInstallComponent "runtime" "runtime"
    !insertmacro RemoveInstallComponent "bin" "bin"
    !insertmacro RemoveInstallComponent "tools\mkcert" "mkcert"
    Delete "$INSTDIR\https-autosetup"
    Delete "$INSTDIR\${MAINBINARYNAME}.exe"
    Delete "$INSTDIR\uninstall.exe"
    !insertmacro RestoreWwwAfterDelete
    DetailPrint "Application files removed."
  ${EndIf}
!macroend

!macro DeleteUserData
  ${If} $UpdateMode = 1
    DetailPrint "Update mode - keeping application data."
  ${ElseIf} $KeepUserDataCheckboxState = 1
    DetailPrint "Preserving application data."
  ${Else}
    DetailPrint "Removing application data..."
    SetShellVarContext current
    ${If} ${FileExists} "$LOCALAPPDATA\devstackbox"
      RmDir /r /REBOOTOK "$LOCALAPPDATA\devstackbox"
    ${EndIf}
    RmDir /r /REBOOTOK "$LOCALAPPDATA\${BUNDLEID}"
    RmDir /r /REBOOTOK "$APPDATA\${BUNDLEID}"
    ${If} ${FileExists} "$LOCALAPPDATA\devstackbox"
      DetailPrint "Application data is currently in use."
      DetailPrint "It will be removed after the next system restart."
    ${Else}
      DetailPrint "Application data removed."
    ${EndIf}
  ${EndIf}
!macroend

!macro CleanShortcutsUninstall
  ${If} $UpdateMode <> 1
    DetailPrint "Removing shortcuts..."
    !insertmacro DeleteAppUserModelId
    !insertmacro MUI_STARTMENU_GETFOLDER Application $AppStartMenuFolder
    !insertmacro IsShortcutTarget "$SMPROGRAMS\$AppStartMenuFolder\${PRODUCTNAME}.lnk" "$INSTDIR\${MAINBINARYNAME}.exe"
    Pop $0
    ${If} $0 = 1
      !insertmacro UnpinShortcut "$SMPROGRAMS\$AppStartMenuFolder\${PRODUCTNAME}.lnk"
      Delete "$SMPROGRAMS\$AppStartMenuFolder\${PRODUCTNAME}.lnk"
      RMDir "$SMPROGRAMS\$AppStartMenuFolder"
    ${EndIf}
    !insertmacro IsShortcutTarget "$SMPROGRAMS\${PRODUCTNAME}.lnk" "$INSTDIR\${MAINBINARYNAME}.exe"
    Pop $0
    ${If} $0 = 1
      !insertmacro UnpinShortcut "$SMPROGRAMS\${PRODUCTNAME}.lnk"
      Delete "$SMPROGRAMS\${PRODUCTNAME}.lnk"
    ${EndIf}
    !insertmacro IsShortcutTarget "$DESKTOP\${PRODUCTNAME}.lnk" "$INSTDIR\${MAINBINARYNAME}.exe"
    Pop $0
    ${If} $0 = 1
      !insertmacro UnpinShortcut "$DESKTOP\${PRODUCTNAME}.lnk"
      Delete "$DESKTOP\${PRODUCTNAME}.lnk"
    ${EndIf}
    DetailPrint "Shortcuts removed."
  ${EndIf}
!macroend

!macro CleanRegistryUninstall
  ${If} $UpdateMode <> 1
    DetailPrint "Removing registry entries..."
    !if "${INSTALLMODE}" == "both"
      DeleteRegKey SHCTX "${UNINSTKEY}"
    !else if "${INSTALLMODE}" == "perMachine"
      DeleteRegKey HKLM "${UNINSTKEY}"
    !else
      DeleteRegKey HKCU "${UNINSTKEY}"
    !endif
    DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "${PRODUCTNAME}"
    ${If} $KeepUserDataCheckboxState = 0
      DeleteRegKey SHCTX "${MANUPRODUCTKEY}"
      DeleteRegKey /ifempty SHCTX "${MANUKEY}"
      DeleteRegValue HKCU "${MANUPRODUCTKEY}" "Installer Language"
      DeleteRegKey /ifempty HKCU "${MANUPRODUCTKEY}"
      DeleteRegKey /ifempty HKCU "${MANUKEY}"
    ${EndIf}
    DetailPrint "Registry entries removed."
  ${EndIf}
!macroend

!macro UninstallSummary
  DetailPrint ""
  DetailPrint "Summary"
  DetailPrint ""
  ${If} $UpdateMode <> 1
    DetailPrint "Application files removed."
    ${If} $KeepWwwCheckboxState = 1
      DetailPrint "Websites preserved."
    ${Else}
      DetailPrint "Websites removed."
    ${EndIf}
    ${If} $KeepUserDataCheckboxState = 0
      DetailPrint "Application data removed."
    ${Else}
      DetailPrint "Application data preserved."
    ${EndIf}
  ${Else}
    DetailPrint "Update completed."
  ${EndIf}
  DetailPrint ""
  DetailPrint "Uninstallation completed successfully."
!macroend

!macro UninstallBegin
  !insertmacro SetLogNormal
  ${If} $UpdateMode = 1
    DetailPrint "Initializing update..."
  ${Else}
    DetailPrint "Initializing uninstallation..."
  ${EndIf}
  !insertmacro LogStartTimer
!macroend

!macro CleanFileAssociationsBegin
  DetailPrint "Removing file associations..."
!macroend

!macro CleanFileAssociationsEnd
  DetailPrint "File associations removed."
!macroend

; ---------------------------------------------------------------------------
; Install validation and logging
; ---------------------------------------------------------------------------

!macro ValidateInstallation
  StrCpy $ValidationFailures 0
  DetailPrint "Checking Apache..."
  !insertmacro ResolveHttpdPath $R8
  ${If} ${FileExists} "$R8"
    DetailPrint "Apache verified."
  ${Else}
    !insertmacro LogFail "Failed to validate Apache installation."
    IntOp $ValidationFailures $ValidationFailures + 1
  ${EndIf}
  DetailPrint "Checking MySQL..."
  !insertmacro ResolveMysqldPath $R8
  ${If} ${FileExists} "$R8"
    DetailPrint "MySQL verified."
  ${Else}
    !insertmacro LogFail "Failed to validate MySQL installation."
    IntOp $ValidationFailures $ValidationFailures + 1
  ${EndIf}
  DetailPrint "Checking PHP..."
  !insertmacro ResolvePhpPath $R8
  ${If} ${FileExists} "$R8"
    DetailPrint "PHP verified."
  ${Else}
    !insertmacro LogFail "Failed to validate PHP installation."
    IntOp $ValidationFailures $ValidationFailures + 1
  ${EndIf}
  IntCmp $ValidationFailures 0 validation_ok
  DetailPrint "Installation validation failed."
  Abort
  validation_ok:
  DetailPrint "Validation completed."
  !insertmacro LogPhaseEnd
!macroend

!macro InstallBegin
  !insertmacro SetLogNormal
  DetailPrint "Initializing installation..."
  DetailPrint "${PRODUCTNAME} ${VERSION}"
  !insertmacro LogStartTimer
!macroend

!macro InstallSummary
  DetailPrint ""
  DetailPrint "Summary"
  DetailPrint ""
  DetailPrint "Install location:"
  DetailPrint "C:\devstackbox"
  DetailPrint ""
  DetailPrint "Version: ${VERSION}"
  DetailPrint ""
  DetailPrint "- Apache HTTP Server"
  DetailPrint "- MySQL Server"
  DetailPrint "- PHP Runtime"
  DetailPrint "- phpMyAdmin"
  DetailPrint ""
  DetailPrint "Websites folder: C:\devstackbox\www"
  DetailPrint ""
  DetailPrint "Installation completed successfully."
!macroend

; Require an idle installation before registry changes, preservation or file copy.
!define DSB_VC_HELPER "${__FILEDIR__}\vc-runtime.ps1"
!define DSB_VC_PACKAGE "${__FILEDIR__}\..\..\packaging\vc-runtime\VC_redist.x64.exe"
!macro RequireWindowsRestart
  DetailPrint "Microsoft Visual C++ installed. Restart Windows before retrying DevStackBox setup (3010)."
  ${If} ${FileExists} "$INSTDIR\devstackbox.exe"
    MessageBox MB_OK|MB_ICONINFORMATION "Microsoft Visual C++ was updated. Windows needs a restart before DevStackBox can update.$\r$\n$\r$\nYour current version is still installed. Save your work and restart Windows. Then open DevStackBox, go to About and check for updates again, or run the installer again." /SD IDOK
  ${Else}
    MessageBox MB_OK|MB_ICONINFORMATION "Microsoft Visual C++ was installed. Windows needs a restart before DevStackBox can install.$\r$\n$\r$\nSave your work, restart Windows, then run this installer again." /SD IDOK
  ${EndIf}
  ; This prerequisite succeeded. Do not show a generic installation failure,
  ; copy payload files, or run the updater's success callback.
  SetErrorLevel 3010
  Quit
!macroend

!macro EnsureVisualCppRuntime
  InitPluginsDir
  DetailPrint "Checking Microsoft Visual C++ x64 runtime..."
  File /oname=$PLUGINSDIR\vc-runtime.ps1 "${DSB_VC_HELPER}"
  File /oname=$PLUGINSDIR\VC_redist.x64.exe "${DSB_VC_PACKAGE}"
  nsExec::ExecToLog '"$SYSDIR\WindowsPowerShell\v1.0\powershell.exe" -NoProfile -NonInteractive -ExecutionPolicy RemoteSigned -File "$PLUGINSDIR\vc-runtime.ps1"'
  Pop $R0
  ${If} $R0 == 3010
    !insertmacro RequireWindowsRestart
  ${ElseIf} $R0 != 0
    MessageBox MB_OK|MB_ICONSTOP "Setup could not verify the Microsoft Visual C++ x64 runtime. Install or repair it from https://aka.ms/vc14/vc_redist.x64.exe and retry." /SD IDOK
    SetErrorLevel 1
    Abort
  ${EndIf}
!macroend

; Share the desktop's exclusive marker across the entire payload replacement.
; The handle is not inherited. On failure Windows releases it when setup exits.
Var DsbOwnerHandle
!define DSB_OWNER_FILE "${__FILEDIR__}\..\..\desktop.owner"
!macro DsbAcquireInstallation
  System::Call 'kernel32::CreateFileW(w "$INSTDIR\desktop.owner", i 0x80000000, i 0, p 0, i 3, i 0x80, p 0) p.r0'
  ${If} $0 == -1
  ${OrIf} $0 == 0
    MessageBox MB_OK|MB_ICONSTOP "Setup could not lock the installation. Quit DevStackBox from the system tray, wait for any other setup to finish and try again." /SD IDOK
    SetErrorLevel 1
    Abort
  ${EndIf}
  StrCpy $DsbOwnerHandle $0
!macroend

!macro DsbReleaseInstallation
  StrCpy $0 $DsbOwnerHandle
  System::Call 'kernel32::CloseHandle(p r0) i.r0'
  ${If} $0 != 1
    SetErrorLevel 1
    Abort
  ${EndIf}
!macroend

!macro NSIS_HOOK_PREINSTALL
  StrCpy $INSTDIR "C:\devstackbox"
  ; Do not serve a leftover setup endpoint or remove user-customized files.
  ${If} ${FileExists} "$INSTDIR\phpmyadmin\setup\validate.php"
    MessageBox MB_OK|MB_ICONSTOP "Move the old phpMyAdmin setup folder outside C:\devstackbox before upgrading. Keep it outside any web root." /SD IDOK
    SetErrorLevel 1
    Abort
  ${EndIf}
  !insertmacro StopServicesBeforeUpgrade
  !insertmacro EnsureVisualCppRuntime
  ; Bootstrap the marker on fresh installs and older installations only.
  SetOverwrite off
  File "/oname=desktop.owner" "${DSB_OWNER_FILE}"
  SetOverwrite on
  !insertmacro DsbAcquireInstallation
  ; Remove a stale per-user uninstall entry left by earlier builds when this
  ; product migrates to a machine-wide install. Match the exact install path
  ; so another per-user installation can never be removed accidentally.
  !if "${INSTALLMODE}" == "perMachine"
    ReadRegStr $R7 HKCU "${UNINSTKEY}" "InstallLocation"
    ${If} $R7 == "$\"$INSTDIR$\""
      DetailPrint "Removing stale per-user registration for this install path."
      DeleteRegKey HKCU "${UNINSTKEY}"
    ${EndIf}
  !endif
  !insertmacro InstallBegin
  !insertmacro LogPhase 1 7 "Checking existing installation"
  DetailPrint "Install location: C:\devstackbox"
  ${If} $UpdateMode = 1
    DetailPrint "Existing installation detected."
  ${EndIf}
  ; Preserve the user's phpMyAdmin connection and directory configuration.
  ${If} ${FileExists} "$INSTDIR\phpmyadmin\config.inc.php.dsb-upgrade-backup"
    MessageBox MB_ICONSTOP "A previous phpMyAdmin configuration backup exists. Recover or move config.inc.php.dsb-upgrade-backup before retrying."
    Abort
  ${EndIf}
  InitPluginsDir
  ${If} ${FileExists} "$INSTDIR\phpmyadmin\config.inc.php"
    ClearErrors
    CopyFiles /SILENT "$INSTDIR\phpmyadmin\config.inc.php" "$INSTDIR\phpmyadmin\config.inc.php.dsb-upgrade-backup"
    ${If} ${Errors}
      MessageBox MB_ICONSTOP "Cannot preserve phpMyAdmin configuration. Installation stopped."
      Abort
    ${EndIf}
  ${EndIf}
  !insertmacro ProtectWwwBeforeInstall
  ${If} $UpdateMode = 1
    DetailPrint "Upgrading to ${VERSION}..."
  ${EndIf}
  !insertmacro LogPhaseEnd
!macroend


!macro NSIS_HOOK_POSTINSTALL
  ; Only prune old files that exactly match the approved source hashes.
  ; Modified/custom files and all runtime caches/dumps are preserved.
  File /oname=$PLUGINSDIR\dsb-prune-phpmyadmin.ps1 "${DSB_PMA_PRUNE_SCRIPT}"
  File /oname=$PLUGINSDIR\dsb-phpmyadmin-report.json "${DSB_PMA_REPORT}"
  nsExec::ExecToLog 'powershell.exe -NoProfile -NonInteractive -ExecutionPolicy Bypass -File "$PLUGINSDIR\dsb-prune-phpmyadmin.ps1" -InstallRoot "$INSTDIR" -Manifest "$PLUGINSDIR\dsb-phpmyadmin-report.json"'
  Pop $R0
  ${If} $R0 != 0
    DetailPrint "Some obsolete phpMyAdmin files could not be cleaned. Existing custom files are preserved."
  ${EndIf}
  ${If} ${FileExists} "$INSTDIR\phpmyadmin\config.inc.php.dsb-upgrade-backup"
    ClearErrors
    CopyFiles /SILENT "$INSTDIR\phpmyadmin\config.inc.php.dsb-upgrade-backup" "$INSTDIR\phpmyadmin\config.inc.php"
    ${If} ${Errors}
      MessageBox MB_ICONSTOP "Could not restore phpMyAdmin configuration. Recover config.inc.php.dsb-upgrade-backup in the phpmyadmin installation directory before retrying."
      Abort
    ${EndIf}
  ${EndIf}
  Delete "$INSTDIR\phpmyadmin\config.inc.php.dsb-upgrade-backup"
  !insertmacro RestoreWwwAfterInstall
  !insertmacro LogPhase 4 7 "Configuring services"

  DetailPrint "Apache configuration will be initialized and validated on first start."
  DetailPrint ""

  DetailPrint "MySQL data will be initialized on first start."
  DetailPrint ""

  ${If} ${FileExists} "$INSTDIR\php\8.3\php.exe"
    ${IfNot} ${FileExists} "$INSTDIR\php\current\php.exe"
      DetailPrint "Configuring PHP current version..."
      Rmdir /r "$INSTDIR\php\current"
      !insertmacro DsbExecSilent 'cmd /c mklink /J "$INSTDIR\php\current" "$INSTDIR\php\8.3"'
    ${EndIf}
  ${EndIf}
  DetailPrint "PHP configuration completed."
  nsExec::ExecToLog 'powershell.exe -NoProfile -NonInteractive -ExecutionPolicy Bypass -File "$INSTDIR\bin\manage-php-path.ps1" -Action Install -InstallRoot "$INSTDIR"'
  Pop $R0
  ${If} $R0 != 0
    MessageBox MB_ICONEXCLAMATION "PHP PATH registration failed. The app can still run PHP. Add $INSTDIR\bin to PATH manually and open a new terminal."
  ${EndIf}
  ; The desktop owner consumes the marker. Launching a second process here
  ; races both the updater's /R restart and the interactive Finish button.
  ; Silent and passive updates skip the checkbox. Preserve the existing choice.
  ${If} $EnableLocalHttps == ""
    DetailPrint "Keeping the existing local HTTPS preference."
  ${ElseIf} $EnableLocalHttps = 1
    FileOpen $R0 "$INSTDIR\https-autosetup" w
    FileWrite $R0 "Trusted local HTTPS requested during installation."
    FileClose $R0
    DetailPrint "DevStackBox will prepare local HTTPS on first launch. Check Apache > HTTPS for the result."
  ${Else}
    Delete "$INSTDIR\https-autosetup"
    DetailPrint "Automatic local HTTPS setup was not selected."
  ${EndIf}

  !insertmacro LogPhaseEnd
!macroend
