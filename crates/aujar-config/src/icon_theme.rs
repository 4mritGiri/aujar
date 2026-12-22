//! Place icons from the desktop's icon theme (`folder`, `folder-documents`, `folder-remote`,
//! `network-server`, ...), so folders and servers look the way they do in the file manager:
//! Yaru's orange folders, WhiteSur's blue ones, and so on. Shared by the daemon (folder results)
//! and the UI (the network page).
//!
//! This follows the theme's own `index.theme`: themes lay their icons out differently
//! (`256x256/places/` in Yaru, `places/scalable/` in WhiteSur), and a theme may inherit its
//! icons from another. The theme is read once per process.
//!
//! Besides places, file types (`application-pdf`, `image-x-generic`, ...), devices, status
//! and application icons (`utilities-terminal`) are looked up too. Windows and macOS have no
//! icon theme: there everything is `None` and the caller draws its own icon.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
};

/// Themes tried after the desktop's own (and what it inherits).
const FALLBACK_THEMES: [&str; 5] = ["Yaru", "Adwaita", "Papirus", "breeze", "hicolor"];

/// How deep `Inherits=` is followed (themes can form cycles).
const MAX_INHERIT_DEPTH: usize = 4;

fn base_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();

    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
        dirs.push(home.join(".local/share/icons"));
        dirs.push(home.join(".icons"));
    }

    if let Some(data) = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from) {
        dirs.push(data.join("icons"));
    }

    dirs.push(PathBuf::from("/usr/local/share/icons"));
    dirs.push(PathBuf::from("/usr/share/icons"));
    dirs
}

/// One theme's folders that hold place icons, best first.
#[derive(Debug, Clone, PartialEq, Eq)]
struct PlaceDirs {
    root: PathBuf,
    dirs: Vec<String>,
    inherits: Vec<String>,
}

/// The contexts looked in, in this order: places first (folders), then file types and the
/// rest.
const CONTEXTS: [&str; 6] = [
    "places",
    "mimetypes",
    "devices",
    "status",
    "applications",
    "apps",
];

/// The rank of a `Context=` value in [`CONTEXTS`]; `None` for contexts not looked in.
fn context_rank(value: &str) -> Option<usize> {
    CONTEXTS
        .iter()
        .position(|context| value.eq_ignore_ascii_case(context))
}

/// The directories of an `index.theme` that hold the icons looked up (places first; in each
/// context scalable, then the largest), and the themes it inherits from. Small bitmaps other
/// than places are left out: they would look blurry and only cost lookups.
fn parse_index(text: &str) -> (Vec<String>, Vec<String>) {
    let mut listed: Vec<String> = Vec::new();
    let mut inherits = Vec::new();
    // (directory, context rank, size, scalable).
    let mut places: Vec<(String, usize, u32, bool)> = Vec::new();
    let mut section = String::new();
    let mut size = 0;
    let mut scalable = false;
    let mut rank = None;

    let mut close = |section: &str, size: u32, scalable: bool, rank: Option<usize>| {
        let Some(rank) = rank else {
            return;
        };

        if !section.is_empty() && section != "Icon Theme" && (rank == 0 || scalable || size >= 32) {
            places.push((section.to_owned(), rank, size, scalable));
        }
    };

    for line in text.lines().map(str::trim) {
        if let Some(name) = line
            .strip_prefix('[')
            .and_then(|line| line.strip_suffix(']'))
        {
            close(&section, size, scalable, rank);
            section = name.to_owned();
            size = 0;
            scalable = false;
            rank = None;
            continue;
        }

        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let value = value.trim();

        match (section.as_str(), key.trim()) {
            ("Icon Theme", "Directories" | "ScaledDirectories") => {
                listed.extend(value.split(',').map(str::trim).map(str::to_owned));
            }
            ("Icon Theme", "Inherits") => {
                inherits = value.split(',').map(str::trim).map(str::to_owned).collect();
            }
            (_, "Context") => rank = context_rank(value),
            (_, "Size") => size = value.parse().unwrap_or(0),
            (_, "Type") => scalable = value.eq_ignore_ascii_case("scalable"),
            _ => {}
        }
    }

    close(&section, size, scalable, rank);

    places.retain(|(dir, _, _, _)| listed.iter().any(|listed| listed == dir));
    // By context; scalable first, then bigger; `@2x` copies are the same pictures at twice
    // the pixels.
    places.sort_by_key(|(dir, rank, size, scalable)| {
        (
            *rank,
            std::cmp::Reverse(*scalable),
            std::cmp::Reverse(*size),
            dir.contains("@2x"),
        )
    });
    inherits.retain(|name| !name.is_empty());

    (
        places.into_iter().map(|(dir, _, _, _)| dir).collect(),
        inherits,
    )
}

