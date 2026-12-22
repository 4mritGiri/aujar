//! "Open in Terminal" (Ctrl+.): the system's terminal in a folder, or running `ssh` for an
//! `ssh://` / `sftp://` address. No library: the terminal that is installed, started the way it
//! expects (each Linux terminal has its own flag for the folder and for a command).

// The Linux table is compiled (and tested) everywhere, used on Linux.
#![cfg_attr(any(windows, target_os = "macos"), allow(dead_code))]

use std::path::Path;
use std::process::{Command, Stdio};

/// Where `ssh` connects: `user@host`, and the port when it is not 22.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SshTarget {
    pub user: Option<String>,
    pub host: String,
    pub port: Option<u16>,
}

impl SshTarget {
    /// `ssh`'s arguments: `[-p 2222] user@host`.
    pub fn args(&self) -> Vec<String> {
        let mut args = Vec::new();

        if let Some(port) = self.port {
            args.push("-p".to_owned());
            args.push(port.to_string());
        }

        args.push(match &self.user {
            Some(user) => format!("{user}@{}", self.host),
            None => self.host.clone(),
        });

        args
    }

    /// `ssh://user@host:port` (macOS's Terminal opens these itself).
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    pub fn url(&self) -> String {
        let user = self
            .user
            .as_deref()
            .map(|user| format!("{user}@"))
            .unwrap_or_default();
        let port = self.port.map(|port| format!(":{port}")).unwrap_or_default();

        format!("ssh://{user}{}{port}", self.host)
    }
}

/// A user or host name that cannot become an option or anything a shell would act on.
fn safe(text: &str, extra: &[char]) -> bool {
    !text.is_empty()
        && text.len() <= 253
        && !text.starts_with('-')
        && text.chars().all(|c| {
            c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-') || extra.contains(&c)
        })
}

/// The ssh target of `ssh://[user@]host[:port][/path]` or `sftp://…`; `None` for other
/// addresses or for anything that does not look like a plain user and host.
pub fn ssh_target(address: &str) -> Option<SshTarget> {
    let (scheme, rest) = address.split_once("://")?;

    if !matches!(scheme.to_ascii_lowercase().as_str(), "ssh" | "sftp") {
        return None;
    }

    let authority = rest.split('/').next()?;
    let (user, host_port) = match authority.rsplit_once('@') {
        Some((user, host)) => (Some(user), host),
        None => (None, authority),
    };
    // `user;fingerprint=…` (the URI form) keeps only the user.
    let user = user.map(|user| user.split(';').next().unwrap_or(user));

    let (host, port) = if let Some(inner) = host_port.strip_prefix('[') {
        // [::1]:2222
        let (host, after) = inner.split_once(']')?;
        let port = after.strip_prefix(':');

        (host, port)
    } else {
        match host_port.rsplit_once(':') {
            Some((host, port)) => (host, Some(port)),
            None => (host_port, None),
        }
    };

    let port = match port {
        Some(port) => Some(port.parse::<u16>().ok().filter(|port| *port > 0)?),
        None => None,
    }
    .filter(|port| *port != 22);

    if !safe(host, &[':', '%']) || user.is_some_and(|user| !safe(user, &[])) {
        return None;
    }

    Some(SshTarget {
        user: user.map(str::to_owned),
        host: host.to_owned(),
        port,
    })
}

// ---- Linux: the terminals and how each takes a folder and a command -----------------------

/// How a terminal is told which folder to start in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Dir {
    /// `--flag=<dir>`.
    Joined(&'static str),
    /// `<flag> <dir>`.
    Pair(&'static str),
    /// It starts where it is started (its working directory).
    Inherit,
}

/// A terminal: its program, words before the folder, the folder, and what comes before a
/// command to run (`None`: the command words follow directly).
struct Terminal {
    program: &'static str,
    first: &'static [&'static str],
    dir: Dir,
    exec: Option<&'static str>,
}

const fn term(
    program: &'static str,
    first: &'static [&'static str],
    dir: Dir,
    exec: Option<&'static str>,
) -> Terminal {
    Terminal {
        program,
        first,
        dir,
        exec,
    }
}

