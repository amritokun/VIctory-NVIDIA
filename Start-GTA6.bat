@echo off
setlocal EnableExtensions DisableDelayedExpansion

rem Native 1:1 mouse tracking settings
set "NATIVE_MOUSE=1"
set "MOUSE_SENS=0.0015"
set "MOUSE_INVERT_Y=0"
set "WHEEL_SENS=0.008"

set "SCRIPT_DIR=%~dp0"
set "TARGET_EXE_NAME=game_scarlett_master.exe"

rem 1. Locate victory.exe relative to this script
set "VICTORY_EXE="
if exist "%SCRIPT_DIR%target\release\victory.exe" (
    set "VICTORY_EXE=%SCRIPT_DIR%target\release\victory.exe"
) else if exist "%SCRIPT_DIR%victory.exe" (
    set "VICTORY_EXE=%SCRIPT_DIR%victory.exe"
)
if not defined VICTORY_EXE goto :missing_victory

rem 2. Resolve persistent config file location (strictly outside the repository)
set "CONFIG_DIR="
if defined VICTORY_HOME call :clean_path VICTORY_HOME CONFIG_DIR
if not defined CONFIG_DIR (
    if defined LOCALAPPDATA (
        set "CONFIG_DIR=%LOCALAPPDATA%\victory"
    ) else if defined USERPROFILE (
        set "CONFIG_DIR=%USERPROFILE%\AppData\Local\victory"
    ) else (
        set "CONFIG_DIR=%TEMP%\victory"
    )
)
call :clean_path CONFIG_DIR CONFIG_DIR
if "%CONFIG_DIR:~-1%"=="\" (
    set "CONFIG_FILE=%CONFIG_DIR%game_dir.txt"
) else (
    set "CONFIG_FILE=%CONFIG_DIR%\game_dir.txt"
)

rem 3. Resolve game directory in priority order:
rem    (a) %VICTORY_GAME_DIR% environment variable
rem    (b) First non-empty line of %CONFIG_FILE%
rem    (c) Optional read-only fallback: %~dp0game_dir.txt
set "GAME_DIR="
set "GAME_EXE="

if defined VICTORY_GAME_DIR call :try_game_dir VICTORY_GAME_DIR
if not defined GAME_EXE if exist "%CONFIG_FILE%" call :try_config_file "%CONFIG_FILE%"
if not defined GAME_EXE if exist "%SCRIPT_DIR%game_dir.txt" call :try_config_file "%SCRIPT_DIR%game_dir.txt"
if defined GAME_EXE goto :launch

rem 4. Prompt interactively when no valid game directory is found
echo ============================================================================
echo Game directory is not configured or %TARGET_EXE_NAME% was not found.
echo Enter or drag-and-drop the game folder (or %TARGET_EXE_NAME% directly).
echo Type Q to quit.
echo Saved config location: "%CONFIG_FILE%"
echo ============================================================================
set /a "EMPTY_COUNT=0"

:prompt_loop
echo.
set "USER_INPUT="
set /p "USER_INPUT=Game folder path (or Q to quit): "
set "USER_CLEAN="
call :clean_path USER_INPUT USER_CLEAN

if not defined USER_CLEAN goto :prompt_empty
set /a "EMPTY_COUNT=0"

if /i "%USER_CLEAN%"=="Q" (
    echo Launch cancelled.
    exit /b 0
)

call :try_game_dir USER_CLEAN
if defined GAME_EXE goto :save_config

echo [ERROR] %TARGET_EXE_NAME% not found in: "%USER_CLEAN%"
echo         Please enter a valid path or type Q to quit.
goto :prompt_loop

:prompt_empty
set /a "EMPTY_COUNT+=1"
if %EMPTY_COUNT% GEQ 10 (
    echo [ERROR] No input received. Exiting.
    exit /b 1
)
goto :prompt_loop

