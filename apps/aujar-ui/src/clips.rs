//! The clipboard history as the UI keeps it: [`ClipHistory`] holds the entries (from
//! `aujar_clipboard`), saves them when "Remember after logout" is on, and turns clipboard
//! contents into entries and back.
//!
//! * A picture is saved as a file (named after its content, so the same picture copied twice is
//!   one entry) in the history's `images/` folder: `~/.local/state/aujar/clipboard` when the
//!   history is remembered, `~/.cache/aujar/clips` (emptied at start) when it is not.
//! * Files copied in the file manager also put their paths on the clipboard as text. When every
//!   line of a text names something that exists, the entry is shown as those files.
//! * Nothing is recorded until the user has allowed it (asked the first time the clipboard
//!   view opens; someone who already has a saved history counts as having allowed it).
//! * Nothing is recorded while recording is paused, from an excluded application, or (through
//!   the GNOME Shell extension) when a password manager marks the copy as secret.

use std::{
    fs,
    path::{Path, PathBuf},
};

use aujar_clipboard::{Entry, History, Limits, Store};
use aujar_config::Settings;
use gpui::{ClipboardEntry, ClipboardItem, ImageFormat};

use crate::support::time::now_secs;

/// One history entry (text, files or a picture).
pub type ClipEntry = Entry;

