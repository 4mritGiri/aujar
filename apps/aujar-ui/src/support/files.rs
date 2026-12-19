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

pub fn cache_dir() -> PathBuf {
    std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".cache")))
        .unwrap_or_else(|| PathBuf::from("/tmp"))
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
    let home = std::env::var_os("HOME").map(PathBuf::from);

    pretty_folder_in(dir, home.as_deref())
}

pub fn pretty_folder_in(dir: &Path, home: Option<&Path>) -> String {
    match home.and_then(|home| dir.strip_prefix(home).ok()) {
        Some(rest) if rest.as_os_str().is_empty() => "~".to_owned(),
        Some(rest) => format!("~/{}", rest.display()),
        None => dir.display().to_string(),
    }
}

/// `meta:<size>:<modified>` from the daemon: a file's size in bytes and modification time.
pub fn parse_file_meta(detail: &str) -> Option<(u64, u64)> {
    let (size, modified) = detail.strip_prefix("meta:")?.split_once(':')?;

    Some((size.parse().ok()?, modified.parse().ok()?))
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
        let Some((size, modified)) = hit.detail.as_deref().and_then(parse_file_meta) else {
            continue;
        };

        let is_dir = hit.kind == "folder";
        let mut parts = vec![file_kind(Path::new(&hit.title), is_dir)];

        if !is_dir {
            parts.push(human_size(size));
        }

        if modified > 0 {
            let age = Duration::from_secs(now.saturating_sub(modified));

            parts.push(copied_text(now_stamp, local_stamp(modified), age));
        }

        if let Some(folder) = hit.subtitle.take().filter(|folder| !folder.is_empty()) {
            parts.push(folder);
        }

        hit.subtitle = Some(parts.join(" \u{b7} "));
        hit.detail = None;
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

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_details_become_a_readable_subtitle() {
        assert_eq!(parse_file_meta("meta:1234:99"), Some((1234, 99)));
        assert_eq!(parse_file_meta("meta:x:99"), None);
        assert_eq!(parse_file_meta("group:Internet"), None);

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
            hit("file", "old.txt", None),
            hit("application", "Firefox", Some("meta:1:1")),
        ];

        describe_files(&mut hits);

        // No date when the daemon does not know one (0); a folder has no size.
        assert_eq!(
            hits[0].subtitle.as_deref(),
            Some("PDF document \u{b7} 57.0 KB \u{b7} ~/Downloads")
        );
        assert_eq!(hits[0].detail, None);
        assert_eq!(
            hits[1].subtitle.as_deref(),
            Some("Folder \u{b7} ~/Downloads")
        );

        // Without details (an older daemon) or for other kinds, nothing changes.
        assert_eq!(hits[2].subtitle.as_deref(), Some("~/Downloads"));
        assert_eq!(hits[3].detail.as_deref(), Some("meta:1:1"));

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
