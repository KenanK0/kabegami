; What Tauri's uninstaller does not know about. The wallpapers (Pictures\Kabegami) always stay.

!macro NSIS_HOOK_POSTUNINSTALL
  ${If} $UpdateMode <> 1
    ; "Start with Windows", and the Task Manager's note about it.
    DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "${PRODUCTNAME}"
    DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run" "${PRODUCTNAME}"

    ; With "Delete the application data" ticked: settings, library, thumbnails and logs.
    ${If} $DeleteAppDataCheckboxState = 1
      SetShellVarContext current
      RmDir /r "$APPDATA\Kabegami"
    ${EndIf}
  ${EndIf}
!macroend
