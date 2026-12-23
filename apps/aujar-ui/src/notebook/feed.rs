//! The list in the middle: notes and what is in the vault together, as rows or as cards.

use super::{Confirm, Grab, LIST_WIDTHS, Notebook, Page, look::corners, when};
use crate::{
    support::{text::first_chars, time::now_secs, vault_session},
    theme::rounded_px,
};
use aujar_vault::{
    Item, Kind, Secret,
    generate::{self, Strength},
    notes::{self, Color, Note, Place},
};
use gpui::{
    AnyElement, App, Context, CursorStyle, FontWeight, MouseButton, MouseDownEvent, SharedString,
    div, prelude::*, px, rgb, rgba,
};
use std::collections::{BTreeMap, HashMap};

/// Rows drawn at first, and with each "Show more".
pub(super) const ROWS: usize = 120;

/// One thing in the list.
struct Entry {
    id: String,
    kind: EntryKind,
    title: String,
    about: String,
    changed: u64,
    pinned: bool,
    /// Done and all of its checklist.
    checks: (usize, usize),
    color: Color,
    badge: Option<&'static str>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum EntryKind {
    Note,
    Login,
    Secure,
}

/// How many things each view has.
#[derive(Default)]
pub(super) struct Counts {
    notes: usize,
    pinned: usize,
    logins: usize,
    secure: usize,
    audit: usize,
    reminders: usize,
    archive: usize,
    trash: usize,
    /// By name, in order.
    pub labels: Vec<(String, usize)>,
}