/// In order of preference; the desktop's own terminal is moved to the front.
const TERMINALS: &[Terminal] = &[
    term("ptyxis", &["--new-window"], Dir::Pair("-d"), Some("--")),
    term("kgx", &[], Dir::Joined("--working-directory"), Some("--")),
    term(
        "gnome-terminal",
        &[],
        Dir::Joined("--working-directory"),
        Some("--"),
    ),
    term("konsole", &[], Dir::Pair("--workdir"), Some("-e")),
    term(
        "xfce4-terminal",
        &[],
        Dir::Joined("--working-directory"),
        Some("-x"),
    ),
    term(
        "mate-terminal",
        &[],
        Dir::Joined("--working-directory"),
        Some("-x"),
    ),
    term(
        "terminator",
        &[],
        Dir::Joined("--working-directory"),
        Some("-x"),
    ),
    term("wezterm", &["start"], Dir::Pair("--cwd"), Some("--")),
    term("kitty", &[], Dir::Pair("--directory"), None),
    term(
        "alacritty",
        &[],
        Dir::Pair("--working-directory"),
        Some("-e"),
    ),
    term("foot", &[], Dir::Joined("--working-directory"), None),
    term("xdg-terminal-exec", &[], Dir::Inherit, None),
    term("x-terminal-emulator", &[], Dir::Inherit, Some("-e")),
    term("xterm", &[], Dir::Inherit, Some("-e")),
];

/// The desktop's own terminal for `XDG_CURRENT_DESKTOP`.
fn desktop_terminal(desktop: &str) -> Option<&'static str> {
    let desktop = desktop.to_ascii_lowercase();

    [
        ("kde", "konsole"),
        ("xfce", "xfce4-terminal"),
        ("mate", "mate-terminal"),
    ]
    .iter()
    .find(|(name, _)| desktop.contains(name))
    .map(|(_, program)| *program)
}

/// The words that start `terminal` in `dir`, running `run` when given.
fn linux_words(terminal: &Terminal, dir: &Path, run: Option<&[String]>) -> Vec<String> {
    let mut words: Vec<String> = terminal
        .first
        .iter()
        .map(|word| (*word).to_owned())
        .collect();

    match terminal.dir {
        Dir::Joined(flag) => words.push(format!("{flag}={}", dir.display())),
        Dir::Pair(flag) => {
            words.push(flag.to_owned());
            words.push(dir.display().to_string());
        }
        Dir::Inherit => {}
    }

    if let Some(run) = run {
        words.extend(terminal.exec.map(str::to_owned));
        words.extend(run.iter().cloned());
    }

    words
}

fn spawn(command: &mut Command) -> Result<(), String> {
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| error.to_string())?;

    // Reaped on a thread so no zombie is left behind.
    std::thread::spawn(move || {
        let _ = child.wait();
    });

    Ok(())
}

fn linux_open(dir: &Path, run: Option<&[String]>) -> Result<(), String> {
    // $TERMINAL first (the convention for "my terminal"), with `-e` for a command.
    if let Some(program) = std::env::var("TERMINAL")
        .ok()
        .filter(|program| !program.trim().is_empty())
    {
        let mut command = Command::new(program.trim());

        command.current_dir(dir);

        if let Some(run) = run {
            command.arg("-e").args(run);
        }

        if spawn(&mut command).is_ok() {
            return Ok(());
        }
    }

    let preferred = std::env::var("XDG_CURRENT_DESKTOP")
        .ok()
        .as_deref()
        .and_then(desktop_terminal);
    let ordered = preferred
        .and_then(|name| TERMINALS.iter().find(|terminal| terminal.program == name))
        .into_iter()
        .chain(
            TERMINALS
                .iter()
                .filter(|terminal| Some(terminal.program) != preferred),
        );

    for terminal in ordered {
        let Some(program) = aujar_backup::which(terminal.program) else {
            continue;
        };
        let mut command = Command::new(program);

        command
            .args(linux_words(terminal, dir, run))
            .current_dir(dir);

        if spawn(&mut command).is_ok() {
            return Ok(());
        }
    }

    Err(
        "No terminal found: install one (GNOME Console, Konsole, xterm, ...) or set $TERMINAL"
            .to_owned(),
    )
}

// ---- Windows and macOS ------------------------------------------------------------------

#[cfg(windows)]
fn new_console(command: &mut Command) -> &mut Command {
    use std::os::windows::process::CommandExt;

    const CREATE_NEW_CONSOLE: u32 = 0x0000_0010;

    command.creation_flags(CREATE_NEW_CONSOLE)
}