/// The theme the desktop uses: GNOME's setting, else GTK's or KDE's config file.
fn desktop_theme() -> Option<String> {
    let gnome = std::process::Command::new("gsettings")
        .args(["get", "org.gnome.desktop.interface", "icon-theme"])
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
        .ok()
        .filter(|output| output.status.success())
        .map(|output| {
            String::from_utf8_lossy(&output.stdout)
                .trim()
                .trim_matches('\'')
                .to_owned()
        })
        .filter(|name| !name.is_empty());

    gnome.or_else(|| {
        let config = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))?;

        [
            (config.join("gtk-3.0/settings.ini"), "gtk-icon-theme-name"),
            (config.join("gtk-4.0/settings.ini"), "gtk-icon-theme-name"),
            (config.join("kdeglobals"), "Theme"),
        ]
        .into_iter()
        .find_map(|(file, key)| ini_value(&std::fs::read_to_string(file).ok()?, key))
    })
}

fn ini_value(text: &str, key: &str) -> Option<String> {
    text.lines().find_map(|line| {
        let (name, value) = line.split_once('=')?;

        (name.trim() == key)
            .then(|| value.trim().trim_matches('"').to_owned())
            .filter(|value| !value.is_empty())
    })
}

fn load_theme(name: &str, bases: &[PathBuf]) -> Option<PlaceDirs> {
    if name.is_empty() || name.contains('/') || name.contains("..") {
        return None;
    }

    bases.iter().find_map(|base| {
        let root = base.join(name);
        let (dirs, inherits) =
            parse_index(&std::fs::read_to_string(root.join("index.theme")).ok()?);

        Some(PlaceDirs {
            root,
            dirs,
            inherits,
        })
    })
}

/// The desktop's theme, what it inherits, then the usual themes: each once, in that order.
fn theme_chain() -> &'static [PlaceDirs] {
    static CHAIN: OnceLock<Vec<PlaceDirs>> = OnceLock::new();

    CHAIN.get_or_init(|| {
        // Icon themes are a freedesktop thing: Windows and macOS have none.
        if cfg!(any(windows, target_os = "macos")) {
            return Vec::new();
        }

        let bases = base_dirs();
        let mut chain: Vec<PlaceDirs> = Vec::new();
        let mut seen: Vec<String> = Vec::new();
        let mut queue: Vec<(String, usize)> =
            desktop_theme().into_iter().map(|name| (name, 0)).collect();

        queue.extend(
            FALLBACK_THEMES
                .iter()
                .map(|name| ((*name).to_owned(), MAX_INHERIT_DEPTH)),
        );

        while !queue.is_empty() {
            let (name, depth) = queue.remove(0);

            if seen.contains(&name) {
                continue;
            }

            seen.push(name.clone());

            if let Some(theme) = load_theme(&name, &bases) {
                if depth < MAX_INHERIT_DEPTH {
                    // Inherited themes come right after the one that inherits them.
                    for (offset, parent) in theme.inherits.iter().enumerate() {
                        queue.insert(offset, (parent.clone(), depth + 1));
                    }
                }

                chain.push(theme);
            }
        }

        chain
    })
}

fn find_in(chain: &[PlaceDirs], name: &str) -> Option<String> {
    chain.iter().find_map(|theme| {
        theme.dirs.iter().find_map(|dir| {
            ["svg", "png"].into_iter().find_map(|extension| {
                let file = theme.root.join(dir).join(format!("{name}.{extension}"));

                file.is_file().then(|| file.to_string_lossy().into_owned())
            })
        })
    })
}

/// The theme's picture for the first of `names` it has (`["folder-remote-smb",
/// "folder-remote"]`). Looked up once per list.
pub fn place_icon(names: &[&str]) -> Option<String> {
    static FOUND: OnceLock<Mutex<HashMap<String, Option<String>>>> = OnceLock::new();

    let found = FOUND.get_or_init(Mutex::default);
    let key = names.join(",");

    if let Some(icon) = found.lock().ok()?.get(&key) {
        return icon.clone();
    }

    let chain = theme_chain();
    let icon = names.iter().find_map(|name| find_in(chain, name));

    found.lock().ok()?.insert(key, icon.clone());
    icon
}

/// The theme's picture for a file, by its type (`application-pdf`, then `x-office-document`,
/// then a generic file).
pub fn file_icon(path: &Path) -> Option<String> {
    let name = path.file_name()?.to_string_lossy().to_lowercase();

    place_icon(file_icon_names(&name))
}

