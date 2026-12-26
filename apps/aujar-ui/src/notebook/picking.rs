//! Many things picked at once: the circles on the cards and in the sidebar, and what is done with
//! all of them.

use super::{
    Confirm, Notebook, Page, SIDEBAR,
    cards::{Thing, joined, last},
    home::parent,
    look::corners,
};
use crate::support::time::now_secs;
use aujar_vault::notes::Place;
use gpui::{
    AnyElement, Context, FontWeight, MouseButton, SharedString, Stateful, Window, div, prelude::*,
    px, rgb, rgba,
};

/// With less room than this the buttons are only their icons.
const LABELS: f32 = 620.;
/// The circles in the sidebar and beside the count.
pub(super) const SMALL: f32 = 18.;

type Do = fn(&mut Notebook, &mut Window, &mut Context<Notebook>);

const COPY: (&str, &str, &str, Do) = ("copy", "Duplicate", "icons/duplicate.svg", |this, _, cx| {
    this.copy_many(cx)
});
const MOVE: (&str, &str, &str, Do) = (
    "move",
    "Move to",
    "icons/folder-move.svg",
    |this, window, cx| {
        let picked = this.picked();

        this.ask_where(picked, true, window, cx);
    },
);
const PIN: (&str, &str, &str, Do) = ("pin", "Pin", "icons/pin.svg", |this, _, cx| {
    this.pin_many(cx);
});
const TRASH: (&str, &str, &str, Do) = ("trash", "Delete", "icons/trash.svg", |this, window, cx| {
    this.ask_trash_many(window, cx)
});

/// How much of what is shown is picked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Share {
    None,
    Some,
    All,
}

fn share(picked: &[Thing], all: &[Thing]) -> Share {
    if picked.is_empty() {
        Share::None
    } else if !all.is_empty() && all.iter().all(|thing| picked.contains(thing)) {
        Share::All
    } else {
        Share::Some
    }
}

/// Without what goes along with a picked folder anyway.
fn outermost(things: &[Thing], folder_of: impl Fn(&str) -> String) -> Vec<Thing> {
    let folders: Vec<&str> = things
        .iter()
        .filter_map(|thing| match thing {
            Thing::Folder(path) => Some(path.as_str()),
            Thing::Note(_) => None,
        })
        .collect();
    let under = |path: &str, folder: &str| {
        path.strip_prefix(folder)
            .is_some_and(|rest| rest.starts_with('/'))
    };

    things
        .iter()
        .filter(|thing| match thing {
            Thing::Folder(path) => !folders.iter().any(|folder| under(path, folder)),
            Thing::Note(id) => {
                let at = folder_of(id);

                !folders
                    .iter()
                    .any(|folder| at == *folder || under(&at, folder))
            }
        })
        .cloned()
        .collect()
}

