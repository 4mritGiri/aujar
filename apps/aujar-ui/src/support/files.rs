//! Files as the launcher shows them: kinds, sizes, folders, previews, thumbnails and opening
//! them with the desktop's default program.

use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    time::{Duration, UNIX_EPOCH},
};

use aujar_ipc::SearchHit;

use super::text::first_chars;
use super::time::{copied_text, local_stamp, now_secs};

/// Thumbnails and other things Aujar can make again: `~/.cache/aujar` on Linux, inside
/// Aujar's own folder elsewhere (Windows has no `HOME`).
pub fn cache_dir() -> PathBuf {
    if !cfg!(target_os = "linux") {
        return aujar_config::platform::state_dir().join("cache");
    }

    std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| aujar_config::platform::home_dir().map(|home| home.join(".cache")))
        .unwrap_or_else(std::env::temp_dir)
        .join("aujar")
}

pub fn modified_secs(path: &Path) -> u64 {
    fs::metadata(path)
        .and_then(|meta| meta.modified())
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |elapsed| elapsed.as_secs())
}

/// Cache file stem for a PDF thumbnail; changes when the file is modified.
pub fn thumb_prefix(path: &Path) -> PathBuf {
    use std::hash::{Hash, Hasher};

    let mut hasher = std::collections::hash_map::DefaultHasher::new();

    path.hash(&mut hasher);
    modified_secs(path).hash(&mut hasher);

    cache_dir()
        .join("thumbs")
        .join(format!("{:016x}", hasher.finish()))
}

pub fn on_path(program: &str) -> bool {
    std::env::var_os("PATH")
        .map(|paths| std::env::split_paths(&paths).any(|dir| dir.join(program).is_file()))
        .unwrap_or(false)
}

/// Render page 1 of a PDF to `<cache>/thumbs/<hash>.png` with poppler's `pdftoppm`.
/// Returns whether a thumbnail exists afterwards.
pub fn generate_pdf_thumb(path: &Path) -> bool {
    let prefix = thumb_prefix(path);
    let png = prefix.with_extension("png");

    if png.is_file() {
        return true;
    }

    if let Some(parent) = prefix.parent() {
        let _ = fs::create_dir_all(parent);
    }

    let status = Command::new("pdftoppm")
        .args([
            "-png",
            "-f",
            "1",
            "-l",
            "1",
            "-singlefile",
            "-scale-to",
            "560",
        ])
        .arg(path)
        .arg(&prefix)
        .status();

    matches!(status, Ok(status) if status.success()) && png.is_file()
}

pub fn human_size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];

    let mut value = bytes as f64;
    let mut unit = 0;

    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }

    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

pub const TEXT_EXTENSIONS: [&str; 24] = [
    "txt", "md", "rs", "py", "js", "ts", "json", "toml", "yaml", "yml", "sh", "c", "h", "cpp",
    "css", "html", "csv", "log", "conf", "ini", "xml", "java", "go", "sql",
];

/// How much of a text file the preview reads.
const PREVIEW_BYTES: u64 = 64 * 1024;
const PREVIEW_LINES: usize = 400;

pub const IMAGE_EXTENSIONS: [&str; 5] = ["png", "jpg", "jpeg", "gif", "webp"];

/// The start of a text file for the preview (64 KiB, 400 lines, long lines cut); `None` for
/// binary or unreadable files.
pub fn read_text_preview(path: &Path) -> Option<String> {
    use std::io::Read;

    let mut buffer = Vec::new();

    fs::File::open(path)
        .ok()?
        .take(PREVIEW_BYTES)
        .read_to_end(&mut buffer)
        .ok()?;

    // A cut multi-byte character at the end is fine; NUL bytes mean binary.
    if buffer.contains(&0) {
        return None;
    }

    let text = String::from_utf8_lossy(&buffer);
    let lines: Vec<String> = text
        .lines()
        .take(PREVIEW_LINES)
        .map(|line| first_chars(&line.replace('\t', "    "), 300))
        .collect();

    (!lines.is_empty()).then(|| lines.join("\n"))
}

