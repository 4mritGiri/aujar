//! Files opened to read, in the place of a note: PDFs ([`pdf`], with [`sheets`] what is done to
//! their pages), and e-books, office documents, texts and pictures ([`book`]), which are shown as
//! notes are. Nothing in them is loaded from the web.

pub(super) mod book;
mod pdf;
mod sheets;

use super::{Notebook, Page, cards::Popup, document::is_picture, look::corners};
use crate::text_area::{TextArea, TextAreaEvent};
use aujar_vault::notes::{
    Note, NoteKind,
    blocks::{self, Block, Kind},
    files,
};
use gpui::{
    AnyElement, App, Context, Entity, Focusable, FontWeight, KeyDownEvent, PathPromptOptions,
    Pixels, Point, SharedString, Window, div, prelude::*, px, rgb, rgba,
};
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::SystemTime,
};

const OFFICE: [&str; 7] = ["docx", "xlsx", "xlsm", "pptx", "odt", "ods", "odp"];
const TEXTS: [&str; 24] = [
    "md", "markdown", "txt", "csv", "log", "json", "xml", "html", "htm", "yml", "yaml", "toml",
    "ini", "rs", "py", "js", "ts", "css", "sh", "sql", "c", "cpp", "java", "kt",
];
/// Larger files are not opened.
const LARGEST: u64 = 1024 * 1024 * 1024;

static NEXT: AtomicU64 = AtomicU64::new(0);

/// Where a file is from, and so where it is saved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Origin {
    New,
    /// With when it was changed last.
    File(PathBuf, Option<SystemTime>),
    /// Kept with a note, which calls it this.
    Note {
        note: String,
        path: String,
    },
}

pub(super) struct Reader {
    /// What was asked for another one comes too late.
    id: u64,
    name: String,
    origin: Origin,
    bytes: Arc<Vec<u8>>,
    shown: Shown,
    saving: bool,
    /// How far the note under it was scrolled.
    back: Point<Pixels>,
}

enum Shown {
    Loading,
    Failed(String),
    /// The password is asked for; `wrong` when one was given already.
    Locked {
        area: Entity<TextArea>,
        wrong: bool,
    },
    Pdf(Box<pdf::Pdf>),
    Text(Box<book::Text>),
}

/// What was read off the UI thread.
enum Loaded {
    Locked,
    Pdf(aujar_pdf::read::Book),
    Text(book::Read),
}

pub(super) fn ending(name: &str) -> String {
    name.rsplit_once('.')
        .map_or_else(String::new, |(_, ending)| ending.to_lowercase())
}

pub(super) fn can_read(name: &str) -> bool {
    let ending = ending(name);

    matches!(ending.as_str(), "pdf" | "epub")
        || OFFICE.contains(&ending.as_str())
        || TEXTS.contains(&ending.as_str())
        || is_picture(name)
}

/// Whether the launcher offers to read it here: what is written for reading, not every text.
pub(crate) fn is_document(name: &str) -> bool {
    let ending = ending(name);

    matches!(ending.as_str(), "pdf" | "epub" | "md" | "markdown") || OFFICE.contains(&&*ending)
}

/// The name without its ending.
fn stem(name: &str) -> &str {
    name.rsplit_once('.').map_or(name, |(stem, _)| stem)
}

fn modified(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).ok()?.modified().ok()
}

fn read_file(path: &Path) -> Result<Vec<u8>, String> {
    let about = std::fs::metadata(path).map_err(|error| error.to_string())?;

    if !about.is_file() {
        return Err("it is not a file".to_owned());
    }

    if about.len() > LARGEST {
        return Err("it is larger than 1 GB".to_owned());
    }

    std::fs::read(path).map_err(|error| error.to_string())
}

/// Run what goes through a file of any origin: one that trips it up is an error, not the end of
/// the window.
fn guarded<T>(work: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(work))
        .unwrap_or_else(|_| Err("it is damaged".to_owned()))
}

fn load(
    name: &str,
    bytes: &[u8],
    password: &str,
    folder: Option<PathBuf>,
) -> Result<Loaded, String> {
    if ending(name) == "pdf" {
        return match aujar_pdf::read::Book::open(bytes.to_vec(), password) {
            Ok(book) => Ok(Loaded::Pdf(book)),
            Err(aujar_pdf::Fault::Password) => Ok(Loaded::Locked),
            Err(fault) => Err(fault.to_string()),
        };
    }

    book::Read::of(name, bytes, folder).map(Loaded::Text)
}

