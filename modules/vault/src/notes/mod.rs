//! Notes and checklists, like Google Keep's: colors, labels, pins, an archive, a trash that
//! empties itself, and reminders. One JSON file, readable by its owner only, not encrypted.

pub mod arrange;
pub mod blocks;
pub mod board;
pub mod database;
pub mod demo;
pub mod design;
pub mod diff;
pub mod docx;
pub mod epub;
pub mod files;
pub mod gathered;
pub mod history;
pub mod html;
pub mod kits;
pub mod layout;
pub mod library;
mod merge;
pub mod mermaid;
pub mod mirror;
pub mod office;
mod packed;
pub mod pictures;
pub mod remind;
pub mod shape;
pub mod sketch;
pub mod stash;
pub mod stickies;
pub mod stock;
pub mod sync;
pub mod takeout;
pub mod zip;

pub use gathered::{Clip, ClipKind};

use crate::{disk, new_id};
use serde::{Deserialize, Serialize};
use std::{
    borrow::Cow,
    fs, io,
    path::{Path, PathBuf},
    time::SystemTime,
};

const DAY: u64 = 86_400;
/// How long a deleted note can still be restored.
pub const TRASH_DAYS: u64 = 7;
/// The largest notes file read.
const MAX_FILE: u64 = 128 * 1024 * 1024;

/// A note's background, with Keep's color names.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Color {
    #[default]
    Default,
    Red,
    Orange,
    Yellow,
    Green,
    Teal,
    Blue,
    Purple,
    Pink,
    Brown,
    Gray,
}

impl Color {
    pub const ALL: [Self; 11] = [
        Self::Default,
        Self::Red,
        Self::Orange,
        Self::Yellow,
        Self::Green,
        Self::Teal,
        Self::Blue,
        Self::Purple,
        Self::Pink,
        Self::Brown,
        Self::Gray,
    ];

    /// `None` for the default (the theme's own card color).
    pub fn rgb(self) -> Option<u32> {
        Some(match self {
            Self::Default => return None,
            Self::Red => 0xE0_5A_4F,
            Self::Orange => 0xE0_8A_3C,
            Self::Yellow => 0xD9_B4_3A,
            Self::Green => 0x5F_A8_5A,
            Self::Teal => 0x3F_A3_96,
            Self::Blue => 0x4C_8F_D6,
            Self::Purple => 0x8E_6F_D1,
            Self::Pink => 0xD0_6A_9C,
            Self::Brown => 0x9A_7B_5F,
            Self::Gray => 0x8A_90_98,
        })
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Default => "No color",
            Self::Red => "Red",
            Self::Orange => "Orange",
            Self::Yellow => "Yellow",
            Self::Green => "Green",
            Self::Teal => "Teal",
            Self::Blue => "Blue",
            Self::Purple => "Purple",
            Self::Pink => "Pink",
            Self::Brown => "Brown",
            Self::Gray => "Gray",
        }
    }
}

/// One line of a checklist.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Check {
    pub text: String,
    pub done: bool,
}

/// What a note is written on.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Paper {
    #[default]
    Plain,
    Ruled,
    Dots,
}

impl Paper {
    pub fn next(self) -> Self {
        match self {
            Self::Plain => Self::Ruled,
            Self::Ruled => Self::Dots,
            Self::Dots => Self::Plain,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Plain => "plain",
            Self::Ruled => "ruled",
            Self::Dots => "dots",
        }
    }
}

/// What a note is, and so how it opens and what its text holds.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NoteKind {
    /// Markdown, written as such.
    #[default]
    Markdown,
    /// Markdown, shown as a page.
    Document,
    /// See [`database::Database`].
    Database,
    /// See [`board::Board`].
    Board,
}

impl NoteKind {
    pub const ALL: [Self; 4] = [Self::Document, Self::Markdown, Self::Database, Self::Board];

    pub fn label(self) -> &'static str {
        match self {
            Self::Markdown => "Markdown",
            Self::Document => "Document",
            Self::Database => "Database",
            Self::Board => "Board",
        }
    }

    /// Why `text` cannot be the text of such a note.
    pub fn check(self, text: &str) -> Result<(), String> {
        match self {
            Self::Markdown | Self::Document => Ok(()),
            Self::Database => database::Database::parse(text).map(|_| ()),
            Self::Board => board::Board::parse(text).map(|_| ()),
        }
    }

    /// Whether the text is for reading, and not a file format.
    pub fn is_text(self) -> bool {
        matches!(self, Self::Markdown | Self::Document)
    }
}

/// How wide the page of a document is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Width {
    #[default]
    Standard,
    Wide,
    Full,
}

impl Width {
    pub const ALL: [Self; 3] = [Self::Standard, Self::Wide, Self::Full];

    pub fn label(self) -> &'static str {
        match self {
            Self::Standard => "Standard",
            Self::Wide => "Wide",
            Self::Full => "Full width",
        }
    }
}

/// A remark about a note, beside its text.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Comment {
    pub text: String,
    /// The words it is about; empty for the whole note.
    pub about: String,
    /// Which of the places with these words, from 0.
    #[serde(skip_serializing_if = "is_first")]
    pub nth: usize,
    pub at: u64,
    pub done: bool,
    /// Who wrote it, as their computer calls them.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub by: String,
    /// Emoji given to it, each once.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub likes: Vec<String>,
    /// The answers, oldest first. They have none of their own.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub replies: Vec<Comment>,
}

fn is_first(nth: &usize) -> bool {
    *nth == 0
}

/// Where a note is shown.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Place {
    #[default]
    Notes,
    Archive,
    Trash,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Note {
    pub id: String,
    pub kind: NoteKind,
    pub title: String,
    /// Markdown, or what the kind of the note says.
    pub text: String,
    /// The checklist, shown under the text.
    pub checks: Vec<Check>,
    pub color: Color,
    pub labels: Vec<String>,
    /// `Work/Trips`; empty for none. See [`clean_folder`].
    pub folder: String,
    pub pinned: bool,
    pub place: Place,
    /// When to remind, in seconds since the Unix epoch.
    pub remind_at: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub repeat: Option<remind::Repeat>,
    /// One that came was put off until then.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub snoozed: Option<u64>,
    /// When one came that is not answered yet.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rang: Option<u64>,
    pub created: u64,
    pub updated: u64,
    /// When it went to the trash.
    pub trashed_at: Option<u64>,
    pub paper: Paper,
    pub sketch: Option<sketch::Sketch>,
    pub width: Width,
    /// The first line of each paragraph starts further in.
    #[serde(skip_serializing_if = "is_off")]
    pub indented: bool,
    /// Not to be changed or deleted by mistake. See [`Notes::is_locked`].
    #[serde(skip_serializing_if = "is_off")]
    pub locked: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub comments: Vec<Comment>,
    /// The shelf beside its text.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub gathered: Vec<Clip>,
    /// The block to go back to.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub marked: Option<usize>,
}

