//! What the `…` over a folder has: many things managed at once, its pictures and files, the
//! lock, its place in the sidebar, and the copy in a cloud folder.

use super::{Confirm, Notebook, Page, cards::Thing, document::is_picture, viewer::Shot};
use crate::theme::rounded_px;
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

impl Notebook {
    pub(super) fn here(&self) -> String {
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
                "Select",
                "icons/checklist.svg",
                |this, window, cx| this.start_picking(None, window, cx),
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
            |this, window, cx| this.import_files(super::library::Import::Any, window, cx),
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
                "Copy to a Cloud Folder\u{2026}",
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
                let (note, name) = (kept.shot.note.clone(), kept.name.clone());
                let of = note.clone();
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
                                    this.open_attachment(
                                        &path,
                                        (&name, Some(of.clone())),
                                        window,
                                        cx,
                                    );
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
    pub(super) fn choose_sync(&mut self, window: &Window, cx: &mut Context<Self>) {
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

    pub(super) fn stop_sync(&mut self) {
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
    pub(super) fn sync_now(&mut self, asked: bool, cx: &mut Context<Self>) {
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
