<p align="center"><img src="packaging/icons/hicolor/256x256/apps/aujar.png" width="128" alt="Aujar logo"></p>

# Aujar

**Cross-platform productivity toolkit** — an open-source, modular toolkit inspired by the
utilities Windows users get from PowerToys. Aujar is independent and not affiliated with
Microsoft. It runs on Linux, Windows and macOS: one daemon and one launcher on all three.

[![CI](https://github.com/4mritGiri/aujar/actions/workflows/ci.yml/badge.svg)](https://github.com/4mritGiri/aujar/actions/workflows/ci.yml)
[![License: Apache-2.0](https://img.shields.io/badge/license-Apache--2.0-blue.svg)](LICENSE)
![MSRV](https://img.shields.io/badge/rust-1.85.1%2B-orange.svg)

> **Status: pre-release for testing (v0.2.x), Linux first.** The launcher (apps, files,
> calculator, units, dictionary, weather, NEPSE and stock quotes, windows), clipboard history,
> the Nepali calendar (Patro) with notes, Awake, Aujar Snip, Text Extractor, the color picker,
> backups, Mouse Borders and Android wireless debugging are in. Tested on GNOME 50 (Wayland);
> other desktops and GNOME 45–49 are expected to work and need your reports. Windows and macOS
> run the same daemon and launcher (apps, system actions, window switching, clipboard history,
> Awake, Snip, the colour picker, network locations); they are built and unit-tested on CI but
> have not yet run on real machines, so reports are especially welcome. See the
> [feature matrix](docs/FEATURE_MATRIX.md) for desktop-specific status.

Run `aujar platform` to see the support level for every planned PowerToys-style utility on the
current platform. `available` is ready to use; `partial` has a backend with documented limits;
`planned` is not advertised as working.

## About the name

*Aujar* (औजार) means "tool" in Nepali and Hindi, a nod to what the project is: a toolkit of
small, sharp desktop utilities.

## Install

Install it and open it: there is nothing to type. Aujar checks and finishes its own setup
(start at login, shortcuts, the GNOME extension, permissions) and shows anything left for you
in the launcher. `aujar setup` repeats the checks and prints them.

### Linux

Download the `.deb` or `.rpm` from the
[latest release](https://github.com/4mritGiri/aujar/releases) and open it with your software
installer (or `sudo apt install ./aujar_<version>_<arch>.deb`, `sudo dnf install
./aujar-<version>.<arch>.rpm`); on Arch, build `packaging/arch/PKGBUILD`. Aujar starts right
away for everyone logged in, and at login for everyone else. Press **Ctrl+Alt+Space** for the
launcher, or open Aujar from the applications menu. On GNOME the extension (clipboard history,
window switching, the Nepali date, Awake in Quick Settings) is installed for you and starts at
your next login. From source: `scripts/install-local.sh`. See
[docs/PACKAGING.md](docs/PACKAGING.md).

### Windows

Download `aujar-<version>-windows-x86_64-setup.exe` from the
[latest release](https://github.com/4mritGiri/aujar/releases) and open it (no administrator
rights; the release is not signed, so on "Windows protected your PC" click **More info**,
**Run anyway**). Press **Ctrl+Alt+Space** for the launcher. Uninstall from Settings > Apps.
See [packaging/windows/README.md](packaging/windows/README.md).

### macOS

Download `aujar-<version>-macos-aarch64.dmg` (Apple silicon) or `-macos-x86_64.dmg` (Intel),
drag Aujar onto Applications and open it. The release is not notarised, so the first time
click **Open Anyway** in System Settings > Privacy & Security. Allow Accessibility when macOS
asks, then press **Option+Space**. See [packaging/macos/README.md](packaging/macos/README.md).

Something not working? Run `aujar doctor`, see [docs/TROUBLESHOOTING.md](docs/TROUBLESHOOTING.md),
and [open a bug report](https://github.com/4mritGiri/aujar/issues/new?template=bug_report.yml)
with its output.

**Privacy:** no telemetry and no update checks. Online lookups (dictionary, weather, quotes,
NEPSE) go out only when you type them, and NEPSE price alerts you set are checked in the
background (every minute while the market is open); each can be turned off in Settings > Plugins. The Nepali calendars ask Hamro
Patro for a month's festivals when they show it, sending only the BS year and month (Settings >
Patro > Festivals turns it off).

## Documentation

| | |
|---|---|
| [Development](docs/DEVELOPMENT.md) | Setup, Zed workflow, running and debugging from source, repository map |
| [Feature matrix](docs/FEATURE_MATRIX.md) | What is done / planned, per compositor |
| [Architecture](docs/ARCHITECTURE.md) | Design principles and layout |
| [Mouse Borders](docs/MOUSE_BORDERS.md) | One keyboard and mouse across up to four Linux, macOS and Windows machines |
| [Backup](docs/BACKUP.md) | Daily database and folder backups to this computer (any server over SSH), encryption, retention, cron |
| [Aujar Snip](docs/SNIP.md) | Freeze the screen, select an area, copy it, copy its text or save it |
| [Text Extractor](docs/TEXT_EXTRACTOR.md) | Select part of the screen and copy the text in it (OCR with Tesseract) |
| [Notes & Vault](docs/NOTES_AND_VAULT.md) | Quick notes with checklists, drawings and reminders, also as an Android app, and an encrypted password vault |
| [Android](docs/ANDROID.md) | Pair a phone for wireless debugging with a QR code or pairing code and connect adb over Wi-Fi |
| [NexDesk](docs/NEXDESK.md) | Opening the NexDesk remote-access suite from Aujar (git submodule, separate process) |
| [Roadmap](docs/ROADMAP.md) | Milestones |
| [Threat model](docs/THREAT_MODEL.md) | Security assumptions |
| [Packaging](docs/PACKAGING.md) | Distro packaging plans |
| [Contributing](CONTRIBUTING.md) · [Governance](GOVERNANCE.md) · [Security](SECURITY.md) · [Code of Conduct](CODE_OF_CONDUCT.md) | Project policies |

## What's new

See the [changelog](CHANGELOG.md).

## Build

```bash
cargo check --workspace
cargo test --workspace
cargo clippy --workspace --all-targets --all-features
```

## CLI

The CLI communicates with the Aujar daemon through the Unix socket.

```bash
cargo run -p aujar-launcher-app -- daemon   # terminal 1
cargo run -p aujar-launcher-app -- ping     # terminal 2
cargo run -p aujar-launcher-app -- health
cargo run -p aujar-launcher-app -- windows
```

Search apps and calculations:

```bash
cargo run -p aujar-launcher-app -- search fire
cargo run -p aujar-launcher-app -- search '2*(3+4)'
```

On GNOME, `aujar shortcut install` adds Ctrl+Alt+Space for the launcher; elsewhere bind your
desktop shortcut to `aujar launcher toggle` ([guide](docs/HOTKEYS.md)). Watch events with
`aujar events`.

Pick a color from the screen, or convert one:

```bash
cargo run -p aujar-launcher-app -- color pick
cargo run -p aujar-launcher-app -- color convert '#FF8800'
```

Share one keyboard, mouse, clipboard and files between your machines ([guide](docs/MOUSE_BORDERS.md)):

```bash
cargo run -p aujar-launcher-app -- mwb pair              # prints a pairing code; `mwb join '<code>'` elsewhere
cargo run -p aujar-launcher-app -- mwb status
cargo run -p aujar-launcher-app -- mwb send laptop report.pdf
```

Launch an app from a search result id:

```bash
cargo run -p aujar-launcher-app -- run apps:firefox.desktop
```

Rename preview:

```bash
cargo run -p aujar-launcher-app -- rename \
  --pattern old \
  --replacement new \
  old_report.txt old_data.txt
```

Apply:

```bash
cargo run -p aujar-launcher-app -- rename \
  --pattern old \
  --replacement new \
  old_report.txt old_data.txt \
  --apply
```

Resize an image on Windows, macOS, or Linux (the output extension selects its format):

```bash
cargo run -p aujar-launcher-app -- image resize photo.jpg photo-small.png --width 1280 --height 720 --shrink-only
```

Regex:

```bash
cargo run -p aujar-launcher-app -- rename \
  --regex \
  --pattern '^(.+)\\.jpeg$' \
  --replacement '${1}.jpg' \
  photo.jpeg
```

## Architecture

```text
Aujar
├── Core
├── Config
├── IPC
├── Daemon
├── Plugin/Capability system
├── Platform abstraction
└── Modules
    ├── Launcher
    ├── Window
    ├── Zones
    ├── Clipboard
    ├── Color
    ├── Ruler
    └── Rename
```

The next major milestone is the actual desktop Launcher UI and compositor integrations.

## License

Apache-2.0. See [LICENSE](LICENSE).
