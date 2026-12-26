//! E-books, office documents, texts and pictures, read as pages of a note that nobody writes in.

use super::{super::document::Doc, Notebook, Shown, ending, guarded, is_picture, stem};
use crate::notebook::cards::Popup;
use aujar_vault::notes::{
    Note, NoteKind,
    blocks::{self, Block, Kind},
    database::Database,
    docx,
    epub::{self, INSIDE, Part},
    files, office,
};
use gpui::{AnyElement, Context, SharedString, Window, div, point, prelude::*, px, rgb};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashMap},
    path::{Path, PathBuf},
    sync::Arc,
};

/// Blocks and cells drawn at once: a book in one chapter comes in pieces.
const AT_ONCE: usize = 400;
/// The page's width, and the room beside it.
const PAGE: f32 = 700.;
const LETTERS: std::ops::RangeInclusive<i8> = -4..=10;
/// Books whose place is remembered.
const PLACES: usize = 200;
/// Letters of a text at most.
const MAX_TEXT: usize = 32 * 1024 * 1024;

/// Where one was reading.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
struct Place {
    chapter: usize,
    piece: usize,
    block: usize,
    /// Steps larger than the letters of notes.
    letters: i8,
}

/// The pictures of a book, while it is open.
struct Folder(PathBuf);