/// The icon names for a file name (lower case), most specific first.
pub fn file_icon_names(name: &str) -> &'static [&'static str] {
    let extension = name.rsplit_once('.').map_or("", |(_, extension)| extension);
    let archive = [".tar.gz", ".tar.xz", ".tar.bz2", ".tar.zst"]
        .iter()
        .any(|double| name.ends_with(double));

    if archive {
        return &[
            "package-x-generic",
            "application-x-archive",
            "text-x-generic",
        ];
    }

    match extension {
        "pdf" => &["application-pdf", "x-office-document", "text-x-generic"],
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "tif" | "tiff" | "svg" | "heic"
        | "avif" | "ico" => &["image-x-generic", "text-x-generic"],
        "mp3" | "flac" | "ogg" | "opus" | "wav" | "m4a" | "aac" | "wma" => {
            &["audio-x-generic", "text-x-generic"]
        }
        "mp4" | "mkv" | "webm" | "avi" | "mov" | "wmv" | "m4v" | "flv" => {
            &["video-x-generic", "text-x-generic"]
        }
        "zip" | "tar" | "tgz" | "gz" | "xz" | "bz2" | "zst" | "7z" | "rar" => &[
            "package-x-generic",
            "application-x-archive",
            "text-x-generic",
        ],
        "doc" | "docx" | "odt" | "rtf" => &["x-office-document", "text-x-generic"],
        "xls" | "xlsx" | "ods" | "csv" => &["x-office-spreadsheet", "text-x-generic"],
        "ppt" | "pptx" | "odp" => &["x-office-presentation", "text-x-generic"],
        "html" | "htm" => &["text-html", "text-x-generic"],
        "sh" | "bash" | "zsh" | "fish" | "py" | "rb" | "pl" | "js" | "ts" | "rs" | "go" | "c"
        | "h" | "cpp" | "java" | "kt" | "php" | "lua" => &["text-x-script", "text-x-generic"],
        "txt" | "md" | "log" | "json" | "toml" | "yaml" | "yml" | "xml" | "ini" | "conf" => {
            &["text-x-generic"]
        }
        "iso" | "img" => &["application-x-cd-image", "media-optical", "text-x-generic"],
        "deb" | "rpm" | "appimage" | "flatpak" | "snap" => &[
            "application-x-executable",
            "package-x-generic",
            "text-x-generic",
        ],
        "ttf" | "otf" | "woff" | "woff2" => &["font-x-generic", "text-x-generic"],
        _ => &["application-x-generic", "text-x-generic"],
    }
}

/// The icon names for a server of protocol `scheme` (`smb`, `sftp`, ...), most specific first.
pub fn server_icon_names(scheme: &str) -> [&'static str; 3] {
    let specific = match scheme {
        "smb" => "folder-remote-smb",
        "sftp" | "ssh" => "folder-remote-ssh",
        "ftp" | "ftps" => "folder-remote-ftp",
        "nfs" => "folder-remote-nfs",
        _ => "folder-remote",
    };

    [specific, "folder-remote", "network-server"]
}

/// The icon name for `folder`: the home folder and its standard folders have their own, as do
/// network locations; any other folder is `folder`.
fn icon_name(folder: &Path, home: Option<&Path>, network: Option<&Path>) -> &'static str {
    if network.is_some_and(|root| folder.parent() == Some(root)) {
        return "folder-remote";
    }

    let Some(home) = home else {
        return "folder";
    };

    if folder == home {
        return "user-home";
    }

    if folder.parent() != Some(home) {
        return "folder";
    }

    match folder.file_name().and_then(|name| name.to_str()) {
        Some("Desktop") => "user-desktop",
        Some("Documents") => "folder-documents",
        Some("Downloads") => "folder-download",
        Some("Music") => "folder-music",
        Some("Pictures") => "folder-pictures",
        Some("Videos") => "folder-videos",
        Some("Templates") => "folder-templates",
        Some("Public") => "folder-publicshare",
        _ => "folder",
    }
}

/// The picture for `folder` in the desktop's icon theme, when it has one. A connected network
/// location (a folder in `network`, gvfs's) gets its protocol's server icon.
pub fn folder_icon(folder: &Path, network: Option<&Path>) -> Option<String> {
    let home = crate::platform::home_dir();
    let name = icon_name(folder, home.as_deref(), network);

    if name == "folder-remote" {
        let scheme = folder
            .file_name()
            .and_then(|name| name.to_str())
            .and_then(|name| name.split([':', '-']).next())
            .unwrap_or_default();
        let [specific, remote, server] = server_icon_names(scheme);

        return place_icon(&[specific, remote, server, "folder"]);
    }

    place_icon(&[name, "folder"])
}

#[cfg(test)]
mod tests {
    use super::*;