/// Write `bytes` in the place of the file at `path`, whole or not at all, with who may read it
/// staying as it is.
fn replace(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    // What a link leads to, not the link.
    let path = std::fs::canonicalize(path)?;
    let mut part = path.as_os_str().to_owned();

    part.push(".aujar-part");

    let part = PathBuf::from(part);
    let written = std::fs::write(&part, bytes)
        .and_then(|()| std::fs::set_permissions(&part, std::fs::metadata(&path)?.permissions()))
        .and_then(|()| std::fs::rename(&part, &path));

    if written.is_err() {
        let _ = std::fs::remove_file(&part);
    }

    written
}

/// Where a file is offered to be saved, and as what.
fn ask_name(reader: &Reader) -> (PathBuf, String) {
    let folder = match &reader.origin {
        Origin::File(path, _) => path.parent().map(Path::to_owned),
        _ => None,
    };
    let name = if reader.origin == Origin::New {
        reader.name.clone()
    } else {
        format!("{} (copy).{}", stem(&reader.name), ending(&reader.name))
    };

    (
        folder
            .or_else(aujar_config::platform::home_dir)
            .unwrap_or_else(std::env::temp_dir),
        name,
    )
}

impl Notebook {
    // ---- Opening ---------------------------------------------------------------------------

    /// Choose a file to open.
    pub(super) fn choose_file(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.pick_file("Open", window, cx, |this, path, window, cx| {
            this.open_file(path, window, cx);
        });
    }

