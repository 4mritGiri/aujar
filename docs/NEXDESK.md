# NexDesk integration

[NexDesk](https://github.com/4mritGiri/nexdesk) is a separate Rust remote-access suite: an RDP
client built on IronRDP, a GPUI connection manager, an isolated RDP engine process
(`nexdesk-rdp`), a password vault and a native remote-control stack. Aujar integrates it as a
**separate program**, not as linked code.

## What Aujar does

`modules/nexdesk` (`aujar-nexdesk`) is a normal runtime module (`aujar modules` lists it). It:

- finds the `nexdesk` executable;
- starts the NexDesk manager on request, as a detached process in its own process group (stopping
  the daemon never closes your remote sessions);
- reports whether NexDesk is installed and whether the manager Aujar started is still running.

It does **not** read NexDesk's profiles, vault or settings, and no password, key or connection
detail ever crosses Aujar's IPC socket.

```bash
aujar nexdesk status     # installed? where? running?
aujar nexdesk open       # open the manager (nothing new if Aujar already opened one)
```

## Settings page

Settings -> _NexDesk_ shows whether NexDesk is installed (and where from), whether the manager Aujar
started is open, an **Open NexDesk** button, and the switch for `rdp <name>` in the launcher. The
status comes from the daemon and refreshes every two seconds while the page is open.

## Starting a saved connection from the launcher

Type `rdp` (or `nexdesk`) in the launcher to list your saved NexDesk connections, or `rdp office`
to filter them. Enter runs `nexdesk --connect "<name>"`: NexDesk selects that connection and shows
**its own** password prompt (or connects straight away when its vault is unlocked and holds the
password). If the NexDesk manager is already open, it is asked to do this over its local socket
instead of starting a second copy.

- Aujar reads only the file names in `~/.config/nexdesk/connections/` (`$XDG_CONFIG_HOME` is
  honoured) and the address and user inside each `.rdp` file, for the result's subtitle. It never
  opens NexDesk's vault, and no password passes through Aujar or its IPC socket.
- Only a name that exists as a saved connection can be started; the launcher refuses anything
  else, including names that look like paths or options.
- Switch it off on the _NexDesk_ settings page, under Settings -> Search plugins -> _NexDesk
  connections_, or with `nexdesk = false` in `[plugins]`.
- Needs a NexDesk that understands `--connect` (it was added together with this feature). An older
  `nexdesk` ignores the argument and just opens the manager.

## Why a separate process

- NexDesk's security model depends on its own boundary: the RDP engine runs in `nexdesk-rdp`,
  passwords reach it through `NEXDESK_PASSWORD`, and the vault is its own file. Embedding it in
  the Aujar daemon would weaken that.
- [THREAT_MODEL](THREAT_MODEL.md) rules out in-process native plugins.
- Both projects use GPUI and tokio, but with different pins, patched IronRDP (`vendor/`) and
  feature sets. Folding NexDesk into Aujar's workspace would tangle those graphs further
  ([ADR 0002](adr/0002-ui-framework-gpui.md)).

## Where the executable is looked for

1. `$AUJAR_NEXDESK_BIN`, if set. If it is set but is not an executable file, NexDesk is reported
   as not installed (a wrong override is never silently replaced).
2. Next to the running `aujar` binary (how packages install it).
3. `PATH`.

`nexdesk` and `nexdesk-rdp` must be installed **together**: the manager looks for the engine beside
its own executable.

## Source layout: git submodule

NexDesk's source is a git submodule at `integrations/nexdesk`, excluded from Aujar's Cargo workspace
(`exclude` in the root `Cargo.toml`). Aujar's CI never needs it.

```bash
scripts/add-nexdesk-submodule.sh v0.2.0   # once: add and pin a tag or commit
git commit -m "chore: add nexdesk submodule"

git clone --recurse-submodules <aujar-url>   # new clones
git submodule update --init                  # existing clones

scripts/build-nexdesk.sh --install           # build in its own workspace, install beside aujar
```

NexDesk needs its own system libraries (Vulkan, xkbcommon, PipeWire, ...); see its README.
Bump the pinned revision deliberately, in its own commit.

## Policy and capabilities

The module declares `execute_command` and `network`.

| Request                | Capability        |
| ---------------------- | ----------------- |
| `aujar nexdesk status` | none              |
| `aujar nexdesk open`   | `execute_command` |

Denying `execute_command` in `/etc/aujar/policy.toml` stops Aujar from opening NexDesk
(see [POLICY](POLICY.md)). It cannot stop a user from starting NexDesk themselves. The module does
not itself open sockets; `network` is declared because the program it starts does.

## Not done yet

- Saved connections are read from the Linux location (`~/.config/nexdesk/connections`); the
  macOS and Windows locations NexDesk uses are not looked at.
- The Aujar daemon runs as a user service: the NexDesk manager inherits its environment, so
  `DISPLAY` / `WAYLAND_DISPLAY` must be available to it (as for any application launched from the
  launcher).

## Packaging, CI and releases

NexDesk keeps its own packaging (`integrations/nexdesk/packaging/`: a `.deb` builder, a desktop
entry, an icon) and its own CI and release workflows. Aujar reuses them instead of copying them.

- **Packages.** The `.deb` of Aujar _suggests_ `nexdesk` (the name of NexDesk's own `.deb`), plus
  `ffmpegthumbnailer`, `poppler-utils`, `libgsf-bin` and `gnome-control-center` for video, PDF and
  document previews and the settings pages; the Arch `PKGBUILD` lists the same as `optdepends`.
  Nothing is pulled in unless you ask for it.
- **Releases.** Each Aujar release builds the NexDesk commit that the submodule pins, on `x86_64`
  and `aarch64`, with NexDesk's `packaging/make-deb.sh`, and attaches `nexdesk_<version>_<arch>.deb`
  and `nexdesk-<version>-linux-<arch>.tar.gz` (the two programs, the desktop entry, the icon and the
  licences). NexDesk's version is its own, so these files carry it, not Aujar's.
- **Building it yourself.** `scripts/build-nexdesk.sh` builds it; `--install` copies it to
  `~/.local/bin`, `--deb` also writes NexDesk's `.deb` to `./dist`.
- **CI** (`.github/workflows/nexdesk.yml`, run when anything NexDesk-related changes). It checks
  that the submodule is registered and at the recorded commit, and that this commit has been pushed
  to a NexDesk branch (an unpushed pin breaks everyone's clone). It builds the pinned NexDesk, checks
  that `nexdesk --help` knows `--connect` and that unknown options are refused, runs NexDesk's tests
  that need no display, then starts an Aujar daemon with `AUJAR_NEXDESK_BIN` pointing at the build and
  checks `aujar nexdesk status` and `aujar modules`. It also runs `shellcheck` on the two scripts.
- **Updating the pin.** Dependabot opens a weekly pull request when NexDesk has new commits
  (`gitsubmodule` in `.github/dependabot.yml`); the CI above runs on it. By hand:
  `git -C integrations/nexdesk fetch && git -C integrations/nexdesk checkout <tag-or-commit>`,
  then commit the changed `integrations/nexdesk`.
