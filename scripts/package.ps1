# Builds release binaries and assembles dist\V-Control plus a zip.
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
Push-Location $root
try {
    cargo build --release --locked
    if ($LASTEXITCODE -ne 0) { throw 'cargo build failed' }
    $out = Join-Path $root 'dist\V-Control'
    New-Item -ItemType Directory -Force $out | Out-Null
    foreach ($n in 'vcontrol-service', 'vcontrol-watchdog', 'vcontrol-ui') {
        Copy-Item "target\release\$n.exe" $out -Force
    }
    Copy-Item "target\release\vcontrol_vcam.dll" $out -Force
    Copy-Item scripts\install.ps1, scripts\uninstall.ps1, scripts\kur.cmd, scripts\kaldir.cmd, docs\HP-BLOATWARE.md, docs\HALL.md, docs\LAB.md, LICENSE $out -Force
    Compress-Archive -Path "$out\*" -DestinationPath (Join-Path $root 'dist\V-Control.zip') -Force
    Write-Host "Package: $out"
} finally { Pop-Location }
