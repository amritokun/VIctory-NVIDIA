@echo off
rem Diagnostics run to find what makes the graphics card drop out (slower). Play up to the crash, then tell us.
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0scripts\diag-crash.ps1"
pause
