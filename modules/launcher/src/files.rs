//! File and folder search over a background-built in-memory name index.
//!
//! Besides names, the index knows modification times and the desktop's "recently used" list,
//! so these work: `report`, `kind:pdf`, `kind:pdf invoice`, `kind:image`, `ext:rs`,
//! `kind:folder`, and `kind:recent` (your file history).
//!
//! `in:<folder>` lists one folder's contents instead (the launcher's folder browsing), read
//! afresh from the disk; the other filters and the text narrow it. The folder is encoded by
//! [`folder_token`] so the query stays one word.
//!
//! Only paths in the index or inside the indexed roots can be opened, so a result id can never
//! be forged into "open an arbitrary path".

use crate::{
    model::{LaunchSpec, Provider, ResultKind, SearchResult},
    recent,
};
use std::{
    collections::HashMap,
    fs,
    path::{Component, Path, PathBuf},
    sync::{Arc, RwLock},
    time::{Duration, UNIX_EPOCH},
};

/// Hard cap so a huge home directory cannot exhaust memory.
const MAX_ENTRIES: usize = 150_000;
/// How often the index is rebuilt.
const REFRESH: Duration = Duration::from_secs(300);
/// Maximum files/folders returned for one query.
const MAX_RESULTS: usize = 8;

/// A search with a `kind:` filter is a listing (the Files view): it may fill the UI's list,
/// which asks for it in pages as you scroll (the search's limit cuts it).
const LIST_MAX: usize = 2000;

/// Most entries one folder listing (`in:<folder>`) returns (paged like `LIST_MAX`).
const FOLDER_MAX: usize = 2000;

const SKIPPED_DIRS: [&str; 8] = [
    "node_modules",
    "target",
    "__pycache__",
    "venv",
    ".git",
    "site-packages",
    "build",
    "dist",
];

#[derive(Debug, Clone)]
struct Entry {
    path: PathBuf,
    name: String,
    name_lower: String,
    is_dir: bool,
    /// Last modification, Unix seconds (0 when unknown).
    modified: u64,
    /// Last use according to the desktop's recent-files list, Unix seconds.
    recent: Option<u64>,
}

impl Entry {
    fn extension(&self) -> &str {
        if self.is_dir {
            return "";
        }

        self.name_lower.rsplit_once('.').map_or("", |(_, ext)| ext)
    }

    /// Newest of "modified" and "recently used": what "latest" means to a person.
    fn activity(&self) -> u64 {
        self.modified.max(self.recent.unwrap_or(0))
    }
}

/// What a `kind:` / `ext:` token asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Filter {
    Folder,
    Recent,
    /// `kind:file`: every file and folder (so a typed name is searched with a longer list).
    Any,
    Extensions(Vec<String>),
    /// `in:<folder>`: that folder's contents.
    In(PathBuf),
}

/// The `in:` token for `folder`: `%`, whitespace and control characters are percent-encoded so
/// a path with spaces stays one word of the query.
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

/// The folder an `in:` token names (the part after `in:`), or `None` when it is not a
/// well-formed absolute path.
fn decode_folder(encoded: &str) -> Option<PathBuf> {
    let raw = encoded.as_bytes();
    let mut bytes = Vec::with_capacity(raw.len());
    let mut index = 0;

    while index < raw.len() {
        if raw[index] == b'%' {
            let hex = encoded.get(index + 1..index + 3)?;

            bytes.push(u8::from_str_radix(hex, 16).ok()?);
            index += 3;
        } else {
            bytes.push(raw[index]);
            index += 1;
        }
    }

    let path = PathBuf::from(String::from_utf8(bytes).ok()?);

    path.is_absolute().then_some(path)
}

fn extensions(list: &[&str]) -> Filter {
    Filter::Extensions(list.iter().map(|ext| (*ext).to_owned()).collect())
}

