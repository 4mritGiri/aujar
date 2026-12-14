# Android: wireless debugging

Pair an Android phone (or tablet) with this computer over Wi-Fi and connect `adb` to it, without a
USB cable. Aujar does what Android Studio's "Pair devices using Wi-Fi" does, from the launcher's
settings or the command line.

Needs Android 11 or later on the phone, and the phone and this computer on the **same Wi-Fi
network** (a network that isolates clients from each other, like many guest or office networks,
does not work).

## Before the first pairing

On the phone:

1. Settings → About phone → tap **Build number** seven times to unlock *Developer options*.
2. Settings → System → Developer options → turn on **Wireless debugging** (allow it on this
   network when asked).

## Pair with a QR code (easiest)

Settings → *Android* → **Show QR code**, or in a terminal:

```bash
aujar adb pair
```

On the phone: Wireless debugging → **Pair device with QR code**, and scan the code. Aujar finds
the phone on the network, pairs, and connects; the page (or the command) then shows the phone,
for example `Paired and connected to Pixel 7: adb-28141FDH2000ZB-Wc7xYz._adb-tls-connect._tcp`.
The code waits two minutes (`aujar adb pair --wait 300` for longer); Cancel or Ctrl+C stops it.

## Pair with a pairing code

On the phone: Wireless debugging → **Pair device with pairing code**. It shows six digits and an
address such as `192.168.1.5:37123`.

```bash
aujar adb pair --code 482913                      # the phone is found on the network
aujar adb pair --code 482913 192.168.1.5:37123    # if it is not
```

In Settings → *Android*, a phone showing a pairing code is listed with an **Enter code** button;
**Pair with code** takes the code alone or `192.168.1.5:37123 482913`.

## Later

A paired phone usually reconnects by itself whenever Wireless debugging is on and adb is running.
If not:

```bash
aujar adb status                       # adb, devices, phones waiting to be paired
aujar adb connect 192.168.1.5:41231    # the address at the top of the Wireless debugging screen
aujar adb disconnect 192.168.1.5:41231
```

Then use adb as usual: `adb devices`, `adb -s <serial> install app.apk`, `adb shell`. With one
device connected, `-s` is not needed.

## How it works

`modules/adb` (`aujar-adb`, runtime module `adb`) runs **your own adb** with fixed arguments; it
holds no keys. adb keeps the pairing in `~/.android` (`adbkey`), exactly as when you run
`adb pair` yourself.

- **QR code**: Aujar makes a one-time service name (`aujar-<random>`) and password, and shows
  `WIFI:T:ADB;S:<name>;P:<password>;;` as a QR code. After scanning, the phone announces a
  `_adb-tls-pairing._tcp` service with that name over mDNS; Aujar finds it with
  `adb mdns services`, runs `adb pair <address> <password>`, then waits for the phone's
  `_adb-tls-connect._tcp` service and runs `adb connect` if adb has not already connected.
- **Pairing code**: the same, with the code instead of the password and the phone found by its
  pairing service (or the address you typed).

The password and code travel only over the daemon's owner-only socket; IPC traces and logs name
the request kind (`Adb`), never its contents. Pairing and connecting need the `ExecuteCommand`
capability; cancelling a QR code needs none.

### Which adb

In this order: `AUJAR_ADB_BIN`; `PATH`; `$ANDROID_HOME/platform-tools`;
`$ANDROID_SDK_ROOT/platform-tools`; Android Studio's default SDK (`~/Android/Sdk` on Linux,
`~/Library/Android/sdk` on macOS, `%LOCALAPPDATA%\Android\Sdk` on Windows). The SDK folders matter
because the daemon runs as a systemd user service, whose `PATH` usually lacks what your shell
profile adds. A distribution package works too (`sudo apt install adb`, `sudo dnf install
android-tools`); pairing needs platform-tools 30 or later, and QR pairing needs its mDNS
discovery (`adb mdns check` must not say "unavailable"). Old distribution packages may lack both.

If the daemon is the first to use adb, the adb server it starts belongs to the `aujar` service, so
`systemctl --user restart aujar` also stops that adb server. The next adb command starts it again.

## Troubleshooting

| Symptom | Fix |
|---|---|
| "no phone scanned the QR code" | Same Wi-Fi on both? Wireless debugging on? Some routers block mDNS between clients: pair with the code and address instead. A firewall must allow mDNS (UDP 5353) in. |
| "no phone is showing a pairing code" | Keep the phone's pairing-code dialog open while you type, or add the address shown under the code. |
| "Wrong password or connection was dropped" | The code expired (the dialog was closed) or was mistyped; open the dialog again for a new code. |
| "No answer from …" | Addresses and ports change every time Wireless debugging is turned on; use the ones the phone shows now. |
| "Paired, but the phone is not connected yet" | `aujar adb connect` with the address at the top of the Wireless debugging screen (not the pairing port). |
| A device shows "allow debugging on the phone" | Accept the "Allow USB debugging?" prompt on the phone. |
| "adb is not installed" | Install platform-tools or the `adb` package, or set `AUJAR_ADB_BIN` (`systemctl --user edit aujar`, `Environment=AUJAR_ADB_BIN=/path/to/adb`). |
