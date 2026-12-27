//! Home, and every folder: all the room for what is in it, as folders with their pages looking
//! out and notes as cards. What is opened there takes the same place, under its path.

use super::{
    Notebook, Page,
    cards::{Popup, Thing, joined, last},
    database::Ghost,
    feed::Entry,
    look::spring,
    notes::kind_icon,
    when,
};
use crate::{support::time::now_secs, theme::rounded_px};
use aujar_vault::notes::{NoteKind, kits};
use gpui::{
    AnimationExt, AnyElement, Bounds, ClickEvent, Context, FontWeight, MouseButton, PathBuilder,
    Pixels, SharedString, Window, canvas, div, linear_color_stop, linear_gradient, point,
    prelude::*, px, rgb, rgba,
};

/// A card is at least this wide; as many as fit are in a row.
const CARD: f32 = 186.;
const HIGH: f32 = 236.;
/// Where the front of a folder starts.
const FLAP: f32 = 116.;
const GAP: f32 = 18.;
const EDGE: f32 = 26.;
/// The same in a small window, where two cards are beside each other.
const SMALL_EDGE: f32 = 16.;
const SMALL_CARD: f32 = 146.;
const SMALL_GAP: f32 = 12.;
/// How far its pages come out of a folder under the mouse, and its front goes down.
const LIFT: f32 = 24.;
const OPENS: f32 = 8.;
/// How far all of it rises then, and how much wider its front gets at the top, which leans out.
const RISE: f32 = 4.;
const LEAN: f32 = 3.5;
/// The pages that look out of a folder.
const PEEKS: usize = 3;

/// A note or a folder being dragged into a folder, or into the tabs.
#[derive(Debug, Clone)]
pub(super) struct Moved(pub(super) Thing);

/// Keep which card is being carried.
fn take(view: &gpui::WeakEntity<Notebook>, moved: &Moved, cx: &mut gpui::App) {
    let thing = moved.0.clone();
    let _ = view.update(cx, |view, cx| {
        view.taken = Some(thing);
        cx.notify();
    });
}

/// The folder around `path`; Home for those that are in none.
pub(super) fn parent(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(parent, _)| parent)
}

/// Those directly in `folder`.
pub(super) fn inside<'a>(folders: &'a [String], folder: &str) -> Vec<&'a str> {
    folders
        .iter()
        .map(String::as_str)
        .filter(|path| parent(path) == folder)
        .collect()
}

/// How many cards are in a row of `room`, and how wide each is.
fn fitted(room: f32, least: f32, gap: f32) -> (usize, f32) {
    let count = ((room + gap) / (least + gap)).floor().max(1.);

    (
        count as usize,
        ((room - gap * (count - 1.)) / count).floor().max(80.),
    )
}

/// The outline of a folder with its tab; without the lower part when it is only the `edge` to be
/// drawn. It is `lean` wider at the top, at each side.
fn outline(mut path: PathBuilder, bounds: Bounds<Pixels>, lean: f32, edge: bool) -> PathBuilder {
    let (left, right, top, bottom) = (bounds.left(), bounds.right(), bounds.top(), bounds.bottom());
    let middle = bounds.center().x;
    let point = |x: Pixels, y: Pixels| {
        let up = (bottom - y) / bounds.size.height.max(px(1.));
        let out = (x - middle) / (bounds.size.width / 2.).max(px(1.));

        point(x + px(lean * up * out), y)
    };
    let (round, tab) = (px(14.), px(13.));
    let end = left + bounds.size.width * 0.4;
    // The edge fades into the sides.
    let start = if edge {
        top + round * 1.6
    } else {
        bottom - round
    };

    path.move_to(point(left, start));
    path.line_to(point(left, top + round));
    path.curve_to(point(left + round, top), point(left, top));
    path.line_to(point(end - px(12.), top));
    path.cubic_bezier_to(
        point(end + px(18.), top + tab),
        point(end + px(1.), top),
        point(end + px(5.), top + tab),
    );
    path.line_to(point(right - round, top + tab));
    path.curve_to(point(right, top + tab + round), point(right, top + tab));

    if edge {
        path.line_to(point(right, start + tab));
        return path;
    }

    path.line_to(point(right, bottom - round));
    path.curve_to(point(right - round, bottom), point(right, bottom));
    path.line_to(point(left + round, bottom));
    path.curve_to(point(left, bottom - round), point(left, bottom));
    path.close();
    path
}

