@echo off
rem One-click GTA VI on VIctory-NVIDIA (DLSS + frame generation). ASCII only.
rem   PLAY_FRAMEGEN.cmd          menu
rem   PLAY_FRAMEGEN.cmd 1..6     start that mode directly
rem   PLAY_FRAMEGEN.cmd check    only show paths and what is ready
setlocal
set "PS1=%~dp0scripts\play-gta6-framegen.ps1"
set "PSH=powershell"
where pwsh >nul 2>nul && set "PSH=pwsh"
if not exist "%PS1%" (
  %PSH% -NoProfile -ExecutionPolicy Bypass -File "%~dp0scripts\victory-message.ps1" launcher-file-missing "%PS1%"
  pause
  exit /b 1
)
if /i not "%~1"=="check" goto :menu
%PSH% -NoProfile -ExecutionPolicy Bypass -File "%PS1%" -Check
pause
rem The check's answer is what callers read: a failed check says so.
exit /b %errorlevel%
:menu
set "PICK=%~1"
if not "%PICK%"=="" goto :run

%PSH% -NoProfile -ExecutionPolicy Bypass -File "%~dp0scripts\victory-message.ps1" framegen-menu
choice /c 123456Q /n
if errorlevel 7 goto :end
if errorlevel 6 (set "PICK=6") else if errorlevel 5 (set "PICK=5") else if errorlevel 4 (set "PICK=4") else if errorlevel 3 (set "PICK=3") else if errorlevel 2 (set "PICK=2") else (set "PICK=1")

:run
echo.
%PSH% -NoProfile -ExecutionPolicy Bypass -File "%PS1%" -Mode %PICK%

:end
echo.
pause
