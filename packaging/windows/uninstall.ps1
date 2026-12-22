<#
.SYNOPSIS
    Remove Aujar installed by install.ps1.

.DESCRIPTION
    Stops Aujar, stops opening it at login, removes the Start Menu entry, the PATH entry and
    the program folder. Your settings (%APPDATA%\Aujar) and history (%LOCALAPPDATA%\Aujar)
    are kept; add -RemoveData to delete them too.

.EXAMPLE
    powershell -ExecutionPolicy Bypass -File "$env:LOCALAPPDATA\Programs\Aujar\uninstall.ps1"
#>
[CmdletBinding()]
param(
    # The folder install.ps1 used.
    [string]$Destination = (Join-Path $env:LOCALAPPDATA 'Programs\Aujar'),
    # Also delete settings, clipboard history and other data.
    [switch]$RemoveData
)

$ErrorActionPreference = 'Stop'
$cli = Join-Path $Destination 'aujar.exe'

if (Test-Path $cli) {
    & $cli autostart disable
}

Get-Process -Name 'aujar-ui', 'aujar' -ErrorAction SilentlyContinue |
    Where-Object { $_.Path -and $_.Path.StartsWith($Destination, [StringComparison]::OrdinalIgnoreCase) } |
    Stop-Process -Force
Start-Sleep -Milliseconds 500

$link = Join-Path ([Environment]::GetFolderPath('Programs')) 'Aujar.lnk'
Remove-Item $link -ErrorAction SilentlyContinue

$userPath = [Environment]::GetEnvironmentVariable('Path', 'User')
if ($userPath) {
    $entries = @($userPath -split ';' | Where-Object { $_ -and ($_ -ne $Destination) })
    [Environment]::SetEnvironmentVariable('Path', ($entries -join ';'), 'User')
}

Remove-Item $Destination -Recurse -Force -ErrorAction SilentlyContinue

if ($RemoveData) {
    Remove-Item (Join-Path $env:APPDATA 'Aujar') -Recurse -Force -ErrorAction SilentlyContinue
    Remove-Item (Join-Path $env:LOCALAPPDATA 'Aujar') -Recurse -Force -ErrorAction SilentlyContinue
}

Write-Host 'Aujar is removed.'
