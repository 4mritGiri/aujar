//! Clipboard entries that are more than text: a copied picture, or files copied in the file
//! manager.
//!
//! * A picture is saved into Aujar's cache (`<cache>/aujar/clips/<hash>.<ext>`) so the history can
//!   show it as a thumbnail; the clipboard item itself stays in memory to copy it back. The saved
//!   files belong to this session only (the history is never written to disk): they are deleted
//!   when the UI starts, when an entry goes, and on "Clear history".
//! * Files copied in the file manager also put their paths on the clipboard as text. When every
//!   line of a text names something that exists, the entry is shown as those files.

use std::{
    collections::hash_map::DefaultHasher,
    fs,
    hash::{Hash, Hasher},
    path::{Path, PathBuf},
};

use gpui::{ClipboardEntry, ClipboardItem, ImageFormat};

use crate::support::time::now_secs;

/// A copied picture: the clipboard item itself (to copy it back) and the file it was saved as
/// (to show it).
#[derive(Clone)]
pub struct ClipImage {
    pub item: ClipboardItem,
    pub file: PathBuf,
    pub extension: &'static str,
    pub size: u64,
}

/// One clipboard history entry. A picture has its path as `text`, so the same picture copied
/// twice is one entry.
#[derive(Clone)]
pub struct ClipEntry {
    pub text: String,
    /// Unix time in seconds.
    pub copied_at: u64,
    pub image: Option<ClipImage>,
}

/// What a history entry shows as.
pub enum ClipView<'a> {
    Text,
    Image(&'a ClipImage),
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

/// The largest picture kept in the history.
pub const MAX_IMAGE_BYTES: usize = 12 * 1024 * 1024;

/// How many pictures the history keeps; older ones are forgotten first.
pub const MAX_IMAGES: usize = 8;

/// A copy of more files than this is shown as plain text.
const MAX_FILES: usize = 50;

/// Where the pictures are saved.
pub fn dir() -> PathBuf {
    crate::support::files::cache_dir().join("clips")
}

/// Delete every saved picture.
pub fn clear_saved() {
    let _ = fs::remove_dir_all(dir());
}

/// The file a picture is saved as: named after its content, so the same picture copied twice is
/// one file.
pub fn image_path(bytes: &[u8], extension: &str) -> PathBuf {
    let mut hasher = DefaultHasher::new();

    bytes.hash(&mut hasher);

    dir().join(format!("{:016x}.{extension}", hasher.finish()))
}

/// Save a picture at `path` (made by [`image_path`]). `true` when the file exists afterwards.
pub fn save_image(path: &Path, bytes: &[u8]) -> bool {
    if path.is_file() {
        return true;
    }

    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }

    // Written under another name and renamed, so a half-written picture is never shown.
    let part = path.with_extension("part");

    if fs::write(&part, bytes).is_ok() && fs::rename(&part, path).is_ok() {
        return true;
    }

    let _ = fs::remove_file(&part);

    false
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

/// Newest first, de-duplicated, bounded. Memory only: never written to disk.
pub fn push_clip(clips: &mut Vec<ClipEntry>, text: String) {
    let text = text.trim().to_owned();

    if text.is_empty() || text.chars().count() > 4000 {
        return;
    }

    // Copying the same text again moves it to the top with the new time.
    clips.retain(|existing| existing.text != text);
    clips.insert(
        0,
        ClipEntry {
            text,
            copied_at: now_secs(),
            image: None,
        },
    );
    trim_clips(clips);
}

/// Forget an entry's saved picture, if it has one.
pub fn forget_clip(clip: &ClipEntry) {
    if let Some(image) = &clip.image {
        let _ = fs::remove_file(&image.file);
    }
}

/// At most 50 entries, of which at most `MAX_IMAGES` are pictures; the oldest go first.
pub fn trim_clips(clips: &mut Vec<ClipEntry>) {
    let mut images = 0;

    for clip in std::mem::take(clips) {
        let too_many_images = clip.image.is_some() && {
            images += 1;
            images > MAX_IMAGES
        };

        if clips.len() >= 50 || too_many_images {
            forget_clip(&clip);
        } else {
            clips.push(clip);
        }
    }
}

/// A picture on the clipboard joins the history, saved as a file for its thumbnail.
pub fn push_clip_image(clips: &mut Vec<ClipEntry>, item: ClipboardItem) {
    let picture = item.entries().iter().find_map(|entry| match entry {
        ClipboardEntry::Image(image) => {
            let extension = match image.format {
                ImageFormat::Png => "png",
                ImageFormat::Jpeg => "jpg",
                ImageFormat::Webp => "webp",
                ImageFormat::Gif => "gif",
                ImageFormat::Bmp => "bmp",
                _ => return None,
            };

            let big = image.bytes.is_empty() || image.bytes.len() > MAX_IMAGE_BYTES;
            let file = image_path(&image.bytes, extension);

            (!big && save_image(&file, &image.bytes)).then_some((
                extension,
                file,
                image.bytes.len() as u64,
            ))
        }
        _ => None,
    });

    let Some((extension, file, size)) = picture else {
        return;
    };

    let text = file.to_string_lossy().into_owned();

    // The same picture copied again moves to the top; its file is the same one.
    clips.retain(|existing| existing.text != text);
    clips.insert(
        0,
        ClipEntry {
            text,
            copied_at: now_secs(),
            image: Some(ClipImage {
                item,
                file,
                extension,
                size,
            }),
        },
    );
    trim_clips(clips);
}

/// Whatever is on the clipboard joins the history: text (or the paths of copied files), else a
/// picture.
pub fn capture_clip(clips: &mut Vec<ClipEntry>, item: ClipboardItem) {
    match item.text().filter(|text| !text.trim().is_empty()) {
        Some(text) => push_clip(clips, text),
        None => push_clip_image(clips, item),
    }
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
    fn pictures_are_saved_once_under_a_name_from_their_content() {
        let first = image_path(b"picture one", "png");
        let same = image_path(b"picture one", "png");
        let other = image_path(b"picture two", "png");

        assert_eq!(first, same);
        assert_ne!(first, other);
        assert_eq!(first.extension().and_then(|e| e.to_str()), Some("png"));
        assert!(first.starts_with(dir()));

        // Saving goes to a path we choose: use a temporary one so no real cache is touched.
        let tmp = temp_dir("save");
        let path = tmp.join("a.png");

        assert!(save_image(&path, b"abc"));
        assert_eq!(fs::read(&path).unwrap(), b"abc");

        // Already there: kept, not rewritten.
        assert!(save_image(&path, b"different"));
        assert_eq!(fs::read(&path).unwrap(), b"abc");

        // No half-written file is left behind.
        assert!(!tmp.join("a.part").exists());

        let _ = fs::remove_dir_all(tmp);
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

    #[test]
    fn pushing_a_copy_again_moves_it_to_the_top_with_a_new_time() {
        let mut clips = vec![
            ClipEntry {
                text: "two".into(),
                copied_at: 200,
                image: None,
            },
            ClipEntry {
                text: "one".into(),
                copied_at: 100,
                image: None,
            },
        ];

        push_clip(&mut clips, "  one \n".into());

        let texts: Vec<&str> = clips.iter().map(|clip| clip.text.as_str()).collect();

        assert_eq!(texts, ["one", "two"]);
        assert!(clips[0].copied_at >= 200);

        push_clip(&mut clips, "   ".into());
        assert_eq!(clips.len(), 2);
    }
}
