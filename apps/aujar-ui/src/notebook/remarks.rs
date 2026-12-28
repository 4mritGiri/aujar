//! Comments: each stands beside the words it is about, which are underlined in the text, with
//! its answers and reactions. Of a folder, and where there are no words, they are a list.

use super::{Confirm, Notebook, Page, cards::Popup, look::corners, when};
use crate::{
    support::{text::first_chars, time::now_secs},
    text_area::{TextArea, without_marks},
    theme::rounded_px,
};
use aujar_vault::notes::{Comment, Place};
use gpui::{
    AnyElement, Bounds, Context, Entity, Focusable, FontWeight, MouseButton, Pixels, ScrollEvent,
    SharedString, Window, canvas, div, point, prelude::*, px, rgb, rgba,
};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    ops::Range,
    rc::Rc,
};

const WIDE: f32 = 316.;
/// Between two of them.
const GAP: f32 = 10.;
const HEAD: f32 = 48.;
/// Letters kept of what a comment is about.
const ABOUT: usize = 400;
/// The reactions offered, as pictures: a text font may have them in black and white, and not
/// every system can draw the colored ones.
const EMOJI: [(&str, &str); 10] = [
    ("\u{1f44d}", "emoji/1f44d.svg"),
    ("\u{1f44c}", "emoji/1f44c.svg"),
    ("\u{1f60a}", "emoji/1f60a.svg"),
    ("\u{1f389}", "emoji/1f389.svg"),
    ("\u{2764}\u{fe0f}", "emoji/2764.svg"),
    ("\u{1f44f}", "emoji/1f44f.svg"),
    ("\u{1f64f}", "emoji/1f64f.svg"),
    ("\u{1f602}", "emoji/1f602.svg"),
    ("\u{1f914}", "emoji/1f914.svg"),
    ("\u{2705}", "emoji/2705.svg"),
];
/// Behind the letter of a name.
const FACES: [u32; 6] = [0x2f6feb, 0x8250df, 0xbf3989, 0xbc4c00, 0x1a7f37, 0x0f7b8a];

/// A comment: its note's id, and where it is among those of the note.
pub(super) type Key = (String, usize);

/// What the field is for.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Writing {
    /// A new comment about these words, at the nth place that has them.
    New(String, usize),
    /// An answer to the one looked at.
    Reply,
    /// The words of one, or of an answer to it, written anew.
    Edit(Key, Option<usize>),
}

/// The small menus on a comment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Small {
    /// Reactions to give to it, or to an answer.
    Likes(Option<usize>),
    More(Option<usize>),
}

/// The panel with the comments.
pub(super) struct Remarks {
    pub(super) field: Entity<TextArea>,
    writing: Writing,
    /// The one looked at.
    active: Option<Key>,
    /// The one the mouse is on.
    over: Option<Key>,
    /// Those that are done too.
    all: bool,
    /// How high each was drawn; the last is the new one.
    heights: Rc<RefCell<HashMap<Option<Key>, f32>>>,
    /// Where they are drawn.
    room: Rc<Cell<Bounds<Pixels>>>,
}

/// A comment to be shown: its key, its note's title, and it.
struct Row {
    key: Key,
    title: String,
    comment: Comment,
}

/// Where the words of a comment are.
type Found = (Entity<TextArea>, Range<usize>);

/// Where `about` is in `texts`: which text, and where in it. The nth of those places, or the last
/// one when there are fewer by now. Else a text that is in it as a whole.
fn find_words(texts: &[&str], about: &str, nth: usize) -> Option<(usize, Range<usize>)> {
    let about = about.trim_end_matches('\u{2026}').trim();

    if about.is_empty() {
        return None;
    }

    let mut last = None;
    let places = texts.iter().enumerate().flat_map(|(at, text)| {
        text.match_indices(about)
            .map(move |(start, _)| (at, start..start + about.len()))
    });

    for (index, place) in places.enumerate() {
        last = Some(place);

        if index == nth {
            break;
        }
    }

    // Of picked blocks, whose words are kept without marks.
    last.or_else(|| {
        texts.iter().enumerate().find_map(|(at, text)| {
            let words = without_marks(text);
            let words = words.trim();

            (!words.is_empty() && (about.starts_with(words) || words.starts_with(about)))
                .then_some((at, 0..text.len()))
        })
    })
}

/// How many places with `about` are before the one at `start` in the text `at`.
fn count_before(texts: &[&str], about: &str, at: usize, start: usize) -> usize {
    if about.is_empty() {
        return 0;
    }

    texts
        .iter()
        .take(at + 1)
        .enumerate()
        .map(|(index, text)| {
            text.match_indices(about)
                .filter(|(found, _)| index < at || *found < start)
                .count()
        })
        .sum()
}

/// The tops of cards that want to be at `(top, height)`, in order, without one over another. The
/// one at `fixed` is where it wants to be, and the others make room.
fn stack(cards: &[(f32, f32)], fixed: Option<usize>) -> Vec<f32> {
    let mut tops: Vec<f32> = cards.iter().map(|(top, _)| *top).collect();
    let fixed = fixed.filter(|fixed| *fixed < cards.len());

    for at in fixed.map_or(1, |fixed| fixed + 1)..cards.len() {
        tops[at] = tops[at].max(tops[at - 1] + cards[at - 1].1 + GAP);
    }

    for at in (0..fixed.unwrap_or(0)).rev() {
        tops[at] = tops[at].min(tops[at + 1] - cards[at].1 - GAP);

        // Those over it do not overlap either.
        if at > 0 && tops[at - 1] + cards[at - 1].1 + GAP > tops[at] {
            tops[at - 1] = tops[at] - cards[at - 1].1 - GAP;
        }
    }

    tops
}

