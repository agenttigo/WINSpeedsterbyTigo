; WINSpeedster by Tigo - Upgrade-aware NSIS installer hooks
; Detects whether this run is a clean install, an in-place version upgrade, or a repair/reinstall.

!macro NSIS_HOOK_PREINSTALL
  ; Prefer machine-wide (perMachine) uninstall entry, fall back to legacy per-user (currentUser).
  ClearErrors
  ReadRegStr $R0 HKLM "${UNINSTKEY}" "DisplayVersion"
  ${If} $R0 == ""
    ClearErrors
    ReadRegStr $R0 HKCU "${UNINSTKEY}" "DisplayVersion"
  ${EndIf}

  ${If} $R0 == ""
    DetailPrint "WINSpeedster v${VERSION}: clean installation."
  ${Else}
    ; Ensure no running helper process locks binaries during replacement.
    ExecWait '"$SYSDIR\taskkill.exe" /F /IM ws-helper.exe' $R1

    ${If} $R0 != "${VERSION}"
      DetailPrint "WINSpeedster upgrade detected: v$R0 -> v${VERSION}"
      ${IfNot} ${Silent}
        ${If} $LANGUAGE == 1038
          MessageBox MB_YESNO|MB_ICONINFORMATION "A WINSpeedster v$R0 már telepítve van.$\r$\n$\r$\nSzeretnéd frissíteni a v${VERSION} verzióra?$\r$\nA beállítások, az előzmények, a driver-mentések és a karantén megmaradnak." /SD IDYES IDYES _ws_continue_upgrade
          Abort
        ${Else}
          MessageBox MB_YESNO|MB_ICONINFORMATION "WINSpeedster v$R0 is already installed.$\r$\n$\r$\nDo you want to upgrade to v${VERSION}?$\r$\nYour settings, history, driver backups, and quarantine will be preserved." /SD IDYES IDYES _ws_continue_upgrade
          Abort
        ${EndIf}
        _ws_continue_upgrade:
      ${EndIf}
    ${Else}
      DetailPrint "WINSpeedster v${VERSION} already installed: repair / reinstall mode."
      ${IfNot} ${Silent}
        ${If} $LANGUAGE == 1038
          MessageBox MB_YESNO|MB_ICONQUESTION "A WINSpeedster v${VERSION} már telepítve van.$\r$\n$\r$\nSzeretnéd javítani / újratelepíteni ezt a verziót?$\r$\nA beállítások, a driver-mentések és a karantén megmaradnak." /SD IDYES IDYES _ws_continue_repair
          Abort
        ${Else}
          MessageBox MB_YESNO|MB_ICONQUESTION "WINSpeedster v${VERSION} is already installed.$\r$\n$\r$\nDo you want to repair / reinstall this version?$\r$\nYour settings, driver backups, and quarantine will be preserved." /SD IDYES IDYES _ws_continue_repair
          Abort
        ${EndIf}
        _ws_continue_repair:
      ${EndIf}
    ${EndIf}
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTINSTALL
  DetailPrint "WINSpeedster v${VERSION} installation completed."
!macroend