/// Recording is paused ("Pause" in the clipboard view): nothing new is recorded until it is
/// resumed or the UI restarts.
pub static PAUSED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn paused() -> bool {
    PAUSED.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn set_paused(paused: bool) {
    PAUSED.store(paused, std::sync::atomic::Ordering::Relaxed);
}

/// Save the answer to "Allow Clipboard History?" (touching nothing else in the settings).
pub fn allow_recording(allowed: bool) {
    let mut settings = Settings::load_or_default();

    settings.clipboard.allowed = Some(allowed);

    if let Err(error) = settings.save() {
        tracing::warn!(%error, "could not save the clipboard permission");
    }
}

/// The history and where it is kept.
pub struct ClipHistory {
    history: History,
    store: Store,
    remember: bool,
}

/// The history as the settings say (see [`ClipHistory::open`]).
impl Default for ClipHistory {
    fn default() -> Self {
        Self::open()
    }
}

impl ClipHistory {
    /// The history as the settings say: read back from disk when remembered, else empty (and
    /// the pictures of an earlier session deleted).
    pub fn open() -> Self {
        let settings = Settings::load_or_default();
        let remember = settings.clipboard.remember;

        if remember {
            let store = Store::new(remembered_dir());
            let mut history = store.load();
            let gone = history.trim(limits(), now_secs());

            store.forget(&gone);
            store.forget_unused(&history);

            // A history from before Aujar asked: whoever built it allowed it already.
            if settings.clipboard.allowed.is_none() && history.shown().next().is_some() {
                allow_recording(true);
            }

            Self {
                history,
                store,
                remember,
            }
        } else {
            // "Remember" was switched off: what an earlier run saved goes too.
            Store::new(remembered_dir()).wipe();

            let store = Store::new(session_dir());

            store.wipe();

            Self {
                history: History::default(),
                store,
                remember,
            }
        }
    }

    /// The entries in the order the launcher lists them: pinned first, then newest first.
    pub fn snapshot(&self) -> Vec<ClipEntry> {
        self.history.shown().cloned().collect()
    }

    /// Whatever is on the clipboard joins the history: text (or the paths of copied files),
    /// else a picture.
    pub fn capture(&mut self, item: &ClipboardItem) {
        match item.text().filter(|text| !text.trim().is_empty()) {
            Some(text) => self.add_text(text, None),
            None => {
                if let Some((bytes, extension)) = picture_of(item) {
                    self.add_picture(&bytes, extension, None);
                }
            }
        }
    }

    /// A copied text, from `app` when known.
    pub fn add_text(&mut self, text: String, app: Option<String>) {
        // Passwords copied from the vault, and the empty text that later replaces them.
        if text.is_empty() || aujar_mouse_borders::secret_copy::is_secret(&text) {
            return;
        }

        if self.refuses(app.as_deref()) {
            return;
        }

        self.add(Entry::text(text, now_secs(), app));
    }

    /// A copied picture's bytes (`png`, `jpg`, ...).
    pub fn add_picture(&mut self, bytes: &[u8], extension: &str, app: Option<String>) {
        if self.refuses(app.as_deref()) {
            return;
        }

        if let Some(picture) = self.store.save_image(bytes, extension) {
            self.add(Entry::picture(picture, now_secs(), app));
        }
    }

    fn refuses(&self, app: Option<&str>) -> bool {
        if paused() {
            return true;
        }

        let clipboard = Settings::load_or_default().clipboard;

        !clipboard.allowed() || app.is_some_and(|app| clipboard.excludes(app))
    }

    fn add(&mut self, entry: Entry) {
        // The same picture is the same file: do not delete it when its old entry makes way.
        let file = entry.image.as_ref().map(|picture| picture.file.clone());
        let mut gone = self.history.add(entry, limits(), now_secs());

        gone.retain(|old| old.image.as_ref().map(|picture| &picture.file) != file.as_ref());
        self.store.forget(&gone);
        self.save();
    }

    pub fn remove(&mut self, text: &str) {
        if let Some(entry) = self.history.remove(text) {
            self.store.forget(std::slice::from_ref(&entry));
            self.save();
        }
    }

    pub fn set_pinned(&mut self, text: &str, pinned: bool) {
        if self.history.set_pinned(text, pinned) {
            self.save();
        }
    }

    /// The entry with text `old` edited by hand to `new`.
    pub fn replace_text(&mut self, old: &str, new: &str) {
        if self.history.replace_text(old, new) {
            self.save();
        }
    }

    /// Name the entry with this text (empty: no name).
    pub fn set_title(&mut self, text: &str, title: &str) {
        if self.history.set_title(text, title) {
            self.save();
        }
    }

    /// "Clear history": everything but the pinned entries.
    pub fn clear(&mut self) {
        let gone = self.history.clear(true);

        self.store.forget(&gone);
        self.save();
    }

    fn save(&self) {
        if self.remember {
            if let Err(error) = self.store.save(&self.history) {
                tracing::warn!(%error, "could not save the clipboard history");
            }
        }
    }
}

/// Where a remembered history lives.
fn remembered_dir() -> PathBuf {
    aujar_config::platform::state_dir().join("clipboard")
}

/// Where this session's pictures live when the history is not remembered.
fn session_dir() -> PathBuf {
    crate::support::files::cache_dir().join("clips")
}

fn limits() -> Limits {
    let settings = Settings::load_or_default().clipboard;

    Limits {
        max_entries: settings.max_entries as usize,
        max_images: settings.max_images as usize,
        keep_days: u64::from(settings.keep_days),
    }
}

/// The picture on the clipboard, as bytes and an extension.
fn picture_of(item: &ClipboardItem) -> Option<(Vec<u8>, &'static str)> {
    item.entries().iter().find_map(|entry| match entry {
        ClipboardEntry::Image(image) => {
            let extension = match image.format {
                ImageFormat::Png => "png",
                ImageFormat::Jpeg => "jpg",
                ImageFormat::Webp => "webp",
                ImageFormat::Gif => "gif",
                ImageFormat::Bmp => "bmp",
                _ => return None,
            };

            Some((image.bytes.clone(), extension))
        }
        _ => None,
    })
}

/// What goes back on the clipboard for a picture entry: the picture itself, read from its file.
pub fn picture_item(file: &Path, extension: &str) -> Option<ClipboardItem> {
    let format = match extension {
        "png" => ImageFormat::Png,
        "jpg" | "jpeg" => ImageFormat::Jpeg,
        "webp" => ImageFormat::Webp,
        "gif" => ImageFormat::Gif,
        "bmp" => ImageFormat::Bmp,
        _ => return None,
    };
    let bytes = fs::read(file).ok()?;

    Some(ClipboardItem::new_image(&gpui::Image::from_bytes(
        format, bytes,
    )))
}

/// A copy of more files than this is shown as plain text.
const MAX_FILES: usize = 50;

/// What a history entry shows as.
pub enum ClipView<'a> {
    Text,
    Image(&'a aujar_clipboard::Picture),
    /// Files copied in the file manager.
    Files(Vec<PathBuf>),
}

pub fn clip_view(clip: &ClipEntry) -> ClipView<'_> {
    if let Some(image) = &clip.image {
        return ClipView::Image(image);
    }

    let files = clip_files(&clip.text);

    if files.is_empty() {
        ClipView::Text
    } else {
        ClipView::Files(files)
    }
}

/// `PNG` for `png`, and so on.
pub fn image_label(extension: &str) -> &'static str {
    match extension {
        "png" => "PNG",
        "jpg" | "jpeg" => "JPEG",
        "webp" => "WebP",
        "gif" => "GIF",
        "bmp" => "BMP",
        _ => "Image",
    }
}

