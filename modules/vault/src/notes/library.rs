//! Notes as folders of Markdown files: bringing in a library of Obsidian, Logseq, Typora, iA
//! Writer or any folder of `.md` files, and writing one that those can open.

use super::{
    Check, Note, NoteKind, Place, blocks, board::Board, clean_folder, database::Database, docx,
    files,
};
use std::{
    collections::HashSet,
    fs, io,
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};

/// A larger file is no note.
const MAX_FILE: u64 = 4 * 1024 * 1024;
const MAX_FILES: usize = 20_000;
const MAX_DEPTH: usize = 24;

#[derive(Debug, Default)]
pub struct Library {
    pub notes: Vec<Note>,
    /// Pictures that notes show, and what the notes call them now: see [`Library::keep_files`].
    files: Vec<(PathBuf, String)>,
    /// Other files, which are not brought in.
    pub others: usize,
    /// Notes left out: too large, not text, or unreadable.
    pub unread: usize,
}

impl Library {
    /// Copy the pictures beside the notes file. Returns how many could not be.
    pub fn keep_files(&self, notes_file: &Path) -> usize {
        self.files
            .iter()
            .filter(|(from, name)| {
                let Some(to) = files::find(notes_file, name) else {
                    return true;
                };

                // From an import before this one.
                !to.exists()
                    && fs::read(from)
                        .and_then(|bytes| crate::disk::replace_only(&to, &bytes))
                        .is_err()
            })
            .count()
    }

    /// The pictures a note shows as files of its own.
    fn adopt(&mut self, note: &mut Note, dir: &Path, root: &Path) {
        let mut text = String::with_capacity(note.text.len());
        let mut rest = note.text.as_str();

        while let Some(at) = rest.find("![") {
            let (before, link) = rest.split_at(at);

            text.push_str(before);

            // `![[picture.png|200]]` is Obsidian's.
            let wiki = link
                .strip_prefix("![[")
                .and_then(|inner| inner.split_once("]]"));
            let found = match wiki {
                Some((inner, after)) => {
                    let path = inner.split('|').next().unwrap_or(inner);

                    Some(("", path, after))
                }
                None => link[2..].split_once("](").and_then(|(name, inner)| {
                    let (path, after) = inner.split_once(')')?;

                    Some((name, path, after))
                }),
            };
            let kept = found.and_then(|(name, path, after)| {
                let path = path.trim_matches(['<', '>']).replace("%20", " ");
                let from = [dir, root, &root.join("attachments"), &root.join("assets")]
                    .iter()
                    .map(|folder| folder.join(&path))
                    .find(|file| file.is_file())?
                    .canonicalize()
                    .ok()?;
                let size = fs::metadata(&from).ok()?.len();

                // Not the rest of the disk, whatever the note says.
                if !from.starts_with(root.canonicalize().ok()?)
                    || !is_picture(&from)
                    || size > files::LARGEST
                {
                    return None;
                }

                Some((name, from, after))
            });

            if let Some((name, from, after)) = kept {
                let ending = from.extension().unwrap_or_default().to_string_lossy();
                let new = format!(
                    "files/{}.{}",
                    super::fingerprint([from.to_string_lossy().as_ref()]),
                    ending.to_lowercase()
                );

                text.push_str(&format!("![{name}]({new})"));
                self.files.push((from, new));
                rest = after;
            } else {
                text.push_str("![");
                rest = &link[2..];
            }
        }

        text.push_str(rest);
        note.text = text;
    }
}

fn is_picture(path: &Path) -> bool {
    path.extension().is_some_and(|ending| {
        matches!(
            ending.to_string_lossy().to_lowercase().as_str(),
            "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "svg"
        )
    })
}

/// Read every `.md`, `.markdown` and `.txt` file under `root`, its Excalidraw boards and its
/// CSV tables. Nothing in it is changed.
pub fn read(root: &Path) -> io::Result<Library> {
    let mut library = Library::default();
    let name = root
        .canonicalize()?
        .file_name()
        .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
    let logseq = root.join("logseq").is_dir();

    walk(root, &name, logseq, 0, &mut library)?;

    let shown: HashSet<&PathBuf> = library.files.iter().map(|(from, _)| from).collect();

    library.others = library.others.saturating_sub(shown.len());
    Ok(library)
}