fn kind_filter(name: &str) -> Filter {
    match name {
        "folder" | "folders" | "directory" | "dir" => Filter::Folder,
        "recent" | "history" => Filter::Recent,
        "file" | "files" | "any" | "all" => Filter::Any,
        "pdf" => extensions(&["pdf"]),
        "image" | "images" | "photo" | "picture" => {
            extensions(&["png", "jpg", "jpeg", "gif", "webp", "svg", "bmp", "heic"])
        }
        "document" | "documents" | "doc" => extensions(&[
            "pdf", "doc", "docx", "odt", "txt", "md", "rtf", "ppt", "pptx", "odp", "xls", "xlsx",
            "ods", "csv",
        ]),
        "audio" | "music" => extensions(&["mp3", "flac", "wav", "ogg", "m4a", "opus"]),
        "video" | "movie" => extensions(&["mp4", "mkv", "webm", "mov", "avi"]),
        "archive" | "zip" => extensions(&["zip", "tar", "gz", "xz", "7z", "rar", "bz2", "zst"]),
        "code" | "source" => extensions(&[
            "rs", "py", "js", "ts", "c", "h", "cpp", "go", "java", "sh", "toml", "json", "yaml",
            "yml", "html", "css",
        ]),
        other => Filter::Extensions(vec![other.trim_start_matches('.').to_owned()]),
    }
}

/// Split `kind:pdf invoice` into `("invoice", [pdf filter])`.
fn parse_query(query: &str) -> (String, Vec<Filter>) {
    let mut text = Vec::new();
    let mut filters = Vec::new();

    for token in query.split_whitespace() {
        // The folder keeps its case; a malformed one lists nothing rather than everything.
        if let Some(encoded) = token.strip_prefix("in:") {
            filters.push(Filter::In(
                decode_folder(encoded).unwrap_or_else(|| PathBuf::from("/nonexistent/")),
            ));
            continue;
        }

        let lower = token.to_lowercase();

        match lower
            .strip_prefix("kind:")
            .or_else(|| lower.strip_prefix("type:"))
            .or_else(|| lower.strip_prefix("ext:"))
        {
            Some(name) if !name.is_empty() => filters.push(kind_filter(name)),
            _ => text.push(lower),
        }
    }

    (text.join(" "), filters)
}

fn matches_filters(entry: &Entry, filters: &[Filter]) -> bool {
    let mut wants_recent = false;
    let mut kinds = Vec::new();

    for filter in filters {
        match filter {
            Filter::Recent => wants_recent = true,
            // Where the entry is was settled by the listing itself.
            Filter::In(_) => {}
            other => kinds.push(other),
        }
    }

    if wants_recent && entry.recent.is_none() {
        return false;
    }

    // Several kinds mean "any of these".
    kinds.is_empty()
        || kinds.iter().any(|kind| match kind {
            Filter::Folder => entry.is_dir,
            Filter::Extensions(list) => list.iter().any(|ext| ext == entry.extension()),
            Filter::Any | Filter::Recent | Filter::In(_) => true,
        })
}

pub struct FilesProvider {
    index: Arc<RwLock<Vec<Entry>>>,
    /// The indexed roots: folders inside them may be browsed and their files opened.
    roots: Vec<PathBuf>,
    /// Where GNOME's gvfs shows connected network locations (`smb://`, `sftp://`, ...) as
    /// folders: browsable and openable like a root, never indexed.
    network: Option<PathBuf>,
}

/// Most items counted in one folder for its "N items" caption; beyond that the count stops.
pub const ITEMS_COUNT_MAX: usize = 9_999;

/// `$XDG_RUNTIME_DIR/gvfs`, where gvfs mounts network locations for every program to use.
pub fn network_root() -> Option<PathBuf> {
    if !cfg!(target_os = "linux") {
        return None;
    }

    std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|dir| dir.is_absolute())
        .map(|dir| dir.join("gvfs"))
}

/// How many items `folder` shows when browsed (hidden ones left out, as the listing does), up
/// to [`ITEMS_COUNT_MAX`]; `None` when it cannot be read.
fn count_items(folder: &Path) -> Option<usize> {
    let read_dir = fs::read_dir(folder).ok()?;

    Some(
        read_dir
            .flatten()
            .filter(|item| !item.file_name().to_string_lossy().starts_with('.'))
            .take(ITEMS_COUNT_MAX)
            .count(),
    )
}

