# Packaging and Installation

Aujar ships two deliverables:

- Aujar itself: the `aujar` CLI + daemon and the `aujar-ui` launcher, for Linux, Windows and
  macOS.
- `aujar-mwb`, the Mouse Borders agent on its own, for Linux, macOS, and Windows.

The Linux desktop package installs:

| File | Destination |
|---|---|
| `aujar` binary | `/usr/bin/aujar` |
| `packaging/systemd/aujar.service` | `/usr/lib/systemd/user/aujar.service` |
| `packaging/desktop/dev.aujar.Aujar.desktop` | `/usr/share/applications/dev.aujar.Aujar.desktop` (file name must equal the portal app id, see [HOTKEYS](HOTKEYS.md)) |
| `config/policy.example.toml` | `/usr/share/doc/aujar/policy.example.toml` |
| `LICENSE` | `/usr/share/licenses/aujar/` (or `/usr/share/doc/aujar/`) |

NexDesk (optional) is built and packaged by its own scripts from `integrations/nexdesk`; install
`nexdesk` and `nexdesk-rdp` together, beside `aujar`, so `aujar nexdesk open` finds them. Each Aujar
release also carries the pinned NexDesk as a `.deb` and a `.tar.gz` (`nexdesk-<version>-linux-<arch>`).
The Aujar packages only *suggest* it, together with the tools for previews and settings pages
(`ffmpegthumbnailer`, `poppler`, `libgsf`, `gnome-control-center`); see [NEXDESK](NEXDESK.md).

The GPUI launcher UI (`apps/aujar-ui`, the `aujar-ui` program) ships in the `.deb`, the `.rpm`, and the Windows and macOS archives (the Linux tarball has the CLI and daemon only).

## Installing

Nothing to run after installing. Each package:

