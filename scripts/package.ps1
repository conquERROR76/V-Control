# Builds release binaries, assembles dist\V-Control, compiles the Inno Setup
# installer (dist\V-Control-v<version>-Setup.exe + .sha256), and optionally
# builds a portable zip (-IncludeZip).
[CmdletBinding()]
param(
    [switch]$SkipBuild,
    [switch]$IncludeZip
)

$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent

function Get-WorkspaceVersion {
    param([string]$CargoTomlPath)
    $content = Get-Content -Path $CargoTomlPath -Raw
    if ($content -match '(?ms)\[workspace\.package\].*?^\s*version\s*=\s*"([^"]+)"') {
        return $Matches[1]
    }
    throw "Could not read workspace version from $CargoTomlPath"
}

function Find-ISCC {
    $cmd = Get-Command ISCC.exe -ErrorAction SilentlyContinue
    if ($cmd) { return $cmd.Source }

    $candidates = @(
        (Join-Path $env:LOCALAPPDATA 'Programs\Inno Setup 6\ISCC.exe'),
        (Join-Path ${env:ProgramFiles(x86)} 'Inno Setup 6\ISCC.exe'),
        (Join-Path $env:ProgramFiles 'Inno Setup 6\ISCC.exe')
    )
    foreach ($p in $candidates) {
        if ($p -and (Test-Path $p)) { return $p }
    }
    throw 'Inno Setup 6 (ISCC.exe) not found. Install Inno Setup 6 or add ISCC.exe to PATH.'
}

function Write-Sha256File {
    param([string]$FilePath)
    $hash = (Get-FileHash -Path $FilePath -Algorithm SHA256).Hash.ToLowerInvariant()
    $name = Split-Path $FilePath -Leaf
    $shaPath = "$FilePath.sha256"
    $utf8NoBom = New-Object System.Text.UTF8Encoding($false)
    [System.IO.File]::WriteAllText($shaPath, "$hash  $name`r`n", $utf8NoBom)
    return $shaPath
}

Push-Location $root
try {
    $version = Get-WorkspaceVersion -CargoTomlPath (Join-Path $root 'Cargo.toml')
    Write-Host "Packaging V-Control v$version..."

    if (-not $SkipBuild) {
        cargo build --release --locked
        if ($LASTEXITCODE -ne 0) { throw 'cargo build failed' }
    }

    $distDir = Join-Path $root 'dist'
    $out     = Join-Path $distDir 'V-Control'
    New-Item -ItemType Directory -Force $out | Out-Null

    $binaries = @(
        'vcontrol-service.exe',
        'vcontrol-watchdog.exe',
        'vcontrol-ui.exe',
        'vcontrol_vcam.dll'
    )
    foreach ($bin in $binaries) {
        $src = Join-Path $root "target\release\$bin"
        $dst = Join-Path $out $bin
        if (-not $SkipBuild -or (Test-Path $src)) {
            if (-not (Test-Path $src)) { throw "Missing release binary: $src" }
            Copy-Item $src $dst -Force
        } elseif (-not (Test-Path $dst)) {
            throw "Missing binary in dist\V-Control and target\release: $bin"
        }
    }

    $supportFiles = @(
        'scripts\install.ps1',
        'scripts\uninstall.ps1',
        'scripts\kur.cmd',
        'scripts\kaldir.cmd',
        'docs\HP-BLOATWARE.md',
        'docs\HALL.md',
        'docs\LAB.md',
        'docs\SERVICE.md',
        'LICENSE'
    )
    Copy-Item $supportFiles $out -Force

    # Ensure wizard BMP assets exist
    $sidebarBmp = Join-Path $root 'installer\wizard-sidebar.bmp'
    $smallBmp   = Join-Path $root 'installer\wizard-small.bmp'
    if (-not (Test-Path $sidebarBmp) -or -not (Test-Path $smallBmp)) {
        & (Join-Path $root 'installer\make-assets.ps1')
    }

    # Build Windows Setup installer with Inno Setup 6
    $iscc    = Find-ISCC
    $issPath = Join-Path $root 'installer\V-Control.iss'
    Write-Host "Running ISCC: $iscc /DAppVersion=$version $issPath"
    & $iscc "/DAppVersion=$version" $issPath
    if ($LASTEXITCODE -ne 0) { throw "ISCC failed with exit code $LASTEXITCODE" }

    $setupExe = Join-Path $distDir "V-Control-v$version-Setup.exe"
    if (-not (Test-Path $setupExe)) {
        throw "Expected installer not found: $setupExe"
    }
    $setupSha = Write-Sha256File -FilePath $setupExe
    Write-Host "Installer : $setupExe"
    Write-Host "Checksum  : $setupSha"

    if ($IncludeZip) {
        $zipPath = Join-Path $distDir "V-Control-v$version-windows-x64.zip"
        Compress-Archive -Path "$out\*" -DestinationPath $zipPath -Force
        $zipSha = Write-Sha256File -FilePath $zipPath
        Write-Host "Portable  : $zipPath"
        Write-Host "Checksum  : $zipSha"
    }

    Write-Host "Staged dir: $out"
} finally {
    Pop-Location
}