impl Counts {
    pub(super) fn of(&self, page: &Page) -> usize {
        match page {
            Page::All => self.notes + self.logins + self.secure,
            Page::Pinned => self.pinned,
            Page::Notes => self.notes,
            Page::Logins => self.logins,
            Page::Secure => self.secure,
            Page::Audit => self.audit,
            Page::Reminders => self.reminders,
            Page::Archive => self.archive,
            Page::Trash => self.trash,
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
fn weakness(password: &Secret, uses: &HashMap<&str, usize>) -> Option<&'static str> {
    if password.is_empty() {
        None
    } else if generate::strength(password.reveal()) == Strength::Weak {
        Some("Weak")
    } else if uses.get(password.reveal()).is_some_and(|count| *count > 1) {
        Some("Reused")
    } else {
        (generate::strength(password.reveal()) == Strength::Fair).then_some("Fair")
    }
}

fn note_entry(note: &Note) -> Entry {
    let titled = !note.title.trim().is_empty();
    let text = if titled || note.text.lines().count() > 1 {
        let skip = usize::from(!titled);

        note.text
            .lines()
            .skip(skip)
            .map(unmarked)
            .collect::<Vec<_>>()
            .join(" ")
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
        about: first_chars(about.trim(), 200),
        changed: note.updated,
        pinned: note.pinned,
        checks: (
            note.checks.iter().filter(|check| check.done).count(),
            note.checks.len(),
        ),
        color: note.color,
        badge: None,
    }
}

/// Something with a title: what it is, its id and the title.
pub(super) type Named = (EntryKind, String, String);

fn note_name(note: &Note) -> String {
    first_chars(&unmarked(note.heading()), 80)
}

/// A line without its Markdown marks, for the list.
fn unmarked(line: &str) -> String {
    let mut line = line.trim().trim_start_matches(['#', '>']).trim().to_owned();

    for mark in ["**", "~~", "`", "[[", "]]"] {
        line = line.replace(mark, "");
    }

    line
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
            named.extend(vault.items().map(|item| {
                let kind = match item.kind {
                    Kind::Login => EntryKind::Login,
                    Kind::Note => EntryKind::Secure,
                };

                (kind, item.id.clone(), item.title.clone())
            }));
        });
        named
    }

    pub(super) fn find_title(&self, title: &str) -> Option<(EntryKind, String)> {
        let title = title.trim().to_lowercase();

        self.named()
            .into_iter()
            .find(|(_, _, name)| name.trim().to_lowercase() == title)
            .map(|(kind, id, _)| (kind, id))
    }

    /// The titles each thing links to, by its id, in lower case.
    pub(super) fn links_of(&self) -> HashMap<String, Vec<String>> {
        let lower = |links: Vec<&str>| -> Vec<String> {
            links.into_iter().map(str::to_lowercase).collect()
        };
        let mut links: HashMap<String, Vec<String>> = self
            .notes
            .all()
            .iter()
            .map(|note| (note.id.clone(), lower(note.links())))
            .collect();

        vault_session::read(|vault| {
            links.extend(vault.items().map(|item| {
                let found = notes::links(item.notes.reveal()).collect();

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
            counts.reminders += usize::from(note.remind_at.is_some());
            note.labels.iter().for_each(&mut label);
        }

        vault_session::read(|vault| {
            let uses = uses(vault.items());

            counts.trash += vault.trash().count();

            for item in vault.items() {
                match item.kind {
                    Kind::Login => counts.logins += 1,
                    Kind::Note => counts.secure += 1,
                }

                counts.pinned += usize::from(item.favorite);
                counts.audit += usize::from(weakness(&item.password, &uses).is_some());
                item.labels.iter().for_each(&mut label);
            }
        });

        counts.labels = labels
            .into_iter()
            .map(|((_, name), count)| (name, count))
            .collect();
        counts
    }

    fn page_notes(&self, query: &str) -> Vec<&Note> {
        let kept = |keep: &dyn Fn(&Note) -> bool| {
            let mut found = self.notes.search(Place::Notes, query);

            found.extend(self.notes.search(Place::Archive, query));
            found.retain(|note| keep(note));
            found
        };

        match &self.page {
            Page::All | Page::Notes => self.notes.search(Place::Notes, query),
            Page::Pinned => kept(&|note| note.pinned),
            Page::Reminders => kept(&|note| note.remind_at.is_some()),
            Page::Label(label) => kept(&|note| note.labels.contains(label)),
            Page::Archive => self.notes.search(Place::Archive, query),
            Page::Trash => self.notes.search(Place::Trash, query),
            Page::Logins | Page::Secure | Page::Audit => Vec::new(),
        }
    }

    /// What this view lists: pinned first, then the newest. Reminders by when they come.
    fn entries(&self, cx: &App) -> Vec<Entry> {
        let query = self.search.read(cx).text();
        let mut notes = self.page_notes(query);

        if self.page == Page::Reminders {
            notes.sort_by_key(|note| note.remind_at);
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
                let badge = weakness(&item.password, &uses);
                let listed = match &self.page {
                    Page::All | Page::Trash => true,
                    Page::Pinned => item.favorite,
                    Page::Logins => item.kind == Kind::Login,
                    Page::Secure => item.kind == Kind::Note,
                    Page::Audit => badge.is_some(),
                    Page::Label(label) => item.labels.contains(label),
                    Page::Notes | Page::Reminders | Page::Archive => false,
                };

                listed.then(|| Entry {
                    id: item.id.clone(),
                    kind: match item.kind {
                        Kind::Login => EntryKind::Login,
                        Kind::Note => EntryKind::Secure,
                    },
                    title: item.title.clone(),
                    about: match item.kind {
                        Kind::Login => veiled(&item.username),
                        Kind::Note => "Encrypted note".to_owned(),
                    },
                    changed: item.updated,
                    pinned: item.favorite,
                    checks: (0, 0),
                    color: Color::Default,
                    badge,
                })
            }));
        });

        if self.page != Page::Reminders {
            entries.sort_by_key(|entry| (!entry.pinned, std::cmp::Reverse(entry.changed)));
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
        if kind == EntryKind::Note {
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
    pub(super) fn tile(&self, title: &str, secure: bool, side: f32) -> AnyElement {
        if !secure {
            return crate::secret_parts::letter_tile(title, side).into_any_element();
        }

        rounded_px(div(), side * 0.27)
            .size(px(side))
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgba(self.look.fill2))
            .child(self.icon("icons/shield.svg", side * 0.48, self.look.ink2))
            .into_any_element()
    }

    fn entry_tile(&self, entry: &Entry) -> AnyElement {
        match entry.kind {
            EntryKind::Login => self.tile(&entry.title, false, 32.),
            EntryKind::Secure => self.tile(&entry.title, true, 32.),
            EntryKind::Note => rounded_px(div(), 9.)
                .size(px(32.))
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_center()
                .bg(self.look.tint(entry.color).unwrap_or(rgba(self.look.fill2)))
                .child(self.icon("icons/note.svg", 15., self.look.ink2))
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
        rounded_px(div(), 4.)
            .flex_shrink_0()
            .px(px(5.))
            .text_size(px(10.))
            .line_height(px(15.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(rgb(self.look.warn))
            .bg(rgba((self.look.warn << 8) | 0x2b))
            .child(text)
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
            .child(self.entry_tile(&entry))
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
                    .when(!entry.about.is_empty() || entry.badge.is_some(), |this| {
                        this.child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.))
                                .child(
                                    self.dim(entry.about.clone())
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
                        .line_clamp(4),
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
    fn list_px(&self) -> f32 {
        let least = if self.grid {
            360.
        } else {
            *LIST_WIDTHS.start()
        };

        self.list_width.clamp(least, *LIST_WIDTHS.end())
    }

    pub(super) fn feed(&self, window: &gpui::Window, cx: &mut Context<Self>) -> AnyElement {
        let look = self.look;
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

        let left = if self.shows_sidebar(window) {
            0.
        } else {
            self.corner
        };

        corners(div(), [0., 0., 0., left])
            .relative()
            .w(px(width))
            .h_full()
            .flex_shrink_0()
            .flex()
            .flex_col()
            .bg(rgb(look.pane))
            .border_r_1()
            .border_color(rgba(look.line))
            .child(self.feed_head(count, cx))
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
                    }),
            )
            .child(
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
            .into_any_element()
    }

    fn feed_head(&self, count: usize, cx: &mut Context<Self>) -> AnyElement {
        let look = self.look;
        let layout = |id: &'static str, icon: &'static str, grid: bool, cx: &mut Context<Self>| {
            let on = self.grid == grid;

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
                    this.grid = grid;
                    cx.notify();
                }))
        };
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
            .child(
                rounded_px(div(), 7.)
                    .flex()
                    .p(px(2.))
                    .bg(rgba(look.fill2))
                    .child(layout("as-list", "icons/list.svg", false, cx))
                    .child(layout("as-cards", "icons/grid.svg", true, cx)),
            )
            .map(|this| {
                if self.page == Page::Trash {
                    return this.when(count > 0, |this| {
                        this.child(self.danger_button("empty-trash", "Empty").on_click(
                            cx.listener(|this, _, window, cx| {
                                this.ask(Confirm::EmptyTrash, window, cx);
                            }),
                        ))
                    });
                }

                let login = self.page.is_vault() && self.page != Page::Secure;
                let secure = self.page == Page::Secure;

                this.child(
                    rounded_px(div(), 7.)
                        .flex()
                        .overflow_hidden()
                        .child(
                            part("new", [7., 0., 0., 7.])
                                .pl(px(7.))
                                .pr(px(9.))
                                .child(self.icon("icons/plus.svg", 14., look.on_accent))
                                .child("New")
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    if secure {
                                        this.new_item(Kind::Note, window, cx);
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
                        ),
                )
            })
            .into_any_element()
    }

    /// The menu under New, above all panes. `left` is where the list starts.
    pub(super) fn new_menu(&self, left: f32, cx: &mut Context<Self>) -> AnyElement {
        let look = self.look;
        let left = (left + self.list_px() - 260.).max(8.);
        type Act = fn(&mut Notebook, &mut gpui::Window, &mut Context<Notebook>);

        let acts: [(&'static str, &'static str, &'static str, Act); 7] = [
            (
                "New Note",
                "icons/note.svg",
                "Ctrl+N",
                |this, window, cx| {
                    this.create(false, window, cx);
                },
            ),
            (
                "New Login",
                "icons/key.svg",
                "Ctrl+Shift+N",
                |this, window, cx| this.create(true, window, cx),
            ),
            (
                "New Secure Note",
                "icons/shield.svg",
                "",
                |this, window, cx| this.new_item(Kind::Note, window, cx),
            ),
            (
                "Import from Google Keep\u{2026}",
                "icons/download.svg",
                "",
                |this, _, cx| this.import_keep(cx),
            ),
            (
                "Import Passwords (CSV)\u{2026}",
                "icons/download.svg",
                "",
                |this, window, cx| this.import_csv(window, cx),
            ),
            (
                "Export Passwords\u{2026}",
                "icons/arrow-up-right.svg",
                "",
                |this, window, cx| {
                    if this.has_vault(window, cx) {
                        this.ask(Confirm::ExportCsv, window, cx);
                    }
                },
            ),
            (
                "Change Master Password",
                "icons/lock.svg",
                "",
                |this, window, cx| this.change_master(window, cx),
            ),
        ];
        let rows: Vec<AnyElement> = acts
            .into_iter()
            .map(|(label, icon, key, act)| {
                rounded_px(div(), 6.)
                    .id(label)
                    .flex()
                    .items_center()
                    .gap_2()
                    .h(px(29.))
                    .px_2()
                    .cursor_pointer()
                    .text_size(px(13.))
                    .hover(move |style| style.bg(rgba(look.selected)))
                    .child(self.icon(icon, 14., look.ink2))
                    .child(div().flex_1().child(label))
                    .when(!key.is_empty(), |this| this.child(self.key(key)))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.menu = false;
                        act(this, window, cx);
                        cx.notify();
                    }))
                    .into_any_element()
            })
            .collect();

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
            .child(
                self.raised(11.)
                    .absolute()
                    .top(px(88.))
                    .left(px(left))
                    .w(px(250.))
                    .p(px(5.))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .children(rows),
            )
            .into_any_element()
    }
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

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
        let found: Vec<_> = items
            .iter()
            .map(|item| weakness(&item.password, &uses))
            .collect();

        assert_eq!(
            found,
            [None, Some("Reused"), Some("Reused"), Some("Weak"), None]
        );
    }

    #[test]
    fn a_note_without_a_title_is_not_shown_twice() {
        let entry = note_entry(&Note {
            text: "# Buy **milk**\nand [[Bread]]".to_owned(),
            ..Note::default()
        });

        assert_eq!(
            (entry.title.as_str(), entry.about.as_str()),
            ("Buy milk", "and Bread")
        );
    }
}

// endregion: --- Tests
