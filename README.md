# Aujar

**Cross-platform productivity toolkit** — an open-source, modular toolkit inspired by the
utilities Windows users get from PowerToys. Aujar is independent and not affiliated with
Microsoft. Linux is the first active desktop target; portable modules are built for Windows,
macOS, and Linux.

[![CI](https://github.com/4mritGiri/aujar/actions/workflows/ci.yml/badge.svg)](https://github.com/4mritGiri/aujar/actions/workflows/ci.yml)
[![License: Apache-2.0](https://img.shields.io/badge/license-Apache--2.0-blue.svg)](LICENSE)
![MSRV](https://img.shields.io/badge/rust-1.85.1%2B-orange.svg)

> **Status: early development (v0.1.x).** The platform foundation, batch rename, and portable
> image resize engine are functional. See the [feature matrix](docs/FEATURE_MATRIX.md) for
> desktop-specific status.

Run `aujar platform` to see the support level for every planned PowerToys-style utility on the
current platform. `available` is ready to use; `partial` has a backend with documented limits;
`planned` is not advertised as working.

## About the name

*Aujar* (औजार) means "tool" in Nepali and Hindi, a nod to what the project is: a toolkit of
small, sharp desktop utilities.

## Install

See [docs/PACKAGING.md](docs/PACKAGING.md): `.deb`, `.rpm`, tarball and PKGBUILD, or
`scripts/install-local.sh` to build and install for your user. Then:

```bash
systemctl --user enable --now aujar
```

Something not working? Run `aujar doctor` and see [docs/TROUBLESHOOTING.md](docs/TROUBLESHOOTING.md).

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
| [Android](docs/ANDROID.md) | Pair a phone for wireless debugging with a QR code or pairing code and connect adb over Wi-Fi |
| [NexDesk](docs/NEXDESK.md) | Opening the NexDesk remote-access suite from Aujar (git submodule, separate process) |
| [Roadmap](docs/ROADMAP.md) | Milestones |
| [Threat model](docs/THREAT_MODEL.md) | Security assumptions |
| [Packaging](docs/PACKAGING.md) | Distro packaging plans |
| [Contributing](CONTRIBUTING.md) · [Governance](GOVERNANCE.md) · [Security](SECURITY.md) · [Code of Conduct](CODE_OF_CONDUCT.md) | Project policies |

## v0.1.1

This release hardens the foundation and introduces a real, safe rename engine with:

- plan/preview before mutation
- explicit `--apply`
- literal and regex replacement
- collision detection
- duplicate target detection
- missing-file detection
- unchanged-name detection
- safe two-phase filesystem execution
- unit tests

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
