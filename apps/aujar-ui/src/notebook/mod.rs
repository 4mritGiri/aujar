//! The Notes & Vault window (docs/design/notes-vault.html): a sidebar with the views, a list
//! with notes, passwords and private notes together, and the one that is open. This file has
//! the window, its keys, its top bar and sidebar; `look` the colors and buttons, `feed` the
//! list, `library` folders, versions and Markdown files, `find` find and replace, `notes` and
//! `pad` the open note and its drawing, `document`, `page`, `handle`, `grid` and `picture` a note
//! shown as a page, `tabs`, `panes` and `layout` the tabs, the parts of the window and those of their own,
//! `narrow` the window as small as a phone, `moving` the dialog that asks where to, `sticky` a note alone on the desktop,
//! `picking` many things at once, `reminders` what comes of them, `syncing` the same notes on several computers,
//! `board` the boards, `passwords` the vault, `tree` the folders in the sidebar, `prefs` the
//! settings, `reader` files opened to read, `overlays` what opens above everything, `when` the times.

mod board;
mod browsers;
mod cards;
mod context;
mod database;
mod demo;
mod devices;
mod document;
mod feed;
mod find;
mod flow;
mod folders;
mod gathered;
mod grid;
mod guide;
mod handle;
mod home;
mod layout;
mod library;
mod look;
mod menus;
mod moving;
mod narrow;
mod notes;
mod overlays;
mod pad;
mod page;
mod panes;
mod passwords;
mod picking;
mod picture;
mod plot;
mod prefs;
mod reader;
mod remarks;
pub(crate) mod reminders;
mod shell_place;
pub(crate) mod sticky;
mod sums;
mod syncing;
mod tabs;
mod tree;
mod viewer;
mod wallet;
mod web_picture;
mod when;

use crate::{
    support::{time::now_secs, vault_session},
    text_area::{TextArea, TextAreaEvent},
    theme::{rounded_px, ui_font},
};
use aujar_config::{Settings, Theme};
use aujar_vault::notes::{NoteKind, Notes, Place};
use gpui::{
    AnimationExt, AnyElement, App, Bounds, Context, CursorStyle, Entity, FocusHandle, Focusable,
    FontWeight, KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, Pixels, ResizeEdge,
    ScrollHandle, SharedString, TitlebarOptions, Window, WindowBounds, WindowDecorations,
    WindowHandle, WindowOptions, div, fill, point, prelude::*, px, rgb, rgba, size,
};
use look::{Look, corners};
pub(crate) use reader::is_document;
use std::{
    collections::BTreeSet,
    path::PathBuf,
    time::{Duration, Instant},
};

const SIDEBAR: f32 = 220.;
/// The list's width: at first, and as far as it can be dragged.
const LIST: f32 = 310.;
const LIST_WIDTHS: std::ops::RangeInclusive<f32> = 240. ..=500.;
/// Narrower than this, the sidebar makes room for the rest.
const ROOM_FOR_SIDEBAR: f32 = 860.;
/// The same in a part of the window, with cards beside it and no list.
const ROOM_IN_PART: f32 = 440.;
/// Narrower than this, the tabs have all of the top bar.
const ROOM_FOR_BUTTONS: f32 = 640.;

/// What the window is opened on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    Notes,
    Note(String),
    Vault,
    VaultItem(String),
    /// To read it.
    File(PathBuf),
    /// A browser with this name and token wants to use the vault.
    Browser(String, aujar_vault::Secret),
}

