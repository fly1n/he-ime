@echo off
powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0scripts\uninstall.ps1"
if errorlevel 1 (
    echo.
    echo Uninstallation failed. Make sure you accepted the UAC Administrator prompt.
    pause
    exit /b 1
)
echo.
echo He IME has been uninstalled.
pause
