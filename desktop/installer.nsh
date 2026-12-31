; The installer puts the program into the folder where it also remembers the folders
; that you chose. Tauri only knows its own folders, so this one is removed here, and
; only if you tick "Delete the application data". Documents and results are never there.
!macro NSIS_HOOK_POSTUNINSTALL
  ${If} $DeleteAppDataCheckboxState = 1
  ${AndIf} $UpdateMode <> 1
    Delete "$LOCALAPPDATA\lastsafeday\folders.json"
    RMDir "$LOCALAPPDATA\lastsafeday"
  ${EndIf}
!macroend
