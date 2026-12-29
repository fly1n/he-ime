param(
    [string]$InstallDir = "$env:ProgramFiles\HeIME"
)

$ErrorActionPreference = "Stop"
$TargetDll = Join-Path $InstallDir "he_ime.dll"

$isAdmin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
if (-not $isAdmin) {
    $argsList = "-NoProfile -ExecutionPolicy Bypass -File `"$PSCommandPath`" -InstallDir `"$InstallDir`""
    $proc = Start-Process -FilePath "powershell.exe" -ArgumentList $argsList -Verb RunAs -Wait -PassThru
    exit $proc.ExitCode
}

if (Test-Path $TargetDll) {
    $p = Start-Process -FilePath "regsvr32.exe" -ArgumentList "/u /s `"$TargetDll`"" -Wait -PassThru
    if ($p.ExitCode -ne 0) {
        throw "regsvr32 /u failed with exit code $($p.ExitCode)"
    }
}

if (Test-Path $InstallDir) {
    Remove-Item -Recurse -Force $InstallDir -ErrorAction SilentlyContinue
}

Write-Host "Unregistered He IME from $InstallDir"
