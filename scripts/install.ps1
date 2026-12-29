#Requires -RunAsAdministrator
# Installs the services, the desktop app and a Start menu shortcut.
$ErrorActionPreference = 'Stop'
$target = Join-Path $env:ProgramFiles 'V-Control'
Get-Process vcontrol-ui -ErrorAction SilentlyContinue | Stop-Process -Force
foreach ($s in 'VControlWatchdog', 'VControlSvc') {
    if (Get-Service $s -ErrorAction SilentlyContinue) { Stop-Service $s -Force }
}
& "$PSScriptRoot\vcontrol-service.exe" install
if ($LASTEXITCODE -ne 0) { throw 'Service install failed.' }
Copy-Item "$PSScriptRoot\vcontrol-ui.exe", "$PSScriptRoot\vcontrol_vcam.dll", "$PSScriptRoot\uninstall.ps1", "$PSScriptRoot\kaldir.cmd" $target -Force
$lnk = (New-Object -ComObject WScript.Shell).CreateShortcut("$env:ProgramData\Microsoft\Windows\Start Menu\Programs\V-Control.lnk")
$lnk.TargetPath = "$target\vcontrol-ui.exe"
$lnk.WorkingDirectory = $target
$lnk.IconLocation = "$target\vcontrol-ui.exe,0"
$lnk.Description = "V-Control — HP Victus & OMEN"
$lnk.Save()
Write-Host 'V-Control kuruldu. Baslat menusunden acabilirsin.'
