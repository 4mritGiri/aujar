//! The list in the middle: notes and what is in the vault together, as rows or as cards.

use super::{Confirm, Grab, LIST_WIDTHS, Notebook, Page, library::Import, look::corners, when};
use crate::{
    secret_parts::kind_look,
    support::{leaks, text::first_chars, time::now_secs, vault_session},
    theme::rounded_px,
};
use aujar_config::NotesOrder;
use aujar_vault::{
    Address, Card, Item, Kind,
    generate::{self, Strength},
    notes::{self, Color, Note, NoteKind, Order, Place, kits},
};
use gpui::{
    AnyElement, App, Context, CursorStyle, FontWeight, MouseButton, MouseDownEvent, ObjectFit,
    SharedString, div, img, prelude::*, px, rgb, rgba,
};
use std::collections::{BTreeMap, HashMap};

/// What is open beside the menu under New.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum NewSide {
    Template,
    Import,
}

/// Rows drawn at first, and with each "Show more".
pub(super) const ROWS: usize = 120;

/// Notes in this folder are offered under New.
pub(super) const TEMPLATES: &str = "Templates";

/// The list's order; pinned things come first in each.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum Sort {
    #[default]
    Edited,
    Created,
    Title,
}

impl From<NotesOrder> for Sort {
    fn from(order: NotesOrder) -> Self {
        match order {
            NotesOrder::Edited => Self::Edited,
            NotesOrder::Created => Self::Created,
            NotesOrder::Title => Self::Title,
        }
    }
}

impl Sort {
    pub(super) const ALL: [Self; 3] = [Self::Edited, Self::Created, Self::Title];

    fn of(order: Order) -> Self {
        match order {
            Order::Edited => Self::Edited,
            Order::Created => Self::Created,
            Order::Title => Self::Title,
        }
    }

    pub(super) fn order(self) -> Order {
        match self {
            Self::Edited => Order::Edited,
            Self::Created => Order::Created,
            Self::Title => Order::Title,
        }
    }

    fn next(self) -> Self {
        match self {
            Self::Edited => Self::Created,
            Self::Created => Self::Title,
            Self::Title => Self::Edited,
        }
    }

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Edited => "Sorted by last edit",
            Self::Created => "Sorted by date created",
            Self::Title => "Sorted by title",
        }
    }
}

/// One thing in the list.
pub(super) struct Entry {
    pub id: String,
    pub kind: EntryKind,
    pub title: String,
    pub about: String,
    pub changed: u64,
    created: u64,
    pub pinned: bool,
    /// Done and all of its checklist.
    checks: (usize, usize),
    pub color: Color,
    badge: Option<&'static str>,
    /// Its reminder, and whether that came already.
    remind: Option<(String, bool)>,
    pub icon: &'static str,
    /// Its first picture.
    pub picture: Option<String>,
}

impl Entry {
    pub(super) fn of(note: &Note) -> Self {
        note_entry(note)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum EntryKind {
    Note,
    Login,
    Secure,
    Card,
    Address,
}

impl From<Kind> for EntryKind {
    fn from(kind: Kind) -> Self {
        match kind {
            Kind::Login => Self::Login,
            Kind::Note => Self::Secure,
            Kind::Card => Self::Card,
            Kind::Address => Self::Address,
        }
    }
}

impl EntryKind {
    /// Its icon, its name and its color.
    pub(super) fn look(self) -> (&'static str, &'static str, u32) {
        match self {
            Self::Note => ("icons/note.svg", "note", 0x10b981),
            Self::Login => ("icons/key.svg", "login", 0x4f8cff),
            Self::Secure => ("icons/shield.svg", "secure note", 0xf59e0b),
            Self::Card => ("icons/card.svg", "card", 0xec4899),
            Self::Address => ("icons/map-pin.svg", "address", 0x8b5cf6),
        }
    }
}

/// How many things each view has.
#[derive(Default)]
pub(super) struct Counts {
    notes: usize,
    pinned: usize,
    logins: usize,
    secure: usize,
    cards: usize,
    audit: usize,
    reminders: usize,
    archive: usize,
    trash: usize,
    /// By name, in order.
    pub labels: Vec<(String, usize)>,
    /// By path; those inside a folder count for it too.
    pub folders: Vec<(String, usize)>,
}

impl Counts {
    pub(super) fn of(&self, page: &Page) -> usize {
        match page {
            Page::All => self.notes + self.logins + self.secure + self.cards,
            Page::Pinned => self.pinned,
            Page::Notes => self.notes,
            Page::Logins => self.logins,
            Page::Secure => self.secure,
            Page::Cards => self.cards,
            Page::Audit => self.audit,
            Page::Reminders => self.reminders,
            Page::Archive => self.archive,
            Page::Trash => self.trash,
            Page::Folder(_) => 0,
            Page::Label(label) => self
                .labels
                .iter()
                .find(|(name, _)| name == label)
                .map_or(0, |(_, count)| *count),
        }
    }
}

/// `si\u{2022}\u{2022}\u{2022}@mail.example`: enough to recognise, not to read over a shoulder.
fn veiled(username: &str) -> String {
    if username.is_empty() {
        return String::new();
    }

    let (name, place) = match username.split_once('@') {
        Some((name, place)) => (name, format!("@{place}")),
        None => (username, String::new()),
    };
    let start: String = name.chars().take(2).collect();

    format!("{start}\u{2022}\u{2022}\u{2022}{place}")
}

/// How often each password is used.
fn uses<'a>(items: impl Iterator<Item = &'a Item>) -> HashMap<&'a str, usize> {
    let mut uses = HashMap::new();

    for item in items.filter(|item| !item.password.is_empty()) {
        *uses.entry(item.password.reveal()).or_default() += 1;
    }

    uses
}

/// What is wrong with an entry's password.
fn weakness(item: &Item, uses: &HashMap<&str, usize>) -> Option<&'static str> {
    let password = &item.password;

    if password.is_empty() {
        None
    } else if leaks::count(item) > 0 {
        Some("Leaked")
    } else if generate::strength(password.reveal()) == Strength::Weak {
        Some("Weak")
    } else if uses.get(password.reveal()).is_some_and(|count| *count > 1) {
        Some("Reused")
    } else {
        (generate::strength(password.reveal()) == Strength::Fair).then_some("Fair")
    }
}

