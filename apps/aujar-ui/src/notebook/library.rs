//! Earlier versions of a note, folders, and notes from and to folders of Markdown files.

use super::{Confirm, Notebook, Page, overlays::Dialog, when};
use crate::{support::time::now_secs, text_area::TextArea, theme::rounded_px};
use aujar_vault::notes::{
    Note, clean_folder,
    diff::{self, Line},
    history::Version,
    library,
};
use gpui::{
    AnyElement, Context, Entity, Focusable, FontWeight, PathPromptOptions, SharedString, Window,
    div, prelude::*, px, rgb, rgba,
};
use std::path::{Path, PathBuf};

/// Changed lines drawn; a longer note is cut there.
const LINES: usize = 600;

/// The dialog with a note's earlier versions.
#[derive(Default)]
pub(super) struct History {
    note: String,
    versions: Vec<Version>,
    picked: usize,
}

/// A folder getting another name or place.
pub(super) struct FolderEdit {
    pub(super) folder: String,
    pub(super) name: Entity<TextArea>,
    /// Its name only, on its card.
    pub(super) on_card: bool,
}

/// Which files are asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Import {
    Any,
    Markdown,
    Word,
    Csv,
}

impl Import {
    fn read(self, path: &Path) -> Result<Note, String> {
        let endings: &[&str] = match self {
            Self::Any => return library::read_file(path),
            Self::Markdown => &["md", "markdown", "txt"],
            Self::Word => &["docx"],
            Self::Csv => &["csv"],
        };
        let ending = path.extension().map_or_else(String::new, |ending| {
            ending.to_string_lossy().to_lowercase()
        });

        if endings.contains(&ending.as_str()) {
            library::read_file(path)
        } else {
            Err(format!("a .{} file", endings[0]))
        }
    }
}

impl Notebook {
    // ---- Versions --------------------------------------------------------------------------

    pub(super) fn open_history(&mut self, cx: &mut Context<Self>) {
        self.save_note(cx);

        let Some(id) = self.form.as_ref().and_then(|form| form.id()) else {
            self.fail("Open a note first");
            cx.notify();
            return;
        };
        let id = id.to_owned();

        match self.notes.versions(&id) {
            Ok(versions) => {
                self.history = History {
                    note: id,
                    versions,
                    picked: 0,
                };
                self.over.toggle(Dialog::History);
            }
            Err(error) => self.fail(format!("The history could not be read: {error}")),
        }

        cx.notify();
    }

