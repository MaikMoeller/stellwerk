; Installer for the Stellwerk agent on Windows: per user, no admin rights.
; Installs both programs, pairs the device (with a code, or in the LAN without one) and sets
; up the task at logon through `stellwerk-agent service install`.
;
; makensis /DVERSION=1.0.0 /DBIN=<dir with both .exe> /DOUT=<setup.exe> stellwerk-agent.nsi
; Silent: setup.exe /S /SERVER=https://sync.example.org /CODE=K7Q2-MX9P-41TZ
; Behind a private CA also /CASHA256=<fingerprint> (`stellwerk-agent join --ca-sha256`).

Unicode true
!include "MUI2.nsh"
!include "nsDialogs.nsh"
!include "FileFunc.nsh"
!include "LogicLib.nsh"

!ifndef VERSION
  !define VERSION "0.0.0"
!endif

Name "Stellwerk Agent"
OutFile "${OUT}"
RequestExecutionLevel user
InstallDir "$LOCALAPPDATA\Programs\Stellwerk"
SetCompressor /SOLID lzma

!define UNINSTALL_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\StellwerkAgent"

Var Server
Var Code
Var CaArg
Var ServerField
Var CodeField

!insertmacro MUI_PAGE_LICENSE "${LICENSE}"
Page custom PairPage PairPageLeave
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "German"
!insertmacro MUI_LANGUAGE "English"

LangString PairTitle ${LANG_GERMAN} "Mit der Zentrale koppeln"
LangString PairTitle ${LANG_ENGLISH} "Pair with the Zentrale"
LangString PairText ${LANG_GERMAN} "Adresse der Zentrale und der Code aus „Gerät koppeln“. Ohne Code wartet das Gerät auf Freigabe in der Zentrale."
LangString PairText ${LANG_ENGLISH} "The Zentrale's address and the code from “Pair device”. Without a code the device waits for approval in the Zentrale."
LangString ServerLabel ${LANG_GERMAN} "Adresse, z. B. https://sync.example.org"
LangString ServerLabel ${LANG_ENGLISH} "Address, e.g. https://sync.example.org"
LangString CodeLabel ${LANG_GERMAN} "Code (leer lassen für Koppeln im LAN)"
LangString CodeLabel ${LANG_ENGLISH} "Code (leave empty to pair in the LAN)"
LangString ServerMissing ${LANG_GERMAN} "Bitte die Adresse der Zentrale angeben."
LangString ServerMissing ${LANG_ENGLISH} "Please enter the Zentrale's address."
LangString Failed ${LANG_GERMAN} "Fehlgeschlagen:"
LangString Failed ${LANG_ENGLISH} "Failed:"

Function .onInit
  ${GetParameters} $0
  Push $0
  Push "/SERVER="
  Call ParameterValue
  Pop $Server
  Push $0
  Push "/CODE="
  Call ParameterValue
  Pop $Code
  Push $0
  Push "/CASHA256="
  Call ParameterValue
  Pop $CaArg
  ${If} $CaArg != ""
    StrCpy $CaArg ' --ca-sha256 "$CaArg"'
  ${EndIf}
FunctionEnd

; The value after NAME in the parameters, up to the next space. GetOptions from FileFunc
; would stop at the next "/" and cut https://… short.
; Stack in: parameters, NAME (top). Stack out: the value, empty when NAME is missing.
Function ParameterValue
  Exch $R1
  Exch
  Exch $R0
  Push $R2
  Push $R3
  Push $R4
  StrLen $R2 $R1
  StrCpy $R3 0
  find:
    StrCpy $R4 $R0 $R2 $R3
    StrCmp $R4 "" missing
    StrCmp $R4 $R1 found
    IntOp $R3 $R3 + 1
    Goto find
  found:
    IntOp $R3 $R3 + $R2
    StrCpy $R0 $R0 "" $R3
    StrCpy $R3 0
  scan:
    StrCpy $R4 $R0 1 $R3
    StrCmp $R4 "" cut
    StrCmp $R4 " " cut
    IntOp $R3 $R3 + 1
    Goto scan
  cut:
    StrCpy $R0 $R0 $R3
    Goto done
  missing:
    StrCpy $R0 ""
  done:
  Pop $R4
  Pop $R3
  Pop $R2
  Exch
  Pop $R1
  Exch $R0
FunctionEnd

Function PairPage
  !insertmacro MUI_HEADER_TEXT "$(PairTitle)" "$(PairText)"
  nsDialogs::Create 1018
  Pop $0
  ${NSD_CreateLabel} 0 0 100% 12u "$(ServerLabel)"
  Pop $0
  ${NSD_CreateText} 0 14u 100% 12u "$Server"
  Pop $ServerField
  ${NSD_CreateLabel} 0 36u 100% 12u "$(CodeLabel)"
  Pop $0
  ${NSD_CreateText} 0 50u 100% 12u "$Code"
  Pop $CodeField
  nsDialogs::Show
FunctionEnd

Function PairPageLeave
  ${NSD_GetText} $ServerField $Server
  ${NSD_GetText} $CodeField $Code
  ${If} $Server == ""
    MessageBox MB_ICONEXCLAMATION "$(ServerMissing)"
    Abort
  ${EndIf}
FunctionEnd

; The installer's own names next to the programs: *.setup-new.exe before a program is in place,
; *.setup-old.exe for the one it replaces. The agent's self-update uses *.new.exe and *.old.exe, and
; every agent that starts removes those.

