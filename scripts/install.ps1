param(
    [string]$DllPath = (Join-Path $PSScriptRoot '..\target\release\he_ime.dll'),
    [string]$InstallDir = (Join-Path $env:ProgramFiles 'HeIME')
)

$ErrorActionPreference = 'Stop'
$DllFull = (Resolve-Path $DllPath).Path

$isAdmin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
if (-not $isAdmin) {
    $argsList = @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', $PSCommandPath, '-DllPath', $DllFull, '-InstallDir', $InstallDir)
    $proc = Start-Process -FilePath 'powershell.exe' -ArgumentList $argsList -Verb RunAs -Wait -PassThru
    exit $proc.ExitCode
}

New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null
$TargetDll = Join-Path $InstallDir 'he_ime.dll'
$BackupDll = Join-Path $InstallDir ('he_ime.previous-' + [guid]::NewGuid().ToString('N') + '.dll')

try {
    if (Test-Path -LiteralPath $TargetDll) {
        & regsvr32.exe /u /s $TargetDll | Out-Null
        # A loaded DLL may not be overwritten, but Windows can normally rename it.
        Move-Item -LiteralPath $TargetDll -Destination $BackupDll
    }

    Copy-Item -Force $DllFull $TargetDll

    $PreviewExe = Join-Path (Split-Path $DllFull -Parent) 'he-preview.exe'
    if (Test-Path $PreviewExe) {
        Copy-Item -Force $PreviewExe (Join-Path $InstallDir 'he-preview.exe')
    }
    $CliExe = Join-Path (Split-Path $DllFull -Parent) 'he-cli.exe'
    if (Test-Path $CliExe) {
        Copy-Item -Force $CliExe (Join-Path $InstallDir 'he-cli.exe')
    }
    $ManagerScript = Join-Path $PSScriptRoot 'manage_codes.ps1'
    if (Test-Path $ManagerScript) {
        Copy-Item -Force $ManagerScript (Join-Path $InstallDir 'manage_codes.ps1')
    }

    & regsvr32.exe /s $TargetDll | Out-Null
    if ($LASTEXITCODE -ne 0) {
        throw ('regsvr32 failed with exit code ' + $LASTEXITCODE)
    }
    if (Test-Path -LiteralPath $BackupDll) {
        # The old module can remain referenced briefly after unregistering.
        # Keeping the backup is harmless; do not roll back a successful install.
        Remove-Item -LiteralPath $BackupDll -Force -ErrorAction SilentlyContinue
        if (Test-Path -LiteralPath $BackupDll) {
            Write-Warning ('Old DLL backup was kept: ' + $BackupDll)
        }
    }
    Write-Host ('Installed and registered He IME at ' + $TargetDll)
}
catch {
    if (Test-Path -LiteralPath $TargetDll) {
        & regsvr32.exe /u /s $TargetDll | Out-Null
        Remove-Item -LiteralPath $TargetDll -Force -ErrorAction SilentlyContinue
    }
    if (Test-Path -LiteralPath $BackupDll) {
        Move-Item -LiteralPath $BackupDll -Destination $TargetDll -Force
        & regsvr32.exe /s $TargetDll | Out-Null
    }
    throw
}