fn is_off(on: &bool) -> bool {
    !on
}

impl Note {
    /// A note from one piece of text.
    ///
    /// `#home` in it labels the note. Labels at the end leave the text; `#1` stays a number.
    pub fn from_text(text: &str) -> Self {
        let mut text = text.trim();
        let mut labels: Vec<String> = Vec::new();

        for label in text.split_whitespace().filter_map(hash_label) {
            if !labels
                .iter()
                .any(|known| known.to_lowercase() == label.to_lowercase())
            {
                labels.push(label.to_owned());
            }
        }

        while let Some(at) = text.rfind(char::is_whitespace)
            && hash_label(text[at..].trim_start()).is_some()
        {
            text = text[..at].trim_end();
        }

        Self {
            text: text.to_owned(),
            labels,
            ..Self::default()
        }
    }

    pub fn is_empty(&self) -> bool {
        self.title.trim().is_empty()
            && self.text.trim().is_empty()
            && self.checks.iter().all(|check| check.text.trim().is_empty())
            && self.sketch.as_ref().is_none_or(sketch::Sketch::is_empty)
            && self.gathered.is_empty()
    }

    /// The files it names, each as `files/<name>`: in its text and on its shelf.
    pub(crate) fn files(&self) -> impl Iterator<Item = String> {
        files::named(&self.text).chain(
            self.gathered
                .iter()
                .flat_map(|clip| files::named(&clip.file)),
        )
    }

    /// The titles this note links to, written `[[title]]`.
    pub fn links(&self) -> Vec<String> {
        let words = self.words();

        std::iter::once(words.as_ref())
            .chain(self.checks.iter().map(|check| check.text.as_str()))
            .flat_map(links)
            .map(str::to_owned)
            .collect()
    }

    /// The text as one reads it: a database is a table in Markdown, a board its words.
    pub fn words(&self) -> Cow<'_, str> {
        let read = match self.kind {
            NoteKind::Document if self.text.lines().any(shape::is_note) => {
                let lines: Vec<&str> = self
                    .text
                    .lines()
                    .filter(|line| !shape::is_note(line))
                    .collect();

                return Cow::Owned(lines.join("\n"));
            }
            NoteKind::Markdown | NoteKind::Document => return Cow::Borrowed(&self.text),
            _ if self.text.trim().is_empty() => return Cow::Borrowed(""),
            NoteKind::Database => {
                database::Database::parse(&self.text).map(|database| database.to_markdown())
            }
            NoteKind::Board => board::Board::parse(&self.text).map(|board| board.words()),
        };

        read.map_or(Cow::Borrowed(self.text.as_str()), Cow::Owned)
    }

    /// Whether it links to `title`.
    pub fn links_to(&self, title: &str) -> bool {
        let title = title.trim().to_lowercase();

        !title.is_empty() && self.links().iter().any(|link| link.to_lowercase() == title)
    }

    /// What to call it in a list: the title, else its first line of text.
    pub fn heading(&self) -> &str {
        if !self.kind.is_text() {
            return match (self.title.trim(), self.kind) {
                ("", NoteKind::Board) => "Untitled board",
                ("", _) => "Untitled database",
                (title, _) => title,
            };
        }

        std::iter::once(self.title.as_str())
            .chain(self.text.lines())
            .chain(self.checks.iter().map(|check| check.text.as_str()))
            .map(str::trim)
            .find(|line| {
                // A picture without a caption says nothing.
                !line.is_empty() && !shape::is_note(line) && !line.starts_with("![](")
            })
            .unwrap_or(if self.first_picture().is_some() {
                "Picture"
            } else {
                "Empty note"
            })
    }

    /// The first picture of its own in the text, as `files/<name>`.
    pub fn first_picture(&self) -> Option<&str> {
        if !self.kind.is_text() {
            return None;
        }

        self.text.split("![").skip(1).find_map(|rest| {
            let (caption, rest) = rest.split_once("](")?;
            let (path, _) = rest.split_once(')')?;

            (!caption.contains(['\n', ']']) && path.starts_with("files/")).then_some(path)
        })
    }

    /// The whole note as text, checklist included (what "copy" gives).
    pub fn plain_text(&self) -> String {
        let mut parts = Vec::new();

        for part in [self.title.trim(), self.words().trim()] {
            if !part.is_empty() {
                parts.push(part.to_owned());
            }
        }

        for check in &self.checks {
            let mark = if check.done { 'x' } else { ' ' };

            parts.push(format!("[{mark}] {}", check.text));
        }

        parts.join("\n")
    }

    /// Changes whenever the title, text or checklist does: tells whether someone else edited the
    /// note since it was read. Not for security.
    pub fn revision(&self) -> String {
        let checks = self
            .checks
            .iter()
            .flat_map(|check| [check.text.as_str(), if check.done { "x" } else { "" }]);

        fingerprint(
            [self.title.as_str(), self.text.as_str()]
                .into_iter()
                .chain(checks),
        )
    }

    /// Whether it is in `folder` or in a folder inside it.
    pub fn is_in(&self, folder: &str) -> bool {
        in_folder(&self.folder, folder)
    }

    /// Whether every word of `query` is somewhere in the note. `#work` looks at labels only.
    pub fn matches(&self, query: &str) -> bool {
        let mut text = self.plain_text().to_lowercase();

        for part in self
            .gathered
            .iter()
            .flat_map(|clip| [&clip.text, &clip.name, &clip.from])
        {
            text.push('\n');
            text.push_str(&part.to_lowercase());
        }

        let labels: Vec<String> = self.labels.iter().map(|l| l.to_lowercase()).collect();

        query.to_lowercase().split_whitespace().all(|word| {
            match word.strip_prefix('#').filter(|label| !label.is_empty()) {
                Some(label) => labels.iter().any(|name| name.starts_with(label)),
                None => text.contains(word) || labels.iter().any(|name| name.contains(word)),
            }
        })
    }
}

