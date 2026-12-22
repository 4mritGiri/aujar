//! Applications on Windows and macOS, as [`DesktopEntry`] values the apps provider already
//! knows how to search:
//!
//! * Windows: the Start Menu's shortcuts (`.lnk`, `.url`, `.appref-ms`), yours and everyone's.
//!   They open through `explorer.exe`, as the Start Menu opens them. Uninstallers, read-me and
//!   help links, and the Startup folder are left out.
//! * macOS: the `.app` bundles in `/Applications`, `/System/Applications` (and their
//!   `Utilities`) and `~/Applications`, opened with `open -a`. The bundle's `Info.plist` gives
//!   the category (so the grid's chips work) and the icon.
//!
//! Icons are turned into PNG files once, in the background (`sips` on macOS, one PowerShell
//! call on Windows), and kept in Aujar's state folder; a result shows its icon from the next
//! search on. Nothing new is linked into Aujar.

use crate::apps::DesktopEntry;
use std::path::{Path, PathBuf};

/// Where the applications are on this platform (empty on Linux, which uses `.desktop` files).
pub(crate) fn default_dirs() -> Vec<PathBuf> {
    #[cfg(windows)]
    {
        let mut dirs = Vec::new();

        if let Some(appdata) = std::env::var_os("APPDATA") {
            dirs.push(PathBuf::from(appdata).join(r"Microsoft\Windows\Start Menu\Programs"));
        }

        let common = std::env::var_os("ProgramData")
            .map_or_else(|| PathBuf::from(r"C:\ProgramData"), PathBuf::from);

        dirs.push(common.join(r"Microsoft\Windows\Start Menu\Programs"));

        dirs
    }

    #[cfg(target_os = "macos")]
    {
        let mut dirs = vec![
            PathBuf::from("/Applications"),
            PathBuf::from("/Applications/Utilities"),
            PathBuf::from("/System/Applications"),
            PathBuf::from("/System/Applications/Utilities"),
        ];

        if let Some(home) = std::env::var_os("HOME") {
            dirs.push(PathBuf::from(home).join("Applications"));
        }

        dirs
    }

    #[cfg(not(any(windows, target_os = "macos")))]
    {
        Vec::new()
    }
}

/// Words in a shortcut's name that mark it as something other than an application.
const NOT_APPS: [&str; 9] = [
    "uninstall",
    "readme",
    "read me",
    "release notes",
    "license",
    "documentation",
    "website",
    "help",
    "manual",
];

/// Whether `path` is a Windows Start Menu shortcut.
pub(crate) fn is_shortcut(path: &Path) -> bool {
    matches!(
        extension(path).as_deref(),
        Some("lnk" | "url" | "appref-ms")
    )
}

/// Whether `path` is a macOS application bundle.
pub(crate) fn is_bundle(path: &Path) -> bool {
    extension(path).as_deref() == Some("app")
}

fn extension(path: &Path) -> Option<String> {
    path.extension()
        .and_then(|extension| extension.to_str())
        .map(str::to_ascii_lowercase)
}

/// The id of an application found below `base`: its relative path, `/` and `\` turned into
/// `-` (as the desktop-entry spec does for subfolders), so the same shortcut in your Start Menu
/// and everyone's is one application.
fn id_for(path: &Path, base: &Path) -> Option<String> {
    let relative = path.strip_prefix(base).ok()?;

    Some(relative.to_string_lossy().replace(['/', '\\'], "-"))
}