pub(super) fn ago(at: u64, now: u64) -> String {
    match now.saturating_sub(at) {
        0..60 => "just now".to_owned(),
        past @ 60..3600 => format!("{} min ago", past / 60),
        past @ 3600..86_400 => format!("{} h ago", past / 3600),
        _ => when::text(at, now),
    }
}

/// Who writes here, as the computer calls them.
fn me() -> String {
    let name = ["USER", "USERNAME", "LOGNAME"]
        .iter()
        .find_map(|name| std::env::var(name).ok())
        .unwrap_or_default();
    let mut letters = name.trim().chars();

    match letters.next() {
        Some(first) => first.to_uppercase().chain(letters).take(40).collect(),
        None => "You".to_owned(),
    }
}

/// One of the reactions; the letter itself for another, from a later version.
fn emoji_picture(emoji: &str, side: f32) -> AnyElement {
    match EMOJI.iter().find(|(known, _)| *known == emoji) {
        Some((_, path)) => gpui::img(*path).size(px(side)).into_any_element(),
        None => emoji.to_owned().into_any_element(),
    }
}

/// Give `emoji` to a comment, or take it back.
fn toggle_like(comment: &mut Comment, emoji: &str) {
    match comment.likes.iter().position(|like| like == emoji) {
        Some(at) => {
            comment.likes.remove(at);
        }
        None => comment.likes.push(emoji.to_owned()),
    }
}

/// The comment, or the answer to it.
fn part(comment: &mut Comment, reply: Option<usize>) -> Option<&mut Comment> {
    match reply {
        None => Some(comment),
        Some(at) => comment.replies.get_mut(at),
    }
}

impl Notebook {
    /// The fields of the open note that comments can be about, from the top.
    fn noted_fields(&self) -> Vec<Entity<TextArea>> {
        let Some(form) = &self.form else {
            return Vec::new();
        };

        match &form.doc {
            Some(doc) => doc.fields().cloned().collect(),
            None if form.writes() => vec![form.text.clone()],
            None => Vec::new(),
        }
    }

    fn show_panel(&mut self, writing: Writing, window: &mut Window, cx: &mut Context<Self>) {
        // One beside the note at a time.
        self.gathered = None;

        let (text, hint) = match &writing {
            Writing::New(..) => (String::new(), "Add a comment"),
            Writing::Reply => (String::new(), "Reply"),
            Writing::Edit((id, at), reply) => {
                let text = self.notes.get(id).and_then(|note| {
                    let mut comment = note.comments.get(*at)?.clone();

                    Some(part(&mut comment, *reply)?.text.clone())
                });

                (text.unwrap_or_default(), "Comment")
            }
        };
        let field = self.field(&text, hint, false, window, cx);

        match &mut self.remarks {
            Some(remarks) => {
                remarks.field = field;
                remarks.writing = writing;
            }
            None => {
                self.remarks = Some(Remarks {
                    field,
                    writing,
                    active: None,
                    over: None,
                    all: false,
                    heights: Rc::default(),
                    room: Rc::default(),
                });
            }
        }

        cx.notify();
    }

    fn focus_remark(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(remarks) = &self.remarks {
            window.focus(&remarks.field.focus_handle(cx), cx);
        }
    }

    /// Show the comments, with those that are done when `all`.
    pub(super) fn open_remarks(&mut self, all: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.show_panel(Writing::Reply, window, cx);

        if let Some(remarks) = &mut self.remarks {
            remarks.all = all;
        }
    }

    fn start_remark(
        &mut self,
        about: String,
        nth: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.show_panel(Writing::New(about, nth), window, cx);

        if let Some(remarks) = &mut self.remarks {
            remarks.active = None;
        }

        self.focus_remark(window, cx);
    }

    /// Comment on the page as a whole.
    pub(super) fn remark_on_page(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.form.is_none() {
            return self.open_remarks(false, window, cx);
        }

        self.start_remark(String::new(), 0, window, cx);
    }

    /// Comment on the selected words.
    pub(super) fn remark_on_words(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let fields = self.noted_fields();
        let Some(area) = self.form.as_ref().map(|form| form.area().clone()) else {
            return;
        };
        let (about, nth) = {
            let texts: Vec<&str> = fields.iter().map(|field| field.read(cx).text()).collect();
            let selected = area.read(cx);
            let words = selected.selected_text();
            let start = selected.selection().start + (words.len() - words.trim_start().len());
            let about: String = words.trim().chars().take(ABOUT).collect();
            let nth = fields
                .iter()
                .position(|field| *field == area)
                .map_or(0, |at| count_before(&texts, &about, at, start));

            (about, nth)
        };

        self.start_remark(about, nth, window, cx);
    }

    /// Comment on the picked blocks.
    pub(super) fn remark_on_blocks(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let words = self
            .doc()
            .and_then(|doc| {
                let (first, last) = doc.range()?;
                let blocks = doc.blocks(cx);
                let words = blocks[first..=last].iter().map(|block| {
                    let cells = block.rows.iter().flatten();

                    std::iter::once(&block.text)
                        .chain(cells)
                        .map(|text| without_marks(text))
                        .filter(|text| !text.trim().is_empty())
                        .collect::<Vec<_>>()
                        .join(" ")
                });

                Some(words.collect::<Vec<_>>().join(" "))
            })
            .unwrap_or_default();
        let about: String = words.trim().chars().take(ABOUT).collect();

        if let Some(doc) = self.doc_mut() {
            doc.picked = None;
        }

        self.start_remark(about, 0, window, cx);
    }

