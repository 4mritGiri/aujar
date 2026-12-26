//! The menus of Home: of a folder, of a note, and over them how things are shown.

use super::{
    Confirm, Notebook, Page,
    feed::{Sort, TEMPLATES},
    home::parent,
    library::FolderEdit,
    tabs::Tab,
};
use crate::support::time::now_secs;
use aujar_vault::notes::{Note, Place, clean_folder};
use gpui::{AnyElement, App, Context, Focusable, MouseDownEvent, Window, prelude::*, rgb, rgba};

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
    /// The same with the orders beside it, at the left or not.
    Sort(Thing, bool),
    View,
    More,
    /// Of the open note, and what is open beside it.
    Note(Option<super::menus::Side>),
    /// The same menus, in the sidebar.
    Aside(Thing),
    AsideSort(Thing, bool),
    /// What can be made in this folder.
    AsideNew(String),
    /// What to do with a tab.
    Tab(usize),
    /// How sums in the open note are answered.
    Math,
    /// The tabs, in a small window.
    Tabs,
    /// Of a file that is read: what to do with it, its chapters, and a page of a PDF.
    Reader,
    Chapters,
    Sheet(usize),
    /// Of a note on the desktop.
    Sticky,
    /// Of a right click in a note that is one text, there.
    Text(gpui::Point<gpui::Pixels>),
    /// On a comment: its note, and where it is among those.
    Remark(String, usize, super::remarks::Small),
}

