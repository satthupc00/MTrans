; The product name stays "MTrans" so that updates replace the installed app
; (folder, autostart, uninstall entry). Only the names people see become "M Trans".
!macro MTRANS_RENAME DIR
  ${If} ${FileExists} "${DIR}\MTrans.lnk"
    Delete "${DIR}\M Trans.lnk"
    Rename "${DIR}\MTrans.lnk" "${DIR}\M Trans.lnk"
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTINSTALL
  !insertmacro MTRANS_RENAME "$SMPROGRAMS"
  !insertmacro MTRANS_RENAME "$DESKTOP"
  WriteRegStr SHCTX "${UNINSTKEY}" "DisplayName" "M Trans"
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  ${If} $UpdateMode <> 1
    Delete "$SMPROGRAMS\M Trans.lnk"
    Delete "$DESKTOP\M Trans.lnk"
  ${EndIf}
!macroend