    /// Let one file be chosen, and go on with it.
    fn pick_file(
        &mut self,
        verb: &'static str,
        window: &Window,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, PathBuf, &mut Window, &mut Context<Self>) + 'static,
    ) {
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(verb.into()),
        });

        cx.spawn_in(window, async move |this, cx| {
            let chosen = chosen.await;
            let _ = this.update_in(cx, |this, window, cx| {
                match chosen {
                    Ok(Ok(Some(paths))) => {
                        if let Some(path) = paths.into_iter().next() {
                            then(this, path, window, cx);
                        }
                    }
                    Ok(Ok(None)) => {}
                    _ => this.fail("No file dialog on this desktop. Drop the file here instead"),
                }

                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn open_file(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let name = path
            .file_name()
            .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
        let changed = modified(&path);

        self.start_reading(
            name,
            Origin::File(path.clone(), changed),
            path,
            (window, cx),
        );
    }

    /// Open a file of the open note, `false` for one of a kind that is not shown here.
    pub(super) fn open_kept(
        &mut self,
        path: &str,
        (name, note): (&str, Option<String>),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(file) = files::find(self.notes.path(), path).filter(|_| can_read(path)) else {
            return false;
        };
        // One just written has its id once it is saved.
        self.save_note(cx);

        let open = self
            .form
            .as_ref()
            .and_then(|form| form.id())
            .map(str::to_owned);
        let note = note.or(open).unwrap_or_default();
        let kind = ending(path);
        // What it is called in the note may have no ending, or one of its own.
        let name = if ending(name) == kind {
            name.to_owned()
        } else if name.trim().is_empty() {
            format!("File.{kind}")
        } else {
            format!("{}.{kind}", name.trim())
        };

        self.start_reading(
            name,
            Origin::Note {
                note,
                path: path.to_owned(),
            },
            file,
            (window, cx),
        );
        true
    }

    /// Put away what is open, for a reader in its place. It comes back when that is closed.
    fn make_room(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        self.keep_tab(cx);

        if !self.may_leave(window, cx) {
            return false;
        }

        self.put_away();
        self.close_popups();
        self.over.close();
        self.menu = false;
        self.manage = None;
        self.drawer = false;
        window.focus(&self.focus_handle, cx);
        true
    }

    fn start_reading(
        &mut self,
        name: String,
        origin: Origin,
        file: PathBuf,
        (window, cx): (&mut Window, &mut Context<Self>),
    ) {
        let back = self
            .reader
            .as_ref()
            .map_or_else(|| self.note_scroll.offset(), |reader| reader.back);

        if !self.make_room(window, cx) {
            return;
        }

        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let known = can_read(&name);

        self.reader = Some(Reader {
            id,
            name: name.clone(),
            origin,
            bytes: Arc::default(),
            shown: if known {
                Shown::Loading
            } else {
                Shown::Failed("Files of this kind are not shown here".to_owned())
            },
            saving: false,
            back,
        });
        cx.notify();

        if !known {
            return;
        }

        cx.spawn_in(window, async move |this, cx| {
            let read = cx
                .background_executor()
                .spawn(async move { read_file(&file) })
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                let Some(reader) = this.reader.as_mut().filter(|reader| reader.id == id) else {
                    return;
                };

                match read {
                    Ok(bytes) => {
                        reader.bytes = Arc::new(bytes);
                        this.understand(String::new(), window, cx);
                    }
                    Err(error) => reader.shown = Shown::Failed(error),
                }

                cx.notify();
            });
        })
        .detach();
    }

    /// Read the bytes of the file, with the password that was given.
    fn understand(&mut self, password: String, window: &Window, cx: &mut Context<Self>) {
        let Some(reader) = &mut self.reader else {
            return;
        };

        reader.shown = Shown::Loading;

        let id = reader.id;
        let (name, bytes) = (reader.name.clone(), reader.bytes.clone());
        let folder = match &reader.origin {
            Origin::File(path, _) => path.parent().map(Path::to_owned),
            _ => None,
        };

        cx.spawn_in(window, async move |this, cx| {
            let given = password.clone();
            let loaded = cx
                .background_executor()
                .spawn(async move { guarded(|| load(&name, &bytes, &given, folder)) })
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                if this.reader.as_ref().is_none_or(|reader| reader.id != id) {
                    return;
                }

                match loaded {
                    Ok(Loaded::Locked) => this.ask_password(!password.is_empty(), window, cx),
                    Ok(Loaded::Pdf(book)) => this.show_pdf(book, password, cx),
                    Ok(Loaded::Text(read)) => this.show_text(read, window, cx),
                    Err(error) => {
                        if let Some(reader) = &mut this.reader {
                            reader.shown = Shown::Failed(error);
                        }
                    }
                }

                cx.notify();
            });
        })
        .detach();
    }

    fn ask_password(&mut self, wrong: bool, window: &mut Window, cx: &mut Context<Self>) {
        let style = self.look.text_style(14., FontWeight::NORMAL, cx);
        let area = cx.new(|cx| {
            TextArea::new("", style, cx)
                .editable(true)
                .password()
                .placeholder("Password")
        });

        cx.subscribe_in(&area, window, Self::on_field).detach();
        window.focus(&area.focus_handle(cx), cx);

        if let Some(reader) = &mut self.reader {
            reader.shown = Shown::Locked { area, wrong };
        }
    }

    fn give_password(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(Reader {
            shown: Shown::Locked { area, .. },
            ..
        }) = &self.reader
        {
            let password = area.read(cx).text().to_owned();

            if !password.is_empty() {
                window.focus(&self.focus_handle, cx);
                self.understand(password, window, cx);
                cx.notify();
            }
        }
    }

    // ---- Closing ---------------------------------------------------------------------------

    /// Whether the open file has changes that are nowhere else.
    pub(super) fn reader_changed(&self, cx: &App) -> bool {
        self.pdf()
            .is_some_and(|pdf| pdf.sheets.is_changed() || pdf.is_writing(cx))
    }

    pub(super) fn is_reader_saving(&self) -> bool {
        self.reader.as_ref().is_some_and(|reader| reader.saving)
    }

    /// Take the reader away, with its pictures out of the graphics memory at the next frame.
    pub(super) fn drop_reader(&mut self) {
        if let Some(Reader {
            shown: Shown::Pdf(pdf),
            ..
        }) = self.reader.take()
        {
            self.spent.extend(pdf.pictures());
        }
    }

    pub(super) fn close_reader(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(back) = self.reader.as_ref().map(|reader| reader.back) else {
            return;
        };

        if self.may_leave(window, cx) {
            self.put_away();
            self.show_tab(self.tab, window, cx);
            self.note_scroll.set_offset(back);
            cx.notify();
        }
    }

    /// Escape, when nothing lies over it: out of the text on a page, out of the tools, out.
    pub(super) fn reader_escape(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.leave_tools(window, cx) {
            self.close_reader(window, cx);
        }
    }

    // ---- Fields and keys -------------------------------------------------------------------

    /// What a field of the reader says; `false` for other fields.
    pub(super) fn reader_field(
        &mut self,
        area: &Entity<TextArea>,
        event: &TextAreaEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let asks = matches!(
            self.reader.as_ref().map(|reader| &reader.shown),
            Some(Shown::Locked { area: own, .. }) if own == area
        );
        let writes = self.pdf().is_some_and(|pdf| pdf.is_typing_in(area));

        if !asks && !writes {
            return false;
        }

        match event {
            TextAreaEvent::Submit if asks => self.give_password(window, cx),
            TextAreaEvent::Escape => self.reader_escape(window, cx),
            _ => cx.notify(),
        }

        true
    }

    /// Keys while a file is open, before its text and the rest of the window have them.
    pub(super) fn reader_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.reader.is_none() || self.over.is_open() {
            return false;
        }

        let key = event.keystroke.key.as_str();
        let modifiers = &event.keystroke.modifiers;
        let command = modifiers.control || modifiers.platform;

        // A field has the letters.
        let typing = self.pdf().is_some_and(pdf::Pdf::is_typing);

        if typing {
            if command && key == "enter" {
                self.put_words(window, cx);
                return true;
            }

            if command && key == "s" {
                self.save_pdf(modifiers.shift, window, cx);
                return true;
            }

            return false;
        }

        let own = self.focus_handle.is_focused(window);
        let pdf = self.pdf().is_some();

        match key {
            "s" if command && pdf => self.save_pdf(modifiers.shift, window, cx),
            // There is nothing to save, and nothing to find in.
            "s" | "f" | "h" if command => {}
            "z" | "y" if command && pdf => self.step_pdf(modifiers.shift || key == "y", cx),
            "+" | "=" if command => self.larger(Some(true), cx),
            "-" if command => self.larger(Some(false), cx),
            "0" if command => self.larger(None, cx),
            "pageup" | "pagedown" if !command => self.scroll_reader(key == "pageup", 0.9, cx),
            "space" if own => self.scroll_reader(modifiers.shift, 0.9, cx),
            "up" | "down" if own && !command => self.scroll_reader(key == "up", 0.1, cx),
            "home" | "end" if own => self.scroll_reader(key == "home", f32::INFINITY, cx),
            "left" | "right" if own && !command && !modifiers.alt => {
                if pdf {
                    self.step_page(key == "left", cx);
                } else {
                    self.turn_part(key == "left", window, cx);
                }
            }
            _ => return false,
        }

        cx.notify();
        true
    }

    /// The pages, or the letters: larger, smaller, or as at first.
    fn larger(&mut self, up: Option<bool>, cx: &mut Context<Self>) {
        if self.pdf().is_some() {
            self.zoom_pdf(up, cx);
        } else {
            self.size_letters(up, cx);
        }
    }

    /// Up or down by a part of what is seen.
    fn scroll_reader(&mut self, up: bool, part: f32, cx: &mut Context<Self>) {
        let scroll = self
            .pdf()
            .map_or(&self.note_scroll, |pdf| &pdf.scroll)
            .clone();
        let most = scroll.max_offset().y.abs();
        let by = (scroll.bounds().size.height * part).min(most);
        let mut offset = scroll.offset();

        offset.y = (if up { offset.y + by } else { offset.y - by }).clamp(-most, px(0.));
        scroll.set_offset(offset);
        cx.notify();
    }

    // ---- Into the notes --------------------------------------------------------------------

    /// Add `note` to the folder shown, and open it in the place of the file.
    fn note_instead(&mut self, note: Note, window: &mut Window, cx: &mut Context<Self>) {
        let folder = match &self.page {
            Page::Folder(folder) => folder.clone(),
            _ => String::new(),
        };

        if self.notes.is_locked_folder(&folder) {
            self.fail("This folder is locked. Unlock it to put something in it");
            return;
        }

        let kept = self
            .notes
            .add(Note { folder, ..note }, crate::support::time::now_secs())
            .map_err(|error| error.to_string());

        match kept {
            Ok(id) => {
                // What was drawn on a page asks first.
                if self.may_leave(window, cx) {
                    self.open_note(&id, window, cx);
                }
            }
            Err(error) => self.fail(error),
        }
    }

    /// Keep a copy of the file, in a new note.
    fn keep_in_note(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(reader) = &self.reader else {
            return;
        };

        if self.reader_changed(cx) {
            self.fail("Save it first: the note would get the file as it was");
            return;
        }

        match files::keep(self.notes.path(), &reader.name, &reader.bytes) {
            Ok(path) => {
                let picture = is_picture(&path);
                let title = stem(&reader.name).to_owned();
                let text = if picture {
                    String::new()
                } else {
                    reader.name.clone()
                };
                let text = blocks::write(&[Block::new(Kind::File { picture, path }, text)]);

                self.note_instead(
                    Note {
                        kind: NoteKind::Document,
                        title,
                        text,
                        ..Note::default()
                    },
                    window,
                    cx,
                );
            }
            Err(error) => self.fail(format!("It was not kept: {error}")),
        }
    }

    fn open_elsewhere(&mut self) {
        let file = match self.reader.as_ref().map(|reader| &reader.origin) {
            Some(Origin::File(path, _)) => Some(path.clone()),
            Some(Origin::Note { path, .. }) => files::find(self.notes.path(), path),
            _ => None,
        };

        if let Some(file) = file {
            crate::support::files::open_path(&file);
        }
    }

    /// Save the file as it was opened, under another name.
    fn save_copy(&mut self, cx: &mut Context<Self>) {
        if let Some(reader) = &self.reader {
            let bytes = reader.bytes.clone();

            self.save_as(reader.name.clone(), move || Ok(bytes.to_vec()), cx);
        }
    }

    // ---- Drawing ---------------------------------------------------------------------------

    /// What the file is called on screen.
    pub(super) fn reader_name(&self) -> Option<SharedString> {
        let reader = self.reader.as_ref()?;
        let title = match &reader.shown {
            Shown::Text(text) => text.title(),
            _ => None,
        };

        Some(
            title
                .unwrap_or_else(|| stem(&reader.name).to_owned())
                .into(),
        )
    }

    /// The buttons of the open file, right in the bar.
    pub(super) fn reader_buttons(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(reader) = &self.reader else {
            return Vec::new();
        };
        let mut buttons = match &reader.shown {
            Shown::Pdf(pdf) => self.pdf_buttons(pdf, cx),
            Shown::Text(text) => self.text_buttons(text, cx),
            _ => Vec::new(),
        };
        let open = self.pop == Some(Popup::Reader);
        let menu = open.then(|| {
            let rows = self.reader_rows(reader, cx);

            self.popup("reader-menu", 250., rows, cx)
        });

        buttons.push(
            div()
                .relative()
                .child(
                    self.icon_button("reader-more", "icons/more.svg", "More", open)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.pop = Some(Popup::Reader);
                            cx.notify();
                        })),
                )
                .children(menu)
                .into_any_element(),
        );
        buttons
    }

    fn reader_rows(&self, reader: &Reader, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut rows = match &reader.shown {
            Shown::Pdf(pdf) => self.pdf_rows(pdf, cx),
            Shown::Text(text) => self.words_rows(text, cx),
            _ => Vec::new(),
        };
        let read = !reader.bytes.is_empty();

        if !rows.is_empty() {
            rows.push(self.menu_line());
        }

        if read && !matches!(reader.origin, Origin::Note { .. }) {
            rows.push(self.note_row(
                ("Keep it in a note", "icons/note.svg", ""),
                Self::keep_in_note,
                cx,
            ));
        }

        if read && !matches!(reader.shown, Shown::Pdf(_)) {
            rows.push(self.note_row(
                ("Save a copy\u{2026}", "icons/download.svg", ""),
                |this, _, cx| this.save_copy(cx),
                cx,
            ));
        }

        if reader.origin != Origin::New {
            rows.push(self.note_row(
                ("Open with another program", "icons/arrow-up-right.svg", ""),
                |this, _, _| this.open_elsewhere(),
                cx,
            ));
        }

        rows
    }

    pub(super) fn reader_page(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(reader) = &self.reader else {
            return div().into_any_element();
        };
        let look = self.look;
        // A small window has these in its bar.
        let head = (!self.is_small()).then(|| {
            div()
                .flex()
                .items_center()
                .flex_shrink_0()
                .gap(px(4.))
                .h(px(42.))
                .px_3()
                .border_b_1()
                .border_color(rgba(look.line))
                .child(
                    self.icon_button("reader-back", "icons/arrow-left.svg", "Close   Esc", false)
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.close_reader(window, cx);
                        })),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .px(px(6.))
                        .truncate()
                        .text_size(px(13.5))
                        .font_weight(FontWeight::SEMIBOLD)
                        .children(self.reader_name()),
                )
                .children(self.reader_buttons(cx))
        });
        let body = match &reader.shown {
            Shown::Loading => self.empty(
                "icons/loader.svg",
                "Opening\u{2026}",
                reader.name.clone(),
                None,
            ),
            Shown::Failed(error) => self.empty(
                "icons/file.svg",
                "It cannot be shown",
                format!("{}: {error}", reader.name),
                (reader.origin != Origin::New).then(|| {
                    self.button("reader-elsewhere", "Open with Another Program", false)
                        .on_click(cx.listener(|this, _, _, _| this.open_elsewhere()))
                        .into_any_element()
                }),
            ),
            Shown::Locked { area, wrong } => self.password_page(area, *wrong, cx),
            Shown::Pdf(pdf) => self.pdf_body(pdf, window, cx),
            Shown::Text(text) => self.text_body(text, window, cx),
        };

        corners(div(), self.detail_corners())
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .overflow_hidden()
            .children(head)
            .child(body)
            .into_any_element()
    }

    fn password_page(
        &self,
        area: &Entity<TextArea>,
        wrong: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let look = self.look;

        div()
            .flex_1()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_3()
            .p_6()
            .child(self.icon("icons/lock.svg", 30., look.ink3))
            .child(
                div()
                    .text_size(px(17.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("This file has a password"),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .w(px(300.))
                    .max_w_full()
                    .child(self.boxed(area.clone()))
                    .child(self.button("reader-unlock", "Open", true).on_click(
                        cx.listener(|this, _, window, cx| this.give_password(window, cx)),
                    )),
            )
            .when(wrong, |this| {
                this.child(
                    div()
                        .text_size(px(12.5))
                        .text_color(rgb(look.bad))
                        .child("That was not the password"),
                )
            })
            .into_any_element()
    }

    /// Something small over the bottom of the page.
    fn tools_pill(&self, inside: Vec<AnyElement>) -> AnyElement {
        div()
            .absolute()
            .left_0()
            .right_0()
            .bottom(px(16.))
            .px_2()
            .flex()
            .justify_center()
            .child(
                self.raised(12.)
                    .id("reader-tools")
                    .occlude()
                    .max_w_full()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_center()
                    .gap(px(2.))
                    .p(px(5.))
                    .children(inside),
            )
            .into_any_element()
    }
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_are_told_by_their_endings() {
        assert!(can_read("A book.EPUB") && can_read("a.b.pdf") && can_read("x.docx"));
        assert!(!can_read("a.zip") && !can_read("pdf"));
        assert_eq!(stem("a.b.pdf"), "a.b");
    }

    #[test]
    fn a_file_is_replaced_whole() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("a.pdf");

        assert!(replace(&file, b"x").is_err());
        std::fs::write(&file, b"old").unwrap();

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;

            std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o640)).unwrap();
            replace(&file, b"new").unwrap();

            let mode = std::fs::metadata(&file).unwrap().permissions().mode();

            assert_eq!(mode & 0o777, 0o640);
        }

        replace(&file, b"new").unwrap();
        assert_eq!(std::fs::read(&file).unwrap(), b"new");
        assert_eq!(std::fs::read_dir(folder.path()).unwrap().count(), 1);
    }

    #[test]
    fn what_trips_over_a_file_is_an_error() {
        assert!(guarded::<()>(|| panic!("no")).is_err());
        assert_eq!(guarded(|| Ok(1)), Ok(1));
    }
}

// endregion: --- Tests