fn walk(
    dir: &Path,
    folder: &str,
    logseq: bool,
    depth: usize,
    library: &mut Library,
) -> io::Result<()> {
    let mut found: Vec<_> = fs::read_dir(dir)?.flatten().collect();

    found.sort_by_key(fs::DirEntry::file_name);

    for file in found {
        let path = file.path();
        let name = file.file_name().to_string_lossy().into_owned();
        // Not through links: they can lead anywhere, or round in a circle.
        let Ok(kind) = file.file_type() else {
            continue;
        };

        // `.obsidian`, `.trash`, `.git`, and Logseq's own copies.
        if name.starts_with('.') || (logseq && depth == 0 && name == "logseq") {
            continue;
        }

        if kind.is_dir() {
            if depth < MAX_DEPTH {
                // A folder that cannot be read does not stop the others.
                if walk(
                    &path,
                    &format!("{folder}/{name}"),
                    logseq,
                    depth + 1,
                    library,
                )
                .is_err()
                {
                    library.unread += 1;
                }
            }

            continue;
        }

        if !kind.is_file() {
            continue;
        }

        let extension = path
            .extension()
            .and_then(|extension| extension.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();

        if !matches!(
            extension.as_str(),
            "md" | "markdown" | "txt" | "excalidraw" | "csv"
        ) {
            library.others += 1;
            continue;
        }

        if library.notes.len() >= MAX_FILES {
            return Err(io::Error::other("there are too many notes in this folder"));
        }

        match read_note(&path, folder, logseq).map(|note| (note, base_of(dir, depth))) {
            Some((mut note, base)) => {
                if note.kind == NoteKind::Markdown {
                    library.adopt(&mut note, dir, &base);
                }

                library.notes.push(note);
            }
            None => library.unread += 1,
        }
    }

    Ok(())
}

/// The library's own folder, `depth` above `dir`.
fn base_of(dir: &Path, depth: usize) -> PathBuf {
    dir.ancestors().nth(depth).unwrap_or(dir).to_path_buf()
}

fn read_note(path: &Path, folder: &str, logseq: bool) -> Option<Note> {
    let meta = fs::metadata(path).ok()?;

    if meta.len() > MAX_FILE {
        return None;
    }

    let text = String::from_utf8(fs::read(path).ok()?).ok()?;
    let mut stem = path.file_stem()?.to_string_lossy().into_owned();

    if logseq {
        // `work___trip.md` is the page `work/trip`; a journal is `2026_12_24.md`.
        stem = stem.replace("___", "/").replace("%2F", "/");

        if folder.ends_with("/journals") {
            stem = stem.replace('_', "-");
        }
    }

    let edited = meta
        .modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |time| time.as_secs());

    let ending = path.extension()?.to_string_lossy().to_lowercase();
    let note = match ending.as_str() {
        "excalidraw" => Note {
            kind: NoteKind::Board,
            title: stem,
            text: Board::parse(&text).ok()?.to_text(),
            ..Note::default()
        },
        "csv" => Note {
            kind: NoteKind::Database,
            title: stem,
            text: Database::from_csv(&text)?.to_text(),
            ..Note::default()
        },
        _ => parse(&stem, &text),
    };

    Some(Note {
        folder: clean_folder(folder),
        created: edited,
        updated: edited,
        ..note
    })
}

/// One Markdown, CSV or Excalidraw file as a note, with what is wrong when it cannot be one.
pub fn read_file(path: &Path) -> Result<Note, String> {
    let known = path.extension().is_some_and(|ending| {
        matches!(
            ending.to_string_lossy().to_lowercase().as_str(),
            "md" | "markdown" | "txt" | "excalidraw" | "csv"
        )
    });

    if path
        .extension()
        .is_some_and(|ending| ending.eq_ignore_ascii_case("docx"))
    {
        return read_word(path);
    }

    if !known {
        return Err("only .md, .txt, .docx, .csv and .excalidraw files can be notes".to_owned());
    }

    read_note(path, "", false).ok_or_else(|| "it could not be read".to_owned())
}