; Shows TEXT, keeps it in install-error.log and aborts the installation.
!macro Fail TEXT
  FileOpen $2 "$INSTDIR\install-error.log" w
  FileWrite $2 "${TEXT}"
  FileClose $2
  Delete "$INSTDIR\stellwerk-agent.setup-new.exe"
  Delete "$INSTDIR\stellwerk-agent-background.setup-new.exe"
  MessageBox MB_ICONSTOP "$(Failed)$\r$\n${TEXT}" /SD IDOK
  SetErrorLevel 2
  Abort
!macroend

; Runs EXE with ARGS: exit code in $0, output in $1.
!macro Run EXE ARGS
  nsExec::ExecToStack '"$INSTDIR\${EXE}" ${ARGS}'
  Pop $0
  Pop $1
  DetailPrint $1
!macroend

; Frees the name NAME.setup-old.exe: from here on, a file there is one this run moved aside. One
; that stays belongs to an agent that a previous installation could not stop.
!macro FreeOld NAME
  Delete "$INSTDIR\${NAME}.setup-old.exe"
  ${If} ${FileExists} "$INSTDIR\${NAME}.setup-old.exe"
    !insertmacro Fail "$INSTDIR\${NAME}.setup-old.exe is still in use. Restart Windows, then install again."
  ${EndIf}
!macroend

; Puts the new NAME.exe in place and the installed one aside, which works even while that runs. A
; step that fails sets the error flag and overwrites nothing.
!macro Replace NAME
  ${If} ${FileExists} "$INSTDIR\${NAME}.exe"
    Rename "$INSTDIR\${NAME}.exe" "$INSTDIR\${NAME}.setup-old.exe"
  ${EndIf}
  Rename "$INSTDIR\${NAME}.setup-new.exe" "$INSTDIR\${NAME}.exe"
!macroend

; Puts back what Replace moved aside, and only that.
!macro Restore NAME
  ${If} ${FileExists} "$INSTDIR\${NAME}.setup-old.exe"
    Delete "$INSTDIR\${NAME}.exe"
    Rename "$INSTDIR\${NAME}.setup-old.exe" "$INSTDIR\${NAME}.exe"
  ${EndIf}
!macroend

Section "Agent"
  SetOutPath "$INSTDIR"
  ; First everything that leaves an installed agent as it is and running: writing the new programs
  ; and pairing.
  !insertmacro FreeOld "stellwerk-agent"
  !insertmacro FreeOld "stellwerk-agent-background"
  ClearErrors
  File "/oname=stellwerk-agent.setup-new.exe" "${BIN}\stellwerk-agent.exe"
  File "/oname=stellwerk-agent-background.setup-new.exe" "${BIN}\stellwerk-agent-background.exe"
  File "${LICENSE}"
  WriteUninstaller "$INSTDIR\uninstall.exe"
  ${If} ${Errors}
    !insertmacro Fail "Could not write to $INSTDIR."
  ${EndIf}
  ${If} $Code == ""
    !insertmacro Run "stellwerk-agent.setup-new.exe" 'join --server "$Server"$CaArg'
  ${Else}
    !insertmacro Run "stellwerk-agent.setup-new.exe" 'join --server "$Server"$CaArg "$Code"'
  ${EndIf}
  ${If} $0 != 0
    !insertmacro Fail "$1"
  ${EndIf}

  ; Then stop the installed agent, replace both programs and start the new one, or put everything
  ; back and start the old one again.
  StrCpy $3 ""
  ${If} ${FileExists} "$INSTDIR\stellwerk-agent.exe"
    StrCpy $3 "installed"
    !insertmacro Run "stellwerk-agent.exe" "service uninstall"
  ${EndIf}
  ClearErrors
  !insertmacro Replace "stellwerk-agent"
  !insertmacro Replace "stellwerk-agent-background"
  ${If} ${Errors}
    StrCpy $0 1
    StrCpy $1 "Could not replace the programs in $INSTDIR."
  ${Else}
    !insertmacro Run "stellwerk-agent.exe" "service install"
  ${EndIf}
  ${If} $0 != 0
    StrCpy $4 $1
    !insertmacro Restore "stellwerk-agent"
    !insertmacro Restore "stellwerk-agent-background"
    ${If} $3 != ""
      !insertmacro Run "stellwerk-agent.exe" "service install"
    ${EndIf}
    !insertmacro Fail "$4"
  ${EndIf}
  Delete "$INSTDIR\stellwerk-agent.setup-old.exe"
  Delete "$INSTDIR\stellwerk-agent-background.setup-old.exe"
  Delete "$INSTDIR\install-error.log"

  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayName" "Stellwerk Agent"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "Publisher" "Stellwerk"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKCU "${UNINSTALL_KEY}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoRepair" 1
SectionEnd

; Stops the agent and its Syncthing and removes the programs. The data directory (key,
; Syncthing database) stays, so reinstalling keeps the pairing; the synced folders are
; never touched.
Section "Uninstall"
  nsExec::ExecToLog '"$INSTDIR\stellwerk-agent.exe" service uninstall'
  Pop $0
  Delete "$INSTDIR\stellwerk-agent.exe"
  Delete "$INSTDIR\stellwerk-agent-background.exe"
  ; Left from updates the agent made itself, and from an installation that was cut short.
  Delete "$INSTDIR\stellwerk-agent*.old.exe"
  Delete "$INSTDIR\stellwerk-agent*.new.exe"
  Delete "$INSTDIR\stellwerk-agent*.setup-old.exe"
  Delete "$INSTDIR\stellwerk-agent*.setup-new.exe"
  Delete "$INSTDIR\LICENSE"
  Delete "$INSTDIR\install-error.log"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
  DeleteRegKey HKCU "${UNINSTALL_KEY}"
SectionEnd
