//! The open note. It saves itself as you type.

use super::{
    Confirm, Notebook, Page, board::BoardUi, database::Db, document::Doc, find::Find,
    look::corners, pad::Pad, when,
};
use crate::{
    support::{text::first_chars, time::now_secs, vault_session},
    text_area::TextArea,
    theme::rounded_px,
};
use aujar_vault::{
    Item, Kind, Secret,
    notes::{
        Check, Color, Note, NoteKind, Notes, Paper, Place, Width, clean_folder, epub, files, html,
        library,
        takeout::{self, Brought},
        zip,
    },
};
use gpui::{
    AnyElement, App, Bounds, Context, Entity, Focusable, FontWeight, PathPromptOptions,
    SharedString, Window, canvas, div, fill, point, prelude::*, px, rgb, rgba, size,
};
use std::time::Duration;

/// How long after the last key the note is saved.
const SAVE_AFTER: Duration = Duration::from_millis(600);
/// The colors offered under a note. One with another color (from Keep) shows that one too.
const TINTS: [Color; 5] = [
    Color::Default,
    Color::Yellow,
    Color::Green,
    Color::Blue,
    Color::Pink,
];
/// The size of a note's text, and between the dots of dotted paper.
pub(super) const TEXT: f32 = 15.;
const DOTS: f32 = 20.;
/// Ruled paper has at least this many lines.
const RULED: f32 = 12.;
/// Folders offered under a note; others are typed.
const FOLDERS: usize = 16;

/// What is open under the note.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Tray {
    Reminder,
    Labels,
    Folder,
}

/// A note that is no text.
pub(super) enum Data {
    Db(Box<Db>),
    Board(Box<BoardUi>),
    /// Its text is not what it should be, and stays as it is.
    Broken(String),
}

/// The open note.
pub(super) struct NoteForm {
    /// `None` until a new note is first saved.
    id: Option<String>,
    pub(super) title: Entity<TextArea>,
    pub(super) text: Entity<TextArea>,
    /// A document as blocks; `text` is not used then.
    pub(super) doc: Option<Doc>,
    pub(super) data: Option<Data>,
    checks: Vec<(Entity<TextArea>, bool)>,
    labels: Entity<TextArea>,
    folder: Entity<TextArea>,
    pub(super) remind: Entity<TextArea>,
    /// Color, pin, place, reminder, paper, drawing: what has no text field.
    pub(super) note: Note,
    /// The sketch pad, while it is open.
    pub(super) pad: Option<Pad>,
    pub(super) find: Option<Find>,
    pub(super) tray: Option<Tray>,
    dirty: bool,
    /// The words last read or saved here: anything else in the file is someone else's edit.
    seen: String,
    /// The title when it was opened: links to it follow the new one.
    opened_as: String,
    /// Counts edits, so only the last one's timer saves.
    edits: u64,
    /// Its sums.
    pub(super) worked: super::sums::Worked,
    /// The block to go back to, wherever it moves.
    pub(super) mark: Option<gpui::EntityId>,
}

/// `Home, #work` as labels, each once.
pub(super) fn parse_labels(text: &str) -> Vec<String> {
    let mut labels: Vec<String> = Vec::new();

    for label in text.split(',') {
        let label = label.trim().trim_start_matches('#').trim();

        if !label.is_empty() && !labels.iter().any(|have| have == label) {
            labels.push(label.to_owned());
        }
    }

    labels
}

/// `title` as a file name that every system takes.
pub(super) fn file_name(title: &str, fallback: &str, extension: &str) -> String {
    let name = library::file_name(title);

    format!(
        "{}.{extension}",
        if name.is_empty() { fallback } else { &name }
    )
}

impl NoteForm {
    pub(super) fn id(&self) -> Option<&str> {
        self.id.as_deref()
    }

    pub(super) fn fields(&self) -> Vec<Entity<TextArea>> {
        let mut fields = vec![self.title.clone()];

        match &self.doc {
            Some(doc) => fields.extend(doc.fields().cloned()),
            None if self.data.is_none() => fields.push(self.text.clone()),
            None => {}
        }

        match &self.data {
            Some(Data::Db(db)) => fields.extend(db.fields()),
            Some(Data::Board(board)) => fields.extend(board.fields()),
            _ => {}
        }

        fields.extend(self.checks.iter().map(|(area, _)| area.clone()));
        fields.extend([
            self.labels.clone(),
            self.folder.clone(),
            self.remind.clone(),
        ]);
        fields.extend(
            self.find
                .iter()
                .flat_map(|find| [find.needle.clone(), find.with.clone()]),
        );
        fields.extend(self.pad.as_ref().and_then(Pad::field));
        fields
    }

    /// Where the text is typed: the field of a document's block, else the only one.
    pub(super) fn area(&self) -> &Entity<TextArea> {
        self.doc.as_ref().and_then(Doc::field).unwrap_or(&self.text)
    }

    /// Whether it is written in, and no database or board.
    pub(super) fn writes(&self) -> bool {
        self.note.kind.is_text()
    }

    /// Whether sums are worked out in it: in all but a database.
    pub(super) fn sums(&self) -> bool {
        self.writes() || matches!(self.data, Some(Data::Board(_)))
    }

    /// The fields that are the note itself.
    pub(super) fn content(&self) -> Vec<Entity<TextArea>> {
        let mut fields = vec![
            self.title.clone(),
            self.text.clone(),
            self.labels.clone(),
            self.folder.clone(),
        ];

        fields.extend(self.doc.iter().flat_map(Doc::fields).cloned());
        fields.extend(self.checks.iter().map(|(area, _)| area.clone()));
        fields
    }

    pub(super) fn set_folder(&self, folder: &str, cx: &mut App) {
        self.folder
            .update(cx, |area, cx| area.set_text(folder.to_owned(), cx));
    }

    /// Which block is marked.
    pub(super) fn marked_at(&self) -> Option<usize> {
        Some(self.doc.as_ref()?.spot(self.mark?)?.0)
    }

    pub(super) fn drop_checks(&mut self) {
        self.checks.clear();
        self.note.checks.clear();
    }