- starts Aujar, and runs `aujar setup --auto`, for every person logged in to a graphical
  session now (`/usr/lib/aujar/aujar-sessions`, inside each person's systemd user manager);
- installs `/etc/xdg/autostart/aujar-setup.desktop`, which does the same for everyone at
  login, on every desktop. With systemd it enables the user units; without, it starts
  `aujar daemon` and `aujar-ui` itself;
- restarts the running Aujar on an upgrade, and stops it on removal.

`aujar setup --auto` checks and fixes what Aujar needs for that person: starting at login
(unless `aujar autostart disable`), the daemon and launcher running, and on GNOME the Shell
extension, the clipboard and colour picker shortcuts and the screenshot permission (once per
version, so removing one afterwards is respected). It saves a report (`setup.json` in the
state folder) that the launcher shows when something is left for the person. `aujar setup`
prints the same checks.

Windows (`Setup.exe`, Inno Setup) and macOS (`Aujar.app` in a disk image) do the same: the
app runs `aujar setup --auto` when it opens.

| Distro family | Command |
|---|---|
| Debian, Ubuntu, Mint, Pop!_OS | `sudo apt install ./aujar_<version>_<arch>.deb` |
| Fedora, RHEL-likes | `sudo dnf install ./aujar-<version>.<arch>.rpm` |
| openSUSE | `sudo zypper install ./aujar-<version>.<arch>.rpm` |
| Arch, Manjaro | build `packaging/arch/PKGBUILD` with `makepkg -si` (AUR package planned) |
| Any distro (tarball) | extract, then run `./install-local.sh` for a per-user install |
| From source | `scripts/install-local.sh` (builds and installs under `~/.local`); undo with `scripts/uninstall-local.sh` |

Release assets and `SHA256SUMS` are attached to each GitHub release:

| Deliverable | Linux | macOS | Windows |
|---|---|---|---|
| Aujar desktop (`aujar`, `aujar-ui`) | `.deb`, `.rpm`, `.tar.gz` (`x86_64`, `aarch64`) | `Aujar.app` in a `.dmg` (Intel, Apple Silicon) | `-setup.exe` installer (`x86_64`) |
| NexDesk, pinned (`nexdesk`, `nexdesk-rdp`) | `.deb`, `.tar.gz` (`x86_64`, `aarch64`) | — | — |
| Mouse Borders (`aujar-mwb`) | `.tar.gz` (`x86_64`, `aarch64`) | `.tar.gz` (Intel, Apple Silicon) | `.zip` (`x86_64`) |

On Windows and macOS there is no service manager: the launcher UI is what starts, and it
starts the `aujar daemon` beside it. `aujar autostart enable` opens the UI at login (a Run key
value on Windows, a LaunchAgent on macOS). Each archive has its install notes:
[`packaging/windows/README.md`](../packaging/windows/README.md),
[`packaging/macos/README.md`](../packaging/macos/README.md), and for Mouse Borders on its own
[`packaging/mwb/README.md`](../packaging/mwb/README.md).

## Building packages yourself

```bash
cargo install cargo-deb cargo-generate-rpm --locked
just packages            # or: just deb / just rpm
# outputs: target/debian/*.deb and target/generate-rpm/*.rpm
```

Metadata lives in `apps/aujar-launcher/Cargo.toml` (`[package.metadata.deb]` and
`[package.metadata.generate-rpm]`).

## Automation

- Every PR builds the `.deb` and `.rpm`, lists their contents, and installs the `.deb` on Ubuntu
  (`.github/workflows/ci.yml`, job `package`). The `aujar-ui` job also builds the `.dmg` on
  macOS, and on Windows builds `Setup.exe`, installs Aujar silently, runs `aujar setup` on it
  and uninstalls it.
- Releases are cut by the Release workflow (`.github/workflows/release.yml`), never by hand. It
  builds the Linux desktop packages, the Windows installer and the macOS disk images, native Mouse Borders
  archives for all three, and checksums, and publishes a GitHub release. Until v1.0 each release is marked as a
  pre-release, and its notes are the version's section of `CHANGELOG.md`.

### Releasing

1. Write what changed under `## [Unreleased]` in `CHANGELOG.md` as you go, and push. The
   version in `Cargo.toml` stays at the last release; nobody bumps it by hand.
2. When CI has passed on master, run `just publish minor` (or `patch`, `major`), or use
   Actions > Release > Run workflow. The `prepare` job (`scripts/release.sh`):
   - refuses unless master's CI passed and the Unreleased section has entries;
   - works out the next version and writes it everywhere (`scripts/set-version.sh`: the
     workspace version every crate uses, Aujar's own dependency lines, `Cargo.lock`, the Arch
     `PKGBUILD`, the feature matrix);
   - renames `## [Unreleased]` to `## [X.Y.Z] - date` under a fresh empty `## [Unreleased]`;
   - commits `chore(release): vX.Y.Z`, tags `vX.Y.Z` and pushes both.
3. The build jobs check out that tag, and the pre-release is published with the packages.
   If a build fails after the tag was pushed, fix the cause on master and run
   `just publish-tag vX.Y.Z` (Run workflow with "tag" set): it builds that tag with the fixed
   workflow and publishes it, without a new version. Every job has a time limit, so a build
   machine GitHub no longer offers fails within the hour instead of holding the run for a day.

## Status

| Format | Status | Notes |
|---|---|---|
| `.deb` (x86_64, aarch64) | ✅ configured | `cargo-deb`; not yet verified on a published release |
| `.rpm` (x86_64, aarch64) | ✅ configured | `cargo-generate-rpm`; asset-path handling to be confirmed on the first CI run |
| Tarball + `SHA256SUMS` | ✅ configured | |
| Windows installer, `Setup.exe` (x86_64) | ✅ configured | `packaging/windows/aujar.iss` (Inno Setup); CI installs, checks and uninstalls it on every push; unsigned |
| macOS `Aujar.dmg` (x86_64, aarch64) | ✅ configured | `packaging/macos/make-app.sh`, run by CI on every push; ad-hoc signed, not notarised |
| Mouse Borders macOS archive (x86_64, aarch64) | ✅ configured | native GitHub macOS runners |
| Mouse Borders Windows archive (x86_64) | ✅ configured | native GitHub Windows runner |
| Arch `PKGBUILD` | ✅ provided | replace `sha256sums`; AUR submission 📅 |
| Flatpak | 📅 | needs the UI; daemon-to-host permissions to be designed |
| AppImage | 📅 | needs the UI |
| Nix flake | 📅 | |
| Signed releases, SBOM, provenance attestations | 📅 | v1.0 |

## Notes for packagers

- The systemd unit is a **user** unit started with the graphical session; it is not enabled
  automatically by packages. Consider a systemd user preset if your distro policy allows it.
- Replace the placeholder maintainer address in `Cargo.toml` before submitting to a distro archive.
- `Cargo.lock` must be committed; release builds use `--locked`.
