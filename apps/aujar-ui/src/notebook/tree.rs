//! The folders in the sidebar: each opens to what is in it, and has its menu and a `+` while
//! the mouse is over it.

use super::{
    Notebook, Page,
    cards::{Popup, Thing},
    feed::{Sort, note_name},
    home::parent,
    notes::kind_icon,
    picking::SMALL,
};
use crate::theme::rounded_px;
use aujar_vault::notes::{Note, NoteKind, Place};
use gpui::{
    AnyElement, App, Context, FontWeight, MouseButton, SharedString, Window, div, prelude::*, px,
    rgb, rgba,
};
use std::collections::BTreeSet;

/// Notes listed under a folder; the others are seen by opening it.
const MOST: usize = 40;
const STEP: f32 = 14.;

/// Whether every folder around `path` is open.
pub(super) fn is_seen(path: &str, unfolded: &BTreeSet<String>) -> bool {
    path.match_indices('/')
        .all(|(at, _)| unfolded.contains(&path[..at]))
}

impl Notebook {
    pub(super) fn tree(
        &self,
        folders: &[(String, usize)],
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let mut rows = Vec::new();

        for (path, count) in folders {
            if !self.notes.is_listed(path) || !is_seen(path, &self.unfolded) {
                continue;
            }

            let has_folders = folders
                .iter()
                .any(|(other, _)| parent(other) == path && self.notes.is_listed(other));
            let open = self.unfolded.contains(path);

            rows.push((
                path.clone(),
                self.folder_row(path, *count, (has_folders || *count > 0, open), cx),
            ));
        }

        // The notes of a folder stand after the folders in it.
        let mut out = Vec::new();
        let mut around: Vec<String> = Vec::new();

        for (path, row) in rows {
            while around
                .last()
                .is_some_and(|last| !path.starts_with(&format!("{last}/")))
            {
                if let Some(last) = around.pop() {
                    out.extend(self.notes_under(&last, cx));
                }
            }

            out.push(row);

            if self.unfolded.contains(&path) {
                around.push(path);
            }
        }

        while let Some(last) = around.pop() {
            out.extend(self.notes_under(&last, cx));
        }

        out
    }