/// The back of a folder, and the pages behind the first one, each a little askew.
///
/// `lift` is how far they are out of it, 0 to 1.
fn paint_back(
    bounds: Bounds<Pixels>,
    (back, paper, line): (u32, u32, u32),
    (behind, lift): (usize, f32),
    window: &mut Window,
) {
    if let Ok(path) = outline(PathBuilder::fill(), bounds, 0., false).build() {
        window.paint_path(path, rgb(back));
    }

    let middle = f32::from(bounds.center().x);
    let half = f32::from(bounds.size.width) / 2. - 19.;
    let (top, bottom) = (
        f32::from(bounds.top()) + 31. - LIFT * 0.9 * lift,
        f32::from(bounds.bottom()) - 20. - LIFT * 0.9 * lift,
    );

    for angle in [0.028_f32, -0.02].into_iter().take(behind).rev() {
        // They spread as they come out.
        let angle = angle * (1. + 1.7 * lift);
        let turned = |x: f32, y: f32| {
            let y = y - (bottom - top) / 2.;

            point(
                px(middle + x * angle.cos() - y * angle.sin()),
                px((top + bottom) / 2. + x * angle.sin() + y * angle.cos()),
            )
        };
        let high = bottom - top;
        let corners = [
            turned(-half, 0.),
            turned(half, 0.),
            turned(half, high),
            turned(-half, high),
        ];
        let mut sheet = PathBuilder::fill();
        let mut rim = PathBuilder::stroke(px(1.));

        sheet.add_polygon(&corners, true);
        rim.add_polygon(&corners, true);

        if let Ok(path) = sheet.build() {
            window.paint_path(path, rgb(paper));
        }

        if let Ok(path) = rim.build() {
            window.paint_path(path, rgba((line & !0xff) | 0x14));
        }
    }
}

/// The front: one sees the page through its upper part.
fn paint_flap(bounds: Bounds<Pixels>, (front, line): (u32, u32), lean: f32, window: &mut Window) {
    if let Ok(path) = outline(PathBuilder::fill(), bounds, lean, false).build() {
        window.paint_path(
            path,
            linear_gradient(
                180.,
                linear_color_stop(rgba((front << 8) | 0x9c), 0.),
                linear_color_stop(rgba((front << 8) | 0xfa), 0.58),
            ),
        );
    }

    if let Ok(path) = outline(PathBuilder::stroke(px(1.)), bounds, lean, true).build() {
        window.paint_path(path, rgba(line));
    }
}

/// `over` laid on `under`, with `part` of 255.
fn blended(under: u32, over: u32, part: u32) -> u32 {
    [16, 8, 0].into_iter().fold(0, |color, shift| {
        let of = |color: u32| (color >> shift) & 0xff;

        color | (((of(under) * (255 - part) + of(over) * part) / 255) << shift)
    })
}

impl Notebook {
    /// Whether folders are shown this way now.
    pub(super) fn in_gallery(&self) -> bool {
        self.gallery && matches!(self.page, Page::Folder(_))
    }

    /// Where Esc leads from a folder.
    pub(super) fn folder_around(&self) -> Option<Page> {
        match &self.page {
            Page::Folder(folder) if self.in_gallery() && !folder.is_empty() => {
                Some(Page::Folder(parent(folder).to_owned()))
            }
            _ => None,
        }
    }