    pub(super) fn note(&self, cx: &App) -> Note {
        let read = |area: &Entity<TextArea>| area.read(cx).text().to_owned();
        Note {
            title: read(&self.title),
            // `text` keeps what a database or a board was read from.
            text: match (&self.doc, &self.data) {
                (Some(doc), _) => Some(doc.text(cx)),
                (_, Some(Data::Db(db))) => db.text(),
                (_, Some(Data::Board(board))) => board.text(),
                _ => None,
            }
            .unwrap_or_else(|| read(&self.text)),
            checks: self
                .checks
                .iter()
                .map(|(area, done)| Check {
                    text: read(area),
                    done: *done,
                })
                .filter(|check| !check.text.trim().is_empty())
                .collect(),
            labels: parse_labels(&read(&self.labels)),
            folder: clean_folder(&read(&self.folder)),
            marked: if self.doc.is_some() {
                self.marked_at()
            } else {
                self.note.marked
            },
            ..self.note.clone()
        }
    }
}

impl Notebook {
    pub(super) fn new_note(&mut self, kind: NoteKind, window: &mut Window, cx: &mut Context<Self>) {
        self.menu = false;

        self.start_note(
            Note {
                kind,
                width: if kind == NoteKind::Document {
                    super::prefs::page_width(self.settings.notes.width)
                } else {
                    Width::default()
                },
                ..Note::default()
            },
            window,
            cx,
        );
    }

    /// Open `note` as a new one in the view shown.
    pub(super) fn start_note(
        &mut self,
        mut note: Note,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Page::Label(label) = &self.page {
            note.labels.push(label.clone());
        }

        if let Page::Folder(folder) = &self.page {
            note.folder.clone_from(folder);
        }

        if self.notes.is_locked_folder(&note.folder) {
            self.fail("This folder is locked. Unlock it to put something in it");
            cx.notify();
            return;
        }

        if self.may_leave(window, cx) {
            self.put_away();
            self.open_form(None, note, window, cx);
        }
    }

    pub(super) fn open_note(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let open = self.form.as_ref().is_some_and(|form| form.id() == Some(id));

        if open || !self.may_leave(window, cx) {
            return;
        }

        self.put_away();
        // Not as far down as the one before it was.
        self.note_scroll.set_offset(gpui::Point::default());

        match self.notes.get(id).cloned() {
            Some(note) => self.open_form(Some(id.to_owned()), note, window, cx),
            None => self.fail("That note is not there any more"),
        }

        cx.notify();
    }

    pub(super) fn open_form(
        &mut self,
        id: Option<String>,
        note: Note,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let title = self.field_sized(
            &note.title,
            "Title",
            false,
            // The one of a board is in the bar above it.
            if note.kind == NoteKind::Board {
                (13., FontWeight::SEMIBOLD)
            } else {
                (self.note_sizes().0, FontWeight::SEMIBOLD)
            },
            window,
            cx,
        );
        let text = self.field_sized(
            &note.text,
            if self.sticky.is_some() {
                "Take a note\u{2026}"
            } else {
                "Take a note\u{2026} Type / for more, [[title]] for a link"
            },
            true,
            (self.note_sizes().1, FontWeight::NORMAL),
            window,
            cx,
        );
        let doc = self.make_doc(&note, window, cx);
        let data = self.make_data(&note, window, cx);
        let mut note = note;

        // They are to-dos of the page now.
        if doc.is_some() {
            note.checks.clear();
        }

        let checks = note
            .checks
            .iter()
            .map(|check| {
                (
                    self.field(&check.text, "List item", false, window, cx),
                    check.done,
                )
            })
            .collect();
        let labels = self.field(
            &note.labels.join(", "),
            "Tags, separated by commas",
            false,
            window,
            cx,
        );
        let folder = self.field(
            &note.folder,
            "Folder, for example Work/Trips",
            false,
            window,
            cx,
        );
        let remind = self.field("", "2h, tomorrow 9am, every mon 18:30", false, window, cx);

        let mark = note.marked.and_then(|at| {
            let piece = doc.as_ref()?.pieces.get(at)?;

            Some(piece.area.entity_id())
        });

        self.form = Some(NoteForm {
            id,
            title,
            text,
            doc,
            data,
            checks,
            labels,
            folder,
            remind,
            seen: note.revision(),
            opened_as: note.title.clone(),
            note,
            pad: None,
            find: None,
            tray: None,
            dirty: false,
            edits: 0,
            worked: super::sums::Worked::default(),
            mark,
        });
        self.work_out(false, cx);
        self.focus_text(window, cx);
        cx.notify();
    }

    fn make_data(&self, note: &Note, window: &mut Window, cx: &mut Context<Self>) -> Option<Data> {
        let made = match note.kind {
            NoteKind::Markdown | NoteKind::Document => return None,
            NoteKind::Database => self
                .make_db(&note.text, window, cx)
                .map(|db| Data::Db(Box::new(db))),
            NoteKind::Board => BoardUi::parse(&note.text).map(|board| Data::Board(Box::new(board))),
        };

        Some(made.unwrap_or_else(Data::Broken))
    }

    /// Give the keyboard to the open note's text.
    pub(super) fn focus_text(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(form) = &self.form {
            let handle = if form.writes() {
                form.area().focus_handle(cx)
            } else {
                self.focus_handle.clone()
            };

            window.focus(&handle, cx);
        }
    }

    /// The open note changed: save it once the typing pauses.
    pub(super) fn note_changed(&mut self, cx: &mut Context<Self>) {
        // Drawn next, it is shown as it was: see `undo_locked`.
        if self.is_open_locked() {
            self.untouched = true;
            cx.notify();
            return;
        }

        let Some(form) = self.form.as_mut() else {
            return;
        };

        form.dirty = true;
        form.edits += 1;

        // Whatever changed on a board, a text can be new, gone or somewhere else.
        if form.note.kind == NoteKind::Board {
            self.work_out(true, cx);
        }

        let Some(form) = self.form.as_ref() else {
            return;
        };
        let edits = form.edits;

        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SAVE_AFTER).await;

