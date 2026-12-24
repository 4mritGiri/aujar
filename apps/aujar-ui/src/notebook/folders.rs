//! What the `…` over a folder has: many things managed at once, its pictures and files, the
//! lock, its place in the sidebar, and the copy in a cloud folder.

use super::{
    Confirm, Notebook, Page,
    cards::{Popup, Thing, joined, last},
    document::is_picture,
    viewer::Shot,
};
use crate::{support::time::now_secs, theme::rounded_px};
use aujar_vault::notes::{Note, Place, blocks, files, mirror};
use gpui::{
    AnyElement, Context, ObjectFit, PathPromptOptions, SharedString, Window, div, img, prelude::*,
    px, rgb, rgba,
};
use std::{
    collections::HashSet,
    hash::{DefaultHasher, Hash, Hasher},
    path::PathBuf,
    time::{Duration, Instant},
};

/// Notes rest this long before they are copied to the cloud folder.
const REST: Duration = Duration::from_secs(10);
/// Pictures drawn at once; more come with "Show more".
const TILES: usize = 60;

/// A picture or file a note has.
pub(super) struct Kept {
    shot: Shot,
    /// What the file is called.
    name: String,
    /// The title of its note.
    of: String,
    picture: bool,
}

/// The copy in a cloud folder, as far as this window knows.
#[derive(Default)]
pub(super) struct Sync {
    /// What the notes were when they were copied last.
    done: Option<u64>,
    /// What they are since then, and since when.
    seen: Option<(u64, Instant)>,
    busy: bool,
    /// Said once, not every ten seconds.
    failed: bool,
}

/// Changes when anything that is copied does.
fn state_of(notes: &[Note]) -> u64 {
    let mut hash = DefaultHasher::new();

    for note in notes {
        (
            &note.id,
            &note.title,
            &note.folder,
            note.updated,
            note.place == Place::Trash,
        )
            .hash(&mut hash);
        note.labels.hash(&mut hash);
    }

    hash.finish()
}