    pub(super) fn is_remark(&self, area: &Entity<TextArea>) -> bool {
        self.remarks
            .as_ref()
            .is_some_and(|remarks| remarks.field == *area)
    }

    /// Enter in the field.
    pub(super) fn add_remark(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.save_note(cx);

        let open = self
            .form
            .as_ref()
            .and_then(|form| form.id())
            .map(str::to_owned);
        let Some(remarks) = &self.remarks else {
            return;
        };
        let text = remarks.field.read(cx).text().trim().to_owned();
        let active = remarks.active.clone();

        if text.is_empty() {
            return;
        }

        let new = Comment {
            text: text.clone(),
            at: now_secs(),
            by: me(),
            ..Comment::default()
        };
        let next = match remarks.writing.clone() {
            Writing::New(about, nth) => {
                let Some(id) = open else {
                    self.fail("Write something in the note first");
                    return;
                };
                let comment = Comment { about, nth, ..new };

                if !self.set_note(&id, |note| note.comments.push(comment.clone()), cx) {
                    return;
                }

                let last = self
                    .notes
                    .get(&id)
                    .map_or(0, |note| note.comments.len().saturating_sub(1));

                Some((id, last))
            }
            Writing::Reply => {
                let Some((id, at)) = active else {
                    return;
                };
                let done = self.set_note(
                    &id,
                    |note| {
                        if let Some(comment) = note.comments.get_mut(at) {
                            comment.replies.push(new.clone());
                        }
                    },
                    cx,
                );

                if !done {
                    return;
                }

                Some((id, at))
            }
            Writing::Edit((id, at), reply) => {
                let done = self.set_note(
                    &id,
                    |note| {
                        if let Some(comment) =
                            note.comments.get_mut(at).and_then(|one| part(one, reply))
                        {
                            comment.text.clone_from(&text);
                        }
                    },
                    cx,
                );

                if !done {
                    return;
                }

                Some((id, at))
            }
        };

        self.look_at(next, false, window, cx);
    }

    /// Esc in the field: `true` when that only ended what was written there.
    pub(super) fn leave_remark(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(remarks) = &self.remarks else {
            return false;
        };

        if remarks.writing == Writing::Reply && remarks.active.is_none() {
            return false;
        }

        let active = match &remarks.writing {
            Writing::Edit(key, _) => Some(key.clone()),
            _ => None,
        };

        self.look_at(active, false, window, cx);
        window.focus(&self.focus_handle, cx);
        true
    }

    pub(super) fn drop_remark(&mut self, id: &str, at: usize, cx: &mut Context<Self>) {
        if let Some(remarks) = &mut self.remarks {
            remarks.active = None;
            remarks.over = None;
        }

        self.set_note(
            id,
            |note| {
                if at < note.comments.len() {
                    note.comments.remove(at);
                }
            },
            cx,
        );
    }

    /// Make this the one looked at, with its words in sight when `go`.
    fn look_at(&mut self, key: Option<Key>, go: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.show_panel(Writing::Reply, window, cx);

        if let Some(remarks) = &mut self.remarks {
            remarks.active.clone_from(&key);
        }

        let Some((area, range)) = key.filter(|_| go).and_then(|(id, at)| {
            let comment = self.notes.get(&id)?.comments.get(at)?.clone();

            self.words_of(&comment, cx)
        }) else {
            return;
        };

        if let Some(doc) = self.doc_mut()
            && let Some((at, _)) = doc.spot(area.entity_id())
        {
            doc.reveal(at);
        }

        let view = self.note_scroll.bounds();

        if let Some(place) = area.read(cx).point_of(range.start)
            && (place.y < view.top() || place.y > view.bottom() - px(60.))
        {
            self.scroll_note_to(place.y, 0.3);
        }

        cx.notify();
    }

    /// A click on underlined words.
    pub(super) fn look_at_words(
        &mut self,
        area: &Entity<TextArea>,
        offset: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = self.remark_rows(false).into_iter().find_map(|row| {
            let (field, range) = self.words_of(&row.comment, cx)?;

            (field == *area && range.contains(&offset)).then_some(row.key)
        });

        if key.is_some() {
            self.look_at(key, false, window, cx);
        }
    }

    fn words_of(&self, comment: &Comment, cx: &Context<Self>) -> Option<Found> {
        let fields = self.noted_fields();
        let (at, range) = {
            let texts: Vec<&str> = fields.iter().map(|field| field.read(cx).text()).collect();

            find_words(&texts, &comment.about, comment.nth)?
        };

        Some((fields.into_iter().nth(at)?, range))
    }