fn hex(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

/// `a b/c` for `a%20b%2Fc`. A `%` that is not followed by two hex digits is kept as it is.
pub fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;

    while index < bytes.len() {
        let pair = if bytes[index] == b'%' && index + 2 < bytes.len() {
            hex(bytes[index + 1]).zip(hex(bytes[index + 2]))
        } else {
            None
        };

        if let Some((high, low)) = pair {
            out.push(high * 16 + low);
            index += 3;
        } else {
            out.push(bytes[index]);
            index += 1;
        }
    }

    String::from_utf8_lossy(&out).into_owned()
}

/// The files a clipboard text names: every line is an absolute path or a `file://` address of
/// something that exists. Empty when the text is anything else.
pub fn clip_files(text: &str) -> Vec<PathBuf> {
    let lines: Vec<&str> = text
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect();

    if lines.is_empty() || lines.len() > MAX_FILES {
        return Vec::new();
    }

    let mut paths = Vec::with_capacity(lines.len());

    for line in lines {
        let path = match line.strip_prefix("file://") {
            Some(rest) => PathBuf::from(file_url_path(&percent_decode(rest))),
            None => PathBuf::from(line),
        };

        if !path.is_absolute() || !path.exists() {
            return Vec::new();
        }

        paths.push(path);
    }

    paths
}

/// The path part of a `file://` address. On Windows `file:///C:/x` names `C:/x`, not `/C:/x`.
fn file_url_path(rest: &str) -> &str {
    #[cfg(windows)]
    if let Some(drive) = rest.strip_prefix('/') {
        if drive.as_bytes().get(1) == Some(&b':') {
            return drive;
        }
    }

    rest
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A fresh temporary directory.
    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "aujar-clips-test-{name}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));

        fs::create_dir_all(&dir).unwrap();

        dir
    }

    #[test]
    fn percent_signs_are_decoded_where_they_make_sense() {
        assert_eq!(percent_decode("a%20b%2Fc"), "a b/c");
        assert_eq!(percent_decode("%C3%A9"), "\u{e9}");
        assert_eq!(percent_decode("plain"), "plain");
        // Not followed by two hex digits: kept.
        assert_eq!(percent_decode("100%"), "100%");
        assert_eq!(percent_decode("a%zzb"), "a%zzb");
        assert_eq!(percent_decode("%4"), "%4");
        assert_eq!(percent_decode(""), "");
    }

    #[test]
    fn copied_files_are_recognised_from_their_paths() {
        let dir = temp_dir("files");
        let plain = dir.join("report.pdf");
        let spaced = dir.join("My Book.epub");

        fs::write(&plain, b"x").unwrap();
        fs::write(&spaced, b"y").unwrap();

        // One path.
        assert_eq!(
            clip_files(&plain.to_string_lossy()),
            std::slice::from_ref(&plain)
        );

        // Several, one per line, as paths and as addresses (spaces encoded).
        let text = format!(
            "{}\nfile://{}\n",
            plain.display(),
            spaced.to_string_lossy().replace(' ', "%20")
        );

        assert_eq!(clip_files(&text), [plain.clone(), spaced.clone()]);

        // Anything that is not wholly existing files is plain text.
        assert!(clip_files("hello world").is_empty());
        assert!(clip_files(&format!("{}\nhello", plain.display())).is_empty());
        assert!(clip_files(&format!("{}\n/no/such/file", plain.display())).is_empty());
        assert!(clip_files("relative/path.txt").is_empty());
        assert!(clip_files("").is_empty());
        assert!(clip_files("   \n  ").is_empty());
        assert!(clip_files("file://remotehost/some/file").is_empty());

        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn file_addresses_name_their_path() {
        assert_eq!(file_url_path("/home/me/a.txt"), "/home/me/a.txt");

        #[cfg(windows)]
        assert_eq!(file_url_path("/C:/Users/me/a.txt"), "C:/Users/me/a.txt");
    }

    #[test]
    fn a_very_long_list_is_not_treated_as_files() {
        let dir = temp_dir("many");
        let file = dir.join("a.txt");

        fs::write(&file, b"x").unwrap();

        let line = file.to_string_lossy().into_owned();
        let many = vec![line; MAX_FILES + 1].join("\n");

        assert!(clip_files(&many).is_empty());
        assert_eq!(
            clip_files(&vec![file.to_string_lossy().into_owned(); 3].join("\n")).len(),
            3
        );

        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn picture_formats_have_labels() {
        assert_eq!(image_label("png"), "PNG");
        assert_eq!(image_label("jpg"), "JPEG");
        assert_eq!(image_label("webp"), "WebP");
        assert_eq!(image_label("gif"), "GIF");
        assert_eq!(image_label("bmp"), "BMP");
        assert_eq!(image_label("tiff"), "Image");
    }
}
