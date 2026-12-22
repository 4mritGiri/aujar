//! Network locations on Windows and macOS, where there is no gvfs: the system's own way of
//! reaching a file server.
//!
//! * Windows opens `\\server\share` paths itself (SMB, and WebDAV through its WebClient service:
//!   `\\server\DavWWWRoot\path`, `\\server@SSL\...` for https). A server that wants a password
//!   opens in Explorer, which asks for it. `net use` lists what is connected.
//! * macOS has Finder mount the address (`open -g smb://...`, with its Keychain and its own
//!   sign-in dialog); the share appears under `/Volumes`, which the launcher then browses. The
//!   mount table lists what is connected.
//!
//! The parsers are plain functions, tested on every platform.

use std::path::{Path, PathBuf};

use super::network::ConnectError;

/// The protocols this system can open by itself, as offered on the Network page.
pub fn offered() -> &'static [&'static str] {
    // ssh:// opens a terminal with `ssh` (OpenSSH comes with both systems).
    if cfg!(windows) {
        &["smb", "dav", "ssh"]
    } else {
        &["smb", "afp", "nfs", "ftp", "dav", "ssh"]
    }
}

/// `smb://[user@]nas[:445]/media/films` → `\\nas\media\films`; WebDAV through the WebClient
/// service. `None` for what Windows cannot open by itself.
pub fn unc_for(address: &str) -> Option<String> {
    let (scheme, rest) = address.split_once("://")?;
    let (authority, path) = rest.split_once('/').unwrap_or((rest, ""));
    let host = authority.rsplit('@').next()?;
    let host = host.split(':').next().filter(|host| !host.is_empty())?;
    let path = path.trim_matches('/').replace('/', "\\");

    let root = match scheme.to_ascii_lowercase().as_str() {
        "smb" => format!(r"\\{host}"),
        "dav" => format!(r"\\{host}\DavWWWRoot"),
        "davs" => format!(r"\\{host}@SSL\DavWWWRoot"),
        _ => return None,
    };

    Some(if path.is_empty() {
        root
    } else {
        format!(r"{root}\{path}")
    })
}

/// The remote paths in `net use` output (`OK  Z:  \\nas\media  Microsoft Windows Network`).
pub fn parse_net_use(output: &str) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = output
        .lines()
        .filter_map(|line| line.split_whitespace().find(|word| word.starts_with(r"\\")))
        .map(PathBuf::from)
        .collect();

    found.sort();
    found.dedup();
    found
}

/// `\\nas\media` → "media on nas"; `\\nas@SSL\DavWWWRoot\files` → "files on nas".
pub fn unc_label(path: &str) -> Option<String> {
    let rest = path.strip_prefix(r"\\")?;
    let mut parts = rest.split(['\\', '/']).filter(|part| !part.is_empty());
    let host = parts.next()?.split('@').next()?;
    let share = parts.find(|part| !part.eq_ignore_ascii_case("DavWWWRoot"));

    Some(match share {
        Some(share) => format!("{share} on {host}"),
        None => host.to_owned(),
    })
}

/// Whether `path` is a share's root (`\\nas\media`), the folder a connection opens.
pub fn is_unc_root(path: &str) -> bool {
    path.strip_prefix(r"\\").is_some_and(|rest| {
        let parts: Vec<&str> = rest
            .split(['\\', '/'])
            .filter(|part| !part.is_empty())
            .collect();

        parts.len() == 2 || (parts.len() == 3 && parts[1].eq_ignore_ascii_case("DavWWWRoot"))
    })
}

/// A network share in the macOS mount table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mounted {
    pub folder: PathBuf,
    /// "media on nas".
    pub label: String,
    /// `smb`, `afp`, `nfs`, `ftp`, `dav`.
    pub scheme: &'static str,
    /// Host and share, lower-cased, for finding an address's mount.
    pub host: String,
    pub share: String,
}