impl Folder {
    fn new() -> std::io::Result<Self> {
        let around = crate::support::files::cache_dir().join("reader");

        std::fs::create_dir_all(&around)?;

        // Those of a window that was not closed properly.
        for old in std::fs::read_dir(&around)?.flatten() {
            let is_old = old
                .metadata()
                .and_then(|about| about.modified())
                .is_ok_and(|time| time.elapsed().is_ok_and(|age| age.as_secs() > 7 * 86_400));

            if is_old {
                let _ = std::fs::remove_dir_all(old.path());
            }
        }

        let next = super::NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let folder = around.join(format!("{}-{next}", std::process::id()));

        // Of another process that had this number.
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir(&folder)?;
        Ok(Self(folder))
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

type Pictures = HashMap<String, PathBuf>;

/// What was read of a file.
pub(super) struct Read {
    book: Option<Arc<epub::Book>>,
    folder: Option<Arc<Folder>>,
    chapter: Chapter,
}

/// A chapter, cut into pieces that are drawn at once, and its pictures.
#[derive(Default)]
struct Chapter {
    pieces: Vec<Vec<Part>>,
    pictures: Pictures,
}

pub(super) struct Text {
    read: Read,
    at: Place,
    doc: Option<Doc>,
    /// The block to show once it is drawn, and how many frames it may take.
    aim: Option<(usize, u8)>,
}

/// Where to go in a chapter.
enum Go {
    To { piece: usize, block: usize },
    Last,
    Place(String),
}

fn plain(block: Block) -> Part {
    Part {
        block,
        places: Vec::new(),
    }
}

/// `parts` in pieces of about [`AT_ONCE`]; long tables in several with the same head.
fn cut(parts: Vec<Part>) -> Vec<Vec<Part>> {
    let mut pieces: Vec<Vec<Part>> = Vec::new();
    let mut weight = AT_ONCE;
    let mut put = |part: Part| {
        let own = part.block.rows.iter().map(Vec::len).sum::<usize>().max(1);

        if weight + own > AT_ONCE {
            pieces.push(Vec::new());
            weight = 0;
        }

        weight += own;

        if let Some(piece) = pieces.last_mut() {
            piece.push(part);
        }
    };

    for part in parts {
        let wide = part.block.rows.first().map_or(1, Vec::len).max(1);
        let most = (AT_ONCE / wide).max(4);

        if part.block.rows.len() <= most {
            put(part);
            continue;
        }

        let Part { block, places } = part;
        let mut rows = block.rows.clone().into_iter();
        let head = rows.next().unwrap_or_default();
        let rows: Vec<Vec<String>> = rows.collect();

        for (at, some) in rows.chunks(most - 1).enumerate() {
            put(Part {
                block: Block {
                    rows: std::iter::once(head.clone())
                        .chain(some.iter().cloned())
                        .collect(),
                    ..block.clone()
                },
                places: if at == 0 { places.clone() } else { Vec::new() },
            });
        }
    }

    if pieces.is_empty() {
        pieces.push(vec![plain(Block::new(
            Kind::Text,
            "There is nothing in it.",
        ))]);
    }

    pieces
}

/// The file a text calls `path`, beside it. Only pictures.
fn beside(folder: &Path, path: &str) -> Option<PathBuf> {
    let far = path.contains("://") || path.starts_with(['/', '\\']) || !is_picture(path);

    (!far)
        .then(|| folder.join(path.replace("%20", " ")))
        .filter(|file| file.is_file())
}

fn text_blocks(kind: &str, bytes: &[u8]) -> Result<Vec<Block>, String> {
    if bytes.len() > MAX_TEXT {
        return Err("it is too large".to_owned());
    }

    let text = String::from_utf8_lossy(bytes);
    let text = text.trim_start_matches('\u{feff}');

    Ok(match kind {
        "md" | "markdown" => blocks::parse(text),
        // Its lines are lines, and its marks only letters.
        "txt" | "log" => text
            .replace("\r\n", "\n")
            .split("\n\n")
            .map(|part| part.trim_matches('\n'))
            .filter(|part| !part.trim().is_empty())
            .map(|part| Block::new(Kind::Text, part))
            .collect(),
        "csv" => match Database::from_csv(text) {
            Some(table) => blocks::parse(&table.to_markdown()),
            None => vec![Block::new(Kind::Code(String::new()), text)],
        },
        _ => vec![Block::new(Kind::Code(kind.to_owned()), text.trim_end())],
    })
}

impl Read {
    pub(super) fn of(name: &str, bytes: &[u8], around: Option<PathBuf>) -> Result<Self, String> {
        let kind = ending(name);

        if kind == "epub" {
            let book = Arc::new(epub::Book::open(bytes.to_vec())?);
            let folder = Folder::new().ok().map(Arc::new);
            let chapter = chapter_of(&book, folder.as_deref(), 0)?;

            return Ok(Self {
                book: Some(book),
                folder,
                chapter,
            });
        }

        let mut folder = None;
        let mut pictures = Pictures::new();
        let blocks = if is_picture(name) {
            let own = Folder::new().map_err(|error| error.to_string())?;
            let file = own.0.join(format!("0.{kind}"));

            std::fs::write(&file, bytes).map_err(|error| error.to_string())?;
            pictures.insert(name.to_owned(), file);
            folder = Some(Arc::new(own));
            vec![Block::new(
                Kind::File {
                    picture: true,
                    path: name.to_owned(),
                },
                "",
            )]
        } else if kind == "docx" {
            blocks::parse(&docx::to_markdown(bytes)?)
        } else if let Some(text) = office::to_markdown(&kind, bytes) {
            blocks::parse(&text?)
        } else {
            text_blocks(&kind, bytes)?
        };

        for block in &blocks {
            if let Kind::File { path, .. } = &block.kind
                && let Some(file) = around.as_deref().and_then(|around| beside(around, path))
            {
                pictures.insert(path.clone(), file);
            }
        }

        Ok(Self {
            book: None,
            folder,
            chapter: Chapter {
                pieces: cut(blocks.into_iter().map(plain).collect()),
                pictures,
            },
        })
    }
}

/// The chapter `at`, with its pictures written into `folder`.
fn chapter_of(book: &epub::Book, folder: Option<&Folder>, at: usize) -> Result<Chapter, String> {
    let parts = book.parts(at)?;
    let mut pictures = Pictures::new();

    for part in &parts {
        let Kind::File { path, .. } = &part.block.kind else {
            continue;
        };

        if let Some(folder) = folder
            && !pictures.contains_key(path)
            && is_picture(path)
            && let Some(bytes) = book.picture(path)
        {
            // Named here: what the book says is not to be trusted with that.
            let file = folder
                .0
                .join(format!("{at}-{}.{}", pictures.len(), ending(path)));

            if std::fs::write(&file, bytes).is_ok() {
                pictures.insert(path.clone(), file);
            }
        }
    }

    // One that is missing says nothing.
    let parts = parts
        .into_iter()
        .filter(|part| match &part.block.kind {
            Kind::File { path, .. } => pictures.contains_key(path),
            _ => true,
        })
        .collect();

    Ok(Chapter {
        pieces: cut(parts),
        pictures,
    })
}

/// `[words](book:...)` as only its words: in a note it would lead nowhere.
fn without_inner_links(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    let mark = format!("]({INSIDE}");

    while let Some((before, after)) = rest.split_once(&mark) {
        match before.rfind('[') {
            Some(at) => {
                out.push_str(&before[..at]);
                out.push_str(&before[at + 1..]);
            }
            None => out.push_str(before),
        }

        rest = after.split_once(')').map_or("", |(_, next)| next);
    }

    out.push_str(rest);
    out
}

fn places() -> BTreeMap<String, Place> {
    std::fs::read(aujar_vault::reading_path())
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

impl Text {
    pub(super) fn title(&self) -> Option<String> {
        self.read
            .book
            .as_ref()
            .map(|book| book.title.clone())
            .filter(|title| !title.is_empty() && title != "Unknown Title")
    }

    fn count(&self) -> usize {
        self.read
            .book
            .as_ref()
            .map_or(1, |book| book.chapters.len())
    }

    fn name_of(&self, chapter: usize) -> String {
        self.read
            .book
            .as_ref()
            .and_then(|book| book.chapters.get(chapter))
            .map(|chapter| chapter.title.clone())
            .filter(|title| !title.is_empty())
            .unwrap_or_else(|| format!("Part {}", chapter + 1))
    }

    /// Whether there is more after what is shown, or before it.
    fn has_more(&self, back: bool) -> bool {
        if back {
            self.at.chapter + self.at.piece > 0
        } else {
            self.at.chapter + 1 < self.count() || self.at.piece + 1 < self.read.chapter.pieces.len()
        }
    }
}

impl Notebook {
    fn reading(&self) -> Option<&Text> {
        match &self.reader.as_ref()?.shown {
            Shown::Text(text) => Some(text),
            _ => None,
        }
    }

    fn reading_mut(&mut self) -> Option<&mut Text> {
        match &mut self.reader.as_mut()?.shown {
            Shown::Text(text) => Some(text),
            _ => None,
        }
    }

    pub(in crate::notebook) fn reading_doc(&self) -> Option<&Doc> {
        self.reading()?.doc.as_ref()
    }

    pub(in crate::notebook) fn reading_doc_mut(&mut self) -> Option<&mut Doc> {
        self.reading_mut()?.doc.as_mut()
    }

    /// The picture a page calls `path`: of the open file, else one kept with the notes.
    pub(in crate::notebook) fn picture_file(&self, path: &str) -> Option<PathBuf> {
        match &self.reader {
            // Nothing of the notes in a file from anywhere.
            Some(_) => self.reading()?.read.chapter.pictures.get(path).cloned(),
            None => files::find(self.notes.path(), path),
        }
    }

    /// How much larger the letters are than in notes.
    pub(in crate::notebook) fn letters(&self) -> f32 {
        self.reading()
            .map_or(1., |text| 1. + f32::from(text.at.letters) * 0.1)
    }

    /// The name of the open book among the places.
    fn place_name(&self) -> Option<String> {
        let reader = self.reader.as_ref()?;

        Some(match (&reader.origin, self.reading()?.title()) {
            (_, Some(title)) => title,
            (super::Origin::File(path, _), None) => path.display().to_string(),
            _ => reader.name.clone(),
        })
    }

    pub(super) fn show_text(&mut self, read: Read, window: &mut Window, cx: &mut Context<Self>) {
        let Some(reader) = &mut self.reader else {
            return;
        };

        reader.shown = Shown::Text(Box::new(Text {
            read,
            at: Place::default(),
            doc: None,
            aim: None,
        }));

        let place = self
            .place_name()
            .and_then(|name| places().get(&name).copied())
            .unwrap_or_default();
        let count = self.reading().map_or(1, Text::count);

        if let Some(text) = self.reading_mut() {
            text.at.letters = place.letters.clamp(*LETTERS.start(), *LETTERS.end());
        }

        let go = Go::To {
            piece: place.piece,
            block: place.block,
        };

        if place.chapter > 0 && place.chapter < count {
            self.go_to_chapter(place.chapter, go, window, cx);
        } else {
            self.go_in_chapter(go, window, cx);
        }
    }

    /// Remember where one is, before going on or closing.
    pub(in crate::notebook) fn keep_reading(&mut self, cx: &Context<Self>) {
        let Some(name) = self.place_name() else {
            return;
        };
        let top = self.note_scroll.bounds().top();
        let Some(text) = self.reading_mut() else {
            return;
        };

        // Not drawn yet: it is where it is to go.
        if let Some((block, _)) = text.aim {
            text.at.block = block;
        } else if let Some(doc) = &text.doc {
            text.at.block = doc
                .pieces
                .iter()
                .position(|piece| {
                    piece
                        .area
                        .read(cx)
                        .bounds()
                        .is_some_and(|bounds| bounds.bottom() > top)
                })
                .unwrap_or(0);
        }

        let at = text.at;
        let mut places = places();

        if places.get(&name).copied().unwrap_or_default() == at {
            return;
        }

        places.insert(name.clone(), at);

        while places.len() > PLACES {
            let Some(other) = places.keys().find(|known| **known != name).cloned() else {
                break;
            };

            places.remove(&other);
        }

        let saved = serde_json::to_vec(&places)
            .map_err(std::io::Error::from)
            .and_then(|bytes| {
                aujar_vault::disk::replace_only(&aujar_vault::reading_path(), &bytes)
            });

        if let Err(error) = saved {
            tracing::warn!(%error, "the place in the book was not saved");
        }
    }

    fn go_to_chapter(&mut self, at: usize, go: Go, window: &Window, cx: &mut Context<Self>) {
        let Some(id) = self.reader.as_ref().map(|reader| reader.id) else {
            return;
        };
        let Some(text) = self.reading().filter(|text| at < text.count()) else {
            return;
        };
        let Some(book) = text.read.book.clone() else {
            return;
        };
        let folder = text.read.folder.clone();

        cx.spawn_in(window, async move |this, cx| {
            let chapter = cx
                .background_executor()
                .spawn(async move { guarded(|| chapter_of(&book, folder.as_deref(), at)) })
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                if this.reader.as_ref().is_none_or(|reader| reader.id != id) {
                    return;
                }

                let chapter = chapter.unwrap_or_else(|error| Chapter {
                    pieces: vec![vec![plain(Block::new(
                        Kind::Text,
                        format!("This part cannot be shown: {error}."),
                    ))]],
                    ..Chapter::default()
                });

                if let Some(text) = this.reading_mut() {
                    text.read.chapter = chapter;
                    text.at.chapter = at;
                }

                this.go_in_chapter(go, window, cx);
            });
        })
        .detach();
    }

    fn go_in_chapter(&mut self, go: Go, window: &mut Window, cx: &mut Context<Self>) {
        let Some(text) = self.reading_mut() else {
            return;
        };
        let last = text.read.chapter.pieces.len().saturating_sub(1);
        let (piece, block) = match go {
            Go::To { piece, block } => (piece.min(last), block),
            Go::Last => (last, 0),
            Go::Place(place) => text
                .read
                .chapter
                .pieces
                .iter()
                .enumerate()
                .find_map(|(piece, parts)| {
                    let block = parts.iter().position(|part| part.places.contains(&place))?;

                    Some((piece, block))
                })
                .unwrap_or_default(),
        };

        text.at.piece = piece;
        text.at.block = block;
        text.aim = (block > 0).then_some((block, 12));
        self.note_scroll.set_offset(point(px(0.), px(0.)));
        self.show_piece(window, cx);
        self.keep_reading(cx);
    }

    /// Make the page of what is shown: also when something was changed in it, which nobody can.
    pub(in crate::notebook) fn show_piece(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(text) = self.reading() else {
            return;
        };
        let parts = text.read.chapter.pieces.get(text.at.piece);
        let blocks: Vec<Block> = parts
            .into_iter()
            .flatten()
            .map(|part| part.block.clone())
            .collect();
        let doc = self.doc_of(blocks, window, cx);

        for area in doc.iter().flat_map(Doc::fields) {
            area.update(cx, |area, cx| area.set_editable(false, cx));
        }

        if let Some(text) = self.reading_mut() {
            text.doc = doc;
        }

        cx.notify();
    }

    /// Go to the block that is looked for, once it was drawn where it is.
    pub(super) fn tend_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((block, tries)) = self.reading().and_then(|text| text.aim) else {
            return;
        };
        let bounds = self
            .reading_doc()
            .and_then(|doc| doc.pieces.get(block))
            .and_then(|piece| piece.area.read(cx).bounds());

        if let Some(bounds) = bounds {
            self.scroll_note_to(bounds.top(), 0.03);
        }

        if let Some(text) = self.reading_mut() {
            text.aim = (bounds.is_none() && tries > 0).then(|| (block, tries - 1));
        }

        cx.on_next_frame(window, |_, _, cx| cx.notify());
    }

