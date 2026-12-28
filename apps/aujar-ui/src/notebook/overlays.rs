//! What opens above the window: the command palette, the map of links, the password generator,
//! the shortcuts, the stash, the menu of `/`, questions, messages, and the cover.

use super::{Confirm, Notebook, feed::EntryKind, look::corners, page::turns, prefs::Section};
use crate::{
    support::{text::first_chars, vault_session},
    text_area::TextArea,
    theme::rounded_px,
};
use aujar_vault::{
    Kind, Secret, generate,
    notes::{
        Note, NoteKind, Place,
        blocks::{self, Block},
        stash::Stash,
    },
};
use gpui::{
    AnyElement, Bounds, ClipboardItem, Context, Entity, Focusable, FontWeight, MouseButton,
    MouseDownEvent, MouseMoveEvent, PathBuilder, Pixels, ScrollHandle, SharedString, Window,
    canvas, div, point, prelude::*, px, rgb, rgba,
};
use std::{cell::Cell, rc::Rc};

/// Things the palette lists above the commands.
const FOUND: usize = 30;
/// Things on the map; those with links come first.
const NODES: usize = 36;
const MAP: (f32, f32) = (720., 440.);
/// The menu of `/` is at most this high.
const SLASH_HEIGHT: f32 = 330.;
const LENGTHS: std::ops::RangeInclusive<usize> = 10..=40;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Dialog {
    Palette,
    Graph,
    Generator,
    Keys,
    History,
    Import,
    Info,
}

/// The menu of `/` in a note.
pub(super) struct Slash {
    /// The bytes typed, `/` included: they go when something is chosen.
    typed: usize,
    query: String,
    picked: usize,
}

pub(super) struct Overlays {
    dialog: Option<Dialog>,
    pub(super) command: Entity<TextArea>,
    /// The highlighted row of the palette.
    pub(super) picked: usize,
    rows: ScrollHandle,
    pub(super) stash: bool,
    scraps: Stash,
    pub(super) scrap: Entity<TextArea>,
    length: usize,
    symbols: bool,
    made: Secret,
    /// Where the length's slider is.
    slider: Rc<Cell<Bounds<Pixels>>>,
    pub(super) slash: Option<Slash>,
    offers: ScrollHandle,
}

impl Overlays {
    pub(super) fn new(command: Entity<TextArea>, scrap: Entity<TextArea>) -> Self {
        Self {
            dialog: None,
            command,
            picked: 0,
            rows: ScrollHandle::new(),
            stash: false,
            scraps: Stash::default(),
            scrap,
            length: 20,
            symbols: true,
            made: Secret::default(),
            slider: Rc::default(),
            slash: None,
            offers: ScrollHandle::new(),
        }
    }

    /// Whether a dialog, the stash or the commands lie over everything.
    pub(super) fn is_open(&self) -> bool {
        self.dialog.is_some() || self.stash
    }

    pub(super) fn fields(&self) -> [Entity<TextArea>; 2] {
        [self.command.clone(), self.scrap.clone()]
    }

    pub(super) fn toggle(&mut self, dialog: Dialog) {
        let open = self.dialog == Some(dialog);

        self.close();
        self.dialog = (!open).then_some(dialog);
    }

    /// Close what is on top: `false` when nothing was open.
    pub(super) fn close(&mut self) -> bool {
        self.made = Secret::default();
        self.slash.take().is_some()
            || self.dialog.take().is_some()
            || std::mem::take(&mut self.stash)
    }
}

type Act = fn(&mut Notebook, &mut Window, &mut Context<Notebook>);

