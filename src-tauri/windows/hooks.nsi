; The installer ends Cascadio by force. Asked first, it gives every app its output and volume back.
!macro CASCADIO_QUIT
  ${If} ${FileExists} "$INSTDIR\${MAINBINARYNAME}.exe"
    Exec '"$INSTDIR\${MAINBINARYNAME}.exe" --quit'
    ${For} $R8 1 40
      Sleep 250
      nsis_tauri_utils::FindProcessCurrentUser "${MAINBINARYNAME}.exe"
      Pop $R9
      ${If} $R9 <> 0
        ${ExitFor}
      ${EndIf}
    ${Next}
  ${EndIf}
!macroend

!macro NSIS_HOOK_PREINSTALL
  !insertmacro CASCADIO_QUIT
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  !insertmacro CASCADIO_QUIT
!macroend
