# Aujar for Windows

## Install

Download `aujar-<version>-windows-x86_64-setup.exe` from the
[latest release](https://github.com/4mritGiri/aujar/releases) and open it. No
administrator rights are needed, and there is nothing to type.

Windows may say "Windows protected your PC" because the release is not signed: click
**More info**, then **Run anyway**.

Setup installs Aujar for your account, adds it to the Start Menu, opens it at login (a box you
can untick) and opens it. Aujar then checks and finishes its own setup and shows anything left
for you in the launcher. Installing a newer version upgrades it in place.

## Use

| Shortcut | What it does |
|---|---|
| `Ctrl+Alt+Space` | Open the launcher |
| `Win+Shift+V` | Clipboard history (asks before it records anything) |
| `Win+Shift+X` | Aujar Snip: select part of the screen |
| `Win+Shift+C` | Colour picker |

Open Aujar from the Start Menu at any time to show the launcher. Change the shortcuts in its
settings. `aujar setup` repeats the checks and prints them; logs are in
`%LOCALAPPDATA%\Aujar\logs`.

## Remove

Settings → Apps → Installed apps → Aujar → Uninstall. Your settings (`%APPDATA%\Aujar`) and
history (`%LOCALAPPDATA%\Aujar`) are kept; delete those folders to remove everything.
