@echo off
setlocal
set "HEIME_EDITOR_SCRIPT=%~dp0scripts\manage_codes.ps1"
powershell.exe -NoProfile -STA -Command "& ([scriptblock]::Create((Get-Content -LiteralPath $env:HEIME_EDITOR_SCRIPT -Raw -Encoding UTF8)))"
if errorlevel 1 pause