    const WHITESUR: &str = "\
[Icon Theme]
Name=WhiteSur
Inherits=hicolor,breeze
Directories=apps/scalable,places/16,places/scalable,places@2x/scalable

[apps/scalable]
Context=Applications
Size=16
Type=Scalable

[places/16]
Context=Places
Size=16
Type=Fixed

[places/scalable]
Context=Places
Size=16
Type=Scalable

[places@2x/scalable]
Context=Places
Size=16
Scale=2
Type=Scalable

[places/unlisted]
Context=Places
Size=64
";

    #[test]
    fn place_folders_come_scalable_first_then_largest() {
        let (dirs, inherits) = parse_index(WHITESUR);

        assert_eq!(
            dirs,
            [
                "places/scalable",
                "places@2x/scalable",
                "places/16",
                "apps/scalable"
            ]
        );
        assert_eq!(inherits, ["hicolor", "breeze"]);
    }

    #[test]
    fn sized_themes_put_the_biggest_bitmaps_first() {
        let yaru = "\
[Icon Theme]
Directories=48x48/places,256x256/places,48x48/apps

[48x48/places]
Context=Places
Size=48

[256x256/places]
Context=Places
Size=256

[48x48/apps]
Context=Applications
Size=48
";

        assert_eq!(
            parse_index(yaru).0,
            ["256x256/places", "48x48/places", "48x48/apps"]
        );
    }

    #[test]
    fn a_theme_file_finds_the_folder_picture() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("Mine");

        std::fs::create_dir_all(root.join("places/scalable")).unwrap();
        std::fs::write(root.join("index.theme"), WHITESUR).unwrap();
        std::fs::write(root.join("places/scalable/folder.svg"), "<svg/>").unwrap();

        let chain = vec![load_theme("Mine", &[dir.path().to_path_buf()]).unwrap()];

        // Compared as paths: on Windows the theme's "places/scalable" keeps its `/`.
        assert_eq!(
            find_in(&chain, "folder").map(PathBuf::from),
            Some(root.join("places").join("scalable").join("folder.svg"))
        );
        assert_eq!(find_in(&chain, "folder-music"), None);
        assert!(load_theme("../etc", &[dir.path().to_path_buf()]).is_none());
    }

    #[test]
    fn standard_folders_and_network_locations_have_their_own_icons() {
        let home = Path::new("/home/u");
        let network = Path::new("/run/user/1000/gvfs");
        let name = |path: &str| icon_name(Path::new(path), Some(home), Some(network));

        assert_eq!(name("/home/u"), "user-home");
        assert_eq!(name("/home/u/Documents"), "folder-documents");
        assert_eq!(name("/home/u/Downloads"), "folder-download");
        assert_eq!(name("/home/u/Work/Documents"), "folder");
        assert_eq!(name("/home/u/Builds"), "folder");
        assert_eq!(
            name("/run/user/1000/gvfs/smb-share:server=nas,share=media"),
            "folder-remote"
        );
        assert_eq!(
            name("/run/user/1000/gvfs/smb-share:server=nas,share=media/x"),
            "folder"
        );
    }

    #[test]
    fn config_files_name_the_theme() {
        assert_eq!(
            ini_value(
                "[Settings]\ngtk-icon-theme-name=WhiteSur-dark\n",
                "gtk-icon-theme-name"
            ),
            Some("WhiteSur-dark".to_owned())
        );
        assert_eq!(ini_value("[Icons]\nTheme=\n", "Theme"), None);
    }

    #[test]
    fn small_bitmaps_outside_places_are_skipped() {
        let theme = "\
[Icon Theme]
Directories=16x16/mimetypes,scalable/mimetypes,64x64/mimetypes

[16x16/mimetypes]
Context=MimeTypes
Size=16

[scalable/mimetypes]
Context=MimeTypes
Size=64
Type=Scalable

[64x64/mimetypes]
Context=MimeTypes
Size=64
";

        assert_eq!(
            parse_index(theme).0,
            ["scalable/mimetypes", "64x64/mimetypes"]
        );
    }

    #[test]
    fn files_get_their_types_icon() {
        assert_eq!(file_icon_names("report.pdf")[0], "application-pdf");
        assert_eq!(file_icon_names("photos.tar.gz")[0], "package-x-generic");
        assert_eq!(file_icon_names("song.flac")[0], "audio-x-generic");
        assert_eq!(file_icon_names("Makefile")[0], "application-x-generic");
    }

    #[test]
    fn servers_get_their_protocols_icon_first() {
        assert_eq!(server_icon_names("smb")[0], "folder-remote-smb");
        assert_eq!(server_icon_names("ssh")[0], "folder-remote-ssh");
        assert_eq!(
            server_icon_names("dav"),
            ["folder-remote", "folder-remote", "network-server"]
        );
    }
}
