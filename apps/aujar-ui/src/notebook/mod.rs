//! The Notes & Vault window (docs/design/notes-vault.html): a sidebar with the views, a list
//! with notes, passwords and private notes together, and the one that is open. This file has
//! the window, its keys, its top bar and sidebar; `look` the colors and buttons, `feed` the
//! list, `library` folders, versions and Markdown files, `find` find and replace, `notes` and
//! `pad` the open note and its drawing, `document` and `page` a note shown as a page,
//! `passwords` the vault, `overlays` what opens above everything, `when` the times.

mod board;
mod cards;
mod database;
mod demo;
mod document;
mod feed;
mod find;
mod folders;
mod home;
mod library;
mod look;
mod menus;
mod notes;
mod overlays;
mod pad;
mod page;
mod passwords;
mod remarks;
mod tabs;
mod viewer;
mod when;

use crate::{
    support::{time::now_secs, vault_session},
    text_area::{TextArea, TextAreaEvent},
    theme::{rounded_px, ui_font},
};
use aujar_config::{Settings, Theme};
use aujar_vault::notes::{NoteKind, Notes, Place};
use gpui::{
    AnyElement, App, Bounds, Context, CursorStyle, Entity, FocusHandle, Focusable, FontWeight,
    KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, Pixels, ResizeEdge, ScrollHandle,
    SharedString, TitlebarOptions, Window, WindowBounds, WindowDecorations, WindowHandle,
    WindowOptions, div, fill, point, prelude::*, px, rgb, rgba, size,
};
use look::{Look, corners};
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

const SIDEBAR: f32 = 220.;
/// The list's width: at first, and as far as it can be dragged.
const LIST: f32 = 310.;
const LIST_WIDTHS: std::ops::RangeInclusive<f32> = 240. ..=500.;
/// Narrower than this, the sidebar makes room for the rest.
const ROOM_FOR_SIDEBAR: f32 = 860.;

/// What the window is opened on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    Notes,
    Note(String),
    Vault,
    VaultItem(String),
}

/// A view in the sidebar.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Page {
    All,
    Pinned,
    Notes,
    Logins,
    Secure,
    Audit,
    Reminders,
    Archive,
    Folder(String),
    Label(String),
    Trash,
}

impl Page {
    /// Shows only what is in the vault.
    fn is_vault(&self) -> bool {
        matches!(self, Self::Logins | Self::Secure | Self::Audit)
    }

    fn title(&self) -> String {
        match self {
            Self::All => "All Items",
            Self::Pinned => "Pinned",
            Self::Notes => "Quick Notes",
            Self::Logins => "Logins & Vault",
            Self::Secure => "Secure Notes",
            Self::Audit => "Security Audit",
            Self::Reminders => "Reminders",
            Self::Archive => "Archive",
            Self::Trash => "Trash",
            Self::Label(label) => return label.clone(),
            Self::Folder(folder) if folder.is_empty() => "Home",
            Self::Folder(folder) => {
                return folder.rsplit('/').next().unwrap_or(folder).to_owned();
            }
        }
        .to_owned()
    }

    fn icon(&self) -> &'static str {
        match self {
            Self::All => "icons/inbox.svg",
            Self::Pinned => "icons/pin.svg",
            Self::Notes => "icons/note.svg",
            Self::Logins => "icons/key.svg",
            Self::Secure => "icons/shield.svg",
            Self::Audit => "icons/alert.svg",
            Self::Reminders => "icons/clock.svg",
            Self::Archive => "icons/archive.svg",
            Self::Trash => "icons/trash.svg",
            Self::Folder(folder) if folder.is_empty() => "icons/home.svg",
            Self::Folder(_) => "icons/folder.svg",
            Self::Label(_) => "icons/tag.svg",
        }
    }
}

const VIEWS: [Page; 10] = [
    Page::Folder(String::new()),
    Page::All,
    Page::Pinned,
    Page::Notes,
    Page::Logins,
    Page::Secure,
    Page::Audit,
    Page::Reminders,
    Page::Archive,
    Page::Trash,
];

/// Something that asks first.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Confirm {
    TrashNote(String),
    DeleteNote(String),
    EmptyTrash,
    NoteToVault(String),
    TrashItem(String),
    DeleteItem(String),
    DiscardItem,
    ExportCsv,
    DeleteCsv(PathBuf),
    CloseWithKey,
    DropScrap(usize, String),
    DropFolder(String),
    TrashFolder(String),
    /// Of the open database.
    DropRow(u32),
    DropField(u32),
    DropView(usize),
    DropChoice(u32, String),
    /// A comment of a note: its id, and where it is among them.
    DropRemark(String, usize),
    TrashMany(Vec<cards::Thing>),
    /// Copy every note into this folder, from now on.
    Mirror(PathBuf),
}

