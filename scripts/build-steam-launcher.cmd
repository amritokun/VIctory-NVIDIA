@echo off
rem Builds play-foxhound.exe: play-foxhound.ps1 as a program Steam will take.
rem Steam's "Add a Non-Steam Game" browser lists .exe files only, so the script cannot be
rem picked there; the program it builds starts PowerShell with that script and hands every
rem argument on, so Steam's launch options are the script's own (see play-steam.rs).
rem
rem   scripts\build-steam-launcher.cmd
rem
rem Needs the workspace's Rust toolchain. Run it again after play-steam.rs changes.
setlocal EnableExtensions
pushd "%~dp0"

rem rustup's folder is not on every PATH (this repository is built from one that has it):
rem the shim there picks the toolchain of rust-toolchain.toml at the repository's root.
set "CARGO="
for %%R in (cargo.exe) do if not defined CARGO if exist "%%~$PATH:R" set "CARGO=%%~$PATH:R"
if not defined CARGO if exist "%USERPROFILE%\.cargo\bin\cargo.exe" set "CARGO=%USERPROFILE%\.cargo\bin\cargo.exe"
if not defined CARGO if defined CARGO_HOME if exist "%CARGO_HOME%\bin\cargo.exe" set "CARGO=%CARGO_HOME%\bin\cargo.exe"
if not defined CARGO (
  powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0victory-message.ps1" steam-build-no-cargo
  popd
  exit /b 1
)

"%CARGO%" build --release --locked -p victory-steam --bin play-foxhound --target-dir "%~dp0..\target" && copy /Y "%~dp0..\target\release\play-foxhound.exe" "%~dp0play-foxhound.exe" >nul
if errorlevel 1 (
  powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0victory-message.ps1" steam-build-failed
  popd
  exit /b 1
)

powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0victory-message.ps1" steam-build-done "%~dp0play-foxhound.exe"
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0victory-message.ps1" steam-build-help
echo     "D:\Games\MyDump\game_scarlett_master.exe"
popd
exit /b 0