/// `~` is the user's home: `HOME`, or `USERPROFILE` on Windows.
fn expand_home(root: &str) -> Option<PathBuf> {
    if root == "~" {
        return aujar_config::platform::home_dir();
    }

    if let Some(rest) = root.strip_prefix("~/") {
        return aujar_config::platform::home_dir().map(|home| home.join(rest));
    }

    let path = PathBuf::from(root);

    path.is_absolute().then_some(path)
}

fn make_entry(path: PathBuf, name: String, is_dir: bool, modified: u64) -> Entry {
    Entry {
        name_lower: name.to_lowercase(),
        name,
        path,
        is_dir,
        modified,
        recent: None,
    }
}

fn scan(roots: &[PathBuf], max_depth: usize) -> Vec<Entry> {
    let mut entries = Vec::new();
    let mut stack: Vec<(PathBuf, usize)> = roots.iter().cloned().map(|root| (root, 0)).collect();

    while let Some((dir, depth)) = stack.pop() {
        let Ok(read_dir) = fs::read_dir(&dir) else {
            continue;
        };

        for item in read_dir.flatten() {
            if entries.len() >= MAX_ENTRIES {
                return entries;
            }

            let name = item.file_name().to_string_lossy().into_owned();

            // Hidden files and well-known junk directories are noise in a launcher.
            if name.starts_with('.') || SKIPPED_DIRS.contains(&name.as_str()) {
                continue;
            }

            let Ok(file_type) = item.file_type() else {
                continue;
            };

            // Symlinks are skipped: no cycles, no escaping the roots.
            if file_type.is_symlink() {
                continue;
            }

            let is_dir = file_type.is_dir();
            let path = item.path();

            if is_dir && depth + 1 < max_depth {
                stack.push((path.clone(), depth + 1));
            }

            let modified = item
                .metadata()
                .ok()
                .and_then(|meta| meta.modified().ok())
                .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
                .map_or(0, |elapsed| elapsed.as_secs());

            entries.push(make_entry(path, name, is_dir, modified));
        }
    }

    entries
}

/// Mark (or add) the files from the desktop's recent-files list.
fn merge_recent(entries: &mut Vec<Entry>) {
    let recents = recent::read_recent_files();

    if recents.is_empty() {
        return;
    }

    let positions: HashMap<PathBuf, usize> = entries
        .iter()
        .enumerate()
        .map(|(position, entry)| (entry.path.clone(), position))
        .collect();

    for (path, stamp) in recents {
        match positions.get(&path) {
            Some(&position) => entries[position].recent = Some(stamp),
            None => {
                // Outside the indexed roots (or in a hidden directory): still your history.
                let Some(name) = path
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                else {
                    continue;
                };

                let mut entry = make_entry(path, name, false, 0);
                entry.recent = Some(stamp);
                entries.push(entry);
            }
        }
    }
}

impl FilesProvider {
    /// Start indexing `roots` (`~` allowed) on a background thread.
    pub fn new(roots: &[String], max_depth: usize) -> Self {
        let roots: Vec<PathBuf> = roots.iter().filter_map(|root| expand_home(root)).collect();
        let index = Arc::new(RwLock::new(Vec::new()));
        let shared = Arc::clone(&index);
        let scanned = roots.clone();

        let _ = std::thread::Builder::new()
            .name("aujar-files-index".into())
            .spawn(move || {
                loop {
                    let mut entries = scan(&scanned, max_depth);

                    merge_recent(&mut entries);

                    if let Ok(mut guard) = shared.write() {
                        *guard = entries;
                    }

                    // Sleep in short steps so the thread notices the provider is gone
                    // (it holds the only other reference) and exits.
                    let mut waited = Duration::ZERO;

                    while waited < REFRESH {
                        std::thread::sleep(Duration::from_secs(5));
                        waited += Duration::from_secs(5);

                        if Arc::strong_count(&shared) == 1 {
                            return;
                        }
                    }
                }
            });

        Self {
            index,
            roots,
            network: network_root(),
        }
    }

