@echo off
"%~dp0victory.exe" play --render-test performance
if errorlevel 1 pause
