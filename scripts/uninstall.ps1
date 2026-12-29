#Requires -RunAsAdministrator
# Removes the services, app and shortcut. Disabled HP services stay disabled:
# use "Rollback all" in the app before uninstalling.
$ErrorActionPreference = 'Stop'
$target = Join-Path $env:ProgramFiles 'V-Control'
Get-Process vcontrol-ui -ErrorAction SilentlyContinue | Stop-Process -Force
& "$target\vcontrol-service.exe" uninstall
if ($LASTEXITCODE -ne 0) { throw 'Service uninstall failed.' }
Remove-Item "$env:ProgramData\Microsoft\Windows\Start Menu\Programs\V-Control.lnk" -ErrorAction SilentlyContinue
foreach ($f in 'vcontrol-ui.exe', 'vcontrol-service.exe', 'vcontrol-watchdog.exe') {
    Remove-Item "$target\$f" -ErrorAction SilentlyContinue
}
Write-Host 'V-Control kaldirildi.'