impl Confirm {
    /// The question and the button's label.
    fn text(&self) -> (String, &'static str) {
        let (question, verb) = match self {
            Self::TrashNote(_) => (
                "Move this note to the Trash? It can be restored for 7 days.",
                "Move to Trash",
            ),
            Self::TrashItem(_) => (
                "Move this entry to the Trash? It can be restored for 7 days.",
                "Move to Trash",
            ),
            Self::DeleteNote(_) => ("Delete this note for good?", "Delete"),
            Self::EmptyTrash => (
                "Delete everything in the Trash for good? While the vault is locked, its \
                 entries stay.",
                "Empty Trash",
            ),
            Self::NoteToVault(_) => (
                "Move this note to the vault? Its text is encrypted there; its color, drawing \
                 and reminder are not kept.",
                "Move to Vault",
            ),
            Self::DeleteItem(_) => (
                "Delete this entry from the vault for good? It cannot be brought back.",
                "Delete",
            ),
            Self::DiscardItem => (
                "Close without saving? What you changed here is lost.",
                "Discard",
            ),
            Self::ExportCsv => (
                "Export every password to a file that is NOT encrypted? Anyone who opens it \
                 can read them.",
                "Export",
            ),
            Self::DropScrap(..) => ("Delete this from the stash?", "Delete"),
            Self::DeleteCsv(path) => {
                return (
                    format!(
                        "The passwords are imported. {} still has them, not encrypted. Delete \
                         that file for good?",
                        path.display()
                    ),
                    "Delete the file",
                );
            }
            Self::DropFolder(folder) => {
                return (
                    format!(
                        "Remove the folder \u{201c}{folder}\u{201d}? Its notes are kept, outside of it."
                    ),
                    "Remove",
                );
            }
            Self::TrashFolder(folder) => {
                return (
                    format!(
                        "Delete the folder \u{201c}{folder}\u{201d} with everything in it? Its notes go to \
                         the Trash and can be restored for 7 days."
                    ),
                    "Move to Trash",
                );
            }
            Self::DropRow(_) => ("Delete this row? Ctrl+Z brings it back.", "Delete"),
            Self::DropField(_) => (
                "Delete this field and what every row has in it? Ctrl+Z brings it back.",
                "Delete",
            ),
            Self::DropView(_) => (
                "Delete this view? Its rows stay. Ctrl+Z brings it back.",
                "Delete",
            ),
            Self::DropChoice(_, name) => {
                return (
                    format!(
                        "Remove the choice \u{201c}{name}\u{201d}, also from the rows that have it?"
                    ),
                    "Remove",
                );
            }
            Self::DropRemark(..) => ("Delete this comment for good?", "Delete"),
            Self::TrashMany(things) => {
                return (
                    format!(
                        "Move {} to the Trash, folders with everything in them? Notes can be \
                         restored for 7 days.",
                        match things.len() {
                            1 => "1 item".to_owned(),
                            count => format!("{count} items"),
                        }
                    ),
                    "Move to Trash",
                );
            }
            Self::Mirror(folder) => {
                return (
                    format!(
                        "Keep a copy of every note and its pictures in {}? The copy is NOT \
                         encrypted: whoever can open that folder, or the cloud it goes to, can \
                         read it. What is in the vault is not copied.",
                        folder.join(aujar_vault::notes::mirror::NAME).display()
                    ),
                    "Keep a Copy",
                );
            }
            Self::CloseWithKey => (
                "Close without writing down the recovery key? It is never shown again.",
                "Close",
            ),
        };

        (question.to_owned(), verb)
    }
}

/// What the mouse is dragging.
#[derive(Debug, Clone, Copy)]
enum Grab {
    List {
        from: Pixels,
        width: f32,
    },
    Column {
        field: u32,
        from: Pixels,
        width: f32,
    },
    Pad {
        from: Pixels,
        height: f32,
    },
}

struct Toast {
    text: String,
    error: bool,
    until: Instant,
}

pub struct Notebook {
    pub focus_handle: FocusHandle,
    settings: Settings,
    theme: Theme,
    look: Look,
    /// The window's corners: none while it is maximized.
    corner: f32,
    page: Page,
    tabs: Vec<tabs::Tab>,
    /// The one shown.
    tab: usize,
    /// The menu open on Home.
    pop: Option<cards::Popup>,
    search: Entity<TextArea>,
    notes: Notes,
    form: Option<notes::NoteForm>,
    /// How many rows or cards are drawn.
    shown: usize,
    vault: passwords::VaultUi,
    confirm: Option<Confirm>,
    toast: Option<Toast>,
    /// Folders with all the room, as in `home`, not as a list.
    gallery: bool,
    /// Cards instead of rows.
    grid: bool,
    sidebar: bool,
    /// Only the open note.
    focus: bool,
    labels_open: bool,
    folders_open: bool,
    /// The folder shown is being renamed.
    folder_edit: Option<library::FolderEdit>,
    history: library::History,
    /// Obsidian's libraries on this computer, once Import was opened.
    vaults: Vec<PathBuf>,
    sort: feed::Sort,
    /// Keep the line being written in the middle.
    typewriter: bool,
    note_scroll: ScrollHandle,
    list_width: f32,
    grab: Option<Grab>,
    /// The menu under New.
    menu: bool,
    over: overlays::Overlays,
    /// Everything is covered.
    covered: bool,
    view: menus::View,
    /// Where the menu beside the note's menu is.
    beside: menus::Beside,
    /// How high a menu can be.
    tall: f32,
    /// Something was changed in a locked note, and is to be put back.
    untouched: bool,
    viewer: Option<viewer::Viewer>,
    /// How large the pictures in pages are, read once: a file here never changes.
    shapes: viewer::Shapes,
    remarks: Option<remarks::Remarks>,
    /// Things on Home are picked, not opened.
    manage: Option<Vec<cards::Thing>>,
    /// The files of the folder shown, instead of its cards.
    shelf: Option<Vec<folders::Kept>>,
    sync: folders::Sync,
}

impl Focusable for Notebook {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Notebook {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let settings = Settings::load_or_default();
        let theme = settings.appearance.theme;
        let look = Look::new(&settings, theme);
        let line = |placeholder: &'static str, size: f32, cx: &mut Context<Self>| {
            let style = look.text_style(size, FontWeight::NORMAL, cx);
            let area = cx.new(|cx| {
                TextArea::new("", style, cx)
                    .editable(true)
                    .single_line()
                    .placeholder(placeholder)
            });

            cx.subscribe_in(&area, window, Self::on_field).detach();
            area
        };
        let search = line("Filter list\u{2026}", 13., cx);
        let over = overlays::Overlays::new(
            line("Type a command or search\u{2026}", 14., cx),
            line("Quick scratch note\u{2026}", 13., cx),
        );
        let vault = passwords::VaultUi::new(look, window, cx);
        let mut this = Self {
            focus_handle: cx.focus_handle(),
            settings,
            theme,
            look,
            corner: 0.,
            page: Page::All,
            tabs: vec![tabs::Tab::new(Page::All)],
            tab: 0,
            pop: None,
            search,
            notes: Notes::default(),
            form: None,
            shown: feed::ROWS,
            vault,
            confirm: None,
            toast: None,
            gallery: true,
            grid: false,
            sidebar: true,
            focus: false,
            labels_open: true,
            folders_open: true,
            folder_edit: None,
            history: library::History::default(),
            vaults: Vec::new(),
            sort: feed::Sort::default(),
            typewriter: false,
            note_scroll: ScrollHandle::new(),
            list_width: LIST,
            grab: None,
            menu: false,
            over,
            covered: false,
            view: menus::View::default(),
            beside: menus::Beside::default(),
            tall: 420.,
            untouched: false,
            viewer: None,
            shapes: viewer::Shapes::default(),
            remarks: None,
            manage: None,
            shelf: None,
            sync: folders::Sync::default(),
        };

        match Notes::open(&aujar_vault::notes_path()) {
            Ok(mut notes) => {
                let swept = notes.sweep(now_secs());

                this.notes = notes;
                this.report(swept.map_err(|error| error.to_string()));
            }
            Err(error) => this.fail(format!("Your notes could not be read: {error}")),
        }

