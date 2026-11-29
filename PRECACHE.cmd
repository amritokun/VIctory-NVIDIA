@echo off
rem Precaching: every shader of the title translated and the recorded pipelines built ahead of play,
rem into C:\VictoryCache (VICTORY_SHADER_CACHE_DIR) with the victory.exe VILauncher built. ASCII only.
rem   PRECACHE.cmd                    as above
rem   PRECACHE.cmd -GameDir "E:\Game" another game folder (else game_dir.txt, asked once)
setlocal
set "PS1=%~dp0scripts\precache.ps1"
set "PSH=powershell"
where pwsh >nul 2>nul && set "PSH=pwsh"
%PSH% -NoProfile -ExecutionPolicy Bypass -File "%PS1%" %*
echo.
pause