    #[cfg(test)]
    fn from_entries(entries: Vec<Entry>) -> Self {
        Self::with_roots(entries, vec![PathBuf::from("/home/u")])
    }

    #[cfg(test)]
    fn with_roots(entries: Vec<Entry>, roots: Vec<PathBuf>) -> Self {
        Self {
            index: Arc::new(RwLock::new(entries)),
            roots,
            network: None,
        }
    }

    /// Whether `path` lies inside one of the indexed roots (whole components; no `..`).
    fn in_roots(&self, path: &Path) -> bool {
        path.is_absolute()
            && path
                .components()
                .all(|part| !matches!(part, Component::ParentDir | Component::CurDir))
            && (self.roots.iter().any(|root| path.starts_with(root))
                || self
                    .network
                    .as_deref()
                    .is_some_and(|root| path.starts_with(root)))
    }

    fn on_network(&self, path: &Path) -> bool {
        self.network
            .as_deref()
            .is_some_and(|root| path.starts_with(root))
    }

    /// One folder's contents for `in:<folder>`: folders first, then A to Z, hidden files left
    /// out. Read from the disk each time, so it is never stale.
    fn list_folder(
        &self,
        folder: &Path,
        text: &str,
        filters: &[Filter],
        limit: usize,
    ) -> Vec<SearchResult> {
        if !self.in_roots(folder) {
            return Vec::new();
        }

        let Ok(read_dir) = fs::read_dir(folder) else {
            return Vec::new();
        };

        let mut entries: Vec<Entry> = read_dir
            .flatten()
            .filter_map(|item| {
                let name = item.file_name().to_string_lossy().into_owned();

                if name.starts_with('.') {
                    return None;
                }

                // Followed, so a link to a folder opens as a folder; broken links are left out.
                let meta = fs::metadata(item.path()).ok()?;
                let modified = meta
                    .modified()
                    .ok()
                    .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
                    .map_or(0, |elapsed| elapsed.as_secs());

                Some(make_entry(item.path(), name, meta.is_dir(), modified))
            })
            .filter(|entry| matches_filters(entry, filters))
            .filter(|entry| text.is_empty() || entry.name_lower.contains(text))
            .collect();

        entries.sort_by(|a, b| {
            b.is_dir
                .cmp(&a.is_dir)
                .then_with(|| a.name_lower.cmp(&b.name_lower))
                .then_with(|| a.name.cmp(&b.name))
        });
        // Only the page asked for is described (each folder's item count reads it).
        entries.truncate(FOLDER_MAX.min(limit));

        let count = entries.len() as u32;
        // Every folder says how many items it holds ("8 items"), as in a file manager; not on
        // a network location, where reading each folder would be slow.
        let count_inside = !self.on_network(folder);

        entries
            .iter()
            .enumerate()
            .map(|(order, entry)| {
                let items = (entry.is_dir && count_inside)
                    .then(|| count_items(&entry.path))
                    .flatten();

                to_result(
                    entry,
                    560 + (count - order as u32),
                    items,
                    self.network.as_deref(),
                )
            })
            .collect()
    }
}

/// The result for `entry`, with its size and date for the UI's subtitle ("57 KB, 3 days ago"):
/// `meta:<size>:<modified>`, and `:<items>` for a folder whose items were counted. A folder gets
/// its picture from the desktop's icon theme.
fn to_result(
    entry: &Entry,
    score: u32,
    items: Option<usize>,
    network: Option<&Path>,
) -> SearchResult {
    let meta = fs::metadata(&entry.path).ok();
    let size = match &meta {
        Some(meta) if !entry.is_dir => meta.len(),
        _ => 0,
    };
    let modified = meta
        .as_ref()
        .and_then(|meta| meta.modified().ok())
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map_or(entry.modified, |elapsed| elapsed.as_secs());

    SearchResult {
        id: format!("files:open:{}", entry.path.display()),
        title: entry.name.clone(),
        subtitle: Some(pretty_parent(&entry.path)),
        kind: if entry.is_dir {
            ResultKind::Folder
        } else {
            ResultKind::File
        },
        score,
        icon: if entry.is_dir {
            aujar_config::icon_theme::folder_icon(&entry.path, network)
        } else {
            None
        },
        detail: Some(match items {
            Some(items) => format!("meta:{size}:{modified}:{items}"),
            None => format!("meta:{size}:{modified}"),
        }),
        weather: None,
        quote: None,
    }
}