/// A short, human description of a file by its extension (Spotlight's "Kind").
pub fn file_kind(path: &Path, is_dir: bool) -> String {
    if is_dir {
        return "Folder".to_owned();
    }

    let extension = path
        .extension()
        .and_then(|ext| ext.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();

    match extension.as_str() {
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "svg" | "tif" | "tiff" | "avif" => {
            format!("{} image", extension.to_uppercase())
        }
        "pdf" => "PDF document".to_owned(),
        "md" | "markdown" => "Markdown document".to_owned(),
        "txt" | "log" => "Plain text".to_owned(),
        "doc" | "docx" | "odt" | "rtf" | "" => "Document".to_owned(),
        "xls" | "xlsx" | "ods" | "csv" => "Spreadsheet".to_owned(),
        "ppt" | "pptx" | "odp" => "Presentation".to_owned(),
        "zip" | "tar" | "gz" | "xz" | "bz2" | "zst" | "7z" | "rar" => "Archive".to_owned(),
        "mp3" | "flac" | "ogg" | "wav" | "m4a" | "opus" => "Audio".to_owned(),
        "mp4" | "mkv" | "webm" | "mov" | "avi" => "Video".to_owned(),
        "rs" | "py" | "js" | "ts" | "c" | "h" | "cpp" | "java" | "go" | "sh" | "css" | "html"
        | "sql" | "toml" | "yaml" | "yml" | "json" | "xml" => {
            format!("{} source", extension.to_uppercase())
        }
        other => format!("{} file", other.to_uppercase()),
    }
}

/// `~/Downloads` for `/home/me/Downloads`.
pub fn pretty_folder(dir: &Path) -> String {
    let home = aujar_config::platform::home_dir();

    pretty_folder_in(dir, home.as_deref())
}

pub fn pretty_folder_in(dir: &Path, home: Option<&Path>) -> String {
    match home.and_then(|home| dir.strip_prefix(home).ok()) {
        Some(rest) if rest.as_os_str().is_empty() => "~".to_owned(),
        Some(rest) => format!("~/{}", rest.display()),
        None => dir.display().to_string(),
    }
}

/// `meta:<size>:<modified>[:<items>]` from the daemon: a file's size in bytes and modification
/// time, and for a listed folder how many items it holds.
pub fn parse_file_meta(detail: &str) -> Option<(u64, u64, Option<u64>)> {
    let mut parts = detail.strip_prefix("meta:")?.splitn(3, ':');
    let size = parts.next()?.parse().ok()?;
    let modified = parts.next()?.parse().ok()?;
    let items = match parts.next() {
        Some(items) => Some(items.parse().ok()?),
        None => None,
    };

    Some((size, modified, items))
}

/// `1 item`, `8 items`; the daemon stops counting at 9,999.
pub fn items_label(items: u64) -> String {
    match items {
        1 => "1 item".to_owned(),
        9_999.. => "9,999+ items".to_owned(),
        _ => format!("{items} items"),
    }
}

/// The short line under a file's or folder's tile ("8 items", "57 KB"), which
/// [`describe_files`] keeps in the hit's `detail` as `caption:<text>`.
pub fn tile_caption(hit: &SearchHit) -> Option<&str> {
    hit.detail.as_deref()?.strip_prefix("caption:")
}

/// Word the daemon's file details for the row: "PDF document \u{b7} 57 KB \u{b7} yesterday 9:05 PM
/// \u{b7} ~/Downloads". Results from a daemon that sends no details stay as they are.
pub fn describe_files(hits: &mut [SearchHit]) {
    let now = now_secs();
    let now_stamp = local_stamp(now);

    for hit in hits
        .iter_mut()
        .filter(|hit| matches!(hit.kind.as_str(), "file" | "folder"))
    {
        let Some((size, modified, items)) = hit.detail.as_deref().and_then(parse_file_meta) else {
            continue;
        };

        let is_dir = hit.kind == "folder";
        let mut parts = vec![file_kind(Path::new(&hit.title), is_dir)];
        let caption = if is_dir {
            items.map(items_label)
        } else {
            Some(human_size(size))
        };

        if let Some(caption) = &caption {
            parts.push(caption.clone());
        }

        if modified > 0 {
            let age = Duration::from_secs(now.saturating_sub(modified));

            parts.push(copied_text(now_stamp, local_stamp(modified), age));
        }

        if let Some(folder) = hit.subtitle.take().filter(|folder| !folder.is_empty()) {
            parts.push(folder);
        }

        hit.subtitle = Some(parts.join(" \u{b7} "));
        hit.detail = caption.map(|caption| format!("caption:{caption}"));
    }
}

/// Open a file or folder with the desktop's default program.
pub fn open_path(path: &Path) {
    #[cfg(target_os = "macos")]
    let mut command = Command::new("open");

    #[cfg(target_os = "windows")]
    let mut command = {
        let mut command = Command::new("cmd");

        command.args(["/C", "start", ""]);
        super::no_console(&mut command);
        command
    };

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let mut command = Command::new("xdg-open");

    if let Ok(mut child) = command
        .arg(path)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
    {
        // Reaped on a thread so no zombie is left behind.
        std::thread::spawn(move || {
            let _ = child.wait();
        });
    }
}

/// Whether a file name is a picture Aujar shows and edits (PNG, JPEG, GIF, WebP, BMP).
pub fn is_image_name(name: &str) -> bool {
    Path::new(name)
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| {
            matches!(
                ext.to_ascii_lowercase().as_str(),
                "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp"
            )
        })
}