    fn restore_version(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(version) = self.history.versions.get(self.history.picked).cloned() else {
            return;
        };

        self.save_note(cx);

        // What it says now becomes a version, so this can be taken back too.
        let restored = self
            .notes
            .rewrite(&self.history.note, now_secs(), true, |note| {
                version.restore_to(note);
            });

        if self.report(restored.map_err(|error| error.to_string())) {
            self.over.close();
            self.take_in(window, cx);
            self.say("Restored. The text from before is in the history");
        }

        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    pub(super) fn history_dialog(&self, cx: &mut Context<Self>) -> AnyElement {
        let look = self.look;
        let now = now_secs();
        let history = &self.history;
        let rows: Vec<AnyElement> = history
            .versions
            .iter()
            .enumerate()
            .map(|(index, version)| {
                rounded_px(div(), 7.)
                    .id(("version", index))
                    .flex_shrink_0()
                    .px_2()
                    .py(px(6.))
                    .cursor_pointer()
                    .text_size(px(12.5))
                    .when(index == history.picked, |this| this.bg(rgba(look.selected)))
                    .when(index != history.picked, |this| {
                        this.hover(move |style| style.bg(rgba(look.fill)))
                    })
                    .child(when::text(version.at, now))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.history.picked = index;
                        cx.notify();
                    }))
                    .into_any_element()
            })
            .collect();
        let body = match (
            history.versions.get(history.picked),
            self.notes.get(&history.note),
        ) {
            (Some(version), Some(note)) => {
                let (old, new) = (version.plain_text(), note.plain_text());
                let lines = diff::lines(&old, &new);
                let more = lines.len().saturating_sub(LINES);
                // Read as what restoring does: green comes back, red goes.
                let lines = lines.into_iter().take(LINES).map(|line| {
                    let (mark, text, ink) = match line {
                        Line::Same(text) => ("  ", text, None),
                        Line::Removed(text) => ("+ ", text, Some(look.good)),
                        Line::Added(text) => ("\u{2212} ", text, Some(look.bad)),
                    };

                    div()
                        .flex()
                        .flex_shrink_0()
                        .min_h(px(20.))
                        .px_2()
                        .text_color(rgb(if ink.is_some() { look.ink } else { look.ink2 }))
                        .when_some(ink, |this, ink| this.bg(rgba((ink << 8) | 0x22)))
                        .child(div().w(px(16.)).flex_shrink_0().child(mark))
                        .child(div().flex_1().min_w_0().child(text.to_owned()))
                });

                div()
                    .id("version-text")
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .overflow_y_scroll()
                    .py_2()
                    .flex()
                    .flex_col()
                    .text_size(px(13.))
                    .line_height(px(20.))
                    .children(lines)
                    .when(more > 0, |this| {
                        this.child(self.dim(format!("{more} more lines")).p_2())
                    })
                    .into_any_element()
            }
            _ => self
                .dim(
                    "No earlier versions yet. One is kept when you edit a note again after a break",
                )
                .flex_1()
                .p_6()
                .text_center()
                .into_any_element(),
        };
        let any = !rows.is_empty();

        self.dialog_box(
            "Version History",
            if any {
                "Restoring brings back the green lines and takes out the red ones"
            } else {
                ""
            },
            740.,
            cx,
        )
        .child(
            div()
                .flex()
                .h(px(if any { 400. } else { 120. }))
                .when(any, |this| {
                    this.child(
                        div()
                            .id("versions")
                            .w(px(190.))
                            .h_full()
                            .flex_shrink_0()
                            .overflow_y_scroll()
                            .p_2()
                            .flex()
                            .flex_col()
                            .border_r_1()
                            .border_color(rgba(look.line))
                            .children(rows),
                    )
                })
                .child(body),
        )
        .when(any, |this| {
            this.child(
                div()
                    .flex()
                    .justify_end()
                    .p_3()
                    .border_t_1()
                    .border_color(rgba(look.line))
                    .child(
                        self.button("version-restore", "Restore This Version", true)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.restore_version(window, cx);
                            })),
                    ),
            )
        })
        .into_any_element()
    }

    // ---- Folders ---------------------------------------------------------------------------

    /// The field over the list that renames or moves the folder shown.
    pub(super) fn edit_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Page::Folder(folder) = self.page.clone() else {
            return;
        };

        if self.folder_edit.take().is_none() {
            let name = self.field(&folder, "Work/Trips", false, window, cx);

            name.update(cx, |name, cx| name.select_all(cx));
            window.focus(&name.focus_handle(cx), cx);
            self.folder_edit = Some(FolderEdit {
                folder,
                name,
                on_card: false,
            });
        }

        cx.notify();
    }

    /// Enter in that field.
    pub(super) fn rename_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(edit) = &self.folder_edit else {
            return;
        };
        let (from, to) = (edit.folder.clone(), clean_folder(edit.name.read(cx).text()));

        if edit.on_card {
            self.rename_card(&from, &to);
            window.focus(&self.focus_handle, cx);
            cx.notify();
            return;
        }

        if to.is_empty() {
            self.ask(Confirm::DropFolder(from), window, cx);
            return;
        }

        self.move_folder(&from, &to, window, cx);
    }

    /// Give `from` another path; an empty one takes its notes out of it.
    pub(super) fn move_folder(
        &mut self,
        from: &str,
        to: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.save_note(cx);

        let moved = self.notes.move_folder(from, to);

        if self.report(moved.map_err(|error| error.to_string())) {
            self.folder_edit = None;
            self.follow_folder(from, to);
            self.take_in(window, cx);

            let page = if to.is_empty() {
                Page::Notes
            } else {
                Page::Folder(to.to_owned())
            };

            self.go(page, window, cx);
        }

        cx.notify();
    }

    pub(super) fn folder_bar(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let look = self.look;
        let edit = self.folder_edit.as_ref().filter(|edit| !edit.on_card)?;
        let folder = edit.folder.clone();

        Some(
            div()
                .flex()
                .flex_col()
                .gap_2()
                .flex_shrink_0()
                .p_3()
                .border_b_1()
                .border_color(rgba(look.line))
                .child(self.boxed(edit.name.clone()))
                .child(self.dim("Enter renames it. Work/Trips puts Trips into Work"))
                .child(
                    div()
                        .flex()
                        .gap_2()
                        .child(self.button("folder-save", "Rename", true).on_click(
                            cx.listener(|this, _, window, cx| this.rename_folder(window, cx)),
                        ))
                        .child(
                            self.button("folder-drop", "Remove Folder\u{2026}", false)
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.ask(Confirm::DropFolder(folder.clone()), window, cx);
                                })),
                        ),
                )
                .into_any_element(),
        )
    }

    /// Make a folder in the one shown, and name it.
    pub(super) fn new_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let around = match &self.page {
            Page::Folder(folder) if !folder.is_empty() => format!("{folder}/"),
            _ => String::new(),
        };
        let taken = self.notes.folders();
        let name = (1..)
            .map(|number| match number {
                1 => format!("{around}New Folder"),
                number => format!("{around}New Folder {number}"),
            })
            .find(|name| !taken.contains(name))
            .unwrap_or_default();
        let made = self.notes.add_folder(&name);

        if self.report(made.map_err(|error| error.to_string())) {
            self.folders_open = true;
            self.go(Page::Folder(name), window, cx);
            self.edit_folder(window, cx);
        }

        cx.notify();
    }

    /// Choose files, each to become a note. A single one is opened.
    pub(super) fn import_files(&mut self, only: Import, window: &Window, cx: &mut Context<Self>) {
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some("Import".into()),
        });

        cx.spawn_in(window, async move |this, cx| {
            let paths = match chosen.await {
                Ok(Ok(Some(paths))) => paths,
                Ok(Ok(None)) => return,
                _ => Vec::new(),
            };
            let _ = this.update_in(cx, |this, window, cx| {
                let folder = match &this.page {
                    Page::Folder(folder) => folder.clone(),
                    _ => String::new(),
                };
                let (mut notes, mut wrong) = (Vec::new(), Vec::new());

                for path in &paths {
                    match only.read(path) {
                        Ok(note) => notes.push(Note {
                            folder: folder.clone(),
                            ..note
                        }),
                        Err(error) => wrong.push(format!("{}: {error}", path.display())),
                    }
                }

                let count = notes.len();
                let mut kept = Ok(());
                let mut last = None;

                for note in notes {
                    kept = kept
                        .and_then(|()| this.notes.add(note, now_secs()).map(|id| last = Some(id)));
                }

                if let Some(id) = last.filter(|_| count == 1 && kept.is_ok()) {
                    this.open_note(&id, window, cx);
                }

                match (kept, wrong.first()) {
                    (Err(error), _) => this.fail(format!("Not all were imported: {error}")),
                    (_, Some(wrong)) => this.fail(format!("Imported {count}. Not {wrong}")),
                    _ if paths.is_empty() => {
                        this.fail("No file dialog on this desktop. See: aujar notes --help");
                    }
                    _ => this.say(format!("Imported {count}")),
                }

                cx.notify();
            });
        })
        .detach();
    }

    // ---- Libraries of Markdown files -------------------------------------------------------

    pub(super) fn open_import(&mut self, cx: &mut Context<Self>) {
        self.vaults = library::obsidian_vaults();
        self.over.toggle(Dialog::Import);
        cx.notify();
    }

    /// Let the user choose a folder; `None` when they do not. An error when no dialog opens.
    async fn choose_folder(
        chosen: impl Future<Output = Option<Option<Vec<PathBuf>>>>,
    ) -> Result<Option<PathBuf>, String> {
        match chosen.await {
            Some(Some(paths)) => Ok(paths.into_iter().next()),
            Some(None) => Ok(None),
            None => Err("No file dialog on this desktop. See: aujar notes --help".to_owned()),
        }
    }

    pub(super) fn import_library(&mut self, known: Option<PathBuf>, cx: &mut Context<Self>) {
        self.over.close();

        let prompt = known.is_none().then(|| {
            cx.prompt_for_paths(PathPromptOptions {
                files: false,
                directories: true,
                multiple: false,
                prompt: Some("Import".into()),
            })
        });

        cx.spawn(async move |this, cx| {
            let folder = match (known, prompt) {
                (Some(folder), _) => Ok(Some(folder)),
                (None, Some(prompt)) => {
                    Self::choose_folder(async { prompt.await.ok()?.ok() }).await
                }
                (None, None) => Ok(None),
            };
            let read = match folder {
                Ok(None) => return,
                Ok(Some(folder)) => cx
                    .background_executor()
                    .spawn(async move { library::read(&folder).map_err(|error| error.to_string()) })
                    .await,
                Err(error) => Err(error),
            };
            let _ = this.update(cx, |this, cx| {
                let imported = read.and_then(|library| {
                    // First, so that no note names a picture that is not there.
                    let left =
                        library.others + library.unread + library.keep_files(this.notes.path());

                    this.notes
                        .import(library.notes)
                        .map(|counts| (counts, left))
                        .map_err(|error| error.to_string())
                });

                match imported {
                    Ok(((0, 0), _)) => this.fail("There are no Markdown files in that folder"),
                    Ok(((added, skipped), left)) => {
                        let mut text = format!("Imported {added} notes");

                        if skipped > 0 {
                            text.push_str(&format!(", {skipped} were here already"));
                        }

                        if left > 0 {
                            text.push_str(&format!(". {left} other files stay where they are"));
                        }

                        this.say(text);
                    }
                    Err(error) => this.fail(format!("Nothing imported: {error}")),
                }

                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// Write every note as a Markdown file into a new folder.
    pub(super) fn export_library(&mut self, cx: &mut Context<Self>) {
        self.save_note(cx);

        let notes = self.notes.all().to_vec();
        let notes_file = self.notes.path().to_owned();
        let prompt = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Export Here".into()),
        });

        cx.spawn(async move |this, cx| {
            let written = match Self::choose_folder(async { prompt.await.ok()?.ok() }).await {
                Ok(None) => return,
                Ok(Some(folder)) => {
                    cx.background_executor()
                        .spawn(async move {
                            library::write(&notes, &notes_file, &folder)
                                .map_err(|error| error.to_string())
                        })
                        .await
                }
                Err(error) => Err(error),
            };
            let _ = this.update(cx, |this, cx| {
                match written {
                    Ok((root, count)) => {
                        this.say(format!("Wrote {count} notes to {}", root.display()));
                    }
                    Err(error) => this.fail(format!("Not exported: {error}")),
                }

                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn import_dialog(&self, cx: &mut Context<Self>) -> AnyElement {
        let look = self.look;
        let vaults: Vec<AnyElement> = self
            .vaults
            .iter()
            .enumerate()
            .map(|(index, path)| {
                let name = path
                    .file_name()
                    .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
                let folder = path.clone();

                rounded_px(div(), 8.)
                    .id(("library", index))
                    .flex()
                    .items_center()
                    .gap_3()
                    .p_2()
                    .cursor_pointer()
                    .hover(move |style| style.bg(rgba(look.fill)))
                    .child(self.icon("icons/book.svg", 16., look.accent))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .text_size(px(13.))
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(SharedString::from(name)),
                            )
                            .child(self.dim(path.display().to_string()).truncate()),
                    )
                    .child(self.dim("Obsidian"))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.import_library(Some(folder.clone()), cx);
                    }))
                    .into_any_element()
            })
            .collect();

        self.dialog_box(
            "Import from Another App",
            "Your files are copied, not changed",
            480.,
            cx,
        )
        .child(
            div()
                .id("libraries")
                .max_h(px(360.))
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .gap_1()
                .p_3()
                .children(vaults)
                .child(
                    rounded_px(div(), 8.)
                        .id("library-keep")
                        .flex()
                        .items_center()
                        .gap_3()
                        .p_2()
                        .cursor_pointer()
                        .hover(move |style| style.bg(rgba(look.fill)))
                        .child(self.icon("icons/sticky.svg", 16., look.warn))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(
                                    div()
                                        .text_size(px(13.))
                                        .font_weight(FontWeight::MEDIUM)
                                        .child("Google Keep"),
                                )
                                .child(self.dim("The unpacked folder from takeout.google.com")),
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.over.close();
                            this.import_keep(cx);
                        })),
                )
                .child(
                    self.dim(
                        "Any folder of Markdown files works: Obsidian, Logseq, Typora, \
                             iA Writer. Its folders, tags and [[links]] come along; pictures \
                             do not.",
                    )
                    .p_2(),
                ),
        )
        .child(
            div()
                .flex()
                .justify_end()
                .p_3()
                .border_t_1()
                .border_color(rgba(look.line))
                .child(
                    self.button("library-choose", "Choose a Folder\u{2026}", true)
                        .on_click(cx.listener(|this, _, _, cx| this.import_library(None, cx))),
                ),
        )
        .into_any_element()
    }
}