fn pretty_parent(path: &Path) -> String {
    let parent = path.parent().unwrap_or(path);

    // Compare whole path components: `/home/ann2` is not inside `/home/ann`.
    match std::env::var_os("HOME").map(PathBuf::from) {
        Some(home) if !home.as_os_str().is_empty() => match parent.strip_prefix(&home) {
            Ok(rest) if rest.as_os_str().is_empty() => "~".to_owned(),
            Ok(rest) => format!("~/{}", rest.display()),
            Err(_) => parent.display().to_string(),
        },
        _ => parent.display().to_string(),
    }
}

impl Provider for FilesProvider {
    fn id(&self) -> &'static str {
        "files"
    }

    fn search(&self, query: &str) -> Vec<SearchResult> {
        self.search_limited(query, usize::MAX)
    }

    fn search_limited(&self, query: &str, limit: usize) -> Vec<SearchResult> {
        let (text, filters) = parse_query(query);

        if let Some(folder) = filters.iter().find_map(|filter| match filter {
            Filter::In(folder) => Some(folder.clone()),
            _ => None,
        }) {
            return self.list_folder(&folder, &text, &filters, limit);
        }

        // Plain searches need two characters (and never fire for `10 km to mi`);
        // filters like `kind:pdf` may stand alone.
        if filters.is_empty() && (text.chars().count() < 2 || text.contains(" to ")) {
            return Vec::new();
        }

        let Ok(index) = self.index.read() else {
            return Vec::new();
        };

        let mut hits: Vec<(u64, usize)> = index
            .iter()
            .enumerate()
            .filter(|(_, entry)| matches_filters(entry, &filters))
            .filter(|(_, entry)| text.is_empty() || entry.name_lower.contains(&text))
            .map(|(position, entry)| {
                let rank = if text.is_empty() {
                    // Nothing typed: newest first.
                    entry.activity()
                } else {
                    let base: u64 = if entry.name_lower == text {
                        520
                    } else if entry.name_lower.starts_with(&text) {
                        480
                    } else {
                        380
                    };

                    // Shorter names, shallower paths and files you used recently win.
                    let brevity = 60u64.saturating_sub(entry.name.chars().count() as u64);
                    let depth = (entry.path.components().count() as u64).min(30);
                    let folder_bonus = if entry.is_dir { 10 } else { 0 };
                    let recent_bonus = if entry.recent.is_some() { 40 } else { 0 };

                    base + brevity + folder_bonus + recent_bonus - depth
                };

                (rank, position)
            })
            .collect();

        let max = if filters.is_empty() {
            MAX_RESULTS
        } else {
            LIST_MAX
        }
        .min(limit.max(1));

        // A broad query can match tens of thousands of names; only the best few matter, so
        // partition instead of sorting everything.
        if hits.len() > max {
            hits.select_nth_unstable_by(max - 1, |a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
            hits.truncate(max);
        }

        hits.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));

        let count = hits.len() as u32;

        hits.into_iter()
            .enumerate()
            // Results are already ordered; the score only has to keep that order and stay below
            // applications for plain searches. Only the few results shown are looked at.
            .map(|(order, (_, position))| {
                to_result(
                    &index[position],
                    560 + (count - order as u32),
                    None,
                    self.network.as_deref(),
                )
            })
            .collect()
    }

    fn resolve(&self, id: &str) -> Option<Result<LaunchSpec, String>> {
        let (reveal, path) = if let Some(path) = id.strip_prefix("files:open:") {
            (false, path)
        } else {
            (true, id.strip_prefix("files:reveal:")?)
        };

        let path = PathBuf::from(path);
        let indexed = self
            .index
            .read()
            .ok()?
            .iter()
            .any(|entry| entry.path == path);

        // A folder listing shows what is on the disk now, beyond the index's depth too.
        if !indexed && !(self.in_roots(&path) && fs::symlink_metadata(&path).is_ok()) {
            return None;
        }

        let name = path.file_name().map_or_else(
            || path.display().to_string(),
            |name| name.to_string_lossy().into_owned(),
        );
        let target = if reveal {
            path.parent().unwrap_or(&path).to_path_buf()
        } else {
            path.clone()
        };

        Some(Ok(LaunchSpec {
            title: name,
            program: aujar_config::platform::opener().to_owned(),
            args: vec![target.to_string_lossy().into_owned()],
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(path: &str, is_dir: bool, modified: u64, recent: Option<u64>) -> Entry {
        let path = PathBuf::from(path);
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        let mut entry = make_entry(path, name, is_dir, modified);
        entry.recent = recent;
        entry
    }

    fn provider() -> FilesProvider {
        FilesProvider::from_entries(vec![
            entry("/home/u/Documents/report.pdf", false, 100, None),
            entry("/home/u/Documents/reports", true, 50, None),
            entry("/home/u/Music/song.mp3", false, 10, None),
            entry("/home/u/Downloads/invoice.pdf", false, 300, Some(900)),
            entry("/home/u/Downloads/old.pdf", false, 5, None),
        ])
    }

    #[test]
    fn finds_by_substring() {
        let results = provider().search("report");

        assert_eq!(results.len(), 2);
        assert!(results.iter().any(|r| r.kind == ResultKind::Folder));
    }

    #[test]
    fn short_plain_queries_return_nothing() {
        assert!(provider().search("r").is_empty());
    }

    #[test]
    fn kind_filter_lists_newest_first_without_text() {
        let results = provider().search("kind:pdf");

        let titles: Vec<&str> = results.iter().map(|r| r.title.as_str()).collect();

        assert_eq!(titles, ["invoice.pdf", "report.pdf", "old.pdf"]);
    }

    #[test]
    fn kind_filter_combines_with_text() {
        let results = provider().search("kind:pdf old");

        assert_eq!(results.len(), 1);
        assert_eq!(results[0].title, "old.pdf");
    }

    #[test]
    fn recent_filter_is_file_history() {
        let results = provider().search("kind:recent");

        assert_eq!(results.len(), 1);
        assert_eq!(results[0].title, "invoice.pdf");
    }

    #[test]
    fn kind_file_matches_everything_and_lists_more_than_a_plain_search() {
        let many = FilesProvider::from_entries(
            (0..30)
                .map(|n| entry(&format!("/home/u/Documents/note{n}.txt"), false, n, None))
                .collect(),
        );

        // A plain search stops at 8; a `kind:` search is a listing.
        assert_eq!(many.search("note").len(), MAX_RESULTS);
        assert_eq!(many.search("kind:file note").len(), 30);
        assert_eq!(many.search("kind:file").len(), 30);

        // Folders count too.
        assert_eq!(provider().search("kind:file reports").len(), 1);
        assert_eq!(provider().search("kind:file").len(), 5);
    }

    #[test]
    fn results_carry_size_and_date_for_the_subtitle() {
        let dir = std::env::temp_dir().join(format!(
            "aujar-files-meta-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("sized.txt");
        fs::write(&file, vec![b'x'; 1234]).unwrap();

        let provider = FilesProvider::from_entries(vec![
            entry(file.to_str().unwrap(), false, 7, None),
            entry("/definitely/not/here/ghost.txt", false, 99, None),
        ]);

        let results = provider.search("kind:file");
        let detail = |title: &str| {
            results
                .iter()
                .find(|result| result.title == title)
                .and_then(|result| result.detail.clone())
                .unwrap()
        };

        // A real file: its true size; the date is whatever the file system says.
        let real = detail("sized.txt");
        let mut parts = real.strip_prefix("meta:").unwrap().split(':');

        assert_eq!(parts.next(), Some("1234"));
        assert!(parts.next().unwrap().parse::<u64>().unwrap() > 1_000_000_000);

        // A file that is gone: size unknown, the indexed date is kept.
        assert_eq!(detail("ghost.txt"), "meta:0:99");

        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn folder_and_extension_filters() {
        assert_eq!(provider().search("kind:folder").len(), 1);
        assert_eq!(provider().search("ext:mp3").len(), 1);
    }

    #[test]
    fn open_and_reveal_resolve_only_indexed_paths() {
        let provider = provider();

        let open = provider
            .resolve("files:open:/home/u/Music/song.mp3")
            .unwrap()
            .unwrap();
        assert_eq!(open.args, ["/home/u/Music/song.mp3"]);

        let reveal = provider
            .resolve("files:reveal:/home/u/Music/song.mp3")
            .unwrap()
            .unwrap();
        assert_eq!(reveal.args, ["/home/u/Music"]);

        assert!(provider.resolve("files:open:/etc/passwd").is_none());
    }

    #[test]
    fn home_prefix_matches_whole_components_only() {
        // Not asserting on the real HOME: only that a sibling-looking directory is untouched.
        let shown = pretty_parent(Path::new("/definitely-not-home/x/file.txt"));

        assert_eq!(shown, "/definitely-not-home/x");
    }

    #[test]
    fn many_matches_still_return_the_best_first() {
        let entries = (0..500)
            .map(|index| entry(&format!("/home/u/d/note{index}.txt"), false, index, None))
            .chain([entry("/home/u/note", false, 1, None)])
            .collect();
        let results = FilesProvider::from_entries(entries).search("note");

        assert_eq!(results.len(), MAX_RESULTS);
        assert_eq!(results[0].title, "note");
        assert!(
            results
                .windows(2)
                .all(|pair| pair[0].score >= pair[1].score)
        );
    }

    /// A fresh folder under the temp dir, removed by the caller.
    fn temp_folder(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "aujar-files-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn folder_token_round_trips_spaces_and_percents() {
        let folder = Path::new("/home/u/My Files/100% done\ttab");
        let token = folder_token(folder);

        assert_eq!(token, "in:/home/u/My%20Files/100%25%20done%09tab");
        assert_eq!(token.split_whitespace().count(), 1);
        assert_eq!(
            decode_folder(token.strip_prefix("in:").unwrap()).as_deref(),
            Some(folder)
        );

        // Not absolute, or broken escapes: nothing.
        assert!(decode_folder("relative").is_none());
        assert!(decode_folder("/a%2").is_none());
        assert!(decode_folder("/a%zz").is_none());
    }

    #[test]
    fn lists_a_folder_folders_first_then_a_to_z() {
        let dir = temp_folder("list");
        let inner = dir.join("Big Folder");

        fs::create_dir_all(inner.join("deep")).unwrap();
        fs::write(dir.join("b.txt"), "b").unwrap();
        fs::write(dir.join("A.pdf"), "a").unwrap();
        fs::write(dir.join(".hidden"), "h").unwrap();
        fs::create_dir_all(dir.join("zeta")).unwrap();

        let provider = FilesProvider::with_roots(Vec::new(), vec![dir.clone()]);
        let titles = |query: String| -> Vec<String> {
            provider
                .search(&query)
                .into_iter()
                .map(|result| result.title)
                .collect()
        };
        let here = folder_token(&dir);

        assert_eq!(
            titles(here.clone()),
            ["Big Folder", "zeta", "A.pdf", "b.txt"]
        );
        // Text and kinds narrow it; a one-letter filter is fine inside a folder.
        assert_eq!(titles(format!("{here} b")), ["Big Folder", "b.txt"]);
        assert_eq!(titles(format!("{here} kind:pdf")), ["A.pdf"]);
        // A folder with a space in its name, beyond the (empty) index.
        assert_eq!(titles(folder_token(&inner)), ["deep"]);

        // Kinds and ids say what can be opened, and it resolves although it is not indexed.
        let results = provider.search(&here);
        assert_eq!(results[0].kind, ResultKind::Folder);
        assert!(
            provider
                .resolve(&format!("files:open:{}", dir.join("b.txt").display()))
                .is_some()
        );

        // Outside the roots: nothing listed, nothing opened.
        let elsewhere = FilesProvider::with_roots(Vec::new(), vec![PathBuf::from("/home/u")]);
        assert!(elsewhere.search(&here).is_empty());
        assert!(
            elsewhere
                .resolve(&format!("files:open:{}", dir.join("b.txt").display()))
                .is_none()
        );
        assert!(provider.search("in:/etc").is_empty());

        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_big_folder_lists_in_pages() {
        let dir = temp_folder("pages");

        for n in 0..250 {
            fs::write(dir.join(format!("file{n:03}.txt")), "x").unwrap();
        }

        let provider = FilesProvider::with_roots(Vec::new(), vec![dir.clone()]);
        let here = folder_token(&dir);
        let first = provider.search_limited(&here, 100);
        let more = provider.search_limited(&here, 200);

        // The first page, then a bigger one that continues it.
        assert_eq!(first.len(), 100);
        assert_eq!(more.len(), 200);
        assert_eq!(first[99].title, more[99].title);
        assert_eq!(more[100].title, "file100.txt");
        // Everything when asked for enough (more than the old 40-row cut).
        assert_eq!(provider.search(&here).len(), 250);

        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn listed_folders_say_how_many_items_they_hold() {
        let dir = temp_folder("items");

        fs::create_dir_all(dir.join("three/sub")).unwrap();
        fs::write(dir.join("three/a.txt"), "a").unwrap();
        fs::write(dir.join("three/b.txt"), "b").unwrap();
        // Hidden items are not listed, so not counted either.
        fs::write(dir.join("three/.hidden"), "h").unwrap();
        fs::create_dir_all(dir.join("empty")).unwrap();
        fs::write(dir.join("file.txt"), "f").unwrap();

        let provider = FilesProvider::with_roots(Vec::new(), vec![dir.clone()]);
        let detail = |title: &str| {
            provider
                .search(&folder_token(&dir))
                .into_iter()
                .find(|result| result.title == title)
                .and_then(|result| result.detail)
                .unwrap()
        };

        assert!(detail("three").ends_with(":3"), "{}", detail("three"));
        assert!(detail("empty").ends_with(":0"), "{}", detail("empty"));
        // A file has no count: `meta:<size>:<modified>` only.
        assert_eq!(detail("file.txt").matches(':').count(), 2);

        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn network_locations_can_be_browsed_but_are_not_counted() {
        let network = temp_folder("gvfs");
        let share = network.join("ftp:host=nas");

        fs::create_dir_all(share.join("Music/album")).unwrap();

        let mut provider = FilesProvider::with_roots(Vec::new(), vec![PathBuf::from("/home/u")]);

        assert!(provider.search(&folder_token(&share)).is_empty());

        provider.network = Some(network.clone());

        let results = provider.search(&folder_token(&share));

        assert_eq!(results.len(), 1);
        assert_eq!(results[0].title, "Music");
        // Reading every folder of a remote share would make browsing it slow.
        assert_eq!(
            results[0].detail.as_deref().unwrap().matches(':').count(),
            2
        );
        assert!(
            provider
                .resolve(&format!("files:open:{}", share.join("Music").display()))
                .is_some()
        );

        fs::remove_dir_all(network).unwrap();
    }

    #[test]
    fn roots_are_whole_components_without_dot_dot() {
        let provider = FilesProvider::with_roots(Vec::new(), vec![PathBuf::from("/home/u")]);

        assert!(provider.in_roots(Path::new("/home/u/Documents")));
        assert!(provider.in_roots(Path::new("/home/u")));
        assert!(!provider.in_roots(Path::new("/home/u2/Documents")));
        assert!(!provider.in_roots(Path::new("/home/u/../root")));
        assert!(!provider.in_roots(Path::new("home/u/x")));
    }

    #[test]
    fn expands_home() {
        assert!(expand_home("relative/path").is_none());
        let absolute = if cfg!(windows) { r"C:\abs" } else { "/abs" };
        assert_eq!(expand_home(absolute), Some(PathBuf::from(absolute)));
    }
}