    /// The way to what is shown. The last part is where one is, the others lead back.
    pub(super) fn crumbs(&self, open: Option<String>, cx: &mut Context<Self>) -> gpui::Div {
        let look = self.look;
        let Page::Folder(folder) = &self.page else {
            return div();
        };
        let named = open.as_ref().is_some_and(String::is_empty);
        let mut paths = vec![String::new()];

        for (at, _) in folder.match_indices('/') {
            paths.push(folder[..at].to_owned());
        }

        if !folder.is_empty() {
            paths.push(folder.clone());
        }

        let last = paths.len() - 1;
        let parts: Vec<AnyElement> = paths
            .into_iter()
            .enumerate()
            .map(|(index, path)| {
                let here = index == last && open.is_none();
                let locked = here && self.notes.is_locked_folder(&path);
                let page = Page::Folder(path);

                div()
                    .flex()
                    .items_center()
                    .min_w_0()
                    .when(index > 0, |this| {
                        this.child(self.icon("icons/chevron-right.svg", 12., look.ink3))
                    })
                    .child(
                        rounded_px(div(), 6.)
                            .id(("crumb", index))
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .min_w_0()
                            .px(px(6.))
                            .py(px(3.))
                            .cursor_pointer()
                            .hover(move |style| style.bg(rgba(look.fill2)))
                            .when(here, |this| {
                                this.text_color(rgb(look.ink))
                                    .font_weight(FontWeight::SEMIBOLD)
                            })
                            .when(index == 0, |this| {
                                this.child(self.icon("icons/home.svg", 14., look.ink2))
                            })
                            .child(div().truncate().child(page.title()))
                            .when(locked, |this| {
                                this.child(self.icon("icons/lock.svg", 12., look.ink3))
                            })
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.go(page.clone(), window, cx);
                            })),
                    )
                    .into_any_element()
            })
            .collect();

        // An open board has its name in a field after this.
        let open = open.filter(|title| !title.is_empty());

        div()
            .when(!named, gpui::Styled::flex_1)
            .min_w_0()
            .flex()
            .items_center()
            .text_size(px(13.))
            .text_color(rgb(look.ink2))
            .children(parts)
            .children(open.map(|title| {
                let locked = self.is_open_locked();

                div()
                    .flex()
                    .items_center()
                    .min_w_0()
                    .child(self.icon("icons/chevron-right.svg", 12., look.ink3))
                    .child(
                        div()
                            .px(px(6.))
                            .truncate()
                            .text_color(rgb(look.ink))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(title),
                    )
                    .when(locked, |this| {
                        this.child(self.icon("icons/lock.svg", 12., look.ink3))
                    })
            }))
    }

    fn paper(&self, entry: &Entry) -> u32 {
        let paper = if self.look.dark { 0x1d2028 } else { 0xffffff };

        entry
            .color
            .rgb()
            .map_or(paper, |color| blended(paper, color, 0x2b))
    }

    /// The start of a note, fading out where the paper ends.
    fn written(&self, entry: &Entry, cx: &mut Context<Self>) -> gpui::Div {
        let look = self.look;
        let paper = self.paper(entry) << 8;

        div()
            .flex_1()
            .min_h_0()
            .relative()
            .overflow_hidden()
            .children(self.entry_picture(entry, 96., cx))
            .child(
                div()
                    .text_size(px(13.5))
                    .line_height(px(18.))
                    .line_clamp(3)
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(entry.title.clone()),
            )
            .child(
                div()
                    .pt(px(7.))
                    .text_size(px(10.5))
                    .line_height(px(16.))
                    .text_color(rgb(look.ink2))
                    .child(entry.about.clone()),
            )
            .child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .bottom_0()
                    .h(px(26.))
                    .bg(linear_gradient(
                        180.,
                        linear_color_stop(rgba(paper), 0.),
                        linear_color_stop(rgba(paper | 0xff), 1.),
                    )),
            )
    }

    /// The round button with the menu of a card, seen while the mouse is over the card.
    fn card_button(
        &self,
        (id, group): (String, &SharedString),
        thing: Thing,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let menu = self.card_menu(&thing, cx);
        let open = menu.is_some();

        div()
            .relative()
            .flex_shrink_0()
            .when(!open, |this| {
                this.invisible()
                    .group_hover(group.clone(), |style| style.visible())
            })
            .child(
                self.ringed(id, "icons/more.svg", "More", open)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.pop = Some(Popup::Card(thing.clone()));
                        cx.notify();
                    })),
            )
            .children(menu)
            .into_any_element()
    }

    fn folder_card(
        &self,
        index: usize,
        path: &str,
        wide: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let look = self.look;
        let (count, peeks) = self.in_folder(path);
        let (back, front, line) = if look.dark {
            (0x2b2f39, 0x2b2f39, 0xffffff30)
        } else {
            (0xd3d8e2, 0xe3e7ee, 0x0f111530)
        };
        let paper = if look.dark { 0x1d2028 } else { 0xffffff };
        let group = SharedString::from(format!("folder-{index}"));
        let behind = peeks.len().saturating_sub(1);
        let page = peeks.first().map(|entry| {
            rounded_px(div(), 9.)
                .absolute()
                .left(px(16.))
                .right(px(16.))
                .p(px(13.))
                .flex()
                .bg(rgb(self.paper(entry)))
                .border_1()
                .border_color(rgba(look.line))
                .child(self.written(entry, cx))
        });
        let editing = self
            .folder_edit
            .as_ref()
            .filter(|edit| edit.on_card && edit.folder == path)
            .map(|edit| edit.name.clone());
        let (open, add, into) = (path.to_owned(), path.to_owned(), path.to_owned());
        let menu = self.card_button(
            (format!("folder-more-{index}"), &group),
            Thing::Folder(path.to_owned()),
            cx,
        );
        let name = match editing {
            Some(field) => div()
                .id(("folder-name", index))
                .on_click(|_, _, cx| cx.stop_propagation())
                .child(self.boxed(field))
                .into_any_element(),
            None => div()
                .flex()
                .items_center()
                .gap(px(5.))
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .text_size(px(14.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(Page::Folder(path.to_owned()).title()),
                )
                .when(self.notes.is_pinned(path), |this| {
                    this.child(self.icon("icons/pin.svg", 11., look.ink3))
                })
                .when(self.notes.is_locked_folder(path), |this| {
                    this.child(self.icon("icons/lock.svg", 11., look.ink3))
                })
                .into_any_element(),
        };
        let thing = Thing::Folder(path.to_owned());
        let tick = self.card_circle(&thing);

        let ghost = SharedString::from(last(path).to_owned());
        let under = path.to_owned();
        let view = cx.entity().downgrade();
        // It stays open while its menu is.
        let over = self.lifted.as_deref() == Some(path)
            || matches!(&self.pop, Some(Popup::Card(open) | Popup::Sort(open, _)) if *open == thing);
        let card = rounded_px(div(), 14.)
            .id(("folder-card", index))
            .group(group.clone())
            .relative()
            .w(px(wide))
            .h(px(HIGH))
            .cursor_pointer()
            .drag_over::<Moved>(move |style, _, _, _| style.bg(rgba(look.selected)))
            .on_drop(cx.listener(move |this, moved: &Moved, _, cx| {
                this.put_thing(&moved.0, &into, cx);
            }))
            // Its place stays empty while it is carried.
            .when(self.is_carried(&thing, cx), |this| this.opacity(0.3))
            .on_drag(Moved(thing.clone()), move |moved, offset, _, cx| {
                take(&view, moved, cx);

                let ghost = Ghost(ghost.clone(), look.raise, look.ink, offset);

                cx.new(|_| ghost)
            })
            .on_hover(cx.listener(move |this, over: &bool, _, cx| {
                if *over {
                    this.lifted = Some(under.clone());
                } else if this.lifted.as_deref() == Some(under.as_str()) {
                    this.lifted = None;
                }

                cx.notify();
            }))
            .on_mouse_down(
                MouseButton::Right,
                self.opens_menu(Popup::Card(thing.clone()), cx),
            )
            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                if this.manage.is_some() {
                    this.toggle_picked(&thing);
                    cx.notify();
                } else if event.modifiers().shift {
                    this.start_picking(Some(thing.clone()), window, cx);
                } else if event.modifiers().secondary(cx) {
                    this.open_in_tab(&Thing::Folder(open.clone()), window, cx);
                } else {
                    this.go(Page::Folder(open.clone()), window, cx);
                }
            }));
        let flap = (front, line);
        let front = div()
            .absolute()
            .left_0()
            .right_0()
            .child(
                div()
                    .absolute()
                    .left(px(14.))
                    .right(px(9.))
                    .bottom(px(11.))
                    .child(name)
                    .child(self.dim(match count {
                        0 => "Empty".to_owned(),
                        1 => "1 item".to_owned(),
                        count => format!("{count} items"),
                    })),
            )
            // Over the name's end, which has all of the width without them.
            .child(
                div()
                    .absolute()
                    .right(px(9.))
                    .bottom(px(9.))
                    .flex()
                    .gap(px(6.))
                    // Things are picked then, not opened.
                    .when(self.manage.is_some(), |this| this.invisible())
                    .child(
                        self.ringed(
                            format!("folder-add-{index}"),
                            "icons/plus.svg",
                            "New document in it",
                            false,
                        )
                        .invisible()
                        .group_hover(group, |style| style.visible())
                        .on_click(cx.listener(
                            move |this, _, window, cx| {
                                cx.stop_propagation();
                                this.go(Page::Folder(add.clone()), window, cx);
                                this.new_note(NoteKind::Document, window, cx);
                            },
                        )),
                    )
                    .child(menu),
            );
        // While the mouse is over it, it rises, its front leans out and its pages come up. Its box
        // stays, or the mouse would no longer be over it at the lower edge.
        let filled = move |card: gpui::Stateful<gpui::Div>, lift: f32| {
            let rise = RISE * lift;

            card.child(
                canvas(
                    |_, _, _| {},
                    move |bounds, (), window, _| {
                        paint_back(bounds, (back, paper, line), (behind, lift), window);
                    },
                )
                .absolute()
                .left_0()
                .right_0()
                .top(px(-rise))
                .bottom(px(rise)),
            )
            .children(page.map(|page| {
                page.top(px(36. - LIFT * lift - rise))
                    .bottom(px(16. + LIFT * lift + rise))
            }))
            // Under the name and the buttons of the front.
            .child(
                canvas(
                    |_, _, _| {},
                    move |bounds, (), window, _| paint_flap(bounds, flap, LEAN * lift, window),
                )
                .absolute()
                .left_0()
                .right_0()
                .top(px(FLAP + OPENS * lift - rise))
                .bottom(px(rise)),
            )
            .child(front.top(px(FLAP)).bottom(px(rise)))
            .children(tick)
        };

        if self.settings.appearance.animations {
            let id = SharedString::from(format!("lift-{path}"));

            card.with_spring(id, spring(over), move |card, lift| filled(card, lift.0))
                .into_any_element()
        } else {
            filled(card, if over { 1. } else { 0. }).into_any_element()
        }
    }

    /// How many things are directly in a folder, and the newest notes anywhere in it.
    fn in_folder(&self, path: &str) -> (usize, Vec<Entry>) {
        let mut notes = self.kept_notes("", &|note| note.is_in(path));
        let direct = notes.iter().filter(|note| note.folder == path).count();

        notes.sort_by_key(|note| std::cmp::Reverse((note.pinned, note.updated)));

        (
            direct + inside(&self.notes.folders(), path).len(),
            notes.into_iter().take(PEEKS).map(Entry::of).collect(),
        )
    }

    fn put_thing(&mut self, thing: &Thing, folder: &str, cx: &mut Context<Self>) {
        match thing {
            Thing::Note(id) => self.put_in(id, folder, cx),
            // Not into itself or what is in it.
            Thing::Folder(path) if folder == path || folder.starts_with(&format!("{path}/")) => {}
            Thing::Folder(path) => {
                self.shift_folder(path, &joined(folder, last(path)));
                cx.notify();
            }
        }
    }

    pub(super) fn put_in(&mut self, id: &str, folder: &str, cx: &mut Context<Self>) {
        // Words typed there last go along.
        self.save_note(cx);

        let moved = self.notes.file_under(id, folder);

        if self.report(moved.map_err(|error| error.to_string())) {
            let name = Page::Folder(folder.to_owned()).title();

            if let Some(form) = self.form.as_mut().filter(|form| form.id() == Some(id)) {
                folder.clone_into(&mut form.note.folder);
                form.set_folder(folder, cx);
            }

            self.say(format!("Moved to {name}"));
        }

        cx.notify();
    }

    fn is_carried(&self, thing: &Thing, cx: &gpui::App) -> bool {
        self.taken.as_ref() == Some(thing) && cx.has_active_drag()
    }

    fn note_card(&self, entry: Entry, wide: f32, now: u64, cx: &mut Context<Self>) -> AnyElement {
        let look = self.look;
        let (kind, id, moved) = (
            entry.kind,
            entry.id.clone(),
            Moved(Thing::Note(entry.id.clone())),
        );
        let view = cx.entity().downgrade();
        let ghost = SharedString::from(entry.title.clone());
        let group = SharedString::from(format!("note-{id}"));
        let menu = self.card_button(
            (format!("note-more-{id}"), &group),
            Thing::Note(id.clone()),
            cx,
        );

        let tick = self.card_circle(&Thing::Note(id.clone()));
        let locked = self.is_locked_thing(&Thing::Note(id.clone()));

        rounded_px(div(), 12.)
            .id(SharedString::from(format!("home-{id}")))
            .group(group)
            .relative()
            .w(px(wide))
            .h(px(HIGH))
            .p(px(15.))
            .pb(px(9.))
            .flex()
            .flex_col()
            .cursor_pointer()
            .bg(rgb(self.paper(&entry)))
            .border_1()
            .border_color(rgba(look.line2))
            .hover(move |style| style.border_color(rgba((look.accent << 8) | 0x88)))
            .on_mouse_down(
                MouseButton::Right,
                self.opens_menu(Popup::Card(Thing::Note(id.clone())), cx),
            )
            .child(self.written(&entry, cx))
            .children(self.entry_reminder(&entry))
            .child(
                div()
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .gap(px(6.))
                    .h(px(28.))
                    .mr(px(-7.))
                    .text_size(px(11.))
                    .text_color(rgb(look.ink3))
                    .child(self.icon(entry.icon, 13., look.ink3))
                    .child(div().flex_1().child(when::short(entry.changed, now)))
                    .when(entry.pinned, |this| {
                        this.child(self.icon("icons/pin.svg", 12., look.ink3))
                    })
                    .when(locked, |this| {
                        this.child(self.icon("icons/lock.svg", 12., look.ink3))
                    })
                    .child(menu),
            )
            .children(tick)
            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                if this.manage.is_some() {
                    this.toggle_picked(&Thing::Note(id.clone()));
                    cx.notify();
                } else if event.modifiers().shift {
                    this.start_picking(Some(Thing::Note(id.clone())), window, cx);
                } else if event.modifiers().secondary(cx) {
                    this.open_in_tab(&Thing::Note(id.clone()), window, cx);
                } else {
                    this.open_entry(kind, &id, window, cx);
                }
            }))
            .when(self.is_carried(&moved.0, cx), |this| this.opacity(0.3))
            .on_drag(moved, move |moved, offset, _, cx| {
                take(&view, moved, cx);

                let ghost = Ghost(ghost.clone(), look.raise, look.ink, offset);

                cx.new(|_| ghost)
            })
            .into_any_element()
    }

    /// What can be made here, while there is nothing.
    fn first_things(&self, cx: &mut Context<Self>) -> AnyElement {
        let kinds = NoteKind::ALL.map(|kind| {
            self.button(kind.label(), kind.label(), false)
                .flex_row_reverse()
                .gap_2()
                .child(self.icon(kind_icon(kind), 14., super::notes::kind_color(kind)))
                .on_click(cx.listener(move |this, _, window, cx| this.new_note(kind, window, cx)))
        });

        div()
            .flex()
            .flex_col()
            .items_center()
            .gap_4()
            .pt(px(120.))
            .child(
                div()
                    .text_size(px(17.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Nothing here yet"),
            )
            .child(self.dim("Start with one of these"))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .justify_center()
                    .gap_2()
                    .children(kinds)
                    .child(
                        self.button("first-folder", "Folder", false)
                            .flex_row_reverse()
                            .gap_2()
                            .child(self.icon("icons/folder.svg", 14., 0xd99a2b))
                            .on_click(
                                cx.listener(|this, _, window, cx| this.new_folder(window, cx)),
                            ),
                    ),
            )
            .when(self.page == Page::Folder(String::new()), |this| {
                let starts: Vec<_> = kits::KITS
                    .into_iter()
                    .filter(|kit| self.settings.notes.kits.iter().any(|id| id == kit.id))
                    .flat_map(|kit| kit.notes())
                    .map(|note| {
                        self.button(
                            format!("start-{}", note.title),
                            kits::name_of(&note.title),
                            false,
                        )
                        .flex_row_reverse()
                        .gap_2()
                        .child(self.icon(
                            kind_icon(note.kind),
                            14.,
                            super::notes::kind_color(note.kind),
                        ))
                        .on_click(cx.listener(
                            move |this, _, window, cx| {
                                this.start_from(&note, window, cx);
                            },
                        ))
                    })
                    .collect();

                this.child(self.dim("What will you use it for? Choose any, for fitting templates"))
                    .child(self.kit_chips(cx).justify_center().max_w(px(620.)))
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .justify_center()
                            .gap_2()
                            .max_w(px(760.))
                            .children(starts),
                    )
                    .child(self.dim("Or look around first"))
                    .child(
                        self.button("first-demo", "Add the Demo Folders", false)
                            .on_click(cx.listener(|this, _, window, cx| this.add_demo(window, cx))),
                    )
            })
            .into_any_element()
    }

    /// The folder shown, over all the room beside the sidebar.
    pub(super) fn home(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let look = self.look;
        let Page::Folder(folder) = &self.page else {
            return div().into_any_element();
        };
        let now = now_secs();
        let query = self.search.read(cx).text().trim().to_lowercase();
        let small = self.is_small();
        let edge = if small { SMALL_EDGE } else { EDGE };
        // The window's border takes a pixel at each side.
        let room = f32::from(self.room(window).width) - self.list_left() - edge * 2. - 2.;
        let (least, gap) = if small {
            (SMALL_CARD, SMALL_GAP)
        } else {
            (CARD, GAP)
        };
        let (_, wide) = fitted(room, least, gap);
        let all = self.notes.folders();
        let mut folders: Vec<&str> = if query.is_empty() {
            inside(&all, folder)
        } else {
            // Searching looks into the folders too.
            all.iter()
                .map(String::as_str)
                .filter(|path| folder.is_empty() || path.starts_with(&format!("{folder}/")))
                .filter(|path| {
                    Page::Folder((*path).to_owned())
                        .title()
                        .to_lowercase()
                        .contains(&query)
                })
                .collect()
        };
        // Pinned ones first, else as they were.
        folders.sort_by_key(|path| !self.notes.is_pinned(path));

        if let Some(shelf) = &self.shelf {
            return self.shelf_page(shelf, cx);
        }

        let entries = self.entries(cx);
        let (count, left) = (entries.len(), entries.len().saturating_sub(self.shown));
        let nothing = folders.is_empty() && count == 0;
        let mut cards: Vec<AnyElement> = folders
            .into_iter()
            .enumerate()
            .map(|(index, path)| self.folder_card(index, path, wide, cx))
            .collect();

        for entry in entries.into_iter().take(self.shown) {
            cards.push(self.note_card(entry, wide, now, cx));
        }

        div()
            .size_full()
            .flex()
            .flex_col()
            // The bar of a small window has these.
            .when(!small || self.manage.is_some(), |this| {
                this.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .flex_shrink_0()
                        .h(px(48.))
                        .pl(px(edge - 6.))
                        .pr(px(10.))
                        .border_b_1()
                        .border_color(rgba(look.line))
                        .map(|this| match self.pick_head(room, cx) {
                            Some(head) => this.child(head),
                            None => this
                                .child(self.crumbs(None, cx))
                                .children(self.home_buttons(cx)),
                        }),
                )
            })
            .children(self.folder_bar(cx))
            .child(
                div()
                    .id("home")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.home_scroll)
                    .px(px(edge))
                    .py(px(if small { 12. } else { 22. }))
                    // Under the round button.
                    .when(small, |this| this.pb(px(90.)))
                    .children(self.small_name())
                    .map(|this| match nothing {
                        true if query.is_empty() => this.child(self.first_things(cx)),
                        true => this.child(self.dim("Nothing matches").py_12().text_center()),
                        false => this.child(div().flex().flex_wrap().gap(px(gap)).children(cards)),
                    })
                    .when(left > 0, |this| {
                        this.child(
                            div().flex().justify_center().py_4().child(
                                self.button(
                                    "more-cards",
                                    format!("Show more ({left} left)"),
                                    false,
                                )
                                .on_click(cx.listener(
                                    |this, _, _, cx| {
                                        this.shown += super::feed::ROWS;
                                        cx.notify();
                                    },
                                )),
                            ),
                        )
                    })
                    // Nothing under the cards starts moving the window.
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()),
            )
            .into_any_element()
    }
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_shows_only_what_is_directly_in_it() {
        let folders = ["Work", "Work/Trips", "Work/Trips/Pokhara", "Home"].map(str::to_owned);

        assert_eq!(inside(&folders, ""), ["Work", "Home"]);
        assert_eq!(inside(&folders, "Work"), ["Work/Trips"]);
        assert!(inside(&folders, "Home").is_empty());
    }

    #[test]
    fn a_color_is_laid_over_another() {
        assert_eq!(blended(0x102030, 0xffffff, 0), 0x102030);
        assert_eq!(blended(0x102030, 0xa0b0c0, 255), 0xa0b0c0);
        assert_eq!(blended(0x000000, 0xff0000, 128), 0x800000);
    }

    #[test]
    fn cards_fill_the_row() {
        for room in [120., 196., 500., 908., 1600.] {
            let (count, wide) = fitted(room, CARD, GAP);

            assert!(count as f32 * wide + (count - 1) as f32 * GAP <= room);
        }

        assert_eq!(fitted(500., CARD, GAP).0, 2);
        // As narrow as the window gets, two are beside each other.
        let least = super::super::shell_place::LEAST.0 - SMALL_EDGE * 2. - 2.;

        assert_eq!(fitted(least, SMALL_CARD, SMALL_GAP).0, 2);
    }
}

// endregion: --- Tests
