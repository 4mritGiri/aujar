//! The menu of the open note, with the page's setup, the view, the lock and what is known
//! about it.

use super::{
    Confirm, Notebook,
    cards::{Popup, Thing},
    notes::NoteForm,
    overlays::Dialog,
    when,
};
use crate::{
    support::{time::now_secs, vault_session},
    theme::rounded_px,
};
use aujar_vault::notes::{Note, NoteKind, Place, Width, blocks};
use gpui::{
    Anchor, AnyElement, Bounds, ClipboardItem, Context, FontWeight, MouseButton, Window, anchored,
    canvas, deferred, div, prelude::*, px, rgb, rgba,
};

/// How notes are shown, in this window.
#[derive(Debug, Clone, Copy)]
pub(super) struct View {
    /// To read, not to write in.
    pub(super) reading: bool,
    /// Only the paragraph written in is bright.
    pub(super) paragraph: bool,
    /// What links to a note stands under it.
    pub(super) references: bool,
}

impl Default for View {
    fn default() -> Self {
        Self {
            reading: false,
            paragraph: false,
            references: true,
        }
    }
}

/// A menu beside the note's menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Side {
    Setup,
    View,
    Copy,
    Export,
}

type Do = fn(&mut Notebook, &mut Window, &mut Context<Notebook>);

/// Words read in a minute.
const PACE: usize = 220;
/// How much further in a paragraph starts.
const INDENT: f32 = 28.;

impl Notebook {
    // ---- The lock --------------------------------------------------------------------------

    /// Whether the open note is locked, by itself or with its folder.
    pub(super) fn is_open_locked(&self) -> bool {
        self.form
            .as_ref()
            .is_some_and(|form| self.notes.is_locked(&form.note))
    }

    /// Whether the open note is only read now.
    pub(super) fn is_fixed(&self) -> bool {
        self.reader.is_some()
            || self.is_open_locked()
            || self.view.reading && self.form.as_ref().is_some_and(NoteForm::writes)
    }

    /// Let the open note be typed in, or not.
    pub(super) fn fix_fields(&self, cx: &mut Context<Self>) {
        let Some(form) = &self.form else {
            return;
        };
        let free = !self.is_fixed();

        for area in form.content() {
            if area.read(cx).is_editable() != free {
                area.update(cx, |area, cx| area.set_editable(free, cx));
            }
        }

        let further = px(if form.note.indented { INDENT } else { 0. });

        for piece in form.doc.iter().flat_map(|doc| &doc.pieces) {
            let indent = if piece.kind == blocks::Kind::Text {
                further
            } else {
                px(0.)
            };

            piece
                .area
                .update(cx, |area, cx| area.set_indent(indent, cx));
        }
    }

    /// Change what is set for a note, not its words: also while it is locked.
    pub(super) fn set_note(
        &mut self,
        id: &str,
        change: impl Fn(&mut Note),
        cx: &mut Context<Self>,
    ) -> bool {
        self.save_note(cx);

        let changed = self.notes.edit(id, None, &change);

        if !self.report(changed.map_err(|error| error.to_string())) {
            return false;
        }

        if let Some(form) = self.form.as_mut().filter(|form| form.id() == Some(id)) {
            change(&mut form.note);
        }

        cx.notify();
        true
    }

    /// The same for the open note, which may not be saved yet.
    pub(super) fn set_open(&mut self, change: impl Fn(&mut Note), cx: &mut Context<Self>) {
        self.save_note(cx);

        let id = self
            .form
            .as_ref()
            .and_then(|form| form.id())
            .map(str::to_owned);

        match id {
            Some(id) => {
                self.set_note(&id, change, cx);
            }
            None => {
                if let Some(form) = &mut self.form {
                    change(&mut form.note);
                }

                self.note_changed(cx);
            }
        }
    }

    pub(super) fn toggle_pin(&mut self, cx: &mut Context<Self>) {
        self.set_open(|note| note.pinned = !note.pinned, cx);
    }

    pub(super) fn is_locked_thing(&self, thing: &Thing) -> bool {
        match thing {
            Thing::Folder(path) => self.notes.is_locked_folder(path),
            Thing::Note(id) => self
                .notes
                .get(id)
                .is_some_and(|note| self.notes.is_locked(note)),
        }
    }