/// How wide the menu with the orders is.
const SORTS: f32 = 226.;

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
            Some(Popup::Card(open) | Popup::Sort(open, _)) if open == thing => {
                self.card_rows(thing, false, cx)
            }
            _ => return None,
        };

        Some(self.popup("card-menu", 200., rows, cx))
    }

    /// The right button opens the menu of a card or of a row in the sidebar.
    pub(super) fn opens_menu(
        &self,
        popup: Popup,
        cx: &mut Context<Self>,
    ) -> impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static {
        cx.listener(move |this, _, _, cx| {
            // Things are picked then, not opened.
            if this.manage.is_none() {
                cx.stop_propagation();
                this.close_popups();
                this.pop = Some(popup.clone());
                cx.notify();
            }
        })
    }

    /// The same menu, for a row in the sidebar.
    pub(super) fn aside_menu(&self, thing: &Thing, cx: &mut Context<Self>) -> Option<AnyElement> {
        let rows = match &self.pop {
            Some(Popup::Aside(open) | Popup::AsideSort(open, _)) if open == thing => {
                self.card_rows(thing, true, cx)
            }
            _ => return None,
        };

        Some(self.popup("side-menu", 200., rows, cx))
    }

    fn card_rows(&self, thing: &Thing, aside: bool, cx: &mut Context<Self>) -> Vec<AnyElement> {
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
        let acts: [(&'static str, &'static str, Act); 11] = [
            (
                "Open in New Tab",
                "icons/plus.svg",
                |this, thing, window, cx| {
                    this.open_in_tab(thing, window, cx);
                },
            ),
            (
                "Open to the Side",
                "icons/beside.svg",
                |this, thing, window, cx| {
                    this.open_beside(thing, window, cx);
                },
            ),
            (
                "Comments",
                "icons/comment.svg",
                |this, thing, window, cx| {
                    this.show_remarks(thing, window, cx);
                },
            ),
            (
                "Select",
                "icons/checklist.svg",
                |this, thing, window, cx| {
                    this.start_picking(Some(thing.clone()), window, cx);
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
                |this, thing, window, cx| {
                    this.ask_where(vec![thing.clone()], false, window, cx);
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

        let mut rows: Vec<AnyElement> = acts
            .into_iter()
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

                        match &thing {
                            // Its card may not be in view: it is renamed where it is open.
                            Thing::Folder(path) if aside && label == "Rename" => {
                                this.go(Page::Folder(path.clone()), window, cx);
                                this.folder_edit = None;
                                this.edit_folder(window, cx);
                            }
                            _ => act(this, &thing, window, cx),
                        }

                        cx.notify();
                    }))
                    .into_any_element()
            })
            .collect();

        if let Thing::Note(id) = thing
            && self.notes.get(id).is_some_and(|note| note.kind.is_text())
        {
            let id = id.clone();

            // After the two others that open it.
            rows.insert(
                2,
                self.menu_row("sticky", Some("icons/sticky.svg"), "Put on Desktop")
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.pop = None;
                        this.put_on_desktop(id.clone(), cx);
                        cx.notify();
                    }))
                    .into_any_element(),
            );
        }

        // Before Pin, Lock and Delete, as many as are there.
        let after = 1 + usize::from(!around || !locked) + usize::from(!locked);

        rows.insert(rows.len() - after, self.sort_row(thing, aside, cx));
        rows
    }

    /// The orders a folder can have, beside its menu.
    fn sort_rows(&self, path: &str, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let now = self.notes.folder_order(path);
        let own = Sort::ALL.map(|sort| (sort.label(), Some(sort.order())));

        std::iter::once(("As in other folders", None))
            .chain(own)
            .map(|(label, order)| {
                let path = path.to_owned();

                self.menu_row(label, Some("icons/sort.svg"), label)
                    .when(now == order, |this| {
                        this.child(self.icon("icons/check.svg", 13., self.look.accent_ink))
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.pop = None;

                        let sorted = this.notes.order_folder(&path, order);

                        this.report(sorted.map_err(|error| error.to_string()));
                        cx.notify();
                    }))
                    .into_any_element()
            })
            .collect()
    }

    /// Sort, with the orders beside it. A note has nothing to sort.
    fn sort_row(&self, thing: &Thing, aside: bool, cx: &mut Context<Self>) -> AnyElement {
        let look = self.look;
        let Thing::Folder(path) = thing else {
            return self
                .menu_row_if("Sort", Some("icons/sort.svg"), "Sort", false)
                .child(self.icon("icons/chevron-right.svg", 13., look.ink3))
                .into_any_element();
        };
        let open = match &self.pop {
            Some(Popup::Sort(_, left) | Popup::AsideSort(_, left)) => Some(*left),
            _ => None,
        };
        let shown = thing.clone();
        let show = move |this: &mut Self, window: &Window, cx: &mut Context<Self>| {
            // Where there is room for it.
            let x = f32::from(window.mouse_position().x);
            let left = x + 200. + SORTS > f32::from(window.viewport_size().width);
            let sorts = if aside { Popup::AsideSort } else { Popup::Sort };

            if open.is_none() && this.pop.is_some() {
                this.pop = Some(sorts(shown.clone(), left));
                cx.notify();
            }
        };
        let again = show.clone();

        self.menu_row("Sort", Some("icons/sort.svg"), "Sort")
            .relative()
            .when(open.is_some(), |this| this.bg(rgba(look.selected)))
            .child(self.icon("icons/chevron-right.svg", 13., look.ink3))
            .on_hover(cx.listener(move |this, over: &bool, window, cx| {
                if *over {
                    show(this, window, cx);
                }
            }))
            .on_click(cx.listener(move |this, _, window, cx| {
                cx.stop_propagation();
                again(this, window, cx);
            }))
            .children(open.map(|left| self.beside_at(left, SORTS, self.sort_rows(path, cx))))
            .into_any_element()
    }

    fn show_remarks(&mut self, thing: &Thing, window: &mut Window, cx: &mut Context<Self>) {
        match thing {
            Thing::Folder(path) => {
                self.gallery = true;
                self.go(Page::Folder(path.clone()), window, cx);
            }
            Thing::Note(id) => self.open_note(id, window, cx),
        }

        self.open_remarks(false, window, cx);
    }

    pub(super) fn tab_of(&self, thing: &Thing) -> Tab {
        match thing {
            Thing::Folder(path) => Tab::new(Page::Folder(path.clone())),
            Thing::Note(id) => Tab::with_note(self.page.clone(), id.clone()),
        }
    }

    pub(super) fn open_in_tab(
        &mut self,
        thing: &Thing,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let tab = self.tab_of(thing);

        self.new_tab(tab, window, cx);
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
    pub(super) fn shift_folder(&mut self, from: &str, to: &str) -> bool {
        if from == to {
            return false;
        }

        if self.notes.folders().iter().any(|folder| folder == to) {
            self.fail(format!("There is a folder \u{201c}{to}\u{201d} already"));
            return false;
        }

        let moved = self.notes.move_folder(from, to);
        let done = self.report(moved.map_err(|error| error.to_string()));

        if done {
            self.follow_folder(from, to);
        }

        done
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
        let copied = self.make_copy(thing, template);

        if self.report(copied) {
            self.say(if template {
                "Saved in Templates. The + menu offers it"
            } else {
                "Duplicated"
            });
        }
    }

    pub(super) fn make_copy(&mut self, thing: &Thing, template: bool) -> Result<(), String> {
        let now = now_secs();

        match thing {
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
                    return Ok(());
                };
                let mut copy = Note {
                    pinned: false,
                    locked: false,
                    comments: Vec::new(),
                    place: Place::Notes,
                    ..note
                };

                copy.set_reminder(None, None);

                if template {
                    TEMPLATES.clone_into(&mut copy.folder);
                } else {
                    copy.title = format!("{} (Copy)", copy.heading());
                }

                self.notes.add(copy, now).map(drop)
            }
        }
        .map_err(|error| error.to_string())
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
                .children(check(self.sorted() == sort))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.pop = None;
                    this.sort_by(sort);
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
    fn a_copy_gets_a_name_that_is_free() {
        let taken = ["Work", "work 2"].map(str::to_owned);

        assert_eq!(free("Work", &taken), "Work 3");
        assert_eq!(free(&joined("", "Job"), &taken), "Job");
        assert_eq!(joined("Work", "Trips"), "Work/Trips");
    }
}

// endregion: --- Tests
