!macro NSIS_HOOK_POSTINSTALL
  CreateShortCut "$DESKTOP\Orbit.lnk" "$INSTDIR\Orbit.exe"
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  Delete "$DESKTOP\Orbit.lnk"
!macroend
