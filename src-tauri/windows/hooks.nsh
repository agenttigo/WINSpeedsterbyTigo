; WINSpeedster by Tigo - Upgrade-aware NSIS installer hooks
; Detects whether this run is a clean install, an in-place version upgrade, or a repair/reinstall.

!macro _WS_STOP_INSTALLED_APP
  ; Close only winspeedster.exe running from $INSTDIR (never unrelated portable copies).
  ; Pass $INSTDIR via environment variable to avoid PowerShell string interpolation.
  System::Call 'kernel32::SetEnvironmentVariableW(w "WS_NSIS_INSTDIR", w "$INSTDIR")'
  nsExec::ExecToStack `"$SYSDIR\WindowsPowerShell\v1.0\powershell.exe" -NoProfile -NonInteractive -Command "$$target = [System.IO.Path]::GetFullPath((Join-Path $$env:WS_NSIS_INSTDIR 'winspeedster.exe')); $$procs = Get-Process winspeedster -ErrorAction SilentlyContinue | Where-Object { try { $$_.Path -and ([System.IO.Path]::GetFullPath($$_.Path) -ieq $$target) } catch { $$false } }; foreach ($$p in $$procs) { try { $$null = $$p.CloseMainWindow(); if (-not $$p.WaitForExit(2000)) { Stop-Process -Id $$p.Id -Force -ErrorAction SilentlyContinue } } catch {} }"`
  Pop $R2
  Pop $R3
!macroend

!macro _WS_WAIT_HELPER LABEL_ID
  _ws_wait_helper_${LABEL_ID}:
  nsExec::ExecToStack `"$SYSDIR\WindowsPowerShell\v1.0\powershell.exe" -NoProfile -NonInteractive -Command "if (Get-Process ws-helper -ErrorAction SilentlyContinue) { exit 42 } else { exit 0 }"`
  Pop $R1
  Pop $R3
  ${If} $R1 == 42
    ${If} ${Silent}
      Abort
    ${EndIf}
    ${If} $LANGUAGE == 1038
      MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "A WINSpeedster rendszergazdai segédfolyamata (ws-helper.exe) jelenleg még fut.$\r$\n$\r$\nVárd meg, amíg befejeződik a javítás, mentés vagy karantén művelet, majd kattints az Újra gombra." IDRETRY _ws_wait_helper_${LABEL_ID}
      Abort
    ${Else}
      MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "The WINSpeedster elevated helper (ws-helper.exe) is still running.$\r$\n$\r$\nWait for the active repair, backup, or quarantine operation to finish, then click Retry." IDRETRY _ws_wait_helper_${LABEL_ID}
      Abort
    ${EndIf}
  ${EndIf}
!macroend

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
    !insertmacro _WS_STOP_INSTALLED_APP
    !insertmacro _WS_WAIT_HELPER preinstall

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
  WriteRegStr SHCTX "${UNINSTKEY}" "InstallLocation" "$INSTDIR"
  DetailPrint "WINSpeedster v${VERSION} installation completed."
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  !insertmacro _WS_STOP_INSTALLED_APP
  !insertmacro _WS_WAIT_HELPER preuninstall

  ; Only prompt interactively whether to delete machine-wide backup/quarantine vaults.
  ; Silent uninstalls always preserve %PROGRAMDATA%\WINSpeedster.
  ${If} ${FileExists} "$COMMONAPPDATA\WINSpeedster\*.*"
    ${IfNot} ${Silent}
      ; Check FILE_ATTRIBUTE_REPARSE_POINT (0x400) on the root vault before prompting (CWE-59).
      System::Call 'kernel32::GetFileAttributesW(w "$COMMONAPPDATA\WINSpeedster") i .r3'
      ${If} $3 != -1
        IntOp $4 $3 & 0x400
        ${If} $4 == 0
          ${If} $LANGUAGE == 1038
            MessageBox MB_YESNO|MB_ICONQUESTION|MB_DEFBUTTON2 "Töröljük a mentett driver biztonsági mentéseket, a karantént és a visszaállítási gyorsítótárat ($COMMONAPPDATA\WINSpeedster)?$\r$\n$\r$\nVálassz Nem-et, ha később vissza szeretnéd telepíteni az alkalmazást." /SD IDNO IDYES _ws_purge_data IDNO _ws_keep_data
          ${Else}
            MessageBox MB_YESNO|MB_ICONQUESTION|MB_DEFBUTTON2 "Also delete saved driver backups, quarantine files, and restore cache ($COMMONAPPDATA\WINSpeedster)?$\r$\n$\r$\nChoose No if you plan to reinstall later." /SD IDNO IDYES _ws_purge_data IDNO _ws_keep_data
          ${EndIf}
          _ws_purge_data:
            ; Recursively delete real files and subdirectories while skipping any reparse point / junction.
            System::Call 'kernel32::SetEnvironmentVariableW(w "WS_NSIS_VAULT", w "$COMMONAPPDATA\WINSpeedster")'
            nsExec::ExecToStack `"$SYSDIR\WindowsPowerShell\v1.0\powershell.exe" -NoProfile -NonInteractive -Command "function Remove-SafeTree([string]$$p) { $$item = Get-Item -LiteralPath $$p -Force -ErrorAction SilentlyContinue; if (-not $$item) { return }; if (($$item.Attributes -band [System.IO.FileAttributes]::ReparsePoint) -ne 0) { return }; if ($$item.PSIsContainer) { Get-ChildItem -LiteralPath $$p -Force -ErrorAction SilentlyContinue | ForEach-Object { Remove-SafeTree $$_.FullName }; try { [System.IO.Directory]::Delete($$p, $$false) } catch {} } else { try { [System.IO.File]::Delete($$p) } catch {} } }; Remove-SafeTree $$env:WS_NSIS_VAULT"`
            Pop $R4
            Pop $R5
          _ws_keep_data:
        ${EndIf}
      ${EndIf}
    ${EndIf}
  ${EndIf}
!macroend