fn note_entry(note: &Note) -> Entry {
    // A database and a board are never called by their first line.
    let titled = !note.title.trim().is_empty() || !note.kind.is_text();
    let words = note.words();
    let text = if titled || words.lines().count() > 1 {
        let skip = usize::from(!titled);

        read_lines(&words)
            .filter(|line| !line.is_empty())
            .skip(skip)
            .collect::<Vec<_>>()
            .join("\n")
    } else {
        String::new()
    };
    let about = if text.trim().is_empty() {
        note.checks
            .iter()
            .map(|check| check.text.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    } else {
        text
    };

    Entry {
        id: note.id.clone(),
        kind: EntryKind::Note,
        title: note_name(note),
        about: first_chars(about.trim(), 480),
        changed: note.updated,
        created: note.created,
        pinned: note.pinned,
        checks: (
            note.checks.iter().filter(|check| check.done).count(),
            note.checks.len(),
        ),
        color: note.color,
        badge: None,
        remind: super::reminders::said(note, now_secs()).map(|said| (said, note.rang.is_some())),
        icon: super::notes::kind_icon(note.kind),
        picture: note.first_picture().map(str::to_owned),
    }
}

/// Something with a title: what it is, its id and the title.
pub(super) type Named = (EntryKind, String, String);

pub(super) fn note_name(note: &Note) -> String {
    first_chars(&unmarked(note.heading()), 80)
}

/// The lines of a text without their marks, and its formulas in letters.
fn read_lines(text: &str) -> impl Iterator<Item = String> {
    let mut math = false;

    text.lines().map(move |line| {
        if line.trim() == "$$" {
            math = !math;
            String::new()
        } else if math {
            notes::blocks::math(line.trim())
        } else {
            unmarked(line)
        }
    })
}

/// A line without its Markdown marks, for the list. Nothing is left of one that is only marks.
fn unmarked(line: &str) -> String {
    let line = line.trim();
    let ruled = line.contains("--") && line.chars().all(|c| matches!(c, '|' | '-' | ':' | ' '));

    let callout = line.starts_with("> [!") && line.ends_with(']');

    if ruled || callout || notes::shape::is_note(line) || line.starts_with("```") || line == "$$" {
        return String::new();
    }

    let mut line = if let Some(cells) = line.strip_prefix('|') {
        // A row of a table reads as its cells.
        cells
            .split('|')
            .map(str::trim)
            .filter(|cell| !cell.is_empty())
            .collect::<Vec<_>>()
            .join(" \u{b7} ")
            .replace("<br>", " ")
    } else {
        let line = line.trim_start_matches(['#', '>']).trim();
        let line = ["- ", "* ", "+ "]
            .iter()
            .find_map(|mark| line.strip_prefix(mark))
            .unwrap_or(line);

        ["[ ] ", "[x] ", "[X] "]
            .iter()
            .find_map(|mark| line.strip_prefix(mark))
            .unwrap_or(line)
            .to_owned()
    };

    line = formulas(&line);

    unlinked(&crate::text_area::without_marks(&line))
}

/// A text as one reads it, without Markdown's marks.
pub(super) fn plain(text: &str) -> String {
    let mut out: Vec<String> = Vec::new();

    for read in read_lines(text) {
        // Neither what was only marks nor empty lines in a row leave more than one.
        if !read.is_empty() || out.last().is_some_and(|last| !last.is_empty()) {
            out.push(read);
        }
    }

    out.join("\n")
}

/// `$x^2$` in the letters there are for it.
fn formulas(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut rest = line;

    while let Some(at) = rest.find('$') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];

        let length = crate::formula::inline(rest).unwrap_or(1);

        if length > 2 {
            out.push_str(&notes::blocks::math(&rest[1..length - 1]));
        } else {
            out.push('$');
        }

        rest = &rest[length.max(1)..];
    }

    out + rest
}

/// `[[Title|words]]`, `[words](address)` and `![words](file)` read as the words.
fn unlinked(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut rest = line;

    while let Some(at) = rest.find('[') {
        let (before, link) = rest.split_at(at);

        if let Some((words, after)) = link
            .strip_prefix("[[")
            .and_then(|link| link.split_once("]]"))
        {
            out.push_str(before);
            out.push_str(words.split_once('|').map_or(words, |(_, words)| words));
            rest = after;
        } else if let Some((words, after)) = link[1..]
            .split_once("](")
            .filter(|(words, _)| !words.contains(['[', ']']))
            .and_then(|(words, after)| Some((words, after.split_once(')')?.1)))
        {
            out.push_str(before.strip_suffix('!').unwrap_or(before));
            out.push_str(words);
            rest = after;
        } else {
            out.push_str(before);
            out.push('[');
            rest = &link[1..];
        }
    }

    out + rest
}

impl Notebook {
    /// Everything outside the Trash: notes, and what is in the vault while it is unlocked.
    pub(super) fn named(&self) -> Vec<Named> {
        let mut named: Vec<Named> = self
            .notes
            .all()
            .iter()
            .filter(|note| note.place != Place::Trash)
            .map(|note| (EntryKind::Note, note.id.clone(), note_name(note)))
            .collect();

        vault_session::read(|vault| {
            named.extend(
                vault
                    .items()
                    .map(|item| (item.kind.into(), item.id.clone(), item.title.clone())),
            );
        });
        named
    }

    pub(super) fn find_title(&self, title: &str) -> Option<(EntryKind, String)> {
        let title = notes::link_target(title).to_lowercase();

        self.named()
            .into_iter()
            .find(|(_, _, name)| name.trim().to_lowercase() == title)
            .map(|(kind, id, _)| (kind, id))
    }

    /// The titles each thing links to, by its id, in lower case.
    pub(super) fn links_of(&self) -> HashMap<String, Vec<String>> {
        let lower = |links: Vec<String>| -> Vec<String> {
            links.into_iter().map(|link| link.to_lowercase()).collect()
        };
        let mut links: HashMap<String, Vec<String>> = self
            .notes
            .all()
            .iter()
            .map(|note| (note.id.clone(), lower(note.links())))
            .collect();

        vault_session::read(|vault| {
            links.extend(vault.items().map(|item| {
                let found = notes::links(item.notes.reveal())
                    .map(str::to_owned)
                    .collect();

                (item.id.clone(), lower(found))
            }));
        });
        links
    }

    /// What links to `title`, other than the thing itself.
    pub(super) fn linked_from(&self, id: Option<&str>, title: &str) -> Vec<Named> {
        let title = title.trim().to_lowercase();

        if title.is_empty() {
            return Vec::new();
        }

        let links = self.links_of();

        self.named()
            .into_iter()
            .filter(|(_, from, _)| {
                Some(from.as_str()) != id
                    && links.get(from).is_some_and(|links| links.contains(&title))
            })
            .collect()
    }