            let _ = this.update(cx, |this, cx| {
                if this.form.as_ref().is_some_and(|form| form.edits == edits) {
                    this.save_note(cx);
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    /// Save the open note if it changed. A new note with nothing in it is not kept.
    pub(super) fn save_note(&mut self, cx: &App) {
        let Some(form) = self.form.as_mut().filter(|form| form.dirty) else {
            return;
        };
        let note = form.note(cx);
        let now = now_secs();
        // Edited by a command or another window since: that text is kept as a version.
        let _ = self.notes.refresh();
        let foreign = form
            .id
            .as_deref()
            .and_then(|id| self.notes.get(id))
            .is_some_and(|stored| stored.revision() != form.seen);
        let revision = note.revision();
        let saved = match &form.id {
            None if note.is_empty() => return,
            None => self.notes.add(note, now).map(Some),
            Some(id) => {
                let new = note.clone();
                let edited = self.notes.rewrite(id, now, foreign, |old| {
                    let mut new = new;

                    // It is written when it is set: see `change_reminder`.
                    new.take_reminder(old);
                    *old = Note {
                        id: old.id.clone(),
                        created: old.created,
                        updated: old.updated,
                        trashed_at: old.trashed_at,
                        place: old.place,
                        ..new
                    };
                });

                match edited {
                    Ok(true) => Ok(None),
                    // Deleted elsewhere while it was open here: keep what is on screen.
                    Ok(false) => self.notes.add(note, now).map(Some),
                    Err(error) => Err(error),
                }
            }
        };

        match saved {
            Ok(id) => {
                form.dirty = false;
                form.seen = revision;

                if id.is_some() {
                    form.id = id;
                }

                if foreign {
                    self.fail("This note was also changed elsewhere. That text is in its history");
                }
            }
            Err(error) => self.fail(format!("The note is not saved: {error}")),
        }
    }

    /// What is in the file now was written here.
    pub(super) fn saw_note(&mut self) {
        if let Some(form) = self.form.as_mut()
            && let Some(note) = form.id.as_deref().and_then(|id| self.notes.get(id))
        {
            form.seen = note.revision();
        }
    }

    /// Save and close the open note: `false` when it could not be saved and stays.
    pub(super) fn close_note(&mut self, cx: &App) -> bool {
        self.save_note(cx);

        // Not saved (the disk is full, ...): keep it on screen rather than lose it.
        let lost = self
            .form
            .as_ref()
            .is_some_and(|form| form.dirty && !form.note(cx).is_empty());

        if !lost && let Some(form) = self.form.take() {
            let title = form.title.read(cx).text().trim().to_owned();

            // Only now: while it was typed, it could have been any title.
            if form.id.is_some() && title != form.opened_as.trim() {
                let linked = self.notes.relink(&form.opened_as, &title);

                self.report(linked.map_err(|error| error.to_string()));
            }
        }

        !lost
    }

    /// Show in the open note what a command, another window or an older version changed. What is
    /// typed here and not saved yet stays.
    pub(super) fn take_in(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(form) = self.form.as_ref().filter(|form| !form.dirty) else {
            return;
        };
        let Some(note) = form.id().and_then(|id| self.notes.get(id)).cloned() else {
            return;
        };
        let shown = form.note(cx);

        // A document whose text is written the same way stays as it is, with its caret.
        let blocks =
            (form.doc.is_some() && note.kind == NoteKind::Document && shown.text != note.text)
                .then(|| aujar_vault::notes::blocks::parse(&note.text));

        for (area, old, new) in [
            (&form.title, &shown.title, note.title.clone()),
            (&form.text, &shown.text, note.text.clone()),
            (
                &form.labels,
                &shown.labels.join(", "),
                note.labels.join(", "),
            ),
            (&form.folder, &shown.folder, note.folder.clone()),
        ] {
            if *old != new {
                area.update(cx, |area, cx| area.set_text(new, cx));
            }
        }

        // Changed elsewhere, or an older version: read it again.
        if !note.kind.is_text() && (shown.text != note.text || shown.kind != note.kind) {
            let data = self.make_data(&note, window, cx);

            if let Some(form) = self.form.as_mut() {
                form.data = data;
            }
        }

        // Its kind was changed: another editor.
        if shown.kind != note.kind {
            let doc = self.make_doc(&note, window, cx);

            if let Some(form) = self.form.as_mut() {
                form.doc = doc;
            }
        } else if let Some(blocks) = blocks {
            self.show_blocks(blocks, window, cx);
        }

        let checks = (shown.checks != note.checks && note.kind != NoteKind::Document).then(|| {
            note.checks
                .iter()
                .map(|check| {
                    let area = self.field(&check.text, "List item", false, window, cx);

                    (area, check.done)
                })
                .collect()
        });

        if let Some(form) = self.form.as_mut() {
            if let Some(checks) = checks {
                form.checks = checks;
            }

            // The drawing being made is newer.
            let sketch = if form.pad.is_some() {
                form.note.sketch.take()
            } else {
                note.sketch.clone()
            };

            form.seen = note.revision();
            form.note = Note { sketch, ..note };
        }

        self.work_out(false, cx);
        self.look_again(false, cx);
        cx.notify();
    }

    /// Enter in one of the note's single-line fields.
    pub(super) fn note_submit(
        &mut self,
        area: &Entity<TextArea>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(form) = self.form.as_ref() else {
            return;
        };

        if *area == form.folder || *area == form.labels {
            if let Some(form) = self.form.as_mut() {
                form.tray = None;
            }

            self.focus_text(window, cx);

            cx.notify();
        } else if *area == form.title {
            if form.doc.is_some() {
                self.enter(0, false, None, window, cx);
            } else {
                self.focus_text(window, cx);
            }
        } else if *area == form.remind {
            let typed = area.read(cx).text().to_owned();

            match when::parse_reminder(&typed, now_secs()) {
                Some((at, repeat)) => {
                    area.update(cx, |area, cx| area.set_text("", cx));
                    self.set_reminder(Some(at), repeat, cx);
                }
                None => {
                    self.fail("Try 2h, 18:30, tomorrow 9am, every mon 9am or 2026-12-24 18:00 (in the future)");
                    cx.notify();
                }
            }
        } else if let Some(at) = form.checks.iter().position(|(check, _)| check == area) {
            self.add_check(at + 1, window, cx);
        }
    }

    pub(super) fn add_check(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        let area = self.field("", "List item", false, window, cx);

        window.focus(&area.focus_handle(cx), cx);

        if let Some(form) = self.form.as_mut() {
            form.checks.insert(at.min(form.checks.len()), (area, false));
        }

        cx.notify();
    }

    /// Archive or restore the open note.
    pub(super) fn move_note(&mut self, id: &str, place: Place, cx: &mut Context<Self>) {
        if self.close_note(cx) {
            let moved = self.notes.move_to(id, place, now_secs());

            if self.report(moved.map_err(|error| error.to_string())) {
                self.say(match place {
                    Place::Notes => "Back in your notes",
                    Place::Archive => "Archived",
                    Place::Trash => "Moved to the Trash",
                });
            }
        }

        cx.notify();
    }

    pub(super) fn duplicate_note(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(mut note) = self.form.as_ref().map(|form| form.note(cx)) else {
            return;
        };

        if note.is_empty() || !self.may_leave(window, cx) {
            return;
        }

        note.id.clear();
        note.locked = false;
        note.comments.clear();
        note.title = format!("{} (Copy)", first_chars(note.heading(), 100));
        note.pinned = false;
        note.set_reminder(None, None);

        match self.notes.add(note, now_secs()) {
            Ok(id) => {
                self.open_note(&id, window, cx);
                self.say("Duplicated");
            }
            Err(error) => self.fail(format!("Not duplicated: {error}")),
        }

        cx.notify();
    }

    pub(super) fn export_note(&mut self, cx: &mut Context<Self>) {
        let Some(note) = self.form.as_ref().map(|form| form.note(cx)) else {
            return;
        };
        let name = file_name(note.heading(), "note", "md");
        let text = library::markdown(&note);

        self.save_as(name, move || Ok(text.into_bytes()), cx);
    }

    /// The open note as an e-book, with its pictures.
    pub(super) fn export_book(&mut self, cx: &mut Context<Self>) {
        let Some(note) = self.form.as_ref().map(|form| form.note(cx)) else {
            return;
        };
        let title = note.heading().to_owned();
        let name = file_name(&title, "note", "epub");
        let notes_file = self.notes.path().to_owned();

        self.save_as(
            name,
            move || {
                let mut pictures: Vec<(String, Vec<u8>)> = Vec::new();

                for shot in super::viewer::shots(&note.id, &note.text) {
                    let is_new = !pictures.iter().any(|(path, _)| *path == shot.path);

                    if let Some(bytes) = files::find(&notes_file, &shot.path)
                        .filter(|_| is_new)
                        .and_then(|file| std::fs::read(file).ok())
                    {
                        pictures.push((shot.path, bytes));
                    }
                }

                let chapter = (title.clone(), html::note(&note));
                let id = format!("urn:aujar:{}", note.id);

                zip::pack(&epub::files_of(&title, &id, &[chapter], pictures))
                    .ok_or_else(|| "it is too large".to_owned())
            },
            cx,
        );
    }

    /// Plain, ruled, dotted.
    pub(super) fn next_paper(&mut self, cx: &mut Context<Self>) {
        let Some(form) = self.form.as_mut() else {
            return;
        };

        form.note.paper = form.note.paper.next();

        let label = form.note.paper.label();

        self.say(format!("Paper: {label}"));
        self.note_changed(cx);
    }

    /// Change the text of the open note, and go on typing in it.
    pub(super) fn format(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        change: impl FnOnce(&mut TextArea, &mut Context<TextArea>),
    ) {
        if let Some(text) = self.form.as_ref().map(|form| form.area().clone()) {
            text.update(cx, change);
            window.focus(&text.focus_handle(cx), cx);
        }
    }

    pub(super) fn color_note(&mut self, color: Color, cx: &mut Context<Self>) {
        if let Some(form) = self.form.as_mut() {
            form.note.color = color;
        }

        self.note_changed(cx);
    }

    /// Open `tray` under the note, or close it.
    pub(super) fn toggle_tray(&mut self, tray: Tray, window: &mut Window, cx: &mut Context<Self>) {
        let Some(form) = self.form.as_mut() else {
            return;
        };

        form.tray = (form.tray != Some(tray)).then_some(tray);

        let field = match tray {
            Tray::Reminder => &form.remind,
            Tray::Labels => &form.labels,
            Tray::Folder => &form.folder,
        };

        if form.tray.is_some() {
            window.focus(&field.focus_handle(cx), cx);
        }

        cx.notify();
    }

    pub(super) fn note_to_vault(&mut self, id: &str, cx: &mut Context<Self>) {
        self.save_note(cx);

        let Some(note) = self.notes.get(id).cloned() else {
            return;
        };
        let item = Item {
            kind: Kind::Note,
            title: first_chars(note.heading(), 100),
            notes: Secret::new(note.plain_text()),
            labels: note.labels.clone(),
            favorite: note.pinned,
            ..Item::default()
        };
        let kept = vault_session::change(|vault| vault.put(item, now_secs()));

        // Only once it is safely in the vault.
        if self.report(kept) {
            self.form = None;

            let removed = self.notes.remove(id);

            if self.report(removed.map_err(|error| error.to_string())) {
                self.say("Moved to the vault");
            }
        }
    }

    pub(super) fn import_keep(&mut self, cx: &mut Context<Self>) {
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Import".into()),
        });

        cx.spawn(async move |this, cx| {
            let folder = match chosen.await {
                Ok(Ok(Some(paths))) => paths.into_iter().next(),
                Ok(Ok(None)) => return,
                _ => None,
            };
            let _ = this.update(cx, |this, cx| {
                if folder.is_some() {
                    this.say("Importing\u{2026}");
                }

                cx.notify();
            });
            // With its own view of the notes: pictures can be many, and writing goes on here.
            let brought = match folder {
                Some(folder) => cx
                    .background_executor()
                    .spawn(async move {
                        let takeout = takeout::read(&folder, now_secs())?;

                        takeout.bring(&mut Notes::open(&aujar_vault::notes_path())?)
                    })
                    .await
                    .map_err(|error| format!("Nothing imported: {error}")),
                None => Err(
                    "No file dialog on this desktop. Use: aujar notes import <folder>".to_owned(),
                ),
            };
            // They are seen at the next look at the file, within a second.
            let _ = this.update(cx, |this, cx| {
                match brought {
                    Ok(brought) if brought == Brought::default() => {
                        this.fail("There are no Google Keep notes in that folder");
                    }
                    Ok(brought) if brought.lost > 0 => this.fail(import_text(&brought)),
                    Ok(brought) => this.say(import_text(&brought)),
                    Err(error) => this.fail(error),
                }

                cx.notify();
            });
        })
        .detach();
    }

    // ---- Drawing ---------------------------------------------------------------------------

    /// The bar over an open note; none where the window's own has its buttons.
    fn note_head(&self, form: &NoteForm, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.is_small() && !self.has_own_head(form) {
            return None;
        }

        let look = self.look;
        let place = form.note.place;
        let head = if form.note.kind == NoteKind::Board {
            let bar = self.head_bar();

            if self.in_gallery() && !self.is_small() {
                bar.child(self.crumbs(Some(String::new()), cx))
                    .child(self.icon("icons/chevron-right.svg", 12., look.ink3))
            } else {
                bar.child(self.icon(kind_icon(NoteKind::Board), 14., look.ink2))
            }
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .px(px(6.))
                    .child(form.title.clone()),
            )
            .when(self.is_open_locked(), |this| {
                this.child(self.icon("icons/lock.svg", 13., look.ink3))
            })
        } else if self.in_gallery() {
            let title = form.title.read(cx).text().trim().to_owned();
            let title = if title.is_empty() {
                form.note.kind.label().to_owned()
            } else {
                title
            };

            self.head_bar().child(self.crumbs(Some(title), cx))
        } else {
            self.detail_head(kind_icon(form.note.kind), form.note.kind.label())
                .when(self.is_open_locked(), |this| {
                    this.child(self.icon("icons/lock.svg", 13., look.ink3))
                })
        };

        if let (Place::Trash, Some(id)) = (place, form.id.clone()) {
            let gone = id.clone();

            return Some(
                head.child(
                    self.button("note-restore", "Restore", false)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.move_note(&id, Place::Notes, cx);
                        })),
                )
                .child(
                    self.danger_button("note-delete", "Delete")
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.ask(Confirm::DeleteNote(gone.clone()), window, cx);
                        })),
                )
                .into_any_element(),
            );
        }

        Some(
            head.children(self.note_buttons(form, cx))
                .text_color(rgb(look.ink))
                .into_any_element(),
        )
    }

    /// What can be done with an open note.
    pub(super) fn note_buttons(&self, form: &NoteForm, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut head = Vec::new();

        if self.view.reading && form.writes() {
            head.push(
                self.button("note-write", "Reading", false)
                    .h(px(26.))
                    .on_click(cx.listener(|this, _, window, cx| this.toggle_reading(window, cx)))
                    .into_any_element(),
            );
        }

        // A small window has little room, and this elsewhere.
        if !self.is_small() {
            head.push(
                self.icon_button("note-new", "icons/plus.svg", "New\u{2026}", self.menu)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.menu = !this.menu;
                        cx.notify();
                    }))
                    .into_any_element(),
            );
        }

        if form.sums() {
            head.push(self.math_button(cx).into_any_element());
        }

        if form.writes() {
            head.push(
                self.icon_button(
                    "note-find",
                    "icons/search.svg",
                    "Find and replace   Ctrl+F",
                    form.find.is_some(),
                )
                .on_click(cx.listener(|this, _, window, cx| this.toggle_find(window, cx)))
                .into_any_element(),
            );
        }

        if form.id.is_some() {
            let open = form
                .note
                .comments
                .iter()
                .filter(|comment| !comment.done)
                .count();

            head.push(
                self.icon_button(
                    "note-comments",
                    "icons/comment.svg",
                    match open {
                        0 => "Comments".to_owned(),
                        count => format!("Comments ({count})"),
                    },
                    self.remarks.is_some() || open > 0,
                )
                .on_click(cx.listener(|this, _, window, cx| {
                    if this.remarks.take().is_none() {
                        this.open_remarks(false, window, cx);
                    }

                    cx.notify();
                }))
                .into_any_element(),
            );
        }

        head.push(
            self.icon_button(
                "note-gathered",
                "icons/inbox.svg",
                match form.note.gathered.len() {
                    0 => "Gathered   Alt+G".to_owned(),
                    count => format!("Gathered ({count})   Alt+G"),
                },
                self.gathered.is_some() || !form.note.gathered.is_empty(),
            )
            .on_click(cx.listener(|this, _, window, cx| this.toggle_gathered(window, cx)))
            .into_any_element(),
        );

        if form.note.kind == NoteKind::Board {
            head.push(
                self.icon_button("board-find", "icons/search.svg", "Find   Ctrl+F", false)
                    .on_click(cx.listener(|this, _, window, cx| this.find_on_board(window, cx)))
                    .into_any_element(),
            );
        }

        head.push(self.note_menu(form, cx).into_any_element());
        head
    }

    fn head_bar(&self) -> gpui::Div {
        div()
            .flex()
            .items_center()
            .gap(px(3.))
            .flex_shrink_0()
            .h(px(48.))
            .pl_4()
            .pr(px(10.))
            .border_b_1()
            .border_color(rgba(self.look.line))
    }

    /// The bar over every open item: what it is, and room for its buttons.
    pub(super) fn detail_head(&self, icon: &'static str, kind: &'static str) -> gpui::Div {
        let look = self.look;

        self.head_bar().child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .items_center()
                .gap(px(6.))
                .text_size(px(12.))
                .text_color(rgb(look.ink2))
                .child(self.icon(icon, 14., look.ink2))
                .child(div().truncate().child(kind)),
        )
    }

    /// The bar under every open item.
    pub(super) fn detail_foot(&self, text: String) -> gpui::Div {
        let look = self.look;

        div()
            .flex()
            .items_center()
            .gap(px(8.))
            .flex_shrink_0()
            .h(px(40.))
            .px_4()
            .border_t_1()
            .border_color(rgba(look.line))
            .text_size(px(11.5))
            .text_color(rgb(look.ink3))
            .child(div().flex_1().min_w_0().truncate().child(text))
    }

    /// The floating toolbar over the text.
    fn format_bar(&self, form: &NoteForm, cx: &mut Context<Self>) -> AnyElement {
        type Change = fn(&mut TextArea, &mut Context<TextArea>);

        let act = |id: &'static str,
                   icon: &'static str,
                   tip: &'static str,
                   change: Change,
                   cx: &mut Context<Self>| {
            self.icon_button(id, icon, tip, false)
                .on_click(cx.listener(move |this, _, window, cx| this.format(window, cx, change)))
        };
        let word = |id: &'static str, label: gpui::Div, change: Change, cx: &mut Context<Self>| {
            self.chip(id, false, label)
                .on_click(cx.listener(move |this, _, window, cx| this.format(window, cx, change)))
        };
        let drawing = form.pad.is_some();

        div()
            .flex()
            .justify_center()
            .flex_shrink_0()
            .pt(px(10.))
            .px_4()
            .child(
                self.raised(10.)
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(2.))
                    .p(px(4.))
                    .child(act(
                        "undo",
                        "icons/undo.svg",
                        "Undo   Ctrl+Z",
                        |text, cx| text.step_back(false, cx),
                        cx,
                    ))
                    .child(act(
                        "redo",
                        "icons/redo.svg",
                        "Redo   Ctrl+Y",
                        |text, cx| text.step_back(true, cx),
                        cx,
                    ))
                    .child(self.separator())
                    .child(word(
                        "heading",
                        div().child("Aa"),
                        |text, cx| text.toggle_prefix("## ", cx),
                        cx,
                    ))
                    .child(word(
                        "bold",
                        div().font_weight(FontWeight::BOLD).child("B"),
                        |text, cx| text.toggle_mark("**", cx),
                        cx,
                    ))
                    .child(word(
                        "italic",
                        div().italic().child("I"),
                        |text, cx| text.toggle_mark("*", cx),
                        cx,
                    ))
                    .child(word(
                        "strike",
                        div().line_through().child("S"),
                        |text, cx| text.toggle_mark("~~", cx),
                        cx,
                    ))
                    .child(act(
                        "plain",
                        "icons/clear-format.svg",
                        "Clear formatting",
                        TextArea::clear_marks,
                        cx,
                    ))
                    .child(self.separator())
                    .child(
                        self.icon_button("checklist", "icons/checklist.svg", "Checklist", false)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.add_check(usize::MAX, window, cx);
                            })),
                    )
                    .child(
                        self.icon_button(
                            "sketch",
                            "icons/pen.svg",
                            "Diagram & sketch pad",
                            drawing,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.keep_words(cx);
                            this.toggle_pad(cx);
                        })),
                    )
                    .child(
                        self.icon_button(
                            "paper",
                            "icons/file-text.svg",
                            format!("Paper: {}", form.note.paper.label()),
                            form.note.paper != Paper::Plain,
                        )
                        .on_click(cx.listener(|this, _, _, cx| this.next_paper(cx))),
                    ),
            )
            .into_any_element()
    }

    fn check_box(&self, done: bool) -> gpui::Div {
        let look = self.look;

        div()
            .size(px(18.))
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .border_1()
            .border_color(rgb(if done { look.accent } else { look.ink3 }))
            .when(done, |this| {
                this.bg(rgb(look.accent))
                    .child(self.icon("icons/check.svg", 12., look.on_accent))
            })
    }

    pub(super) fn checks(&self, form: &NoteForm, cx: &mut Context<Self>) -> Vec<AnyElement> {
        form.checks
            .iter()
            .enumerate()
            .map(|(index, (area, done))| {
                let group = SharedString::from(format!("check-row-{index}"));

                div()
                    .group(group.clone())
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .flex_shrink_0()
                    .min_h(px(30.))
                    .child(
                        self.check_box(*done)
                            .id(SharedString::from(format!("check-{index}")))
                            .cursor_pointer()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(check) = this
                                    .form
                                    .as_mut()
                                    .and_then(|form| form.checks.get_mut(index))
                                {
                                    check.1 = !check.1;
                                }

                                this.note_changed(cx);
                            })),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .when(*done, |this| this.opacity(0.5))
                            .child(area.clone()),
                    )
                    .child(
                        div()
                            .invisible()
                            .group_hover(group, |style| style.visible())
                            .child(
                                self.icon_button(
                                    format!("uncheck-{index}"),
                                    "icons/x.svg",
                                    "Remove item",
                                    false,
                                )
                                .on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        if let Some(form) = this.form.as_mut()
                                            && index < form.checks.len()
                                        {
                                            form.checks.remove(index);
                                        }

                                        this.note_changed(cx);
                                    },
                                )),
                            ),
                    )
                    .into_any_element()
            })
            .collect()
    }

    /// What links here, as chips that open it.
    pub(super) fn references(
        &self,
        id: Option<&str>,
        title: &str,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let look = self.look;
        let chips: Vec<AnyElement> = self
            .linked_from(id, title)
            .into_iter()
            .map(|(kind, id, title)| {
                rounded_px(div(), 7.)
                    .id(SharedString::from(format!("ref-{id}")))
                    .px(px(9.))
                    .py(px(3.))
                    .max_w(px(260.))
                    .truncate()
                    .cursor_pointer()
                    .border_1()
                    .border_color(rgba(look.line2))
                    .bg(rgba(look.fill))
                    .text_size(px(12.))
                    .hover(move |style| style.bg(rgba(look.selected)))
                    .child(title)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.open_entry(kind, &id, window, cx);
                    }))
                    .into_any_element()
            })
            .collect();

        (!chips.is_empty()).then(|| {
            div()
                .flex_shrink_0()
                .mt_5()
                .pt_3()
                .border_t_1()
                .border_color(rgba(look.line))
                .child(
                    div()
                        .pb_2()
                        .text_size(px(11.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(look.ink3))
                        .child("LINKED REFERENCES"),
                )
                .child(div().flex().flex_wrap().gap(px(6.)).children(chips))
                .into_any_element()
        })
    }

    /// Open what a `[[link]]` names.
    pub(super) fn follow(&mut self, title: &str, window: &mut Window, cx: &mut Context<Self>) {
        match self.find_title(title) {
            Some((kind, id)) => self.open_entry(kind, &id, window, cx),
            None if vault_session::exists() && !vault_session::is_unlocked() => self.fail(format!(
                "No note is called \u{201c}{title}\u{201d}. If it is in the vault, unlock it first"
            )),
            None => self.fail(format!("Nothing is called \u{201c}{title}\u{201d}")),
        }

        cx.notify();
    }

    pub(super) fn tray(&self, form: &NoteForm, tray: Tray, cx: &mut Context<Self>) -> AnyElement {
        let look = self.look;
        let row = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_2()
            .flex_shrink_0()
            .px_4()
            .py_2()
            .border_t_1()
            .border_color(rgba(look.line));

        match tray {
            Tray::Labels => row.child(self.boxed(form.labels.clone())),
            Tray::Folder => {
                let current = clean_folder(form.folder.read(cx).text());
                let folders: Vec<AnyElement> = self
                    .notes
                    .folders()
                    .into_iter()
                    .take(FOLDERS)
                    .enumerate()
                    .map(|(index, folder)| {
                        let on = folder == current;

                        self.chip(format!("folder-{index}"), on, folder.clone())
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(form) = this.form.as_mut() {
                                    form.tray = None;
                                    form.folder.update(cx, |area, cx| {
                                        area.set_text(folder.clone(), cx);
                                    });
                                }

                                this.note_changed(cx);
                            }))
                            .into_any_element()
                    })
                    .collect();

                row.child(self.boxed(form.folder.clone())).children(folders)
            }
            Tray::Reminder => return self.reminder_tray(form, cx),
        }
        .into_any_element()
    }

    fn note_foot(&self, form: &NoteForm, cx: &mut Context<Self>) -> AnyElement {
        let look = self.look;
        let now = now_secs();
        let count = super::database::count_text(form, cx);
        let edited = match &form.id {
            Some(id) => {
                let updated = self
                    .notes
                    .get(id)
                    .map_or(form.note.updated, |note| note.updated);

                format!("Edited {}", when::text(updated, now))
            }
            None => "Not saved yet".to_owned(),
        };
        let mut tints = TINTS.to_vec();

        if !tints.contains(&form.note.color) {
            tints.push(form.note.color);
        }

        let tints: Vec<AnyElement> = tints
            .into_iter()
            .map(|color| {
                let on = form.note.color == color;

                div()
                    .id(color.label())
                    .size(px(16.))
                    .rounded_full()
                    .cursor_pointer()
                    .border_2()
                    .border_color(if on {
                        rgb(look.accent)
                    } else {
                        rgba(look.line2)
                    })
                    .bg(color.rgb().map_or(rgba(look.fill2), rgb))
                    .on_click(cx.listener(move |this, _, _, cx| this.color_note(color, cx)))
                    .into_any_element()
            })
            .collect();
        let toggle = |tray: Tray| {
            cx.listener(move |this: &mut Self, _: &gpui::ClickEvent, window, cx| {
                this.toggle_tray(tray, window, cx);
            })
        };
        let labels = parse_labels(form.labels.read(cx).text());
        let tag = if labels.is_empty() {
            "Add tag".to_owned()
        } else {
            first_chars(&labels.join(", "), 30)
        };
        let folder = clean_folder(form.folder.read(cx).text());
        let folder = if folder.is_empty() {
            "Folder".to_owned()
        } else {
            first_chars(&folder, 30)
        };
        let clock = match super::reminders::said(&form.note, now) {
            Some(said) => format!("Reminder: {said}"),
            None => "Remind me".to_owned(),
        };
        let foot = self.detail_foot(format!("{edited} \u{b7} {count}"));

        if form.note.place == Place::Trash {
            return foot.into_any_element();
        }

        // They are in the note's menu too.
        foot.when(!self.is_small(), |this| {
            this.child(div().flex().gap(px(6.)).children(tints))
        })
        .child(
            self.icon_button(
                "note-clock",
                "icons/clock.svg",
                clock,
                form.note.has_reminder(),
            )
            .on_click(toggle(Tray::Reminder)),
        )
        .child(
            self.chip("note-folder", form.tray == Some(Tray::Folder), folder)
                .on_click(toggle(Tray::Folder)),
        )
        .child(
            self.chip("note-tags", form.tray == Some(Tray::Labels), tag)
                .on_click(toggle(Tray::Labels)),
        )
        .into_any_element()
    }

    /// The text, on lines when the paper is ruled: one under each of its rows.
    pub(super) fn text(&self, form: &NoteForm, cx: &mut Context<Self>) -> AnyElement {
        let look = self.look;
        let area = div()
            .flex_shrink_0()
            .on_mouse_down(
                gpui::MouseButton::Right,
                cx.listener(|this, event, window, cx| this.open_text_context(event, window, cx)),
            )
            .child(form.text.clone());

        if form.note.paper != Paper::Ruled {
            return area.into_any_element();
        }

        let row = look
            .text_style(self.note_sizes().1, FontWeight::NORMAL, cx)
            .line_height;
        let lines = canvas(
            |_, _, _| (),
            move |bounds, (), window, _| {
                let seen = window.content_mask().bounds.intersect(&bounds);
                let first = (f32::from(seen.top() - bounds.top()) / f32::from(row)).floor();
                let mut y = row * first.max(0.) + row;

                while bounds.top() + y <= seen.bottom() {
                    window.paint_quad(fill(
                        Bounds::new(
                            bounds.origin + point(px(0.), y - px(1.)),
                            size(bounds.size.width, px(1.)),
                        ),
                        rgba(look.line2),
                    ));
                    y += row;
                }
            },
        );

        div()
            .id("ruled")
            .relative()
            .flex_shrink_0()
            .min_h(row * RULED)
            .cursor_text()
            .child(lines.absolute().inset_0())
            .child(area)
            .on_click(cx.listener(|this, _, window, cx| this.format(window, cx, |_, _| ())))
            .into_any_element()
    }

    pub(super) fn sketch_of(&self, form: &NoteForm, cx: &mut Context<Self>) -> Option<AnyElement> {
        match (&form.pad, &form.note.sketch) {
            (Some(pad), _) => Some(self.sketch_pad(pad, cx)),
            (None, Some(sketch)) if !sketch.is_empty() => Some(self.sketch_preview(sketch, cx)),
            _ => None,
        }
    }

    pub(super) fn note_editor(
        &self,
        form: &NoteForm,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if self.sticky.is_some() {
            return self.sticky_page(form, window, cx);
        }

        let look = self.look;
        let body = match (&form.doc, &form.data) {
            (Some(doc), _) => self.page_body(form, doc, window, cx),
            (_, Some(Data::Db(db))) => self.db_body(form, db, cx),
            (_, Some(Data::Board(board))) => self.board_body(form, board, window, cx),
            (_, Some(Data::Broken(error))) => self.empty(
                "icons/alert.svg",
                "This cannot be shown",
                format!("It is {error}. Nothing was changed; its history may have a good version"),
                None,
            ),
            _ => self.markdown_body(form, cx),
        };

        corners(div(), self.detail_corners())
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .when_some(look.tint(form.note.color), |this, tint| this.bg(tint))
            .children(self.note_head(form, cx))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .child(body)
                    .children(form.find.as_ref().map(|find| self.find_panel(find, cx))),
            )
            .children(self.ringing(form, cx))
            .children(form.tray.map(|tray| self.tray(form, tray, cx)))
            .child(self.note_foot(form, cx))
            .into_any_element()
    }

    fn markdown_body(&self, form: &NoteForm, cx: &mut Context<Self>) -> AnyElement {
        let look = self.look;
        let trashed = form.note.place == Place::Trash;
        let fixed = self.is_fixed();
        let title = form.title.read(cx).text().to_owned();
        let sketch = self.sketch_of(form, cx);
        let references = self
            .view
            .references
            .then(|| self.references(form.id(), &title, cx))
            .flatten();
        let article = div()
            .relative()
            .w_full()
            .max_w(px(650.))
            .min_h_full()
            .flex()
            .flex_col()
            .gap(px(10.))
            .px_6()
            .pt_5()
            .pb_8()
            .when(form.note.paper == Paper::Dots, |this| {
                this.child(
                    canvas(
                        |_, _, _| (),
                        move |bounds, (), window, _| {
                            super::paint_dots(bounds, DOTS, look.ink3, window);
                        },
                    )
                    .absolute()
                    .inset_0(),
                )
            })
            .child(div().flex_shrink_0().child(form.title.clone()))
            .children(sketch)
            .child(self.text(form, cx))
            .children(self.checks(form, cx))
            .children(references)
            // The rest of the page belongs to the text.
            .child(
                div()
                    .id("note-rest")
                    .flex_1()
                    .min_h(px(60.))
                    .cursor_text()
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.format(window, cx, |_, _| ());
                    })),
            );

        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .when(!trashed && !fixed, |this| {
                this.child(self.format_bar(form, cx))
            })
            .child(
                div()
                    .id("note-body")
                    .track_scroll(&self.note_scroll)
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .on_drop(
                        cx.listener(|this, dropped: &gpui::ExternalPaths, window, cx| {
                            this.add_files(dropped.paths().to_vec(), window, cx);
                        }),
                    )
                    .on_drop(
                        cx.listener(|this, dragged: &super::gathered::Dragged, window, cx| {
                            this.put_clip(&dragged.0, None, window, cx);
                        }),
                    )
                    .child(div().min_h_full().flex().justify_center().child(article))
                    // Room for the last line to get to the middle.
                    .when(self.typewriter, |this| {
                        this.child(div().h(self.note_scroll.bounds().size.height * 0.5))
                    }),
            )
            .into_any_element()
    }
}

