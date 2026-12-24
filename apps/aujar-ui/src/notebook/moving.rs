//! The dialog that asks where to: every folder as a tree, with a search beside it.

use super::{
    Notebook, Page,
    cards::{Thing, joined, last},
    home::{inside, parent},
    tree::is_seen,
};
use crate::{text_area::TextArea, theme::rounded_px};
use gpui::{
    AnyElement, Context, Entity, Focusable, FontWeight, ScrollHandle, SharedString, Window, div,
    prelude::*, px, rgb, rgba,
};
use std::collections::BTreeSet;

/// Folders found that are listed.
const MOST: usize = 60;
const STEP: f32 = 20.;

pub(super) struct Moving {
    things: Vec<Thing>,
    /// They were picked with Manage.
    many: bool,
    pub(super) search: Entity<TextArea>,
    /// The folders whose folders are seen.
    open: BTreeSet<String>,
    to: Option<String>,
    rows: ScrollHandle,
}

/// Whether `thing`, which is in the folder `now`, can go to `place`: not into itself, and not
/// where it is.
fn can_go(thing: &Thing, now: &str, place: &str) -> bool {
    place != now
        && match thing {
            Thing::Folder(path) => place != path && !place.starts_with(&format!("{path}/")),
            Thing::Note(_) => true,
        }
}

/// The folders whose name has all the words of `query`; those that start with it first.
fn found<'a>(folders: &'a [String], query: &str) -> Vec<&'a str> {
    let query = query.trim().to_lowercase();
    let mut found: Vec<&str> = folders
        .iter()
        .map(String::as_str)
        .filter(|path| {
            let name = path.to_lowercase();

            query.split_whitespace().all(|word| name.contains(word))
        })
        .collect();

    found.sort_by_key(|path| !last(path).to_lowercase().starts_with(&query));
    found
}

impl Notebook {
    /// Ask where `things` should go.
    pub(super) fn ask_where(
        &mut self,
        things: Vec<Thing>,
        many: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if things.is_empty() {
            return;
        }

        let search = self.field("", "Search destinations", false, window, cx);

        window.focus(&search.focus_handle(cx), cx);
        self.pop = None;
        self.moving = Some(Moving {
            things,
            many,
            search,
            open: BTreeSet::from([String::new()]),
            to: None,
            rows: ScrollHandle::new(),
        });
        cx.notify();
    }

    /// The folder it is in.
    fn folder_around_thing(&self, thing: &Thing) -> String {
        match thing {
            Thing::Folder(path) => parent(path).to_owned(),
            Thing::Note(id) => self
                .notes
                .get(id)
                .map(|note| note.folder.clone())
                .unwrap_or_default(),
        }
    }

    /// Whether what is asked about can go to `place`. Of many, those already there stay.
    fn can_move_to(&self, moving: &Moving, place: &str) -> bool {
        let goes = |thing: &Thing| can_go(thing, &self.folder_around_thing(thing), place);
        let into_itself = moving.things.iter().any(|thing| {
            matches!(thing, Thing::Folder(path)
                if place == path || place.starts_with(&format!("{path}/")))
        });

        !self.notes.is_locked_folder(place) && !into_itself && moving.things.iter().any(goes)
    }

    /// Choose a folder, and show it in the tree.
    fn aim_at(&mut self, place: &str) {
        let Some(moving) = &self.moving else {
            return;
        };

        if !self.can_move_to(moving, place) {
            return;
        }

        let all = self.notes.folders();

        if let Some(moving) = &mut self.moving {
            moving.to = Some(place.to_owned());
            moving.open.extend(
                place
                    .match_indices('/')
                    .map(|(at, _)| place[..at].to_owned()),
            );

            // Home is the first row.
            let row = all
                .iter()
                .filter(|path| is_seen(path, &moving.open))
                .position(|path| path == place)
                .map_or(0, |at| at + 1);

            moving.rows.scroll_to_item(row);
        }
    }

    /// Enter in the search: choose the first one found, and with one chosen, move.
    pub(super) fn submit_moving(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(moving) = &self.moving else {
            return;
        };

        if moving.to.is_some() {
            self.finish_moving(window, cx);
            return;
        }

        let query = moving.search.read(cx).text().to_owned();
        let folders = self.notes.folders();
        let first = found(&folders, &query)
            .into_iter()
            .find(|place| self.can_move_to(moving, place));

        if let Some(place) = first.filter(|_| !query.trim().is_empty()) {
            self.aim_at(place);
        }

        cx.notify();
    }