/// A Word document as a page.
fn read_word(path: &Path) -> Result<Note, String> {
    let told = |error: io::Error| error.to_string();

    if fs::metadata(path).map_err(told)?.len() > 16 * MAX_FILE {
        return Err("it is too large".to_owned());
    }

    Ok(Note {
        kind: NoteKind::Document,
        title: path
            .file_stem()
            .map_or_else(String::new, |stem| stem.to_string_lossy().into_owned()),
        text: docx::to_markdown(&fs::read(path).map_err(told)?)?,
        ..Note::default()
    })
}

/// A Markdown file as a note. Its name is the title, unless the file says it better.
pub fn parse(stem: &str, text: &str) -> Note {
    let text = text.trim_start_matches('\u{feff}').replace("\r\n", "\n");
    let (front, mut body) = front_matter(&text);
    let mut note = Note {
        title: stem.to_owned(),
        ..Note::default()
    };
    let mut kept = Vec::new();
    let mut in_tags = false;

    for line in front.lines() {
        if in_tags && let Some(tag) = line.trim().strip_prefix("- ") {
            add_tags(tag, &mut note.labels);
            continue;
        }

        in_tags = false;

        match line.split_once(':') {
            Some(("tags" | "tag", tags)) => {
                add_tags(tags, &mut note.labels);
                in_tags = true;
            }
            Some(("title", title)) if !unquoted(title).is_empty() => {
                note.title = unquoted(title).to_owned();
            }
            Some(("pinned", pinned)) => note.pinned = pinned.trim() == "true",
            _ if line.trim().is_empty() => {}
            _ => kept.push(line),
        }
    }

    // The same title again as a heading.
    let body_start = body.trim_start_matches('\n');

    if let Some(heading) = body_start.strip_prefix("# ") {
        let (heading, rest) = heading.split_once('\n').unwrap_or((heading, ""));
        let heading = heading.trim();

        if heading == note.title || file_name(heading) == stem {
            note.title = heading.to_owned();
            body = rest;
        }
    }

    let (body, checks) = checklist(body.trim_matches('\n').trim_end());

    note.checks = checks;

    // Properties Aujar has no place for stay readable in the text.
    note.text = if kept.is_empty() {
        body.to_owned()
    } else {
        format!("---\n{}\n---\n\n{body}", kept.join("\n"))
            .trim_end()
            .to_owned()
    };
    note
}

/// To-dos at the end of the text become the note's checklist, as [`markdown`] writes them. Those
/// between other lines stay there, so that nothing moves.
fn checklist(body: &str) -> (&str, Vec<Check>) {
    let mut checks = Vec::new();
    let mut rest = body;

    loop {
        let (before, line) = rest.rsplit_once('\n').unwrap_or(("", rest));
        let Some(check) = to_do(line) else {
            break;
        };

        checks.push(check);
        rest = before;
    }

    let rest = rest.trim_end();

    if rest.lines().any(|line| to_do(line.trim_start()).is_some()) {
        return (body, Vec::new());
    }

    checks.reverse();
    (rest, checks)
}

fn to_do(line: &str) -> Option<Check> {
    let line = line.strip_prefix("- [").or(line.strip_prefix("* ["))?;
    let (mark, text) = line.split_once("] ")?;
    let done = match mark {
        " " => false,
        "x" | "X" => true,
        _ => return None,
    };

    Some(Check {
        text: text.trim_end().to_owned(),
        done,
    })
}

/// The YAML between `---` lines at the start, and the rest.
fn front_matter(text: &str) -> (&str, &str) {
    text.strip_prefix("---\n")
        .and_then(|rest| {
            if let Some(body) = rest.strip_prefix("---\n") {
                return Some(("", body));
            }

            let end = rest.find("\n---")?;
            let after = &rest[end + 4..];

            (after.is_empty() || after.starts_with('\n')).then(|| (&rest[..end], after))
        })
        .unwrap_or(("", text))
}

fn unquoted(text: &str) -> &str {
    text.trim().trim_matches(['"', '\''])
}

/// `[a, "b"]`, `a, b` or one tag.
fn add_tags(text: &str, labels: &mut Vec<String>) {
    for tag in text.trim().trim_matches(['[', ']']).split(',') {
        let tag = unquoted(tag).trim_start_matches('#');

        if !tag.is_empty() && !labels.iter().any(|label| label == tag) {
            labels.push(tag.to_owned());
        }
    }
}

