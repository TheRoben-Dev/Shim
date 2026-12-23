; Programs that self-updates moved aside (app/src/update.rs) and didn't get to delete yet.
!macro NSIS_HOOK_PREUNINSTALL
  Delete "$INSTDIR\shim.exe.old-*"
!macroend