    fn finish_moving(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(moving) = self.moving.take() else {
            return;
        };

        window.focus(&self.focus_handle, cx);
        cx.notify();

        let Some(to) = moving.to else {
            return;
        };

        if moving.many {
            self.move_many(&to, cx);
            return;
        }

        for thing in &moving.things {
            match thing {
                Thing::Folder(path) => {
                    let new = joined(&to, last(path));

                    if self.shift_folder(path, &new) {
                        let name = Page::Folder(to.clone()).title();

                        self.say(format!("Moved to {name}"));
                    }
                }
                Thing::Note(id) => self.put_in(id, &to, cx),
            }
        }
    }

    pub(super) fn is_place_search(&self, area: &Entity<TextArea>) -> bool {
        self.moving
            .as_ref()
            .is_some_and(|moving| moving.search == *area)
    }

    /// Other words are looked for: what was chosen before is not what is meant now.
    pub(super) fn search_places(&mut self, cx: &mut Context<Self>) {
        if let Some(moving) = &mut self.moving {
            moving.to = None;
        }

        cx.notify();
    }

    fn place_row(
        &self,
        id: String,
        moving: &Moving,
        place: &str,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        let look = self.look;
        let can = self.can_move_to(moving, place);
        let on = moving.to.as_deref() == Some(place);
        let place = place.to_owned();

        rounded_px(div(), 7.)
            .id(SharedString::from(id))
            .flex()
            .items_center()
            .flex_shrink_0()
            .gap(px(8.))
            .h(px(30.))
            .px_2()
            .text_size(px(13.))
            .text_color(rgb(if can { look.ink } else { look.ink3 }))
            .when(on, |this| this.bg(rgba(look.selected)))
            .when(can, |this| {
                this.cursor_pointer()
                    .when(!on, |this| {
                        this.hover(move |style| style.bg(rgba(look.fill2)))
                    })
                    .on_click(
                        cx.listener(move |this, event: &gpui::ClickEvent, window, cx| {
                            this.aim_at(&place);

                            if event.click_count() == 2 {
                                this.finish_moving(window, cx);
                            }

                            cx.notify();
                        }),
                    )
            })
    }

    /// Beside the tree: Home and what is pinned, or what was found.
    fn shortcuts(
        &self,
        moving: &Moving,
        all: &[String],
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let look = self.look;
        let query = moving.search.read(cx).text().to_owned();
        let places: Vec<&str> = if query.trim().is_empty() {
            std::iter::once("")
                .chain(
                    all.iter()
                        .map(String::as_str)
                        .filter(|path| self.notes.is_pinned(path)),
                )
                .collect()
        } else {
            found(all, &query)
        };

        if places.is_empty() {
            return vec![self.dim("No folder has this name").p_2().into_any_element()];
        }

        places
            .into_iter()
            .take(MOST)
            .map(|place| {
                let page = Page::Folder(place.to_owned());
                let around = parent(place).to_owned();

                self.place_row(format!("place-{place}"), moving, place, cx)
                    .child(self.icon(page.icon(), 14., look.ink2))
                    .child(
                        div()
                            .flex_shrink_0()
                            .max_w_full()
                            .truncate()
                            .child(page.title()),
                    )
                    .when(!around.is_empty(), |this| {
                        this.child(self.dim(around).flex_1().min_w_0().truncate())
                    })
                    .into_any_element()
            })
            .collect()
    }

