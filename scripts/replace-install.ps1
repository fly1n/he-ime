$ErrorActionPreference = 'Stop'
$source = (Resolve-Path (Join-Path $PSScriptRoot '..\target\release\he_ime.dll')).Path
$manager = (Resolve-Path (Join-Path $PSScriptRoot 'manage_codes.ps1')).Path
$installDir = Join-Path $env:ProgramFiles 'HeIME'
$target = Join-Path $installDir 'he_ime.dll'
$managerTarget = Join-Path $installDir 'manage_codes.ps1'
$backup = Join-Path $installDir ("he_ime.previous-{0}.dll" -f ([guid]::NewGuid().ToString('N')))

$isAdmin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
if (-not $isAdmin) {
    $argsList = "-NoProfile -ExecutionPolicy Bypass -File `"$PSCommandPath`""
    $p = Start-Process powershell.exe -ArgumentList $argsList -Verb RunAs -Wait -PassThru
    exit $p.ExitCode
}

New-Item -ItemType Directory -Force -Path $installDir | Out-Null
try {
    if (Test-Path -LiteralPath $target) {
        & regsvr32.exe /u /s $target
        Move-Item -LiteralPath $target -Destination $backup
    }
    Copy-Item -LiteralPath $source -Destination $target -Force
    Copy-Item -LiteralPath $manager -Destination $managerTarget -Force
    $p = Start-Process regsvr32.exe -ArgumentList "/s `"$target`"" -Wait -PassThru
    if ($p.ExitCode -ne 0) { throw "regsvr32 failed with exit code $($p.ExitCode)" }
    if (Test-Path -LiteralPath $backup) { Remove-Item -LiteralPath $backup -Force }
    Write-Host "Installed and registered HeIME"
}
catch {
    if (Test-Path -LiteralPath $target) {
        & regsvr32.exe /u /s $target
        Remove-Item -LiteralPath $target -Force -ErrorAction SilentlyContinue
    }
    if (Test-Path -LiteralPath $backup) {
        Move-Item -LiteralPath $backup -Destination $target -Force
        & regsvr32.exe /s $target
    }
    throw
}
