@echo off
rem Guardian's launcher: double-click it.
rem
rem The first time it asks for the path to YOUR OWN game_scarlett_master.exe and remembers it in
rem guardian-game-path.txt beside this file (delete that file to be asked again). Dragging your
rem game_scarlett_master.exe onto this file does the same. It then builds the layer if needed and
rem starts the game with Guardian's settings (scripts\play-guardian.ps1; README, "How to launch").
rem
rem From a command prompt, options go after the name:  Play-Guardian.cmd -SeriesX -Fps 30
setlocal EnableExtensions DisableDelayedExpansion
set "saved=%~dp0guardian-game-path.txt"
set "game="
set "options="
set "first="

rem A file or folder dropped on this file, or given first: the game. Anything else: options.
if "%~1"=="" goto saved
if exist "%~1" goto given
set "options=%*"
goto saved

:given
set "game=%~1"
goto check

:saved
if not exist "%saved%" goto ask
set /p game=<"%saved%"
if defined game goto check

:ask
set "first=1"
echo.
echo Guardian needs the path to YOUR OWN game_scarlett_master.exe
echo (the Xbox Series build v1.0.2.1 of the title, from your own dump).
echo.
set /p "game=Paste the full path here and press Enter: "
if not defined game goto none

:check
set "game=%game:"=%"
if exist "%game%\game_scarlett_master.exe" set "game=%game%\game_scarlett_master.exe"
if not exist "%game%" goto none
>"%saved%" echo %game%

if defined options goto start
if not defined first goto start
echo.
echo First start: make every shader before the game starts?
echo It takes a while, possibly a long time, and saves stutter while you play.
set "answer="
set /p "answer=Type Y or N and press Enter: "
if /i "%answer:~0,1%"=="Y" set "options=-Preload"

:start
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0scripts\play-guardian.ps1" -Exe "%game%" %options%
if errorlevel 1 pause
exit /b %errorlevel%

:none
echo.
echo No game_scarlett_master.exe there: "%game%"
if exist "%saved%" del "%saved%"
pause
exit /b 2