/// A short name for these texts, the same each time. Not for security.
fn fingerprint<'a>(texts: impl IntoIterator<Item = &'a str>) -> String {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;

    for text in texts {
        // 0xff never is in text, so `ab, c` and `a, bc` differ.
        for byte in text.bytes().chain([0xff]) {
            hash = (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
        }
    }

    format!("{hash:016x}")
}

fn in_folder(path: &str, folder: &str) -> bool {
    path.strip_prefix(folder)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

/// `/ Work //Trips/` as `Work/Trips`.
pub fn clean_folder(text: &str) -> String {
    text.split('/')
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .collect::<Vec<_>>()
        .join("/")
}

/// The title in `title|shown text` or `title#heading`.
pub fn link_target(link: &str) -> &str {
    let title = link.split('|').next().unwrap_or(link);

    match title.split_once('#') {
        Some((title, _)) if !title.trim().is_empty() => title.trim(),
        _ => title.trim(),
    }
}

/// `text` with its links to `old` leading to `new`; `None` when it has none.
fn relinked(text: &str, old: &str, new: &str) -> Option<String> {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    let mut found = false;

    while let Some(at) = rest.find("[[") {
        let (before, link) = rest.split_at(at + 2);

        out.push_str(before);
        rest = link;

        let Some(end) = link.find("]]").filter(|end| !link[..*end].contains('\n')) else {
            continue;
        };
        let inner = &link[..end];
        let target = link_target(inner);

        if target.to_lowercase() == old.to_lowercase()
            && let Some(start) = inner.find(target)
        {
            out.push_str(&inner[..start]);
            out.push_str(new);
            out.push_str(&inner[start + target.len()..]);
            rest = &link[end..];
            found = true;
        }
    }

    out.push_str(rest);
    found.then_some(out)
}

/// The titles in `[[title]]` in `text`.
pub fn links(text: &str) -> impl Iterator<Item = &str> {
    text.lines().flat_map(|line| {
        line.split("[[").skip(1).filter_map(|rest| {
            let (title, _) = rest.split_once("]]")?;
            let title = link_target(title);

            (!title.is_empty()).then_some(title)
        })
    })
}

/// The label in `#label`.
fn hash_label(word: &str) -> Option<&str> {
    word.strip_prefix('#').filter(|label| {
        label.starts_with(char::is_alphabetic) && !label.contains(['#', '/', '(', ')', ';'])
    })
}

#[derive(Default, Serialize, Deserialize)]
struct File {
    notes: Vec<Note>,
    /// Folders that stay without a note in them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    folders: Vec<String>,
    #[serde(flatten)]
    marks: Marks,
    /// Where a copy of the notes is kept: see [`mirror`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    mirror: Option<PathBuf>,
}

/// What is set for folders, by their paths.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
struct Marks {
    /// Shown before the others.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pins: Vec<String>,
    /// Nothing in them can be changed.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    locks: Vec<String>,
    /// Left out of the sidebar.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    unlisted: Vec<String>,
    /// Those whose notes have an order of their own.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    by_edit: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    by_date: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    by_title: Vec<String>,
}

/// The order of the notes in a folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Order {
    Edited,
    Created,
    Title,
}

impl Marks {
    fn all(&mut self) -> [&mut Vec<String>; 6] {
        [
            &mut self.pins,
            &mut self.locks,
            &mut self.unlisted,
            &mut self.by_edit,
            &mut self.by_date,
            &mut self.by_title,
        ]
    }
}

/// Put `folder` into `list`, or take it out.
fn set(list: &mut Vec<String>, folder: &str, on: bool) {
    list.retain(|known| known != folder);

    if on {
        list.push(folder.to_owned());
    }
}

fn locked() -> io::Error {
    io::Error::other("It is locked. Unlock it first")
}

/// The notes on disk. The launcher, its window and the `aujar` command can all have them open:
/// every change starts from what is on disk now.
#[derive(Debug, Default)]
pub struct Notes {
    path: PathBuf,
    notes: Vec<Note>,
    /// Folders made on their own, which stay when empty.
    kept: Vec<String>,
    marks: Marks,
    mirror: Option<PathBuf>,
    seen: Option<(SystemTime, u64)>,
}

impl Notes {
    /// Open the notes at `path` (none yet if there is no file). A file that cannot be read is
    /// an error, never an empty list that the next save would write over it.
    pub fn open(path: &Path) -> io::Result<Self> {
        let mut notes = Self {
            path: path.to_path_buf(),
            ..Self::default()
        };

        notes.refresh()?;
        Ok(notes)
    }

    /// Notes that someone else keeps: nothing is read or written here.
    fn loose(notes: Vec<Note>, kept: Vec<String>, marks: Marks) -> Self {
        Self {
            notes,
            kept,
            marks,
            ..Self::default()
        }
    }

    fn is_loose(&self) -> bool {
        self.path.as_os_str().is_empty()
    }

    fn stamp(&self) -> Option<(SystemTime, u64)> {
        let meta = fs::metadata(&self.path).ok()?;

        Some((meta.modified().ok()?, meta.len()))
    }

    /// Read the file again if something else changed it. Returns whether it did.
    pub fn refresh(&mut self) -> io::Result<bool> {
        let stamp = self.stamp();

        if stamp == self.seen {
            return Ok(false);
        }

        let file = match fs::metadata(&self.path) {
            Ok(meta) if meta.len() > MAX_FILE => {
                return Err(io::Error::other("the notes file is too large"));
            }
            Ok(_) => serde_json::from_slice(&fs::read(&self.path)?)?,
            Err(error) if error.kind() == io::ErrorKind::NotFound => File::default(),
            Err(error) => return Err(error),
        };

        self.notes = file.notes;
        self.kept = file.folders;
        self.marks = file.marks;
        self.mirror = file.mirror;
        self.seen = stamp;
        Ok(true)
    }

    /// Change the notes and save them. In memory they change only if saving worked.
    fn change<T>(&mut self, change: impl FnOnce(&mut Vec<Note>) -> T) -> io::Result<T> {
        self.change_file(|file| change(&mut file.notes))
    }

    fn change_file<T>(&mut self, change: impl FnOnce(&mut File) -> T) -> io::Result<T> {
        self.refresh()?;

        let mut file = File {
            notes: self.notes.clone(),
            folders: self.kept.clone(),
            marks: self.marks.clone(),
            mirror: self.mirror.clone(),
        };
        let result = change(&mut file);

        // Pinned first, then the newest edit.
        file.notes
            .sort_by_key(|note| (!note.pinned, std::cmp::Reverse(note.updated)));

        if file.notes != self.notes
            || file.folders != self.kept
            || file.marks != self.marks
            || file.mirror != self.mirror
        {
            if !self.is_loose() {
                disk::replace(&self.path, &serde_json::to_vec_pretty(&file)?)?;
            }

            self.notes = file.notes;
            self.kept = file.folders;
            self.marks = file.marks;
            self.mirror = file.mirror;
            self.seen = self.stamp();
        }

        Ok(result)
    }

    /// Every note, pinned ones first, then by last edit.
    pub fn all(&self) -> &[Note] {
        &self.notes
    }

    pub fn get(&self, id: &str) -> Option<&Note> {
        self.notes.iter().find(|note| note.id == id)
    }

    /// The notes in `place` that match `query`.
    pub fn search(&self, place: Place, query: &str) -> Vec<&Note> {
        self.notes
            .iter()
            .filter(|note| note.place == place && note.matches(query))
            .collect()
    }

    /// Every label in use, sorted.
    pub fn labels(&self) -> Vec<String> {
        let mut labels: Vec<String> = self
            .notes
            .iter()
            .filter(|note| note.place != Place::Trash)
            .flat_map(|note| note.labels.iter().cloned())
            .collect();

        labels.sort_by_key(|label| label.to_lowercase());
        labels.dedup();
        labels
    }

    /// Add a note; returns its id.
    pub fn add(&mut self, mut note: Note, now: u64) -> io::Result<String> {
        let id = new_id()?;

        note.id.clone_from(&id);
        note.created = now;
        note.updated = now;
        self.change(|notes| notes.push(note))?;
        Ok(id)
    }

    /// Change one note. `edited` moves it to the top as the newest; pinning or archiving does
    /// not. Returns whether it still exists.
    pub fn edit(
        &mut self,
        id: &str,
        edited: Option<u64>,
        edit: impl FnOnce(&mut Note),
    ) -> io::Result<bool> {
        self.change(|notes| {
            let Some(note) = notes.iter_mut().find(|note| note.id == id) else {
                return false;
            };
            let before = note.clone();

            edit(note);

            if let Some(now) = edited
                && *note != before
            {
                note.updated = now;
            }

            true
        })
    }

    /// Like [`Notes::edit`] for a change of the words, keeping an earlier version when it is
    /// time for one, or `always` when so much changes that it must be possible to go back.
    pub fn rewrite(
        &mut self,
        id: &str,
        now: u64,
        always: bool,
        edit: impl FnOnce(&mut Note),
    ) -> io::Result<bool> {
        self.refresh()?;

        let Some(old) = self.get(id).cloned() else {
            return Ok(false);
        };

        if self.is_locked(&old) {
            return Err(locked());
        }

        let mut new = old.clone();

        edit(&mut new);

        // First, so nothing is replaced that could not be kept. Without `always` the edit
        // matters more than its history.
        match history::keep(&self.path, &old, &new, always, now) {
            Err(error) if always => return Err(error),
            _ => {}
        }

        self.edit(id, Some(now), |note| *note = new)
    }

    /// Earlier versions of a note, the newest first.
    pub fn versions(&self, id: &str) -> io::Result<Vec<history::Version>> {
        history::read(&self.path, id)
    }

    /// Make a folder that is there also without notes.
    pub fn add_folder(&mut self, folder: &str) -> io::Result<()> {
        let folder = clean_folder(folder);

        if folder.is_empty() || self.folders().contains(&folder) {
            return Ok(());
        }

        self.change_file(|file| file.folders.push(folder))
    }

    /// Where pictures and other files of the notes are: see [`files`].
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Every folder, made on its own or with a note in it, and those around them, sorted.
    pub fn folders(&self) -> Vec<String> {
        let mut folders: Vec<String> = Vec::new();

        let used = self
            .notes
            .iter()
            .filter(|note| note.place != Place::Trash)
            .map(|note| note.folder.as_str());

        for mut folder in used.chain(self.kept.iter().map(String::as_str)) {
            while !folder.is_empty() {
                folders.push(folder.to_owned());
                folder = folder.rsplit_once('/').map_or("", |(parent, _)| parent);
            }
        }

        // By each name in the path: `Work/Trips` right after `Work`, before `Work old`.
        folders.sort_by_key(|folder| {
            let names: Vec<String> = folder.split('/').map(str::to_lowercase).collect();

            (names, folder.clone())
        });
        folders.dedup();
        folders
    }

    /// Give a folder another name or place; its notes and the folders in it move along. An empty
    /// `to` takes the notes out of it. Returns how many notes moved.
    pub fn move_folder(&mut self, from: &str, to: &str) -> io::Result<usize> {
        let (from, to) = (clean_folder(from), clean_folder(to));

        if from.is_empty() || from == to {
            return Ok(0);
        }

        self.refresh()?;

        if self.is_locked_folder(&to) {
            return Err(locked());
        }

        self.check_locks(&from)?;

        self.change_file(|file| {
            let mut moved = 0;

            for list in std::iter::once(&mut file.folders).chain(file.marks.all()) {
                for folder in list.iter_mut().filter(|name| in_folder(name, &from)) {
                    *folder = clean_folder(&format!("{to}{}", &folder[from.len()..]));
                }

                list.retain(|folder| !folder.is_empty());
                list.sort();
                list.dedup();
            }

            for note in file.notes.iter_mut().filter(|note| note.is_in(&from)) {
                note.folder = clean_folder(&format!("{to}{}", &note.folder[from.len()..]));
                moved += 1;
            }

            moved
        })
    }

    pub fn is_pinned(&self, folder: &str) -> bool {
        self.marks.pins.iter().any(|pinned| pinned == folder)
    }

    pub fn pin_folder(&mut self, folder: &str, on: bool) -> io::Result<()> {
        self.change_file(|file| set(&mut file.marks.pins, folder, on))
    }

    /// The order chosen for the notes directly in `folder`, if one was.
    pub fn folder_order(&self, folder: &str) -> Option<Order> {
        let has = |list: &[String]| list.iter().any(|known| known == folder);

        if has(&self.marks.by_edit) {
            Some(Order::Edited)
        } else if has(&self.marks.by_date) {
            Some(Order::Created)
        } else if has(&self.marks.by_title) {
            Some(Order::Title)
        } else {
            None
        }
    }

    pub fn order_folder(&mut self, folder: &str, order: Option<Order>) -> io::Result<()> {
        self.change_file(|file| {
            let marks = &mut file.marks;

            set(&mut marks.by_edit, folder, order == Some(Order::Edited));
            set(&mut marks.by_date, folder, order == Some(Order::Created));
            set(&mut marks.by_title, folder, order == Some(Order::Title));
        })
    }

    /// Whether `folder` or one around it is locked.
    pub fn is_locked_folder(&self, folder: &str) -> bool {
        self.marks.locks.iter().any(|lock| in_folder(folder, lock))
    }

    /// Whether `folder` is locked itself.
    pub fn has_lock(&self, folder: &str) -> bool {
        self.marks.locks.iter().any(|lock| lock == folder)
    }

    pub fn lock_folder(&mut self, folder: &str, on: bool) -> io::Result<()> {
        self.change_file(|file| set(&mut file.marks.locks, folder, on))
    }

    /// Whether a note is kept as it is: by itself, or with its folder. That is against
    /// mistakes, not against people: the file is as readable as before.
    pub fn is_locked(&self, note: &Note) -> bool {
        note.locked || self.is_locked_folder(&note.folder)
    }

    /// An error when `folder`, or anything in it, is locked.
    fn check_locks(&self, folder: &str) -> io::Result<()> {
        if self.is_locked_folder(folder) {
            return Err(locked());
        }

        let inside = self.marks.locks.iter().any(|lock| in_folder(lock, folder))
            || self
                .notes
                .iter()
                .any(|note| note.place != Place::Trash && note.locked && note.is_in(folder));

        if inside {
            return Err(io::Error::other(
                "Something in it is locked. Unlock that first",
            ));
        }

        Ok(())
    }

    /// Whether the sidebar shows `folder`: not when it, or one around it, was taken out.
    pub fn is_listed(&self, folder: &str) -> bool {
        !self
            .marks
            .unlisted
            .iter()
            .any(|gone| in_folder(folder, gone))
    }

    pub fn list_folder(&mut self, folder: &str, on: bool) -> io::Result<()> {
        self.change_file(|file| {
            // Showing it shows those around it too, or it would still not be seen.
            if on {
                file.marks.unlisted.retain(|gone| !in_folder(folder, gone));
            } else {
                set(&mut file.marks.unlisted, folder, true);
            }
        })
    }

    /// The folder that [`mirror`] keeps a copy of the notes in.
    pub fn mirror(&self) -> Option<&Path> {
        self.mirror.as_deref()
    }

    pub fn set_mirror(&mut self, to: Option<PathBuf>) -> io::Result<()> {
        self.change_file(|file| file.mirror = to)
    }

    /// Copy a folder with the folders and notes in it (not those in the Trash) to `to`. `edit`
    /// can change each copy.
    pub fn copy_folder(
        &mut self,
        from: &str,
        to: &str,
        now: u64,
        edit: impl Fn(&mut Note),
    ) -> io::Result<()> {
        let to = clean_folder(to);
        let moved = |folder: &str| clean_folder(&format!("{to}{}", &folder[from.len()..]));
        let folders: Vec<String> = self
            .folders()
            .iter()
            .filter(|folder| in_folder(folder, from))
            .map(|folder| moved(folder))
            .collect();
        let mut copies = Vec::new();

        for note in &self.notes {
            if note.place != Place::Trash && note.is_in(from) {
                let mut copy = Note {
                    id: new_id()?,
                    folder: moved(&note.folder),
                    created: now,
                    ..note.clone()
                };

                copy.set_reminder(None, None);
                edit(&mut copy);
                copies.push(copy);
            }
        }

        self.change_file(|file| {
            file.notes.extend(copies);
            file.folders.extend(folders);
            file.folders.sort();
            file.folders.dedup();
        })
    }

    /// Put everything in a folder in the Trash; the folder is gone until a note is restored.
    pub fn trash_folder(&mut self, folder: &str, now: u64) -> io::Result<()> {
        self.refresh()?;

        self.check_locks(folder)?;

        self.change_file(|file| {
            for list in std::iter::once(&mut file.folders).chain(file.marks.all()) {
                list.retain(|name| !in_folder(name, folder));
            }

            for note in &mut file.notes {
                if note.place != Place::Trash && note.is_in(folder) {
                    note.place = Place::Trash;
                    note.trashed_at = Some(now);
                    note.pinned = false;
                }
            }
        })
    }

    /// After a note got another title: change the links to the old one. Not when another note
    /// still has it. Returns how many notes changed.
    pub fn relink(&mut self, old: &str, new: &str) -> io::Result<usize> {
        let (old, new) = (old.trim(), new.trim());
        let same = |title: &str| title.trim().to_lowercase() == old.to_lowercase();

        // A title with these cannot be written in a link.
        if old.is_empty()
            || new.is_empty()
            || old == new
            || new.contains(['[', ']', '|', '#'])
            || self.notes.iter().any(|note| same(note.heading()))
        {
            return Ok(0);
        }

        self.change(|notes| {
            let mut changed = 0;

            // In a file format a title is written with `\"`.
            let quoted = |title: &str| {
                let text = serde_json::to_string(title).unwrap_or_default();

                text[1..text.len() - 1].to_owned()
            };

            for note in notes.iter_mut() {
                let mut hit = false;
                let (old, new) = if note.kind.is_text() {
                    (old.to_owned(), new.to_owned())
                } else {
                    (quoted(old), quoted(new))
                };
                let texts = std::iter::once(&mut note.text)
                    .chain(note.checks.iter_mut().map(|check| &mut check.text));

                for text in texts {
                    if let Some(new) = relinked(text, &old, &new) {
                        *text = new;
                        hit = true;
                    }
                }

                changed += usize::from(hit);
            }

            changed
        })
    }

    /// Put a note into another folder.
    pub fn file_under(&mut self, id: &str, folder: &str) -> io::Result<bool> {
        self.refresh()?;

        if self.is_locked_folder(folder) || self.get(id).is_some_and(|note| self.is_locked(note)) {
            return Err(locked());
        }

        self.edit(id, None, |note| note.folder = clean_folder(folder))
    }

    /// Put a note in the notes, the archive or the trash.
    pub fn move_to(&mut self, id: &str, place: Place, now: u64) -> io::Result<bool> {
        self.refresh()?;

        if place == Place::Trash && self.get(id).is_some_and(|note| self.is_locked(note)) {
            return Err(locked());
        }

        self.edit(id, None, |note| {
            note.place = place;
            note.trashed_at = (place == Place::Trash).then_some(now);

            if place != Place::Notes {
                note.pinned = false;
            }
        })
    }

    /// Delete a note for good, from the copy of the last save too.
    pub fn remove(&mut self, id: &str) -> io::Result<()> {
        self.change(|notes| notes.retain(|note| note.id != id))?;
        self.drop_backup();
        Ok(())
    }

    /// Delete everything in the trash for good.
    pub fn empty_trash(&mut self) -> io::Result<()> {
        self.change(|notes| notes.retain(|note| note.place != Place::Trash))?;
        self.drop_backup();
        Ok(())
    }

    /// Delete every note here for good, with its files and earlier versions.
    pub fn clear(&mut self) -> io::Result<()> {
        self.change(Vec::clear)?;
        self.drop_backup();
        Ok(())
    }

    /// What was deleted for good is not kept in the copy of the last save or as a version.
    fn drop_backup(&self) {
        if self.is_loose() {
            return;
        }

        history::prune(&self.path, &self.notes);
        files::prune(&self.path, &self.notes);

        let _ = fs::remove_file(disk::backup_path(&self.path));
    }

    /// Delete what has been in the trash for [`TRASH_DAYS`].
    pub fn sweep(&mut self, now: u64) -> io::Result<()> {
        let old = |note: &Note| {
            note.place == Place::Trash
                && note
                    .trashed_at
                    .is_some_and(|at| now.saturating_sub(at) >= TRASH_DAYS * DAY)
        };

        if self.notes.iter().any(old) {
            self.change(|notes| notes.retain(|note| !old(note)))?;
            self.drop_backup();
        }

        Ok(())
    }

    /// The notes whose reminder has come, each once. `next` says when a repeated one that came at
    /// a time comes again.
    pub fn take_due(
        &mut self,
        now: u64,
        next: impl Fn(&remind::Repeat, u64) -> Option<u64>,
    ) -> io::Result<Vec<Note>> {
        let due = |note: &Note| note.place != Place::Trash && note.is_due(now);

        if !self.notes.iter().any(due) {
            return Ok(Vec::new());
        }

        self.change(|notes| {
            let mut found = Vec::new();

            for note in notes.iter_mut().filter(|note| due(note)) {
                note.ring(now, &next);
                found.push(note.clone());
            }

            found
        })
    }

    /// The reminder of one note has come. `next` is when a repeated one comes again.
    pub fn ring(&mut self, id: &str, now: u64, next: Option<u64>) -> io::Result<()> {
        self.change(|notes| {
            if let Some(note) = notes
                .iter_mut()
                .find(|note| note.id == id && note.is_due(now))
            {
                note.ring(now, |_, _| next);
            }
        })
    }

    /// Add notes from elsewhere with their own dates, leaving out those already here.
    /// Returns how many were added and how many left out.
    pub fn import(&mut self, new: Vec<Note>) -> io::Result<(usize, usize)> {
        let mut ids = Vec::with_capacity(new.len());

        for _ in &new {
            ids.push(new_id()?);
        }

        self.change(|notes| {
            let (mut added, mut skipped) = (0, 0);

            for (mut note, id) in new.into_iter().zip(ids) {
                let known = notes.iter().any(|old| {
                    old.created == note.created
                        && old.title == note.title
                        && old.text == note.text
                        && old.checks.len() == note.checks.len()
                });

                if known {
                    skipped += 1;
                } else {
                    note.id = id;
                    notes.push(note);
                    added += 1;
                }
            }

            (added, skipped)
        })
    }
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_can_be_empty() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("notes.json");
        let mut notes = Notes::open(&path).unwrap();

        notes.add_folder(" Work / Trips ").unwrap();
        notes.add_folder("Work").unwrap();
        assert_eq!(
            Notes::open(&path).unwrap().folders(),
            ["Work", "Work/Trips"]
        );
        notes.add(note("a", "b"), 1).unwrap();
        assert_eq!(notes.folders().len(), 2, "other changes keep it");
        notes.move_folder("Work", "Job").unwrap();
        assert_eq!(notes.folders(), ["Job", "Job/Trips"]);
        notes.move_folder("Job/Trips", "").unwrap();
        notes.move_folder("Job", "").unwrap();
        assert!(notes.folders().is_empty());
    }

    #[test]
    fn what_is_locked_stays_as_it_is() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("notes.json");
        let mut notes = Notes::open(&path).unwrap();
        let id = notes
            .add(
                Note {
                    folder: "Work/Trips".to_owned(),
                    ..note("a", "b")
                },
                1,
            )
            .unwrap();
        let change = |notes: &mut Notes| notes.rewrite(&id, 2, false, |note| note.text.push('!'));

        notes.lock_folder("Work", true).unwrap();
        assert!(notes.is_locked(notes.get(&id).unwrap()));
        assert!(notes.is_locked_folder("Work/Trips") && !notes.is_locked_folder("Workshop"));
        assert!(change(&mut notes).is_err());
        assert!(notes.move_to(&id, Place::Trash, 2).is_err());
        assert!(notes.file_under(&id, "").is_err());
        assert!(notes.trash_folder("Work", 2).is_err());
        assert!(notes.move_folder("Work", "Job").is_err());
        // Pinning changes nothing in it.
        assert!(notes.edit(&id, None, |note| note.pinned = true).unwrap());

        notes.lock_folder("Work", false).unwrap();
        assert!(change(&mut notes).unwrap());

        // One note keeps the folder around it.
        notes.edit(&id, None, |note| note.locked = true).unwrap();
        assert!(notes.trash_folder("Work", 2).is_err());
        assert_eq!(Notes::open(&path).unwrap().get(&id).unwrap().text, "b!");
    }

    #[test]
    fn a_folder_can_have_an_order_of_its_own() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("notes.json");
        let mut notes = Notes::open(&path).unwrap();

        notes.add_folder("Work").unwrap();
        assert_eq!(notes.folder_order("Work"), None);
        notes.order_folder("Work", Some(Order::Title)).unwrap();
        notes.order_folder("Work", Some(Order::Created)).unwrap();
        // It goes where the folder goes, and is kept.
        notes.move_folder("Work", "Job").unwrap();

        let mut notes = Notes::open(&path).unwrap();

        assert_eq!(notes.folder_order("Work"), None);
        assert_eq!(notes.folder_order("Job"), Some(Order::Created));
        notes.order_folder("Job", None).unwrap();
        assert_eq!(notes.folder_order("Job"), None);
    }

    #[test]
    fn a_folder_can_leave_the_sidebar() {
        let dir = tempfile::tempdir().unwrap();
        let mut notes = Notes::open(&dir.path().join("notes.json")).unwrap();

        notes.add_folder("Work/Trips").unwrap();
        notes.list_folder("Work", false).unwrap();
        assert!(!notes.is_listed("Work/Trips") && notes.is_listed("Home"));
        // The mark follows the folder.
        notes.move_folder("Work", "Job").unwrap();
        assert!(!notes.is_listed("Job") && notes.is_listed("Work"));
        notes.list_folder("Job/Trips", true).unwrap();
        assert!(notes.is_listed("Job/Trips"));
    }

    #[test]
    fn a_database_is_read_as_a_table_and_a_board_as_its_words() {
        let mut table = database::Database::starter();

        table.set(1, 1, "See [[Trip]]");

        let data = Note {
            kind: NoteKind::Database,
            text: table.to_text(),
            ..Note::default()
        };

        assert_eq!(data.heading(), "Untitled database");
        assert!(data.links_to("trip") && data.matches("see") && !data.matches("choices"));
        assert!(data.plain_text().contains("| Name | Status | Date |"));
        assert!(NoteKind::Database.check("hello").is_err());

        let dir = tempfile::tempdir().unwrap();
        let mut notes = Notes::open(&dir.path().join("notes.json")).unwrap();
        let id = notes.add(data, 1).unwrap();

        notes.relink("Trip", "The \"big\" one").unwrap();

        let table = database::Database::parse(&notes.get(&id).unwrap().text).unwrap();

        assert_eq!(table.value(1, 1), "See [[The \"big\" one]]");
    }

    fn note(title: &str, text: &str) -> Note {
        Note {
            title: title.to_owned(),
            text: text.to_owned(),
            ..Note::default()
        }
    }

    fn titles(notes: &[&Note]) -> Vec<String> {
        notes.iter().map(|note| note.title.clone()).collect()
    }

    #[test]
    fn notes_are_kept_pinned_first_and_newest_first() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("notes.json");
        let mut notes = Notes::open(&path).unwrap();
        let old = notes.add(note("old", ""), 1).unwrap();

        notes.add(note("new", ""), 2).unwrap();
        assert_eq!(titles(&notes.search(Place::Notes, "")), ["new", "old"]);

        notes.edit(&old, None, |note| note.pinned = true).unwrap();
        let notes = Notes::open(&path).unwrap();
        assert_eq!(titles(&notes.search(Place::Notes, "")), ["old", "new"]);
        // Pinning is not an edit.
        assert_eq!(notes.get(&old).unwrap().updated, 1);
    }

    #[test]
    fn two_programs_do_not_undo_each_other() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("notes.json");
        let mut window = Notes::open(&path).unwrap();
        let mut command = Notes::open(&path).unwrap();

        window.add(note("from the window", ""), 1).unwrap();
        command.add(note("from the command", ""), 2).unwrap();
        window.add(note("again", ""), 3).unwrap();

        assert_eq!(Notes::open(&path).unwrap().all().len(), 3);
    }

    #[test]
    fn a_damaged_file_is_never_written_over() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("notes.json");
        let mut notes = Notes::open(&path).unwrap();

        notes.add(note("a", ""), 1).unwrap();
        fs::write(&path, "{ half").unwrap();

        assert!(Notes::open(&path).is_err());
        assert!(notes.add(note("b", ""), 2).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "{ half");
    }

    #[test]
    fn search_reads_everything_and_labels() {
        let mut shopping = note("Shopping", "for Dashain");
        shopping.checks = vec![Check {
            text: "Marigold garland".to_owned(),
            done: true,
        }];
        shopping.labels = vec!["Home".to_owned()];

        assert!(shopping.matches("marigold shop"));
        assert!(shopping.matches("#ho dashain"));
        assert!(!shopping.matches("#dashain"));
        assert!(shopping.matches(""));
        assert_eq!(
            shopping.plain_text(),
            "Shopping\nfor Dashain\n[x] Marigold garland"
        );
    }

    #[test]
    fn links_are_read_from_the_text_and_the_checklist() {
        let mut trip = note(
            "Trip",
            "See [[Fewa Mail]] and [[ himal bank ]], not [[]] or [[open",
        );

        trip.checks.push(Check {
            text: "Ask [[Maya]]".to_owned(),
            done: false,
        });

        assert_eq!(trip.links(), ["Fewa Mail", "himal bank", "Maya"]);
        assert!(trip.links_to("Himal Bank"));
        assert!(!trip.links_to("Himal"));
        assert!(!trip.links_to(""));
    }

    #[test]
    fn notes_from_before_sketches_still_open() {
        let old: Note = serde_json::from_str(r#"{"id":"1","title":"old"}"#).unwrap();

        assert_eq!(old.paper, Paper::Plain);
        assert!(old.sketch.is_none());
        assert!(!old.is_empty());
    }

    #[test]
    fn hash_words_label_a_quick_note() {
        let note = Note::from_text(" buy #milk for tea #home #घर #Home ");

        assert_eq!(note.text, "buy #milk for tea");
        assert_eq!(note.labels, ["milk", "home", "घर"]);

        let plain = Note::from_text("fix issue #12");

        assert_eq!(plain.text, "fix issue #12");
        assert!(plain.labels.is_empty());
        assert_eq!(Note::from_text("#home").text, "#home");
    }

    #[test]
    fn the_trash_keeps_notes_for_a_week() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("notes.json");
        let mut notes = Notes::open(&path).unwrap();
        let id = notes.add(note("gone", ""), 1).unwrap();

        notes.move_to(&id, Place::Trash, 1000).unwrap();
        notes.sweep(1000 + 6 * DAY).unwrap();
        assert_eq!(notes.search(Place::Trash, "").len(), 1);

        notes.sweep(1000 + 7 * DAY).unwrap();
        assert!(notes.all().is_empty());
        assert!(!disk::backup_path(&path).exists());
    }

    #[test]
    fn a_restored_note_is_not_swept() {
        let dir = tempfile::tempdir().unwrap();
        let mut notes = Notes::open(&dir.path().join("notes.json")).unwrap();
        let id = notes.add(note("back", ""), 1).unwrap();

        notes.move_to(&id, Place::Trash, 1000).unwrap();
        notes.move_to(&id, Place::Notes, 2000).unwrap();
        notes.sweep(1000 + 30 * DAY).unwrap();
        assert_eq!(notes.search(Place::Notes, "").len(), 1);
    }

    #[test]
    fn a_note_of_pictures_is_called_one() {
        let mut album = note("", "![](files/a.png)\n\n![Lake](files/b.png)");

        assert_eq!(album.first_picture(), Some("files/a.png"));
        album.text = "![](files/a.png)".into();
        assert_eq!(album.heading(), "Picture");
        album.text.push_str("\n\nAt the lake");
        assert_eq!(album.heading(), "At the lake");
        // One on the web is not loaded.
        album.text = "see ![x](https://example.com/a.png) and ![y](files/c.png)".into();
        assert_eq!(album.first_picture(), Some("files/c.png"));
        assert_eq!(note("", "a ![ b").first_picture(), None);
    }

    #[test]
    fn a_reminder_comes_once() {
        let dir = tempfile::tempdir().unwrap();
        let mut notes = Notes::open(&dir.path().join("notes.json")).unwrap();
        let mut call = note("Call", "");

        call.remind_at = Some(100);
        let id = notes.add(call, 1).unwrap();
        let mut take = |now| notes.take_due(now, |_, _| None).unwrap();

        assert!(take(99).is_empty());
        assert_eq!(take(100).len(), 1);
        assert!(take(101).is_empty());

        // Until it is answered it is known that it came.
        assert_eq!(notes.get(&id).unwrap().rang, Some(100));
        notes.edit(&id, None, |note| note.answer()).unwrap();
        assert!(!notes.get(&id).unwrap().has_reminder());
    }

    #[test]
    fn a_repeated_reminder_comes_again_also_while_put_off() {
        let dir = tempfile::tempdir().unwrap();
        let mut notes = Notes::open(&dir.path().join("notes.json")).unwrap();
        let mut water = note("Water the plants", "");

        water.set_reminder(Some(100), Some(remind::Repeat::new(1, remind::Unit::Day)));

        let id = notes.add(water, 1).unwrap();
        let next = |_: &remind::Repeat, at: u64| Some(at + 100);

        assert_eq!(notes.take_due(150, next).unwrap().len(), 1);
        assert_eq!(notes.get(&id).unwrap().next_reminder(), Some(200));

        notes.edit(&id, None, |note| note.snooze(160)).unwrap();
        assert_eq!(notes.get(&id).unwrap().next_reminder(), Some(160));
        assert_eq!(notes.take_due(160, next).unwrap().len(), 1);

        let now = notes.get(&id).unwrap();

        assert_eq!((now.remind_at, now.snoozed), (Some(200), None));
        assert!(now.repeat.is_some());
        // One that never moves on would come every few seconds.
        assert_eq!(notes.take_due(200, |_, at| Some(at)).unwrap().len(), 1);
        assert_eq!(notes.get(&id).unwrap().next_reminder(), None);
    }

    #[test]
    fn versions_are_kept_after_a_pause_and_before_a_big_loss() {
        let dir = tempfile::tempdir().unwrap();
        let mut notes = Notes::open(&dir.path().join("notes.json")).unwrap();
        let id = notes.add(note("Plan", "one"), 1_000).unwrap();
        let texts = |notes: &Notes| -> Vec<String> {
            let versions = notes.versions(&id).unwrap();

            versions.into_iter().map(|version| version.text).collect()
        };
        let set = |notes: &mut Notes, text: &str, now: u64| {
            notes
                .rewrite(&id, now, false, |note| note.text = text.to_owned())
                .unwrap();
        };

        // Typing on: no version for every save.
        set(&mut notes, "one two", 1_010);
        assert!(texts(&notes).is_empty());

        set(&mut notes, "one two three", 2_000);
        assert_eq!(texts(&notes), ["one two"]);

        let long = "word ".repeat(100);

        set(&mut notes, &long, 2_010);
        set(&mut notes, "", 2_020);
        assert_eq!(texts(&notes), [long.as_str(), "one two"]);

        for step in 0..30 {
            set(&mut notes, &format!("{step}"), 10_000 + step * 1_000);
        }

        assert_eq!(texts(&notes).len(), history::KEEP);

        // Deleted for good, its versions go too.
        notes.remove(&id).unwrap();
        assert!(notes.versions(&id).unwrap().is_empty());
        assert_eq!(
            fs::read_dir(history::folder(&notes.path)).unwrap().count(),
            0
        );
    }

    #[test]
    fn folders_are_listed_with_those_around_them_and_can_move() {
        let dir = tempfile::tempdir().unwrap();
        let mut notes = Notes::open(&dir.path().join("notes.json")).unwrap();

        for (title, folder) in [("a", "Work/Trips/2026"), ("b", "Work old"), ("c", "")] {
            let note = Note {
                folder: clean_folder(folder),
                ..note(title, "")
            };

            notes.add(note, 1).unwrap();
        }

        assert_eq!(
            notes.folders(),
            ["Work", "Work/Trips", "Work/Trips/2026", "Work old"]
        );
        assert_eq!(notes.move_folder("Work", " Home / Old/").unwrap(), 1);
        assert_eq!(
            notes.folders(),
            [
                "Home",
                "Home/Old",
                "Home/Old/Trips",
                "Home/Old/Trips/2026",
                "Work old"
            ]
        );
        assert_eq!(notes.move_folder("Work old", "").unwrap(), 1);
        assert!(!notes.folders().contains(&"Work old".to_owned()));
    }

    #[test]
    fn a_folder_can_be_pinned_copied_and_deleted() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("notes.json");
        let mut notes = Notes::open(&path).unwrap();

        for folder in ["Work", "Work/Trips", "Workshop"] {
            let note = Note {
                folder: folder.to_owned(),
                ..note(folder, "")
            };

            notes.add(note, 1).unwrap();
        }

        notes.add_folder("Work/Empty").unwrap();
        notes.pin_folder("Work", true).unwrap();
        notes
            .copy_folder("Work", "Job", 2, |note| note.title.push('!'))
            .unwrap();

        let mut notes = Notes::open(&path).unwrap();
        let titles: Vec<&str> = notes
            .all()
            .iter()
            .filter(|note| note.is_in("Job"))
            .map(|note| note.title.as_str())
            .collect();

        assert_eq!(titles.len(), 2);
        assert!(titles.contains(&"Work!") && titles.contains(&"Work/Trips!"));
        assert!(notes.folders().contains(&"Job/Empty".to_owned()));
        assert!(notes.is_pinned("Work") && !notes.is_pinned("Job"));

        // The pin goes where the folder goes.
        notes.move_folder("Work", "Old/Work").unwrap();
        assert!(notes.is_pinned("Old/Work"));

        notes.trash_folder("Old/Work", 3).unwrap();
        assert!(!notes.is_pinned("Old/Work"));
        assert_eq!(
            notes.folders(),
            ["Job", "Job/Empty", "Job/Trips", "Workshop"]
        );
        assert_eq!(notes.search(Place::Trash, "").len(), 2);
    }

    #[test]
    fn links_follow_a_new_title() {
        let dir = tempfile::tempdir().unwrap();
        let mut notes = Notes::open(&dir.path().join("notes.json")).unwrap();
        let id = notes
            .add(note("", "[[trip|that]] and [[Trip#Day 1]], [[Trips]]"), 1)
            .unwrap();
        let trip = notes.add(note("Trip", ""), 1).unwrap();

        // Something is still called that.
        assert_eq!(notes.relink("Trip", "Journey").unwrap(), 0);

        notes
            .edit(&trip, None, |note| note.title = "Journey".to_owned())
            .unwrap();
        assert_eq!(notes.relink("Trip", "Journey").unwrap(), 1);
        assert_eq!(
            notes.get(&id).unwrap().text,
            "[[Journey|that]] and [[Journey#Day 1]], [[Trips]]"
        );
    }

    #[test]
    fn a_revision_tells_edits_apart() {
        let one = note("ab", "c");

        assert_ne!(one.revision(), note("a", "bc").revision());
        assert_eq!(
            one.revision(),
            Note {
                pinned: true,
                ..one.clone()
            }
            .revision()
        );
    }

    #[test]
    fn importing_twice_adds_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let mut notes = Notes::open(&dir.path().join("notes.json")).unwrap();
        let mut old = note("Old", "text");

        old.created = 5;
        assert_eq!(notes.import(vec![old.clone()]).unwrap(), (1, 0));
        assert_eq!(notes.import(vec![old]).unwrap(), (0, 1));
    }
}

// endregion: --- Tests