/// A view in the sidebar.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Page {
    All,
    Pinned,
    Notes,
    Logins,
    Secure,
    Cards,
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
        matches!(
            self,
            Self::Logins | Self::Secure | Self::Cards | Self::Audit
        )
    }

    fn title(&self) -> String {
        match self {
            Self::All => "All Items",
            Self::Pinned => "Pinned",
            Self::Notes => "Quick Notes",
            Self::Logins => "Logins & Vault",
            Self::Secure => "Secure Notes",
            Self::Cards => "Wallet",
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
            Self::Cards => "icons/card.svg",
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

const VIEWS: [Page; 11] = [
    Page::Folder(String::new()),
    Page::All,
    Page::Pinned,
    Page::Notes,
    Page::Logins,
    Page::Secure,
    Page::Cards,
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
    /// Close a PDF whose changes are not saved, or put the changed one in the place of the file.
    LeaveReader,
    ReplaceFile(PathBuf),
    DropScrap(usize, String),
    /// Off the shelf of the open note, by its id.
    DropClip(String),
    DropFolder(String),
    TrashFolder(String),
    /// Of the open database.
    DropRow(u32),
    DropField(u32),
    DropView(usize),
    DropChoice(u32, String),
    /// A comment of a note: its id, and where it is among them.
    DropRemark(String, usize),
    /// An answer to one.
    DropReply(String, usize, usize),
    TrashMany(Vec<cards::Thing>),
    /// Copy every note into this folder, from now on.
    Mirror(PathBuf),
    /// Sync between computers: end it here, take one off the list, delete there what is gone
    /// here.
    LeaveSync,
    ForgetComputer(String, String),
    DeleteEverywhere,
    /// Aujar Link: go on with it in place of the folder, take a device off the list (its id and
    /// name), delete the notes on this computer, which was removed.
    MoveToLink,
    RemoveDevice(String, String),
    DeleteHere,
    /// Send the vault along, and show the code that connects another computer.
    SyncVault,
    ShowCode,
    /// Let a phone in over Wi-Fi, or one not any more: its id and name.
    InvitePhone,
    ForgetPhone(String, String),
    /// Take everything off the open board.
    ClearBoard,
    /// Of the boards' library: one thing, or all.
    DropStock(usize),
    ClearStock,
    /// Let a browser use the vault: its name and token.
    LetIn(String, aujar_vault::Secret),
    ForgetBrowser(aujar_vault::browser::Browser),
}

impl Confirm {
    /// The question, after a new line what comes of it, and the button's label.
    fn text(&self) -> (String, &'static str) {
        let (question, verb) = match self {
            Self::TrashNote(_) | Self::TrashItem(_) => (
                "Delete it?\nIt will be moved to the Trash and permanently deleted after 7 days.",
                "Delete",
            ),
            Self::DeleteNote(_) => (
                "Delete this note for good?\nIt cannot be brought back.",
                "Delete",
            ),
            Self::EmptyTrash => (
                "Empty the Trash?\nEverything in it is deleted for good. While the vault is locked, its \
                 entries stay.",
                "Empty Trash",
            ),
            Self::NoteToVault(_) => (
                "Move this note to the vault?\nIts text is encrypted there; its color, drawing \
                 and reminder are not kept.",
                "Move to Vault",
            ),
            Self::DeleteItem(_) => (
                "Delete this entry from the vault for good?\nIt cannot be brought back.",
                "Delete",
            ),
            Self::DiscardItem => (
                "Close without saving?\nWhat you changed here is lost.",
                "Discard",
            ),
            Self::ExportCsv => (
                "Export every password?\nThe file is NOT encrypted: anyone who opens it can read them. \
                 Cards and addresses are left out.",
                "Export",
            ),
            Self::DropClip(..) => (
                "Take this off the shelf?\nIt cannot be brought back.",
                "Delete",
            ),
            Self::DropScrap(..) => (
                "Delete this from the stash?\nIt cannot be brought back.",
                "Delete",
            ),
            Self::DeleteCsv(path) => {
                return (
                    format!(
                        "Delete the file they came from?\nThe passwords are imported. {} still \
                         has them, not encrypted. It is deleted for good.",
                        path.display()
                    ),
                    "Delete the file",
                );
            }
            Self::DropFolder(folder) => {
                return (
                    format!(
                        "Remove the folder \u{201c}{folder}\u{201d}?\nIts notes are kept, outside of it."
                    ),
                    "Remove",
                );
            }
            Self::TrashFolder(_) => (
                "Delete this folder?\nIt will be moved to the Trash with everything inside, and permanently deleted \
                 after 7 days.",
                "Delete",
            ),
            Self::DropRow(_) => ("Delete this row?\nCtrl+Z brings it back.", "Delete"),
            Self::DropField(_) => (
                "Delete this field?\nWhat every row has in it goes too. Ctrl+Z brings it back.",
                "Delete",
            ),
            Self::DropView(_) => (
                "Delete this view?\nIts rows stay. Ctrl+Z brings it back.",
                "Delete",
            ),
            Self::DropChoice(_, name) => {
                return (
                    format!(
                        "Remove the choice \u{201c}{name}\u{201d}?\nThe rows that have it lose it."
                    ),
                    "Remove",
                );
            }
            Self::DropReply(..) => ("Delete this reply?\nIt cannot be brought back.", "Delete"),
            Self::DropRemark(..) => (
                "Delete this comment?\nIts replies go too. It cannot be brought back.",
                "Delete",
            ),
            Self::ClearBoard => (
                "Take everything off this board?\nCtrl+Z brings it back.",
                "Clear",
            ),
            Self::DropStock(_) => (
                "Delete this from the library?\nWhere it is on boards it stays.",
                "Delete",
            ),
            Self::ClearStock => (
                "Empty the library?\nEverything in it is deleted for good. What is on boards stays.",
                "Delete",
            ),
            Self::TrashMany(_) => (
                "Delete these?\nFolders go with everything inside. Deleted items will be moved to the Trash and \
                 permanently deleted after 7 days.",
                "Delete",
            ),
            Self::Mirror(folder) => {
                return (
                    format!(
                        "Keep a copy of your notes?\nEvery note and its pictures go to {}. The copy is \
                         NOT encrypted: whoever can open that folder, or the cloud it goes to, can \
                         read it. What is in the vault is not copied.",
                        folder.join(aujar_vault::notes::mirror::NAME).display()
                    ),
                    "Keep a Copy",
                );
            }
            Self::LetIn(name, token) => return (browsers::let_in_question(name, token).1, "Allow"),
            Self::ForgetBrowser(browser) => {
                return (
                    format!(
                        "Stop {} from using the vault?\nIt has to connect again to fill in \
                         passwords.",
                        browser.name
                    ),
                    "Remove",
                );
            }
            Self::LeaveSync => (
                "Stop syncing on this computer?\nThe notes stay, here and on the others. If you \
                 start again later, notes you deleted meanwhile can come back. Phones have to be \
                 connected again.",
                "Stop",
            ),
            Self::ForgetComputer(_, name) => {
                return (
                    format!(
                        "Take \u{201c}{name}\u{201d} off the list?\nDo this for a computer you do \
                         not use any more. Notes it has not synced yet stay only there; if it \
                         syncs again, it is back."
                    ),
                    "Remove",
                );
            }
            Self::DeleteEverywhere => (
                "Delete them everywhere?\nThe notes that are gone from this computer are deleted on all \
                 your other computers too, for good.",
                "Delete Everywhere",
            ),
            Self::MoveToLink => (
                "Sync without the folder?\nThis computer keeps its notes in sync over the Wi-Fi from now on, \
                 and does not look into the folder any more. Then add your other computers one by \
                 one. Nothing comes twice, and the folder stays as it is until you delete it.",
                "Continue",
            ),
            Self::RemoveDevice(_, name) => {
                return (
                    format!(
                        "Remove \u{201c}{name}\u{201d} from your devices?\nIt gets nothing new from now on. If you \
                         lost it: whoever gets past its lock can still read the notes on it. If the vault went \
                         along, change the passwords in it. A phone deletes its notes when it hears of this, if it is \
                         on the same Wi-Fi. Phones with an older app need the new one to go on."
                    ),
                    "Remove",
                );
            }
            Self::DeleteHere => (
                "Delete all notes on this computer?\nAlso those in the Trash, and earlier versions. They cannot \
                 be brought back here. The vault stays. Your other devices keep their notes.",
                "Delete All Notes",
            ),
            Self::SyncVault if crate::support::links::view().is_some() => (
                "Let the vault go to your other computers too?\nIt stays encrypted with your master password. \
                 Turn it on on each computer that should have it.",
                "Sync the Vault",
            ),
            Self::SyncVault => (
                "Put the vault into the sync folder too?\nIt is encrypted with your master password \
                 and again with the sync key, but whoever gets both the folder and the sync \
                 password can try to guess the master password. Turn it on on each computer that \
                 should have it.",
                "Sync the Vault",
            ),
            Self::ShowCode => (
                "Show the code that connects another computer?\nWhoever photographs it and gets at \
                 the sync folder can read your notes. Your master password is not in it.",
                "Show Code",
            ),
            Self::InvitePhone => (
                "Connect a phone over Wi-Fi?\nThe phone that scans the code gets all your notes, but not the \
                 vault. From then on Aujar listens on your network for the phones you connected, and for no \
                 others. What goes over the air is encrypted.",
                "Show Code",
            ),
            Self::ForgetPhone(_, name) => {
                return (
                    format!(
                        "Disconnect \u{201c}{name}\u{201d}?\nIt cannot sync with this computer any more. The \
                         notes that are on it stay there; what it has not synced yet stays only there."
                    ),
                    "Disconnect",
                );
            }
            Self::LeaveReader => (
                "Close without saving?\nWhat you changed in this file is lost.",
                "Discard",
            ),
            Self::ReplaceFile(path) => {
                return (
                    format!(
                        "Replace the file with the changed one?\n{} becomes what you see here. What it \
                         was before cannot be brought back; Save a Copy in the \u{2026} menu keeps both.",
                        path.display()
                    ),
                    "Replace",
                );
            }
            Self::CloseWithKey => (
                "Close without writing down the recovery key?\nIt is never shown again.",
                "Close",
            ),
        };

        (question.to_owned(), verb)
    }

    /// Whether something is lost, so that the button is red.
    fn is_loss(&self) -> bool {
        !matches!(
            self,
            Self::LetIn(..)
                | Self::NoteToVault(_)
                | Self::Mirror(_)
                | Self::SyncVault
                | Self::ShowCode
                | Self::InvitePhone
        )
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
    /// The border right of a table's column.
    Line {
        at: usize,
        column: usize,
        from: Pixels,
        width: f32,
    },
    /// A corner of a picture. `speed` is how much wider it gets for each pixel to the right.
    Picture {
        at: usize,
        from: Pixels,
        width: f32,
        page: f32,
        speed: f32,
    },
    /// A picture over or under the words.
    Loose(flow::Loose),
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
    /// The addresses of pictures that are being fetched.
    fetching: std::collections::HashSet<String>,
    /// Folders with all the room, as in `home`, not as a list.
    gallery: bool,
    /// Cards instead of rows.
    grid: bool,
    sidebar: bool,
    /// The sidebar lies over the rest, where there is no room beside it.
    drawer: bool,
    /// How wide the window, or this part of it, is.
    wide: f32,
    /// How far the cards are scrolled.
    home_scroll: ScrollHandle,
    /// The settings, in place of everything else.
    prefs: Option<prefs::Section>,
    /// A file that is read, in place of a note.
    reader: Option<reader::Reader>,
    /// Its pictures that are not drawn any more: they leave the graphics memory.
    spent: Vec<std::sync::Arc<gpui::RenderImage>>,
    /// The folders whose notes and folders are seen in the sidebar.
    unfolded: BTreeSet<String>,
    /// The folder or note in the sidebar under the mouse.
    pointed: Option<String>,
    /// The folder card under the mouse.
    lifted: Option<String>,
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
    menu_side: Option<feed::NewSide>,
    /// Settings › Sync shows the Markdown copy.
    sync_copy: bool,
    over: overlays::Overlays,
    /// Everything is covered.
    covered: bool,
    view: menus::View,
    /// Where the menu beside the note's menu is.
    beside: menus::Beside,
    /// Where the menu beside that one is.
    further: menus::Beside,
    /// The headings of a document are shown left of it.
    outlined: bool,
    /// How high a dialog can be.
    tall: f32,
    /// How high a menu can be: it may lie over the other parts of the window.
    menu_tall: f32,
    /// Something was changed in a locked note, and is to be put back.
    untouched: bool,
    viewer: Option<viewer::Viewer>,
    /// How large the pictures in pages are, read once: a file here never changes.
    shapes: viewer::Shapes,
    /// The small ones for cards, of those that are made.
    small: viewer::Small,
    remarks: Option<remarks::Remarks>,
    /// The shelf of the open note, when it is shown.
    gathered: Option<gathered::Shown>,
    /// Things on Home are picked, not opened.
    manage: Option<Vec<cards::Thing>>,
    /// The files of the folder shown, instead of its cards.
    shelf: Option<Vec<folders::Kept>>,
    sync: folders::Sync,
    /// Sync between computers is being set up.
    joining: Option<syncing::Joining>,
    /// A computer that comes in, or this one at another.
    linking: Option<devices::Linking>,
    /// The code that connects another computer.
    connect: Option<syncing::Connect>,
    /// What was known of that sync when it was drawn.
    sync_seen: u64,
    /// What is being moved to another folder.
    moving: Option<moving::Moving>,
    /// The first part of the window, when this is another one.
    host: Option<gpui::WeakEntity<Notebook>>,
    /// How the parts of the window lie. Only the host knows.
    parts: panes::Parts,
    /// The sides of the window it lies on: left, top, right, bottom.
    edges: [bool; 4],
    /// The border between two parts that is dragged.
    sizing: Option<Vec<bool>>,
    /// Whether the sidebar was shown before the window was divided.
    sidebar_before: Option<bool>,
    /// A tab is carried, here or in another part.
    drag: std::rc::Rc<std::cell::Cell<bool>>,
    /// Over which side of this part it is; none in the middle.
    aimed: Option<Option<layout::Side>>,
    place: panes::Place,
    /// The tab carried with the mouse.
    carried: Option<usize>,
    /// The card being dragged.
    taken: Option<cards::Thing>,
    /// Only a note, on the desktop.
    sticky: Option<sticky::Sticky>,
    plots: plot::Plots,
    /// The place of the large window: none for one that was popped out.
    home: Option<shell_place::Home>,
}

impl Focusable for Notebook {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Notebook {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let settings = Settings::load_or_default();
        let theme = settings.notes.theme.unwrap_or(settings.appearance.theme);
        let look = Look::new(&settings, theme);
        let (gallery, grid) = prefs::shown_as(settings.notes.view);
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
            fetching: std::collections::HashSet::new(),
            gallery,
            grid,
            sidebar: settings.notes.sidebar,
            drawer: false,
            wide: f32::INFINITY,
            home_scroll: ScrollHandle::new(),
            prefs: None,
            reader: None,
            spent: Vec::new(),
            unfolded: BTreeSet::new(),
            pointed: None,
            lifted: None,
            focus: false,
            labels_open: true,
            folders_open: true,
            folder_edit: None,
            history: library::History::default(),
            vaults: Vec::new(),
            sort: settings.notes.order.into(),
            typewriter: settings.notes.typewriter,
            note_scroll: ScrollHandle::new(),
            list_width: LIST,
            grab: None,
            menu: false,
            menu_side: None,
            sync_copy: false,
            over,
            covered: false,
            view: menus::View {
                paragraph: settings.notes.paragraph,
                references: settings.notes.references,
                ..menus::View::default()
            },
            beside: menus::Beside::default(),
            further: menus::Beside::default(),
            outlined: false,
            tall: 420.,
            menu_tall: 420.,
            untouched: false,
            viewer: None,
            shapes: viewer::Shapes::default(),
            small: viewer::Small::default(),
            remarks: None,
            gathered: None,
            manage: None,
            shelf: None,
            sync: folders::Sync::default(),
            joining: None,
            linking: None,
            connect: None,
            sync_seen: 0,
            host: None,
            moving: None,
            parts: layout::Tree::One(None),
            edges: [true; 4],
            sizing: None,
            sidebar_before: None,
            drag: std::rc::Rc::default(),
            aimed: None,
            place: panes::Place::default(),
            carried: None,
            taken: None,
            sticky: None,
            plots: plot::Plots::default(),
            home: None,
            settings,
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

        if self.sticky.is_some() {
            if !self.sticky_tick(window, cx) {
                return;
            }
        } else {
            // The large window does it.
            self.sync_tick(cx);
            self.home_tick(window, cx);
        }

        let synced = self.sticky.is_none() && self.syncing_tick();

        let faded = self
            .toast
            .as_ref()
            .is_some_and(|toast| toast.until <= Instant::now());

        if faded {
            self.toast = None;
        }

        if self.vault_tick() || changed || faded || synced {
            cx.notify();
        }
    }

    pub fn show(&mut self, target: Target, window: &mut Window, cx: &mut Context<Self>) {
        match target {
            Target::Notes => {
                let page = match self.settings.notes.start {
                    aujar_config::NotesStart::Home => Page::Folder(String::new()),
                    aujar_config::NotesStart::AllItems => Page::All,
                };

                self.go(page, window, cx);
            }
            Target::Note(id) => {
                self.go(Page::All, window, cx);
                self.open_note(&id, window, cx);
            }
            Target::Vault => self.go(Page::Logins, window, cx),
            Target::VaultItem(id) => {
                self.go(Page::Logins, window, cx);
                self.open_item(&id, window, cx);
            }
            Target::File(path) => {
                self.go(Page::Folder(String::new()), window, cx);
                self.open_file(path, window, cx);
            }
            Target::Browser(name, token) => self.browser_asks(name, token, window, cx),
        }

        window.activate_window();
        cx.notify();
    }

    /// Whether what is open can be closed; asks when that would lose something.
    fn may_leave(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.vault_form_changed(cx) {
            self.ask(Confirm::DiscardItem, window, cx);
            false
        } else if self.is_reader_saving() {
            self.fail("The file is still being saved");
            cx.notify();
            false
        } else if self.reader_changed(cx) {
            self.ask(Confirm::LeaveReader, window, cx);
            false
        } else if self.vault.shows_recovery_key() {
            self.fail("Write down the recovery key first");
            cx.notify();
            false
        } else {
            self.keep_reading(cx);
            self.keep_words(cx);
            self.close_note(cx)
        }
    }

    /// Close what is open: a note is saved, an entry not. Ask [`Notebook::may_leave`] first.
    fn put_away(&mut self) {
        self.drop_reader();
        self.prefs = None;
        self.viewer = None;
        self.remarks = None;
        self.lifted = None;
        self.form = None;
        self.vault.form = None;
        self.vault.select(None);
        self.vault.stop_asking();
    }

    /// Switch view. What is open stays open, unless a folder takes its place.
    fn go(&mut self, page: Page, window: &mut Window, cx: &mut Context<Self>) {
        self.menu = false;
        self.pop = None;
        self.prefs = None;
        self.drawer = false;

        if self.reader.is_some() {
            if !self.may_leave(window, cx) {
                return;
            }

            self.put_away();
        }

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
            // Its card goes without the mouse leaving it.
            self.lifted = None;
            self.search.update(cx, |search, cx| search.set_text("", cx));
            self.home_scroll.set_offset(point(px(0.), px(0.)));
        }

        // A vault view with a locked vault asks for the password beside it.
        if page.is_vault() && !vault_session::is_unlocked() && self.may_leave(window, cx) {
            self.put_away();
            self.vault.ask_to_unlock();
        }

        // Where it is, is seen in the sidebar.
        if let Page::Folder(folder) = &page {
            self.unfolded.extend(
                folder
                    .match_indices('/')
                    .map(|(at, _)| folder[..at].to_owned()),
            );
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
        self.set_theme(
            match self.theme {
                Theme::Dark => Theme::Light,
                Theme::Light => Theme::Dark,
            },
            cx,
        );
    }

    fn set_theme(&mut self, theme: Theme, cx: &mut Context<Self>) {
        self.theme = theme;
        self.look = Look::new(&self.settings, self.theme);

        let mut fields = vec![self.search.clone()];

        fields.extend(self.over.fields());
        fields.extend(self.vault.all_fields());
        fields.extend(self.remarks.iter().map(|remarks| remarks.field.clone()));
        fields.extend(self.moving.iter().map(|moving| moving.search.clone()));
        fields.extend(self.joining.iter().flat_map(syncing::Joining::fields));
        fields.extend(self.form.iter().flat_map(notes::NoteForm::fields));

        let style = self.look.text_style(13., FontWeight::NORMAL, cx);

        for part in self.guests() {
            part.update(cx, |part, cx| part.set_theme(theme, cx));
        }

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

        if self.reader_field(area, event, window, cx) {
            return;
        }

        if self.is_remark(area) {
            match event {
                TextAreaEvent::Submit => self.add_remark(window, cx),
                TextAreaEvent::Escape if self.leave_remark(window, cx) => {}
                TextAreaEvent::Escape => self.escape(window, cx),
                _ => cx.notify(),
            }

            return;
        }

        if let TextAreaEvent::Noted(offset) = event {
            self.look_at_words(area, *offset, window, cx);
            return;
        }

        if self.is_place_search(area) {
            match event {
                TextAreaEvent::Submit => self.submit_moving(window, cx),
                TextAreaEvent::Escape => self.escape(window, cx),
                TextAreaEvent::Changed => self.search_places(cx),
                _ => {}
            }

            return;
        }

        if self.joining_event(area, event, window, cx)
            || self.sums_event(area, event, cx)
            || self.doc_event(area, event, window, cx)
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
                    self.work_out(true, cx);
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
            TextAreaEvent::Submit if self.confirm.is_some() => self.confirmed_by_key(window, cx),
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
            TextAreaEvent::Url(address)
                if self.reader.is_some()
                    && address.starts_with(aujar_vault::notes::epub::INSIDE) =>
            {
                self.follow_inside(&address.clone(), window, cx);
            }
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
        if let Some(joining) = &self.joining {
            joining.fields()
        } else if let Some(fields) = self.vault.fields() {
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

        if self.sticky.is_some() {
            if self.sticky_shortcut(event, window, cx) {
                cx.stop_propagation();
                cx.notify();
            }

            return;
        }

        // A dialog has the keys then, not what is under it.
        let free = self.confirm.is_none() && self.moving.is_none() && self.connect.is_none();
        let done = match key {
            "escape" if modifiers.shift => {
                self.cover(window, cx);
                true
            }
            "up" | "down" | "enter" | "escape" if self.over.slash.is_some() => {
                self.slash_key(key, window, cx);
                true
            }
            _ if free && self.reader_key(event, window, cx) => true,
            _ if free && self.sum_key(event, window, cx) => true,
            _ if free
                && (self.doc_key(event, window, cx)
                    || self.db_key(event, window, cx)
                    || self.board_key(event, window, cx)) =>
            {
                true
            }
            _ if free && self.picking_key(key, command, window, cx) => true,
            _ if free && self.view_key(event, window, cx) => true,
            "k" if command => {
                self.open_palette(window, cx);
                true
            }
            "\\" if command => {
                self.toggle_sidebar();
                true
            }
            "b" if command && modifiers.alt => {
                self.toggle_sidebar();
                true
            }
            "," if command => {
                self.open_prefs(prefs::Section::General, window, cx);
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
                self.save_now(window, cx);
                true
            }
            "h" if command && self.form.is_some() => {
                self.open_find(true, window, cx);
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
                if !self.close_tab(self.tab, window, cx) && !self.take_heir(window, cx) {
                    self.close_window(window, cx);
                }

                true
            }
            "t" if command => {
                self.new_tab(tabs::Tab::new(Page::Folder(String::new())), window, cx);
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
            "g" if modifiers.alt && !command && self.form.is_some() => {
                self.toggle_gathered(window, cx);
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
            "enter" if self.confirm.is_some() => self.confirmed_by_key(window, cx),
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
            || std::mem::take(&mut self.drawer)
            || self.moving.take().is_some()
            || self.connect.take().is_some()
            || self.joining.take().is_some()
            || self.linking.take().is_some()
            || std::mem::take(&mut self.menu)
            || self.over.close()
            || self.close_popups()
            || self.db_mut().is_some_and(database::Db::close)
            || self.board_mut().is_some_and(board::BoardUi::close)
            || self.keep_board_text(window, cx)
            || self.drop_words()
            || self.folder_edit.take().is_some()
            || self.remarks.take().is_some()
            || (self.form.is_some() && self.gathered.take().is_some())
            || self.manage.take().is_some()
            || std::mem::take(&mut self.focus)
            || (self.form.is_none() && self.shelf.take().is_some());

        if self.sticky.is_some() {
            if !closed && let Some(form) = self.form.as_mut() {
                form.tray = None;
            }

            // Its note stays, whatever Escape closed.
            self.focus_text(window, cx);
        } else if closed {
            window.focus(&self.focus_handle, cx);
        } else if self.prefs.is_some() {
            self.close_prefs(window, cx);
        } else if self.reader.is_some() {
            self.reader_escape(window, cx);
        } else if self.close_find(window, cx) {
            // Back in the text.
        } else if self.vault_escape(window, cx) {
            // Closed there, or asked.
        } else if self.board_mut().is_some() {
            // Escape is pressed so often while drawing that it does not leave the board.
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
        } else if !self.close_part(window, cx)
            && self.others_may_leave(window, cx)
            && self.may_leave(window, cx)
        {
            self.keep_home(window);
            window.remove_window();
        }
    }

    /// Ctrl+F: the filter is in the sidebar.
    fn start_filter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close_prefs(window, cx);
        self.focus = false;

        if self.is_small() {
            // It is under the bar there.
            self.drawer = false;
        } else if self.has_room_for_sidebar() {
            self.sidebar = true;
        } else {
            self.drawer = true;
        }

        window.focus(&self.search.focus_handle(cx), cx);
        cx.notify();
    }

    /// Ctrl+S: save now what is open.
    fn save_now(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.vault.form.is_some() {
            self.save_item(window, cx);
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
            let kind = if self.settings.notes.new_document {
                NoteKind::Document
            } else {
                NoteKind::Markdown
            };

            self.new_note(kind, window, cx);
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
        self.in_others(window, cx, Self::cover_own);
        self.cover_own(window, cx);
    }

    fn cover_own(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.covered = true;
        self.connect = None;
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
        self.in_others(window, cx, |other, _, cx| {
            other.covered = false;
            cx.notify();
        });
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

    /// Enter answers a question, but not one that came by itself while someone was typing.
    fn confirmed_by_key(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !matches!(self.confirm, Some(Confirm::LetIn(..))) {
            self.confirmed(window, cx);
        }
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

                    let gone = self.report(moved.map_err(text));

                    if gone && self.sticky.is_some() {
                        self.leave_desktop(window);
                        return;
                    }

                    if gone {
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
                let prefs = self.prefs;
                self.put_away();

                let emptied = self.notes.empty_trash();

                if self.report(emptied.map_err(text)) && vault_session::is_unlocked() {
                    let emptied = vault_session::change(|vault| vault.empty_trash(None));

                    self.report(emptied);
                }

                self.prefs = prefs;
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
            Confirm::DropClip(id) => self.drop_clip(&id, cx),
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
            Confirm::DropReply(id, at, reply) => self.drop_reply(&id, (at, reply), cx),
            Confirm::TrashMany(things) => self.trash_many(&things, cx),
            Confirm::Mirror(folder) => self.start_sync(folder, cx),
            Confirm::LeaveSync => self.leave_sync(),
            Confirm::MoveToLink => self.let_device_in(cx),
            Confirm::RemoveDevice(id, _) => self.remove_device(&id),
            Confirm::DeleteHere => self.delete_notes_here(),
            Confirm::SyncVault => self.switch_vault_sync(true),
            Confirm::ShowCode => self.show_connect_code(),
            Confirm::InvitePhone => self.invite_phone(window, cx),
            Confirm::ForgetPhone(id, _) => self.forget_phone(&id),
            Confirm::ForgetComputer(id, _) => self.forget_computer(&id),
            Confirm::DeleteEverywhere => {
                self.sync_computers_now(aujar_vault::notes::sync::Gone::Delete, cx);
            }
            Confirm::ClearBoard => self.clear_board(cx),
            Confirm::DropStock(at) => self.drop_stock(Some(at), cx),
            Confirm::ClearStock => self.drop_stock(None, cx),
            Confirm::LetIn(name, token) => self.let_in(&name, &token),
            Confirm::ForgetBrowser(browser) => self.forget_browser(&browser),
            Confirm::LeaveReader => {
                self.drop_reader();
                self.show_tab(self.tab, window, cx);
            }
            Confirm::ReplaceFile(_) => self.write_pdf(None, window, cx),
            Confirm::CloseWithKey if self.host.is_some() => self.drop_part(window, cx),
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
        // The other parts have none of what is of the window.
        let guest = self.host.is_some();
        let lights = self.settings.appearance.traffic_lights && !guest;
        let narrow = f32::from(self.room(window).width) < ROOM_FOR_BUTTONS;
        let small = self.is_small();

        corners(div(), self.round([self.corner, self.corner, 0., 0.]))
            .flex()
            .items_center()
            .gap(px(4.))
            .flex_shrink_0()
            .h(px(narrow::BAR))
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
            .when(small, |this| this.children(self.small_bar(cx)))
            .when(!guest && !small, |this| {
                this.child(
                    self.icon_button(
                        "sidebar-toggle",
                        "icons/sidebar.svg",
                        "Sidebar   Ctrl+Alt+B",
                        false,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.toggle_sidebar();
                        cx.notify();
                    })),
                )
                // Beside the sidebar, and gone with it. After the button, which so stays in its place.
                .when(self.shows_sidebar(), |this| {
                    this.child(
                        self.icon_button(
                            "folder-new",
                            "icons/folder-plus.svg",
                            "New folder",
                            false,
                        )
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.gallery = true;
                            this.new_folder(window, cx);
                        })),
                    )
                })
            })
            .when(!small, |this| {
                this.child(self.tab_bar(cx)).child(
                    self.icon_button(
                        "palette-open",
                        "icons/search.svg",
                        "Search everything, or run a command   Ctrl+K",
                        false,
                    )
                    .on_click(cx.listener(|this, _, window, cx| this.open_palette(window, cx))),
                )
            })
            .when(!guest && !narrow, |this| {
                this.children(self.topbar_actions(cx))
            })
            .when(!lights, |this| {
                let tip = if guest { "Close this part" } else { "Close" };

                this.child(
                    self.icon_button("close", "icons/x.svg", tip, false)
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

        if let Some(side) = self.pick_side(&counts.folders, cx) {
            return side;
        }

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

        let folders = if self.folders_open {
            self.tree(&counts.folders, cx)
        } else {
            Vec::new()
        };

        corners(div(), self.round([0., 0., 0., self.corner]))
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
            .child(self.prefs_row(cx))
            .child(self.lock_bar(cx))
            .into_any_element()
    }

    /// The sidebar, sliding in and out.
    fn side(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let shown = self.shows_sidebar();
        let moves = self.settings.appearance.animations;

        // Not twice, when it lies over the rest.
        if !shown && (!moves || self.drawer || self.is_small()) {
            return None;
        }

        let side = if self.prefs.is_some() {
            self.prefs_nav(cx)
        } else {
            self.sidebar(cx)
        };

        if !moves {
            return Some(side);
        }

        Some(
            div()
                .h_full()
                .flex_shrink_0()
                .overflow_hidden()
                .child(side)
                .with_spring("side", look::spring(shown), |side, open| {
                    side.w(px(SIDEBAR * open.0.clamp(0., 1.)))
                })
                .into_any_element(),
        )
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

    /// Whether the sidebar fits beside the rest.
    fn has_room_for_sidebar(&self) -> bool {
        // In a part of the window it is only there when it was asked for.
        let least = if self.is_part() && self.in_gallery() {
            ROOM_IN_PART
        } else {
            ROOM_FOR_SIDEBAR
        };

        self.wide >= least
    }

    fn shows_sidebar(&self) -> bool {
        self.sidebar && !self.focus && self.has_room_for_sidebar()
    }

    fn detail_corners(&self) -> [f32; 4] {
        let left = if self.focus || self.is_small() || (self.in_gallery() && !self.sidebar) {
            self.corner
        } else {
            0.
        };

        let right = if self.has_panel() { 0. } else { self.corner };

        self.round([0., 0., right, left])
    }

    /// Whether the comments or the shelf are at the right.
    fn has_panel(&self) -> bool {
        self.sticky.is_none()
            && (self.shows_gathered()
                || self.remarks.is_some()
                    && (self.form.is_some() || self.in_gallery() && self.reader.is_none()))
    }

    /// The corners of what is at the right, or alone in a small window.
    fn panel_corners(&self) -> [f32; 4] {
        let left = if self.is_small() { self.corner } else { 0. };

        self.round([0., 0., self.corner, left])
    }

    /// Where the list starts.
    fn list_left(&self) -> f32 {
        if self.shows_sidebar() { SIDEBAR } else { 0. }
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
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.sheet_moved(event, cx)
            || self.pen_moved(event, cx)
            || self.board_moved(event, window, cx)
        {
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
            Grab::Line {
                at,
                column,
                from,
                width,
            } => self.size_column(at, column, width + f32::from(event.position.x - from)),
            Grab::Picture {
                at,
                from,
                width,
                page,
                speed,
            } => self.size_picture(at, width + f32::from(event.position.x - from) * speed, page),
            Grab::Loose(held) => self.move_loose(held, event.position),
        }

        cx.notify();
    }

    fn let_go(&mut self, cx: &mut Context<Self>) {
        self.sheet_up(cx);
        self.pen_up(cx);
        self.board_up(cx);

        match self.grab.take() {
            Some(Grab::Pad { .. } | Grab::Column { .. }) => self.note_changed(cx),
            // One step to undo.
            Some(Grab::Line { .. } | Grab::Picture { .. } | Grab::Loose(_)) => {
                self.doc_changed(None, cx)
            }
            _ => {}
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

        if let Some(ui) = self.board_mut() {
            ui.refit(window, cx);
        }

        self.corner = if filled {
            0.
        } else {
            (look.radius - 1.).max(0.)
        };

        if !self.menu {
            self.menu_side = None;
        }

        self.measure(window);
        self.tend_reader(window, cx);
        self.note_words(cx);
        self.tidy_plots();
        self.tall = (f32::from(self.room(window).height) - 76.).max(200.);
        self.menu_tall = if self.sticky.is_some() {
            f32::from(window.viewport_size().height) - 16.
        } else {
            (f32::from(window.viewport_size().height) - 76.).max(200.)
        };

        // Without its menu there is nothing beside it either.
        let side = self.doc().and_then(|doc| doc.side);

        if !matches!(
            self.pop,
            Some(
                cards::Popup::Note(Some(_)) | cards::Popup::Sort(..) | cards::Popup::AsideSort(..)
            )
        ) && side.is_none()
        {
            self.beside.set(Bounds::default());
        }

        if side != Some(handle::Side::Size) {
            self.further.set(Bounds::default());
        }

        let detail = match self.prefs {
            Some(section) => self.prefs_page(section, cx),
            None if self.reader.is_some() => {
                self.undo_locked(window, cx);
                self.reader_page(window, cx)
            }
            None => self.detail(window, cx),
        };
        let remarks = (self.form.is_some() || self.in_gallery() && self.reader.is_none())
            .then(|| self.remarks_panel(cx))
            .flatten()
            .or_else(|| self.gathered_panel(cx));
        let root = div()
            .id("notebook")
            .track_focus(&self.focus_handle)
            .capture_key_down(cx.listener(Self::on_shortcut))
            .on_key_down(cx.listener(Self::on_key_down))
            .on_key_up(cx.listener(|this, event: &gpui::KeyUpEvent, _, cx| {
                this.board_key_up(&event.keystroke.key, cx);
            }))
            .on_any_mouse_down(|_, _, _| vault_session::touch())
            // A click anywhere in a part of the window gives it the keys.
            .capture_any_mouse_down(cx.listener(|this, _, window, cx| {
                if this.is_part() && !this.focus_handle.contains_focused(window, cx) {
                    window.focus(&this.focus_handle, cx);
                }
            }))
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| this.let_go(cx)),
            )
            // On anything that does not take files itself.
            .on_drop(
                cx.listener(|this, dropped: &gpui::ExternalPaths, window, cx| {
                    if this.form.is_none()
                        && let Some(path) = dropped.paths().first()
                    {
                        this.open_file(path.clone(), window, cx);
                    }
                }),
            )
            .relative()
            .size_full()
            .text_color(rgb(look.ink))
            .when_some(ui_font(cx), |this, font| this.font_family(font));

        let rim = if filled { 0. } else { look.radius };

        if self.covered {
            let covered = root
                .child(self.keep_place())
                .child(self.cover_page(rim, cx))
                .into_any_element();

            return self.with_parts(covered, cx);
        }

        let frame = corners(div(), self.round([rim; 4]))
            .flex()
            .flex_col()
            .size_full()
            .overflow_hidden()
            .when(!filled, |this| {
                // None beside another part: the seam is there.
                let [left, top, right, bottom] = self.edges;

                this.border_color(rgba(look.line2))
                    .when(left, gpui::Styled::border_l_1)
                    .when(top, gpui::Styled::border_t_1)
                    .when(right, gpui::Styled::border_r_1)
                    .when(bottom, gpui::Styled::border_b_1)
            })
            .map(|this| {
                if self.sticky.is_some() {
                    return this.child(detail);
                }

                // One of them at a time.
                let small = self.is_small();
                let remarked = small && remarks.is_some();
                let listed = !self.in_gallery()
                    && self.prefs.is_none()
                    && self.reader.is_none()
                    && if small {
                        !self.is_inside()
                    } else {
                        !self.focus
                    };

                this.child(self.topbar(window, cx))
                    .children(self.small_filter(window, cx))
                    .child(
                        div()
                            .flex_1()
                            .min_h_0()
                            .flex()
                            .children(self.side(cx))
                            .when(listed, |this| this.child(self.feed(cx)))
                            .when(!(remarked || small && listed), |this| {
                                this.child(
                                    corners(div(), self.detail_corners())
                                        .flex_1()
                                        .min_w_0()
                                        .h_full()
                                        .flex()
                                        .flex_col()
                                        .bg(rgb(look.canvas))
                                        .child(detail),
                                )
                            })
                            .children(remarks),
                    )
            });

        let own = root
            .child(self.keep_place())
            .child(frame)
            .children(self.drop_zone(cx))
            .children(self.small_plus(cx))
            .children(self.small_side(cx))
            .children(self.overlays(window, cx))
            .into_any_element();
        let edges = (!filled && self.host.is_none()).then(|| self.resize_edges());

        div()
            .relative()
            .size_full()
            .child(self.with_parts(own, cx))
            .children(edges.into_iter().flatten())
            .into_any_element()
    }
}

/// Open the window on `target`.
pub fn open_window(
    cx: &mut App,
    target: Target,
    done: impl FnOnce(Option<WindowHandle<Notebook>>, &mut App) + 'static,
) {
    let kept = shell_place::Kept::load();
    let bounds = kept.bounds(cx);

    open_with(
        cx,
        bounds,
        move |view, window, cx| {
            view.settle_home(kept, window, cx);
            view.show(target, window, cx);
        },
        done,
    );
}

/// Open a window that starts with `start`.
fn open_with(
    cx: &mut App,
    bounds: WindowBounds,
    start: impl FnOnce(&mut Notebook, &mut Window, &mut Context<Notebook>) + 'static,
    done: impl FnOnce(Option<WindowHandle<Notebook>>, &mut App) + 'static,
) {
    let settings = Settings::load_or_default();
    let options = WindowOptions {
        window_bounds: Some(bounds),
        titlebar: Some(TitlebarOptions {
            title: Some(shell_place::TITLE.into()),
            appears_transparent: true,
            traffic_light_position: None,
        }),
        window_decorations: Some(WindowDecorations::Client),
        window_background: crate::app::background_for(&settings),
        window_min_size: Some(size(px(shell_place::LEAST.0), px(shell_place::LEAST.1))),
        app_id: Some("aujar".into()),
        ..Default::default()
    };

    crate::window_open::open_window_then(
        cx,
        options,
        move |window, cx| {
            let view = cx.new(|cx| Notebook::new(window, cx));

            view.update(cx, |view, cx| start(view, window, cx));
            view
        },
        done,
    );
}
