; Hooks into the installer that Tauri's bundler builds from
; tauri.installer.conf.json. The runtime, appytappy-runtime.exe, runs from
; sign-in, so these hooks stop it before its file is replaced or removed, and
; turn its autostart on at a first install. wiki/Installer.md describes the
; behavior.

; 1 when no earlier install is there. A variable of its own, because the
; template reuses the registers between the hooks.
Var IsFirstInstall

; The value under the installer's own key that says the user had autostart off
; at the last uninstall. An upgrade that uninstalls the old version first
; deletes the Run value, so this is what carries the choice to the new version.
; Tauri's "Delete the application data" box deletes the whole key.
!define AUTOSTART_WAS_OFF "AutostartWasOff"

; Asks the runtime to close: its tray window gets WM_CLOSE, which the runtime
; treats like the end of the session, so it undoes what its automations
; changed and exits. The class and title are TRAY_CLASS and the window title in
; crates/platform/src/win/tray.rs. The request goes again each second, since one
; sent while the tray menu is open is lost. A runtime that is still running
; after about 10 seconds, with or without its tray window, is killed, because a
; running runtime keeps its file locked.
!macro APPYTAPPY_STOP_RUNTIME
  StrCpy $1 0
  ${Do}
    FindWindow $0 "AppyTappy.Tray" "AppyTappy"
    ${If} $0 = 0
      ${ExitDo}
    ${EndIf}
    IntOp $2 $1 % 10
    ${If} $2 = 0
      SendMessage $0 ${WM_CLOSE} 0 0 /TIMEOUT=100
    ${EndIf}
    ${If} $1 >= 100
      ${ExitDo}
    ${EndIf}
    Sleep 100
    IntOp $1 $1 + 1
  ${Loop}
  ; The tray window goes before the program exits, so wait for the program.
  ${Do}
    nsis_tauri_utils::FindProcessCurrentUser "appytappy-runtime.exe"
    Pop $0
    ${If} $0 <> 0
    ${OrIf} $1 >= 100
      ${ExitDo}
    ${EndIf}
    Sleep 100
    IntOp $1 $1 + 1
  ${Loop}
  ${If} $0 = 0
    nsis_tauri_utils::KillProcessCurrentUser "appytappy-runtime.exe"
    Pop $0
    ${If} $0 <> 0
      DetailPrint "AppyTappy could not stop its background part; close it from the tray and retry."
    ${EndIf}
    Sleep 500
  ${EndIf}
!macroend

!macro NSIS_HOOK_PREINSTALL
  StrCpy $IsFirstInstall 1
  ${If} $UpdateMode = 1
  ${OrIf} ${FileExists} "$INSTDIR\appytappy-runtime.exe"
    StrCpy $IsFirstInstall 0
  ${EndIf}
  !insertmacro APPYTAPPY_STOP_RUNTIME
!macroend

; The runtime writes its own autostart entry, then starts as the signed-in
; user, not as an administrator who ran the installer.
!macro NSIS_HOOK_POSTINSTALL
  ReadRegStr $1 HKCU "${MANUPRODUCTKEY}" "${AUTOSTART_WAS_OFF}"
  DeleteRegValue HKCU "${MANUPRODUCTKEY}" "${AUTOSTART_WAS_OFF}"
  ${If} $IsFirstInstall = 1
  ${AndIf} $1 == ""
    ExecWait '"$INSTDIR\appytappy-runtime.exe" --autostart on' $0
    ${If} $0 <> 0
      DetailPrint "AppyTappy could not turn on starting at sign-in."
    ${EndIf}
  ${EndIf}
  nsis_tauri_utils::RunAsUser "$INSTDIR\appytappy-runtime.exe" ""
  Pop $0
  ${If} $0 <> 0
    DetailPrint "AppyTappy could not start its background part; it starts at the next sign-in."
  ${EndIf}
!macroend

; Tauri's uninstaller removes the Run value named for the product after this,
; once it knows the uninstall goes ahead, so the product name stays
; AUTOSTART_VALUE from crates/platform/src/autostart.rs. An update keeps it.
!macro NSIS_HOOK_PREUNINSTALL
  ${If} $UpdateMode <> 1
    ReadRegStr $0 HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "${PRODUCTNAME}"
    ${If} $0 == ""
      WriteRegStr HKCU "${MANUPRODUCTKEY}" "${AUTOSTART_WAS_OFF}" "1"
    ${Else}
      DeleteRegValue HKCU "${MANUPRODUCTKEY}" "${AUTOSTART_WAS_OFF}"
    ${EndIf}
  ${EndIf}
  !insertmacro APPYTAPPY_STOP_RUNTIME
!macroend

; Tauri's "Delete the application data" box removes only the setup app's web
; view data, so it also removes AppyTappy's saved values, automations, logs,
; traces, and drafts, whose screenshots show whole windows. These are the files
; that Locations in crates/config/src/paths.rs names. The install folder is
; their parent, so it goes once it is empty.
!macro NSIS_HOOK_POSTUNINSTALL
  ${If} $DeleteAppDataCheckboxState = 1
  ${AndIf} $UpdateMode <> 1
    RMDir /r "$APPDATA\AppyTappy"
    RMDir /r "$LOCALAPPDATA\AppyTappy\logs"
    RMDir /r "$LOCALAPPDATA\AppyTappy\traces"
    RMDir /r "$LOCALAPPDATA\AppyTappy\drafts"
    Delete "$LOCALAPPDATA\AppyTappy\enabled.txt"
    Delete "$LOCALAPPDATA\AppyTappy\run-once.txt"
    RMDir "$LOCALAPPDATA\AppyTappy"
  ${EndIf}
!macroend
