//! Network locations (`smb://`, `sftp://`, `ftp://`, `nfs://`, `dav://`, ...), through the
//! desktop's own gvfs: `gio mount` connects, and gvfs shows the location as a folder under
//! `$XDG_RUNTIME_DIR/gvfs`, which the launcher then browses like any other. No library is linked
//! for it: `gio` comes with GLib, and the protocols are gvfs's (on GNOME, `gvfs-backends`).
//!
//! A server that wants a password opens in the file manager instead, which asks for it (and can
//! keep it in the keyring); once connected there, the location can be browsed here too.
//!
//! Windows and macOS have no gvfs: there the same functions use the system's own way (UNC
//! paths, Finder's mounts), in [`super::network_native`].

use aujar_ipc::SearchHit;
use std::{
    io::Read,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

/// The addresses gvfs connects to, with the names the file manager gives them.
pub const PROTOCOLS: [(&str, &str); 9] = [
    ("smb", "Samba"),
    ("sftp", "SSH File Transfer Protocol"),
    ("ssh", "SSH File Transfer Protocol"),
    ("ftp", "File Transfer Protocol"),
    ("ftps", "FTP over TLS"),
    ("nfs", "Network File System"),
    ("afp", "AppleTalk"),
    ("dav", "WebDAV"),
    ("davs", "WebDAV over TLS"),
];

/// The protocols offered when you type "network" or "server" (one name each, as in the file
/// manager's "Server Addresses" list).
pub const OFFERED: [&str; 7] = ["smb", "sftp", "ssh", "ftp", "nfs", "afp", "dav"];

/// The protocols offered on this system.
pub fn offered() -> &'static [&'static str] {
    if cfg!(target_os = "linux") {
        &OFFERED
    } else {
        super::network_native::offered()
    }
}

/// "media on nas" for a connection's folder.
pub fn location_label(folder: &Path) -> Option<String> {
    if !cfg!(target_os = "linux") {
        return super::network_native::location_label(folder);
    }

    display_name(&folder.file_name()?.to_string_lossy())
}

/// The protocol of a connection's folder (`smb`), `""` when unknown.
pub fn location_scheme(folder: &Path) -> &'static str {
    if !cfg!(target_os = "linux") {
        return super::network_native::location_scheme(folder).unwrap_or_default();
    }

    let name = folder
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();

    scheme_of(&name)
        .and_then(|scheme| PROTOCOLS.iter().find(|(known, _)| *known == scheme))
        .map_or("", |(known, _)| known)
}

/// How long connecting may take before giving up.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(60);

/// Result ids for connecting are `net:connect:<address>`.
const CONNECT_PREFIX: &str = "net:connect:";

/// `smb://nas/media` typed in the search field: the address and its protocol's name.
pub fn server_address(query: &str) -> Option<(String, &'static str)> {
    let query = query.trim();

    if query.contains(char::is_whitespace) {
        return None;
    }

    let (scheme, rest) = query.split_once("://")?;
    let scheme = scheme.to_ascii_lowercase();
    let (_, name) = PROTOCOLS.iter().find(|(known, _)| *known == scheme)?;
    let host = rest.split('/').next().unwrap_or_default();

    (!host.is_empty() && !host.starts_with(['@', ':']))
        .then(|| (format!("{scheme}://{rest}"), *name))
}

/// The protocol's name for `scheme` ("Samba" for `smb`).
pub fn protocol_name(scheme: &str) -> &'static str {
    PROTOCOLS
        .iter()
        .find(|(known, _)| *known == scheme)
        .map_or("Network", |(_, name)| name)
}

/// The "Connect to smb://nas/media" result.
pub fn connect_hit(address: &str, protocol: &str) -> SearchHit {
    SearchHit {
        id: format!("{CONNECT_PREFIX}{address}"),
        title: format!("Connect to {address}"),
        subtitle: Some(format!("{protocol} \u{b7} browse it here")),
        kind: "network".to_owned(),
        score: 2_000,
        icon: None,
        detail: None,
        weather: None,
        quote: None,
    }
}

/// The address a "Connect to ..." result connects to.
pub fn address_of(hit: &SearchHit) -> Option<&str> {
    hit.id.strip_prefix(CONNECT_PREFIX)
}

/// `$XDG_RUNTIME_DIR/gvfs`, where gvfs shows connected locations as folders (the daemon lets
/// them be browsed, see `aujar_launcher::files::network_root`).
pub fn mounts_dir() -> Option<PathBuf> {
    if !cfg!(target_os = "linux") {
        return None;
    }

    std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|dir| dir.is_absolute())
        .map(|dir| dir.join("gvfs"))
}

/// The locations connected now (their folders under [`mounts_dir`]).
pub fn connected() -> Vec<PathBuf> {
    if !cfg!(target_os = "linux") {
        return super::network_native::connected();
    }

    let Some(Ok(read_dir)) = mounts_dir().map(std::fs::read_dir) else {
        return Vec::new();
    };

    let mut found: Vec<PathBuf> = read_dir.flatten().map(|entry| entry.path()).collect();

    found.sort();
    found
}

