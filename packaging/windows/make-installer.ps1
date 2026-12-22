<#
.SYNOPSIS
    Build Aujar's Windows installer (Setup.exe) with Inno Setup 6.

.EXAMPLE
    packaging/windows/make-installer.ps1 -BinDir target/release -Version 0.2.1 -OutDir dist -Name aujar-v0.2.1-windows-x86_64-setup

    Installs Inno Setup with Chocolatey first when it is missing (as on a fresh CI runner).
#>
param(
    # The folder with aujar.exe and aujar-ui.exe.
    [Parameter(Mandatory)] [string]$BinDir,
    [Parameter(Mandatory)] [string]$Version,
    [Parameter(Mandatory)] [string]$OutDir,
    # The installer's file name, without .exe.
    [string]$Name = "Aujar-Setup-$Version"
)

$ErrorActionPreference = 'Stop'

$iscc = (Get-Command iscc.exe -ErrorAction SilentlyContinue).Source
if (-not $iscc) {
    $iscc = Join-Path ${env:ProgramFiles(x86)} 'Inno Setup 6\ISCC.exe'
}
if (-not (Test-Path $iscc)) {
    choco install innosetup -y --no-progress | Out-Null
}
if (-not (Test-Path $iscc)) {
    throw "Inno Setup's compiler (ISCC.exe) is not installed"
}

$bin = (Resolve-Path $BinDir).Path
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
$out = (Resolve-Path $OutDir).Path
$script = Join-Path $PSScriptRoot 'aujar.iss'

& $iscc /Qp "/DAppVersion=$Version" "/DSourceDir=$bin" "/O$out" "/F$Name" $script
if ($LASTEXITCODE -ne 0) {
    throw "ISCC failed ($LASTEXITCODE)"
}

Write-Host "built $(Join-Path $out "$Name.exe")"
