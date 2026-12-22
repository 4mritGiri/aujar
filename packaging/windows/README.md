# Aujar for Windows

This archive has the Aujar launcher (`aujar-ui.exe`), the `aujar` command and daemon
(`aujar.exe`), and scripts to install and remove them for your user account. No
administrator rights are needed.

## Install

Extract the ZIP, open PowerShell in the extracted folder, and run:

```powershell
powershell -ExecutionPolicy Bypass -File .\install.ps1
```

The installer:

- copies Aujar to `%LOCALAPPDATA%\Programs\Aujar`;
- adds **Aujar** to the Start Menu, and that folder to your `PATH` (`-NoPath` skips this);
- opens Aujar when you log in (`-NoAutostart` skips this; `aujar autostart enable|disable`
  changes it later);
- starts it.

Run `install.ps1` from a newer release to upgrade. It stops the running Aujar first.

Windows may show a SmartScreen warning because the release is not signed. Check the
archive against the release's `SHA256SUMS` first:

```powershell
Get-FileHash .\aujar-<version>-windows-x86_64.zip -Algorithm SHA256
```

## Use

| Shortcut | What it does |
|---|---|
| `Ctrl+Alt+Space` | Open the launcher |
| `Win+Shift+V` | Clipboard history (asks before it records anything) |
| `Win+Shift+X` | Aujar Snip: select part of the screen |
| `Win+Shift+C` | Colour picker |

Change them in the launcher's settings (`aujar launcher settings`). `aujar doctor` checks
the daemon, the UI and the shortcuts. Logs are in `%LOCALAPPDATA%\Aujar\logs`.

The launcher starts the daemon (`aujar.exe daemon`) itself. You can also run the daemon in a
terminal to watch its log: `aujar daemon -v`.

## Remove

```powershell
powershell -ExecutionPolicy Bypass -File "$env:LOCALAPPDATA\Programs\Aujar\uninstall.ps1"
```

Your settings (`%APPDATA%\Aujar`) and history (`%LOCALAPPDATA%\Aujar`) are kept. Add
`-RemoveData` to delete them too.