    /// The next piece or chapter, or the one before.
    pub(super) fn turn_part(&mut self, back: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(text) = self.reading().filter(|text| text.has_more(back)) else {
            return;
        };
        let Place { chapter, piece, .. } = text.at;
        let within = if back {
            piece.checked_sub(1)
        } else {
            Some(piece + 1).filter(|piece| *piece < text.read.chapter.pieces.len())
        };

        match (within, back) {
            (Some(piece), _) => self.go_in_chapter(Go::To { piece, block: 0 }, window, cx),
            (None, true) => self.go_to_chapter(chapter - 1, Go::Last, window, cx),
            (None, false) => {
                self.go_to_chapter(chapter + 1, Go::To { piece: 0, block: 0 }, window, cx);
            }
        }
    }

    /// A link to another place in the book: `book:<chapter>#<place>`.
    pub(in crate::notebook) fn follow_inside(
        &mut self,
        address: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((chapter, place)) = address
            .strip_prefix(INSIDE)
            .and_then(|rest| rest.split_once('#'))
            .and_then(|(chapter, place)| Some((chapter.parse().ok()?, place)))
        else {
            return;
        };
        let place = place
            .replace("%28", "(")
            .replace("%29", ")")
            .replace("%20", " ");

        if self
            .reading()
            .is_some_and(|text| text.at.chapter == chapter)
        {
            self.go_in_chapter(Go::Place(place), window, cx);
        } else {
            self.go_to_chapter(chapter, Go::Place(place), window, cx);
        }
    }

