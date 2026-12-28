# Feature Matrix

Aujar is a productivity toolkit for Linux, Windows and macOS, inspired by the utilities
Windows users get from Microsoft PowerToys. It is an independent project and is not affiliated with Microsoft.

**Legend**

| Symbol | Meaning |
|---|---|
| ✅ | Implemented and tested |
| 🚧 | Partially implemented / stub exists |
| 📅 | Planned (see [ROADMAP](ROADMAP.md)) |
| ⚠️ | Possible only with a compositor-specific backend or extension |
| ❌ | Not possible with current Linux protocols |
| — | Not applicable |

Status reflects the repository at **v0.2.1**. Linux has no single API for windows, hotkeys
or screen capture, so each feature lists its backend per session type; Windows and macOS have
their own section, [Windows and macOS](#windows-and-macos). Run `aujar platform` for
the current target's machine-readable feature support report.

## 1. Platform

| Capability | Crate | Status | Notes |
|---|---|---|---|
| Module runtime (lifecycle, registry, API versioning) | `aujar-runtime` | ✅ | Only `core` module registered so far |
| Capability model | `aujar-runtime` / `aujar-ipc` | 🚧 | Each request maps to a capability; admin policy can deny capabilities ([POLICY](POLICY.md)). Per-client grants 📅 |
| Versioned Unix-socket IPC | `aujar-ipc` | ✅ | JSON line protocol v1 with a supported version range and a `Version` request ([IPC](IPC.md#versioning)); 64 KB request cap |
| Daemon (graceful shutdown, 0600 socket) | `aujar-daemon` | ✅ | SIGTERM + Ctrl-C. Windows: a per-user named pipe that refuses remote clients, stopped by logoff/shutdown |
| IPC peer authentication (peer-uid check) | `aujar-daemon` | ✅ | Per-client capability grants 📅 |
| Typed configuration (TOML) | `aujar-config` | 🚧 | Load only; no hot-reload/validation |
| X11 / Wayland session detection | `aujar-platform` | ✅ | Env-based |
| Compositor detection (GNOME/KDE/Sway/Hyprland) | `aujar-platform` | 📅 | v0.3 |
| Persistent state | `aujar-daemon` | 📅 | |
| Event bus | `aujar-runtime` | 📅 | |
| Plugin manifests / extension SDK | `aujar-plugin` | 🚧 | Manifest type only |
| Enterprise policy (`/etc/aujar/policy.toml`) | `aujar-config` | ✅ | Denied capabilities, fail-closed; module lockdown 📅 |
| Telemetry | — | — | None, by design |

## 2. Modules

| Module | PowerToys analogue | Crate | Status | X11 | Wayland: Sway / Hyprland | Wayland: KDE | Wayland: GNOME | Backend |
|---|---|---|---|---|---|---|---|---|
| Launcher engine | PowerToys Run | `modules/launcher` | ✅ apps, files, `PATH` commands, `>` shell (opt-in), system, calculator, units and online lookups; ranking; IPC `Search` and `Execute` (indexed results only); GPUI UI | ✅ | ✅ | ✅ | ✅ | Session-independent; files, commands, terminal apps ✅ |
| Batch Rename | PowerRename | `modules/rename` | ✅ engine + CLI | ✅ | ✅ | ✅ | ✅ | Pure filesystem; GUI/file-manager integration 📅 |
| Window switching (launcher `< name`) | — | `modules/launcher` | 🚧 list + focus via per-session backends; untested on real desktops ([LOOKUPS_AND_WINDOWS](LOOKUPS_AND_WINDOWS.md)) | ✅ (`wmctrl`) | ✅ (`swaymsg` / `hyprctl`) | 📅 | ✅ (Aujar Shell extension) | |
| Dictionary, weather, stocks, sports (launcher) | Spotlight | `modules/launcher` | ✅ on-demand lookups, tested against sample data; live services need internet | ✅ | ✅ | ✅ | ✅ | `curl` + public APIs ([LOOKUPS_AND_WINDOWS](LOOKUPS_AND_WINDOWS.md)) |
| Window management | — | `modules/window` | 🚧 trait only | 📅 (EWMH / `x11rb`) | 📅 compositor IPC; list/activate only on generic wlroots | 📅 (KWin scripting, DBus) | ⚠️ (GNOME Shell extension) | |
| Zones (FancyZones) | FancyZones | `modules/zones` | 🚧 grid math | 📅 | 📅 (Sway/Hyprland IPC) | 📅 (KWin script) | ⚠️ (extension) | Depends on Window management |
| Workspace manager | Workspaces | `modules/workspace` | 🚧 stub (not in workspace) | 📅 | 📅 | 📅 | ⚠️ | Save/restore app layouts |
| Always on top | Always On Top | `modules/window` | 📅 | 📅 (`_NET_WM_STATE_ABOVE`) | ⚠️ (Hyprland pin / Sway sticky) | 📅 (KWin) | ⚠️ (extension) | ❌ on generic Wayland |
| Clipboard history | Advanced Paste / Win+V | `modules/clipboard` | 🚧 in-memory store | 📅 | 📅 (`wlr-data-control`) | 📅 (`ext-data-control`) | ⚠️ (no data-control; needs extension) | Sensitive-app exclusion planned |
| Color picker | Color Picker | `modules/color`, `apps/aujar-ui` | 🚧 Desktop color picker (portal) plus a PowerToys-style editor: history, shade bar, fine-tuning, copy per format, export; PowerToys format tokens | 🚧 (portal) | 🚧 (portal) | 🚧 (portal) | 🚧 (portal) | `xdg-desktop-portal` Screenshot |
| Screen ruler | Screen Ruler | `apps/aujar-ui` (`ruler.rs`) | 🚧 frozen on a capture: edge spacing (both, across, up-down) and drag-a-box bounds; click copies | 🚧 | 🚧 | 🚧 | 🚧 | Uses the same capture as Aujar Snip; Windows and macOS too |
| Global hotkeys | (all modules) | `aujar-hotkeys` | 🚧 native portal route fails on GNOME 50 (app id required); `aujar shortcut install` (GNOME) and manual binding work ([HOTKEYS](HOTKEYS.md)) | 📅 (XGrabKey) | 📅 (portal GlobalShortcuts) | 📅 (portal) | 📅 (portal) | |
| Quick preview | Peek | — | 📅 | 📅 | 📅 | 📅 | 📅 | |
| Image utilities | Image Resizer | `modules/image-resizer` | ✅ CLI resize engine | ✅ | ✅ | ✅ | ✅ | Pure Rust; also build-checked on macOS and Windows |
| Backup | — | `modules/backup` | ✅ CLI + cron scheduling | ✅ | ✅ | ✅ | ✅ | PostgreSQL / MySQL / SQLite / folders, local or over SSH, GnuPG, retention; cron on Linux/macOS (Windows: Task Scheduler 📅). See [BACKUP](BACKUP.md) |
| Keyboard remapping | Keyboard Manager | — | ⚠️ | ⚠️ (evdev/uinput, needs privileges) | ⚠️ | ⚠️ | ⚠️ | Privileged helper; design under review |
| Mouse Without Borders (Linux, macOS, Windows) | Mouse Without Borders | `modules/mouse-borders` | ✅ engine, encrypted protocol, CLI, system service, 120+ tests; evdev/uinput/X11 backends compile-checked and smoke-tested with two real daemons, not yet on physical hardware. Layout editor in Settings (drag-and-drop 📅) ([MOUSE_BORDERS](MOUSE_BORDERS.md)) | ✅ edges + shortcuts | ⚠️ shortcuts only: no pointer position on Wayland | ⚠️ shortcuts only | ⚠️ shortcuts only | evdev capture, uinput injection, X11 pointer; InputCapture portal 📅 |
| NexDesk (open the remote-access manager) | — | `modules/nexdesk` | ✅ `aujar nexdesk open` / `status`; saved-connection search and a settings page 📅 ([NEXDESK](NEXDESK.md)) | ✅ | ✅ | ✅ | ✅ | process launch only, no desktop backend |
| Android wireless debugging (pair and connect adb over Wi-Fi) | — | `modules/adb` | ✅ `aujar adb pair` (QR code or `--code`), `connect`, `disconnect`, `status`; Settings page with the QR code and the devices; tested against a stand-in adb, not yet with a real phone ([ANDROID](ANDROID.md)) | ✅ | ✅ | ✅ | ✅ | runs the user's `adb` (platform-tools), mDNS discovery |
| Mouse utilities (find my mouse, highlighter) | Mouse Utilities | — | 📅 | ❌ generic / ⚠️ per compositor | ⚠️ | ⚠️ | ⚠️ | |
| Snipping tool (Aujar Snip) | Snipping Tool | `apps/aujar-ui` (`snip.rs`), `modules/text-extractor` (capture) | 🚧 `aujar snip`: frozen full-screen overlay, drag/resize/nudge, magnifier with color, size; copy picture, copy text (OCR), save PNG; GNOME shortcut; tested with stand-in tools and unit tests ([SNIP](SNIP.md)) | 🚧 (`maim`/`scrot`, portal) | 🚧 (`grim`) | 🚧 (portal) | 🚧 (portal, non-interactive) | Whole-screen capture, then the UI's own overlay |
| Text extractor (OCR) | Text Extractor | `modules/text-extractor` | 🚧 `aujar text`: select an area, Tesseract OCR, clipboard; `--file`; GNOME shortcut; tested with stand-in tools, not yet on real desktops; Settings page ([TEXT_EXTRACTOR](TEXT_EXTRACTOR.md)) | 🚧 (`maim`/`scrot`, portal) | 🚧 (`grim` + `slurp`) | 🚧 (portal) | 🚧 (portal) | Tesseract (external), desktop area selection |
| Awake (inhibit sleep) | Awake | `modules/awake` | ✅ `aujar awake on/off/for/status`, Settings page, remembered across restarts, timed modes | 📅 | ✅ (portal Inhibit) | 📅 | 📅 | `xdg-desktop-portal` Inhibit |

## 3. Front-ends

| Front-end | Status | Notes |
|---|---|---|
| CLI (`aujar`) | ✅ | `ping`, `health`, `windows`, `modules`, `search`, `run`, `launcher`, `events`, `color`, `text`, `snip`, `doctor`, `shortcut`, `rename`, `daemon`, `autostart` |
| Settings app | 📅 | v0.4+; GPUI (proposed, [ADR 0002](adr/0002-ui-framework-gpui.md)) |
| Launcher UI | 🚧 spike in `apps/aujar-ui` (official `gpui` 0.3.0 from crates.io): window + daemon events, search field with selection, undo and IME (composed text), launch; cross-desktop checklist still open | See [UI_SPIKE](UI_SPIKE.md), [UI_UX](UI_UX.md) |
| Notes on phones | ✅ `apps/aujar-phone`: one page (wasm), online and as an Android app without Gradle (`just android`), which syncs in the background with `apps/aujar-phone-link`; not yet tried on many phones | [Guide](NOTES_AND_VAULT.md#notes-on-your-phone) |
| Tray / status indicator | 📅 | StatusNotifierItem |
| IPC event stream (daemon → UI) | ✅ | `Subscribe`, `Launcher` show/hide/toggle, `Shutdown`; see [IPC](IPC.md) |
| GPU renderer selection / software fallback | 📅 | Part of the UI spike |

## 4. Distribution & Quality

| Area | Status | Notes |
|---|---|---|
| CI: fmt, clippy, tests (Ubuntu / Fedora / Arch), MSRV 1.85.1, `cargo-deny` | ✅ configured | See `.github/workflows/ci.yml` |
| Release tarball + checksums on tag | ✅ configured | `.github/workflows/release.yml` |
| systemd user unit, `.desktop` entry | ✅ | `packaging/` |
| `.deb`, `.rpm`, tarball, Arch PKGBUILD | ✅ configured (CI builds them; unverified until the first run) | See [PACKAGING](PACKAGING.md) |
| Windows installer (`Setup.exe`, Inno Setup) | ✅ configured | Per-user install, Start Menu, `PATH`, login (Run key), Settings > Apps uninstall. CI installs, checks and uninstalls it on every push; unsigned (SmartScreen warns) |
| macOS `Aujar.dmg` (x86_64, Apple silicon) | ✅ configured | Built by `packaging/macos/make-app.sh` on every push; ad-hoc signed, not notarised (one "Open Anyway"); login via LaunchAgent |
| Automatic setup and diagnosis (`aujar setup`) | ✅ | Run by the Linux packages for logged-in people and at every login, and by the app when it opens on every platform; the launcher shows what is left |
| Flatpak, AppImage, Nix | 📅 | Need the UI first |
| Signed releases / SBOM / provenance | 📅 | v1.0 |
| Integration tests (daemon + CLI) | 📅 | Only unit tests today (rename) |
| Fuzzing (IPC parser, rename planner) | 📅 | |
| Security review | 📅 | v1.0 |

## Windows and macOS

The same daemon and launcher as on Linux. Each backend below is built and unit-tested on the
Windows and macOS CI runners but has **not yet run on a real machine**, hence 🚧.

| Feature | Windows | macOS |
|---|---|---|
| Daemon and IPC | 🚧 named pipe `\\.\pipe\aujar-<user>` | 🚧 Unix socket in `$TMPDIR` |
| Start at login (`aujar autostart`) | 🚧 `HKCU\…\Run` | 🚧 LaunchAgent |
| Applications | 🚧 Start Menu shortcuts, icons via PowerShell | 🚧 `.app` bundles, App Store category, icons via `sips` |
| System actions (lock, sleep, restart, dark mode, settings) | 🚧 `rundll32`, `shutdown`, registry | 🚧 `pmset`, System Events |
| Global shortcuts | 🚧 `RegisterHotKey` | 🚧 Quartz event tap (needs Accessibility) |
| Window switching (`< name`) | 🚧 EnumWindows + SwitchToThisWindow | 🚧 CGWindowList + NSRunningApplication |
| Clipboard history | 🚧 sequence number; skips content apps mark as secret | 🚧 `changeCount`; skips concealed/transient types |
| Awake | 🚧 `SetThreadExecutionState` | 🚧 `caffeinate` |
| Aujar Snip, Text Extractor (native OCR) | 🚧 Windows.Media.Ocr | 🚧 Vision (needs Screen Recording) |
| Colour picker | 🚧 through the Snip overlay | 🚧 through the Snip overlay |
| Network locations (SMB) | 🚧 UNC paths, `net use` | 🚧 Finder mount, `/Volumes` |
| Mouse Borders | 🚧 | 🚧 |
| Window tiling (FancyZones), tray icon | 📅 | 📅 |

## Supported environments (target)

| Environment | Tier | Notes |
|---|---|---|
| X11 (any DE) | 1 | Full feature set |
| KDE Plasma 6 (Wayland) | 1 | Via KWin scripting + portals |
| Sway, Hyprland (Wayland) | 2 | Via compositor IPC |
| GNOME (Wayland) | 2 | Portals + optional Shell extension; some features ❌ |
| Other wlroots compositors | 3 | Subset (list/activate windows, clipboard, portals) |

Tier 1 = release-blocking tests. Tier 2 = best-effort tests. Tier 3 = community maintained.

_Update this file in the same PR that changes a feature's status._