/// A readable name for a gvfs folder: `smb-share:server=nas,share=media` is "media on nas",
/// `sftp:host=pi,user=me` is "me@pi". `None` for a name that is not one of gvfs's.
pub fn display_name(folder_name: &str) -> Option<String> {
    let (_, keys) = folder_name.split_once(':')?;
    let value = |key: &str| {
        keys.split(',')
            .filter_map(|pair| pair.split_once('='))
            .find(|(name, _)| *name == key)
            .map(|(_, value)| percent_decode(value))
            .filter(|value| !value.is_empty())
    };
    let host = value("host").or_else(|| value("server"))?;

    Some(
        match (value("share").or_else(|| value("volume")), value("user")) {
            (Some(share), _) => format!("{share} on {host}"),
            (None, Some(user)) => format!("{user}@{host}"),
            (None, None) => host,
        },
    )
}

/// The protocol of a gvfs folder name (`smb-share:...` is `smb`), for its subtitle.
pub fn scheme_of(folder_name: &str) -> Option<&str> {
    let (kind, _) = folder_name.split_once(':')?;

    Some(kind.split('-').next().unwrap_or(kind))
}

fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;

    while index < bytes.len() {
        let hex = bytes
            .get(index + 1..index + 3)
            .and_then(|pair| std::str::from_utf8(pair).ok())
            .and_then(|pair| u8::from_str_radix(pair, 16).ok());

        match (bytes[index], hex) {
            (b'%', Some(byte)) => {
                out.push(byte);
                index += 3;
            }
            (byte, _) => {
                out.push(byte);
                index += 1;
            }
        }
    }

    String::from_utf8_lossy(&out).into_owned()
}

/// Why connecting did not give a folder to browse.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConnectError {
    /// `gio` is not installed (no GLib tools, or not a GLib desktop).
    Missing,
    /// The server wants a user name or password: the file manager can ask for them.
    SignIn(String),
    /// Anything else, in gio's words.
    Failed(String),
}

impl ConnectError {
    /// A short sentence for the status line.
    pub fn message(&self) -> String {
        match self {
            Self::Missing => {
                "Network locations need GNOME's gio and gvfs (packages libglib2.0-bin, gvfs-backends)"
                    .to_owned()
            }
            Self::SignIn(_) => "Sign in to the server in the file manager".to_owned(),
            Self::Failed(reason) => format!("Couldn't connect: {reason}"),
        }
    }
}

/// gio's error for a server that needs a user name or password: with nobody to answer its
/// prompt, it gives up asking.
fn needs_sign_in(reason: &str) -> bool {
    let reason = reason.to_lowercase();

    [
        "password",
        "authentication",
        "login",
        "credentials",
        "permission denied",
        "access denied",
        "aborted",
        "cancelled",
        "canceled",
    ]
    .iter()
    .any(|word| reason.contains(word))
}

/// gio's message without its `gio: <address>: ` prefix.
fn reason_from(stderr: &str, address: &str) -> String {
    let line = stderr
        .lines()
        .map(str::trim)
        .rfind(|line| !line.is_empty())
        .unwrap_or("it did not say why");
    let line = line.strip_prefix("gio: ").unwrap_or(line);

    // gio names the address with a trailing slash: `gio: smb://nas/media/: ...`.
    line.strip_prefix(address)
        .map_or(line, |rest| rest.trim_start_matches(['/', ':']).trim())
        .to_owned()
}

/// The local folder gvfs shows `address` as, from `gio info`.
fn local_path_from(info: &str) -> Option<PathBuf> {
    info.lines()
        .find_map(|line| line.trim().strip_prefix("local path:"))
        .map(|path| PathBuf::from(path.trim()))
        .filter(|path| path.is_absolute())
}

/// Run `gio <args>` with nobody to answer its prompts, for at most `timeout`: its exit status
/// and what it printed (stdout, stderr).
fn gio(args: &[&str], timeout: Duration) -> Result<(bool, String, String), ConnectError> {
    let mut child = Command::new("gio")
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| match error.kind() {
            std::io::ErrorKind::NotFound => ConnectError::Missing,
            _ => ConnectError::Failed(error.to_string()),
        })?;

    let deadline = Instant::now() + timeout;

    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(100)),
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();

                return Err(ConnectError::Failed("the server did not answer".to_owned()));
            }
            Err(error) => return Err(ConnectError::Failed(error.to_string())),
        }
    };

    let mut stdout = String::new();
    let mut stderr = String::new();

    if let Some(mut pipe) = child.stdout.take() {
        let _ = pipe.read_to_string(&mut stdout);
    }

    if let Some(mut pipe) = child.stderr.take() {
        let _ = pipe.read_to_string(&mut stderr);
    }

    Ok((status.success(), stdout, stderr))
}