impl Notebook {
    /// Begin to pick, with `first` picked already. The cards come into view for it.
    pub(super) fn start_picking(
        &mut self,
        first: Option<Thing>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.form.is_some() || self.vault.is_shown() || !self.in_gallery() {
            let folder = match &first {
                Some(Thing::Folder(path)) => parent(path).to_owned(),
                Some(Thing::Note(id)) => self.folder_of(id),
                None => self.here(),
            };

            self.gallery = true;
            self.go(Page::Folder(folder), window, cx);

            // Something open could not be closed.
            if self.form.is_some() || self.vault.is_shown() {
                return;
            }
        }

        self.pop = None;
        self.shelf = None;
        self.manage = Some(first.into_iter().collect());
        // The sidebar shows the same folders as the cards.
        self.folders_open = true;

        let here = self.here();

        if !here.is_empty() {
            let around = here.match_indices('/').map(|(at, _)| here[..at].to_owned());

            self.unfolded.extend(around);
            self.unfolded.insert(here);
        }

        // Its keys are for what is picked then.
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    pub(super) fn toggle_picked(&mut self, thing: &Thing) {
        if let Some(picked) = &mut self.manage {
            match picked.iter().position(|other| other == thing) {
                Some(at) => {
                    picked.remove(at);
                }
                None => picked.push(thing.clone()),
            }
        }
    }

    /// Ctrl+A and Delete, while things are picked.
    pub(super) fn picking_key(
        &mut self,
        key: &str,
        command: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.manage.is_none() {
            return false;
        }

        match key {
            "a" if command => self.manage = Some(self.all_here(cx)),
            "delete" | "backspace" if !command => self.ask_trash_many(window, cx),
            _ => return false,
        }

        true
    }

    fn picked(&self) -> Vec<Thing> {
        self.manage.clone().unwrap_or_default()
    }

    fn ask_trash_many(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let picked = self.picked();

        if !picked.is_empty() {
            self.ask(Confirm::TrashMany(picked), window, cx);
        }
    }

    /// Everything on the cards.
    fn all_here(&self, cx: &mut Context<Self>) -> Vec<Thing> {
        let here = self.here();
        let folders = self.notes.folders();
        let query = self.search.read(cx).text().trim().to_lowercase();
        let mut all: Vec<Thing> = super::home::inside(&folders, &here)
            .into_iter()
            .filter(|path| last(path).to_lowercase().contains(&query))
            .map(|path| Thing::Folder(path.to_owned()))
            .collect();

        all.extend(
            self.entries(cx)
                .into_iter()
                .map(|entry| Thing::Note(entry.id)),
        );
        all
    }

    /// Do `act` with everything picked, and say what went wrong first.
    fn each(
        &mut self,
        things: &[Thing],
        done: &str,
        mut act: impl FnMut(&mut Self, &Thing) -> Result<(), String>,
    ) {
        let mut wrong = None;
        let mut count = 0;

        for thing in things {
            match act(self, thing) {
                Ok(()) => count += 1,
                Err(error) => {
                    let name = match thing {
                        Thing::Folder(path) => last(path).to_owned(),
                        Thing::Note(id) => self
                            .notes
                            .get(id)
                            .map(|note| note.heading().to_owned())
                            .unwrap_or_default(),
                    };

                    wrong.get_or_insert(format!("\u{201c}{name}\u{201d}: {error}"));
                }
            }
        }

        self.manage = Some(Vec::new());

        match wrong {
            Some(wrong) => self.fail(format!("{count} of {} {done}. {wrong}", things.len())),
            None => self.say(format!("{count} {done}")),
        }
    }

    fn copy_many(&mut self, cx: &mut Context<Self>) {
        let things = outermost(&self.picked(), |id| self.folder_of(id));

        self.each(&things, "duplicated", |this, thing| {
            this.make_copy(thing, false)
        });
        cx.notify();
    }

    pub(super) fn trash_many(&mut self, things: &[Thing], cx: &mut Context<Self>) {
        let things = outermost(things, |id| self.folder_of(id));

        self.each(&things, "moved to the Trash", |this, thing| {
            match thing {
                Thing::Folder(path) => this.notes.trash_folder(path, now_secs()),
                Thing::Note(id) => this.notes.move_to(id, Place::Trash, now_secs()).map(drop),
            }
            .map_err(|error| error.to_string())
        });
        cx.notify();
    }

    fn folder_of(&self, id: &str) -> String {
        self.notes
            .get(id)
            .map(|note| note.folder.clone())
            .unwrap_or_default()
    }

    pub(super) fn move_many(&mut self, to: &str, cx: &mut Context<Self>) {
        let things = outermost(&self.picked(), |id| self.folder_of(id));

        self.each(&things, "moved", |this, thing| match thing {
            Thing::Folder(path) => {
                let new = joined(to, last(path));

                if new == *path {
                    return Ok(());
                }

                if this.notes.folders().contains(&new) {
                    return Err("there is a folder of that name already".to_owned());
                }

                this.notes
                    .move_folder(path, &new)
                    .map_err(|error| error.to_string())?;
                this.follow_folder(path, &new);
                Ok(())
            }
            Thing::Note(id) => this
                .notes
                .file_under(id, to)
                .map(drop)
                .map_err(|error| error.to_string()),
        });
        cx.notify();
    }

    fn pin_many(&mut self, cx: &mut Context<Self>) {
        let things = self.picked();
        let on = !things.iter().all(|thing| self.is_pinned_thing(thing));

        self.each(
            &things,
            if on { "pinned" } else { "unpinned" },
            |this, thing| {
                match thing {
                    Thing::Folder(path) => this.notes.pin_folder(path, on),
                    Thing::Note(id) => this.notes.edit(id, None, |note| note.pinned = on).map(drop),
                }
                .map_err(|error| error.to_string())
            },
        );
        cx.notify();
    }

    // ---- How it looks ----------------------------------------------------------------------

    /// The circle that is filled when something is picked.
    fn circle(&self, share: Share, side: f32) -> gpui::Div {
        let look = self.look;
        let on = share != Share::None;

        div()
            .rounded_full()
            .size(px(side))
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center()
            .border_2()
            .border_color(rgb(if on { look.accent } else { look.ink3 }))
            .bg(rgb(if on { look.accent } else { look.raise }))
            .when(on, |this| {
                this.child(self.icon(
                    if share == Share::All {
                        "icons/check.svg"
                    } else {
                        "icons/minus.svg"
                    },
                    side * 0.6,
                    look.on_accent,
                ))
            })
    }

    /// The circle of a thing while things are picked.
    pub(super) fn pick_circle(&self, thing: &Thing, side: f32) -> Option<gpui::Div> {
        let on = self.manage.as_ref()?.contains(thing);

        Some(self.circle(if on { Share::All } else { Share::None }, side))
    }

    /// The same on a card, in its corner.
    pub(super) fn card_circle(&self, thing: &Thing) -> Option<gpui::Div> {
        self.pick_circle(thing, 22.)
            .map(|circle| circle.absolute().top(px(9.)).right(px(9.)))
    }

    /// The circle and how many there are: all of them with a click, or none.
    fn pick_count(&self, id: &'static str, cx: &mut Context<Self>) -> Stateful<gpui::Div> {
        let picked = self.picked();
        let share = share(&picked, &self.all_here(cx));
        let tip = if share == Share::All {
            "Pick nothing"
        } else {
            "Pick everything here   Ctrl+A"
        };

        div()
            .id(id)
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .gap_2()
            .cursor_pointer()
            .font_weight(FontWeight::MEDIUM)
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .tooltip(self.look.tip(tip))
            .child(self.circle(share, SMALL))
            .child(
                div()
                    .truncate()
                    .child(format!("Selected: {}", picked.len())),
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                this.manage = Some(match share {
                    Share::All => Vec::new(),
                    _ => this.all_here(cx),
                });
                cx.notify();
            }))
    }

    /// Over the cards, in the place of the folder's name and buttons.
    pub(super) fn pick_head(&self, room: f32, cx: &mut Context<Self>) -> Option<AnyElement> {
        let any = !self.manage.as_ref()?.is_empty();
        let named = room > LABELS;
        let acts: Vec<AnyElement> = [COPY, MOVE, PIN, TRASH]
            .into_iter()
            .map(|(id, label, icon, act)| {
                self.pick_button(&format!("many-{id}"), (label, icon), named, any, act, cx)
            })
            .collect();

        Some(
            div()
                .flex()
                .flex_1()
                .min_w_0()
                .items_center()
                .gap_1()
                .text_size(px(14.))
                .child(self.pick_count("many-all", cx))
                .children(acts)
                .child(
                    self.button("many-done", "Done", true)
                        .ml_1()
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.manage = None;
                            cx.notify();
                        })),
                )
                .into_any_element(),
        )
    }

    fn pick_button(
        &self,
        id: &str,
        (label, icon): (&'static str, &'static str),
        named: bool,
        any: bool,
        act: Do,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let look = self.look;
        // Red, as everything that deletes.
        let red = label == TRASH.1;
        let (ink, over) = if red {
            (look.bad, (look.bad << 8) | 0x2e)
        } else {
            (look.ink2, look.fill2)
        };

        self.press(SharedString::from(id.to_owned()))
            .h(px(28.))
            .hover(move |style| style.bg(rgba(over)))
            .child(self.icon(icon, 15., ink))
            .map(|this| {
                if named {
                    this.gap(px(6.))
                        .px_2()
                        .text_size(px(13.))
                        .font_weight(FontWeight::MEDIUM)
                        .when(red, |this| this.text_color(rgb(ink)))
                        .child(label)
                } else {
                    this.w(px(28.)).justify_center().tooltip(look.tip(label))
                }
            })
            .when(!any, |this| this.opacity(0.4).cursor_default())
            .when(any, |this| {
                this.on_click(cx.listener(move |this, _, window, cx| act(this, window, cx)))
            })
            .into_any_element()
    }

    /// The sidebar while things are picked: the folders with their circles, and what to do.
    pub(super) fn pick_side(
        &self,
        folders: &[(String, usize)],
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let look = self.look;
        let any = !self.manage.as_ref()?.is_empty();
        let rows = self.tree(folders, cx);
        let acts: Vec<AnyElement> = [COPY, MOVE, TRASH]
            .into_iter()
            .map(|(id, label, icon, act)| {
                self.pick_button(
                    &format!("side-many-{id}"),
                    (label, icon),
                    false,
                    any,
                    act,
                    cx,
                )
            })
            .collect();

        Some(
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
                    div()
                        .flex()
                        .items_center()
                        .flex_shrink_0()
                        .h(px(48.))
                        .pl(px(18.))
                        .pr(px(10.))
                        .text_size(px(13.))
                        .child(self.pick_count("side-many-all", cx))
                        .child(
                            self.icon_button("side-many-done", "icons/x.svg", "Done   Esc", false)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.manage = None;
                                    cx.notify();
                                })),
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
                        .gap(px(2.))
                        .children(rows),
                )
                .child(
                    div()
                        .flex()
                        .flex_shrink_0()
                        .gap_2()
                        .px(px(12.))
                        .py(px(10.))
                        .border_t_1()
                        .border_color(rgba(look.line))
                        .children(acts),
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
    fn the_box_over_all_says_how_much_is_picked() {
        let things = ["Work", "Home"].map(|path| Thing::Folder(path.to_owned()));
        let other = Thing::Folder("Work/Trips".to_owned());

        assert_eq!(share(&[], &things), Share::None);
        assert_eq!(share(&things[..1], &things), Share::Some);
        assert_eq!(share(&things, &things), Share::All);
        // Something in the sidebar that has no card here.
        assert_eq!(share(&[other], &things), Share::Some);
    }

    #[test]
    fn what_goes_along_with_its_folder_is_not_moved_twice() {
        let folder = |path: &str| Thing::Folder(path.to_owned());
        let note = |id: &str| Thing::Note(id.to_owned());
        let of = |id: &str| match id {
            "a" => "Work/Trips".to_owned(),
            "b" => "Workshop".to_owned(),
            _ => String::new(),
        };
        let all = [
            folder("Work"),
            folder("Work/Trips"),
            folder("Workshop2"),
            note("a"),
            note("b"),
            note("c"),
        ];

        assert_eq!(
            outermost(&all, of),
            [folder("Work"), folder("Workshop2"), note("b"), note("c")]
        );
    }
}

// endregion: --- Tests
