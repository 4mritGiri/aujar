//! The open note. It saves itself as you type.

use super::{Confirm, Notebook, Page, look::corners, pad::Pad, when};
use crate::{
    support::{text::first_chars, time::now_secs, vault_session},
    text_area::TextArea,
    theme::rounded_px,
};
use aujar_vault::{
    Item, Kind, Secret,
    notes::{Check, Color, Note, Paper, Place, takeout},
};
use gpui::{
    AnyElement, App, Bounds, ClipboardItem, Context, Entity, Focusable, FontWeight,
    PathPromptOptions, SharedString, Window, canvas, div, fill, point, prelude::*, px, rgb, rgba,
    size,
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
const TEXT: f32 = 15.;
const DOTS: f32 = 20.;
/// Ruled paper has at least this many lines.
const RULED: f32 = 12.;

/// What is open under the note.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tray {
    Reminder,
    Labels,
}

/// The open note.
pub(super) struct NoteForm {
    /// `None` until a new note is first saved.
    id: Option<String>,
    pub(super) title: Entity<TextArea>,
    pub(super) text: Entity<TextArea>,
    checks: Vec<(Entity<TextArea>, bool)>,
    labels: Entity<TextArea>,
    remind: Entity<TextArea>,
    /// Color, pin, place, reminder, paper, drawing: what has no text field.
    pub(super) note: Note,
    /// The sketch pad, while it is open.
    pub(super) pad: Option<Pad>,
    tray: Option<Tray>,
    dirty: bool,
    /// Counts edits, so only the last one's timer saves.
    edits: u64,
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
    let name: String = title
        .chars()
        .map(|letter| {
            if letter.is_control() || "/\\:*?\"<>|".contains(letter) {
                '-'
            } else {
                letter
            }
        })
        .take(60)
        .collect();
    let name = name.trim_matches(['.', ' ', '-']);

    format!(
        "{}.{extension}",
        if name.is_empty() { fallback } else { name }
    )
}

/// The note as a Markdown file.
fn markdown(note: &Note) -> String {
    let mut parts = Vec::new();

    if !note.title.trim().is_empty() {
        parts.push(format!("# {}", note.title.trim()));
    }

    if !note.text.trim().is_empty() {
        parts.push(note.text.trim_end().to_owned());
    }

    if !note.checks.is_empty() {
        let checks: Vec<String> = note
            .checks
            .iter()
            .map(|check| format!("- [{}] {}", if check.done { 'x' } else { ' ' }, check.text))
            .collect();

        parts.push(checks.join("\n"));
    }

    if !note.labels.is_empty() {
        parts.push(format!("Tags: {}", note.labels.join(", ")));
    }

    parts.join("\n\n") + "\n"
}

impl NoteForm {
    pub(super) fn id(&self) -> Option<&str> {
        self.id.as_deref()
    }

    pub(super) fn fields(&self) -> Vec<Entity<TextArea>> {
        let mut fields = vec![self.title.clone(), self.text.clone()];

        fields.extend(self.checks.iter().map(|(area, _)| area.clone()));
        fields.extend([self.labels.clone(), self.remind.clone()]);
        fields.extend(self.pad.as_ref().and_then(Pad::field));
        fields
    }

    pub(super) fn note(&self, cx: &App) -> Note {
        let read = |area: &Entity<TextArea>| area.read(cx).text().to_owned();
        Note {
            title: read(&self.title),
            text: read(&self.text),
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
            ..self.note.clone()
        }
    }
}

impl Notebook {
    pub(super) fn new_note(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut note = Note::default();

        if let Page::Label(label) = &self.page {
            note.labels.push(label.clone());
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

        match self.notes.get(id).cloned() {
            Some(note) => self.open_form(Some(id.to_owned()), note, window, cx),
            None => self.fail("That note is not there any more"),
        }

        cx.notify();
    }

    fn open_form(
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
            (28., FontWeight::SEMIBOLD),
            window,
            cx,
        );
        let text = self.field_sized(
            &note.text,
            "Take a note\u{2026} Type / for more, [[title]] for a link",
            true,
            (TEXT, FontWeight::NORMAL),
            window,
            cx,
        );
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
        let remind = self.field(
            "",
            "2h, 18:30, tomorrow 9am, 2026-12-24 18:00",
            false,
            window,
            cx,
        );

        window.focus(&text.focus_handle(cx), cx);
        self.form = Some(NoteForm {
            id,
            title,
            text,
            checks,
            labels,
            remind,
            note,
            pad: None,
            tray: None,
            dirty: false,
            edits: 0,
        });
        cx.notify();
    }