        // Closing the window saves what the last pause in typing has not.
        cx.on_release(|this, cx| {
            this.close_note(cx);
        })
        .detach();
        // Secrets are hidden while another window is used.
        cx.observe_window_activation(window, |this, window, cx| {
            this.veil(window.is_window_active(), cx);
            cx.notify();
        })
        .detach();

        cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;

                if this
                    .update_in(cx, |this, window, cx| this.tick(window, cx))
                    .is_err()
                {
                    return;
                }
            }
        })
        .detach();

        this
    }

    /// Once a second: notes changed elsewhere, the one-time code, the vault locking itself.
    fn tick(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let changed = match self.notes.refresh() {
            Ok(changed) => changed,
            Err(error) => {
                self.fail(format!("Your notes could not be read: {error}"));
                true
            }
        };

        if changed {
            self.take_in(window, cx);

            if self.shelf.is_some() {
                self.fill_shelf();
            }
        }

        self.sync_tick(cx);

        let faded = self
            .toast
            .as_ref()
            .is_some_and(|toast| toast.until <= Instant::now());

        if faded {
            self.toast = None;
        }

        if self.vault_tick() || changed || faded {
            cx.notify();
        }
    }

    pub fn show(&mut self, target: Target, window: &mut Window, cx: &mut Context<Self>) {
        match target {
            Target::Notes => self.go(Page::Folder(String::new()), window, cx),
            Target::Note(id) => {
                self.go(Page::All, window, cx);
                self.open_note(&id, window, cx);
            }
            Target::Vault => self.go(Page::Logins, window, cx),
            Target::VaultItem(id) => {
                self.go(Page::Logins, window, cx);
                self.open_item(&id, window, cx);
            }
        }

        window.activate_window();
        cx.notify();
    }

    /// Whether what is open can be closed; asks when that would lose something.
    fn may_leave(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.vault_form_changed(cx) {
            self.ask(Confirm::DiscardItem, window, cx);
            false
        } else if self.vault.shows_recovery_key() {
            self.fail("Write down the recovery key first");
            cx.notify();
            false
        } else {
            self.keep_words(cx);
            self.close_note(cx)
        }
    }

    /// Close what is open: a note is saved, an entry not. Ask [`Notebook::may_leave`] first.
    fn put_away(&mut self) {
        self.viewer = None;
        self.remarks = None;
        self.form = None;
        self.vault.form = None;
        self.vault.select(None);
        self.vault.stop_asking();
    }

    /// Switch view. What is open stays open, unless a folder takes its place.
    fn go(&mut self, page: Page, window: &mut Window, cx: &mut Context<Self>) {
        self.menu = false;
        self.pop = None;

        if self.gallery
            && matches!(page, Page::Folder(_))
            && (self.form.is_some() || self.vault.is_shown())
        {
            if !self.may_leave(window, cx) {
                return;
            }

            self.put_away();
        }

        self.shown = feed::ROWS;
        self.manage = None;
        self.shelf = None;

        if self.page != page {
            self.folder_edit = None;
            self.search.update(cx, |search, cx| search.set_text("", cx));
        }

        // A vault view with a locked vault asks for the password beside it.
        if page.is_vault() && !vault_session::is_unlocked() && self.may_leave(window, cx) {
            self.put_away();
            self.vault.ask_to_unlock();
        }

        self.page = page;

        let focus = if self.vault.is_asking() {
            self.vault.first_field(cx)
        } else {
            self.focus_handle.clone()
        };

        window.focus(&focus, cx);
        cx.notify();
    }

    fn say(&mut self, message: impl Into<String>) {
        self.toast = Some(Toast {
            text: message.into(),
            error: false,
            until: Instant::now() + Duration::from_millis(2_600),
        });
    }

    fn fail(&mut self, message: impl Into<String>) {
        self.toast = Some(Toast {
            text: message.into(),
            error: true,
            until: Instant::now() + Duration::from_secs(7),
        });
    }

    /// Show an error; `true` when there was none.
    fn report<T>(&mut self, result: Result<T, String>) -> bool {
        match result {
            Ok(_) => true,
            Err(error) => {
                self.fail(error);
                false
            }
        }
    }

    /// Ask where to save `name`, make its bytes off the UI thread and write them.
    fn save_as(
        &mut self,
        name: String,
        make: impl FnOnce() -> Result<Vec<u8>, String> + Send + 'static,
        cx: &mut Context<Self>,
    ) {
        let directory = aujar_config::platform::home_dir().unwrap_or_else(std::env::temp_dir);
        let chosen = cx.prompt_for_new_path(&directory, Some(&name));

        cx.spawn(async move |this, cx| {
            let path = match chosen.await {
                Ok(Ok(Some(path))) => Some(path),
                Ok(Ok(None)) => return,
                _ => None,
            };
            let saved = match path {
                Some(path) => {
                    cx.background_executor()
                        .spawn(async move {
                            std::fs::write(&path, make()?).map_err(|error| error.to_string())?;
                            Ok(path)
                        })
                        .await
                }
                None => Err("No file dialog on this desktop".to_owned()),
            };
            let _ = this.update(cx, |this, cx| {
                match saved {
                    Ok(path) => this.say(format!("Saved {}", path.display())),
                    Err(error) => this.fail(format!("Not exported: {error}")),
                }

                cx.notify();
            });
        })
        .detach();
    }

    /// Light or dark, for this window only: Settings has the one for all of Aujar.
    fn switch_theme(&mut self, cx: &mut Context<Self>) {
        self.theme = match self.theme {
            Theme::Dark => Theme::Light,
            Theme::Light => Theme::Dark,
        };
        self.look = Look::new(&self.settings, self.theme);

        let mut fields = vec![self.search.clone()];

        fields.extend(self.over.fields());
        fields.extend(self.vault.all_fields());
        fields.extend(self.remarks.iter().map(|remarks| remarks.field.clone()));
        fields.extend(self.form.iter().flat_map(notes::NoteForm::fields));

        let style = self.look.text_style(13., FontWeight::NORMAL, cx);

        for field in fields {
            field.update(cx, |field, cx| {
                field.recolor(&style, self.look.rich_ink(), cx);
            });
        }

        cx.notify();
    }

    // ---- Text fields -----------------------------------------------------------------------

    fn field(
        &self,
        text: &str,
        placeholder: &'static str,
        multiline: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<TextArea> {
        self.field_sized(
            text,
            placeholder,
            multiline,
            (13., FontWeight::NORMAL),
            window,
            cx,
        )
    }

    /// A field; one with several lines shows its Markdown.
    fn field_sized(
        &self,
        text: &str,
        placeholder: &'static str,
        multiline: bool,
        (size, weight): (f32, FontWeight),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<TextArea> {
        let look = self.look;
        let style = look.text_style(size, weight, cx);
        let area = cx.new(|cx| {
            let area = TextArea::new(text, style, cx)
                .editable(true)
                .placeholder(placeholder);

            if multiline {
                area.rich(look.rich_ink())
            } else {
                area.single_line()
            }
        });

        cx.subscribe_in(&area, window, Self::on_field).detach();
        area
    }

    fn on_field(
        &mut self,
        area: &Entity<TextArea>,
        event: &TextAreaEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        vault_session::touch();

        let on_drawing = self
            .form
            .as_ref()
            .and_then(|form| form.pad.as_ref())
            .is_some_and(|pad| pad.is_typing_in(area));

        if self.is_remark(area) {
            match event {
                TextAreaEvent::Submit => self.add_remark(cx),
                TextAreaEvent::Escape => self.escape(window, cx),
                _ => cx.notify(),
            }

            return;
        }

        if self.doc_event(area, event, window, cx)
            || self.db_event(area, event, window, cx)
            || self.board_event(area, event, window, cx)
        {
            return;
        }

        match event {
            TextAreaEvent::Changed if *area == self.search => {
                self.shown = feed::ROWS;
                cx.notify();
            }
            TextAreaEvent::Changed if *area == self.over.command => {
                self.over.picked = 0;
                cx.notify();
            }
            TextAreaEvent::Changed if *area == self.over.scrap || on_drawing => cx.notify(),
            TextAreaEvent::Changed if self.is_folder_name(area) => cx.notify(),
            TextAreaEvent::Changed if self.is_finding(area) => {
                self.look_again(true, cx);
            }
            TextAreaEvent::Changed => {
                if self.form.is_some() {
                    self.look_for_slash(area, cx);
                    self.note_changed(cx);
                    self.look_again(false, cx);
                    self.center_caret(window, cx);
                }

                cx.notify();
            }
            TextAreaEvent::Submit if on_drawing => {
                self.keep_words(cx);
                window.focus(&self.focus_handle, cx);
            }
            TextAreaEvent::Submit if self.confirm.is_some() => self.confirmed(window, cx),
            TextAreaEvent::Submit if *area == self.search => self.open_first(window, cx),
            TextAreaEvent::Submit if *area == self.over.command => self.run_picked(window, cx),
            TextAreaEvent::Submit if *area == self.over.scrap => self.keep_scrap(cx),
            TextAreaEvent::Submit if self.is_folder_name(area) => self.rename_folder(window, cx),
            TextAreaEvent::Submit if self.is_finding(area) => self.find_submit(area, cx),
            TextAreaEvent::Submit if self.form.is_some() => self.note_submit(area, window, cx),
            TextAreaEvent::Submit => self.vault_submit(window, cx),
            TextAreaEvent::Escape => self.escape(window, cx),
            TextAreaEvent::Step { back } if *area == self.over.command => {
                self.step_picked(*back, cx);
            }
            TextAreaEvent::Step { back } if self.is_finding(area) => self.step_match(*back, cx),
            TextAreaEvent::Link(title) => self.follow(&title.clone(), window, cx),
            TextAreaEvent::Url(address) => self.open_address(&address.clone(), cx),
            _ => {}
        }
    }

    fn is_folder_name(&self, area: &Entity<TextArea>) -> bool {
        self.folder_edit
            .as_ref()
            .is_some_and(|edit| edit.name == *area)
    }

    fn is_finding(&self, area: &Entity<TextArea>) -> bool {
        self.form
            .as_ref()
            .and_then(|form| form.find.as_ref())
            .is_some_and(|find| find.has(area))
    }

    /// Enter in the field to find goes on; in the other one it replaces.
    fn find_submit(&mut self, area: &Entity<TextArea>, cx: &mut Context<Self>) {
        let replaces = self
            .form
            .as_ref()
            .and_then(|form| form.find.as_ref())
            .is_some_and(|find| find.with == *area);

        if replaces {
            self.replace_match(cx);
        } else {
            self.step_match(false, cx);
        }
    }

    // ---- Keys ------------------------------------------------------------------------------

    /// The fields Tab goes through.
    fn fields(&self) -> Vec<Entity<TextArea>> {
        if let Some(fields) = self.vault.fields() {
            fields
        } else if let Some(form) = &self.form {
            form.fields()
        } else {
            vec![self.search.clone()]
        }
    }

    /// Shortcuts, before the text field with the focus sees the key.
    fn on_shortcut(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        let modifiers = &event.keystroke.modifiers;
        let command = modifiers.control || modifiers.platform;

        vault_session::touch();

        if self.covered {
            self.uncover(window, cx);
            cx.stop_propagation();
            return;
        }

        if self.confirm.is_none() && self.viewer_key(event, window, cx) {
            cx.stop_propagation();
            return;
        }

        let done = match key {
            "escape" if modifiers.shift => {
                self.cover(window, cx);
                true
            }
            "up" | "down" | "enter" | "escape" if self.over.slash.is_some() => {
                self.slash_key(key, window, cx);
                true
            }
            _ if self.confirm.is_none()
                && (self.doc_key(event, window, cx)
                    || self.db_key(event, window, cx)
                    || self.board_key(event, window, cx)) =>
            {
                true
            }
            _ if self.confirm.is_none() && self.view_key(event, window, cx) => true,
            "k" if command => {
                self.open_palette(window, cx);
                true
            }
            "\\" if command => {
                self.sidebar = !self.sidebar;
                true
            }
            "/" if command => {
                self.over.toggle(overlays::Dialog::Keys);
                true
            }
            "l" if command => {
                self.lock_vault(window, cx);
                true
            }
            "n" if command => {
                self.create(modifiers.shift, window, cx);
                true
            }
            "s" if command => {
                self.save_now(cx);
                true
            }
            "h" if command && self.form.is_some() => {
                self.toggle_find(window, cx);
                true
            }
            // In a note it finds there; without one, in the list.
            "f" if command => {
                if self.form.as_ref().is_some_and(notes::NoteForm::writes) {
                    self.toggle_find(window, cx);
                } else {
                    self.start_filter(window, cx);
                }

                true
            }
            "w" if command => {
                if !self.close_tab(self.tab, window, cx) {
                    self.close_window(window, cx);
                }

                true
            }
            "t" if command => {
                self.new_tab(Page::Folder(String::new()), None, window, cx);
                true
            }
            "tab" if modifiers.control => {
                self.step_tab(modifiers.shift, window, cx);
                true
            }
            "s" if modifiers.alt => {
                self.toggle_stash(window, cx);
                true
            }
            _ => false,
        };

        if done {
            cx.stop_propagation();
            cx.notify();
        }
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event.keystroke.key.as_str() {
            "tab" => {
                let fields = self.fields();
                let at = fields
                    .iter()
                    .position(|field| field.focus_handle(cx).is_focused(window));
                let next = match (at, event.keystroke.modifiers.shift) {
                    (None, _) => 0,
                    (Some(at), false) => (at + 1) % fields.len(),
                    (Some(at), true) => (at + fields.len() - 1) % fields.len(),
                };

                if let Some(field) = fields.get(next) {
                    window.focus(&field.focus_handle(cx), cx);
                }
            }
            "escape" => self.escape(window, cx),
            "enter" if self.confirm.is_some() => self.confirmed(window, cx),
            "z" | "y" if self.over_drawing(event) => {
                let again = event.keystroke.key == "y" || event.keystroke.modifiers.shift;

                self.pad_step(again, cx);
            }
            _ => return,
        }

        cx.stop_propagation();
        cx.notify();
    }

    /// Ctrl+Z with the pad open and no text field focused.
    fn over_drawing(&self, event: &KeyDownEvent) -> bool {
        let modifiers = &event.keystroke.modifiers;

        (modifiers.control || modifiers.platform)
            && self.form.as_ref().is_some_and(|form| form.pad.is_some())
    }

    /// Esc closes one thing: the question, what is above, what is open, the search, the folder,
    /// the window.
    fn escape(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let closed = self.confirm.take().is_some()
            || std::mem::take(&mut self.menu)
            || self.over.close()
            || self.close_popups()
            || self.db_mut().is_some_and(database::Db::close)
            || self.keep_board_text(window, cx)
            || self.drop_words()
            || self.folder_edit.take().is_some()
            || self.remarks.take().is_some()
            || self.manage.take().is_some()
            || std::mem::take(&mut self.focus)
            || (self.form.is_none() && self.shelf.take().is_some());

        if closed {
            window.focus(&self.focus_handle, cx);
        } else if self.close_find(window, cx) {
            // Back in the text.
        } else if self.vault_escape(window, cx) {
            // Closed there, or asked.
        } else if self.form.is_some() {
            if self.may_leave(window, cx) {
                self.put_away();
                window.focus(&self.focus_handle, cx);
            }
        } else if !self.search.read(cx).text().is_empty() {
            self.search.update(cx, |search, cx| search.set_text("", cx));
        } else if let Some(around) = self.folder_around() {
            self.go(around, window, cx);
        } else {
            self.close_window(window, cx);
        }

        cx.notify();
    }

    fn close_window(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.vault.shows_recovery_key() {
            self.ask(Confirm::CloseWithKey, window, cx);
        } else if self.may_leave(window, cx) {
            window.remove_window();
        }
    }

    /// Ctrl+F: the filter is in the sidebar.
    fn start_filter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.sidebar = true;
        self.focus = false;
        window.focus(&self.search.focus_handle(cx), cx);
        cx.notify();
    }

    /// Ctrl+S: save now what is open.
    fn save_now(&mut self, cx: &mut Context<Self>) {
        if self.vault.form.is_some() {
            self.save_item(cx);
        } else if self.form.is_some() {
            self.save_note(cx);
            self.say("Saved");
        }
    }

    /// A new note, or a new password.
    fn create(&mut self, login: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.menu = false;

        if login {
            self.new_item(aujar_vault::Kind::Login, window, cx);
        } else {
            self.new_note(NoteKind::Markdown, window, cx);
        }

        cx.notify();
    }

    fn lock_vault(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !vault_session::is_unlocked() {
            self.start_unlocking(window, cx);
        } else if self.may_leave(window, cx) {
            vault_session::lock();
            self.vault_tick();
            self.say("Vault locked");
        }

        cx.notify();
    }

    /// Hide everything at once, and lock the vault. An entry with unsaved changes stays (under
    /// the cover) rather than being lost.
    fn cover(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.covered = true;
        self.over.close();
        self.save_note(cx);

        if !self.vault_form_changed(cx) && !self.vault.shows_recovery_key() {
            vault_session::lock();
            self.vault_tick();
        }

        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    fn uncover(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.covered = false;
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    fn ask(&mut self, confirm: Confirm, window: &mut Window, cx: &mut Context<Self>) {
        self.confirm = Some(confirm);
        // Enter and Esc answer the question, not the field that had the focus.
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    fn confirmed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(confirm) = self.confirm.take() else {
            return;
        };
        let text = |error: std::io::Error| error.to_string();

        match confirm {
            Confirm::TrashNote(id) => {
                if self.close_note(cx) {
                    let moved = self.notes.move_to(&id, Place::Trash, now_secs());

                    if self.report(moved.map_err(text)) {
                        self.say("Moved to the Trash");
                    }
                }
            }
            Confirm::DeleteNote(id) => {
                self.form = None;

                let removed = self.notes.remove(&id);

                self.report(removed.map_err(text));
            }
            Confirm::EmptyTrash => {
                self.put_away();

                let emptied = self.notes.empty_trash();

                if self.report(emptied.map_err(text)) && vault_session::is_unlocked() {
                    let emptied = vault_session::change(|vault| vault.empty_trash(None));

                    self.report(emptied);
                }
            }
            Confirm::NoteToVault(id) => self.note_to_vault(&id, cx),
            Confirm::TrashItem(id) => {
                self.vault.form = None;
                self.vault.select(None);

                let moved = vault_session::change(|vault| vault.set_trashed(&id, Some(now_secs())));

                if self.report(moved) {
                    self.say("Moved to the Trash");
                }
            }
            Confirm::DeleteItem(id) => {
                self.vault.form = None;
                self.vault.select(None);

                let removed = vault_session::change(|vault| vault.remove(&id));

                self.report(removed);
            }
            Confirm::DiscardItem => self.vault.form = None,
            Confirm::ExportCsv => self.export_csv(cx),
            Confirm::DeleteCsv(path) => {
                let deleted = std::fs::remove_file(&path);

                if self.report(deleted.map_err(text)) {
                    self.say("The CSV file is deleted");
                }
            }
            Confirm::DropScrap(index, text) => self.drop_scrap(index, &text),
            Confirm::DropFolder(folder) => {
                let around = folder.rsplit_once('/').map_or("", |(around, _)| around);

                self.move_folder(&folder, around, window, cx);
            }
            Confirm::TrashFolder(folder) => self.trash_folder(&folder),
            Confirm::DropRow(row) => self.drop_row(row, window, cx),
            Confirm::DropField(field) => self.drop_field(field, window, cx),
            Confirm::DropView(view) => self.drop_view(view, window, cx),
            Confirm::DropChoice(field, name) => self.drop_choice(field, &name, window, cx),
            Confirm::DropRemark(id, at) => self.drop_remark(&id, at, cx),
            Confirm::TrashMany(things) => self.trash_many(&things, cx),
            Confirm::Mirror(folder) => self.start_sync(folder, cx),
            Confirm::CloseWithKey => window.remove_window(),
        }

        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    // ---- The window ------------------------------------------------------------------------

    fn topbar(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let look = self.look;
        let active = window.is_window_active();
        let light = |id: &'static str, color: u32| {
            div()
                .id(id)
                .size(px(11.))
                .rounded_full()
                .cursor_pointer()
                .bg(if active { rgb(color) } else { rgba(look.line2) })
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        };
        let lights = self.settings.appearance.traffic_lights;

        corners(div(), [self.corner, self.corner, 0., 0.])
            .flex()
            .items_center()
            .gap(px(4.))
            .flex_shrink_0()
            .h(px(46.))
            .pl_4()
            .pr_3()
            .bg(rgba(look.side))
            .border_b_1()
            .border_color(rgba(look.line))
            .on_mouse_down(MouseButton::Left, |event: &MouseDownEvent, window, _| {
                if event.click_count == 2 {
                    window.zoom_window();
                } else {
                    window.start_window_move();
                }
            })
            .when(lights, |this| {
                this.child(
                    div()
                        .flex()
                        .gap(px(7.))
                        .mr_2()
                        .child(light("light-close", 0xff5f57).on_click(
                            cx.listener(|this, _, window, cx| this.close_window(window, cx)),
                        ))
                        .child(
                            light("light-min", 0xfebc2e)
                                .on_click(|_, window, _| window.minimize_window()),
                        )
                        .child(
                            light("light-zoom", 0x28c840)
                                .on_click(|_, window, _| window.zoom_window()),
                        ),
                )
            })
            .child(
                self.icon_button(
                    "sidebar-toggle",
                    "icons/sidebar.svg",
                    "Sidebar   Ctrl+\\",
                    false,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.sidebar = !this.sidebar;
                    cx.notify();
                })),
            )
            .child(self.tab_bar(cx))
            .child(
                self.icon_button(
                    "palette-open",
                    "icons/search.svg",
                    "Search everything, or run a command   Ctrl+K",
                    false,
                )
                .on_click(cx.listener(|this, _, window, cx| this.open_palette(window, cx))),
            )
            .children(self.topbar_actions(cx))
            .when(!lights, |this| {
                this.child(
                    self.icon_button("close", "icons/x.svg", "Close", false)
                        .on_click(cx.listener(|this, _, window, cx| this.close_window(window, cx))),
                )
            })
            .into_any_element()
    }

    fn topbar_actions(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        use overlays::Dialog;

        let theme = if self.look.dark {
            "icons/sun.svg"
        } else {
            "icons/moon.svg"
        };

        vec![
            self.icon_button("graph", "icons/graph.svg", "Links between items", false)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.over.toggle(Dialog::Graph);
                    cx.notify();
                }))
                .into_any_element(),
            self.icon_button(
                "stash",
                "icons/layers.svg",
                "Stash   Alt+S",
                self.over.stash,
            )
            .on_click(cx.listener(|this, _, window, cx| this.toggle_stash(window, cx)))
            .into_any_element(),
            self.icon_button(
                "generator",
                "icons/refresh.svg",
                "Password generator",
                false,
            )
            .on_click(cx.listener(|this, _, _, cx| this.open_generator(cx)))
            .into_any_element(),
            self.icon_button("focus", "icons/maximize.svg", "Focus mode", self.focus)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.focus = !this.focus;
                    cx.notify();
                }))
                .into_any_element(),
            self.icon_button("keys", "icons/keyboard.svg", "Shortcuts   Ctrl+/", false)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.over.toggle(Dialog::Keys);
                    cx.notify();
                }))
                .into_any_element(),
            self.icon_button("theme", theme, "Light or dark (this window)", false)
                .on_click(cx.listener(|this, _, _, cx| this.switch_theme(cx)))
                .into_any_element(),
            self.icon_button(
                "cover",
                "icons/eye-off.svg",
                "Hide everything and lock   Shift+Esc",
                false,
            )
            .on_click(cx.listener(|this, _, window, cx| this.cover(window, cx)))
            .into_any_element(),
        ]
    }

    /// A key's name on a small cap.
    fn key(&self, name: &'static str) -> gpui::Div {
        rounded_px(div(), 4.)
            .flex_shrink_0()
            .px(px(5.))
            .text_size(px(10.))
            .line_height(px(16.))
            .border_1()
            .border_color(rgba(self.look.line2))
            .bg(rgba(self.look.fill))
            .text_color(rgb(self.look.ink3))
            .child(name)
    }

    /// The title over a part of the sidebar that folds away.
    fn group(
        &self,
        id: &'static str,
        title: &'static str,
        open: bool,
    ) -> gpui::Stateful<gpui::Div> {
        let look = self.look;
        let icon = if open {
            "icons/chevron-down.svg"
        } else {
            "icons/chevron-right.svg"
        };

        div()
            .id(id)
            .flex()
            .items_center()
            .gap_1()
            .flex_shrink_0()
            .pt_4()
            .pb_1()
            .px_2()
            .cursor_pointer()
            .text_size(px(11.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(rgb(look.ink3))
            .child(title)
            .child(self.icon(icon, 12., look.ink3))
    }

    fn sidebar(&self, cx: &mut Context<Self>) -> AnyElement {
        let look = self.look;
        let row = |page: Page, count: usize, cx: &mut Context<Self>| {
            let on = self.page == page;

            rounded_px(div(), 7.)
                .id(SharedString::from(format!("page-{page:?}")))
                .flex()
                .items_center()
                .flex_shrink_0()
                .gap_2()
                .h(px(29.))
                .px_2()
                .cursor_pointer()
                .text_size(px(13.))
                .border_1()
                .border_color(rgba(if on { look.line } else { 0 }))
                .when(on, |this| {
                    this.bg(rgba(look.fill2)).font_weight(FontWeight::MEDIUM)
                })
                .when(!on, |this| {
                    this.hover(move |style| style.bg(rgba(look.fill)))
                })
                .child(self.icon(page.icon(), 15., if on { look.accent } else { look.ink2 }))
                .child(div().flex_1().min_w_0().truncate().child(page.title()))
                .when(count > 0, |this| {
                    this.child(
                        div()
                            .text_size(px(11.))
                            .text_color(rgb(look.ink3))
                            .child(count.to_string()),
                    )
                })
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.go(page.clone(), window, cx);
                }))
                .into_any_element()
        };
        let counts = self.counts();
        let views: Vec<AnyElement> = VIEWS
            .into_iter()
            .map(|page| {
                let count = counts.of(&page);

                row(page, count, cx)
            })
            .collect();
        let labels: Vec<AnyElement> = if self.labels_open {
            counts
                .labels
                .iter()
                .map(|(label, count)| row(Page::Label(label.clone()), *count, cx))
                .collect()
        } else {
            Vec::new()
        };

        let folders: Vec<AnyElement> = if self.folders_open {
            counts
                .folders
                .iter()
                .filter(|(folder, _)| self.notes.is_listed(folder))
                .map(|(folder, count)| {
                    // Inside others: further in, up to a point.
                    let depth = folder.matches('/').count().min(5) as f32;

                    div()
                        .flex_shrink_0()
                        .pl(px(depth * 14.))
                        .child(row(Page::Folder(folder.clone()), *count, cx))
                        .into_any_element()
                })
                .collect()
        } else {
            Vec::new()
        };

        corners(div(), [0., 0., 0., self.corner])
            .w(px(SIDEBAR))
            .h_full()
            .flex_shrink_0()
            .flex()
            .flex_col()
            .bg(rgba(look.side))
            .border_r_1()
            .border_color(rgba(look.line))
            .child(
                rounded_px(div(), 7.)
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .flex_shrink_0()
                    .h(px(30.))
                    .mx(px(10.))
                    .my(px(11.))
                    .px_2()
                    .bg(rgba(look.fill))
                    .border_1()
                    .border_color(rgba(look.line2))
                    .child(self.icon("icons/search.svg", 14., look.ink3))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .child(self.search.clone()),
                    ),
            )
            .child(
                div()
                    .id("views")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .px(px(10.))
                    .flex()
                    .flex_col()
                    .children(views)
                    .when(!counts.folders.is_empty(), |this| {
                        this.child(
                            self.group("folders", "FOLDERS", self.folders_open)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.folders_open = !this.folders_open;
                                    cx.notify();
                                })),
                        )
                        .children(folders)
                    })
                    .when(!counts.labels.is_empty(), |this| {
                        this.child(self.group("labels", "TAGS", self.labels_open).on_click(
                            cx.listener(|this, _, _, cx| {
                                this.labels_open = !this.labels_open;
                                cx.notify();
                            }),
                        ))
                        .children(labels)
                    }),
            )
            .child(self.lock_bar(cx))
            .into_any_element()
    }

    /// The vault's state, and how long until it locks itself.
    fn lock_bar(&self, cx: &mut Context<Self>) -> AnyElement {
        let look = self.look;
        let left = vault_session::seconds_left(self.settings.vault.lock_minutes);
        let (title, about, icon, tip) = match left {
            Some(_) => (
                "Vault Unlocked",
                "Locks when idle",
                "icons/lock.svg",
                "Lock the vault   Ctrl+L",
            ),
            None if vault_session::exists() => (
                "Vault Locked",
                "Notes stay open",
                "icons/key.svg",
                "Unlock the vault   Ctrl+L",
            ),
            None => (
                "No Vault Yet",
                "Notes need none",
                "icons/key.svg",
                "Set up the vault   Ctrl+L",
            ),
        };

        div()
            .flex()
            .items_center()
            .gap_2()
            .flex_shrink_0()
            .h(px(50.))
            .pl(px(14.))
            .pr_2()
            .border_t_1()
            .border_color(rgba(look.line))
            .child(div().size(px(7.)).rounded_full().bg(rgb(if left.is_some() {
                look.good
            } else {
                look.ink3
            })))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_size(px(11.5))
                    .line_height(px(15.))
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(title))
                    .child(div().text_color(rgb(look.ink2)).child(about)),
            )
            .children(left.map(|left| {
                div()
                    .text_size(px(10.5))
                    .text_color(rgb(look.ink3))
                    .child(format!("{}:{:02}", left / 60, left % 60))
            }))
            .child(
                self.icon_button("lock-toggle", icon, tip, false)
                    .on_click(cx.listener(|this, _, window, cx| this.lock_vault(window, cx))),
            )
            .into_any_element()
    }

    fn shows_sidebar(&self, window: &Window) -> bool {
        self.sidebar && !self.focus && f32::from(window.viewport_size().width) >= ROOM_FOR_SIDEBAR
    }

    fn detail_corners(&self) -> [f32; 4] {
        let left = if self.focus || (self.in_gallery() && !self.sidebar) {
            self.corner
        } else {
            0.
        };

        [0., 0., self.corner, left]
    }

    /// Where the list starts.
    fn list_left(&self, window: &Window) -> f32 {
        if self.shows_sidebar(window) {
            SIDEBAR
        } else {
            0.
        }
    }

    /// What is open: a note, an entry, the vault's password, or nothing.
    fn detail(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if let Some(vault) = self.vault_pane(window, cx) {
            return vault;
        }

        // Clicked, or reached with Tab: menus and marks go there.
        let focused = self.doc().and_then(|doc| {
            doc.fields()
                .find(|area| area.focus_handle(cx).is_focused(window))
                .map(Entity::entity_id)
        });

        if let Some(id) = focused
            && let Some(doc) = self.doc_mut()
        {
            doc.active = id;
        }

        self.undo_locked(window, cx);
        self.fix_fields(cx);

        if let Some(form) = &self.form {
            return self.note_editor(form, window, cx);
        }

        if self.in_gallery() {
            return self.home(window, cx);
        }

        self.empty(
            "icons/inbox.svg",
            "Nothing selected",
            "Choose an item, or press Ctrl+N for a new note. In the launcher: note buy milk",
            None,
        )
    }

    fn on_mouse_move(
        &mut self,
        event: &MouseMoveEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.pen_moved(event, cx) || self.board_moved(event, cx) {
            return;
        }

        let Some(grab) = self.grab else {
            return;
        };

        if event.pressed_button != Some(MouseButton::Left) {
            self.let_go(cx);
            return;
        }

        match grab {
            Grab::List { from, width } => {
                self.list_width = (width + f32::from(event.position.x - from))
                    .clamp(*LIST_WIDTHS.start(), *LIST_WIDTHS.end());
            }
            Grab::Column { field, from, width } => {
                self.set_column(field, width + f32::from(event.position.x - from));
            }
            Grab::Pad { from, height } => {
                self.set_pad_height(height + f32::from(event.position.y - from));
            }
        }

        cx.notify();
    }

    fn let_go(&mut self, cx: &mut Context<Self>) {
        self.pen_up(cx);
        self.board_up(cx);

        if let Some(Grab::Pad { .. } | Grab::Column { .. }) = self.grab.take() {
            self.note_changed(cx);
        }
    }

    /// Thin strips along the edges and corners that resize the window (it draws its own frame).
    fn resize_edges(&self) -> Vec<AnyElement> {
        const GRIP: f32 = 5.;

        [
            (ResizeEdge::Left, CursorStyle::ResizeLeftRight),
            (ResizeEdge::Right, CursorStyle::ResizeLeftRight),
            (ResizeEdge::Bottom, CursorStyle::ResizeUpDown),
            (ResizeEdge::BottomRight, CursorStyle::ResizeUpLeftDownRight),
            (ResizeEdge::BottomLeft, CursorStyle::ResizeUpRightDownLeft),
        ]
        .into_iter()
        .map(|(edge, cursor)| {
            let strip = div().absolute().cursor(cursor).on_mouse_down(
                MouseButton::Left,
                move |_, window, cx| {
                    window.start_window_resize(edge);
                    cx.stop_propagation();
                },
            );

            match edge {
                ResizeEdge::Left => strip.left_0().top_0().bottom_0().w(px(GRIP)),
                ResizeEdge::Right => strip.right_0().top_0().bottom_0().w(px(GRIP)),
                ResizeEdge::Bottom => strip.bottom_0().left_0().right_0().h(px(GRIP)),
                ResizeEdge::BottomRight => strip.bottom_0().right_0().size(px(GRIP * 3.)),
                _ => strip.bottom_0().left_0().size(px(GRIP * 3.)),
            }
            .into_any_element()
        })
        .collect()
    }
}