/// A Start Menu shortcut below `base`, unless it is an uninstaller, a help link or in the
/// Startup folder.
pub(crate) fn shortcut_entry(path: &Path, base: &Path) -> Option<DesktopEntry> {
    let name = path.file_stem()?.to_str()?.trim().to_owned();
    let lower = name.to_lowercase();

    if name.is_empty() || NOT_APPS.iter().any(|word| lower.contains(word)) {
        return None;
    }

    let folders: Vec<String> = path
        .strip_prefix(base)
        .ok()?
        .parent()
        .map(|parent| {
            parent
                .components()
                .map(|part| part.as_os_str().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();

    // What runs at logon is not something to launch.
    if folders
        .first()
        .is_some_and(|first| first.eq_ignore_ascii_case("Startup"))
    {
        return None;
    }

    let categories = folders
        .last()
        .and_then(|folder| start_menu_category(folder))
        .map(|category| vec![category.to_owned()])
        .unwrap_or_default();

    Some(DesktopEntry {
        id: id_for(path, base)?,
        comment: folders.last().cloned(),
        name,
        exec: String::new(),
        terminal: false,
        icon: Some(path.to_string_lossy().into_owned()),
        categories,
        target: Some(path.to_path_buf()),
    })
}

/// The freedesktop category of a Start Menu folder, for the grid's chips.
fn start_menu_category(folder: &str) -> Option<&'static str> {
    let folder = folder.to_lowercase();

    Some(match folder.as_str() {
        "accessories" | "windows accessories" | "accessibility" | "windows ease of access" => {
            "Utility"
        }
        "administrative tools"
        | "windows administrative tools"
        | "system tools"
        | "windows system"
        | "windows tools" => "System",
        "windows powershell" | "git" | "node.js" => "Development",
        _ if folder.starts_with("visual studio") || folder.starts_with("python") => "Development",
        "microsoft office tools" | "libreoffice" => "Office",
        "games" | "steam" => "Game",
        _ => return None,
    })
}

/// A macOS application bundle below `base`.
pub(crate) fn bundle_entry(path: &Path, base: &Path) -> Option<DesktopEntry> {
    let name = path.file_stem()?.to_str()?.trim().to_owned();

    if name.is_empty() {
        return None;
    }

    let plist = read_info_plist(path).unwrap_or_default();
    let category = plist_string(&plist, "LSApplicationCategoryType")
        .and_then(|category| app_store_category(&category));
    let icon = plist_string(&plist, "CFBundleIconFile").map(|file| {
        let file = if Path::new(&file).extension().is_some() {
            file
        } else {
            format!("{file}.icns")
        };

        path.join("Contents/Resources")
            .join(file)
            .to_string_lossy()
            .into_owned()
    });

    Some(DesktopEntry {
        id: id_for(path, base)?,
        name,
        comment: None,
        exec: String::new(),
        terminal: false,
        icon,
        categories: category
            .map(|category| vec![category.to_owned()])
            .unwrap_or_default(),
        target: Some(path.to_path_buf()),
    })
}

/// The bundle's `Info.plist` as XML: read directly, or converted by `plutil` when it is the
/// binary kind.
fn read_info_plist(bundle: &Path) -> Option<String> {
    let file = bundle.join("Contents/Info.plist");
    let bytes = std::fs::read(&file).ok()?;

    if !bytes.starts_with(b"bplist") {
        return String::from_utf8(bytes).ok();
    }

    let output = std::process::Command::new("plutil")
        .args(["-convert", "xml1", "-o", "-"])
        .arg(&file)
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
        .ok()?;

    output
        .status
        .success()
        .then(|| String::from_utf8(output.stdout).ok())
        .flatten()
}

/// The `<string>` after `<key>key</key>` in an XML property list.
pub(crate) fn plist_string(plist: &str, key: &str) -> Option<String> {
    let after_key = plist.split_once(&format!("<key>{key}</key>"))?.1;
    let value = after_key.trim_start().strip_prefix("<string>")?;
    let value = value.split_once("</string>")?.0.trim();

    (!value.is_empty()).then(|| {
        value
            .replace("&amp;", "&")
            .replace("&lt;", "<")
            .replace("&gt;", ">")
    })
}

/// The freedesktop category of an App Store category (`public.app-category.developer-tools`).
fn app_store_category(category: &str) -> Option<&'static str> {
    let name = category.strip_prefix("public.app-category.")?;

    Some(match name {
        "developer-tools" => "Development",
        "productivity" | "business" | "finance" => "Office",
        "music" | "video" | "entertainment" => "AudioVideo",
        "photography" | "graphics-design" => "Graphics",
        "education" | "reference" | "medical" => "Education",
        "utilities" => "Utility",
        "social-networking" | "news" => "Network",
        "lifestyle" | "travel" | "weather" | "sports" | "healthcare-fitness" => return None,
        _ if name == "games" || name.ends_with("-games") => "Game",
        _ => return None,
    })
}

/// How the shortcut or bundle at `target` is opened.
pub(crate) fn launch_command(target: &Path) -> (String, Vec<String>) {
    let target = target.to_string_lossy().into_owned();

    if is_bundle(Path::new(&target)) {
        ("open".to_owned(), vec!["-a".to_owned(), target])
    } else {
        ("explorer.exe".to_owned(), vec![target])
    }
}

/// Where the PNG made from `source` (a `.icns` file or a shortcut) is kept.
pub(crate) fn icon_png(source: &str) -> PathBuf {
    // FNV-1a: stable from one build to the next, so the cache survives upgrades.
    let hash = source
        .bytes()
        .fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
        });

    aujar_config::platform::state_dir()
        .join("app-icons")
        .join(format!("{hash:016x}.png"))
}

