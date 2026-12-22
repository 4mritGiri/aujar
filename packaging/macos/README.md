# Aujar for macOS

`Aujar.app` is the launcher. It brings the `aujar` command and daemon inside it
(`Aujar.app/Contents/MacOS/aujar`).

## Install

1. Unzip the archive and move **Aujar.app** to **Applications**.
2. The release is not notarised, so macOS refuses the first open ("Apple could not verify
   Aujar is free of malware"). Either run once in Terminal:

   ```sh
   /usr/bin/xattr -dr com.apple.quarantine /Applications/Aujar.app
   ```

   (The full path matters: the `xattr` that Python's pip installs has no `-r`.)

   or try to open it, then go to System Settings → Privacy & Security, scroll down and click
   **Open Anyway** next to the message about Aujar. (Control-click → Open no longer does this
   since macOS 15.)

   Check the archive against the release's `SHA256SUMS` first (`shasum -a 256 <zip>`).
3. Open Aujar. It has no Dock icon; press `Option+Space` to open the launcher.
4. Open it at every login:

   ```sh
   /Applications/Aujar.app/Contents/MacOS/aujar autostart enable
   ```

   For the `aujar` command in your terminal, link it onto your `PATH`:

   ```sh
   sudo ln -sf /Applications/Aujar.app/Contents/MacOS/aujar /usr/local/bin/aujar
   ```

## Permissions

macOS asks for these the first time a feature needs them. Allow them for **Aujar** in
System Settings → Privacy & Security:

| Permission | Needed for |
|---|---|
| Accessibility | The global shortcuts (`Option+Space`, clipboard history, Snip, colour picker) |
| Screen Recording | Aujar Snip, the Text Extractor and the colour picker |
| Automation (System Events) | Restart, shut down, log out and dark mode from the launcher |

After allowing Accessibility, quit Aujar (`pkill -x aujar-ui; pkill -x aujar`) and open it
again so the shortcuts start working.

## Use

| Shortcut | What it does |
|---|---|
| `Option+Space` | Open the launcher |
| `Ctrl+Shift+V` | Clipboard history (asks before it records anything) |
| `Ctrl+Shift+S` | Aujar Snip: select part of the screen |
| `Ctrl+Shift+C` | Colour picker |

Change them in the launcher's settings (`aujar launcher settings`). `aujar doctor` checks
the daemon, the UI and the shortcuts. Logs are in
`~/Library/Application Support/Aujar/logs`.

## Remove

```sh
/Applications/Aujar.app/Contents/MacOS/aujar autostart disable
pkill -x aujar-ui; pkill -x aujar
rm -rf /Applications/Aujar.app
```

Settings and history are in `~/Library/Application Support/Aujar`. Delete that folder too
to remove everything.
