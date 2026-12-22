# Builds release\mchose-control-windows-x86_64-setup.exe with Inno Setup 6.
#
# Prerequisites:
#   - cargo build --release --locked
#   - stage the release files in release\mchose-control-windows-x86_64
#   - Inno Setup 6 (ISCC.exe); install with: choco install innosetup -y
#
# Usage:
#   pwsh ./packaging/windows/build-installer.ps1
#   pwsh ./packaging/windows/build-installer.ps1 -Version 1.0.0
param(
    [string]$Version = ""
)

$ErrorActionPreference = "Stop"

$root = (Resolve-Path (Join-Path $PSScriptRoot "..\..")).Path
$stage = Join-Path $root "release\mchose-control-windows-x86_64"
$iss = Join-Path $PSScriptRoot "mchose-control.iss"

if (-not (Test-Path (Join-Path $stage "mchose-control.exe"))) {
    throw "Missing $stage\mchose-control.exe. Build and stage the release first."
}

$stagedIcon = Join-Path $stage "AppIcon.ico"
if (-not (Test-Path $stagedIcon)) {
    Copy-Item (Join-Path $root "assets\AppIcon.ico") $stagedIcon
}

if (-not $Version) {
    $cargoToml = Get-Content (Join-Path $root "Cargo.toml") -Raw
    $match = [regex]::Match($cargoToml, '(?m)^version\s*=\s*"([^"]+)"')
    if (-not $match.Success) {
        throw "Could not read the package version from Cargo.toml"
    }
    $Version = $match.Groups[1].Value
}

$candidates = @()
if (${env:ProgramFiles(x86)}) {
    $candidates += (Join-Path ${env:ProgramFiles(x86)} "Inno Setup 6\ISCC.exe")
}
if ($env:ProgramFiles) {
    $candidates += (Join-Path $env:ProgramFiles "Inno Setup 6\ISCC.exe")
}
$iscc = $candidates | Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $iscc) {
    $cmd = Get-Command "ISCC.exe" -ErrorAction SilentlyContinue
    if ($cmd) {
        $iscc = $cmd.Source
    }
}
if (-not $iscc) {
    throw "Inno Setup 6 (ISCC.exe) not found. Install it with: choco install innosetup -y"
}

Push-Location $root
try {
    & $iscc "/DAppVersion=$Version" $iss
    if ($LASTEXITCODE -ne 0) {
        throw "ISCC failed with exit code $LASTEXITCODE"
    }
}
finally {
    Pop-Location
}

Write-Host "Built $(Join-Path $root 'release\mchose-control-windows-x86_64-setup.exe')"