/// Whether `icon` is a source this module turns into a PNG (rather than a theme icon name).
pub(crate) fn is_native_icon(icon: &str) -> bool {
    let path = Path::new(icon);

    is_shortcut(path) || extension(path).as_deref() == Some("icns")
}

/// Make the PNGs that are missing for `sources`, on a background thread.
pub(crate) fn warm_icons(sources: Vec<String>) {
    // Linux icons come from the icon theme.
    if !cfg!(any(windows, target_os = "macos")) {
        return;
    }

    let missing: Vec<(String, PathBuf)> = sources
        .into_iter()
        .filter(|source| is_native_icon(source))
        .map(|source| {
            let png = icon_png(&source);
            (source, png)
        })
        .filter(|(_, png)| !png.is_file())
        .collect();

    if missing.is_empty() {
        return;
    }

    std::thread::spawn(move || {
        if let Some(dir) = missing.first().and_then(|(_, png)| png.parent()) {
            let _ = std::fs::create_dir_all(dir);
        }

        make_pngs(&missing);
    });
}

#[cfg(target_os = "macos")]
fn make_pngs(missing: &[(String, PathBuf)]) {
    for (icns, png) in missing {
        let _ = std::process::Command::new("sips")
            .args(["-s", "format", "png", "--resampleHeightWidthMax", "128"])
            .arg(icns)
            .arg("--out")
            .arg(png)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
    }
}

#[cfg(windows)]
fn make_pngs(missing: &[(String, PathBuf)]) {
    use std::os::windows::process::CommandExt;

    /// No console window flashing up for the PowerShell run.
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    // One PowerShell for all of them: it starts slowly, then each icon is quick. The list goes
    // through a file, a shortcut and its PNG per line.
    let list = std::env::temp_dir().join(format!("aujar-icons-{}.txt", std::process::id()));
    let lines: String = missing
        .iter()
        .map(|(source, png)| format!("{source}\t{}\n", png.display()))
        .collect();

    if std::fs::write(&list, lines).is_err() {
        return;
    }

    let script = format!(
        "Add-Type -AssemblyName System.Drawing; \
         Get-Content -LiteralPath '{}' | ForEach-Object {{ \
           $parts = $_ -split \"`t\"; \
           try {{ \
             $icon = [System.Drawing.Icon]::ExtractAssociatedIcon($parts[0]); \
             $icon.ToBitmap().Save($parts[1], [System.Drawing.Imaging.ImageFormat]::Png) \
           }} catch {{}} \
         }}",
        list.display().to_string().replace('\'', "''")
    );

    let _ = std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .status();

    let _ = std::fs::remove_file(list);
}

#[cfg(not(any(windows, target_os = "macos")))]
fn make_pngs(_missing: &[(String, PathBuf)]) {}

// region:    --- Tests

#[cfg(test)]
#[path = "native_apps_tests.rs"]
mod tests;

// endregion: --- Tests