/// The network shares in `mount` output, e.g.
/// `//me@nas._smb._tcp.local/media on /Volumes/media (smbfs, nodev, nosuid, mounted by me)`.
pub fn parse_mount(output: &str) -> Vec<Mounted> {
    output
        .lines()
        .filter_map(|line| {
            let (source, rest) = line.split_once(" on ")?;
            let (folder, options) = rest.rsplit_once(" (")?;
            let kind = options.split([',', ')']).next()?.trim();
            let scheme = match kind {
                "smbfs" => "smb",
                "afpfs" => "afp",
                "nfs" => "nfs",
                "ftp" => "ftp",
                "webdav" => "dav",
                _ => return None,
            };

            // `//user@host/share`, `afp_x-host/vol`, `host:/export`, `https://host/path`.
            let source = source
                .split_once("://")
                .map_or(source, |(_, rest)| rest)
                .trim_start_matches('/');
            let (authority, share) = match source.split_once(":/") {
                Some((host, share)) if scheme == "nfs" => (host, share),
                _ => source.split_once('/').unwrap_or((source, "")),
            };
            let host = authority.rsplit('@').next().unwrap_or(authority);
            let host = host
                .split("._smb._tcp")
                .next()
                .unwrap_or(host)
                .trim_end_matches(".local")
                .to_owned();
            let share = share
                .trim_matches('/')
                .rsplit('/')
                .next()
                .unwrap_or("")
                .to_owned();

            Some(Mounted {
                folder: PathBuf::from(folder.trim()),
                label: if share.is_empty() {
                    host.clone()
                } else {
                    format!("{share} on {host}")
                },
                scheme,
                host: host.to_lowercase(),
                share: share.to_lowercase(),
            })
        })
        .collect()
}

/// The address as Finder takes it: WebDAV is `http(s)://` there.
pub fn finder_address(address: &str) -> String {
    match address.split_once("://") {
        Some(("dav", rest)) => format!("http://{rest}"),
        Some(("davs", rest)) => format!("https://{rest}"),
        _ => address.to_owned(),
    }
}

/// Host and last path part of an address, lower-cased (`smb://me@NAS/Media` → nas, media).
pub fn host_and_share(address: &str) -> (String, String) {
    let rest = address.split_once("://").map_or(address, |(_, rest)| rest);
    let (authority, path) = rest.split_once('/').unwrap_or((rest, ""));
    let host = authority.rsplit('@').next().unwrap_or(authority);
    let host = host.split(':').next().unwrap_or(host);
    let share = path.trim_matches('/').rsplit('/').next().unwrap_or("");

    (host.to_lowercase(), share.to_lowercase())
}

// ---- The system ---------------------------------------------------------------------------

/// What is connected now.
pub fn connected() -> Vec<PathBuf> {
    if cfg!(windows) {
        parse_net_use(&run("net", &["use"]))
    } else {
        mounted().into_iter().map(|mount| mount.folder).collect()
    }
}

/// macOS: the network shares mounted now (read at most every two seconds).
pub fn mounted() -> Vec<Mounted> {
    use std::sync::Mutex;
    use std::time::{Duration, Instant};

    static CACHE: Mutex<Option<(Instant, Vec<Mounted>)>> = Mutex::new(None);

    let mut cache = CACHE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());

    if let Some((at, mounts)) = cache.as_ref()
        && at.elapsed() < Duration::from_secs(2)
    {
        return mounts.clone();
    }

    let mounts = if cfg!(target_os = "macos") {
        parse_mount(&run("mount", &[]))
    } else {
        Vec::new()
    };

    *cache = Some((Instant::now(), mounts.clone()));
    mounts
}

/// "media on nas" for a connected folder.
pub fn location_label(folder: &Path) -> Option<String> {
    if cfg!(windows) {
        unc_label(&folder.to_string_lossy())
    } else {
        mounted()
            .into_iter()
            .find(|mount| mount.folder == folder)
            .map(|mount| mount.label)
    }
}

/// The protocol of a connected folder.
pub fn location_scheme(folder: &Path) -> Option<&'static str> {
    if cfg!(windows) {
        let path = folder.to_string_lossy();

        is_unc_root(&path).then(|| {
            if path.to_ascii_lowercase().contains("davwwwroot") {
                "dav"
            } else {
                "smb"
            }
        })
    } else {
        mounted()
            .into_iter()
            .find(|mount| mount.folder == folder)
            .map(|mount| mount.scheme)
    }
}