    pub(super) fn size_letters(&mut self, up: Option<bool>, cx: &mut Context<Self>) {
        self.keep_reading(cx);

        if let Some(text) = self.reading_mut() {
            let now = text.at.letters;

            text.at.letters = match up {
                Some(true) => now + 1,
                Some(false) => now - 1,
                None => 0,
            }
            .clamp(*LETTERS.start(), *LETTERS.end());
            // The same words stay in sight.
            text.aim = Some((text.at.block, 12));
        }

        self.dress_all(cx);
        self.keep_reading(cx);
        cx.notify();
    }

    /// What is read as a note of its own: of a book the chapter shown.
    fn make_note(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(text) = self.reading() else {
            return;
        };
        let chapter = &text.read.chapter;
        let title = match &text.read.book {
            Some(book) => {
                let name = text.name_of(text.at.chapter);

                if book.title.is_empty() {
                    name
                } else {
                    format!("{}: {name}", book.title)
                }
            }
            None => self
                .reader
                .as_ref()
                .map_or_else(String::new, |reader| stem(&reader.name).to_owned()),
        };
        let mut parts: Vec<Block> = chapter
            .pieces
            .iter()
            .flatten()
            .map(|part| part.block.clone())
            .collect();
        let mut kept: HashMap<String, String> = HashMap::new();
        let mut wrong = None;

        for block in &mut parts {
            let Kind::File { path, .. } = &mut block.kind else {
                continue;
            };
            let Some(file) = chapter.pictures.get(path) else {
                continue;
            };

            if !kept.contains_key(path) {
                match files::keep_file(self.notes.path(), file) {
                    Ok(new) => {
                        kept.insert(path.clone(), new);
                    }
                    Err(error) => wrong = Some(error.to_string()),
                }
            }

            if let Some(new) = kept.get(path) {
                path.clone_from(new);
            }
        }

        if let Some(error) = wrong {
            self.fail(format!("The pictures were not kept: {error}"));
            return;
        }

        self.note_instead(
            Note {
                kind: NoteKind::Document,
                title,
                text: without_inner_links(&blocks::write(&parts)),
                ..Note::default()
            },
            window,
            cx,
        );
    }