    /// The open note changed: save it once the typing pauses.
    pub(super) fn note_changed(&mut self, cx: &mut Context<Self>) {
        let Some(form) = self.form.as_mut() else {
            return;
        };

        form.dirty = true;
        form.edits += 1;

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
        let saved = match &form.id {
            None if note.is_empty() => return,
            None => self.notes.add(note, now).map(Some),
            Some(id) => {
                let new = note.clone();
                let edited = self.notes.edit(id, Some(now), |old| {
                    *old = Note {
                        id: old.id.clone(),
                        created: old.created,
                        updated: old.updated,
                        trashed_at: old.trashed_at,
                        place: old.place,
                        // One that has come is cleared in the file: do not set it again.
                        remind_at: match new.remind_at {
                            Some(at) if at <= now => old.remind_at,
                            at => at,
                        },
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

                if id.is_some() {
                    form.id = id;
                }
            }
            Err(error) => self.fail(format!("The note is not saved: {error}")),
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

        if !lost {
            self.form = None;
        }

        !lost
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

        if *area == form.title {
            window.focus(&form.text.focus_handle(cx), cx);
        } else if *area == form.remind {
            let typed = area.read(cx).text().to_owned();

            match when::parse(&typed, now_secs()) {
                Some(at) => {
                    area.update(cx, |area, cx| area.set_text("", cx));
                    self.set_reminder(Some(at), cx);
                }
                None => {
                    self.fail("Try 2h, 18:30, tomorrow 9am or 2026-12-24 18:00 (in the future)");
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

    fn set_reminder(&mut self, at: Option<u64>, cx: &mut Context<Self>) {
        if let Some(form) = self.form.as_mut() {
            form.note.remind_at = at;
        }

        self.note_changed(cx);
    }

    /// Archive or restore the open note.
    fn move_note(&mut self, id: &str, place: Place, cx: &mut Context<Self>) {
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

    fn toggle_pin(&mut self, cx: &mut Context<Self>) {
        if let Some(form) = self.form.as_mut() {
            form.note.pinned = !form.note.pinned;
        }

        self.note_changed(cx);
    }

    fn duplicate_note(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(mut note) = self.form.as_ref().map(|form| form.note(cx)) else {
            return;
        };

        if note.is_empty() || !self.may_leave(window, cx) {
            return;
        }

        note.id.clear();
        note.title = format!("{} (Copy)", first_chars(note.heading(), 100));
        note.pinned = false;
        note.remind_at = None;

        match self.notes.add(note, now_secs()) {
            Ok(id) => {
                self.open_note(&id, window, cx);
                self.say("Duplicated");
            }
            Err(error) => self.fail(format!("Not duplicated: {error}")),
        }

        cx.notify();
    }

    fn export_note(&mut self, cx: &mut Context<Self>) {
        let Some(note) = self.form.as_ref().map(|form| form.note(cx)) else {
            return;
        };
        let name = file_name(note.heading(), "note", "md");
        let text = markdown(&note);

        self.save_as(name, move || Ok(text.into_bytes()), cx);
    }

    fn copy_note(&mut self, cx: &mut Context<Self>) {
        if let Some(text) = self.form.as_ref().map(|form| form.note(cx).plain_text()) {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
            self.say("Copied");
            cx.notify();
        }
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
        if let Some(text) = self.form.as_ref().map(|form| form.text.clone()) {
            text.update(cx, change);
            window.focus(&text.focus_handle(cx), cx);
        }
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
            let read = match folder {
                Some(folder) => {
                    cx.background_executor()
                        .spawn(async move {
                            takeout::read(&folder, now_secs()).map_err(|error| error.to_string())
                        })
                        .await
                }
                None => Err(
                    "No file dialog on this desktop. Use: aujar notes import <folder>".to_owned(),
                ),
            };
            let _ = this.update(cx, |this, cx| {
                let imported = read.and_then(|takeout| {
                    let attachments = takeout.with_attachments;

                    this.notes
                        .import(takeout.notes)
                        .map(|counts| (counts, attachments))
                        .map_err(|error| error.to_string())
                });

                match imported {
                    Ok((counts, attachments)) => this.say(import_text(counts, attachments)),
                    Err(error) => this.fail(format!("Nothing imported: {error}")),
                }

                cx.notify();
            });
        })
        .detach();
    }

    // ---- Drawing ---------------------------------------------------------------------------

    fn note_head(&self, form: &NoteForm, cx: &mut Context<Self>) -> AnyElement {
        let look = self.look;
        let place = form.note.place;
        let mut head = self.detail_head("icons/note.svg", "Quick Note");

        head = head
            .child(
                self.icon_button("note-stash", "icons/layers.svg", "Send to Stash", false)
                    .on_click(cx.listener(|this, _, _, cx| {
                        let text = this.form.as_ref().map(|form| form.note(cx).plain_text());

                        this.stash(&text.unwrap_or_default(), cx);
                    })),
            )
            .child(
                self.icon_button("note-copy", "icons/copy.svg", "Copy as text", false)
                    .on_click(cx.listener(|this, _, _, cx| this.copy_note(cx))),
            )
            .child(
                self.icon_button("note-duplicate", "icons/duplicate.svg", "Duplicate", false)
                    .on_click(cx.listener(|this, _, window, cx| this.duplicate_note(window, cx))),
            )
            .child(
                self.icon_button(
                    "note-export",
                    "icons/download.svg",
                    "Export .md\u{2026}",
                    false,
                )
                .on_click(cx.listener(|this, _, _, cx| this.export_note(cx))),
            );

        if place != Place::Trash {
            head = head.child(
                self.icon_button("note-pin", "icons/pin.svg", "Pin", form.note.pinned)
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_pin(cx))),
            );
        }

        let Some(id) = form.id.clone() else {
            return head.into_any_element();
        };

        if place == Place::Trash {
            let gone = id.clone();

            return head
                .child(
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
                .into_any_element();
        }

        let (file, private) = (id.clone(), id.clone());
        let archived = place == Place::Archive;
        let (tip, to) = if archived {
            ("Back to your notes", Place::Notes)
        } else {
            ("Archive", Place::Archive)
        };

        head.child(
            self.icon_button("note-archive", "icons/archive.svg", tip, archived)
                .on_click(cx.listener(move |this, _, _, cx| this.move_note(&file, to, cx))),
        )
        .child(
            self.icon_button("note-private", "icons/shield.svg", "Move to Vault", false)
                .on_click(cx.listener(move |this, _, window, cx| {
                    if vault_session::is_unlocked() {
                        this.ask(Confirm::NoteToVault(private.clone()), window, cx);
                    } else {
                        this.fail("Unlock the vault first: Ctrl+L");
                        cx.notify();
                    }
                })),
        )
        .child(
            self.icon_button("note-trash", "icons/trash.svg", "Move to Trash", false)
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.ask(Confirm::TrashNote(id.clone()), window, cx);
                })),
        )
        .text_color(rgb(look.ink))
        .into_any_element()
    }

    /// The bar over every open item: what it is, and room for its buttons.
    pub(super) fn detail_head(&self, icon: &'static str, kind: &'static str) -> gpui::Div {
        let look = self.look;

        div()
            .flex()
            .items_center()
            .gap(px(3.))
            .flex_shrink_0()
            .h(px(48.))
            .pl_4()
            .pr(px(10.))
            .border_b_1()
            .border_color(rgba(look.line))
            .child(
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

    fn checks(&self, form: &NoteForm, cx: &mut Context<Self>) -> Vec<AnyElement> {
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

    fn tray(&self, form: &NoteForm, tray: Tray, cx: &mut Context<Self>) -> AnyElement {
        let look = self.look;
        let now = now_secs();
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

        match (tray, form.note.remind_at) {
            (Tray::Labels, _) => row.child(self.boxed(form.labels.clone())),
            (Tray::Reminder, Some(at)) => row.child(self.dim(when::text(at, now)).flex_1()).child(
                self.button("no-reminder", "Remove reminder", false)
                    .on_click(cx.listener(|this, _, _, cx| this.set_reminder(None, cx))),
            ),
            (Tray::Reminder, None) => {
                let quick = [
                    ("In 1 hour", "1h"),
                    ("Tonight", "today 20:00"),
                    ("Tomorrow", "tomorrow 9:00"),
                    ("Next week", "7d"),
                ];

                row.children(quick.into_iter().filter_map(|(label, text)| {
                    let at = when::parse(text, now)?;

                    Some(self.button(label, label, false).on_click(
                        cx.listener(move |this, _, _, cx| this.set_reminder(Some(at), cx)),
                    ))
                }))
                .child(self.boxed(form.remind.clone()).min_w(px(200.)))
            }
        }
        .into_any_element()
    }

    fn note_foot(&self, form: &NoteForm, cx: &mut Context<Self>) -> AnyElement {
        let look = self.look;
        let now = now_secs();
        let words = form.text.read(cx).text().split_whitespace().count();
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
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(form) = this.form.as_mut() {
                            form.note.color = color;
                        }

                        this.note_changed(cx);
                    }))
                    .into_any_element()
            })
            .collect();
        let toggle = |tray: Tray| {
            cx.listener(move |this: &mut Self, _: &gpui::ClickEvent, window, cx| {
                let Some(form) = this.form.as_mut() else {
                    return;
                };

                form.tray = (form.tray != Some(tray)).then_some(tray);

                let field = match tray {
                    Tray::Reminder => &form.remind,
                    Tray::Labels => &form.labels,
                };

                if form.tray.is_some() {
                    window.focus(&field.focus_handle(cx), cx);
                }

                cx.notify();
            })
        };
        let labels = parse_labels(form.labels.read(cx).text());
        let tag = if labels.is_empty() {
            "Add tag".to_owned()
        } else {
            first_chars(&labels.join(", "), 30)
        };
        let clock = match form.note.remind_at {
            Some(at) => format!("Reminder: {}", when::text(at, now)),
            None => "Remind me".to_owned(),
        };
        let foot = self.detail_foot(format!("{edited} \u{b7} {words} words"));

        if form.note.place == Place::Trash {
            return foot.into_any_element();
        }

        foot.child(div().flex().gap(px(6.)).children(tints))
            .child(
                self.icon_button(
                    "note-clock",
                    "icons/clock.svg",
                    clock,
                    form.note.remind_at.is_some(),
                )
                .on_click(toggle(Tray::Reminder)),
            )
            .child(
                self.chip("note-tags", form.tray == Some(Tray::Labels), tag)
                    .on_click(toggle(Tray::Labels)),
            )
            .into_any_element()
    }

    /// The text, on lines when the paper is ruled: one under each of its rows.
    fn text(&self, form: &NoteForm, cx: &mut Context<Self>) -> AnyElement {
        let look = self.look;
        let area = div().flex_shrink_0().child(form.text.clone());

        if form.note.paper != Paper::Ruled {
            return area.into_any_element();
        }

        let row = look.text_style(TEXT, FontWeight::NORMAL, cx).line_height;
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

    pub(super) fn note_editor(&self, form: &NoteForm, cx: &mut Context<Self>) -> AnyElement {
        let look = self.look;
        let trashed = form.note.place == Place::Trash;
        let title = form.title.read(cx).text().to_owned();
        let sketch = match (&form.pad, &form.note.sketch) {
            (Some(pad), _) => Some(self.sketch_pad(pad, cx)),
            (None, Some(sketch)) if !sketch.is_empty() => Some(self.sketch_preview(sketch, cx)),
            _ => None,
        };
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
            .children(self.references(form.id(), &title, cx))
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

        corners(div(), self.detail_corners())
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .when_some(look.tint(form.note.color), |this, tint| this.bg(tint))
            .child(self.note_head(form, cx))
            .when(!trashed, |this| this.child(self.format_bar(form, cx)))
            .child(
                div()
                    .id("note-body")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(div().min_h_full().flex().justify_center().child(article)),
            )
            .children(form.tray.map(|tray| self.tray(form, tray, cx)))
            .child(self.note_foot(form, cx))
            .into_any_element()
    }
}

fn import_text((added, skipped): (usize, usize), attachments: usize) -> String {
    let mut text = format!("Imported {added} notes");

    if skipped > 0 {
        text.push_str(&format!(", {skipped} were here already"));
    }

    if attachments > 0 {
        text.push_str(&format!(
            ". {attachments} had pictures, drawings or recordings, which stay in the folder"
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
            "# Trip\n\nOn **Friday**\n\n- [x] Book\n\nTags: Travel\n"
        );
    }
}

// endregion: --- Tests