/// Connect to `address` and return the folder to browse. Blocking (up to a minute): run it off
/// the UI thread.
pub fn connect(address: &str) -> Result<PathBuf, ConnectError> {
    if !cfg!(target_os = "linux") {
        return super::network_native::connect(address);
    }

    let (mounted, _, stderr) = gio(&["mount", address], CONNECT_TIMEOUT)?;

    if !mounted {
        let reason = reason_from(&stderr, address);

        // Connected before (here or in the file manager): browse it.
        if !reason.to_lowercase().contains("already mounted") {
            return Err(if needs_sign_in(&reason) {
                ConnectError::SignIn(reason)
            } else {
                ConnectError::Failed(reason)
            });
        }
    }

    let (_, info, _) = gio(&["info", address], Duration::from_secs(15))?;

    local_path_from(&info).ok_or_else(|| {
        ConnectError::Failed(
            "connected, but it has no folder to browse (is gvfs-fuse installed?)".to_owned(),
        )
    })
}

/// Open `address` in the file manager, which asks for a password when one is needed.
pub fn open_in_file_manager(address: &str) {
    if !cfg!(target_os = "linux") {
        super::network_native::open(address);
        return;
    }

    let spawned = Command::new("gio")
        .args(["open", address])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .or_else(|_| {
            Command::new("xdg-open")
                .arg(address)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
        });

    if let Ok(mut child) = spawned {
        // Reaped on a thread so no zombie is left behind.
        std::thread::spawn(move || {
            let _ = child.wait();
        });
    }
}

/// Whether `folder` is one of gvfs's connected locations itself (not a folder inside one).
pub fn is_location(folder: &Path) -> bool {
    if !cfg!(target_os = "linux") {
        return super::network_native::is_location(folder);
    }

    mounts_dir().is_some_and(|root| folder.parent() == Some(root.as_path()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn server_addresses_are_recognised() {
        assert_eq!(
            server_address(" smb://nas/media "),
            Some(("smb://nas/media".to_owned(), "Samba"))
        );
        assert_eq!(
            server_address("SFTP://me@pi:2222/home"),
            Some((
                "sftp://me@pi:2222/home".to_owned(),
                "SSH File Transfer Protocol"
            ))
        );
        assert_eq!(
            server_address("ftp://[2001:db8::1]"),
            Some(("ftp://[2001:db8::1]".to_owned(), "File Transfer Protocol"))
        );

        for address in [
            "dav://h",
            "davs://h",
            "nfs://h/x",
            "afp://h",
            "ftps://h",
            "ssh://h",
        ] {
            assert!(server_address(address).is_some(), "{address}");
        }

        // Not a server, or not a whole address yet.
        for text in [
            "smb://",
            "smb:///share",
            "http://example.org",
            "smb nas",
            "nas/media",
        ] {
            assert_eq!(server_address(text), None, "{text}");
        }
    }

    #[test]
    fn connect_results_carry_their_address() {
        let hit = connect_hit("smb://nas/media", "Samba");

        assert_eq!(hit.kind, "network");
        assert_eq!(hit.title, "Connect to smb://nas/media");
        assert_eq!(address_of(&hit), Some("smb://nas/media"));
    }

    #[test]
    fn gvfs_folders_get_readable_names() {
        assert_eq!(
            display_name("smb-share:server=nas,share=media").as_deref(),
            Some("media on nas")
        );
        assert_eq!(
            display_name("sftp:host=pi,user=me").as_deref(),
            Some("me@pi")
        );
        assert_eq!(
            display_name("ftp:host=127.0.0.1,port=2122").as_deref(),
            Some("127.0.0.1")
        );
        assert_eq!(
            display_name("afp-volume:host=mac.local,user=x,volume=Time%20Machine").as_deref(),
            Some("Time Machine on mac.local")
        );
        assert_eq!(display_name("Documents"), None);
        assert_eq!(scheme_of("smb-share:server=nas,share=media"), Some("smb"));
        assert_eq!(scheme_of("dav:host=x,ssl=true"), Some("dav"));
    }

    #[test]
    fn gio_errors_are_told_apart() {
        let reason = reason_from(
            "gio: smb://nas/media/: Failed to mount Windows share: Connection refused\n",
            "smb://nas/media",
        );

        assert_eq!(reason, "Failed to mount Windows share: Connection refused");
        assert!(!needs_sign_in(&reason));
        assert!(needs_sign_in("Password dialog cancelled"));
        assert!(needs_sign_in("Operation was aborted"));
        assert!(needs_sign_in("Permission denied"));
        assert_eq!(reason_from("", "ftp://x"), "it did not say why");
    }

    // gio and gvfs exist only on Unix desktops, where `/run/...` is an absolute path.
    #[cfg(unix)]
    #[test]
    fn gio_info_names_the_local_folder() {
        let info = "display name: media on nas\nuri: smb://nas/media/\n\
                    local path: /run/user/1000/gvfs/smb-share:server=nas,share=media\n";

        assert_eq!(
            local_path_from(info),
            Some(PathBuf::from(
                "/run/user/1000/gvfs/smb-share:server=nas,share=media"
            ))
        );
        assert_eq!(local_path_from("uri: smb://nas/media/\n"), None);
    }
}