pub(super) fn kind_icon(kind: NoteKind) -> &'static str {
    match kind {
        NoteKind::Markdown => "icons/note.svg",
        NoteKind::Document => "icons/file-text.svg",
        NoteKind::Database => "icons/table.svg",
        NoteKind::Board => "icons/kanban.svg",
    }
}

pub(super) fn kind_color(kind: NoteKind) -> u32 {
    match kind {
        NoteKind::Markdown => 0x7c8598,
        NoteKind::Document => 0x3b82f6,
        NoteKind::Database => 0x2fa36b,
        NoteKind::Board => 0xa06bd8,
    }
}

fn import_text(brought: &Brought) -> String {
    let mut text = format!("Imported {} notes", brought.added);

    if brought.known > 0 {
        text.push_str(&format!(", {} were here already", brought.known));
    }

    if brought.completed > 0 {
        text.push_str(&format!(
            ", {} that were here got their pictures",
            brought.completed
        ));
    }

    if brought.lost > 0 {
        text.push_str(&format!(
            ". {} pictures or recordings are not in the folder or could not be copied",
            brought.lost
        ));
    }

    text
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_are_read_once_each() {
        assert_eq!(parse_labels("Home, #work,, Home , "), ["Home", "work"]);
    }

    #[test]
    fn file_names_are_safe() {
        assert_eq!(file_name("Trip: 1/2?", "note", "md"), "Trip- 1-2.md");
        assert_eq!(file_name("../..", "note", "md"), "note.md");
        assert_eq!(
            file_name("\u{92f}\u{93e}\u{924}\u{94d}\u{930}\u{93e}", "note", "png"),
            "\u{92f}\u{93e}\u{924}\u{94d}\u{930}\u{93e}.png"
        );
    }
}

// endregion: --- Tests