/// What the palette can do: the name, its shortcut, and the thing itself.
const COMMANDS: [(&str, &str, Act); 53] = [
    ("New Quick Note", "Ctrl+N", |this, window, cx| {
        this.create(false, window, cx);
    }),
    ("New Note on the Desktop", "", |_, _, cx| {
        super::sticky::open(cx, None, None);
    }),
    ("Put This Note on the Desktop", "", |this, _, cx| {
        this.save_note(cx);

        match this
            .form
            .as_ref()
            .and_then(|form| form.id())
            .map(str::to_owned)
        {
            Some(id) => this.put_on_desktop(id, cx),
            None => this.fail("Open a note first"),
        }
    }),
    ("New Document", "", |this, window, cx| {
        this.new_note(NoteKind::Document, window, cx);
    }),
    ("New Database", "", |this, window, cx| {
        this.new_note(NoteKind::Database, window, cx);
    }),
    ("New Board", "", |this, window, cx| {
        this.new_note(NoteKind::Board, window, cx);
    }),
    (
        "Open a File (PDF, E-book, Word\u{2026})",
        "",
        |this, window, cx| {
            this.choose_file(window, cx);
        },
    ),
    ("New PDF", "", |this, window, cx| {
        this.new_pdf(window, cx);
    }),
    ("New Folder", "", |this, window, cx| {
        this.new_folder(window, cx);
    }),
    (
        "Switch Between Page and Markdown",
        "",
        |this, window, cx| {
            this.switch_kind(window, cx);
        },
    ),
    ("New Login", "Ctrl+Shift+N", |this, window, cx| {
        this.create(true, window, cx);
    }),
    ("New Secure Note", "", |this, window, cx| {
        this.new_item(Kind::Note, window, cx);
    }),
    ("New Card", "", |this, window, cx| {
        this.new_item(Kind::Card, window, cx);
    }),
    ("New Address", "", |this, window, cx| {
        this.new_item(Kind::Address, window, cx);
    }),
    ("Go to Wallet", "", |this, window, cx| {
        this.go(super::Page::Cards, window, cx);
    }),
    ("Go to Home", "", |this, window, cx| {
        this.go(super::Page::Folder(String::new()), window, cx);
    }),
    ("Go to All Items", "", |this, window, cx| {
        this.go(super::Page::All, window, cx);
    }),
    ("Go to Security Audit", "", |this, window, cx| {
        this.go(super::Page::Audit, window, cx);
    }),
    ("Go to Reminders", "", |this, window, cx| {
        this.go(super::Page::Reminders, window, cx);
    }),
    ("Go to Archive", "", |this, window, cx| {
        this.go(super::Page::Archive, window, cx);
    }),
    ("Go to Trash", "", |this, window, cx| {
        this.go(super::Page::Trash, window, cx);
    }),
    ("Toggle Sidebar", "Ctrl+Alt+B", |this, _, _| {
        this.toggle_sidebar();
    }),
    ("Toggle Focus Mode", "Ctrl+Shift+Enter", |this, _, _| {
        this.focus = !this.focus;
    }),
    ("Show Links Between Items", "", |this, _, _| {
        this.over.toggle(Dialog::Graph);
    }),
    ("Toggle Stash", "Alt+S", |this, window, cx| {
        this.toggle_stash(window, cx);
    }),
    ("Toggle Gathered", "Alt+G", |this, window, cx| {
        if this.form.is_some() {
            this.toggle_gathered(window, cx);
        } else {
            this.fail("Open a note first: each has a shelf of its own");
        }
    }),
    ("Split Right", "", |this, window, cx| {
        this.split_tab(this.tab, super::layout::Side::Right, window, cx);
    }),
    ("Split Down", "", |this, window, cx| {
        this.split_tab(this.tab, super::layout::Side::Down, window, cx);
    }),
    ("Toggle Diagram & Sketch Pad", "", |this, _, cx| {
        this.keep_words(cx);
        this.toggle_pad(cx);
    }),
    ("Password Generator", "", |this, _, cx| {
        this.open_generator(cx);
    }),
    ("Switch Light or Dark", "", |this, _, cx| {
        this.switch_theme(cx);
    }),
    ("Lock or Unlock the Vault", "Ctrl+L", |this, window, cx| {
        this.lock_vault(window, cx);
    }),
    ("Hide Everything", "Shift+Esc", |this, window, cx| {
        this.cover(window, cx);
    }),
    ("Import from Google Keep", "", |this, _, cx| {
        this.import_keep(cx);
    }),
    (
        "Import Markdown Notes (Obsidian, Logseq\u{2026})",
        "",
        |this, _, cx| {
            this.open_import(cx);
        },
    ),
    ("Export All Notes as Markdown", "", |this, _, cx| {
        this.export_library(cx);
    }),
    ("Version History", "", |this, _, cx| {
        this.open_history(cx);
    }),
    ("Find and Replace in Note", "Ctrl+F", |this, window, cx| {
        this.toggle_find(window, cx);
    }),
    ("Math Results\u{2026}", "", |this, _, _| {
        if this.form.as_ref().is_some_and(super::notes::NoteForm::sums) {
            this.pop = Some(super::cards::Popup::Math);
        }
    }),
    ("Toggle Reading Mode", "Ctrl+Alt+V", |this, window, cx| {
        this.toggle_reading(window, cx);
    }),
    (
        "Toggle Typewriter Mode",
        "Alt+Shift+T",
        |this, window, cx| {
            this.toggle_typewriter(window, cx);
        },
    ),
    (
        "Toggle Paragraph Focus",
        "Ctrl+Shift+F",
        |this, window, cx| {
            this.toggle_paragraph(window, cx);
        },
    ),
    ("Document Information", "", |this, _, _| {
        this.over.toggle(Dialog::Info);
    }),
    ("Comments", "", |this, window, cx| {
        this.remark_on_page(window, cx);
    }),
    ("Pictures and Files", "", |this, window, cx| {
        this.open_shelf(window, cx);
    }),
    ("Add the Demo Folders", "", |this, window, cx| {
        this.add_demo(window, cx);
    }),
    ("Import Passwords (CSV)", "", |this, window, cx| {
        this.import_csv(window, cx);
    }),
    ("Export Passwords", "", |this, window, cx| {
        if this.has_vault(window, cx) {
            this.ask(super::Confirm::ExportCsv, window, cx);
        }
    }),
    ("Change Master Password", "", |this, window, cx| {
        this.change_master(window, cx);
    }),
    ("Set a PIN for the Vault", "", |this, window, cx| {
        this.start_pin(window, cx);
    }),
    ("Settings", "Ctrl+,", |this, window, cx| {
        this.open_prefs(Section::General, window, cx);
    }),
    ("What Is New", "", |this, window, cx| {
        this.open_prefs(Section::Changes, window, cx);
    }),
    ("Keyboard Shortcuts", "Ctrl+/", |this, _, _| {
        this.over.toggle(Dialog::Keys);
    }),
];

/// The window's shortcuts.
pub(super) const KEYS: [(&str, &str); 31] = [
    ("Command palette", "Ctrl+K"),
    ("New quick note", "Ctrl+N"),
    ("New login", "Ctrl+Shift+N"),
    ("Filter the list (no note open)", "Ctrl+F"),
    ("Find and replace (in a note)", "Ctrl+F, Ctrl+H"),
    ("Reading mode", "Ctrl+Alt+V"),
    ("Typewriter mode", "Alt+Shift+T"),
    ("Paragraph focus", "Ctrl+Shift+F"),
    ("Focus mode", "Ctrl+Shift+Enter"),
    ("Zoom, turn, edit (a picture)", "+ - 0 1, R, E"),
    ("Save now", "Ctrl+S"),
    ("Show or hide the sidebar", "Ctrl+Alt+B"),
    ("Settings", "Ctrl+,"),
    ("Stash", "Alt+S"),
    ("Gathered for this note", "Alt+G"),
    ("Lock or unlock the vault", "Ctrl+L"),
    ("Hide everything", "Shift+Esc"),
    ("Bold, italic, underline (in a note)", "Ctrl+B, I, U"),
    ("Strike through (in a note)", "Ctrl+Shift+X"),
    ("Undo, redo (in a note)", "Ctrl+Z, Ctrl+Y"),
    ("More (in a note)", "/"),
    ("Next field, or further in (in a list)", "Tab"),
    ("Move a block (in a document)", "Ctrl+Shift+Up, Down"),
    (
        "Text at the left, in the middle, at the right",
        "Ctrl+Shift+L, E, R",
    ),
    ("Pick every block (in a document)", "Ctrl+A twice"),
    ("Tools (on a board)", "V H R D O A L P T N E"),
    ("Move, zoom (on a board)", "Space+drag, Ctrl+scroll"),
    ("All other keys (on a board)", "?"),
    ("Close what is open, or go up", "Esc"),
    ("New tab, next tab", "Ctrl+T, Ctrl+Tab"),
    ("Close the tab, or the window", "Ctrl+W"),
];

