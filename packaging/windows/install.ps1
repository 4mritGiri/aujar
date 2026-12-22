<#
.SYNOPSIS
    Install Aujar for the current user (no administrator rights needed).

.DESCRIPTION
    Copies aujar.exe and aujar-ui.exe to %LOCALAPPDATA%\Programs\Aujar, adds Aujar to the
    Start Menu and to your PATH, opens it at login, and starts it. Run it again to upgrade:
    a running Aujar from the same folder is stopped first. uninstall.ps1 undoes all of it.

.EXAMPLE
    powershell -ExecutionPolicy Bypass -File .\install.ps1

.EXAMPLE
    powershell -ExecutionPolicy Bypass -File .\install.ps1 -NoAutostart -NoPath
#>
[CmdletBinding()]
param(
    # Where to install.
    [string]$Destination = (Join-Path $env:LOCALAPPDATA 'Programs\Aujar'),
    # Do not open Aujar at login.
    [switch]$NoAutostart,
    # Do not add the folder to your PATH (the `aujar` command).
    [switch]$NoPath,
    # Do not start Aujar now.
    [switch]$NoStart
)

$ErrorActionPreference = 'Stop'
$source = $PSScriptRoot
$files = 'aujar.exe', 'aujar-ui.exe', 'aujar.ico', 'uninstall.ps1', 'README.md', 'LICENSE'

foreach ($file in 'aujar.exe', 'aujar-ui.exe') {
    if (-not (Test-Path (Join-Path $source $file))) {
        throw "$file is missing: run install.ps1 from the extracted Aujar folder."
    }
}

# An upgrade: stop the Aujar that runs from this folder so its files can be replaced.
$running = Get-Process -Name 'aujar-ui', 'aujar' -ErrorAction SilentlyContinue |
    Where-Object { $_.Path -and $_.Path.StartsWith($Destination, [StringComparison]::OrdinalIgnoreCase) }
if ($running) {
    Write-Host 'Stopping the running Aujar...'
    $running | Stop-Process -Force
    Start-Sleep -Milliseconds 500
}

New-Item -ItemType Directory -Force -Path $Destination | Out-Null
foreach ($file in $files) {
    $path = Join-Path $source $file
    if (Test-Path $path) {
        Copy-Item $path -Destination $Destination -Force
    }
}

# Files from a downloaded ZIP carry the "from the internet" mark, which makes Windows ask
# before each start. The release's SHA256SUMS is how to check them.
Get-ChildItem $Destination -File | Unblock-File

$ui = Join-Path $Destination 'aujar-ui.exe'
$cli = Join-Path $Destination 'aujar.exe'

# Start Menu entry (the launcher's own application search finds it too).
$programs = [Environment]::GetFolderPath('Programs')
$shell = New-Object -ComObject WScript.Shell
$link = $shell.CreateShortcut((Join-Path $programs 'Aujar.lnk'))
$link.TargetPath = $ui
$link.WorkingDirectory = $Destination
$link.IconLocation = (Join-Path $Destination 'aujar.ico')
$link.Description = 'Aujar launcher: search apps, files, the web and tools'
$link.Save()

if (-not $NoPath) {
    $userPath = [Environment]::GetEnvironmentVariable('Path', 'User')
    $entries = @($userPath -split ';' | Where-Object { $_ })
    if ($entries -notcontains $Destination) {
        [Environment]::SetEnvironmentVariable('Path', (($entries + $Destination) -join ';'), 'User')
        Write-Host "Added $Destination to your PATH (new terminals see it)."
    }
}

if (-not $NoAutostart) {
    & $cli autostart enable
}

if (-not $NoStart) {
    # The UI starts the daemon beside it.
    Start-Process -FilePath $ui -WorkingDirectory $Destination
}

Write-Host ''
Write-Host "Aujar is installed in $Destination."
Write-Host 'Press Ctrl+Alt+Space to open the launcher; aujar launcher settings opens its settings.'
Write-Host "Check the setup with: aujar doctor"
