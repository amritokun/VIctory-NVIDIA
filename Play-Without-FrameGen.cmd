@echo off
"%~dp0victory.exe" play --render-test saved
if errorlevel 1 pause