    pub(super) fn counts(&self) -> Counts {
        let mut counts = Counts::default();
        let mut labels: BTreeMap<(String, String), usize> = BTreeMap::new();
        let mut label = |label: &String| {
            *labels
                .entry((label.to_lowercase(), label.clone()))
                .or_default() += 1;
        };

        for note in self.notes.all() {
            match note.place {
                Place::Notes => counts.notes += 1,
                Place::Archive => counts.archive += 1,
                Place::Trash => {
                    counts.trash += 1;
                    continue;
                }
            }

            counts.pinned += usize::from(note.pinned);
            counts.reminders += usize::from(note.has_reminder());
            note.labels.iter().for_each(&mut label);
        }

        vault_session::read(|vault| {
            let uses = uses(vault.items());

            counts.trash += vault.trash().count();

            for item in vault.items() {
                match item.kind {
                    Kind::Login => counts.logins += 1,
                    Kind::Note => counts.secure += 1,
                    Kind::Card | Kind::Address => counts.cards += 1,
                }

                counts.pinned += usize::from(item.favorite);
                counts.audit += usize::from(weakness(item, &uses).is_some());
                item.labels.iter().for_each(&mut label);
            }
        });

        counts.folders = self
            .notes
            .folders()
            .into_iter()
            .map(|folder| {
                let notes = self.notes.all().iter();
                let count = notes
                    .filter(|note| note.place != Place::Trash && note.is_in(&folder))
                    .count();

                (folder, count)
            })
            .collect();
        counts.labels = labels
            .into_iter()
            .map(|((_, name), count)| (name, count))
            .collect();
        counts
    }

    /// Notes outside the Trash that match and are to be kept.
    pub(super) fn kept_notes(&self, query: &str, keep: &dyn Fn(&Note) -> bool) -> Vec<&Note> {
        let mut found = self.notes.search(Place::Notes, query);

        found.extend(self.notes.search(Place::Archive, query));
        found.retain(|note| keep(note));
        found
    }

    fn page_notes(&self, query: &str) -> Vec<&Note> {
        let kept = |keep: &dyn Fn(&Note) -> bool| self.kept_notes(query, keep);

        match &self.page {
            Page::All | Page::Notes => self.notes.search(Place::Notes, query),
            Page::Pinned => kept(&|note| note.pinned),
            Page::Reminders => kept(&|note| note.has_reminder()),
            // Beside its folders are only the notes directly in it.
            Page::Folder(folder) if self.gallery && query.trim().is_empty() => {
                kept(&|note| note.folder == *folder)
            }
            Page::Folder(folder) => kept(&|note| folder.is_empty() || note.is_in(folder)),
            Page::Label(label) => kept(&|note| note.labels.contains(label)),
            Page::Archive => self.notes.search(Place::Archive, query),
            Page::Trash => self.notes.search(Place::Trash, query),
            Page::Logins | Page::Secure | Page::Cards | Page::Audit => Vec::new(),
        }
    }

    /// The order of the notes directly in `folder`: its own, or that of all.
    pub(super) fn sort_in(&self, folder: &str) -> Sort {
        self.notes.folder_order(folder).map_or(self.sort, Sort::of)
    }

    /// Show the notes here in another order. A folder with an order of its own keeps to that.
    pub(super) fn sort_by(&mut self, sort: Sort) {
        match &self.page {
            Page::Folder(folder) if self.notes.folder_order(folder).is_some() => {
                let sorted = self.notes.order_folder(folder, Some(sort.order()));

                self.report(sorted.map_err(|error| error.to_string()));
            }
            _ => self.sort = sort,
        }
    }

    /// The order of what is shown now.
    pub(super) fn sorted(&self) -> Sort {
        match &self.page {
            Page::Folder(folder) => self.sort_in(folder),
            _ => self.sort,
        }
    }

    /// What this view lists: pinned first, then the newest. Reminders by when they come.
    pub(super) fn entries(&self, cx: &App) -> Vec<Entry> {
        let query = self.search.read(cx).text();
        let mut notes = self.page_notes(query);

        if self.page == Page::Reminders {
            // Those that wait for an answer first.
            notes.sort_by_key(|note| (note.rang.is_none(), note.next_reminder()));
        }

        let mut entries: Vec<Entry> = notes.into_iter().map(note_entry).collect();

        vault_session::read(|vault| {
            let uses = uses(vault.items());
            let trash = self.page == Page::Trash;
            let items: Vec<&Item> = if trash {
                vault.trash().filter(|item| item.matches(query)).collect()
            } else {
                vault.search(query)
            };

            entries.extend(items.into_iter().filter_map(|item| {
                let badge = weakness(item, &uses);
                let listed = match &self.page {
                    Page::All | Page::Trash => true,
                    Page::Pinned => item.favorite,
                    Page::Logins => item.kind == Kind::Login,
                    Page::Secure => item.kind == Kind::Note,
                    Page::Cards => matches!(item.kind, Kind::Card | Kind::Address),
                    Page::Audit => badge.is_some(),
                    Page::Label(label) => item.labels.contains(label),
                    Page::Notes | Page::Folder(_) | Page::Reminders | Page::Archive => false,
                };

                listed.then(|| Entry {
                    id: item.id.clone(),
                    kind: item.kind.into(),
                    title: item.title.clone(),
                    about: match item.kind {
                        Kind::Login => veiled(&item.username),
                        Kind::Note => "Encrypted note".to_owned(),
                        Kind::Card => item.card.as_ref().map(Card::name).unwrap_or_default(),
                        Kind::Address => item
                            .address
                            .as_ref()
                            .map(Address::about)
                            .unwrap_or_default(),
                    },
                    changed: item.updated,
                    created: item.created,
                    pinned: item.favorite,
                    checks: (0, 0),
                    color: Color::Default,
                    badge,
                    remind: None,
                    icon: kind_look(item.kind).0,
                    picture: None,
                })
            }));
        });

        if self.page != Page::Reminders {
            let sort = self.sorted();

            entries.sort_by(|a, b| {
                let order = match sort {
                    Sort::Edited => b.changed.cmp(&a.changed),
                    Sort::Created => b.created.cmp(&a.created),
                    Sort::Title => a.title.to_lowercase().cmp(&b.title.to_lowercase()),
                };

                b.pinned.cmp(&a.pinned).then(order)
            });
        }

        entries
    }