    /// The notes directly in an open folder, in the list's order.
    fn notes_under(&self, folder: &str, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut notes: Vec<&Note> = self
            .notes
            .all()
            .iter()
            .filter(|note| note.place != Place::Trash && note.folder == folder)
            .collect();

        let sort = self.sort_in(folder);

        notes.sort_by(|a, b| {
            let order = match sort {
                Sort::Edited => b.updated.cmp(&a.updated),
                Sort::Created => b.created.cmp(&a.created),
                Sort::Title => a.heading().to_lowercase().cmp(&b.heading().to_lowercase()),
            };

            b.pinned.cmp(&a.pinned).then(order)
        });

        let left = notes.len().saturating_sub(MOST);
        let depth = depth(folder) + 1.;
        let mut rows: Vec<AnyElement> = notes
            .into_iter()
            .take(MOST)
            .map(|note| self.note_line(note, depth, cx))
            .collect();

        if left > 0 {
            let page = Page::Folder(folder.to_owned());

            rows.push(
                self.side_row_box(format!("side-left-{folder}"), depth, false)
                    .text_color(rgb(self.look.ink3))
                    .child(format!("{left} more\u{2026}"))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.go(page.clone(), window, cx);
                    }))
                    .into_any_element(),
            );
        }

        rows
    }

    /// A row of the tree, `depth` steps in.
    fn side_row_box(&self, id: String, depth: f32, on: bool) -> gpui::Stateful<gpui::Div> {
        let look = self.look;

        rounded_px(div(), 7.)
            .id(SharedString::from(id))
            .relative()
            .flex()
            .items_center()
            .flex_shrink_0()
            .gap_2()
            .h(px(29.))
            .ml(px(depth * STEP))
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
    }

    fn folder_row(
        &self,
        path: &str,
        count: usize,
        (opens, open): (bool, bool),
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let look = self.look;
        let page = Page::Folder(path.to_owned());
        let tick = self.pick_circle(&Thing::Folder(path.to_owned()), SMALL);
        let picking = tick.is_some();
        let on = self.is_marked(
            &Thing::Folder(path.to_owned()),
            self.page == page && self.form.is_none(),
        );
        let group = SharedString::from(format!("side-{path}"));
        let thing = Thing::Folder(path.to_owned());
        let picks = thing.clone();
        let (fold, add) = (path.to_owned(), path.to_owned());
        let new_menu = (self.pop == Some(Popup::AsideNew(path.to_owned()))).then(|| {
            let rows = self.new_rows(path, cx);

            self.popup("side-new-menu", 190., rows, cx)
        });
        let more_menu = self.aside_menu(&thing, cx);
        let busy = new_menu.is_some() || more_menu.is_some();
        // Under the mouse the icon opens and closes it.
        let pointed = busy || (!picking && self.pointed.as_deref() == Some(path));
        let icon = div()
            .id(SharedString::from(format!("side-fold-{path}")))
            .relative()
            .size(px(15.))
            .flex_shrink_0()
            .child(
                div()
                    .when(opens, |this| {
                        this.group_hover(group.clone(), |style| style.invisible())
                    })
                    .child(self.icon(page.icon(), 15., if on { look.accent } else { look.ink2 })),
            )
            .when(opens, |this| {
                this.child(
                    rounded_px(div(), 5.)
                        .absolute()
                        .inset(px(-3.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .invisible()
                        .group_hover(group.clone(), |style| style.visible())
                        .hover(move |style| style.bg(rgba(look.fill2)))
                        .child(self.icon(
                            if open {
                                "icons/chevron-down.svg"
                            } else {
                                "icons/chevron-right.svg"
                            },
                            14.,
                            look.ink,
                        )),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();

                    if !this.unfolded.remove(&fold) {
                        this.unfolded.insert(fold.clone());
                    }

                    cx.notify();
                }))
            });
        let buttons = div()
            .absolute()
            .right(px(3.))
            .top_0()
            .bottom_0()
            .flex()
            .items_center()
            .gap(px(1.))
            .when(!busy, |this| {
                this.invisible()
                    .group_hover(group.clone(), |style| style.visible())
            })
            .child(self.more_button(thing, more_menu, cx))
            .child(
                div()
                    .relative()
                    .child(
                        self.icon_button(
                            format!("side-add-{path}"),
                            "icons/plus.svg",
                            "New",
                            new_menu.is_some(),
                        )
                        .size(px(23.))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.pop = Some(Popup::AsideNew(add.clone()));
                            cx.notify();
                        })),
                    )
                    .children(new_menu),
            );

        self.side_row_box(format!("side-folder-{path}"), depth(path), on)
            .group(group)
            .on_hover(self.points_at(path, cx))
            .children(tick)
            .child(icon)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    // The buttons stand at its end then.
                    .when(pointed, |this| this.pr(px(44.)))
                    .child(page.title()),
            )
            .when(!pointed, |this| {
                this.child(
                    div()
                        .text_size(px(11.))
                        .text_color(rgb(look.ink3))
                        .child(count.to_string()),
                )
            })
            .when(!picking, |this| this.child(buttons))
            .on_mouse_down(
                MouseButton::Right,
                self.opens_menu(Popup::Aside(Thing::Folder(path.to_owned())), cx),
            )
            .on_click(cx.listener(move |this, _, window, cx| {
                if this.manage.is_some() {
                    this.toggle_picked(&picks);
                    cx.notify();
                } else {
                    this.go(page.clone(), window, cx);
                }
            }))
            .into_any_element()
    }

    /// The row that is lit: what is open, or while things are picked those.
    fn is_marked(&self, thing: &Thing, open: bool) -> bool {
        self.manage
            .as_ref()
            .map_or(open, |picked| picked.contains(thing))
    }

    fn note_line(&self, note: &Note, depth: f32, cx: &mut Context<Self>) -> AnyElement {
        let look = self.look;
        let thing = Thing::Note(note.id.clone());
        let open = self
            .form
            .as_ref()
            .is_some_and(|form| form.id() == Some(note.id.as_str()));
        let on = self.is_marked(&thing, open);
        let (tick, picks) = (self.pick_circle(&thing, SMALL), thing.clone());
        let picking = tick.is_some();
        let group = SharedString::from(format!("side-{}", note.id));
        let menu = self.aside_menu(&thing, cx);
        let busy = menu.is_some();
        let pointed = busy || (!picking && self.pointed.as_deref() == Some(note.id.as_str()));
        let (id, folder) = (note.id.clone(), note.folder.clone());

        self.side_row_box(format!("side-note-{}", note.id), depth, on)
            .group(group.clone())
            .on_hover(self.points_at(&note.id, cx))
            .on_mouse_down(
                MouseButton::Right,
                self.opens_menu(Popup::Aside(Thing::Note(note.id.clone())), cx),
            )
            .children(tick)
            .child(self.icon(
                kind_icon(note.kind),
                14.,
                if on { look.accent } else { look.ink3 },
            ))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_color(rgb(if on { look.ink } else { look.ink2 }))
                    .when(pointed, |this| this.pr(px(20.)))
                    .child(note_name(note)),
            )
            .when(!picking, |this| {
                this.child(
                    div()
                        .absolute()
                        .right(px(3.))
                        .top_0()
                        .bottom_0()
                        .flex()
                        .items_center()
                        .when(!busy, |this| {
                            this.invisible().group_hover(group, |style| style.visible())
                        })
                        .child(self.more_button(thing, menu, cx)),
                )
            })
            .on_click(cx.listener(move |this, _, window, cx| {
                if this.manage.is_some() {
                    this.toggle_picked(&picks);
                    cx.notify();
                    return;
                }

                this.go(Page::Folder(folder.clone()), window, cx);
                this.open_note(&id, window, cx);
            }))
            .into_any_element()
    }

    /// Its name makes room for the buttons while the mouse is over the row.
    fn points_at(
        &self,
        name: &str,
        cx: &mut Context<Self>,
    ) -> impl Fn(&bool, &mut Window, &mut App) + 'static {
        let name = name.to_owned();

        cx.listener(move |this, over: &bool, _, cx| {
            if *over {
                this.pointed = Some(name.clone());
            } else if this.pointed.as_deref() == Some(name.as_str()) {
                this.pointed = None;
            }

            cx.notify();
        })
    }

    fn more_button(
        &self,
        thing: Thing,
        menu: Option<AnyElement>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let name = match &thing {
            Thing::Folder(name) | Thing::Note(name) => name,
        };

        div()
            .relative()
            .child(
                self.icon_button(
                    format!("side-more-{name}"),
                    "icons/more.svg",
                    "More",
                    menu.is_some(),
                )
                .size(px(23.))
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.pop = Some(Popup::Aside(thing.clone()));
                    cx.notify();
                })),
            )
            .children(menu)
            .into_any_element()
    }

    /// What `+` offers: it is made in the folder `path`.
    fn new_rows(&self, path: &str, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let inside = path.to_owned();
        let mut rows: Vec<AnyElement> = NoteKind::ALL
            .into_iter()
            .map(|kind| {
                let path = path.to_owned();

                self.menu_row(kind.label(), Some(kind_icon(kind)), kind.label())
                    .on_click(cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.unfolded.insert(path.clone());
                        this.go(Page::Folder(path.clone()), window, cx);
                        this.new_note(kind, window, cx);
                        cx.notify();
                    }))
                    .into_any_element()
            })
            .collect();

        rows.push(self.menu_line());
        rows.push(
            self.menu_row("side-new-folder", Some("icons/folder.svg"), "Folder")
                .on_click(cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    this.go(Page::Folder(inside.clone()), window, cx);
                    this.new_folder(window, cx);
                }))
                .into_any_element(),
        );
        rows
    }
}

/// How far in a folder stands, up to a point.
fn depth(path: &str) -> f32 {
    path.matches('/').count().min(4) as f32
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_is_seen_when_all_around_it_are_open() {
        let open = BTreeSet::from(["Work".to_owned()]);

        assert!(is_seen("Work", &BTreeSet::new()));
        assert!(is_seen("Work/Trips", &open));
        assert!(!is_seen("Work/Trips/May", &open));
        assert!(!is_seen("Home/Trips", &open));
    }
}

// endregion: --- Tests
