@echo off
setlocal EnableExtensions DisableDelayedExpansion
set "runner=%~dp0victory.exe"
if not exist "%runner%" set "runner=%~dp0target\release\victory.exe"
if not exist "%runner%" (
  echo Build with cargo build --release --locked -p victory first. 1>&2
  exit /b 2
)
set "game=%~1"
if not defined game if defined VICTORY_GAME_DIR set "game=%VICTORY_GAME_DIR%\game_scarlett_master.exe"
if not defined game set "game=%~dp0game_scarlett_master.exe"
if not exist "%game%" (
  echo Usage: Play-Direct.cmd "full path to game_scarlett_master.exe" 1>&2
  exit /b 2
)
"%runner%" run "%game%" --execute --console series-x
exit /b %errorlevel%
