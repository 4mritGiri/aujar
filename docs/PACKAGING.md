# Packaging and Installation

Aujar ships two deliverables:

- `aujar`, the Linux desktop CLI + daemon.
- `aujar-mwb`, the Mouse Borders agent for Linux, macOS, and Windows.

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

The GPUI launcher UI (`apps/aujar-ui`) is still a spike and is **not** packaged yet.

## Installing

After installing any package, enable the per-user daemon and the launcher UI (no root
needed), and on GNOME the Shell extension (then log out and back in):

```bash
systemctl --user enable --now aujar.service aujar-ui.service
aujar gnome-extension install
```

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
| Aujar desktop (`aujar`) | `.deb`, `.rpm`, `.tar.gz` (`x86_64`, `aarch64`) | — | — |
| NexDesk, pinned (`nexdesk`, `nexdesk-rdp`) | `.deb`, `.tar.gz` (`x86_64`, `aarch64`) | — | — |
| Mouse Borders (`aujar-mwb`) | `.tar.gz` (`x86_64`, `aarch64`) | `.tar.gz` (Intel, Apple Silicon) | `.zip` (`x86_64`) |

The desktop launcher/daemon is intentionally Linux-only; macOS and Windows releases contain
the native Mouse Borders agent. See [`packaging/mwb/README.md`](../packaging/mwb/README.md)
inside each Mouse Borders archive for installation, autostart, and permissions.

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
  (`.github/workflows/ci.yml`, job `package`).
- Releases are cut by the Release workflow (`.github/workflows/release.yml`), never by hand. It
  builds native Linux, macOS, and Windows Mouse Borders archives, Linux desktop packages and
  checksums, and publishes a GitHub release. Until v1.0 each release is marked as a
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