/// The note as a Markdown file: its tags as properties, the title as a heading.
pub fn markdown(note: &Note) -> String {
    let mut parts = Vec::new();
    let mut front = Vec::new();

    if !note.labels.is_empty() {
        let tags: Vec<String> = note
            .labels
            .iter()
            .map(|label| format!("\"{}\"", label.replace(['"', '\\'], "")))
            .collect();

        front.push(format!("tags: [{}]", tags.join(", ")));
    }

    if note.pinned {
        front.push("pinned: true".to_owned());
    }

    if !front.is_empty() {
        parts.push(format!("---\n{}\n---", front.join("\n")));
    }

    if !note.title.trim().is_empty() {
        parts.push(format!("# {}", note.title.trim()));
    }

    let text = note.words();

    if !text.trim().is_empty() {
        parts.push(text.trim_end().to_owned());
    }

    if !note.checks.is_empty() {
        let checks: Vec<String> = note
            .checks
            .iter()
            .map(|check| format!("- [{}] {}", if check.done { 'x' } else { ' ' }, check.text))
            .collect();

        parts.push(checks.join("\n"));
    }

    parts.join("\n\n") + "\n"
}

/// `title` as a file name (without an extension) that every system takes; may be empty.
pub fn file_name(title: &str) -> String {
    let name: String = title
        .chars()
        .map(|letter| {
            if letter.is_control() || "/\\:*?\"<>|#^[]".contains(letter) {
                '-'
            } else {
                letter
            }
        })
        .take(60)
        .collect();
    let name = name.trim_matches(['.', ' ', '-']);
    let reserved = ["con", "prn", "aux", "nul"]
        .iter()
        .any(|word| name.eq_ignore_ascii_case(word));

    if reserved {
        format!("{name}-")
    } else {
        name.to_owned()
    }
}

/// Write the notes outside the trash into a new folder in `parent`, in their folders. Nothing
/// there is replaced. A board is written as an Excalidraw file, a database as CSV. `notes_file`
/// tells where the notes' pictures are. Returns the folder and how many notes were written.
pub fn write(notes: &[Note], notes_file: &Path, parent: &Path) -> io::Result<(PathBuf, usize)> {
    let mut root = parent.join("Aujar Notes");
    let mut number = 2;

    // `create_dir` fails for one that exists, so an older export is never mixed in.
    loop {
        match fs::create_dir(&root) {
            Ok(()) => break,
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists && number < 1_000 => {
                root = parent.join(format!("Aujar Notes {number}"));
                number += 1;
            }
            Err(error) => return Err(error),
        }
    }

    let mut taken: HashSet<PathBuf> = HashSet::new();
    let mut count = 0;

    for note in notes.iter().filter(|note| note.place != Place::Trash) {
        let mut dir = root.clone();

        dir.extend(
            note.folder
                .split('/')
                .map(file_name)
                .filter(|name| !name.is_empty()),
        );
        fs::create_dir_all(&dir)?;

        let name = match file_name(note.heading()) {
            name if name.is_empty() => "Note".to_owned(),
            name => name,
        };
        let (ending, text) = match note.kind {
            NoteKind::Board => ("excalidraw", note.text.clone()),
            NoteKind::Database => (
                "csv",
                Database::parse(&note.text)
                    .map_or_else(|_| note.text.clone(), |table| table.to_csv()),
            ),
            _ => ("md", markdown(note)),
        };
        let mut path = dir.join(format!("{name}.{ending}"));
        let mut number = 2;

        // Some systems do not tell `Trip.md` from `trip.md`.
        while !taken.insert(PathBuf::from(path.to_string_lossy().to_lowercase())) {
            path = dir.join(format!("{name} {number}.{ending}"));
            number += 1;
        }

        fs::write(&path, text)?;

        // Beside each note, where its links look for them.
        for block in note
            .kind
            .is_text()
            .then(|| blocks::parse(&note.text))
            .into_iter()
            .flatten()
        {
            if let blocks::Kind::File { path, .. } = block.kind
                && let Some(from) = files::find(notes_file, &path).filter(|file| file.is_file())
            {
                let to = dir.join(path);

                if let Some(folder) = to.parent() {
                    fs::create_dir_all(folder)?;
                }

                fs::copy(from, to)?;
            }
        }

        count += 1;
    }

    Ok((root, count))
}