/// Dots `step` pixels apart, only where they can be seen.
fn paint_dots(bounds: Bounds<Pixels>, step: f32, color: u32, window: &mut Window) {
    let seen = window.content_mask().bounds.intersect(&bounds);
    let first = |from: Pixels, start: Pixels| (f32::from(from - start) / step).floor().max(0.);
    let mut y = first(seen.top(), bounds.top()) * step + step / 2.;

    while bounds.top() + px(y) < seen.bottom() {
        let mut x = first(seen.left(), bounds.left()) * step + step / 2.;

        while bounds.left() + px(x) < seen.right() {
            window.paint_quad(fill(
                Bounds::new(bounds.origin + point(px(x), px(y)), size(px(1.), px(1.))),
                rgba((color << 8) | 0x59),
            ));
            x += step;
        }

        y += step;
    }
}

impl Render for Notebook {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let look = self.look;
        let filled = window.is_maximized() || window.is_fullscreen();

        self.corner = if filled {
            0.
        } else {
            (look.radius - 1.).max(0.)
        };

        self.tall = (f32::from(window.viewport_size().height) - 76.).max(200.);

        // Without its menu there is nothing beside it either.
        if !matches!(self.pop, Some(cards::Popup::Note(Some(_)))) {
            self.beside.set(Bounds::default());
        }