/// The query word that lists `folder` in the launcher: `in:` and the path with `%`,
/// whitespace and control characters percent-encoded, so it stays one word. The daemon reads
/// it back (`aujar_launcher`'s `files::folder_token`; a test on each side pins the format).
pub fn folder_token(folder: &Path) -> String {
    let text = folder.to_string_lossy();
    let mut token = String::with_capacity(text.len() + 3);

    token.push_str("in:");

    for c in text.chars() {
        if c == '%' || c.is_whitespace() || c.is_control() {
            let mut bytes = [0u8; 4];

            for byte in c.encode_utf8(&mut bytes).bytes() {
                token.push_str(&format!("%{byte:02X}"));
            }
        } else {
            token.push(c);
        }
    }

    token
}

/// Folders that must never go to the Trash from a click: the file system root and home.
pub fn is_protected_folder(path: &Path) -> bool {
    let home = aujar_config::platform::home_dir();

    path.parent().is_none() || home.as_deref() == Some(path)
}

/// Move `path` (a file or a whole folder) to the desktop's Trash, where it can be restored.
/// Blocking: run it off the UI thread. The error is a short sentence for the status line.
pub fn move_to_trash(path: &Path) -> Result<(), String> {
    if is_protected_folder(path) {
        return Err("That folder can't go to the Trash".to_owned());
    }

    if fs::symlink_metadata(path).is_err() {
        return Err("It's no longer there".to_owned());
    }

    trash_command(path)
}

#[cfg(target_os = "linux")]
fn trash_command(path: &Path) -> Result<(), String> {
    // GLib's `gio` is on nearly every desktop; `trash-put` (trash-cli) is the fallback.
    for (program, args) in [("gio", &["trash", "--"][..]), ("trash-put", &["--"][..])] {
        match Command::new(program).args(args).arg(path).output() {
            Ok(output) if output.status.success() => return Ok(()),
            Ok(output) => return Err(first_error_line(&output.stderr)),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error.to_string()),
        }
    }

    Err("No Trash tool found: install gio (libglib2.0-bin) or trash-cli".to_owned())
}

#[cfg(target_os = "macos")]
fn trash_command(path: &Path) -> Result<(), String> {
    let output = Command::new("osascript")
        .args([
            "-e",
            "on run argv",
            "-e",
            "tell application \"Finder\" to delete (POSIX file (item 1 of argv) as alias)",
            "-e",
            "end run",
        ])
        .arg(path)
        .output()
        .map_err(|error| error.to_string())?;

    if output.status.success() {
        Ok(())
    } else {
        Err(first_error_line(&output.stderr))
    }
}

#[cfg(target_os = "windows")]
fn trash_command(path: &Path) -> Result<(), String> {
    // The path travels in the environment, never inside the script text.
    let script = "Add-Type -AssemblyName Microsoft.VisualBasic; $p = $env:AUJAR_TRASH_PATH; \
                  if (Test-Path -LiteralPath $p -PathType Container) { \
                  [Microsoft.VisualBasic.FileIO.FileSystem]::DeleteDirectory($p, 'OnlyErrorDialogs', 'SendToRecycleBin') \
                  } else { \
                  [Microsoft.VisualBasic.FileIO.FileSystem]::DeleteFile($p, 'OnlyErrorDialogs', 'SendToRecycleBin') }";
    let output = super::no_console(&mut Command::new("powershell"))
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .env("AUJAR_TRASH_PATH", path)
        .output()
        .map_err(|error| error.to_string())?;

    if output.status.success() {
        Ok(())
    } else {
        Err(first_error_line(&output.stderr))
    }
}

#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
fn trash_command(_path: &Path) -> Result<(), String> {
    Err("Moving to the Trash isn't supported here".to_owned())
}