/// The libraries Obsidian knows on this computer, those opened last first.
pub fn obsidian_vaults() -> Vec<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let config = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from);
    let roaming = std::env::var_os("APPDATA").map(PathBuf::from);
    let places = [
        config,
        roaming,
        home.as_ref().map(|home| home.join(".config")),
        home.as_ref()
            .map(|home| home.join(".var/app/md.obsidian.Obsidian/config")),
        home.map(|home| home.join("Library/Application Support")),
    ];
    let mut vaults = Vec::new();

    for place in places.into_iter().flatten() {
        if let Ok(text) = fs::read(place.join("obsidian/obsidian.json")) {
            vaults.extend(vaults_in(&text));
        }
    }

    vaults.sort_by_key(|(opened, _)| std::cmp::Reverse(*opened));

    let mut seen = HashSet::new();

    vaults
        .into_iter()
        .map(|(_, path)| path)
        .filter(|path| path.is_dir() && seen.insert(path.clone()))
        .collect()
}

fn vaults_in(json: &[u8]) -> Vec<(u64, PathBuf)> {
    let Ok(json) = serde_json::from_slice::<serde_json::Value>(json) else {
        return Vec::new();
    };

    json["vaults"]
        .as_object()
        .into_iter()
        .flat_map(|vaults| vaults.values())
        .filter_map(|vault| {
            Some((
                vault["ts"].as_u64().unwrap_or(0),
                PathBuf::from(vault["path"].as_str()?),
            ))
        })
        .collect()
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_boards_and_tables_come_along() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("Lib");
        let notes_file = dir.path().join("mine/notes.json");
        let write_file = |name: &str, text: &str| {
            let path = root.join(name);

            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        };

        fs::write(dir.path().join("secret.png"), "no").unwrap();
        write_file(
            "a/Trip.md",
            "![View](../img/a.png) ![[b.png|200]] ![x](../../secret.png)",
        );
        write_file("img/a.png", "A");
        write_file("attachments/b.png", "B");
        write_file("Plan.excalidraw", r#"{"type":"excalidraw","elements":[]}"#);
        write_file("Costs.csv", "Item,Price\nBus,20\n");

        let library = read(&root).unwrap();
        let trip = library
            .notes
            .iter()
            .find(|note| note.title == "Trip")
            .unwrap();
        let kinds: Vec<NoteKind> = library.notes.iter().map(|note| note.kind).collect();

        assert!(kinds.contains(&NoteKind::Board) && kinds.contains(&NoteKind::Database));
        assert_eq!(library.others, 0);
        assert_eq!(library.keep_files(&notes_file), 0);
        assert_eq!(trip.text.matches("](files/").count(), 2, "{}", trip.text);
        assert!(trip.text.ends_with("![x](../../secret.png)"));
        assert_eq!(fs::read_dir(files::folder(&notes_file)).unwrap().count(), 2);

        // A picture on a line of its own goes out again with the note.
        let mut out = library.notes.clone();

        for note in &mut out {
            note.text = note.text.replace(" ![", "\n\n![");
        }

        let (made, count) = write(&out, &notes_file, dir.path()).unwrap();

        assert_eq!(count, 3);
        assert!(made.join("Lib/Costs.csv").is_file() && made.join("Lib/Plan.excalidraw").is_file());
        assert_eq!(fs::read_dir(made.join("Lib/a/files")).unwrap().count(), 2);
    }

    #[test]
    fn to_dos_at_the_end_are_the_checklist() {
        let note = parse("a", "Bring:\n\n- [ ] Boots\n- [x] Tent\n");

        assert_eq!(note.text, "Bring:");
        assert_eq!(note.checks.len(), 2);
        assert!(note.checks[1].done && note.checks[0].text == "Boots");
        assert_eq!(parse("a", &markdown(&note)).checks, note.checks);
        assert_eq!(parse("a", "- [ ] Only").checks.len(), 1);

        // Between other lines they stay where they are.
        let mixed = "- [ ] Boots\nand\n- [ ] Tent";

        assert_eq!(parse("a", mixed).text, mixed);
        assert!(parse("a", mixed).checks.is_empty());
    }
    use crate::notes::Check;

    #[test]
    fn a_library_keeps_its_folders_and_titles() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("Brain");

        for (path, text) in [
            ("Trip.md", "# Trip\n\nSee [[Hotels|the list]]\n"),
            (
                "Work/2026/Plan.md",
                "---\ntags:\n  - work\n  - plan\nstatus: open\n---\nText",
            ),
            (".obsidian/app.md", "settings"),
            ("photo.png", "x"),
        ] {
            let path = root.join(path);

            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }

        fs::write(root.join("bad.md"), [0xff, 0xfe, 0x00]).unwrap();

        let library = read(&root).unwrap();

        assert_eq!((library.others, library.unread), (1, 1));

        let [trip, plan] = library.notes.as_slice() else {
            panic!("{:?}", library.notes);
        };

        assert_eq!(
            (trip.title.as_str(), trip.folder.as_str()),
            ("Trip", "Brain")
        );
        assert_eq!(trip.text, "See [[Hotels|the list]]");
        assert!(trip.links_to("Hotels"));
        assert_eq!(plan.folder, "Brain/Work/2026");
        assert_eq!(plan.labels, ["work", "plan"]);
        // A property that has no place here is not lost.
        assert_eq!(plan.text, "---\nstatus: open\n---\n\nText");
    }

    #[test]
    fn logseq_pages_get_their_names_back() {
        let dir = tempfile::tempdir().unwrap();

        for path in [
            "logseq/bak/old.md",
            "pages/work___trip.md",
            "journals/2026_12_24.md",
        ] {
            let path = dir.path().join(path);

            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, "- a").unwrap();
        }

        let titles: Vec<String> = read(dir.path())
            .unwrap()
            .notes
            .into_iter()
            .map(|note| note.title)
            .collect();

        assert_eq!(titles, ["2026-12-24", "work/trip"]);
    }

    #[test]
    fn what_is_written_reads_back_the_same() {
        let dir = tempfile::tempdir().unwrap();
        let note = |title: &str, folder: &str| Note {
            title: title.to_owned(),
            folder: folder.to_owned(),
            text: "On **Friday**".to_owned(),
            labels: vec!["Travel".to_owned()],
            pinned: true,
            ..Note::default()
        };
        let mut gone = note("Gone", "");

        gone.place = Place::Trash;

        let notes = [
            note("Trip: 1/2", "Work/Trips"),
            note("trip: 1/2", "Work/Trips"),
            note("Up", "../.."),
            gone,
        ];
        let (root, count) = write(&notes, &dir.path().join("notes.json"), dir.path()).unwrap();

        assert_eq!(count, 3);
        assert!(root.join("Work/Trips/Trip- 1-2.md").is_file());
        assert!(root.join("Work/Trips/trip- 1-2 2.md").is_file());
        // A folder's name cannot lead out of the export.
        assert!(root.join("Up.md").is_file());

        let back = read(&root).unwrap().notes;
        let trip = back.iter().find(|note| note.title == "Trip: 1/2").unwrap();

        assert_eq!(trip.text, "On **Friday**");
        assert_eq!(trip.labels, ["Travel"]);
        assert!(trip.pinned);

        // Writing again leaves the first export alone.
        assert_eq!(
            write(&notes, &dir.path().join("notes.json"), dir.path())
                .unwrap()
                .0,
            dir.path().join("Aujar Notes 2")
        );
    }

    #[test]
    fn a_note_becomes_markdown() {
        let note = Note {
            title: "Trip".to_owned(),
            text: "On **Friday**".to_owned(),
            checks: vec![Check {
                text: "Book".to_owned(),
                done: true,
            }],
            labels: vec!["Travel".to_owned()],
            ..Note::default()
        };

        assert_eq!(
            markdown(&note),
            "---\ntags: [\"Travel\"]\n---\n\n# Trip\n\nOn **Friday**\n\n- [x] Book\n"
        );
    }

    #[test]
    fn a_line_at_the_start_is_no_front_matter() {
        assert_eq!(parse("a", "---\nno end").text, "---\nno end");
        assert_eq!(parse("a", "---\n---\ntext").text, "text");
    }

    #[test]
    fn obsidian_lists_its_vaults() {
        let json = br#"{"vaults":{"a":{"path":"/one","ts":5},"b":{"path":"/two","ts":9},"c":{}}}"#;

        assert_eq!(
            vaults_in(json),
            [(5, PathBuf::from("/one")), (9, PathBuf::from("/two"))]
        );
        assert!(vaults_in(b"nonsense").is_empty());
    }
}

// endregion: --- Tests