/// What `/` offers in a note written as Markdown, and in a document.
const SLASH: [(&str, &str, Act); 10] = [
    ("Heading", "icons/heading.svg", |this, window, cx| {
        this.format(window, cx, |text, cx| text.toggle_prefix("## ", cx));
    }),
    ("List", "icons/list.svg", |this, window, cx| {
        this.format(window, cx, |text, cx| text.toggle_prefix("- ", cx));
    }),
    ("Quote", "icons/quote.svg", |this, window, cx| {
        this.format(window, cx, |text, cx| text.toggle_prefix("> ", cx));
    }),
    ("Bold", "icons/type.svg", |this, window, cx| {
        this.format(window, cx, |text, cx| text.toggle_mark("**", cx));
    }),
    ("Code", "icons/code.svg", |this, window, cx| {
        this.format(window, cx, |text, cx| text.toggle_mark("`", cx));
    }),
    ("Checklist", "icons/checklist.svg", |this, window, cx| {
        this.add_check(usize::MAX, window, cx);
    }),
    FILE,
    SKETCH,
    PAPER,
    TODAY,
];

const FILE: (&str, &str, Act) = ("Picture or file", "icons/image.svg", |this, window, cx| {
    this.choose_files(window, cx);
});
const SKETCH: (&str, &str, Act) = ("Sketch pad", "icons/pen.svg", |this, _, cx| {
    this.keep_words(cx);
    this.toggle_pad(cx);
});
const PAPER: (&str, &str, Act) = ("Paper style", "icons/file-text.svg", |this, _, cx| {
    this.next_paper(cx);
});
const TODAY: (&str, &str, Act) = ("Today's date", "icons/clock.svg", |this, window, cx| {
    let today = super::when::today();

    this.format(window, cx, |text, cx| text.insert(&today, cx));
});

/// What `/` offers in a document, after what a block turns into ([`turns`]).
const SLASH_PAGE: [(&str, &str, Act); 6] = [
    ("Table", "icons/table.svg", |this, window, cx| {
        this.put_block(Block::table(3, 2), window, cx);
    }),
    ("Divider", "icons/minus.svg", |this, window, cx| {
        this.put_block(Block::new(blocks::Kind::Rule, ""), window, cx);
    }),
    FILE,
    ("Link to a note", "icons/link.svg", |this, window, cx| {
        this.format(window, cx, |text, cx| text.toggle_mark_pair("[[", "]]", cx));
    }),
    SKETCH,
    TODAY,
];

/// A row of the menu of `/`.
enum Offer {
    Do(&'static str, &'static str, Act),
    Turn(&'static str, &'static str, blocks::Kind),
}

impl Offer {
    fn name(&self) -> (&'static str, &'static str) {
        match self {
            Self::Do(name, icon, _) | Self::Turn(name, icon, _) => (name, icon),
        }
    }
}

/// What is after `/` when the caret is in such a word: `/`, `/head`, but not `a/b` or `1/2`.
fn slash_word(line: &str) -> Option<&str> {
    let at = line.rfind('/')?;
    let before = line[..at].chars().next_back();
    let word = &line[at + 1..];

    (before.is_none_or(char::is_whitespace) && word.chars().all(char::is_alphabetic))
        .then_some(word)
}

/// The rows of `/` that match what was typed: a word of theirs starts with it.
fn slash_rows(query: &str, page: bool) -> Vec<Offer> {
    let query = query.to_lowercase();
    let act = |(name, icon, act): (&'static str, &'static str, Act)| Offer::Do(name, icon, act);
    let mut rows: Vec<Offer> = if page {
        turns()
            .map(|(name, icon, kind)| Offer::Turn(name, icon, kind))
            .chain(SLASH_PAGE.into_iter().map(act))
            .collect()
    } else {
        SLASH.into_iter().map(act).collect()
    };

    rows.retain(|row| {
        row.name()
            .0
            .to_lowercase()
            .split(' ')
            .any(|word| word.starts_with(&query))
    });
    rows
}

/// One row of the palette.
enum Row {
    Thing(EntryKind, String, String),
    Command(&'static str, &'static str, Act),
}

impl Notebook {
    // ---- The palette -----------------------------------------------------------------------

    pub(super) fn open_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.over.toggle(Dialog::Palette);

        if self.over.dialog.is_none() {
            window.focus(&self.focus_handle, cx);
        } else {
            self.menu = false;
            self.over.picked = 0;
            self.over
                .command
                .update(cx, |command, cx| command.set_text("", cx));
            window.focus(&self.over.command.focus_handle(cx), cx);
        }

