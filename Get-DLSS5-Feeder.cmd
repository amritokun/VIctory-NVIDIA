@echo off
rem Sets up the experimental DLSS 5 render path (F1 > RENDER PATH > DLSS5 FEEDER EXPERIMENTAL): downloads ReShade
rem 6.8.0 (add-on build), DLSS5-Feeder 2.0.0 and the RenoDX DLSS 5 consumer from their authors, checks each file's
rem SHA-256, and puts them in experiment-feeder\runtime in this folder. Nothing downloaded is run. They are their
rem authors' files; this repository does not contain them. NVIDIA's DLSS 5 model, nvngx_dlssnr.dll, is not
rem downloaded: give yours with -NeuralRuntime "C:\path\to\nvngx_dlssnr.dll" (it must be signed by NVIDIA).
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0scripts\get-dlss5-feeder.ps1" %*
echo.
pause
