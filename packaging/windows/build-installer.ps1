# Builds release\mchose-control-windows-<arch>-setup.exe with Inno Setup 6.
#
# Prerequisites:
#   - cargo build --release --locked --target <target>
#   - stage the release files in release\mchose-control-windows-<arch>
#   - Inno Setup 6 (ISCC.exe); install with: choco install innosetup -y
#     (ARM64 installers require Inno Setup 6.3 or newer)
#
# Usage:
#   pwsh ./packaging/windows/build-installer.ps1
#   pwsh ./packaging/windows/build-installer.ps1 -Arch arm64
#   pwsh ./packaging/windows/build-installer.ps1 -Version 1.0.0
param(
    [string]$Version = "",
    [ValidateSet("x86_64", "arm64")]
    [string]$Arch = "x86_64"
)

$ErrorActionPreference = "Stop"

$root = (Resolve-Path (Join-Path $PSScriptRoot "..\..")).Path
$stage = Join-Path $root "release\mchose-control-windows-$Arch"
$iss = Join-Path $PSScriptRoot "mchose-control.iss"

if ($Arch -eq "arm64") {
    $archAllowed = "arm64"
    $installMode = "arm64"
}
else {
    # Keep the x86_64 installer off ARM64 so ARM64 users get the native build.
    $archAllowed = "x64compatible and not arm64"
    $installMode = "x64compatible"
}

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
    & $iscc "/DAppVersion=$Version" "/DArchName=$Arch" "/DArchAllowed=$archAllowed" "/DInstallMode=$installMode" $iss
    if ($LASTEXITCODE -ne 0) {
        throw "ISCC failed with exit code $LASTEXITCODE"
    }
}
finally {
    Pop-Location
}

Write-Host "Built $(Join-Path $root "release\mchose-control-windows-$Arch-setup.exe")"