        cx.notify();
    }

    fn palette_rows(&self, cx: &Context<Self>) -> Vec<Row> {
        let query = self.over.command.read(cx).text().to_lowercase();
        let found = |text: &str| {
            let text = text.to_lowercase();

            query.split_whitespace().all(|word| text.contains(word))
        };
        let things = self
            .named()
            .into_iter()
            .filter(|(_, _, title)| found(title))
            .take(if query.is_empty() { 6 } else { FOUND })
            .map(|(kind, id, title)| Row::Thing(kind, id, title));
        let commands = COMMANDS
            .iter()
            .filter(|(name, _, _)| found(name))
            .map(|(name, key, act)| Row::Command(name, key, *act));

        things.chain(commands).collect()
    }

    pub(super) fn step_picked(&mut self, back: bool, cx: &mut Context<Self>) {
        let count = self.palette_rows(cx).len().max(1);
        let picked = self.over.picked.min(count - 1);

        self.over.picked = if back {
            (picked + count - 1) % count
        } else {
            (picked + 1) % count
        };
        self.over.rows.scroll_to_item(self.over.picked);
        cx.notify();
    }

    pub(super) fn run_picked(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut rows = self.palette_rows(cx);

        if self.over.picked < rows.len() {
            let row = rows.swap_remove(self.over.picked);

            self.run(row, window, cx);
        }
    }

    fn run(&mut self, row: Row, window: &mut Window, cx: &mut Context<Self>) {
        self.over.close();
        window.focus(&self.focus_handle, cx);

        match row {
            Row::Thing(kind, id, _) => self.open_entry(kind, &id, window, cx),
            Row::Command(_, _, act) => act(self, window, cx),
        }

        cx.notify();
    }

    fn palette(&self, cx: &mut Context<Self>) -> AnyElement {
        let look = self.look;
        let rows = self.palette_rows(cx);
        let none = rows.is_empty();
        let picked = self.over.picked.min(rows.len().saturating_sub(1));
        let rows: Vec<AnyElement> = rows
            .into_iter()
            .enumerate()
            .map(|(index, row)| {
                let (icon, name, about) = match &row {
                    Row::Thing(kind, _, title) => {
                        let (icon, name, _) = kind.look();

                        (icon, title.clone(), name)
                    }
                    Row::Command(name, key, _) => {
                        ("icons/chevron-right.svg", (*name).to_owned(), *key)
                    }
                };
                let row = Rc::new(Cell::new(Some(row)));

                rounded_px(div(), 7.)
                    .id(("command", index))
                    .flex()
                    .items_center()
                    .flex_shrink_0()
                    .gap(px(9.))
                    .h(px(34.))
                    .px(px(10.))
                    .cursor_pointer()
                    .text_size(px(13.))
                    .when(index == picked, |this| this.bg(rgba(look.selected)))
                    .when(index != picked, |this| {
                        this.hover(move |style| style.bg(rgba(look.fill)))
                    })
                    .child(self.icon(icon, 14., look.ink2))
                    .child(div().flex_1().min_w_0().truncate().child(name))
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(rgb(look.ink3))
                            .child(about),
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        if let Some(row) = row.take() {
                            this.run(row, window, cx);
                        }
                    }))
                    .into_any_element()
            })
            .collect();

        self.raised(14.)
            .w(px(560.))
            .max_w_full()
            .overflow_hidden()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .h(px(48.))
                    .px_4()
                    .border_b_1()
                    .border_color(rgba(look.line))
                    .child(self.icon("icons/search.svg", 16., look.ink3))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .child(self.over.command.clone()),
                    )
                    .child(self.key("Esc")),
            )
            .child(
                div()
                    .id("commands")
                    .track_scroll(&self.over.rows)
                    .max_h(px(380.))
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .p(px(6.))
                    .children(rows)
                    .when(none, |this| {
                        this.child(self.dim("Nothing found").p_4().text_center())
                    }),
            )
            .into_any_element()
    }

    // ---- The map of links ------------------------------------------------------------------

    fn graph(&self, cx: &mut Context<Self>) -> AnyElement {
        let look = self.look;
        let links = self.links_of();
        let named = self.named();
        let mut nodes: Vec<(EntryKind, String, String, bool)> = named
            .iter()
            .map(|(kind, id, title)| {
                let name = title.trim().to_lowercase();
                let linked = links
                    .iter()
                    .any(|(from, links)| from != id && links.contains(&name))
                    || links.get(id).is_some_and(|links| {
                        named
                            .iter()
                            .any(|(_, _, other)| links.contains(&other.trim().to_lowercase()))
                    });

                (*kind, id.clone(), title.clone(), linked)
            })
            .collect();

        nodes.sort_by_key(|(_, _, _, linked)| !linked);

        let left_out = nodes.len().saturating_sub(NODES);

        nodes.truncate(NODES);

        let count = nodes.len().max(1) as f32;
        let places: Vec<(f32, f32)> = (0..nodes.len())
            .map(|index| {
                let angle = std::f32::consts::TAU * index as f32 / count;

                (
                    MAP.0 / 2. + angle.cos() * (MAP.0 / 2. - 90.),
                    MAP.1 / 2. - 8. + angle.sin() * (MAP.1 / 2. - 48.),
                )
            })
            .collect();
        let mut lines = Vec::new();

        for (from, (_, id, _, _)) in nodes.iter().enumerate() {
            let Some(links) = links.get(id) else {
                continue;
            };

            for (to, (_, _, title, _)) in nodes.iter().enumerate() {
                if from != to && links.contains(&title.trim().to_lowercase()) {
                    lines.push((places[from], places[to]));
                }
            }
        }

        let empty = lines.is_empty();
        let dots: Vec<AnyElement> = nodes
            .into_iter()
            .zip(places)
            .map(|((kind, id, title, _), (x, y))| {
                let (_, _, color) = kind.look();

                div()
                    .id(SharedString::from(format!("node-{id}")))
                    .absolute()
                    .left(px(x - 60.))
                    .top(px(y - 13.))
                    .w(px(120.))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(2.))
                    .cursor_pointer()
                    .hover(|style| style.opacity(0.75))
                    .child(div().size(px(26.)).rounded_full().bg(rgb(color)))
                    .child(
                        div()
                            .max_w_full()
                            .truncate()
                            .text_size(px(11.5))
                            .font_weight(FontWeight::MEDIUM)
                            .child(title),
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.over.close();
                        this.open_entry(kind, &id, window, cx);
                        cx.notify();
                    }))
                    .into_any_element()
            })
            .collect();
        let about = if empty {
            "Write [[title]] in a note to link it to another item".to_owned()
        } else if left_out > 0 {
            format!("Click one to open it. {left_out} more are not shown")
        } else {
            "Click one to open it".to_owned()
        };

        self.dialog_box("Knowledge Graph", about, MAP.0 + 2., cx)
            .child(
                div()
                    .relative()
                    .w(px(MAP.0))
                    .h(px(MAP.1))
                    .child(
                        canvas(
                            |_, _, _| (),
                            move |bounds, (), window, _| {
                                for (from, to) in lines {
                                    let mut line = PathBuilder::stroke(px(1.5));

                                    line.move_to(bounds.origin + point(px(from.0), px(from.1)));
                                    line.line_to(bounds.origin + point(px(to.0), px(to.1)));

                                    if let Ok(path) = line.build() {
                                        window.paint_path(path, rgba((look.accent << 8) | 0x77));
                                    }
                                }
                            },
                        )
                        .absolute()
                        .inset_0(),
                    )
                    .children(dots),
            )
            .into_any_element()
    }

    // ---- The generator ---------------------------------------------------------------------

    pub(super) fn open_generator(&mut self, cx: &mut Context<Self>) {
        self.over.toggle(Dialog::Generator);

        if self.over.dialog.is_some() {
            self.make_password();
        }

        cx.notify();
    }

    fn make_password(&mut self) {
        match generate::password(self.over.length, self.over.symbols) {
            Ok(made) => self.over.made = made,
            Err(error) => self.fail(format!("No password: {error}")),
        }
    }

    fn slide(&mut self, x: Pixels, cx: &mut Context<Self>) {
        let bounds = self.over.slider.get();
        let part =
            (f32::from(x - bounds.left()) / f32::from(bounds.size.width).max(1.)).clamp(0., 1.);
        let (least, most) = (*LENGTHS.start(), *LENGTHS.end());
        let length = least + (part * (most - least) as f32).round() as usize;

        if length != self.over.length {
            self.over.length = length;
            self.make_password();
            cx.notify();
        }
    }

    fn generator(&self, active: bool, cx: &mut Context<Self>) -> AnyElement {
        let look = self.look;
        let part =
            (self.over.length - LENGTHS.start()) as f32 / (LENGTHS.end() - LENGTHS.start()) as f32;
        let slider = self.over.slider.clone();
        let made = if active {
            self.colored(self.over.made.reveal())
        } else {
            div().child("\u{2022}".repeat(self.over.length))
        };

        self.dialog_box("Password Generator", "", 460., cx)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_4()
                    .p(px(18.))
                    .child(
                        rounded_px(div(), 10.)
                            .p_3()
                            .min_h(px(68.))
                            .border_1()
                            .border_color(rgba(look.line2))
                            .bg(rgba(look.fill))
                            .text_size(px(15.))
                            .child(made),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_3()
                            .text_size(px(13.))
                            .child("Length")
                            .child(
                                div()
                                    .id("length")
                                    .relative()
                                    .flex_1()
                                    .h(px(20.))
                                    .cursor_pointer()
                                    .child(
                                        canvas(
                                            move |bounds, _, _| slider.set(bounds),
                                            |_, (), _, _| (),
                                        )
                                        .absolute()
                                        .inset_0(),
                                    )
                                    .child(
                                        div()
                                            .absolute()
                                            .top(px(8.))
                                            .left_0()
                                            .right_0()
                                            .h(px(4.))
                                            .rounded_full()
                                            .bg(rgba(look.fill2))
                                            .child(
                                                div()
                                                    .h_full()
                                                    .rounded_full()
                                                    .w(gpui::relative(part))
                                                    .bg(rgb(look.accent)),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .absolute()
                                            .top(px(2.))
                                            .left(gpui::relative(part))
                                            .ml(px(-8.))
                                            .size(px(16.))
                                            .rounded_full()
                                            .border_2()
                                            .border_color(rgb(look.raise))
                                            .bg(rgb(look.accent)),
                                    )
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(|this, event: &MouseDownEvent, _, cx| {
                                            this.slide(event.position.x, cx);
                                        }),
                                    ),
                            )
                            .child(
                                div()
                                    .w(px(20.))
                                    .text_right()
                                    .child(self.over.length.to_string()),
                            )
                            .child(self.chip("symbols", self.over.symbols, "Symbols").on_click(
                                cx.listener(|this, _, _, cx| {
                                    this.over.symbols = !this.over.symbols;
                                    this.make_password();
                                    cx.notify();
                                }),
                            )),
                    )
                    .child(
                        div()
                            .flex()
                            .justify_end()
                            .gap_2()
                            .child(
                                self.button("again", "Regenerate", false)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.make_password();
                                        cx.notify();
                                    })),
                            )
                            .child(self.button("copy-made", "Copy Password", true).on_click(
                                cx.listener(|this, _, _, cx| {
                                    let made = this.over.made.clone();

                                    this.copy_secret(&made, cx);
                                }),
                            )),
                    ),
            )
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                let near = this.over.slider.get().dilate(px(12.));

                if event.pressed_button == Some(MouseButton::Left) && near.contains(&event.position)
                {
                    this.slide(event.position.x, cx);
                }
            }))
            .into_any_element()
    }

    // ---- The shortcuts ---------------------------------------------------------------------

    fn keys(&self, cx: &mut Context<Self>) -> AnyElement {
        self.dialog_box("Keyboard Shortcuts", "", 440., cx)
            .child(
                div()
                    .id("keys-list")
                    .max_h(px((self.tall - 60.).max(200.)))
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .gap(px(7.))
                    .px(px(18.))
                    .py(px(14.))
                    .text_size(px(13.))
                    .children(KEYS.map(|(name, key)| {
                        div()
                            .flex()
                            .flex_shrink_0()
                            .items_center()
                            .justify_between()
                            .child(name)
                            .child(self.key(key))
                    })),
            )
            .into_any_element()
    }

    /// A dialog with a title, a hint beside it and a close button.
    pub(super) fn dialog_box(
        &self,
        title: &'static str,
        about: impl Into<SharedString>,
        width: f32,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let look = self.look;

        self.raised(14.)
            .w(px(width))
            .max_w_full()
            .overflow_hidden()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .h(px(46.))
                    .pl_4()
                    .pr(px(10.))
                    .border_b_1()
                    .border_color(rgba(look.line))
                    .child(
                        div()
                            .text_size(px(14.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(title),
                    )
                    .child(self.dim(about).flex_1().min_w_0().truncate())
                    .child(
                        self.icon_button("dialog-close", "icons/x.svg", "Close   Esc", false)
                            .on_click(cx.listener(|this, _, window, cx| {
                                if !this.close_row() {
                                    this.over.close();
                                }

                                window.focus(&this.focus_handle, cx);
                                cx.notify();
                            })),
                    ),
            )
    }

    // ---- The stash -------------------------------------------------------------------------

    fn read_stash(&mut self) {
        match Stash::open(&aujar_vault::stash_path()) {
            Ok(scraps) => self.over.scraps = scraps,
            Err(error) => self.fail(format!("The stash could not be read: {error}")),
        }
    }

    pub(super) fn toggle_stash(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.over.stash = !self.over.stash;

        if self.over.stash {
            self.read_stash();
            window.focus(&self.over.scrap.focus_handle(cx), cx);
        } else {
            window.focus(&self.focus_handle, cx);
        }

        cx.notify();
    }

    /// Put `text` in the stash, and show it there.
    pub(super) fn stash(&mut self, text: &str, cx: &mut Context<Self>) {
        self.read_stash();

        let added = self.over.scraps.add(text);

        if self.report(added.map_err(|error| format!("Not in the stash: {error}"))) {
            self.over.stash = true;
        }

        cx.notify();
    }

    pub(super) fn keep_scrap(&mut self, cx: &mut Context<Self>) {
        let text = self.over.scrap.read(cx).text().to_owned();

        if text.trim().is_empty() {
            return;
        }

        self.over
            .scrap
            .update(cx, |scrap, cx| scrap.set_text("", cx));
        self.stash(&text, cx);
    }

    pub(super) fn drop_scrap(&mut self, index: usize, text: &str) {
        let removed = self.over.scraps.remove(index, text);

        self.report(removed.map_err(|error| error.to_string()));
    }

    fn scrap_to_note(
        &mut self,
        index: usize,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.may_leave(window, cx) {
            return;
        }

        let note = Note {
            text: text.to_owned(),
            ..Note::default()
        };

        match self.notes.add(note, crate::support::time::now_secs()) {
            Ok(id) => {
                // Out of the stash only once it is a note.
                self.drop_scrap(index, text);
                self.open_note(&id, window, cx);
                self.say("Now a quick note");
            }
            Err(error) => self.fail(format!("The note is not saved: {error}")),
        }

        cx.notify();
    }

    fn stash_drawer(&self, cx: &mut Context<Self>) -> AnyElement {
        let look = self.look;
        let cards: Vec<AnyElement> = self
            .over
            .scraps
            .scraps()
            .iter()
            .enumerate()
            .map(|(index, text)| {
                let (copy, note, gone) = (text.clone(), text.clone(), text.clone());

                rounded_px(div(), 10.)
                    .flex_shrink_0()
                    .p(px(10.))
                    .border_1()
                    .border_color(rgba(look.line2))
                    .bg(rgba(look.fill))
                    .child(
                        div()
                            .text_size(px(13.))
                            .line_height(px(19.))
                            .line_clamp(6)
                            .child(text.clone()),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .pt_2()
                            .child(
                                self.button(format!("scrap-copy-{index}"), "Copy", false)
                                    .h(px(25.))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        cx.write_to_clipboard(ClipboardItem::new_string(
                                            copy.clone(),
                                        ));
                                        this.say("Copied from the stash");
                                        cx.notify();
                                    })),
                            )
                            .child(
                                self.button(format!("scrap-note-{index}"), "To Note", false)
                                    .h(px(25.))
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.scrap_to_note(index, &note, window, cx);
                                    })),
                            )
                            .child(div().flex_1())
                            .child(
                                self.icon_button(
                                    format!("scrap-drop-{index}"),
                                    "icons/x.svg",
                                    "Delete",
                                    false,
                                )
                                .on_click(cx.listener(
                                    move |this, _, window, cx| {
                                        this.ask(
                                            super::Confirm::DropScrap(index, gone.clone()),
                                            window,
                                            cx,
                                        );
                                    },
                                )),
                            ),
                    )
                    .into_any_element()
            })
            .collect();
        let empty = cards.is_empty();

        corners(div(), self.round([0., 0., self.corner, 0.]))
            .occlude()
            .absolute()
            .top(px(46.))
            .right_0()
            .bottom_0()
            .w(px(300.))
            .flex()
            .flex_col()
            .bg(rgb(look.raise))
            .border_l_1()
            .border_color(rgba(look.line2))
            .shadow(look.shadow())
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .flex_shrink_0()
                    .h(px(46.))
                    .pl_4()
                    .pr(px(10.))
                    .border_b_1()
                    .border_color(rgba(look.line))
                    .text_size(px(13.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Stash")
                    .child(
                        self.icon_button("stash-close", "icons/x.svg", "Close   Alt+S", false)
                            .on_click(
                                cx.listener(|this, _, window, cx| this.toggle_stash(window, cx)),
                            ),
                    ),
            )
            .child(
                div()
                    .id("scraps")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .p_3()
                    .children(cards)
                    .when(empty, |this| {
                        this.child(self.dim("The stash is empty").p_4().text_center())
                    }),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .flex_shrink_0()
                    .p_3()
                    .border_t_1()
                    .border_color(rgba(look.line))
                    .child(self.boxed(self.over.scrap.clone()))
                    .child(
                        self.button("scrap-add", "Add", true)
                            .on_click(cx.listener(|this, _, _, cx| this.keep_scrap(cx))),
                    ),
            )
            .into_any_element()
    }

    // ---- The menu of `/` -------------------------------------------------------------------

    /// The text of a note changed: open, narrow or close the menu.
    pub(super) fn look_for_slash(&mut self, area: &Entity<TextArea>, cx: &mut Context<Self>) {
        let in_text = self.form.as_ref().is_some_and(|form| form.area() == area);
        let page = self.doc().is_some();
        // In code a slash is a slash, and a table has no blocks in it.
        let in_code = self.doc().is_some_and(|doc| {
            doc.spot(area.entity_id())
                .is_none_or(|(at, cell)| cell.is_some() || doc.pieces[at].kind.keeps_lines())
        });

        let line = area.read(cx).before_caret();

        self.over.slash = slash_word(line)
            .filter(|word| in_text && !in_code && !slash_rows(word, page).is_empty())
            // `10 /` divides.
            .filter(|word| !word.is_empty() || !self.is_dividing(&line[..line.len() - 1]))
            .map(|word| Slash {
                typed: word.len() + 1,
                query: word.to_owned(),
                picked: 0,
            });
    }

    pub(super) fn slash_key(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        let page = self.doc().is_some();
        let Some(slash) = self.over.slash.as_mut() else {
            return;
        };
        let count = slash_rows(&slash.query, page).len().max(1);

        match key {
            "up" => slash.picked = (slash.picked + count - 1) % count,
            "down" => slash.picked = (slash.picked + 1) % count,
            "enter" => {
                let picked = slash.picked;

                self.run_slash(picked, window, cx);
            }
            _ => self.over.slash = None,
        }

        if let Some(slash) = &self.over.slash {
            self.over.offers.scroll_to_item(slash.picked);
        }
    }

    fn run_slash(&mut self, picked: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(slash) = self.over.slash.take() else {
            return;
        };

        let page = self.doc().is_some();

        if let Some(row) = slash_rows(&slash.query, page).into_iter().nth(picked) {
            self.format(window, cx, |text, cx| text.remove_before(slash.typed, cx));

            match row {
                Offer::Do(_, _, act) => act(self, window, cx),
                Offer::Turn(_, _, kind) => self.turn(&kind, window, cx),
            }
        }

        cx.notify();
    }

    fn slash_menu(
        &self,
        slash: &Slash,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let look = self.look;
        let at = self.form.as_ref()?.area().read(cx).caret_point()? - self.origin();
        let rows: Vec<AnyElement> = slash_rows(&slash.query, self.doc().is_some())
            .into_iter()
            .enumerate()
            .map(|(index, row)| {
                let (name, icon) = row.name();

                rounded_px(div(), 6.)
                    .id(("slash", index))
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .gap_2()
                    .h(px(28.))
                    .px_2()
                    .cursor_pointer()
                    .text_size(px(13.))
                    .when(index == slash.picked, |this| this.bg(rgba(look.selected)))
                    .when(index != slash.picked, |this| {
                        this.hover(move |style| style.bg(rgba(look.fill)))
                    })
                    .child(self.icon(icon, 14., look.ink2))
                    .child(name)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.run_slash(index, window, cx);
                    }))
                    .into_any_element()
            })
            .collect();
        let size = self.room(window);
        let most = SLASH_HEIGHT.min(f32::from(size.height) - 16.);
        let height = px((rows.len() as f32 * 28. + 12.).min(most));
        // Above the line when there is no room under it.
        let top = if at.y + height + px(12.) > size.height {
            at.y - height - px(30.)
        } else {
            at.y + px(4.)
        };

        Some(
            self.raised(10.)
                .id("slash-menu")
                .occlude()
                .absolute()
                .left(at.x.min(size.width - px(210.)))
                .top(top.max(px(0.)))
                .w(px(200.))
                .max_h(px(most))
                .track_scroll(&self.over.offers)
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .p(px(5.))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .children(rows)
                .into_any_element(),
        )
    }

    // ---- Questions, messages, the cover ----------------------------------------------------

    /// The title over a question about deleting, and how much is inside what goes.
    fn what_goes(&self, confirm: &Confirm) -> Option<(String, Option<String>)> {
        let documents = |folder: &str| {
            let count = self
                .notes
                .all()
                .iter()
                .filter(|note| note.place != Place::Trash && note.is_in(folder))
                .count();

            match count {
                0 => None,
                1 => Some("1 document".to_owned()),
                count => Some(format!("{count} documents")),
            }
        };

        Some(match confirm {
            Confirm::TrashNote(id) => {
                let name = first_chars(self.notes.get(id)?.heading(), 60);

                (format!("Delete \u{201c}{name}\u{201d}?"), None)
            }
            Confirm::TrashItem(_) => ("Delete this entry?".to_owned(), None),
            Confirm::TrashFolder(folder) => {
                let name = folder.rsplit('/').next().unwrap_or(folder);

                (format!("Delete {name}?"), documents(folder))
            }
            Confirm::TrashMany(things) => (
                match things.len() {
                    1 => "Delete 1 item?".to_owned(),
                    count => format!("Delete {count} items?"),
                },
                None,
            ),
            Confirm::LetIn(name, token) => (super::browsers::let_in_question(name, token).0, None),
            _ => return None,
        })
    }

    fn question(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let confirm = self.confirm.as_ref()?;
        let (question, verb) = confirm.text();
        let (title, question) = question
            .split_once('\n')
            .map(|(title, about)| (title.to_owned(), about.to_owned()))
            .unwrap_or((String::new(), question));
        let about = self.what_goes(confirm);
        let title = about.as_ref().map_or(title, |(title, _)| title.clone());
        let question = match about.and_then(|(_, inside)| inside) {
            Some(inside) => format!(
                "This includes the {inside} inside. Deleted items will be moved to the Trash \
                 and permanently deleted after 7 days."
            ),
            None => question,
        };
        let yes = if confirm.is_loss() {
            self.delete_button("yes", verb)
        } else {
            self.button("yes", verb, true).h(px(32.)).px_4()
        };

        Some(
            self.raised(14.)
                .w(px(440.))
                .max_w_full()
                .p_6()
                .flex()
                .flex_col()
                .gap_5()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(10.))
                        .child(
                            div()
                                .text_size(px(18.))
                                .line_height(px(25.))
                                .font_weight(FontWeight::MEDIUM)
                                .child(title),
                        )
                        .child(
                            div()
                                .text_size(px(13.5))
                                .line_height(px(21.))
                                .text_color(rgb(self.look.ink2))
                                .child(question),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .justify_end()
                        .gap_2()
                        .child(
                            self.button("no", "Cancel", false)
                                .h(px(32.))
                                .px_4()
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.confirm = None;
                                    window.focus(&this.focus_handle, cx);
                                    cx.notify();
                                })),
                        )
                        .child(yes.on_click(
                            cx.listener(|this, _, window, cx| this.confirmed(window, cx)),
                        )),
                )
                .into_any_element(),
        )
    }

    /// `content` in the middle over a dimmed window; a click beside it closes it.
    fn modal(&self, content: AnyElement, high: bool, cx: &mut Context<Self>) -> AnyElement {
        rounded_px(div(), self.look.radius)
            .absolute()
            .inset_0()
            .occlude()
            .flex()
            .justify_center()
            .p_4()
            .map(|this| {
                if high {
                    this.items_start().pt(px(90.))
                } else {
                    this.items_center()
                }
            })
            .bg(rgba(0x00000077))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    if this.confirm.take().is_none()
                        && this.connect.take().is_none()
                        && this.moving.take().is_none()
                        && !this.close_row()
                    {
                        this.over.close();
                    }

                    window.focus(&this.focus_handle, cx);
                    cx.notify();
                }),
            )
            .child(
                div()
                    .max_w_full()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(content),
            )
            .into_any_element()
    }

    fn toast_pill(&self) -> Option<AnyElement> {
        let look = self.look;
        let toast = self.toast.as_ref()?;
        let (back, ink) = if toast.error {
            (look.bad, if look.dark { 0x0b0d11 } else { 0xffffff })
        } else {
            (look.ink, look.canvas)
        };

        Some(
            div()
                .absolute()
                .left_0()
                .right_0()
                .bottom(px(52.))
                .px_6()
                .flex()
                .justify_center()
                .child(
                    rounded_px(div(), 10.)
                        .max_w(px(560.))
                        .px(px(14.))
                        .py(px(8.))
                        .bg(rgb(back))
                        .text_color(rgb(ink))
                        .text_size(px(13.))
                        .font_weight(FontWeight::MEDIUM)
                        .shadow(look.shadow())
                        .child(toast.text.clone()),
                )
                .into_any_element(),
        )
    }

    /// Everything that is open above the window, the topmost last.
    pub(super) fn overlays(&self, window: &Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut layers = Vec::new();

        if self.over.stash {
            layers.push(self.stash_drawer(cx));
        }

        if let Some(slash) = &self.over.slash {
            layers.extend(self.slash_menu(slash, window, cx));
        }

        layers.extend(self.words_bar(window, cx));
        layers.extend(self.cells_bar(cx));
        layers.extend(self.page_context(cx));
        layers.extend(self.text_context_menu(cx));
        layers.extend(self.picture_bar(cx));

        if self.menu && (!self.focus || self.in_gallery()) {
            let right = if self.in_gallery() {
                f32::from(self.room(window).width) - 10.
            } else {
                self.list_left() + self.list_px()
            };

            layers.push(self.new_menu(right, cx));
        }

        let dialog = self.over.dialog.map(|dialog| match dialog {
            Dialog::Palette => self.palette(cx),
            Dialog::Graph => self.graph(cx),
            Dialog::Generator => self.generator(window.is_window_active(), cx),
            Dialog::Keys => self.keys(cx),
            Dialog::History => self.history_dialog(cx),
            Dialog::Import => self.import_dialog(cx),
            Dialog::Info => self.info_dialog(cx),
        });

        if let Some(dialog) = dialog {
            let high = self.over.dialog == Some(Dialog::Palette);

            layers.push(self.modal(dialog, high, cx));
        }

        if let Some(row) = self.row_window(cx) {
            layers.push(self.modal(row, false, cx));
        }

        layers.extend(self.picture_viewer(window, cx));

        if let Some(moving) = self.moving_dialog(window, cx) {
            layers.push(self.modal(moving, false, cx));
        }

        if let Some(connect) = self.connect_dialog(cx) {
            layers.push(self.modal(connect, false, cx));
        }

        if let Some(question) = self.question(cx) {
            layers.push(self.modal(question, false, cx));
        }

        layers.extend(self.toast_pill());
        layers
    }

    /// What is seen while everything is hidden.
    pub(super) fn cover_page(&self, radius: f32, cx: &mut Context<Self>) -> AnyElement {
        let look = self.look;
        let about = if vault_session::is_unlocked() {
            "An entry has unsaved changes, so the vault is still unlocked. Press any key to go on."
        } else if !vault_session::exists() {
            "Press any key to go on."
        } else {
            "The vault is locked. Press any key to go on."
        };

        rounded_px(div(), radius)
            .id("cover")
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_3()
            .bg(rgb(look.canvas))
            .child(
                div()
                    .text_size(px(18.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Session Paused"),
            )
            .child(self.dim(about))
            .child(self.button("resume", "Resume Aujar", true))
            .on_click(cx.listener(|this, _, window, cx| this.uncover(window, cx)))
            .into_any_element()
    }
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_slash_opens_the_menu_only_where_a_word_starts() {
        assert_eq!(slash_word("/"), Some(""));
        assert_eq!(slash_word("buy /he"), Some("he"));
        assert_eq!(slash_word("1/2"), None);
        assert_eq!(slash_word("https://a"), None);
        assert_eq!(slash_word("/home/sita"), None);
        assert_eq!(slash_word("/heading done"), None);
    }

    #[test]
    fn what_is_typed_after_a_slash_narrows_the_menu() {
        let names = |query, page| -> Vec<&str> {
            slash_rows(query, page)
                .iter()
                .map(|row| row.name().0)
                .collect()
        };

        assert_eq!(names("", false), SLASH.map(|(name, _, _)| name));
        assert_eq!(names("C", false), ["Code", "Checklist"]);
        assert_eq!(names("cal", true), ["Callout"]);
        assert_eq!(names("list", true).len(), 3);
        assert!(names("zzz", true).is_empty());
    }
}

// endregion: --- Tests
