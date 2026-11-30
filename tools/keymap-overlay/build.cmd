@echo off
setlocal
set "HERE=%~dp0"
set "CSC=%WINDIR%\Microsoft.NET\Framework64\v4.0.30319\csc.exe"
if not exist "%CSC%" set "CSC=%WINDIR%\Microsoft.NET\Framework\v4.0.30319\csc.exe"
if not exist "%CSC%" (
  echo Could not find csc.exe - the .NET Framework 4.x compiler is missing.
  exit /b 1
)
"%CSC%" /nologo /codepage:65001 /target:winexe /win32manifest:"%HERE%app.manifest" /r:System.dll /r:System.Drawing.dll /r:System.Windows.Forms.dll /out:"%HERE%keymap-overlay.exe" "%HERE%overlay.cs"
if errorlevel 1 exit /b 1
echo Built: %HERE%keymap-overlay.exe
