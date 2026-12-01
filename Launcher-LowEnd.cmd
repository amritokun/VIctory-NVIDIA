@echo off
rem Opens the low-end launcher: graphics, keys, lighter game settings injected, then the game.
start "" powershell -NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File "%~dp0scripts\launcher-pc.ps1"
