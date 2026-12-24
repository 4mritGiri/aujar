//! The menus of Home: of a folder, of a note, and over them how things are shown.

use super::{
    Confirm, Notebook, Page,
    feed::{Sort, TEMPLATES},
    home::parent,
    library::FolderEdit,
};
use crate::support::time::now_secs;
use aujar_vault::notes::{Note, Place, clean_folder};
use gpui::{AnyElement, Context, Focusable, Window, prelude::*, rgb};

/// What a card stands for: a folder by its path, a note by its id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Thing {
    Folder(String),
    Note(String),
}

/// The menu that is open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Popup {
    Card(Thing),
    /// Where to move it.
    Move(Thing),
    View,
    More,
    /// Of the open note, and what is open beside it.
    Note(Option<super::menus::Side>),
    /// Where to move what is picked.
    MoveMany,
}

type Act = fn(&mut Notebook, &Thing, &mut Window, &mut Context<Notebook>);

/// `name` in the folder `around`.
pub(super) fn joined(around: &str, name: &str) -> String {
    clean_folder(&format!("{around}/{name}"))
}

pub(super) fn last(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// `path`, or with a number when that is taken.
fn free(path: &str, taken: &[String]) -> String {
    let is_taken = |path: &str| taken.iter().any(|name| name.eq_ignore_ascii_case(path));

    (1..)
        .map(|number| match number {
            1 => path.to_owned(),
            number => format!("{path} {number}"),
        })
        .find(|path| !is_taken(path))
        .unwrap_or_default()
}

/// Where a folder can go: not into itself, and not where it is.
fn places(folders: &[String], thing: &Thing, now: &str) -> Vec<String> {
    std::iter::once(String::new())
        .chain(folders.iter().cloned())
        .filter(|place| place != now)
        .filter(|place| match thing {
            Thing::Folder(path) => place != path && !place.starts_with(&format!("{path}/")),
            Thing::Note(_) => true,
        })
        .collect()
}

impl Notebook {
    pub(super) fn is_pinned_thing(&self, thing: &Thing) -> bool {
        match thing {
            Thing::Folder(path) => self.notes.is_pinned(path),
            Thing::Note(id) => self.notes.get(id).is_some_and(|note| note.pinned),
        }
    }

    /// The menu of a card while it is open, to be put into its button.
    pub(super) fn card_menu(&self, thing: &Thing, cx: &mut Context<Self>) -> Option<AnyElement> {
        let rows = match &self.pop {
            Some(Popup::Card(open)) if open == thing => self.card_rows(thing, cx),
            Some(Popup::Move(open)) if open == thing => self.move_rows(thing, cx),
            _ => return None,
        };

        Some(self.popup("card-menu", 200., rows, cx))
    }

    fn card_rows(&self, thing: &Thing, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let pin = if self.is_pinned_thing(thing) {
            "Unpin"
        } else {
            "Pin"
        };
        let locked = self.is_locked_thing(thing);
        let around = self.is_locked_around(thing);
        let (lock, lock_icon) = if locked {
            ("Unlock", "icons/unlock.svg")
        } else {
            ("Lock", "icons/lock.svg")
        };
        let acts: [(&'static str, &'static str, Act); 8] = [
            (
                "Open in New Tab",
                "icons/plus.svg",
                |this, thing, window, cx| {
                    this.open_in_tab(thing, window, cx);
                },
            ),
            ("Rename", "icons/pen.svg", |this, thing, window, cx| {
                this.rename_thing(thing, window, cx);
            }),
            ("Duplicate", "icons/duplicate.svg", |this, thing, _, _| {
                this.copy_thing(thing, false);
            }),
            (
                "Save as Template",
                "icons/layers.svg",
                |this, thing, _, _| {
                    this.copy_thing(thing, true);
                },
            ),
            (
                "Move to\u{2026}",
                "icons/folder.svg",
                |this, thing, _, _| {
                    this.pop = Some(Popup::Move(thing.clone()));
                },
            ),
            (pin, "icons/pin.svg", |this, thing, _, _| {
                let on = !this.is_pinned_thing(thing);
                let pinned = match thing {
                    Thing::Folder(path) => this.notes.pin_folder(path, on),
                    Thing::Note(id) => this.notes.edit(id, None, |note| note.pinned = on).map(drop),
                };

                this.report(pinned.map_err(|error| error.to_string()));
            }),
            (lock, lock_icon, |this, thing, _, cx| {
                this.toggle_lock(thing, cx);
            }),
            ("Delete", "icons/trash.svg", |this, thing, window, cx| {
                let confirm = match thing {
                    Thing::Folder(path) => Confirm::TrashFolder(path.clone()),
                    Thing::Note(id) => Confirm::TrashNote(id.clone()),
                };

                this.ask(confirm, window, cx);
            }),
        ];
        // What is among the templates is one already.
        let template = match thing {
            Thing::Folder(path) => path == TEMPLATES || path.starts_with(&format!("{TEMPLATES}/")),
            Thing::Note(id) => self.notes.get(id).is_some_and(|note| note.is_in(TEMPLATES)),
        };

        acts.into_iter()
            .filter(|(label, _, _)| !(template && *label == "Save as Template"))
            // What is locked cannot be renamed, moved or deleted.
            .filter(|(label, _, _)| {
                !(locked && ["Rename", "Move to\u{2026}", "Delete"].contains(label))
            })
            .filter(|(label, _, _)| !(around && *label == "Unlock"))
            .map(|(label, icon, act)| {
                let thing = thing.clone();

                self.menu_row(label, Some(icon), label)
                    .when(label == "Delete", |this| {
                        this.text_color(rgb(self.look.bad))
                    })
                    .on_click(cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.pop = None;
                        act(this, &thing, window, cx);
                        cx.notify();
                    }))
                    .into_any_element()
            })
            .collect()
    }

    pub(super) fn move_rows(&self, thing: &Thing, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let now = match thing {
            Thing::Folder(path) => parent(path).to_owned(),
            Thing::Note(id) => self
                .notes
                .get(id)
                .map(|note| note.folder.clone())
                .unwrap_or_default(),
        };
        let places = places(&self.notes.folders(), thing, &now);

        if places.is_empty() {
            return vec![
                self.dim("There is no other folder")
                    .p_2()
                    .into_any_element(),
            ];
        }

        places
            .into_iter()
            .map(|place| {
                let thing = thing.clone();
                let page = Page::Folder(place.clone());
                let label = if place.is_empty() {
                    page.title()
                } else {
                    place.clone()
                };

                self.menu_row(format!("to-{place}"), Some(page.icon()), label)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.pop = None;

                        match &thing {
                            Thing::Folder(path) => {
                                this.shift_folder(path, &joined(&place, last(path)));
                            }
                            Thing::Note(id) => this.put_in(id, &place, cx),
                        }

                        cx.notify();
                    }))
                    .into_any_element()
            })
            .collect()
    }

    pub(super) fn open_in_tab(
        &mut self,
        thing: &Thing,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (page, note) = match thing {
            Thing::Folder(path) => (Page::Folder(path.clone()), None),
            Thing::Note(id) => (self.page.clone(), Some(id.clone())),
        };

        self.new_tab(page, note, window, cx);
    }

    /// A folder is renamed on its card, a note where its title is.
    fn rename_thing(&mut self, thing: &Thing, window: &mut Window, cx: &mut Context<Self>) {
        match thing {
            Thing::Folder(path) => {
                let name = self.field(last(path), "Name", false, window, cx);

                name.update(cx, |name, cx| name.select_all(cx));
                window.focus(&name.focus_handle(cx), cx);
                self.folder_edit = Some(FolderEdit {
                    folder: path.clone(),
                    name,
                    on_card: true,
                });
            }
            Thing::Note(id) => {
                self.open_note(id, window, cx);

                if let Some(form) = &self.form {
                    form.title.update(cx, |title, cx| title.select_all(cx));
                    window.focus(&form.title.focus_handle(cx), cx);
                }
            }
        }
    }

    /// Enter in the name on a card.
    pub(super) fn rename_card(&mut self, from: &str, name: &str) {
        self.folder_edit = None;

        if !clean_folder(name).is_empty() {
            self.shift_folder(from, &joined(parent(from), name));
        }
    }

    /// Give a folder another path, unless there is one already.
    pub(super) fn shift_folder(&mut self, from: &str, to: &str) {
        if from == to {
            return;
        }

        if self.notes.folders().iter().any(|folder| folder == to) {
            self.fail(format!("There is a folder \u{201c}{to}\u{201d} already"));
            return;
        }

        let moved = self.notes.move_folder(from, to);

        if self.report(moved.map_err(|error| error.to_string())) {
            self.follow_folder(from, to);
        }
    }

    pub(super) fn trash_folder(&mut self, path: &str) {
        let gone = self.notes.trash_folder(path, now_secs());

        if self.report(gone.map_err(|error| error.to_string())) {
            self.leave_folder(path);
            self.say("Moved to the Trash");
        }
    }

    /// A copy beside it, or among the templates.
    pub(super) fn copy_thing(&mut self, thing: &Thing, template: bool) {
        let now = now_secs();
        let copied = match thing {
            Thing::Folder(path) => {
                let to = if template {
                    joined(TEMPLATES, last(path))
                } else {
                    format!("{path} (Copy)")
                };
                let to = free(&to, &self.notes.folders());

                self.notes.copy_folder(path, &to, now, |_| {})
            }
            Thing::Note(id) => {
                let Some(note) = self.notes.get(id).cloned() else {
                    return;
                };
                let mut copy = Note {
                    pinned: false,
                    locked: false,
                    comments: Vec::new(),
                    place: Place::Notes,
                    remind_at: None,
                    ..note
                };

                if template {
                    TEMPLATES.clone_into(&mut copy.folder);
                } else {
                    copy.title = format!("{} (Copy)", copy.heading());
                }

                self.notes.add(copy, now).map(drop)
            }
        };

        if self.report(copied.map_err(|error| error.to_string())) {
            self.say(if template {
                "Saved in Templates. The + menu offers it"
            } else {
                "Duplicated"
            });
        }
    }

    /// A new folder like the template `path`, in the folder shown.
    pub(super) fn use_folder(&mut self, path: &str, window: &mut Window, cx: &mut Context<Self>) {
        let around = match &self.page {
            Page::Folder(folder) => folder.clone(),
            _ => String::new(),
        };
        let to = free(&joined(&around, last(path)), &self.notes.folders());
        let today = super::when::today();
        let made = self.notes.copy_folder(path, &to, now_secs(), |note| {
            note.title = note.title.replace("{{date}}", &today);
            note.text = note.text.replace("{{date}}", &today);
        });

        if self.report(made.map_err(|error| error.to_string())) {
            self.go(Page::Folder(to), window, cx);
        }
    }

    // ---- Over the cards --------------------------------------------------------------------

    /// How it is shown, and in which order.
    fn view_rows(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let ways = [
            ("Folders", "icons/folder.svg", (true, false)),
            ("List", "icons/list.svg", (false, false)),
            ("Cards", "icons/grid.svg", (false, true)),
        ];
        let check = |on: bool| on.then(|| self.icon("icons/check.svg", 13., self.look.accent_ink));
        let mut rows: Vec<AnyElement> = ways
            .into_iter()
            .map(|(label, icon, (gallery, grid))| {
                self.menu_row(label, Some(icon), label)
                    .children(check(gallery))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.pop = None;
                        this.gallery = gallery;
                        this.grid = grid;
                        cx.notify();
                    }))
                    .into_any_element()
            })
            .collect();

        rows.push(self.menu_line());
        rows.extend(Sort::ALL.into_iter().map(|sort| {
            self.menu_row(sort.label(), Some("icons/sort.svg"), sort.label())
                .children(check(self.sort == sort))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.pop = None;
                    this.sort = sort;
                    cx.notify();
                }))
                .into_any_element()
        }));
        rows
    }

    /// The buttons over the cards: new, the view, the filter, more.
    pub(super) fn home_buttons(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let open = |popup: Popup| {
            cx.listener(move |this: &mut Self, _: &gpui::ClickEvent, _, cx| {
                this.pop = Some(popup.clone());
                cx.notify();
            })
        };
        let (view, more) = (open(Popup::View), open(Popup::More));
        let view_menu = (self.pop == Some(Popup::View)).then(|| {
            let rows = self.view_rows(cx);

            self.popup("view-menu", 210., rows, cx)
        });
        let more_menu = (self.pop == Some(Popup::More)).then(|| {
            let rows = self.folder_rows(cx);

            self.popup("more-menu", 230., rows, cx)
        });

        vec![
            self.icon_button("home-new", "icons/plus.svg", "New\u{2026}", self.menu)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.menu = !this.menu;
                    cx.notify();
                }))
                .into_any_element(),
            gpui::div()
                .relative()
                .child(
                    self.icon_button("home-view", "icons/grid.svg", "View and order", false)
                        .on_click(view),
                )
                .children(view_menu)
                .into_any_element(),
            self.icon_button("home-find", "icons/search.svg", "Filter   Ctrl+F", false)
                .on_click(cx.listener(|this, _, window, cx| this.start_filter(window, cx)))
                .into_any_element(),
            gpui::div()
                .relative()
                .child(
                    self.icon_button("home-more", "icons/more.svg", "More", false)
                        .on_click(more),
                )
                .children(more_menu)
                .into_any_element(),
        ]
    }
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_cannot_go_into_itself() {
        let folders = ["Work", "Work/Trips", "Workshop"].map(str::to_owned);
        let work = Thing::Folder("Work".to_owned());

        assert_eq!(places(&folders, &work, ""), ["Workshop"]);
        assert_eq!(
            places(&folders, &Thing::Note("a".to_owned()), "Work"),
            ["", "Work/Trips", "Workshop"]
        );
    }

    #[test]
    fn a_copy_gets_a_name_that_is_free() {
        let taken = ["Work", "work 2"].map(str::to_owned);

        assert_eq!(free("Work", &taken), "Work 3");
        assert_eq!(free(&joined("", "Job"), &taken), "Job");
        assert_eq!(joined("Work", "Trips"), "Work/Trips");
    }
}

// endregion: --- Tests