/// The first non-empty line a tool printed on failure, or a generic sentence.
fn first_error_line(stderr: &[u8]) -> String {
    String::from_utf8_lossy(stderr)
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .map_or_else(|| "Couldn't move it to the Trash".to_owned(), str::to_owned)
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folder_token_matches_the_daemons_format() {
        // Same expectation as aujar_launcher's files tests: keep the two in step.
        let folder = Path::new("/home/u/My Files/100% done\ttab");

        assert_eq!(
            folder_token(folder),
            "in:/home/u/My%20Files/100%25%20done%09tab"
        );
    }

    #[test]
    fn root_and_home_never_go_to_the_trash() {
        assert!(is_protected_folder(Path::new("/")));

        if let Some(home) = aujar_config::platform::home_dir() {
            assert!(is_protected_folder(&home));
        }

        assert!(!is_protected_folder(Path::new("/tmp/aujar-some-file.txt")));
        assert!(move_to_trash(Path::new("/")).is_err());
        assert!(move_to_trash(Path::new("/definitely/not/here.txt")).is_err());
    }

    #[test]
    fn file_details_become_a_readable_subtitle() {
        assert_eq!(parse_file_meta("meta:1234:99"), Some((1234, 99, None)));
        assert_eq!(parse_file_meta("meta:x:99"), None);
        assert_eq!(parse_file_meta("group:Internet"), None);
        assert_eq!(parse_file_meta("meta:0:99:8"), Some((0, 99, Some(8))));
        assert_eq!(parse_file_meta("meta:0:99:x"), None);
        assert_eq!(items_label(1), "1 item");
        assert_eq!(items_label(0), "0 items");
        assert_eq!(items_label(9_999), "9,999+ items");

        let hit = |kind: &str, title: &str, detail: Option<&str>| SearchHit {
            id: format!("files:open:/home/u/Downloads/{title}"),
            title: title.into(),
            subtitle: Some("~/Downloads".into()),
            kind: kind.into(),
            score: 0,
            icon: None,
            detail: detail.map(str::to_owned),
            weather: None,
            quote: None,
        };

        let mut hits = vec![
            hit("file", "invoice.pdf", Some("meta:58368:0")),
            hit("folder", "Receipts", Some("meta:0:0")),
            hit("folder", "Albums", Some("meta:0:0:8")),
            hit("file", "old.txt", None),
            hit("application", "Firefox", Some("meta:1:1")),
        ];

        describe_files(&mut hits);

        // No date when the daemon does not know one (0); a folder has no size.
        assert_eq!(
            hits[0].subtitle.as_deref(),
            Some("PDF document \u{b7} 57.0 KB \u{b7} ~/Downloads")
        );
        assert_eq!(tile_caption(&hits[0]), Some("57.0 KB"));
        assert_eq!(
            hits[1].subtitle.as_deref(),
            Some("Folder \u{b7} ~/Downloads")
        );
        assert_eq!(tile_caption(&hits[1]), None);
        // A listed folder says how many items it holds, in the row and under its tile.
        assert_eq!(
            hits[2].subtitle.as_deref(),
            Some("Folder \u{b7} 8 items \u{b7} ~/Downloads")
        );
        assert_eq!(tile_caption(&hits[2]), Some("8 items"));

        // Without details (an older daemon) or for other kinds, nothing changes.
        assert_eq!(hits[3].subtitle.as_deref(), Some("~/Downloads"));
        assert_eq!(hits[4].detail.as_deref(), Some("meta:1:1"));

        // A recent file gets a date in words.
        let mut recent = vec![hit(
            "file",
            "a.png",
            Some(&format!("meta:2048:{}", now_secs().saturating_sub(30))),
        )];

        describe_files(&mut recent);

        assert_eq!(
            recent[0].subtitle.as_deref(),
            Some("PNG image \u{b7} 2.0 KB \u{b7} just now \u{b7} ~/Downloads")
        );
    }

    #[test]
    fn folders_are_shown_with_a_tilde() {
        let home = Some(Path::new("/home/u"));

        assert_eq!(
            pretty_folder_in(Path::new("/home/u/Downloads/x"), home),
            "~/Downloads/x"
        );
        assert_eq!(pretty_folder_in(Path::new("/home/u"), home), "~");
        assert_eq!(pretty_folder_in(Path::new("/mnt/data"), home), "/mnt/data");
        assert_eq!(pretty_folder_in(Path::new("/home/u/a"), None), "/home/u/a");
    }
}

// endregion: --- Tests