/// Whether `folder` is a connection's own folder.
pub fn is_location(folder: &Path) -> bool {
    if cfg!(windows) {
        is_unc_root(&folder.to_string_lossy())
    } else {
        mounted().iter().any(|mount| mount.folder == folder)
    }
}

/// Connect to `address`; the folder to browse.
pub fn connect(address: &str) -> Result<PathBuf, ConnectError> {
    if cfg!(windows) {
        connect_windows(address)
    } else {
        connect_macos(address)
    }
}

fn unsupported(address: &str) -> ConnectError {
    let scheme = address
        .split_once("://")
        .map_or(address, |(scheme, _)| scheme);

    ConnectError::Failed(format!(
        "this system cannot open {scheme}:// addresses by itself (it can: {})",
        offered()
            .iter()
            .map(|scheme| format!("{scheme}://"))
            .collect::<Vec<_>>()
            .join(", ")
    ))
}

fn connect_windows(address: &str) -> Result<PathBuf, ConnectError> {
    let unc = unc_for(address).ok_or_else(|| unsupported(address))?;
    let folder = PathBuf::from(&unc);
    let probe = folder.clone();
    let (sender, receiver) = std::sync::mpsc::channel();

    // Reaching a server can take long; it is given a minute.
    std::thread::spawn(move || {
        let _ = sender.send(std::fs::read_dir(&probe).map(|_| ()));
    });

    match receiver.recv_timeout(std::time::Duration::from_secs(60)) {
        Ok(Ok(())) => Ok(folder),
        Ok(Err(error)) => {
            // Access denied, wrong password, no credentials for the share.
            let sign_in = error.kind() == std::io::ErrorKind::PermissionDenied
                || matches!(error.raw_os_error(), Some(5 | 86 | 1219 | 1244 | 1326));

            Err(if sign_in {
                ConnectError::SignIn(error.to_string())
            } else {
                ConnectError::Failed(error.to_string())
            })
        }
        Err(_) => Err(ConnectError::Failed("the server did not answer".to_owned())),
    }
}

fn connect_macos(address: &str) -> Result<PathBuf, ConnectError> {
    let scheme = address.split_once("://").map_or("", |(scheme, _)| scheme);

    if !offered().contains(&scheme) && scheme != "davs" {
        return Err(unsupported(address));
    }

    let (host, share) = host_and_share(address);
    let find = || {
        mounted()
            .into_iter()
            .find(|mount| mount.host == host && (share.is_empty() || mount.share == share))
            .map(|mount| mount.folder)
    };

    if let Some(folder) = find() {
        return Ok(folder);
    }

    // Finder mounts it, asking for a password itself when the Keychain has none.
    std::process::Command::new("open")
        .args(["-g", &finder_address(address)])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map_err(|error| ConnectError::Failed(format!("could not ask Finder ({error})")))?;

    let started = std::time::Instant::now();

    while started.elapsed() < std::time::Duration::from_secs(90) {
        std::thread::sleep(std::time::Duration::from_millis(700));

        if let Some(folder) = find() {
            return Ok(folder);
        }
    }

    Err(ConnectError::Failed(
        "Finder did not connect (cancelled, or the address is wrong)".to_owned(),
    ))
}

/// Open the address in the file manager (Explorer, Finder), which asks for a password.
pub fn open(address: &str) {
    let (program, target) = if cfg!(windows) {
        (
            "explorer.exe",
            unc_for(address).unwrap_or_else(|| address.to_owned()),
        )
    } else {
        ("open", finder_address(address))
    };

    if let Ok(mut child) = std::process::Command::new(program)
        .arg(target)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
    {
        std::thread::spawn(move || {
            let _ = child.wait();
        });
    }
}

/// A helper's output, or nothing.
fn run(program: &str, args: &[&str]) -> String {
    let mut command = std::process::Command::new(program);

    command
        .args(args)
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;

        /// No console window flashing up.
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;

        command.creation_flags(CREATE_NO_WINDOW);
    }

    command
        .output()
        .map(|output| String::from_utf8_lossy(&output.stdout).into_owned())
        .unwrap_or_default()
}

// region:    --- Tests

#[cfg(test)]
#[path = "network_native_tests.rs"]
mod tests;

// endregion: --- Tests