    /// Whether the lock is on something around it, and so cannot be taken off there.
    pub(super) fn is_locked_around(&self, thing: &Thing) -> bool {
        match thing {
            Thing::Folder(path) => self.notes.is_locked_folder(path) && !self.notes.has_lock(path),
            Thing::Note(id) => self
                .notes
                .get(id)
                .is_some_and(|note| self.notes.is_locked_folder(&note.folder)),
        }
    }

    pub(super) fn toggle_lock(&mut self, thing: &Thing, cx: &mut Context<Self>) {
        if self.is_locked_around(thing) {
            self.fail("It is locked with its folder. Unlock the folder");
            return;
        }

        // What was typed last is saved while it still can be.
        self.save_note(cx);

        let on = !self.is_locked_thing(thing);
        let done = match thing {
            Thing::Folder(path) => {
                let locked = self.notes.lock_folder(path, on);

                self.report(locked.map_err(|error| error.to_string()))
            }
            Thing::Note(id) => self.set_note(id, |note| note.locked = on, cx),
        };

        if done {
            self.say(if on {
                "Locked: it cannot be changed or deleted by mistake"
            } else {
                "Unlocked"
            });
        }
    }

    /// Something changed in the open note, which is locked: show it as it was.
    pub(super) fn undo_locked(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !std::mem::take(&mut self.untouched) {
            return;
        }

        if self.reader.is_some() {
            self.show_piece(window, cx);
            self.fail("This is only read. Make a note of it in the \u{2026} menu to change it");
            return;
        }

        let Some(id) = self.form.as_ref().and_then(|form| form.id()) else {
            return;
        };

        if let Some(note) = self.notes.get(id).cloned() {
            self.form = None;
            self.open_form(Some(note.id.clone()), note, window, cx);
        }

        self.fail("It is locked. Unlock it in the \u{2026} menu to change it");
    }

    // ---- The view --------------------------------------------------------------------------

    pub(super) fn toggle_reading(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.view.reading = !self.view.reading;
        self.over.slash = None;
        window.focus(&self.focus_handle, cx);
        self.say(if self.view.reading {
            "Reading mode: nothing is changed by typing"
        } else {
            "Reading mode is off"
        });
        cx.notify();
    }