:save_config
setlocal EnableDelayedExpansion
if not exist "!CONFIG_DIR!" mkdir "!CONFIG_DIR!" >nul 2>&1
if exist "!CONFIG_DIR!" (
    >"!CONFIG_FILE!" echo(!GAME_DIR!
    if errorlevel 1 (
        echo [WARN] Failed to save game directory to "!CONFIG_FILE!".
    ) else (
        echo [INFO] Saved game directory to: "!CONFIG_FILE!"
    )
) else (
    echo [WARN] Could not create config directory "!CONFIG_DIR!".
)
endlocal

:launch
"%VICTORY_EXE%" play "%GAME_EXE%" ^
    --res 4k ^
    --dlss quality ^
    --framegen 2 ^
    --fps 1000 ^
    --set VICTORY_DLSS_PRESET=k ^
    --set VICTORY_TEXTURE_ROOM_PERCENT=86 ^
    --set VICTORY_PLACED_ORDER=1 ^
    --set VICTORY_THIN_THREADS=12 ^
    --set VICTORY_UNDER_THREADS=8 ^
    --set VICTORY_LAND_THREADS=8 ^
    --set VICTORY_NATIVE_MOUSE=%NATIVE_MOUSE% ^
    --set VICTORY_MOUSE_SENS=%MOUSE_SENS% ^
    --set VICTORY_MOUSE_INVERT_Y=%MOUSE_INVERT_Y% ^
    --set VICTORY_WHEEL_SENS=%WHEEL_SENS% ^
    %*

set "EXIT_CODE=%errorlevel%"
if not "%EXIT_CODE%"=="0" pause
exit /b %EXIT_CODE%

:missing_victory
echo [ERROR] victory.exe not found.
echo         Checked: "%SCRIPT_DIR%target\release\victory.exe"
echo         Checked: "%SCRIPT_DIR%victory.exe"
echo.
echo         Build it first by running:
echo           cargo build --release --locked -p victory
pause
exit /b 1

:try_config_file
set "_CFG_FILE=%~1"
call :read_first_nonempty <"%_CFG_FILE%"
set "_CFG_FILE="
if defined _CFG_LINE call :try_game_dir _CFG_LINE
set "_CFG_LINE="
exit /b 0

:read_first_nonempty
set "_CFG_LINE="
set /a "_LINE_TRY=0"
:read_next_line
set /a "_LINE_TRY+=1"
if %_LINE_TRY% GTR 32 (
    set "_LINE_TRY="
    exit /b 0
)
set "_RAW_LINE="
set /p "_RAW_LINE="
if not defined _RAW_LINE goto :read_next_line
call :clean_path _RAW_LINE _CFG_LINE
set "_RAW_LINE="
if not defined _CFG_LINE goto :read_next_line
set "_LINE_TRY="
exit /b 0

:try_game_dir
set "_CAND="
call :clean_path %~1 _CAND
if not defined _CAND exit /b 1

setlocal EnableDelayedExpansion
if /i "!_CAND!"=="\%TARGET_EXE_NAME%" (
    set "_CAND=\"
) else if /i "!_CAND!"=="%TARGET_EXE_NAME%" (
    set "_CAND=%CD%"
) else if /i "!_CAND:~-25!"=="\%TARGET_EXE_NAME%" (
    set "_CAND=!_CAND:~0,-25!"
)
if "!_CAND:~1!"==":" set "_CAND=!_CAND!\"

if not defined _CAND (
    endlocal
    set "_CAND="
    exit /b 1
)

if "!_CAND:~-1!"=="\" (
    set "_EXE=!_CAND!%TARGET_EXE_NAME%"
) else (
    set "_EXE=!_CAND!\%TARGET_EXE_NAME%"
)

if not exist "!_EXE!" (
    endlocal
    set "_CAND="
    exit /b 1
)
if exist "!_EXE!\" (
    endlocal
    set "_CAND="
    exit /b 1
)

for /f "eol=| delims=" %%D in ("!_CAND!") do (
    endlocal
    set "_CAND=%%~fD"
)
call :clean_path _CAND GAME_DIR
if "%GAME_DIR:~-1%"=="\" (
    set "GAME_EXE=%GAME_DIR%%TARGET_EXE_NAME%"
) else (
    set "GAME_EXE=%GAME_DIR%\%TARGET_EXE_NAME%"
)
set "_CAND="
exit /b 0

:clean_path
setlocal EnableDelayedExpansion
set "VAL=!%~1!"
if not defined VAL (
    endlocal
    set "%~2="
    exit /b 0
)
set "VAL=!VAL:"=!"
if defined VAL set "VAL=!VAL:/=\!"

:clean_trim_lead
if not defined VAL goto :clean_empty
if "!VAL:~0,1!"==" " (
    set "VAL=!VAL:~1!"
    goto :clean_trim_lead
)

:clean_trim_trail
if not defined VAL goto :clean_empty
if "!VAL:~-1!"==" " (
    set "VAL=!VAL:~0,-1!"
    goto :clean_trim_trail
)

:clean_trim_slash
if not defined VAL goto :clean_empty
if "!VAL:~-1!"=="\" (
    if "!VAL:~1!"==":\" goto :clean_done
    set "VAL=!VAL:~0,-1!"
    goto :clean_trim_slash
)

:clean_done
if not defined VAL goto :clean_empty
for /f "delims=" %%R in (".!VAL!") do (
    endlocal
    set "_CLEAN_TMP=%%R"
)
set "%~2=%_CLEAN_TMP:~1%"
set "_CLEAN_TMP="
exit /b 0

:clean_empty
endlocal
set "%~2="
exit /b 0