        let detail = self.detail(window, cx);
        let remarks = (self.form.is_some() || self.in_gallery())
            .then(|| self.remarks_panel(cx))
            .flatten();
        let root = div()
            .id("notebook")
            .track_focus(&self.focus_handle)
            .capture_key_down(cx.listener(Self::on_shortcut))
            .on_key_down(cx.listener(Self::on_key_down))
            .on_key_up(cx.listener(|this, event: &gpui::KeyUpEvent, _, cx| {
                this.board_key_up(&event.keystroke.key, cx);
            }))
            .on_any_mouse_down(|_, _, _| vault_session::touch())
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| this.let_go(cx)),
            )
            .relative()
            .size_full()
            .text_color(rgb(look.ink))
            .when_some(ui_font(cx), |this, font| this.font_family(font));

        if self.covered {
            return root.child(self.cover_page(if filled { 0. } else { look.radius }, cx));
        }

        let frame = rounded_px(div(), if filled { 0.0 } else { look.radius })
            .flex()
            .flex_col()
            .size_full()
            .overflow_hidden()
            .when(!filled, |this| {
                this.border_1().border_color(rgba(look.line2))
            })
            .child(self.topbar(window, cx))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .when(self.shows_sidebar(window), |this| {
                        this.child(self.sidebar(cx))
                    })
                    .when(!self.focus && !self.in_gallery(), |this| {
                        this.child(self.feed(window, cx))
                    })
                    .child(
                        corners(div(), self.detail_corners())
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .flex()
                            .flex_col()
                            .bg(rgb(look.canvas))
                            .child(detail),
                    )
                    .children(remarks),
            );

        root.child(frame)
            .children(self.overlays(window, cx))
            .when(!filled, |this| this.children(self.resize_edges()))
    }
}

/// Open the window on `target`.
pub fn open_window(
    cx: &mut App,
    target: Target,
    done: impl FnOnce(Option<WindowHandle<Notebook>>, &mut App) + 'static,
) {
    let settings = Settings::load_or_default();
    let screen = cx
        .primary_display()
        .map_or(size(px(1180.), px(760.)), |display| display.bounds().size);
    let wanted = size(
        px(1180.).min(screen.width - px(40.)).max(px(680.)),
        px(760.).min(screen.height - px(80.)).max(px(440.)),
    );
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, wanted, cx))),
        titlebar: Some(TitlebarOptions {
            title: Some("Aujar Notes & Vault".into()),
            appears_transparent: true,
            traffic_light_position: None,
        }),
        window_decorations: Some(WindowDecorations::Client),
        window_background: crate::app::background_for(&settings),
        window_min_size: Some(size(px(680.), px(440.))),
        app_id: Some("aujar".into()),
        ..Default::default()
    };

    crate::window_open::open_window_then(
        cx,
        options,
        move |window, cx| {
            let view = cx.new(|cx| Notebook::new(window, cx));

            view.update(cx, |view, cx| view.show(target, window, cx));
            view
        },
        done,
    );
}