    // ---- Drawing ---------------------------------------------------------------------------

    pub(super) fn text_buttons(&self, text: &Text, cx: &mut Context<Self>) -> Vec<AnyElement> {
        if text.count() < 2 {
            return Vec::new();
        }

        let open = self.pop == Some(Popup::Chapters);
        let menu = open.then(|| {
            let look = self.look;
            let rows: Vec<AnyElement> = (0..text.count())
                .map(|at| {
                    self.menu_row(
                        SharedString::from(format!("chapter-{at}")),
                        None,
                        text.name_of(at),
                    )
                    .when(at == text.at.chapter, |this| {
                        this.text_color(rgb(look.accent_ink)).child(self.icon(
                            "icons/check.svg",
                            14.,
                            look.accent_ink,
                        ))
                    })
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.pop = None;
                        this.go_to_chapter(at, Go::To { piece: 0, block: 0 }, window, cx);
                        cx.notify();
                    }))
                    .into_any_element()
                })
                .collect();

            self.popup("chapters", 290., rows, cx)
        });

        vec![
            div()
                .relative()
                .child(
                    self.icon_button("reader-chapters", "icons/list.svg", "Chapters", open)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.pop = Some(Popup::Chapters);
                            cx.notify();
                        })),
                )
                .children(menu)
                .into_any_element(),
        ]
    }

    pub(super) fn words_rows(&self, text: &Text, cx: &mut Context<Self>) -> Vec<AnyElement> {
        vec![
            self.note_row(
                ("Larger letters", "icons/zoom-in.svg", "Ctrl +"),
                |this, _, cx| this.size_letters(Some(true), cx),
                cx,
            ),
            self.note_row(
                ("Smaller letters", "icons/zoom-out.svg", "Ctrl -"),
                |this, _, cx| this.size_letters(Some(false), cx),
                cx,
            ),
            self.menu_line(),
            self.note_row(
                if text.read.book.is_some() {
                    ("Make a note of this chapter", "icons/file-text.svg", "")
                } else {
                    ("Make a note of it", "icons/file-text.svg", "")
                },
                Self::make_note,
                cx,
            ),
        ]
    }

    pub(super) fn text_body(
        &self,
        text: &Text,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let look = self.look;
        let small = self.is_small();
        let gutter = if small { 20. } else { 58. };
        let pieces = text.read.chapter.pieces.len();
        let more = text.has_more(true) || text.has_more(false);
        let tools = more.then(|| {
            let mut place = if text.count() > 1 {
                format!("{} of {}", text.at.chapter + 1, text.count())
            } else {
                format!("{} of {pieces}", text.at.piece + 1)
            };

            if text.count() > 1 && pieces > 1 {
                place.push_str(&format!(" \u{b7} {}/{pieces}", text.at.piece + 1));
            }

            let turn = |back: bool, cx: &mut Context<Self>| {
                let (id, icon, tip) = if back {
                    ("part-back", "icons/chevron-left.svg", "Before   Left")
                } else {
                    ("part-next", "icons/chevron-right.svg", "Next   Right")
                };

                self.icon_button(id, icon, tip, false)
                    .when(!text.has_more(back), |this| this.opacity(0.35))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.turn_part(back, window, cx);
                    }))
                    .into_any_element()
            };

            self.tools_pill(vec![
                turn(true, cx),
                div()
                    .px_2()
                    .text_size(px(12.5))
                    .text_color(rgb(look.ink2))
                    .child(place)
                    .into_any_element(),
                turn(false, cx),
            ])
        });

        div()
            .flex_1()
            .min_h_0()
            .relative()
            .child(
                div()
                    .id("reader-text")
                    .track_scroll(&self.note_scroll)
                    .size_full()
                    .overflow_y_scroll()
                    .on_scroll(cx.listener(|_, _: &gpui::ScrollEvent, window, cx| {
                        cx.on_next_frame(window, |_, _, cx| cx.notify());
                    }))
                    .child(
                        div().min_h_full().flex().justify_center().child(
                            div()
                                .w_full()
                                .max_w(px(PAGE + 2. * gutter))
                                .px(px(gutter))
                                .pt(px(if small { 18. } else { 34. }))
                                .pb(px(90.))
                                .children(text.doc.as_ref().map(|doc| self.page(doc, window, cx))),
                        ),
                    ),
            )
            .children(tools)
            .into_any_element()
    }
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_texts_come_in_pieces() {
        let lines: Vec<Part> = (0..AT_ONCE * 2 + 1)
            .map(|at| plain(Block::new(Kind::Text, at.to_string())))
            .collect();
        let pieces = cut(lines);

        assert_eq!(pieces.len(), 3);
        assert_eq!(pieces[2][0].block.text, (AT_ONCE * 2).to_string());

        // Every piece of a table has its head.
        let rows: Vec<Vec<String>> = (0..500).map(|row| vec![row.to_string(); 4]).collect();
        let pieces = cut(vec![plain(Block {
            kind: Kind::Table,
            rows,
            ..Block::default()
        })]);
        let count: usize = pieces
            .iter()
            .flatten()
            .map(|part| part.block.rows.len() - 1)
            .sum();

        assert!(pieces.len() > 4);
        assert_eq!(count, 499);
        assert!(
            pieces
                .iter()
                .flatten()
                .all(|part| part.block.rows[0][0] == "0")
        );
        assert_eq!(cut(Vec::new()).len(), 1);
    }

    #[test]
    fn texts_are_shown_as_they_are_meant() {
        let kinds = |kind: &str, text: &str| -> Vec<Kind> {
            text_blocks(kind, text.as_bytes())
                .unwrap()
                .into_iter()
                .map(|block| block.kind)
                .collect()
        };

        assert_eq!(kinds("md", "# A\n\n- b"), [Kind::Heading(1), Kind::Bullet]);
        assert_eq!(kinds("txt", "# A\r\n\r\n- b"), [Kind::Text, Kind::Text]);
        assert_eq!(kinds("json", "{}"), [Kind::Code("json".to_owned())]);
        assert_eq!(kinds("csv", "a,b\n1,2"), [Kind::Table]);
    }

    #[test]
    fn inner_links_leave_their_words() {
        assert_eq!(
            without_inner_links("See [there](book:2#x) and [here](https://a.b)."),
            "See there and [here](https://a.b)."
        );
    }

    #[test]
    fn only_pictures_beside_a_text_are_shown() {
        let folder = tempfile::tempdir().unwrap();

        std::fs::write(folder.path().join("a b.png"), b"x").unwrap();
        std::fs::write(folder.path().join("secret.txt"), b"x").unwrap();

        assert!(beside(folder.path(), "a%20b.png").is_some());
        assert!(beside(folder.path(), "secret.txt").is_none());
        assert!(beside(folder.path(), "/etc/a.png").is_none());
        assert!(beside(folder.path(), "https://a.b/c.png").is_none());
    }
}

// endregion: --- Tests
