//! Folder icons from the desktop's icon theme (`places/folder`, `folder-documents`, ...), so a
//! folder looks the way it does in the file manager: Yaru's orange, WhiteSur's blue, and so on.
//!
//! Unlike [`crate::icons`], which probes fixed paths for application icons, this follows the
//! theme's own `index.theme`: themes lay their folders out differently (`256x256/places/` in
//! Yaru, `places/scalable/` in WhiteSur), and a theme may inherit its folders from another.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
};

/// Themes tried after the desktop's own (and what it inherits), as `icons.rs` does.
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

/// The `Places` directories of an `index.theme`, best first (scalable, then the largest), and
/// the themes it inherits from.
fn parse_index(text: &str) -> (Vec<String>, Vec<String>) {
    let mut listed: Vec<String> = Vec::new();
    let mut inherits = Vec::new();
    // (directory, size, scalable) for the sections whose Context is Places.
    let mut places: Vec<(String, u32, bool)> = Vec::new();
    let mut section = String::new();
    let mut size = 0;
    let mut scalable = false;
    let mut is_places = false;

    let mut close = |section: &str, size: u32, scalable: bool, is_places: bool| {
        if is_places && !section.is_empty() && section != "Icon Theme" {
            places.push((section.to_owned(), size, scalable));
        }
    };

    for line in text.lines().map(str::trim) {
        if let Some(name) = line
            .strip_prefix('[')
            .and_then(|line| line.strip_suffix(']'))
        {
            close(&section, size, scalable, is_places);
            section = name.to_owned();
            size = 0;
            scalable = false;
            is_places = false;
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
            (_, "Context") => is_places = value.eq_ignore_ascii_case("places"),
            (_, "Size") => size = value.parse().unwrap_or(0),
            (_, "Type") => scalable = value.eq_ignore_ascii_case("scalable"),
            _ => {}
        }
    }

    close(&section, size, scalable, is_places);

    places.retain(|(dir, _, _)| listed.iter().any(|listed| listed == dir));
    // Scalable first, then bigger; `@2x` copies are the same pictures at twice the pixels.
    places.sort_by_key(|(dir, size, scalable)| {
        (
            std::cmp::Reverse(*scalable),
            std::cmp::Reverse(*size),
            dir.contains("@2x"),
        )
    });
    inherits.retain(|name| !name.is_empty());

    (
        places.into_iter().map(|(dir, _, _)| dir).collect(),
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

/// The theme's picture for the place icon `name`, or for a plain folder when the theme has no
/// such icon. Looked up once per name.
fn place_icon(name: &str) -> Option<String> {
    static FOUND: OnceLock<Mutex<HashMap<String, Option<String>>>> = OnceLock::new();

    let found = FOUND.get_or_init(Mutex::default);

    if let Some(icon) = found.lock().ok()?.get(name) {
        return icon.clone();
    }

    let chain = theme_chain();
    let icon = find_in(chain, name).or_else(|| find_in(chain, "folder"));

    found.lock().ok()?.insert(name.to_owned(), icon.clone());
    icon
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

/// The picture for `folder` in the desktop's icon theme, when it has one.
pub fn folder_icon(folder: &Path, network: Option<&Path>) -> Option<String> {
    let home = aujar_config::platform::home_dir();

    place_icon(icon_name(folder, home.as_deref(), network))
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

        assert_eq!(dirs, ["places/scalable", "places@2x/scalable", "places/16"]);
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

        assert_eq!(parse_index(yaru).0, ["256x256/places", "48x48/places"]);
    }

    #[test]
    fn a_theme_file_finds_the_folder_picture() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("Mine");

        std::fs::create_dir_all(root.join("places/scalable")).unwrap();
        std::fs::write(root.join("index.theme"), WHITESUR).unwrap();
        std::fs::write(root.join("places/scalable/folder.svg"), "<svg/>").unwrap();

        let chain = vec![load_theme("Mine", &[dir.path().to_path_buf()]).unwrap()];

        assert_eq!(
            find_in(&chain, "folder"),
            Some(
                root.join("places/scalable/folder.svg")
                    .to_string_lossy()
                    .into_owned()
            )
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
}