    /// Underline the words that have comments. Before each time the page is drawn.
    pub(super) fn note_words(&self, cx: &mut Context<Self>) {
        let Some(form) = &self.form else {
            return;
        };
        let fields = self.noted_fields();
        let mut noted: HashMap<gpui::EntityId, Vec<(Range<usize>, bool)>> = HashMap::new();
        let active = self
            .remarks
            .as_ref()
            .and_then(|remarks| remarks.active.as_ref())
            .map(|(_, at)| *at);
        let new = self
            .remarks
            .as_ref()
            .and_then(|remarks| match &remarks.writing {
                Writing::New(about, nth) => Some((about.as_str(), *nth, true)),
                _ => None,
            });
        let all = self.remarks.as_ref().is_some_and(|remarks| remarks.all);

        {
            let texts: Vec<&str> = fields.iter().map(|field| field.read(cx).text()).collect();
            let comments = form
                .note
                .comments
                .iter()
                .enumerate()
                .filter(|(_, comment)| all || !comment.done)
                .map(|(at, comment)| (comment.about.as_str(), comment.nth, active == Some(at)))
                .chain(new);

            for (about, nth, on) in comments {
                if let Some((at, range)) = find_words(&texts, about, nth) {
                    noted
                        .entry(fields[at].entity_id())
                        .or_default()
                        .push((range, on));
                }
            }
        }

        for field in fields {
            let noted = noted.remove(&field.entity_id()).unwrap_or_default();

            field.update(cx, |field, cx| field.set_noted(noted, cx));
        }
    }

    fn remark_rows(&self, all: bool) -> Vec<Row> {
        let open = self.form.as_ref().and_then(|form| form.id());
        let folder = match &self.page {
            Page::Folder(folder) => folder.as_str(),
            _ => "",
        };
        let mut rows: Vec<Row> = self
            .notes
            .all()
            .iter()
            .filter(|note| match (open, &self.form) {
                (Some(id), _) => note.id == id,
                // One that is not saved yet has none.
                (None, Some(_)) => false,
                (None, None) => {
                    note.place != Place::Trash && (folder.is_empty() || note.is_in(folder))
                }
            })
            .flat_map(|note| {
                note.comments.iter().enumerate().map(|(at, comment)| Row {
                    key: (note.id.clone(), at),
                    title: note.heading().to_owned(),
                    comment: comment.clone(),
                })
            })
            .filter(|row| all || !row.comment.done)
            .collect();

        rows.sort_by_key(|row| std::cmp::Reverse(row.comment.at));
        rows
    }

    /// The one after or before the one looked at, as they stand beside the text.
    fn step_remark(&mut self, back: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(remarks) = &self.remarks else {
            return;
        };
        let keys: Vec<Key> = self
            .placed_rows(remarks.all, cx)
            .into_iter()
            .map(|(row, _)| row.key)
            .collect();
        let count = keys.len();
        let Some(at) = keys.iter().position(|key| {
            Some(key) == remarks.active.as_ref() || Some(key) == remarks.over.as_ref()
        }) else {
            return;
        };
        let next = if back { at + count - 1 } else { at + 1 } % count;

        self.look_at(keys.into_iter().nth(next), true, window, cx);
    }

    /// The comments in the order of their words, and where those are in the window. Those without
    /// come first.
    fn placed_rows(&self, all: bool, cx: &Context<Self>) -> Vec<(Row, Option<f32>)> {
        let fields = self.noted_fields();
        let texts: Vec<&str> = fields.iter().map(|field| field.read(cx).text()).collect();
        let mut rows: Vec<_> = self
            .remark_rows(all)
            .into_iter()
            .map(|row| {
                let place = find_words(&texts, &row.comment.about, row.comment.nth)
                    .map(|(at, range)| (at, range.start));
                let top = place.and_then(|(at, start)| {
                    Some(f32::from(fields[at].read(cx).point_of(start)?.y))
                });

                (place, row, top)
            })
            .collect();

        // Of one place the older first; a list of a folder stays with the newest on top.
        if self.form.is_some() {
            rows.sort_by_key(|(order, row, _)| (*order, row.comment.at));
        }

        rows.into_iter().map(|(_, row, top)| (row, top)).collect()
    }

    // ---- Drawing ---------------------------------------------------------------------------

