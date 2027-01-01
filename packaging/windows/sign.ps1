# Optionally Authenticode-signs Windows release files with signtool.exe.
#
# Configure repository secrets WINDOWS_PFX_CERTIFICATE (base64-encoded .pfx)
# and WINDOWS_PFX_PASSWORD to enable signing in CI. When the certificate secret
# is absent this script is a no-op so unsigned local/PR builds still succeed.
#
# Usage:
#   pwsh ./packaging/windows/sign.ps1 -Path release\mchose-control-windows-x86_64\mchose-control.exe
param(
    [Parameter(Mandatory = $true)]
    [string[]]$Path
)

$ErrorActionPreference = "Stop"

$pfxBase64 = $env:WINDOWS_PFX_CERTIFICATE
if ([string]::IsNullOrWhiteSpace($pfxBase64)) {
    Write-Host "WINDOWS_PFX_CERTIFICATE is not configured; skipping Authenticode signing."
    return
}
$pfxPassword = $env:WINDOWS_PFX_PASSWORD
if ($null -eq $pfxPassword) {
    $pfxPassword = ""
}

foreach ($file in $Path) {
    if (-not (Test-Path $file)) {
        throw "Missing file to sign: $file"
    }
}

$signtoolPath = $null
$kitRoots = @()
if (${env:ProgramFiles(x86)}) {
    $kitRoots += (Join-Path ${env:ProgramFiles(x86)} "Windows Kits\10\bin")
}
if ($env:ProgramFiles) {
    $kitRoots += (Join-Path $env:ProgramFiles "Windows Kits\10\bin")
}
foreach ($root in $kitRoots) {
    if (-not (Test-Path $root)) {
        continue
    }
    $preferArm64 = $env:PROCESSOR_ARCHITECTURE -eq "ARM64"
    $candidate = Get-ChildItem -Path $root -Filter "signtool.exe" -Recurse -ErrorAction SilentlyContinue |
        Where-Object { $_.FullName -match '\\(x64|arm64|x86)\\signtool\.exe$' } |
        Sort-Object -Property @{
            Expression = {
                if ($_.FullName -match '\\arm64\\') { if ($preferArm64) { 0 } else { 1 } }
                elseif ($_.FullName -match '\\x64\\') { if ($preferArm64) { 1 } else { 0 } }
                else { 2 }
            }
        }, @{ Expression = { $_.Directory.Parent.Name }; Descending = $true } |
        Select-Object -First 1
    if ($candidate) {
        $signtoolPath = $candidate.FullName
        break
    }
}
if (-not $signtoolPath) {
    $cmd = Get-Command "signtool.exe" -ErrorAction SilentlyContinue
    if ($cmd) {
        $signtoolPath = $cmd.Source
    }
}
if (-not $signtoolPath) {
    throw "signtool.exe was not found in the Windows SDK."
}

$pfxPath = Join-Path ([System.IO.Path]::GetTempPath()) "mchose-control-signing-$([guid]::NewGuid().ToString('N')).pfx"
try {
    [System.IO.File]::WriteAllBytes($pfxPath, [Convert]::FromBase64String($pfxBase64))
    foreach ($file in $Path) {
        & $signtoolPath sign /fd SHA256 /f $pfxPath /p $pfxPassword /tr "https://timestamp.digicert.com" /td SHA256 $file
        if ($LASTEXITCODE -ne 0) {
            throw "signtool failed for $file with exit code $LASTEXITCODE"
        }
        Write-Host "Signed $file"
    }
}
finally {
    if (Test-Path -LiteralPath $pfxPath -PathType Leaf) {
        try {
            Remove-Item -LiteralPath $pfxPath -Force -ErrorAction Stop
        }
        catch {
            Write-Warning "Could not remove temporary signing certificate $pfxPath`: $($_.Exception.Message)"
        }
    }
}