/// The pictures and files in `note`, in order.
fn files_in(note: &Note) -> Vec<Kept> {
    if !note.kind.is_text() {
        return Vec::new();
    }

    blocks::parse(&note.text)
        .into_iter()
        .filter_map(|block| match block.kind {
            blocks::Kind::File { path, .. } if !path.contains("://") => Some(Kept {
                name: match block.text.trim() {
                    "" => path.rsplit('/').next().unwrap_or(&path).to_owned(),
                    caption => caption.to_owned(),
                },
                of: note.heading().to_owned(),
                picture: is_picture(&path),
                shot: Shot {
                    path,
                    caption: block.text,
                    note: note.id.clone(),
                },
            }),
            _ => None,
        })
        .collect()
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
    fn here(&self) -> String {
        match &self.page {
            Page::Folder(folder) => folder.clone(),
            _ => String::new(),
        }
    }

    // ---- The menu --------------------------------------------------------------------------

    pub(super) fn folder_rows(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        type Do = fn(&mut Notebook, &mut Window, &mut Context<Notebook>);

        let row = |label: &'static str, icon: &'static str, act: Do, cx: &mut Context<Self>| {
            self.menu_row(label, Some(icon), label)
                .on_click(cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    this.pop = None;
                    act(this, window, cx);
                    cx.notify();
                }))
                .into_any_element()
        };
        let folder = self.here();
        let home = folder.is_empty();
        let locked = !home && self.notes.is_locked_folder(&folder);
        let mut rows = vec![
            row(
                "New Folder",
                "icons/folder.svg",
                |this, window, cx| this.new_folder(window, cx),
                cx,
            ),
            row(
                "Manage",
                "icons/checklist.svg",
                |this, _, _| {
                    this.shelf = None;
                    this.manage = Some(Vec::new());
                },
                cx,
            ),
            row(
                "Comments",
                "icons/comment.svg",
                |this, window, cx| this.open_remarks(false, window, cx),
                cx,
            ),
            row(
                "Pictures & Files",
                "icons/image.svg",
                |this, window, cx| this.open_shelf(window, cx),
                cx,
            ),
            self.menu_line(),
        ];

        if home {
            rows.push(self.shut_row("Rename", "icons/pen.svg", "Home keeps its name"));
        } else {
            if locked {
                rows.push(self.shut_row("Rename, Move or Remove", "icons/pen.svg", "It is locked"));
            } else {
                rows.push(row(
                    "Rename, Move or Remove\u{2026}",
                    "icons/pen.svg",
                    |this, window, cx| this.edit_folder(window, cx),
                    cx,
                ));
            }

            if self.is_locked_around(&Thing::Folder(folder.clone())) {
                rows.push(self.shut_row(
                    "Unlock",
                    "icons/unlock.svg",
                    "Locked with the folder around it",
                ));
            } else {
                rows.push(row(
                    if locked { "Unlock" } else { "Lock" },
                    if locked {
                        "icons/unlock.svg"
                    } else {
                        "icons/lock.svg"
                    },
                    |this, _, cx| {
                        let thing = Thing::Folder(this.here());

                        this.toggle_lock(&thing, cx);
                    },
                    cx,
                ));
            }

            rows.push(row(
                if self.notes.is_listed(&folder) {
                    "Remove from Sidebar"
                } else {
                    "Show in Sidebar"
                },
                "icons/sidebar.svg",
                |this, _, _| {
                    let folder = this.here();
                    let on = !this.notes.is_listed(&folder);
                    let listed = this.notes.list_folder(&folder, on);

                    this.report(listed.map_err(|error| error.to_string()));
                },
                cx,
            ));
        }

        rows.push(self.menu_line());
        rows.push(row(
            "Import Files as Notes\u{2026}",
            "icons/download.svg",
            |this, window, cx| this.import_files(window, cx),
            cx,
        ));
        rows.push(row(
            "Export All Notes\u{2026}",
            "icons/arrow-up-right.svg",
            |this, _, cx| this.export_library(cx),
            cx,
        ));

        if self.notes.mirror().is_some() {
            rows.push(row(
                "Copy to the Cloud Folder Now",
                "icons/cloud.svg",
                |this, _, cx| this.sync_now(true, cx),
                cx,
            ));
            rows.push(row(
                "Stop Copying to the Cloud Folder",
                "icons/x.svg",
                |this, _, _| this.stop_sync(),
                cx,
            ));
        } else {
            rows.push(row(
                "Sync to a Cloud Folder\u{2026}",
                "icons/cloud.svg",
                |this, window, cx| this.choose_sync(window, cx),
                cx,
            ));
        }

        rows.push(self.menu_line());

        if home {
            rows.push(row(
                "Add the Demo Folders",
                "icons/book.svg",
                |this, window, cx| this.add_demo(window, cx),
                cx,
            ));
        }

        rows.push(row(
            "Trash",
            "icons/trash.svg",
            |this, window, cx| this.go(Page::Trash, window, cx),
            cx,
        ));
        rows
    }

    // ---- Many at once ----------------------------------------------------------------------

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

    /// The circle on a card while things are picked.
    pub(super) fn manage_tick(&self, thing: &Thing) -> Option<AnyElement> {
        let look = self.look;
        let on = self.manage.as_ref()?.contains(thing);

        Some(
            div()
                .absolute()
                .top(px(9.))
                .right(px(9.))
                .size(px(22.))
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .border_2()
                .border_color(rgb(if on { look.accent } else { look.ink3 }))
                .bg(rgb(if on { look.accent } else { look.raise }))
                .when(on, |this| {
                    this.child(self.icon("icons/check.svg", 13., look.on_accent))
                })
                .into_any_element(),
        )
    }

    fn picked(&self) -> Vec<Thing> {
        self.manage.clone().unwrap_or_default()
    }

    /// Everything on the cards, or nothing when all of it is picked.
    fn pick_all(&mut self, cx: &mut Context<Self>) {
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

        if self
            .manage
            .as_ref()
            .is_some_and(|picked| picked.len() == all.len())
        {
            all.clear();
        }

        self.manage = Some(all);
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

    fn move_many(&mut self, to: &str, cx: &mut Context<Self>) {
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

    /// Where what is picked can go: into none of the folders picked.
    fn many_rows(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let picked = self.picked();

        std::iter::once(String::new())
            .chain(self.notes.folders())
            .filter(|place| {
                !picked.iter().any(|thing| {
                    matches!(thing, Thing::Folder(path)
                        if place == path || place.starts_with(&format!("{path}/")))
                })
            })
            .map(|place| {
                let page = Page::Folder(place.clone());
                let label = if place.is_empty() {
                    page.title()
                } else {
                    place.clone()
                };

                self.menu_row(format!("many-to-{place}"), Some(page.icon()), label)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.pop = None;
                        this.move_many(&place, cx);
                    }))
                    .into_any_element()
            })
            .collect()
    }

    pub(super) fn manage_bar(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let look = self.look;
        let picked = self.manage.as_ref()?;
        let any = !picked.is_empty();
        let places = (self.pop == Some(Popup::MoveMany)).then(|| {
            let rows = self.many_rows(cx);

            self.popup("many-places", 220., rows, cx)
        });

        Some(
            div()
                .flex()
                .items_center()
                .gap_2()
                .flex_shrink_0()
                .h(px(46.))
                .px(px(20.))
                .border_b_1()
                .border_color(rgba(look.line))
                .bg(rgba(look.fill))
                .text_size(px(13.))
                .child(div().flex_1().child(match picked.len() {
                    0 => "Click what you want to pick".to_owned(),
                    count => format!("{count} selected"),
                }))
                .child(
                    self.button("many-all", "Select All", false)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.pick_all(cx);
                            cx.notify();
                        })),
                )
                .when(any, |this| {
                    this.child(
                        div()
                            .relative()
                            .child(self.button("many-move", "Move to\u{2026}", false).on_click(
                                cx.listener(|this, _, _, cx| {
                                    this.pop = Some(Popup::MoveMany);
                                    cx.notify();
                                }),
                            ))
                            .children(places),
                    )
                    .child(
                        self.button("many-pin", "Pin or Unpin", false)
                            .on_click(cx.listener(|this, _, _, cx| this.pin_many(cx))),
                    )
                    .child(
                        self.danger_button("many-trash", "Delete\u{2026}")
                            .on_click(cx.listener(|this, _, window, cx| {
                                let picked = this.picked();

                                this.ask(Confirm::TrashMany(picked), window, cx);
                            })),
                    )
                })
                .child(self.button("many-done", "Done", true).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.manage = None;
                        cx.notify();
                    },
                )))
                .into_any_element(),
        )
    }

    // ---- Pictures and files ----------------------------------------------------------------

    pub(super) fn open_shelf(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.form.is_some() || !self.in_gallery() {
            self.gallery = true;

            let folder = self.here();

            self.go(Page::Folder(folder), window, cx);

            // Something open could not be closed.
            if self.form.is_some() || self.vault.is_shown() {
                return;
            }
        }

        self.manage = None;
        self.shown = TILES;
        self.fill_shelf();
        cx.notify();
    }

    pub(super) fn fill_shelf(&mut self) {
        let folder = self.here();
        let mut notes = self.kept_notes("", &|note| folder.is_empty() || note.is_in(&folder));

        notes.sort_by_key(|note| std::cmp::Reverse(note.updated));

        let mut seen = HashSet::new();
        let shelf = notes
            .into_iter()
            .flat_map(files_in)
            .filter(|kept| seen.insert((kept.shot.path.clone(), kept.shot.note.clone())))
            .collect();

        self.shelf = Some(shelf);
    }

    pub(super) fn shelf_page(&self, shelf: &[Kept], cx: &mut Context<Self>) -> AnyElement {
        let look = self.look;
        let left = shelf.len().saturating_sub(self.shown);
        let head = self.crumbs(Some("Pictures & Files".to_owned()), cx);
        let tiles = shelf
            .iter()
            .take(self.shown)
            .enumerate()
            .map(|(index, kept)| {
                let file =
                    files::find(self.notes.path(), &kept.shot.path).filter(|file| file.is_file());
                let there = file.is_some();
                let (path, picture) = (kept.shot.path.clone(), kept.picture);
                let note = kept.shot.note.clone();
                let front = match file.filter(|_| picture) {
                    Some(file) => img(file)
                        .size_full()
                        .object_fit(ObjectFit::Cover)
                        .into_any_element(),
                    None => self
                        .icon("icons/file.svg", 30., look.ink3)
                        .into_any_element(),
                };

                div()
                    .w(px(172.))
                    .flex()
                    .flex_col()
                    .gap(px(5.))
                    .child(
                        rounded_px(div(), 10.)
                            .id(("tile", index))
                            .h(px(124.))
                            .overflow_hidden()
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .bg(rgba(look.fill))
                            .border_1()
                            .border_color(rgba(look.line2))
                            .hover(move |style| style.border_color(rgb(look.accent)))
                            .child(front)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                if picture && there {
                                    let shots = this
                                        .shelf
                                        .iter()
                                        .flatten()
                                        .filter(|kept| kept.picture)
                                        .map(|kept| kept.shot.clone())
                                        .collect();

                                    this.view_picture(shots, &path, window, cx);
                                } else {
                                    this.open_attachment(&path, cx);
                                }
                            })),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_size(px(12.5))
                            .child(SharedString::from(kept.name.clone())),
                    )
                    .child(
                        self.dim(if there {
                            kept.of.clone()
                        } else {
                            format!("{} (missing)", kept.of)
                        })
                        .id(("tile-note", index))
                        .truncate()
                        .cursor_pointer()
                        .hover(move |style| style.text_color(rgb(look.accent_ink)))
                        .on_click(cx.listener(
                            move |this, _, window, cx| {
                                this.open_note(&note, window, cx);
                            },
                        )),
                    )
            });
        let title = match shelf.len() {
            0 => "No pictures or files in these notes".to_owned(),
            1 => "1 picture or file".to_owned(),
            count => format!("{count} pictures and files"),
        };

        div()
            .size_full()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .flex_shrink_0()
                    .h(px(48.))
                    .pl(px(20.))
                    .pr(px(10.))
                    .border_b_1()
                    .border_color(rgba(look.line))
                    .child(head)
                    .child(
                        self.button("shelf-close", "Back to the Folder", false)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.shelf = None;
                                this.shown = super::feed::ROWS;
                                cx.notify();
                            })),
                    ),
            )
            .child(
                div()
                    .id("shelf")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .px(px(26.))
                    .py(px(18.))
                    .child(self.dim(title).pb_3())
                    .child(div().flex().flex_wrap().gap(px(16.)).children(tiles))
                    .when(left > 0, |this| {
                        this.child(
                            div().flex().justify_center().py_4().child(
                                self.button(
                                    "more-tiles",
                                    format!("Show more ({left} left)"),
                                    false,
                                )
                                .on_click(cx.listener(
                                    |this, _, _, cx| {
                                        this.shown += TILES;
                                        cx.notify();
                                    },
                                )),
                            ),
                        )
                    }),
            )
            .into_any_element()
    }

    // ---- The copy in a cloud folder --------------------------------------------------------

    /// Choose the folder of Dropbox, Google Drive, Nextcloud, ...; asks before it is used.
    fn choose_sync(&mut self, window: &Window, cx: &mut Context<Self>) {
        let prompt = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Keep a Copy Here".into()),
        });

        cx.spawn_in(window, async move |this, cx| {
            let chosen = match prompt.await {
                Ok(Ok(Some(paths))) => paths.into_iter().next(),
                Ok(Ok(None)) => return,
                _ => None,
            };
            let _ = this.update_in(cx, |this, window, cx| match chosen {
                Some(folder) => this.ask(Confirm::Mirror(folder), window, cx),
                None => {
                    this.fail("No file dialog on this desktop");
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub(super) fn start_sync(&mut self, folder: PathBuf, cx: &mut Context<Self>) {
        let set = self.notes.set_mirror(Some(folder));

        if self.report(set.map_err(|error| error.to_string())) {
            self.sync_now(true, cx);
        }
    }

    fn stop_sync(&mut self) {
        let set = self.notes.set_mirror(None);

        if self.report(set.map_err(|error| error.to_string())) {
            self.sync = Sync::default();
            self.say("Not copied any more. The files that are there stay");
        }
    }

    /// Once a second: copy once the notes have rested.
    pub(super) fn sync_tick(&mut self, cx: &mut Context<Self>) {
        if self.sync.busy || self.notes.mirror().is_none() {
            return;
        }

        let now = state_of(self.notes.all());

        if self.sync.done == Some(now) {
            self.sync.seen = None;
            return;
        }

        match self.sync.seen {
            Some((seen, since)) if seen == now => {
                if since.elapsed() >= REST {
                    self.sync_now(false, cx);
                }
            }
            _ => self.sync.seen = Some((now, Instant::now())),
        }
    }

    /// Bring the copy up to date, off the UI thread. `asked` says so when it is done.
    fn sync_now(&mut self, asked: bool, cx: &mut Context<Self>) {
        if self.sync.busy {
            return;
        }

        self.save_note(cx);

        let Some(folder) = self.notes.mirror().map(PathBuf::from) else {
            return;
        };
        let notes = self.notes.all().to_vec();
        let file = self.notes.path().to_owned();
        let state = state_of(&notes);

        self.sync.busy = true;
        self.sync.seen = None;

        cx.spawn(async move |this, cx| {
            let copied = cx
                .background_executor()
                .spawn(async move { mirror::run(&file, &notes, &folder) })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.sync.busy = false;

                match copied {
                    Ok(counts) => {
                        this.sync.done = Some(state);
                        this.sync.failed = false;

                        if counts.kept > 0 && (asked || counts.written > 0) {
                            this.fail(format!(
                                "Copied, but {} files were changed there and stay as they are",
                                counts.kept
                            ));
                        } else if asked {
                            this.say(format!(
                                "The copy is up to date: {} written, {} removed",
                                counts.written, counts.removed
                            ));
                        }
                    }
                    Err(error) => {
                        if asked || !this.sync.failed {
                            this.fail(format!("Not copied to the cloud folder: {error}"));
                        }

                        this.sync.failed = true;
                    }
                }

                cx.notify();
            });
        })
        .detach();
    }
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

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

    #[test]
    fn the_files_of_a_note_are_found_and_those_on_the_web_not() {
        let note = Note {
            kind: aujar_vault::notes::NoteKind::Document,
            title: "Trip".to_owned(),
            text: "![Lake](files/a.png)\n\n[list.pdf](files/b.pdf)\n\n\
                   ![](https://example.org/c.png)"
                .to_owned(),
            ..Note::default()
        };
        let found: Vec<(String, bool)> = files_in(&note)
            .into_iter()
            .map(|kept| (kept.name, kept.picture))
            .collect();

        assert_eq!(found[0], ("Lake".to_owned(), true));
        assert!(found.iter().all(|(name, _)| name != "c.png"));
    }

    #[test]
    fn a_change_of_the_notes_is_seen() {
        let mut notes = vec![Note::default()];
        let before = state_of(&notes);

        assert_eq!(state_of(&notes), before);
        notes[0].folder = "Work".to_owned();
        assert_ne!(state_of(&notes), before);
    }
}

// endregion: --- Tests