    /// Enter in the filter: the first thing listed.
    pub(super) fn open_first(&mut self, window: &mut gpui::Window, cx: &mut Context<Self>) {
        if let Some(entry) = self.entries(cx).into_iter().next() {
            self.open_entry(entry.kind, &entry.id, window, cx);
        }
    }

    pub(super) fn open_entry(
        &mut self,
        kind: EntryKind,
        id: &str,
        window: &mut gpui::Window,
        cx: &mut Context<Self>,
    ) {
        if self.sticky.is_some() {
            let target = if kind == EntryKind::Note {
                super::Target::Note(id.to_owned())
            } else {
                super::Target::VaultItem(id.to_owned())
            };

            self.show_in_window(target, cx);
        } else if kind == EntryKind::Note {
            self.open_note(id, window, cx);
        } else {
            self.open_item(id, window, cx);
        }
    }

    fn is_open(&self, entry: &Entry) -> bool {
        if entry.kind == EntryKind::Note {
            self.form
                .as_ref()
                .is_some_and(|form| form.id() == Some(entry.id.as_str()))
        } else {
            self.vault.selected() == Some(entry.id.as_str())
        }
    }

    // ---- Drawing ---------------------------------------------------------------------------

    /// An entry's tile: its first letter, or what it is.
    pub(super) fn tile(&self, title: &str, kind: Kind, side: f32) -> AnyElement {
        if kind == Kind::Login {
            return crate::secret_parts::letter_tile(title, side).into_any_element();
        }

        rounded_px(div(), side * 0.27)
            .size(px(side))
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgba(self.look.fill2))
            .child(self.icon(kind_look(kind).0, side * 0.48, self.look.ink2))
            .into_any_element()
    }

    /// The picture of a note over its card, `high` pixels.
    pub(super) fn entry_picture(
        &self,
        entry: &Entry,
        high: f32,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let small = self.small_of(entry.picture.as_ref()?, cx);

        Some(
            rounded_px(div(), 7.)
                .flex_shrink_0()
                .w_full()
                .h(px(high))
                .mb(px(9.))
                .overflow_hidden()
                .flex()
                .items_center()
                .justify_center()
                .bg(rgba(self.look.fill2))
                .child(match small {
                    Some(file) => img(file)
                        .size_full()
                        .object_fit(ObjectFit::Cover)
                        .rounded(px(7.))
                        .into_any_element(),
                    None => self
                        .icon("icons/image.svg", 20., self.look.ink3)
                        .into_any_element(),
                })
                .into_any_element(),
        )
    }

    fn entry_tile(&self, entry: &Entry, cx: &mut Context<Self>) -> AnyElement {
        let small = entry
            .picture
            .as_ref()
            .and_then(|path| self.small_of(path, cx));

        if let Some(file) = small {
            return img(file)
                .size(px(32.))
                .flex_shrink_0()
                .object_fit(ObjectFit::Cover)
                .rounded(px(9.))
                .into_any_element();
        }

        match entry.kind {
            EntryKind::Login => self.tile(&entry.title, Kind::Login, 32.),
            EntryKind::Secure => self.tile(&entry.title, Kind::Note, 32.),
            EntryKind::Card => self.tile(&entry.title, Kind::Card, 32.),
            EntryKind::Address => self.tile(&entry.title, Kind::Address, 32.),
            EntryKind::Note => rounded_px(div(), 9.)
                .size(px(32.))
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_center()
                .bg(self.look.tint(entry.color).unwrap_or(rgba(self.look.fill2)))
                .child(self.icon(entry.icon, 15., self.look.ink2))
                .into_any_element(),
        }
    }

    fn progress(&self, (done, all): (usize, usize)) -> Option<AnyElement> {
        let look = self.look;

        (all > 0).then(|| {
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .pt(px(4.))
                .text_size(px(11.))
                .text_color(rgb(look.ink3))
                .child(
                    div()
                        .w(px(52.))
                        .h(px(3.))
                        .rounded_full()
                        .bg(rgba(look.fill2))
                        .child(
                            div()
                                .h_full()
                                .rounded_full()
                                .w(px(52. * done as f32 / all as f32))
                                .bg(rgb(look.accent)),
                        ),
                )
                .child(format!("{done}/{all}"))
                .into_any_element()
        })
    }

    fn badge(&self, text: &'static str) -> gpui::Div {
        let color = if text == "Leaked" {
            self.look.bad
        } else {
            self.look.warn
        };

        rounded_px(div(), 4.)
            .flex_shrink_0()
            .px(px(5.))
            .text_size(px(10.))
            .line_height(px(15.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(rgb(color))
            .bg(rgba((color << 8) | 0x2b))
            .child(text)
    }

    /// When it reminds, where that matters: among the reminders, or when it came.
    pub(super) fn entry_reminder(&self, entry: &Entry) -> Option<AnyElement> {
        let (said, came) = entry
            .remind
            .as_ref()
            .filter(|(_, came)| *came || self.page == Page::Reminders)?;
        let color = if *came {
            self.look.warn
        } else {
            self.look.ink2
        };

        Some(
            div()
                .flex()
                .items_center()
                .gap(px(5.))
                .text_size(px(11.5))
                .text_color(rgb(color))
                .child(self.icon("icons/clock.svg", 11., color))
                .child(div().min_w_0().truncate().child(said.clone()))
                .into_any_element(),
        )
    }

    fn row(&self, entry: Entry, now: u64, cx: &mut Context<Self>) -> AnyElement {
        let look = self.look;
        let on = self.is_open(&entry);
        let (kind, id) = (entry.kind, entry.id.clone());

        rounded_px(div(), 9.)
            .id(SharedString::from(format!("row-{id}")))
            .flex()
            .flex_shrink_0()
            .gap(px(10.))
            .p(px(9.))
            .mb(px(2.))
            .cursor_pointer()
            .border_1()
            .border_color(rgba(if on { (look.accent << 8) | 0x48 } else { 0 }))
            .when(on, |this| this.bg(rgba(look.selected)))
            .when(!on, |this| {
                this.hover(move |style| style.bg(rgba(look.fill)))
            })
            .child(self.entry_tile(&entry, cx))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(5.))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .text_size(px(13.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(entry.title.clone()),
                            )
                            .when(entry.pinned, |this| {
                                this.child(self.icon("icons/pin.svg", 12., look.ink3))
                            })
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .text_size(px(11.))
                                    .text_color(rgb(look.ink3))
                                    .child(when::short(entry.changed, now)),
                            ),
                    )
                    .children(self.entry_reminder(&entry))
                    .when(!entry.about.is_empty() || entry.badge.is_some(), |this| {
                        this.child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.))
                                .child(
                                    self.dim(entry.about.replace('\n', " "))
                                        .min_w_0()
                                        .line_height(px(18.))
                                        .line_clamp(2),
                                )
                                .children(entry.badge.map(|badge| self.badge(badge))),
                        )
                    })
                    .children(self.progress(entry.checks)),
            )
            .on_click(cx.listener(move |this, _, window, cx| {
                this.open_entry(kind, &id, window, cx);
            }))
            .into_any_element()
    }

    fn card(&self, entry: Entry, cx: &mut Context<Self>) -> AnyElement {
        let look = self.look;
        let on = self.is_open(&entry);
        let (kind, id) = (entry.kind, entry.id.clone());

        rounded_px(div(), 12.)
            .id(SharedString::from(format!("card-{id}")))
            .w_full()
            .p(px(11.))
            .overflow_hidden()
            .cursor_pointer()
            .border_1()
            .border_color(if on {
                rgb(look.accent)
            } else {
                rgba(look.line2)
            })
            .bg(look.tint(entry.color).unwrap_or(rgb(look.raise)))
            .when(!on, |this| {
                this.hover(move |style| style.border_color(rgba((look.accent << 8) | 0x88)))
            })
            .children(self.entry_picture(&entry, 110., cx))
            .child(
                div()
                    .flex()
                    .items_start()
                    .gap(px(5.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .line_clamp(2)
                            .text_size(px(13.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(entry.title.clone()),
                    )
                    .when(entry.pinned, |this| {
                        this.child(self.icon("icons/pin.svg", 12., look.ink3))
                    }),
            )
            .when(!entry.about.is_empty(), |this| {
                this.child(
                    self.dim(entry.about.clone())
                        .pt(px(3.))
                        .line_height(px(18.))
                        .max_h(px(75.))
                        .overflow_hidden(),
                )
            })
            .children(
                entry
                    .badge
                    .map(|badge| div().flex().pt(px(6.)).child(self.badge(badge))),
            )
            .children(self.progress(entry.checks))
            .on_click(cx.listener(move |this, _, window, cx| {
                this.open_entry(kind, &id, window, cx);
            }))
            .into_any_element()
    }

    /// A row that says the vault's entries are missing here because it is locked.
    fn locked_row(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let look = self.look;
        let mixed = matches!(
            self.page,
            Page::All | Page::Pinned | Page::Label(_) | Page::Trash
        );

        (mixed && vault_session::exists() && !vault_session::is_unlocked()).then(|| {
            rounded_px(div(), 9.)
                .id("locked-row")
                .flex()
                .items_center()
                .flex_shrink_0()
                .gap(px(10.))
                .p(px(9.))
                .mb(px(4.))
                .cursor_pointer()
                .border_1()
                .border_color(rgba(look.line))
                .hover(move |style| style.bg(rgba(look.fill)))
                .child(self.icon("icons/lock.svg", 15., look.ink3))
                .child(self.dim("Vault locked. Unlock to see its entries here"))
                .on_click(cx.listener(|this, _, window, cx| this.start_unlocking(window, cx)))
                .into_any_element()
        })
    }

    /// The list's width. Cards need room for two columns.
    pub(super) fn list_px(&self) -> f32 {
        let least = if self.grid {
            360.
        } else {
            *LIST_WIDTHS.start()
        };

        self.list_width.clamp(least, *LIST_WIDTHS.end())
    }

    pub(super) fn feed(&self, cx: &mut Context<Self>) -> AnyElement {
        let look = self.look;
        let small = self.is_small();
        let now = now_secs();
        let entries = self.entries(cx);
        let count = entries.len();
        let filtered = !self.search.read(cx).text().is_empty();
        let locked = self.page.is_vault() && !vault_session::is_unlocked();
        let shown = entries.into_iter().take(self.shown);
        let list = if count == 0 {
            let empty = match &self.page {
                _ if filtered => "Nothing matches",
                _ if locked && !vault_session::exists() => "There is no vault yet",
                _ if locked => "The vault is locked",
                Page::Audit => "Every password is fine",
                Page::Pinned => "What you pin shows up here",
                Page::Reminders => "Notes with a reminder show up here",
                Page::Archive => "Archived notes show up here",
                Page::Trash => "The Trash is empty. Things stay here for 7 days",
                _ => "Nothing here yet",
            };

            self.dim(empty).px_5().py_12().text_center()
        } else if self.grid {
            let mut columns: [Vec<AnyElement>; 2] = [Vec::new(), Vec::new()];

            for (index, entry) in shown.enumerate() {
                columns[index % 2].push(self.card(entry, cx));
            }

            div()
                .flex()
                .items_start()
                .gap(px(10.))
                .p(px(4.))
                .children(columns.map(|cards| {
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(10.))
                        .children(cards)
                }))
        } else {
            let rows: Vec<AnyElement> = shown.map(|entry| self.row(entry, now, cx)).collect();

            div().flex().flex_col().children(rows)
        };
        let width = self.list_px();

        let left = if self.shows_sidebar() {
            0.
        } else {
            self.corner
        };
        // All of a small window is the list's.
        let right = if small { self.corner } else { 0. };

        corners(div(), self.round([0., 0., right, left]))
            .relative()
            .map(|this| match small {
                true => this.flex_1().min_w_0(),
                false => this.w(px(width)).flex_shrink_0(),
            })
            .h_full()
            .flex()
            .flex_col()
            .bg(rgb(look.pane))
            .when(!small, |this| this.border_r_1())
            .border_color(rgba(look.line))
            .child(self.feed_head(count, cx))
            .children(self.folder_bar(cx))
            .child(
                div()
                    .id("feed")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .p_2()
                    .children(self.locked_row(cx))
                    .child(list)
                    .when(count > self.shown, |this| {
                        this.child(
                            div().flex().justify_center().py_3().child(
                                self.button(
                                    "more-rows",
                                    format!("Show more ({} left)", count - self.shown),
                                    false,
                                )
                                .on_click(cx.listener(
                                    |this, _, _, cx| {
                                        this.shown += ROWS;
                                        cx.notify();
                                    },
                                )),
                            ),
                        )
                    })
                    // Under the round button.
                    .when(small, |this| this.pb(px(84.))),
            )
            .when(!small, |this| {
                this.child(
                    div()
                        .id("feed-grab")
                        .absolute()
                        .right(px(-4.))
                        .top_0()
                        .bottom_0()
                        .w(px(8.))
                        .cursor(CursorStyle::ResizeLeftRight)
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                                this.grab = Some(Grab::List {
                                    from: event.position.x,
                                    width,
                                });
                                cx.stop_propagation();
                            }),
                        ),
                )
            })
            .into_any_element()
    }

    fn feed_head(&self, count: usize, cx: &mut Context<Self>) -> AnyElement {
        let look = self.look;

        div()
            .flex()
            .items_center()
            .gap_2()
            .flex_shrink_0()
            .h(px(48.))
            .pl(px(14.))
            .pr(px(10.))
            .border_b_1()
            .border_color(rgba(look.line))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(14.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(self.page.title()),
            )
            .children(self.head_buttons(cx))
            .map(|this| {
                if self.page != Page::Trash {
                    // A small window has a round one.
                    return this.when(!self.is_small(), |this| this.child(self.new_button(cx)));
                }

                this.when(count > 0, |this| {
                    this.child(
                        self.danger_button("empty-trash", "Empty")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.ask(Confirm::EmptyTrash, window, cx);
                            })),
                    )
                })
            })
            .into_any_element()
    }

    /// Over a list or a folder: rename it, its order, and how it is shown.
    pub(super) fn head_buttons(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let look = self.look;
        let folders = matches!(self.page, Page::Folder(_));
        let gallery = self.in_gallery();
        // Its own look, and whether it is one of folders with all the room.
        let layout = |id: &'static str, icon: &'static str, way: (bool, bool)| {
            let on = way == (gallery, self.grid && !gallery);

            rounded_px(div(), 5.)
                .id(id)
                .w(px(26.))
                .h(px(22.))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .when(on, |this| this.bg(rgb(look.raise)))
                .child(self.icon(icon, 14., if on { look.ink } else { look.ink2 }))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if folders {
                        this.gallery = way.0;
                    }

                    if !way.0 {
                        this.grid = way.1;
                    }

                    cx.notify();
                }))
        };
        let layouts = rounded_px(div(), 7.)
            .flex()
            .flex_shrink_0()
            .p(px(2.))
            .bg(rgba(look.fill2))
            .when(folders, |this| {
                this.child(layout("as-folders", "icons/folder.svg", (true, false)))
            })
            .child(layout("as-list", "icons/list.svg", (false, false)))
            .child(layout("as-cards", "icons/grid.svg", (false, true)));
        let mut buttons = Vec::new();

        if folders && self.page != Page::Folder(String::new()) {
            buttons.push(
                self.icon_button(
                    "folder-edit",
                    "icons/pen.svg",
                    "Rename, move or remove this folder",
                    self.folder_edit.is_some(),
                )
                .on_click(cx.listener(|this, _, window, cx| this.edit_folder(window, cx)))
                .into_any_element(),
            );
        }

        if self.page != Page::Reminders {
            buttons.push(
                self.icon_button("sort", "icons/sort.svg", self.sorted().label(), false)
                    .on_click(cx.listener(|this, _, _, cx| {
                        let next = this.sorted().next();

                        this.sort_by(next);
                        this.say(next.label());
                        cx.notify();
                    }))
                    .into_any_element(),
            );
        }

        buttons.push(layouts.into_any_element());
        buttons
    }

    /// "New", and beside it the menu with everything else.
    pub(super) fn new_button(&self, cx: &mut Context<Self>) -> AnyElement {
        let look = self.look;
        let login = self.page.is_vault();
        let kind = match self.page {
            Page::Secure => Some(Kind::Note),
            Page::Cards => Some(Kind::Card),
            _ => None,
        };
        let gallery = self.in_gallery();
        let part = |id: &'static str, radii: [f32; 4]| {
            corners(div(), radii)
                .id(id)
                .h(px(28.))
                .flex()
                .items_center()
                .gap(px(4.))
                .cursor_pointer()
                .bg(rgb(look.accent))
                .text_color(rgb(look.on_accent))
                .text_size(px(13.))
                .font_weight(FontWeight::MEDIUM)
                .hover(|style| style.opacity(0.9))
        };

        rounded_px(div(), 7.)
            .flex()
            .flex_shrink_0()
            .overflow_hidden()
            .child(
                part("new", [7., 0., 0., 7.])
                    .pl(px(7.))
                    .pr(px(9.))
                    .child(self.icon("icons/plus.svg", 14., look.on_accent))
                    .child("New")
                    .on_click(cx.listener(move |this, _, window, cx| {
                        if let Some(kind) = kind {
                            this.new_item(kind, window, cx);
                        } else if gallery {
                            this.new_note(NoteKind::Document, window, cx);
                        } else {
                            this.create(login, window, cx);
                        }
                    })),
            )
            .child(div().w(px(1.)).bg(rgba(0xffffff4d)))
            .child(
                part("new-more", [0., 7., 7., 0.])
                    .px(px(5.))
                    .child(self.icon("icons/chevron-down.svg", 14., look.on_accent))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.menu = !this.menu;
                        cx.notify();
                    })),
            )
            .into_any_element()
    }

    /// The menu under New, above all panes. `right` is where the button ends.
    pub(super) fn new_menu(&self, right: f32, cx: &mut Context<Self>) -> AnyElement {
        type Act = fn(&mut Notebook, &mut gpui::Window, &mut Context<Notebook>);

        let look = self.look;
        let left = (right - 260.).max(8.);
        let row = |label: SharedString, icon: &'static str, color: u32, key: &'static str| {
            rounded_px(div(), 6.)
                .id(label.clone())
                .flex()
                .items_center()
                .flex_shrink_0()
                .gap_2()
                .h(px(29.))
                .px_2()
                .cursor_pointer()
                .text_size(px(13.))
                .hover(move |style| style.bg(rgba(look.selected)))
                .child(self.icon(icon, 15., color))
                .child(div().flex_1().min_w_0().truncate().child(label))
                .when(!key.is_empty(), |this| this.child(self.key(key)))
        };
        let kinds = NoteKind::ALL.map(|kind| {
            let key = if kind == NoteKind::Markdown {
                "Ctrl+N"
            } else {
                ""
            };

            row(
                kind.label().into(),
                super::notes::kind_icon(kind),
                super::notes::kind_color(kind),
                key,
            )
            .on_click(cx.listener(move |this, _, window, cx| this.new_note(kind, window, cx)))
            .into_any_element()
        });
        let folder = row("Folder".into(), "icons/folder.svg", 0xd99a2b, "")
            .on_click(cx.listener(|this, _, window, cx| {
                this.menu = false;
                this.new_folder(window, cx);
            }))
            .into_any_element();
        let files: [(&'static str, &'static str, u32, Act); 2] = [
            ("PDF", "icons/pdf.svg", 0xe05252, |this, window, cx| {
                this.new_pdf(window, cx);
            }),
            (
                "Open a File\u{2026}",
                "icons/book.svg",
                look.ink2,
                |this, window, cx| this.choose_file(window, cx),
            ),
        ];
        let files = files.map(|(label, icon, color, act)| {
            row(label.into(), icon, color, "")
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.menu = false;
                    act(this, window, cx);
                    cx.notify();
                }))
                .into_any_element()
        });
        let vault: [(&'static str, &'static str, &'static str, Act); 4] = [
            (
                "Login",
                "icons/key.svg",
                "Ctrl+Shift+N",
                |this, window, cx| this.create(true, window, cx),
            ),
            ("Secure Note", "icons/shield.svg", "", |this, window, cx| {
                this.new_item(Kind::Note, window, cx)
            }),
            ("Card", "icons/card.svg", "", |this, window, cx| {
                this.new_item(Kind::Card, window, cx)
            }),
            ("Address", "icons/map-pin.svg", "", |this, window, cx| {
                this.new_item(Kind::Address, window, cx)
            }),
        ];
        let vault = vault.map(|(label, icon, key, act)| {
            row(label.into(), icon, look.ink2, key)
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.menu = false;
                    act(this, window, cx);
                    cx.notify();
                }))
                .into_any_element()
        });
        // Beside the menu where there is more room.
        let at_left = left > 310.;
        let sides = [
            (
                NewSide::Template,
                "From Template",
                "icons/duplicate.svg",
                230.,
            ),
            (NewSide::Import, "Import", "icons/download.svg", 290.),
        ]
        .map(|(side, label, icon, wide)| {
            let open = self.menu_side == Some(side);
            let show = move |this: &mut Self, cx: &mut Context<Self>| {
                if this.menu_side != Some(side) {
                    this.menu_side = Some(side);
                    cx.notify();
                }
            };

            row(label.into(), icon, look.ink2, "")
                .relative()
                .when(open, |this| this.bg(rgba(look.selected)))
                .child(self.icon("icons/chevron-right.svg", 13., look.ink3))
                .on_hover(cx.listener(move |this, over: &bool, _, cx| {
                    if *over {
                        show(this, cx);
                    }
                }))
                .on_click(cx.listener(move |this, _, _, cx| show(this, cx)))
                .when(open, |this| {
                    let rows = match side {
                        NewSide::Template => self.template_rows(cx),
                        NewSide::Import => self.import_rows(cx),
                    };

                    this.child(self.beside_at(at_left, wide, rows))
                })
                .into_any_element()
        });
        let menu = self
            .raised(12.)
            .id("new-menu")
            .absolute()
            .map(|this| match self.is_small() {
                true => this.right(px(20.)).bottom(px(84.)),
                false => this.top(px(88.)).left(px(left)),
            })
            .w(px(260.))
            .max_h(gpui::relative(0.85))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .p(px(5.))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .children(kinds)
            .child(folder)
            .child(self.menu_line())
            .children(files)
            .child(self.menu_line())
            .children(vault)
            .child(self.menu_line())
            .children(sides);

        // Under the menu, everything: a click beside it closes it and does nothing else.
        div()
            .absolute()
            .inset_0()
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.menu = false;
                    cx.notify();
                }),
            )
            .child(menu)
            .into_any_element()
    }

    /// The notes and folders in the folder of templates.
    fn template_rows(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let look = self.look;
        let folders = self.notes.folders();
        let mut rows: Vec<AnyElement> = super::home::inside(&folders, TEMPLATES)
            .into_iter()
            .take(8)
            .enumerate()
            .map(|(index, path)| {
                let path = path.to_owned();

                self.menu_row_colored(
                    format!("folder-template-{index}"),
                    ("icons/folder.svg", 0xd99a2b),
                    Page::Folder(path.clone()).title(),
                )
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.menu = false;
                    this.use_folder(&path, window, cx);
                }))
                .into_any_element()
            })
            .collect();

        rows.extend(
            self.notes
                .all()
                .iter()
                .filter(|note| note.place == Place::Notes && note.folder == TEMPLATES)
                .take(12)
                .enumerate()
                .map(|(index, note)| {
                    let id = note.id.clone();

                    self.menu_row_colored(
                        format!("template-{index}"),
                        (
                            super::notes::kind_icon(note.kind),
                            super::notes::kind_color(note.kind),
                        ),
                        note_name(note),
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.menu = false;
                        this.use_template(&id, window, cx);
                    }))
                    .into_any_element()
                }),
        );

        let has_own = !rows.is_empty();

        for (index, kit) in kits::chosen(&self.settings.notes.kits)
            .into_iter()
            .enumerate()
        {
            if has_own || index > 0 {
                rows.push(self.menu_line());
            }

            rows.push(
                self.dim(kit.name)
                    .px_2()
                    .pt(px(4.))
                    .pb(px(3.))
                    .text_size(px(11.))
                    .into_any_element(),
            );
            rows.extend(kit.notes().into_iter().map(|note| {
                self.menu_row_colored(
                    format!("kit-{}-{}", kit.id, note.title),
                    (
                        super::notes::kind_icon(note.kind),
                        super::notes::kind_color(note.kind),
                    ),
                    kits::name_of(&note.title),
                )
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.menu = false;
                    this.start_from(&note, window, cx);
                }))
                .into_any_element()
            }));
        }

        rows.push(self.menu_line());
        rows.push(
            self.menu_row(
                "kits-more",
                Some("icons/settings.svg"),
                "More templates\u{2026}",
            )
            .on_click(cx.listener(|this, _, window, cx| {
                this.menu = false;
                this.open_prefs(super::prefs::Section::General, window, cx);
            }))
            .into_any_element(),
        );
        rows.push(
            div()
                .p_2()
                .text_size(px(11.5))
                .line_height(px(16.))
                .text_color(rgb(look.ink3))
                .child(format!(
                    "Notes in a folder named \u{201c}{TEMPLATES}\u{201d} are offered here too."
                ))
                .into_any_element(),
        );

        // Many of them are more than the window is high.
        vec![
            div()
                .id("template-rows")
                .max_h(px(560.))
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .children(rows)
                .into_any_element(),
        ]
    }

    /// What the notes are used for: any of these. They say what templates there are.
    pub(super) fn kit_chips(&self, cx: &mut Context<Self>) -> gpui::Div {
        let chosen = &self.settings.notes.kits;

        div()
            .flex()
            .flex_wrap()
            .gap_2()
            .children(kits::KITS.map(|kit| {
                let on = chosen.iter().any(|id| id == kit.id);

                self.button(format!("kit-{}", kit.id), kit.name, on)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.set(
                            |settings| {
                                let kits = &mut settings.notes.kits;

                                if on {
                                    kits.retain(|id| id != kit.id);
                                } else {
                                    kits.push(kit.id.to_owned());
                                }
                            },
                            cx,
                        );
                    }))
            }))
    }

    /// What can be brought in from elsewhere.
    fn import_rows(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        type Act = fn(&mut Notebook, &mut gpui::Window, &mut Context<Notebook>);

        let look = self.look;
        let acts: [(&'static str, &'static str, &'static str, Act); 6] = [
            (
                "Import Markdown Files\u{2026}",
                "icons/markdown.svg",
                "",
                |this, window, cx| this.import_files(Import::Markdown, window, cx),
            ),
            (
                "Import Folder\u{2026}",
                "icons/folder.svg",
                "Copies it in; the original stays put",
                |this, _, cx| this.import_library(None, cx),
            ),
            (
                "Import from Another App\u{2026}",
                "icons/download.svg",
                "Obsidian, Logseq, Google Keep",
                |this, _, cx| this.open_import(cx),
            ),
            (
                "Import Word Document\u{2026}",
                "icons/file-text.svg",
                "",
                |this, window, cx| this.import_files(Import::Word, window, cx),
            ),
            (
                "New Database from CSV\u{2026}",
                "icons/table.svg",
                "",
                |this, window, cx| this.import_files(Import::Csv, window, cx),
            ),
            (
                "Import Passwords\u{2026}",
                "icons/key.svg",
                "A CSV file from a browser or a manager",
                |this, window, cx| this.import_csv(window, cx),
            ),
        ];
        let mut rows: Vec<AnyElement> =
            acts.into_iter()
                .map(|(label, icon, about, act)| {
                    rounded_px(div(), 6.)
                        .id(label)
                        .flex()
                        .items_center()
                        .flex_shrink_0()
                        .gap_2()
                        .px_2()
                        .py(px(5.))
                        .cursor_pointer()
                        .text_size(px(13.))
                        .line_height(px(18.))
                        .hover(move |style| style.bg(rgba(look.selected)))
                        .child(self.icon(icon, 15., look.ink2))
                        .child(div().flex_1().min_w_0().child(label).when(
                            !about.is_empty(),
                            |this| {
                                this.child(
                                    div()
                                        .text_size(px(11.))
                                        .line_height(px(15.))
                                        .text_color(rgb(look.ink3))
                                        .child(about),
                                )
                            },
                        ))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            cx.stop_propagation();
                            this.menu = false;
                            act(this, window, cx);
                            cx.notify();
                        }))
                        .into_any_element()
                })
                .collect();

        rows.insert(5, self.menu_line());
        rows
    }

    /// A new note like the one with this id.
    fn use_template(&mut self, id: &str, window: &mut gpui::Window, cx: &mut Context<Self>) {
        let Some(template) = self.notes.get(id).cloned() else {
            return;
        };

        self.start_from(&template, window, cx);
    }

    /// A new note like this one.
    pub(super) fn start_from(
        &mut self,
        template: &Note,
        window: &mut gpui::Window,
        cx: &mut Context<Self>,
    ) {
        let note = Note {
            kind: template.kind,
            title: template.title.replace("{{date}}", &super::when::today()),
            text: template.text.replace("{{date}}", &super::when::today()),
            checks: template.checks.clone(),
            color: template.color,
            labels: template.labels.clone(),
            paper: template.paper,
            sketch: template.sketch.clone(),
            ..Note::default()
        };

        self.start_note(note, window, cx);
        // It has something in it already, so it is one from the start.
        self.note_changed(cx);
    }
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;
    use aujar_vault::Secret;

    #[test]
    fn usernames_are_veiled() {
        assert_eq!(
            veiled("sita@mail.example"),
            "si\u{2022}\u{2022}\u{2022}@mail.example"
        );
        assert_eq!(
            veiled("\u{938}\u{940}\u{924}\u{93e}"),
            "\u{938}\u{940}\u{2022}\u{2022}\u{2022}"
        );
        assert_eq!(veiled(""), "");
    }

    #[test]
    fn the_audit_finds_weak_and_reused_passwords() {
        let item = |password: &str| Item {
            password: Secret::new(password),
            ..Item::default()
        };
        let items = [
            item("vR7#kelp-Tundra4!oqMz"),
            item("q9!Verge-lantern-62-moth"),
            item("q9!Verge-lantern-62-moth"),
            item("qwerty"),
            item(""),
        ];
        let uses = uses(items.iter());
        let found: Vec<_> = items.iter().map(|item| weakness(item, &uses)).collect();

        assert_eq!(
            found,
            [None, Some("Reused"), Some("Reused"), Some("Weak"), None]
        );
    }

    #[test]
    fn the_list_shows_words_and_no_marks() {
        for (line, words) in [
            ("| --- | :-: |", ""),
            ("| Name | Status |", "Name \u{b7} Status"),
            ("- [ ] Book the **bus**", "Book the bus"),
            ("* one", "one"),
            (
                "![Lake](files/a.png) and [a map](https://maps.example)",
                "Lake and a map",
            ),
            ("[[Trip|the trip]] ==soon==", "the trip soon"),
            ("a [b and [[c", "a [b and [[c"),
            ("```rust", ""),
            ("> [!WARNING]", ""),
            ("a - b", "a - b"),
        ] {
            assert_eq!(unmarked(line), words, "{line}");
        }
    }

    #[test]
    fn a_note_without_a_title_is_not_shown_twice() {
        let entry = note_entry(&Note {
            text: "# Buy **milk**\nand [[Bread|bread]]".to_owned(),
            ..Note::default()
        });

        assert_eq!(
            (entry.title.as_str(), entry.about.as_str()),
            ("Buy milk", "and bread")
        );
    }

    #[test]
    fn formulas_are_read_in_letters_and_prices_stay() {
        assert_eq!(unmarked("$RT/F \\approx 26.7$ mV"), "RT/F \u{2248} 26.7 mV");
        assert_eq!(unmarked("from $5 to $9"), "from $5 to $9");
        assert_eq!(
            plain("# One\n\n\n**two**\n\n$$\nx^2\n$$"),
            "One\n\ntwo\n\nx\u{b2}\n"
        );
    }
}

// endregion: --- Tests