#[cfg(windows)]
fn windows_open(dir: &Path, run: Option<&[String]>) -> Result<(), String> {
    // Windows Terminal when it is there (`wt` is an app alias on the PATH). It reads `;` as
    // "next tab", so a folder with one in its name goes to PowerShell instead.
    if !dir.to_string_lossy().contains(';') {
        let mut terminal = Command::new("wt.exe");

        terminal.arg("-d").arg(dir);

        if let Some(run) = run {
            terminal.args(run);
        }

        if spawn(super::no_console(&mut terminal)).is_ok() {
            return Ok(());
        }
    }

    // Otherwise a console of its own: PowerShell in the folder, or `ssh` (its words are
    // checked: plain names, a port number).
    let mut console = match run {
        Some(run) => {
            let mut command = Command::new("cmd.exe");

            command.arg("/k").args(run);
            command
        }
        None => {
            let mut command = Command::new("powershell.exe");

            command.arg("-NoExit");
            command
        }
    };

    console.current_dir(dir);
    spawn(new_console(&mut console))
}

// ---- What the launcher calls ------------------------------------------------------------

/// The terminal in `dir`.
pub fn open_in(dir: &Path) -> Result<(), String> {
    if !dir.is_dir() {
        return Err(format!("{} is not a folder", dir.display()));
    }

    #[cfg(windows)]
    return windows_open(dir, None);

    #[cfg(target_os = "macos")]
    return spawn(Command::new("open").args(["-a", "Terminal"]).arg(dir));

    #[cfg(not(any(windows, target_os = "macos")))]
    return linux_open(dir, None);
}

/// A terminal running `ssh` to the server of `address` (`ssh://` or `sftp://`).
pub fn ssh(address: &str) -> Result<(), String> {
    let target = ssh_target(address)
        .ok_or_else(|| format!("{address} is not an ssh:// address Aujar can open"))?;

    // Terminal (or whatever is set to open ssh:// links) asks for the password.
    #[cfg(target_os = "macos")]
    return spawn(Command::new("open").arg(target.url()));

    #[cfg(not(target_os = "macos"))]
    {
        let home = aujar_config::platform::home_dir().unwrap_or_else(std::env::temp_dir);
        let mut run = vec!["ssh".to_owned()];

        run.extend(target.args());

        #[cfg(windows)]
        return windows_open(&home, Some(&run));

        #[cfg(not(windows))]
        return linux_open(&home, Some(&run));
    }
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ssh_addresses_become_ssh_arguments() {
        let target = ssh_target("ssh://pi@raspberrypi.local:2222/home/pi").unwrap();

        assert_eq!(target.args(), ["-p", "2222", "pi@raspberrypi.local"]);
        assert_eq!(target.url(), "ssh://pi@raspberrypi.local:2222");

        let plain = ssh_target("sftp://nas").unwrap();

        assert_eq!(plain.args(), ["nas"]);

        // Port 22 is ssh's own.
        assert_eq!(ssh_target("ssh://me@h:22").unwrap().args(), ["me@h"]);
        assert_eq!(ssh_target("ssh://[fe80::1]:2200").unwrap().host, "fe80::1");
    }

    #[test]
    fn nothing_odd_reaches_ssh() {
        assert!(ssh_target("smb://nas/share").is_none());
        assert!(ssh_target("ssh://-oProxyCommand=x").is_none());
        assert!(ssh_target("ssh://me@host&calc").is_none());
        assert!(ssh_target("ssh://-me@host").is_none());
        assert!(ssh_target("ssh://me@host:notaport").is_none());
        assert!(ssh_target("ssh://").is_none());
    }

    #[test]
    fn each_terminal_gets_its_own_flags() {
        let dir = Path::new("/home/u/My Docs");
        let find = |name: &str| TERMINALS.iter().find(|t| t.program == name).unwrap();
        let run = ["ssh".to_owned(), "pi".to_owned()];

        assert_eq!(
            linux_words(find("gnome-terminal"), dir, None),
            ["--working-directory=/home/u/My Docs"]
        );
        assert_eq!(
            linux_words(find("konsole"), dir, Some(&run)),
            ["--workdir", "/home/u/My Docs", "-e", "ssh", "pi"]
        );
        assert_eq!(
            linux_words(find("kitty"), dir, Some(&run)),
            ["--directory", "/home/u/My Docs", "ssh", "pi"]
        );
        assert_eq!(
            linux_words(find("xterm"), dir, Some(&run)),
            ["-e", "ssh", "pi"]
        );
    }

    #[test]
    fn the_desktop_terminal_comes_first() {
        assert_eq!(desktop_terminal("KDE"), Some("konsole"));
        assert_eq!(desktop_terminal("XFCE"), Some("xfce4-terminal"));
        assert_eq!(desktop_terminal("ubuntu:GNOME"), None);
    }
}

// endregion: --- Tests