    /// Every folder that is seen, Home around them.
    fn place_tree(
        &self,
        moving: &Moving,
        all: &[String],
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let look = self.look;
        let home = moving.open.contains("");

        std::iter::once("")
            .chain(
                all.iter()
                    .map(String::as_str)
                    .filter(|path| home && is_seen(path, &moving.open)),
            )
            .map(|place| {
                let page = Page::Folder(place.to_owned());
                let open = moving.open.contains(place);
                let depth = if place.is_empty() {
                    0
                } else {
                    place.matches('/').count() + 1
                };
                let arrow = if open {
                    "icons/chevron-down.svg"
                } else {
                    "icons/chevron-right.svg"
                };
                let folds = !inside(all, place).is_empty();
                let folded = place.to_owned();

                self.place_row(format!("tree-{place}"), moving, place, cx)
                    .pl(px(6. + depth.min(8) as f32 * STEP))
                    .child(
                        rounded_px(div(), 5.)
                            .id(SharedString::from(format!("fold-{place}")))
                            .size(px(18.))
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .justify_center()
                            .when(folds, |this| {
                                this.cursor_pointer()
                                    .hover(move |style| style.bg(rgba(look.fill2)))
                                    .child(self.icon(arrow, 12., look.ink2))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        cx.stop_propagation();

                                        if let Some(moving) = &mut this.moving
                                            && !moving.open.remove(&folded)
                                        {
                                            moving.open.insert(folded.clone());
                                        }

                                        cx.notify();
                                    }))
                            }),
                    )
                    .child(self.icon(page.icon(), 14., look.ink2))
                    .child(div().flex_1().min_w_0().truncate().child(page.title()))
                    .into_any_element()
            })
            .collect()
    }

    pub(super) fn moving_dialog(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let look = self.look;
        let moving = self.moving.as_ref()?;
        let room = self.room(window);
        let (wide, high) = (f32::from(room.width), f32::from(room.height));
        // In a small part of the window the list goes over the tree.
        let narrow = wide < 600.;
        let searching = !moving.search.read(cx).text().trim().is_empty();
        let all = self.notes.folders();
        let from = moving
            .things
            .first()
            .map(|thing| Page::Folder(self.folder_around_thing(thing)).title())
            .unwrap_or_default();
        let title = match moving.things.len() {
            1 => format!("Move from {from} to"),
            count => format!("Move {count} things to"),
        };
        let can = moving.to.is_some();
        let list = div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .p(px(8.))
            .map(|this| {
                if narrow {
                    this.flex_shrink_0()
                        .border_b_1()
                        .when(searching, |this| this.max_h(relative_part(high)))
                } else {
                    this.w(px(236.)).flex_shrink_0().h_full().border_r_1()
                }
            })
            .border_color(rgba(look.line2))
            .child(
                rounded_px(div(), 8.)
                    .flex()
                    .items_center()
                    .flex_shrink_0()
                    .gap(px(7.))
                    .h(px(32.))
                    .px(px(9.))
                    .border_1()
                    .border_color(rgba(look.line2))
                    .bg(rgba(look.fill))
                    .child(self.icon("icons/search.svg", 14., look.ink3))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .child(moving.search.clone()),
                    ),
            )
            .when(!narrow || searching, |this| {
                this.child(
                    div()
                        .id("places")
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scroll()
                        .flex()
                        .flex_col()
                        .gap(px(1.))
                        .children(self.shortcuts(moving, &all, cx)),
                )
            });
        let tree = div()
            .id("place-tree")
            .flex_1()
            .min_w_0()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&moving.rows)
            .flex()
            .flex_col()
            .gap(px(1.))
            .p(px(8.))
            .children(self.place_tree(moving, &all, cx));

        Some(
            self.raised(14.)
                .w(px((wide - 32.).min(780.)))
                .h(px((high - 40.).min(600.)))
                .flex()
                .flex_col()
                .p(px(18.))
                .gap(px(14.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .flex_shrink_0()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_size(px(14.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(title),
                        )
                        .child(
                            self.icon_button("moving-close", "icons/x.svg", "Close   Esc", false)
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.stop_moving(window, cx);
                                })),
                        ),
                )
                .child(
                    rounded_px(div(), 8.)
                        .flex_1()
                        .min_h_0()
                        .flex()
                        .when(narrow, gpui::Styled::flex_col)
                        .overflow_hidden()
                        .border_1()
                        .border_color(rgba(look.line2))
                        .child(list)
                        .child(tree),
                )
                .child(
                    div()
                        .flex()
                        .flex_shrink_0()
                        .justify_end()
                        .gap_2()
                        .child(self.button("moving-cancel", "Cancel", false).on_click(
                            cx.listener(|this, _, window, cx| this.stop_moving(window, cx)),
                        ))
                        .child(
                            self.button("moving-ok", "OK", true)
                                .when(!can, |this| this.opacity(0.4))
                                .on_click(cx.listener(|this, _, window, cx| {
                                    if this
                                        .moving
                                        .as_ref()
                                        .is_some_and(|moving| moving.to.is_some())
                                    {
                                        this.finish_moving(window, cx);
                                    }
                                })),
                        ),
                )
                .into_any_element(),
        )
    }

    fn stop_moving(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.moving = None;
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }
}

/// What the folders found can have of a window that is `high`.
fn relative_part(high: f32) -> gpui::Pixels {
    px((high * 0.4).max(90.))
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_cannot_go_into_itself_or_where_it_is() {
        let work = Thing::Folder("Work".to_owned());
        let note = Thing::Note("a".to_owned());

        assert!(can_go(&work, "", "Workshop"));
        assert!(!can_go(&work, "", ""));
        assert!(!can_go(&work, "", "Work") && !can_go(&work, "", "Work/Trips"));
        assert!(can_go(&note, "Work", "") && can_go(&note, "Work", "Work/Trips"));
        assert!(!can_go(&note, "Work", "Work"));
    }

    #[test]
    fn folders_are_found_by_their_name_and_the_one_around_them() {
        let folders = ["Old/Trips", "Trips", "Trips/May", "Work"].map(str::to_owned);

        assert_eq!(found(&folders, "tri"), ["Old/Trips", "Trips", "Trips/May"]);
        assert_eq!(found(&folders, "may"), ["Trips/May"]);
        assert_eq!(found(&folders, "trips may"), ["Trips/May"]);
        assert!(found(&folders, "zz").is_empty());
    }
}

// endregion: --- Tests
