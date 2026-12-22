# Aujar for macOS

## Install

1. Download `aujar-<version>-macos-aarch64.dmg` (Apple silicon) or `-macos-x86_64.dmg` (Intel)
   from the [latest release](https://github.com/4mritGiri/aujar/releases) and open it.
2. Drag **Aujar** onto **Applications**.
3. Open Aujar from Applications.

The first open stops at "Apple could not verify Aujar", because the release is not
notarised (that needs a paid Apple Developer ID). Open **System Settings → Privacy &
Security**, scroll down, click **Open Anyway** next to the message about Aujar, and confirm.
macOS remembers this; it is the only time.

Aujar then sets itself up: it opens at every login, asks for **Accessibility** (for its
shortcuts) and shows the launcher. Anything still left for you is shown in the launcher.
There is nothing to type in Terminal.

## Permissions

macOS asks for these itself. Allow them for **Aujar**:

| Permission | When macOS asks | Needed for |
|---|---|---|
| Accessibility | when Aujar first opens | The global shortcuts. They start working as soon as you allow it |
| Screen Recording | the first time you snip | Aujar Snip, the Text Extractor and the colour picker |
| Automation (System Events) | the first time you use one | Restart, shut down, log out and dark mode from the launcher |

## Use

| Shortcut | What it does |
|---|---|
| `Option+Space` | Open the launcher |
| `Ctrl+Shift+V` | Clipboard history (asks before it records anything) |
| `Ctrl+Shift+S` | Aujar Snip: select part of the screen |
| `Ctrl+Shift+C` | Colour picker |

Open Aujar again at any time to show the launcher. It has no Dock icon. The `aujar` command is
inside the app: `/Applications/Aujar.app/Contents/MacOS/aujar setup` repeats the checks and
prints them; logs are in `~/Library/Application Support/Aujar/logs`.

## Remove

Quit Aujar (`aujar` and `aujar-ui` in Activity Monitor), then drag Aujar from Applications to
the Bin and remove `~/Library/LaunchAgents/dev.aujar.Aujar.plist`. Settings and history are in
`~/Library/Application Support/Aujar`.
