@echo off
powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0scripts\install.ps1"
if errorlevel 1 (
    echo.
    echo Installation failed. Make sure you accepted the UAC Administrator prompt.
    pause
    exit /b 1
)
echo.
echo He IME has been installed and registered! Press Win+Space to switch to "鹤提示 (He IME)".
pause