    pub(super) fn toggle_typewriter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.typewriter = !self.typewriter;
        self.say(if self.typewriter {
            "Typewriter mode: the line you write stays in the middle"
        } else {
            "Typewriter mode is off"
        });
        self.center_caret(window, cx);
        cx.notify();
    }

    pub(super) fn toggle_paragraph(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        self.view.paragraph = !self.view.paragraph;
        self.say(if self.view.paragraph {
            "Only the paragraph you write in is bright"
        } else {
            "Every paragraph is bright"
        });
        cx.notify();
    }

    /// The keys of the view: `true` when this was one.
    pub(super) fn view_key(
        &mut self,
        event: &gpui::KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let modifiers = &event.keystroke.modifiers;
        let command = modifiers.control || modifiers.platform;

        match event.keystroke.key.as_str() {
            "v" if command && modifiers.alt => self.toggle_reading(window, cx),
            "t" if modifiers.alt && modifiers.shift && !command => {
                self.toggle_typewriter(window, cx);
            }
            "f" if command && modifiers.shift => self.toggle_paragraph(window, cx),
            "enter" if command && modifiers.shift => self.focus = !self.focus,
            _ => return false,
        }

        true
    }

    /// Remember the block written in, or the first one seen, to go back to it later.
    fn mark_place(&mut self, cx: &mut Context<Self>) {
        let top = self.note_scroll.bounds().top();
        let Some(doc) = self.doc() else {
            return;
        };
        let seen = doc.pieces.iter().position(|piece| {
            piece
                .area
                .read(cx)
                .bounds()
                .is_some_and(|bounds| bounds.top() >= top)
        });
        let at = if self.is_fixed() {
            seen.unwrap_or(0)
        } else {
            doc.at()
        };
        let area = doc.pieces.get(at).map(|piece| piece.area.entity_id());

        if let Some(form) = &mut self.form {
            form.mark = area;
        }

        self.set_open(move |note| note.marked = Some(at), cx);
        self.say("Place marked. \u{2026} \u{203a} View goes back to it");
    }

    fn go_to_mark(&mut self, cx: &mut Context<Self>) {
        let top = self.form.as_ref().and_then(|form| {
            let at = form.marked_at()?;

            form.doc
                .as_ref()?
                .pieces
                .get(at)?
                .area
                .read(cx)
                .bounds()
                .map(|bounds| bounds.top())
        });

        if let Some(top) = top {
            self.scroll_note_to(top, 0.12);
        }

        cx.notify();
    }

    // ---- The menu --------------------------------------------------------------------------

    /// A row that does `act` and closes the menu.
    pub(super) fn note_row(
        &self,
        (label, icon, keys): (&'static str, &'static str, &'static str),
        act: Do,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.menu_row(label, Some(icon), label)
            .when(!keys.is_empty(), |this| this.child(self.keys_of(keys)))
            .when(label == "Delete", |this| {
                this.text_color(rgb(self.look.bad))
            })
            .on_click(cx.listener(move |this, _, window, cx| {
                cx.stop_propagation();
                this.pop = None;
                act(this, window, cx);
                cx.notify();
            }))
            .into_any_element()
    }

    fn keys_of(&self, keys: &'static str) -> gpui::Div {
        div()
            .flex_shrink_0()
            .pl_2()
            .text_size(px(11.))
            .text_color(rgb(self.look.ink3))
            .child(keys)
    }

    /// A row that cannot be used now, and why.
    pub(super) fn shut_row(
        &self,
        label: &'static str,
        icon: &'static str,
        why: &'static str,
    ) -> AnyElement {
        let look = self.look;

        div()
            .flex()
            .items_center()
            .flex_shrink_0()
            .gap_2()
            .px_2()
            .py(px(4.))
            .text_size(px(13.))
            .line_height(px(17.))
            .text_color(rgb(look.ink3))
            .child(self.icon(icon, 14., look.ink3))
            .child(
                div()
                    .child(label)
                    .child(div().text_size(px(11.)).child(why)),
            )
            .into_any_element()
    }

    /// The look of a switch.
    pub(super) fn knob(&self, on: bool) -> gpui::Div {
        let look = self.look;

        div()
            .flex_shrink_0()
            .w(px(28.))
            .h(px(16.))
            .p(px(2.))
            .rounded_full()
            .flex()
            .when(on, |this| this.justify_end().bg(rgb(look.accent)))
            .when(!on, |this| this.bg(rgba(look.line2)))
            .child(div().size(px(12.)).rounded_full().bg(rgb(if on {
                look.on_accent
            } else {
                look.ink3
            })))
    }

    /// A row that turns something on and off, and stays.
    fn switch_row(
        &self,
        (label, icon, keys): (&'static str, &'static str, &'static str),
        on: bool,
        act: Do,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.menu_row(label, Some(icon), label)
            .when(!keys.is_empty(), |this| this.child(self.keys_of(keys)))
            .child(self.knob(on))
            .on_click(cx.listener(move |this, _, window, cx| {
                cx.stop_propagation();
                act(this, window, cx);
                cx.notify();
            }))
            .into_any_element()
    }

    /// A row with a menu beside it, which opens under the mouse.
    fn side_row(
        &self,
        (label, icon, side): (&'static str, &'static str, Side),
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let look = self.look;
        let open = self.pop == Some(Popup::Note(Some(side)));
        let show = move |this: &mut Self, cx: &mut Context<Self>| {
            if matches!(this.pop, Some(Popup::Note(_))) {
                this.pop = Some(Popup::Note(Some(side)));
                cx.notify();
            }
        };

        self.menu_row(label, Some(icon), label)
            .relative()
            .when(open, |this| this.bg(rgba(look.selected)))
            .child(self.icon("icons/chevron-right.svg", 13., look.ink3))
            .on_hover(cx.listener(move |this, over: &bool, _, cx| {
                if *over {
                    show(this, cx);
                }
            }))
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                show(this, cx);
            }))
            .when(open, |this| {
                let rows = match side {
                    Side::Setup => self.setup_rows(cx),
                    Side::View => self.view_rows_of_note(cx),
                    Side::Copy => self.copy_rows(cx),
                    Side::Export => self.export_rows(cx),
                };

                this.child(self.beside(rows, cx))
            })
            .into_any_element()
    }

    /// A menu left of the row it is in.
    fn beside(&self, rows: Vec<AnyElement>, _cx: &mut Context<Self>) -> AnyElement {
        self.beside_at(true, 268., rows)
    }

    /// A menu left or right of the row it is in.
    pub(super) fn beside_at(&self, left: bool, wide: f32, rows: Vec<AnyElement>) -> AnyElement {
        let place = self.beside.clone();

        div()
            .absolute()
            .map(|this| {
                if left {
                    this.left(px(-9.))
                } else {
                    this.right(px(-9.))
                }
            })
            .top(px(-5.))
            .child(
                deferred(
                    anchored()
                        .anchor(if left {
                            Anchor::TopRight
                        } else {
                            Anchor::TopLeft
                        })
                        .snap_to_window_with_margin(px(8.))
                        .child(
                            self.raised(10.)
                                .id("beside")
                                .occlude()
                                .relative()
                                .w(px(wide))
                                .flex()
                                .flex_col()
                                .p(px(5.))
                                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                // The menu it belongs to stays open for clicks in here.
                                .child(
                                    canvas(move |bounds, _, _| place.set(bounds), |_, (), _, _| ())
                                        .absolute()
                                        .inset_0(),
                                )
                                .children(rows),
                        ),
                )
                .with_priority(2),
            )
            .into_any_element()
    }

    fn setup_rows(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let look = self.look;
        let note = self.form.as_ref().map(|form| &form.note);
        let now = note.map(|note| note.width).unwrap_or_default();
        let indented = note.is_some_and(|note| note.indented);
        let widths = Width::ALL.map(|width| {
            let on = width == now;
            // Lines as long as the page would be wide.
            let long = match width {
                Width::Standard => 20.,
                Width::Wide => 30.,
                Width::Full => 42.,
            };
            let ink = if on { look.ink } else { look.ink3 };

            rounded_px(div(), 8.)
                .id(width.label())
                .flex_1()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(8.))
                .py(px(11.))
                .cursor_pointer()
                .border_1()
                .border_color(if on {
                    rgb(look.accent)
                } else {
                    rgba(look.line2)
                })
                .hover(move |style| style.bg(rgba(look.fill2)))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(3.))
                        .children((0..4).map(|_| div().w(px(long)).h(px(1.5)).bg(rgb(ink)))),
                )
                .child(
                    div()
                        .text_size(px(11.))
                        .text_color(rgb(if on { look.ink } else { look.ink2 }))
                        .child(width.label()),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.set_open(|note| note.width = width, cx);
                }))
        });

        vec![
            self.dim("How wide the page of this note is")
                .px_2()
                .pt(px(4.))
                .into_any_element(),
            div()
                .flex()
                .gap(px(6.))
                .p(px(6.))
                .children(widths)
                .into_any_element(),
            self.menu_line(),
            self.switch_row(
                ("Indent all paragraphs", "icons/indent.svg", ""),
                indented,
                |this, _, cx| this.set_open(|note| note.indented = !note.indented, cx),
                cx,
            ),
        ]
    }

    fn view_rows_of_note(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let form = self.form.as_ref();
        let writes = form.is_some_and(NoteForm::writes);
        let page = form.is_some_and(|form| form.doc.is_some());
        let marked = form.is_some_and(|form| form.marked_at().is_some());
        let mut rows = Vec::new();

        if writes {
            rows.push(self.switch_row(
                ("Reading mode", "icons/eye.svg", "Ctrl+Alt+V"),
                self.view.reading,
                Self::toggle_reading,
                cx,
            ));
            rows.push(self.switch_row(
                ("Typewriter mode", "icons/type.svg", "Alt+Shift+T"),
                self.typewriter,
                Self::toggle_typewriter,
                cx,
            ));
        }

        if page {
            rows.push(self.switch_row(
                ("Paragraph focus", "icons/pen.svg", "Ctrl+Shift+F"),
                self.view.paragraph,
                Self::toggle_paragraph,
                cx,
            ));
        }

        rows.push(self.switch_row(
            ("Focus mode", "icons/maximize.svg", "Ctrl+Shift+Enter"),
            self.focus,
            |this, _, _| this.focus = !this.focus,
            cx,
        ));

        if writes {
            rows.push(self.menu_line());
            rows.push(self.switch_row(
                ("Show references", "icons/link.svg", ""),
                self.view.references,
                |this, _, _| this.view.references = !this.view.references,
                cx,
            ));
            rows.push(self.note_row(
                if page {
                    ("Show as Markdown", "icons/code.svg", "")
                } else {
                    ("Show as a page", "icons/file-text.svg", "")
                },
                Self::switch_kind,
                cx,
            ));
        }

        if page {
            rows.push(self.note_row(
                ("Mark place", "icons/pin.svg", ""),
                |this, _, cx| this.mark_place(cx),
                cx,
            ));

            if marked {
                rows.push(self.note_row(
                    ("Go to the marked place", "icons/enter.svg", ""),
                    |this, _, cx| this.go_to_mark(cx),
                    cx,
                ));
                rows.push(self.note_row(
                    ("Remove the mark", "icons/x.svg", ""),
                    |this, _, cx| {
                        if let Some(form) = &mut this.form {
                            form.mark = None;
                        }

                        this.set_open(|note| note.marked = None, cx);
                    },
                    cx,
                ));
            }
        }

        rows
    }

    pub(super) fn copy_text(&mut self, text: Option<String>, cx: &mut Context<Self>) {
        if let Some(text) = text {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
            self.say("Copied");
        }
    }

    fn copy_rows(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        vec![
            self.note_row(
                ("As text", "icons/type.svg", ""),
                |this, _, cx| {
                    let text = this.form.as_ref().map(|form| {
                        let note = form.note(cx);

                        if note.kind.is_text() {
                            read_aloud(&note)
                        } else {
                            note.plain_text()
                        }
                    });

                    this.copy_text(text, cx);
                },
                cx,
            ),
            self.note_row(
                ("As Markdown", "icons/markdown.svg", ""),
                |this, _, cx| {
                    let text = this.form.as_ref().map(|form| form.note(cx).plain_text());

                    this.copy_text(text, cx);
                },
                cx,
            ),
            self.note_row(
                ("A link to this note", "icons/link.svg", ""),
                |this, _, cx| {
                    let link = this
                        .form
                        .as_ref()
                        .map(|form| format!("[[{}]]", form.note(cx).heading()));

                    this.copy_text(link, cx);
                },
                cx,
            ),
            self.note_row(
                ("Into the stash", "icons/layers.svg", ""),
                |this, _, cx| {
                    let text = this.form.as_ref().map(|form| form.note(cx).plain_text());

                    this.stash(&text.unwrap_or_default(), cx);
                },
                cx,
            ),
        ]
    }

    fn export_rows(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        vec![
            self.note_row(
                ("Markdown (.md)\u{2026}", "icons/markdown.svg", ""),
                |this, _, cx| this.export_note(cx),
                cx,
            ),
            self.note_row(
                ("Plain text (.txt)\u{2026}", "icons/file-text.svg", ""),
                |this, _, cx| {
                    let Some(note) = this.form.as_ref().map(|form| form.note(cx)) else {
                        return;
                    };
                    let name = super::notes::file_name(note.heading(), "note", "txt");
                    let text = if note.kind.is_text() {
                        read_aloud(&note)
                    } else {
                        note.plain_text()
                    };

                    this.save_as(name, move || Ok(text.into_bytes()), cx);
                },
                cx,
            ),
            self.note_row(
                ("E-book (.epub)\u{2026}", "icons/book.svg", ""),
                |this, _, cx| this.export_book(cx),
                cx,
            ),
            self.note_row(
                ("All notes\u{2026}", "icons/folder.svg", ""),
                |this, _, cx| this.export_library(cx),
                cx,
            ),
        ]
    }

    /// The `…` over the open note, with its menu.
    pub(super) fn note_menu(&self, form: &NoteForm, cx: &mut Context<Self>) -> AnyElement {
        let open = matches!(self.pop, Some(Popup::Note(_)));
        let menu = open.then(|| {
            let rows = self.note_rows(form, cx);

            self.popup("note-menu", 252., rows, cx)
        });

        div()
            .relative()
            .child(
                self.icon_button("note-more", "icons/more.svg", "More", menu.is_some())
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.pop = Some(Popup::Note(None));
                        cx.notify();
                    })),
            )
            .children(menu)
            .into_any_element()
    }

    fn note_rows(&self, form: &NoteForm, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let id = form.id().map(str::to_owned);
        let saved = id.is_some();
        let writes = form.writes();
        let locked = self.is_open_locked();
        let archived = form.note.place == Place::Archive;
        let around = self.notes.is_locked_folder(&form.note.folder);
        let mut rows = Vec::new();

        if form.doc.is_some() {
            rows.push(self.side_row(("Page setup", "icons/width.svg", Side::Setup), cx));
        }

        rows.push(self.side_row(("View", "icons/eye.svg", Side::View), cx));

        if writes {
            rows.push(self.note_row(
                ("Find and replace", "icons/search.svg", "Ctrl+F"),
                Self::toggle_find,
                cx,
            ));
        }

        if form.note.kind.is_text() && form.note.place != Place::Trash {
            rows.push(self.note_row(
                ("Put on desktop", "icons/sticky.svg", ""),
                |this, _, cx| {
                    // A new one has no name before it is saved.
                    this.save_note(cx);

                    match this.form.as_ref().and_then(NoteForm::id).map(str::to_owned) {
                        Some(id) => this.put_on_desktop(id, cx),
                        None => this.fail("Write something first"),
                    }
                },
                cx,
            ));
        }

        rows.push(self.menu_line());

        if saved && !locked {
            rows.push(self.note_row(
                ("Move to\u{2026}", "icons/folder.svg", ""),
                |this, window, cx| {
                    let id = this.form.as_ref().and_then(|form| form.id());

                    if let Some(thing) = id.map(|id| Thing::Note(id.to_owned())) {
                        this.ask_where(vec![thing], false, window, cx);
                    }
                },
                cx,
            ));
        }

        rows.push(self.note_row(
            if form.note.pinned {
                ("Unpin", "icons/pin.svg", "")
            } else {
                ("Pin", "icons/pin.svg", "")
            },
            |this, _, cx| this.toggle_pin(cx),
            cx,
        ));

        if around {
            rows.push(self.shut_row("Unlock", "icons/unlock.svg", "Locked with its folder"));
        } else if saved {
            rows.push(self.note_row(
                if locked {
                    ("Unlock", "icons/unlock.svg", "")
                } else {
                    ("Lock", "icons/lock.svg", "")
                },
                |this, _, cx| {
                    let id = this.form.as_ref().and_then(|form| form.id());

                    if let Some(thing) = id.map(|id| Thing::Note(id.to_owned())) {
                        this.toggle_lock(&thing, cx);
                    }
                },
                cx,
            ));
        }

        rows.push(self.menu_line());
        rows.push(self.note_row(
            ("Duplicate", "icons/duplicate.svg", ""),
            Self::duplicate_note,
            cx,
        ));

        if saved {
            rows.push(self.note_row(
                ("Save as Template", "icons/file.svg", ""),
                |this, _, cx| {
                    this.save_note(cx);

                    let id = this.form.as_ref().and_then(|form| form.id());

                    if let Some(thing) = id.map(|id| Thing::Note(id.to_owned())) {
                        this.copy_thing(&thing, true);
                    }
                },
                cx,
            ));
        }

        rows.push(self.menu_line());
        rows.push(self.side_row(("Copy", "icons/copy.svg", Side::Copy), cx));
        rows.push(self.side_row(("Export", "icons/download.svg", Side::Export), cx));
        rows.push(self.menu_line());
        rows.push(self.note_row(
            ("Document information", "icons/info.svg", ""),
            |this, _, _| this.over.toggle(Dialog::Info),
            cx,
        ));

        if saved {
            rows.push(self.note_row(
                ("Version history", "icons/history.svg", ""),
                |this, _, cx| this.open_history(cx),
                cx,
            ));
            rows.push(self.note_row(
                ("Comment on page", "icons/comment.svg", ""),
                |this, window, cx| this.remark_on_page(window, cx),
                cx,
            ));
            rows.push(self.note_row(
                ("Comment history", "icons/comment.svg", ""),
                |this, window, cx| this.open_remarks(true, window, cx),
                cx,
            ));
        }

        rows.push(self.menu_line());

        if saved && !locked {
            rows.push(self.note_row(
                if archived {
                    ("Back to your notes", "icons/archive.svg", "")
                } else {
                    ("Archive", "icons/archive.svg", "")
                },
                |this, _, cx| {
                    let to = match this.form.as_ref().map(|form| form.note.place) {
                        Some(Place::Archive) => Place::Notes,
                        _ => Place::Archive,
                    };
                    let id = this.form.as_ref().and_then(|form| form.id());

                    if let Some(id) = id.map(str::to_owned) {
                        this.move_note(&id, to, cx);
                    }
                },
                cx,
            ));
            rows.push(self.note_row(
                ("Move to Vault\u{2026}", "icons/shield.svg", ""),
                |this, window, cx| {
                    let id = this.form.as_ref().and_then(|form| form.id());

                    if !vault_session::is_unlocked() {
                        this.fail("Unlock the vault first: Ctrl+L");
                    } else if let Some(id) = id.map(str::to_owned) {
                        this.ask(Confirm::NoteToVault(id), window, cx);
                    }
                },
                cx,
            ));
            rows.push(self.note_row(
                ("Delete", "icons/trash.svg", ""),
                |this, window, cx| {
                    let id = this.form.as_ref().and_then(|form| form.id());

                    if let Some(id) = id.map(str::to_owned) {
                        this.ask(Confirm::TrashNote(id), window, cx);
                    }
                },
                cx,
            ));
            rows.push(self.menu_line());
        }

        rows.push(self.note_row(
            ("Keyboard shortcuts", "icons/keyboard.svg", "Ctrl+/"),
            |this, _, _| this.over.toggle(Dialog::Keys),
            cx,
        ));
        rows
    }

    // ---- Document information --------------------------------------------------------------

    pub(super) fn info_dialog(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(form) = &self.form else {
            return div().into_any_element();
        };
        let look = self.look;
        let note = form.note(cx);
        let now = now_secs();
        let text = if note.kind.is_text() {
            read_aloud(&note)
        } else {
            note.words().into_owned()
        };
        let words = text.split_whitespace().count();
        let mut facts: Vec<(&str, String)> = vec![
            ("Kind", note.kind.label().to_owned()),
            (
                "Folder",
                if note.folder.is_empty() {
                    "None".to_owned()
                } else {
                    note.folder.replace('/', " \u{203a} ")
                },
            ),
            ("Words", words.to_string()),
            ("Characters", text.chars().count().to_string()),
        ];

        if note.kind.is_text() {
            let blocks = blocks::parse(&note.text);
            let count = |of: fn(&blocks::Kind) -> bool| {
                blocks.iter().filter(|block| of(&block.kind)).count()
            };
            let pictures = count(|kind| matches!(kind, blocks::Kind::File { picture: true, .. }));
            let others = count(|kind| matches!(kind, blocks::Kind::File { picture: false, .. }));

            facts.push((
                "Reading time",
                format!("{} min", words.div_ceil(PACE).max(1)),
            ));
            facts.push((
                "Paragraphs",
                count(|kind| matches!(kind, blocks::Kind::Text)).to_string(),
            ));
            facts.push(("Pictures, files", format!("{pictures}, {others}")));
        }

        facts.push(("Links to notes", note.links().len().to_string()));
        facts.push((
            "Linked from",
            self.linked_from(form.id(), &note.title).len().to_string(),
        ));
        facts.push((
            "Comments",
            format!(
                "{} open, {} resolved",
                note.comments.iter().filter(|comment| !comment.done).count(),
                note.comments.iter().filter(|comment| comment.done).count()
            ),
        ));

        if !note.labels.is_empty() {
            facts.push(("Tags", note.labels.join(", ")));
        }

        if let Some(saved) = form.id().and_then(|id| self.notes.get(id)) {
            facts.push(("Made", when::text(saved.created, now)));
            facts.push(("Edited", when::text(saved.updated, now)));
        }

        self.dialog_box("Document Information", "", 400., cx)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .px(px(18.))
                    .py(px(14.))
                    .text_size(px(13.))
                    .children(facts.into_iter().map(|(name, value)| {
                        div()
                            .flex()
                            .gap_4()
                            .child(
                                div()
                                    .w(px(120.))
                                    .flex_shrink_0()
                                    .text_color(rgb(look.ink2))
                                    .child(name),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(value),
                            )
                    })),
            )
            .into_any_element()
    }
}

/// A note as one reads it: without Markdown's marks, formulas in letters.
fn read_aloud(note: &Note) -> String {
    let mut lines: Vec<String> = Vec::new();

    if !note.title.trim().is_empty() {
        lines.push(note.title.trim().to_owned());
        lines.push(String::new());
    }

    if note.kind == NoteKind::Markdown || note.kind == NoteKind::Document {
        let text = super::feed::plain(&note.text);

        lines.push(text);
    }

    lines.extend(
        note.checks
            .iter()
            .map(|check| format!("[{}] {}", if check.done { 'x' } else { ' ' }, check.text)),
    );
    lines.join("\n").trim().to_owned()
}

/// Where the menu beside the note's menu is; nowhere while there is none.
pub(super) type Beside = std::rc::Rc<std::cell::Cell<Bounds<gpui::Pixels>>>;