    fn face(&self, name: &str) -> gpui::Div {
        let sum = name.bytes().fold(0_usize, |sum, byte| {
            sum.wrapping_mul(31).wrapping_add(byte.into())
        });
        let letter: String = name.chars().take(1).flat_map(char::to_uppercase).collect();

        div()
            .size(px(26.))
            .flex_shrink_0()
            .rounded_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgb(FACES[sum % FACES.len()]))
            .text_size(px(12.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(rgb(0x00ff_ffff))
            .child(letter)
    }

    /// A small button on a comment, and its menu when that is open.
    fn small_button(
        &self,
        id: String,
        (icon, tip): (&'static str, &'static str),
        popup: Option<(Popup, f32, Vec<AnyElement>)>,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        let open = popup
            .as_ref()
            .is_some_and(|(popup, _, _)| self.pop.as_ref() == Some(popup));

        self.icon_button(id, icon, tip, open)
            .size(px(24.))
            .relative()
            .when_some(popup, |this, (popup, wide, rows)| {
                this.on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.pop = (this.pop.as_ref() != Some(&popup)).then(|| popup.clone());
                    cx.notify();
                }))
                .when(open, |this| {
                    this.child(self.popup("remark-menu", wide, rows, cx))
                })
            })
    }

    fn like_rows(&self, key: &Key, reply: Option<usize>, cx: &mut Context<Self>) -> AnyElement {
        let look = self.look;
        let (id, at) = key.clone();

        div()
            .flex()
            .flex_wrap()
            .gap(px(2.))
            .children(EMOJI.map(|(emoji, _)| {
                let id = id.clone();

                rounded_px(div(), 7.)
                    .id(emoji)
                    .size(px(34.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .hover(move |style| style.bg(rgba(look.selected)))
                    .child(emoji_picture(emoji, 20.))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.pop = None;
                        this.like(&(id.clone(), at), reply, emoji, cx);
                    }))
            }))
            .into_any_element()
    }

    fn like(&mut self, (id, at): &Key, reply: Option<usize>, emoji: &str, cx: &mut Context<Self>) {
        self.set_note(
            id,
            |note| {
                if let Some(comment) = note.comments.get_mut(*at).and_then(|one| part(one, reply)) {
                    toggle_like(comment, emoji);
                }
            },
            cx,
        );
    }

    fn more_rows(
        &self,
        key: &Key,
        reply: Option<usize>,
        text: &str,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let look = self.look;
        let (edit, drop) = (key.clone(), key.clone());
        let text = text.to_owned();

        vec![
            self.menu_row("remark-edit", Some("icons/pen.svg"), "Edit")
                .on_click(cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    this.pop = None;
                    this.show_panel(Writing::Edit(edit.clone(), reply), window, cx);
                    this.focus_remark(window, cx);
                }))
                .into_any_element(),
            self.menu_row("remark-copy", Some("icons/copy.svg"), "Copy text")
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.pop = None;
                    this.copy_text(Some(text.clone()), cx);
                    cx.notify();
                }))
                .into_any_element(),
            self.menu_line(),
            self.menu_row_colored(
                "remark-drop",
                ("icons/trash.svg", look.bad),
                "Delete\u{2026}",
            )
            .text_color(rgb(look.bad))
            .on_click(cx.listener(move |this, _, window, cx| {
                cx.stop_propagation();
                this.pop = None;

                let (id, at) = drop.clone();

                this.ask(
                    match reply {
                        None => Confirm::DropRemark(id, at),
                        Some(reply) => Confirm::DropReply(id, at, reply),
                    },
                    window,
                    cx,
                );
            }))
            .into_any_element(),
        ]
    }

    pub(super) fn drop_reply(
        &mut self,
        id: &str,
        (at, reply): (usize, usize),
        cx: &mut Context<Self>,
    ) {
        self.set_note(
            id,
            |note| {
                if let Some(comment) = note.comments.get_mut(at)
                    && reply < comment.replies.len()
                {
                    comment.replies.remove(reply);
                }
            },
            cx,
        );
    }

    fn remark_field(&self, remarks: &Remarks) -> gpui::Div {
        // `boxed` grows, which in a column would be its height.
        div().flex().child(
            self.boxed(remarks.field.clone())
                .py(px(5.))
                .border_color(rgba((self.look.accent << 8) | 0x88)),
        )
    }

    /// What someone wrote: a comment, or (`reply`) an answer to it.
    fn message(
        &self,
        key: &Key,
        reply: Option<usize>,
        comment: &Comment,
        (tools, now): (bool, u64),
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let look = self.look;
        let name = if comment.by.is_empty() {
            "You"
        } else {
            comment.by.as_str()
        };
        let tag = format!("{}-{}-{reply:?}", key.0, key.1);
        let popup = |small: Small| Popup::Remark(key.0.clone(), key.1, small);
        let editing = self.remarks.as_ref().filter(|remarks| {
            matches!(&remarks.writing, Writing::Edit(edited, part) if edited == key && *part == reply)
        });
        let looked_at = key.clone();
        let likes = comment.likes.iter().map(|emoji| {
            let (key, given) = (key.clone(), emoji.clone());

            rounded_px(div(), 9.)
                .id(SharedString::from(format!("like-{tag}-{emoji}")))
                .px(px(7.))
                .h(px(24.))
                .flex()
                .items_center()
                .cursor_pointer()
                .border_1()
                .border_color(rgba((look.accent << 8) | 0x66))
                .bg(rgba(look.selected))
                .text_size(px(13.))
                .child(emoji_picture(emoji, 15.))
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.like(&key, reply, &given, cx);
                }))
                .into_any_element()
        });
        let likes: Vec<AnyElement> = likes.collect();
        let buttons = tools.then(|| {
            div()
                .flex()
                .flex_shrink_0()
                .child(self.small_button(
                    format!("remark-like-{tag}"),
                    ("icons/thumbs-up.svg", "React"),
                    Some((
                        popup(Small::Likes(reply)),
                        194.,
                        vec![self.like_rows(key, reply, cx)],
                    )),
                    cx,
                ))
                .child(
                    self.small_button(
                        format!("remark-reply-{tag}"),
                        ("icons/reply.svg", "Reply"),
                        None,
                        cx,
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.look_at(Some(looked_at.clone()), false, window, cx);
                        this.focus_remark(window, cx);
                    })),
                )
                .child(self.small_button(
                    format!("remark-more-{tag}"),
                    ("icons/more.svg", "More"),
                    Some((
                        popup(Small::More(reply)),
                        170.,
                        self.more_rows(key, reply, &comment.text, cx),
                    )),
                    cx,
                ))
        });

        div()
            .flex()
            .gap(px(9.))
            .child(self.face(name))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .h(px(26.))
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(13.))
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(name.to_owned()),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .text_size(px(11.5))
                                    .text_color(rgb(look.ink3))
                                    .child(ago(comment.at, now)),
                            )
                            .children(buttons),
                    )
                    .map(|this| match editing {
                        Some(remarks) => this.child(self.remark_field(remarks)),
                        None => this.child(
                            div()
                                .text_size(px(13.))
                                .line_height(px(19.))
                                .child(comment.text.clone()),
                        ),
                    })
                    .when(!comment.likes.is_empty(), |this| {
                        this.child(
                            div()
                                .flex()
                                .flex_wrap()
                                .gap(px(4.))
                                .pt(px(6.))
                                .children(likes),
                        )
                    }),
            )
            .into_any_element()
    }

    /// The words a comment is about, with a bar left of them.
    fn quoted(&self, about: &str, on: bool) -> gpui::Div {
        let look = self.look;

        div()
            .flex_1()
            .min_w_0()
            .pl(px(8.))
            .border_l_2()
            .border_color(if on {
                rgb(look.accent)
            } else {
                rgba(look.line2)
            })
            .truncate()
            .text_size(px(12.))
            .text_color(rgb(look.ink2))
            .child(first_chars(&without_marks(about).replace('\n', " "), 90))
    }

    fn remark_box(&self, on: bool) -> gpui::Div {
        let look = self.look;

        rounded_px(div(), 11.)
            .w_full()
            .flex()
            .flex_col()
            .gap(px(9.))
            .p(px(11.))
            .bg(rgb(look.raise))
            .border_1()
            .border_color(if on {
                rgba((look.accent << 8) | 0x70)
            } else {
                rgba(look.line2)
            })
            .when(on, |this| this.shadow(look.shadow()))
    }

    /// Tells how high it is drawn, for the place of those under it.
    fn measured(&self, key: Option<Key>, card: impl IntoElement, cx: &Context<Self>) -> gpui::Div {
        let heights = self.remarks.as_ref().map(|remarks| remarks.heights.clone());
        let view = cx.entity().downgrade();

        div().relative().w_full().child(card).child(
            canvas(
                move |bounds, window, _| {
                    let high = f32::from(bounds.size.height);
                    let old = heights
                        .as_ref()
                        .and_then(|heights| heights.borrow_mut().insert(key.clone(), high));

                    if old.is_none_or(|old| (old - high).abs() > 0.5) {
                        window.on_next_frame(move |_, cx| {
                            let _ = view.update(cx, |_, cx| cx.notify());
                        });
                    }
                },
                |_, (), _, _| (),
            )
            .absolute()
            .inset_0(),
        )
    }

    fn remark_card(
        &self,
        remarks: &Remarks,
        row: &Row,
        now: u64,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let look = self.look;
        let Row {
            key,
            title,
            comment,
        } = row;
        let on = remarks.active.as_ref() == Some(key);
        let menu =
            matches!(&self.pop, Some(Popup::Remark(id, at, _)) if (id, at) == (&key.0, &key.1));
        let tools = on || menu || remarks.over.as_ref() == Some(key);
        let on_note = self.form.is_some();
        let tag = format!("{}-{}", key.0, key.1);
        let (done, open_id) = (comment.done, key.0.clone());
        let (pick, hover, tick) = (key.clone(), key.clone(), key.clone());
        let link = format!("[[{title}]]");
        let buttons = tools.then(|| {
            div()
                .flex()
                .flex_shrink_0()
                .items_center()
                .when(on_note, |this| {
                    this.child(
                        self.small_button(
                            format!("remark-next-{tag}"),
                            ("icons/chevron-down.svg", "Next"),
                            None,
                            cx,
                        )
                        .on_click(cx.listener(|this, _, window, cx| {
                            cx.stop_propagation();
                            this.step_remark(false, window, cx);
                        })),
                    )
                    .child(
                        self.small_button(
                            format!("remark-back-{tag}"),
                            ("icons/chevron-up.svg", "Previous"),
                            None,
                            cx,
                        )
                        .on_click(cx.listener(|this, _, window, cx| {
                            cx.stop_propagation();
                            this.step_remark(true, window, cx);
                        })),
                    )
                    .child(self.separator())
                })
                .child(
                    self.small_button(
                        format!("remark-link-{tag}"),
                        ("icons/link.svg", "Copy a link to the note"),
                        None,
                        cx,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.copy_text(Some(link.clone()), cx);
                        cx.notify();
                    })),
                )
                .child(
                    self.small_button(
                        format!("remark-done-{tag}"),
                        (
                            "icons/check-circle.svg",
                            if done { "Open again" } else { "Resolve" },
                        ),
                        None,
                        cx,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();

                        let (id, at) = &tick;
                        let at = *at;

                        this.set_note(
                            id,
                            |note| {
                                if let Some(comment) = note.comments.get_mut(at) {
                                    comment.done = !done;
                                }
                            },
                            cx,
                        );

                        if !done {
                            this.say("Resolved");
                        }
                    })),
                )
        });
        let replies: Vec<AnyElement> = comment
            .replies
            .iter()
            .enumerate()
            .map(|(at, reply)| self.message(key, Some(at), reply, (tools, now), cx))
            .collect();
        let head = !comment.about.is_empty() || tools || !on_note;
        let replying = on && remarks.writing == Writing::Reply;

        self.remark_box(on)
            .id(SharedString::from(format!("remark-{tag}")))
            .cursor_pointer()
            .when(done, |this| this.opacity(0.65))
            .when(head, |this| {
                this.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .h(px(24.))
                        .map(|this| {
                            if on_note {
                                this.child(if comment.about.is_empty() {
                                    self.dim("On the page").flex_1()
                                } else {
                                    self.quoted(&comment.about, on)
                                })
                            } else {
                                this.child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .truncate()
                                        .text_size(px(12.))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(rgb(look.accent_ink))
                                        .child(title.clone()),
                                )
                            }
                        })
                        .children(buttons),
                )
            })
            .when(!on_note && !comment.about.is_empty(), |this| {
                this.child(div().flex().child(self.quoted(&comment.about, on)))
            })
            .child(self.message(key, None, comment, (tools, now), cx))
            .children(replies)
            .when(replying, |this| this.child(self.remark_field(remarks)))
            .on_hover(cx.listener(move |this, over: &bool, _, cx| {
                if let Some(remarks) = &mut this.remarks {
                    if *over {
                        remarks.over = Some(hover.clone());
                    } else if remarks.over.as_ref() == Some(&hover) {
                        remarks.over = None;
                    }

                    cx.notify();
                }
            }))
            .on_click(cx.listener(move |this, _, window, cx| {
                if this.form.is_none() {
                    this.open_note(&open_id, window, cx);
                    this.look_at(Some(pick.clone()), true, window, cx);
                } else if this
                    .remarks
                    .as_ref()
                    .is_some_and(|remarks| remarks.active.as_ref() != Some(&pick))
                {
                    this.look_at(Some(pick.clone()), true, window, cx);
                }
            }))
            .into_any_element()
    }

    /// The card of a comment that is being written.
    fn new_card(&self, remarks: &Remarks, about: &str) -> AnyElement {
        let name = me();

        self.remark_box(true)
            .when(!about.is_empty(), |this| {
                this.child(div().flex().child(self.quoted(about, true)))
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(9.))
                    .child(self.face(&name))
                    .child(
                        div()
                            .text_size(px(13.))
                            .font_weight(FontWeight::MEDIUM)
                            .child(name),
                    ),
            )
            .child(self.remark_field(remarks))
            .into_any_element()
    }

    pub(super) fn remarks_panel(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let remarks = self.remarks.as_ref()?;
        let look = self.look;
        let now = now_secs();
        let on_note = self.form.is_some();
        let room = remarks.room.get();
        let mut cards: Vec<(Option<Key>, Option<f32>, AnyElement)> = self
            .placed_rows(remarks.all, cx)
            .into_iter()
            .map(|(row, top)| {
                let card = self.remark_card(remarks, &row, now, cx);

                (Some(row.key), top, card)
            })
            .collect();
        let count = cards.len();
        let done = self.remark_rows(true).iter().any(|row| row.comment.done);

        if let Writing::New(about, nth) = &remarks.writing {
            let top = self
                .words_of(
                    &Comment {
                        about: about.clone(),
                        nth: *nth,
                        ..Comment::default()
                    },
                    cx,
                )
                .and_then(|(area, range)| Some(f32::from(area.read(cx).point_of(range.start)?.y)));
            // Before the first one whose words are further down.
            let at = match top {
                Some(top) => cards
                    .iter()
                    .position(|(_, other, _)| other.is_some_and(|other| other > top))
                    .unwrap_or(cards.len()),
                None => 0,
            };

            cards.insert(at, (None, top, self.new_card(remarks, about)));
        }

        let high = f32::from(room.size.height);
        let heights: Vec<f32> = {
            let heights = remarks.heights.borrow();

            cards
                .iter()
                .map(|(key, _, _)| heights.get(key).copied().unwrap_or(96.))
                .collect()
        };
        let total: f32 = heights.iter().map(|height| height + GAP).sum();
        let page = self.note_scroll.max_offset().y.abs();
        // Beside their words, unless some could not be reached there.
        let beside = !self.is_small()
            && !self.noted_fields().is_empty()
            && (page > px(1.) || total < high - 12.);
        let none = cards.is_empty();
        let body = if beside {
            let start = f32::from(self.note_scroll.bounds().top() + self.note_scroll.offset().y);
            let wants: Vec<(f32, f32)> = cards
                .iter()
                .zip(&heights)
                .map(|((_, top, _), height)| {
                    let top = top.unwrap_or(start + 14.) - f32::from(room.top()) - 8.;

                    (top, *height)
                })
                .collect();
            let fixed = cards.iter().position(|(key, _, _)| match key {
                Some(key) => remarks.active.as_ref() == Some(key),
                None => true,
            });
            let mut tops = stack(&wants, fixed);
            let over = tops
                .last()
                .zip(heights.last())
                .map_or(0., |(top, height)| top + height + 12. - high);

            // At the end of the page there is no scrolling to the last ones.
            if over > 0. && -self.note_scroll.offset().y >= page - px(1.) {
                for top in &mut tops {
                    *top -= over;
                }
            }

            div()
                .size_full()
                .relative()
                .overflow_hidden()
                .children(cards.into_iter().zip(tops).map(|((key, _, card), top)| {
                    div()
                        .absolute()
                        .left(px(12.))
                        .right(px(12.))
                        .top(px(top))
                        .child(self.measured(key, card, cx))
                }))
                .into_any_element()
        } else {
            div()
                .id("remarks")
                .size_full()
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .gap(px(GAP))
                .p_3()
                .children(
                    cards
                        .into_iter()
                        .map(|(key, _, card)| self.measured(key, card, cx).flex_shrink_0()),
                )
                .into_any_element()
        };
        let place = remarks.room.clone();
        let view = cx.entity().downgrade();

        Some(
            corners(div(), self.panel_corners())
                .map(|this| match self.is_small() {
                    true => this.flex_1().min_w_0(),
                    false => this.w(px(WIDE)).flex_shrink_0(),
                })
                .h_full()
                .flex()
                .flex_col()
                .bg(rgb(look.canvas))
                .border_l_1()
                .border_color(rgba(look.line))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(4.))
                        .flex_shrink_0()
                        .h(px(HEAD))
                        .pl_4()
                        .pr_2()
                        .child(
                            div()
                                .flex_1()
                                .text_size(px(13.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(match count {
                                    0 => "Comments".to_owned(),
                                    count => format!("Comments ({count})"),
                                }),
                        )
                        .when(done, |this| {
                            this.child(self.chip("remarks-all", remarks.all, "Resolved").on_click(
                                cx.listener(|this, _, _, cx| {
                                    if let Some(remarks) = &mut this.remarks {
                                        remarks.all = !remarks.all;
                                    }

                                    cx.notify();
                                }),
                            ))
                        })
                        .when(on_note, |this| {
                            this.child(
                                self.icon_button(
                                    "remarks-new",
                                    "icons/plus.svg",
                                    "Comment on the page",
                                    false,
                                )
                                .on_click(cx.listener(
                                    |this, _, window, cx| this.remark_on_page(window, cx),
                                )),
                            )
                        })
                        .child(
                            self.icon_button(
                                "remarks-close",
                                "icons/chevrons-right.svg",
                                "Hide comments",
                                false,
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.remarks = None;
                                cx.notify();
                            })),
                        ),
                )
                .child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .relative()
                        .child(
                            canvas(
                                move |bounds, window, _| {
                                    if place.replace(bounds) != bounds {
                                        window.on_next_frame(move |_, cx| {
                                            let _ = view.update(cx, |_, cx| cx.notify());
                                        });
                                    }
                                },
                                |_, (), _, _| (),
                            )
                            .absolute()
                            .inset_0(),
                        )
                        .when(none, |this| {
                            this.child(
                                self.dim(if on_note {
                                    "No comments yet. Select words in the text to comment on them"
                                } else {
                                    "No comments in here"
                                })
                                .px_4()
                                .line_height(px(18.)),
                            )
                        })
                        .child(body)
                        // They go with the page: so does the wheel.
                        .when(beside, |this| {
                            this.on_scroll(cx.listener(|this, event: &ScrollEvent, _, cx| {
                                let offset = this.note_scroll.offset();
                                let most = this.note_scroll.max_offset().y.abs();
                                let y = offset.y + event.delta.pixel_delta(px(20.)).y;

                                this.note_scroll
                                    .set_offset(point(offset.x, y.clamp(-most, px(0.))));
                                cx.notify();
                            }))
                        })
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, window, cx| {
                                // Beside the cards: none is looked at. Not what is being written.
                                if this.remarks.as_ref().is_some_and(|remarks| {
                                    remarks.over.is_none()
                                        && remarks.active.is_some()
                                        && remarks.writing == Writing::Reply
                                        && remarks.field.read(cx).text().is_empty()
                                }) && this.pop.is_none()
                                {
                                    this.look_at(None, false, window, cx);
                                }
                            }),
                        ),
                )
                .into_any_element(),
        )
    }
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_words_of_a_comment_are_found_again() {
        let texts = ["the lake and the hill", "", "a **big** lake"];

        assert_eq!(find_words(&texts, "lake", 0), Some((0, 4..8)));
        assert_eq!(find_words(&texts, "lake", 1), Some((2, 10..14)));
        // One place is gone.
        assert_eq!(find_words(&texts, "lake", 5), Some((2, 10..14)));
        assert_eq!(find_words(&texts, "the", 1), Some((0, 13..16)));
        // Picked blocks, without their marks.
        assert_eq!(find_words(&texts, "a big lake", 0), Some((2, 0..14)));
        assert_eq!(find_words(&texts, "sea", 0), None);
        assert_eq!(find_words(&texts, "  ", 0), None);

        assert_eq!(count_before(&texts, "the", 0, 13), 1);
        assert_eq!(count_before(&texts, "lake", 2, 10), 1);
        assert_eq!(count_before(&texts, "", 2, 10), 0);
    }

    #[test]
    fn cards_make_room_for_each_other() {
        // Far apart they are where they want to be.
        assert_eq!(stack(&[(0., 50.), (200., 50.)], None), [0., 200.]);
        assert_eq!(
            stack(&[(0., 50.), (20., 50.), (30., 50.)], None),
            [0., 60., 120.]
        );
        // The one looked at stays, and the others go up and down.
        assert_eq!(
            stack(&[(0., 50.), (20., 50.), (30., 50.)], Some(1)),
            [-40., 20., 80.]
        );
        assert_eq!(
            stack(&[(0., 50.), (20., 50.), (30., 50.)], Some(2)),
            [-90., -30., 30.]
        );
        assert!(stack(&[], Some(3)).is_empty());
    }

    #[test]
    fn a_reaction_is_given_once() {
        let mut comment = Comment::default();

        toggle_like(&mut comment, "a");
        toggle_like(&mut comment, "b");
        toggle_like(&mut comment, "a");
        assert_eq!(comment.likes, ["b"]);
        assert!(part(&mut comment, Some(0)).is_none());
    }
}

// endregion: --- Tests
