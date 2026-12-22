//! The file manager's actions on a file or folder result: Open in Terminal (Ctrl+.), Cut
//! (Ctrl+X), Copy (Ctrl+C), Paste (Ctrl+V, into the folder being browsed), Rename (F2, typed
//! in the search field), Duplicate (Ctrl+D), New Folder (Ctrl+Shift+N), Compress / Extract
//! Here, Properties (Alt+Enter) and Delete Permanently (Shift+Delete, after asking).
//!
//! Cut and copied files go on the system clipboard too (Files, Explorer and Finder paste
//! them), and files copied there paste here.

use super::confirm::PendingDelete;
use super::folders::file_path;
use super::launcher_view::LauncherView;
use crate::support::{file_ops, network, terminal};
use aujar_ipc::SearchHit;
use gpui::{
    AnyElement, ClipboardItem, Context, KeyDownEvent, Window, div, prelude::*, px, rgb, rgba,
};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// A rename in progress: the search field holds the new name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Renaming {
    pub path: PathBuf,
    /// What was in the search field before, put back afterwards.
    saved_query: String,
}

/// Files cut or copied in Aujar. `on_system`: the system clipboard got them too, so another
/// copy there (in any program) replaces them.
#[derive(Debug, Clone)]
struct FileClip {
    paths: Vec<PathBuf>,
    cut: bool,
    on_system: bool,
}

/// Outlives the launcher window (a new one opens each time).
static FILE_CLIP: Mutex<Option<FileClip>> = Mutex::new(None);

/// What a paste would bring: the files, and whether they move (a cut) rather than copy.
fn paste_sources() -> Option<(Vec<PathBuf>, bool)> {
    let system = file_ops::clipboard_files();
    let ours = FILE_CLIP.lock().ok().and_then(|clip| clip.clone());

    match ours {
        Some(clip) if !clip.on_system || system == clip.paths => Some((clip.paths, clip.cut)),
        _ if !system.is_empty() => Some((system, false)),
        _ => None,
    }
}

fn name_of(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

impl LauncherView {
    fn selected_hit(&self) -> Option<SearchHit> {
        self.results.get(self.selected).cloned()
    }

    fn selected_path(&self) -> Option<PathBuf> {
        self.results.get(self.selected).and_then(file_path)
    }

    /// Run `job` off the UI thread, then `done` with its result; an error goes to the status
    /// line.
    fn file_job<T: Send + 'static>(
        &mut self,
        job: impl FnOnce() -> Result<T, String> + Send + 'static,
        done: impl FnOnce(&mut Self, T, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) {
        self.status = None;

        cx.spawn(async move |this, cx| {
            let result = cx.background_executor().spawn(async move { job() }).await;

            let _ = this.update(cx, |this, cx| {
                match result {
                    Ok(value) => done(this, value, cx),
                    Err(error) => this.status = Some(error),
                }

                cx.notify();
            });
        })
        .detach();
    }

    /// List again (the daemon reads the folder afresh), selecting `path` when it is there.
    fn relist(&mut self, path: Option<&Path>, cx: &mut Context<Self>) {
        if let Some(path) = path {
            self.reselect = Some(format!("files:open:{}", path.display()));
        }

        self.edited(cx);
    }

    // ---- Open in Terminal ---------------------------------------------------------------

    /// Ctrl+.: the selected folder (a file's folder; the folder being browsed when nothing is
    /// selected) in the terminal, or `ssh` for an ssh:// server.
    pub fn open_in_terminal(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let hit = self.selected_hit();

        if let Some(address) = hit.as_ref().and_then(network::address_of) {
            if terminal::ssh_target(address).is_none() {
                return false;
            }

            match terminal::ssh(address) {
                Ok(()) => self.close(window, cx),
                Err(error) => self.status = Some(error),
            }

            cx.notify();
            return true;
        }

        let folder = match hit.as_ref().and_then(file_path) {
            Some(path) if path.is_dir() => Some(path),
            Some(path) => path.parent().map(Path::to_path_buf),
            None => self.folder.clone(),
        };
        let Some(folder) = folder else {
            return false;
        };

        match terminal::open_in(&folder) {
            Ok(()) => self.close(window, cx),
            Err(error) => self.status = Some(error),
        }

        cx.notify();
        true
    }

    // ---- Cut, Copy, Paste ---------------------------------------------------------------

    /// Cut (`cut`) or Copy the selected file or folder.
    pub fn clip_files(&mut self, cut: bool, cx: &mut Context<Self>) -> bool {
        let Some(path) = self.selected_path() else {
            return false;
        };
        let paths = vec![path.clone()];
        let on_system = file_ops::set_clipboard_files(&paths).is_ok();

        if !on_system && !cut {
            // At least its path, for pasting as text.
            cx.write_to_clipboard(ClipboardItem::new_string(path.display().to_string()));
        }

        if let Ok(mut clip) = FILE_CLIP.lock() {
            *clip = Some(FileClip {
                paths,
                cut,
                on_system,
            });
        }

        let verb = if cut { "Cut" } else { "Copied" };

        self.status = None;
        self.notice = Some(format!(
            "{verb} \u{201c}{}\u{201d}: open a folder here and press Ctrl+V, or paste in the file manager",
            name_of(&path)
        ));
        cx.notify();
        true
    }

    /// Paste the cut or copied files into `dir`. `false` when there is nothing to paste.
    pub fn paste_files(&mut self, dir: PathBuf, cx: &mut Context<Self>) -> bool {
        let Some((sources, cut)) = paste_sources() else {
            return false;
        };

        if cut && let Ok(mut clip) = FILE_CLIP.lock() {
            // A cut pastes once.
            *clip = None;
        }

        let count = sources.len();
        let target = dir.clone();

        self.file_job(
            move || {
                let mut first = None;

                for source in &sources {
                    let placed = if cut {
                        file_ops::move_into(source, &target)
                    } else {
                        file_ops::copy_into(source, &target)
                    }
                    .map_err(|error| format!("Couldn't paste {}: {error}", name_of(source)))?;

                    first.get_or_insert(placed);
                }

                Ok(first)
            },
            move |this, first, cx| {
                let verb = if cut { "Moved" } else { "Pasted" };

                this.notice = Some(match count {
                    1 => format!("{verb} into \u{201c}{}\u{201d}", name_of(&dir)),
                    n => format!("{verb} {n} items into \u{201c}{}\u{201d}", name_of(&dir)),
                });
                this.relist(first.as_deref(), cx);
            },
            cx,
        );

        true
    }

    // ---- Rename and New Folder ------------------------------------------------------------

    /// F2: type the new name in the search field (the name without its extension selected).
    pub fn start_rename(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        let name = name_of(&path);
        let stem_end = if path.is_dir() {
            name.len()
        } else {
            match name.rfind('.') {
                Some(0) | None => name.len(),
                Some(dot) => dot,
            }
        };

        self.menu = None;
        self.status = None;
        self.notice = Some("Type the new name: Enter renames, Esc cancels".to_owned());
        self.renaming = Some(Renaming {
            path,
            saved_query: std::mem::take(&mut self.query),
        });
        self.keyword = None;
        self.query = name;
        self.anchor = 0;
        self.cursor = stem_end;
        cx.notify();
    }

    /// End the rename: back to what was in the field, listed afresh.
    fn finish_rename(&mut self, select: Option<&Path>, cx: &mut Context<Self>) {
        let Some(renaming) = self.renaming.take() else {
            return;
        };

        self.query = renaming.saved_query;
        self.cursor = self.query.len();
        self.anchor = self.cursor;
        self.relist(select, cx);
    }

    fn apply_rename(&mut self, cx: &mut Context<Self>) {
        let Some(renaming) = self.renaming.clone() else {
            return;
        };
        let name = self.query.trim().to_owned();

        if let Err(error) = file_ops::check_name(&name) {
            self.status = Some(error);
            cx.notify();
            return;
        }

        let path = renaming.path.clone();

        self.file_job(
            move || file_ops::rename(&path, &name),
            |this, renamed, cx| {
                this.notice = Some(format!("Renamed to \u{201c}{}\u{201d}", name_of(&renamed)));
                this.finish_rename(Some(&renamed), cx);
            },
            cx,
        );
    }

    /// Keys while renaming: Enter renames, Esc cancels, the rest edit the name.
    pub fn on_rename_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let keystroke = &event.keystroke;
        let modifiers = &keystroke.modifiers;
        let key = keystroke.key.as_str();
        let (ctrl, shift) = (modifiers.control || modifiers.platform, modifiers.shift);

        match key {
            "enter" => return self.apply_rename(cx),
            "escape" => {
                self.notice = None;
                let path = self.renaming.as_ref().map(|renaming| renaming.path.clone());

                return self.finish_rename(path.as_deref(), cx);
            }
            "left" | "right" => {
                let target = match (key, ctrl) {
                    ("left", true) => self.word_left(self.cursor),
                    ("right", true) => self.word_right(self.cursor),
                    ("left", false) if !shift && self.has_selection() => self.selection().0,
                    ("right", false) if !shift && self.has_selection() => self.selection().1,
                    ("left", false) => self.prev_boundary(self.cursor),
                    _ => self.next_boundary(self.cursor),
                };

                return self.move_cursor(target, shift, cx);
            }
            "home" => return self.move_cursor(0, shift, cx),
            "end" => return self.move_cursor(self.query.len(), shift, cx),
            "backspace" | "delete" => {
                let (start, end) = if self.has_selection() {
                    self.selection()
                } else if key == "backspace" {
                    (self.prev_boundary(self.cursor), self.cursor)
                } else {
                    (self.cursor, self.next_boundary(self.cursor))
                };

                if start < end {
                    self.delete_range(start, end);
                    self.edited(cx);
                }

                return;
            }
            _ => {}
        }

        if ctrl {
            match key {
                "a" => {
                    self.anchor = 0;
                    self.cursor = self.query.len();
                    cx.notify();
                }
                "c" | "x" if self.has_selection() => {
                    cx.write_to_clipboard(ClipboardItem::new_string(
                        self.selected_text().to_owned(),
                    ));

                    if key == "x" {
                        let (start, end) = self.selection();

                        self.delete_range(start, end);
                        self.edited(cx);
                    }
                }
                "v" => {
                    if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                        let line: String = text
                            .lines()
                            .next()
                            .unwrap_or_default()
                            .chars()
                            .filter(|c| !c.is_control())
                            .collect();

                        self.replace_selection(&line);
                        self.edited(cx);
                    }
                }
                "z" if shift => self.redo(cx),
                "z" => self.undo(cx),
                "y" => self.redo(cx),
                _ => {}
            }

            return;
        }

        if modifiers.alt {
            return;
        }

        if let Some(text) = keystroke
            .key_char
            .as_ref()
            .filter(|text| !text.chars().any(char::is_control))
        {
            self.replace_selection(text);
            self.edited(cx);
        }
    }

    /// The "Rename" token in front of the name being typed.
    pub fn rename_token(&self) -> Option<AnyElement> {
        self.renaming.as_ref()?;

        let pal = self.palette;

        Some(
            crate::theme::rounded_px(div(), 9.)
                .flex()
                .flex_row()
                .items_center()
                .gap_1()
                .flex_shrink_0()
                .mr_2()
                .px_2()
                .h(px(30.))
                .bg(rgba(pal.accent_soft))
                .text_color(rgb(pal.accent_fg))
                .text_lg()
                .child(self.glyph("icons/pen.svg", 16., pal.accent_fg))
                .child("Rename")
                .into_any_element(),
        )
    }

    /// Ctrl+Shift+N: a new folder in the folder being browsed, then type its name.
    pub fn new_folder(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(dir) = self.folder.clone() else {
            return false;
        };

        self.file_job(
            move || {
                file_ops::new_folder(&dir)
                    .map_err(|error| format!("Couldn't make a folder: {error}"))
            },
            |this, made, cx| this.start_rename(made, cx),
            cx,
        );

        true
    }

    // ---- Duplicate, archives, Properties, delete -----------------------------------------

    /// Ctrl+D: a copy beside it.
    pub fn duplicate_selected(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(path) = self.selected_path() else {
            return false;
        };

        self.file_job(
            move || {
                file_ops::duplicate(&path)
                    .map_err(|error| format!("Couldn't duplicate {}: {error}", name_of(&path)))
            },
            |this, copy, cx| {
                this.notice = Some(format!("Made \u{201c}{}\u{201d}", name_of(&copy)));
                this.relist(Some(&copy), cx);
            },
            cx,
        );

        true
    }

    /// "Compress to ZIP" or "Extract Here".
    fn archive_selected(&mut self, extract: bool, cx: &mut Context<Self>) {
        let Some(path) = self.selected_path() else {
            return;
        };

        self.notice = Some(if extract {
            format!("Extracting \u{201c}{}\u{201d}\u{2026}", name_of(&path))
        } else {
            format!("Compressing \u{201c}{}\u{201d}\u{2026}", name_of(&path))
        });
        cx.notify();

        self.file_job(
            move || {
                if extract {
                    file_ops::extract(&path)
                } else {
                    file_ops::compress(&path)
                }
            },
            |this, made, cx| {
                this.notice = Some(format!("Made \u{201c}{}\u{201d}", name_of(&made)));
                this.relist(Some(&made), cx);
            },
            cx,
        );
    }

    /// Alt+Enter: the file manager's Properties window.
    pub fn show_properties(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(path) = self.selected_path() else {
            return false;
        };

        // Windows' dialog belongs to this process: shown from the UI thread.
        let shown = if cfg!(windows) {
            file_ops::show_properties(&path)
        } else {
            self.file_job(move || file_ops::show_properties(&path), |_, (), _| {}, cx);
            Ok(())
        };

        if let Err(error) = shown {
            self.status = Some(error);
        }

        cx.notify();
        true
    }

    /// Shift+Delete: ask on the red bar, then delete without the Trash.
    pub fn ask_delete_permanently(&mut self, hit: &SearchHit, cx: &mut Context<Self>) -> bool {
        let Some(path) = file_path(hit) else {
            return false;
        };

        if crate::support::files::is_protected_folder(&path) {
            self.status = Some("That folder can't be deleted from here".to_owned());
            cx.notify();
            return true;
        }

        self.ask_delete(
            PendingDelete::Delete {
                path,
                name: hit.title.clone(),
                folder: hit.kind == "folder",
            },
            cx,
        );
        true
    }

    /// Confirmed: delete it for good.
    pub(super) fn delete_permanently(
        &mut self,
        path: PathBuf,
        name: String,
        cx: &mut Context<Self>,
    ) {
        self.file_job(
            move || file_ops::remove(&path).map_err(|error| format!("Couldn't delete it: {error}")),
            move |this, (), cx| {
                this.notice = Some(format!("Deleted \u{201c}{name}\u{201d}"));
                this.relist(None, cx);
            },
            cx,
        );
    }

    // ---- Menu and keys ----------------------------------------------------------------------

    /// A file action from the menu. `false` when `action` is not one of them.
    pub fn perform_file_action(
        &mut self,
        action: crate::model::Action,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        use crate::model::Action;

        match action {
            Action::OpenInTerminal => {
                self.open_in_terminal(window, cx);
            }
            Action::Cut => {
                self.clip_files(true, cx);
            }
            Action::CopyFile => {
                self.clip_files(false, cx);
            }
            Action::PasteInto | Action::Paste => {
                let dir = if action == Action::PasteInto {
                    self.selected_path()
                } else {
                    self.folder.clone()
                };

                if let Some(dir) = dir
                    && !self.paste_files(dir, cx)
                {
                    self.status = Some("Nothing to paste: cut or copy a file first".to_owned());
                }
            }
            Action::Rename => {
                if let Some(path) = self.selected_path() {
                    self.start_rename(path, cx);
                }
            }
            Action::Duplicate => {
                self.duplicate_selected(cx);
            }
            Action::NewFolder => {
                self.new_folder(cx);
            }
            Action::Compress => self.archive_selected(false, cx),
            Action::Extract => self.archive_selected(true, cx),
            Action::Properties => {
                self.show_properties(cx);
            }
            Action::DeletePermanently => {
                if let Some(hit) = self.selected_hit() {
                    self.ask_delete_permanently(&hit, cx);
                }
            }
            _ => return false,
        }

        cx.notify();
        true
    }

    /// The file manager's keys on a file or folder result. `true` when the key was used.
    pub fn on_file_key(
        &mut self,
        key: &str,
        (ctrl, shift, alt): (bool, bool, bool),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let on_file = self.selected_path().is_some();
        let browsing = self.folder.is_some();

        match key {
            "." if ctrl && !alt => self.open_in_terminal(window, cx),
            "f2" if !ctrl && !alt && on_file => {
                if let Some(path) = self.selected_path() {
                    self.start_rename(path, cx);
                }

                true
            }
            "enter" if alt && !ctrl && on_file => self.show_properties(cx),
            "d" if ctrl && !shift && !alt && on_file => self.duplicate_selected(cx),
            "n" if ctrl && shift && !alt && browsing => self.new_folder(cx),
            "delete" if shift && !ctrl && !alt && on_file && !self.has_selection() => {
                match self.selected_hit() {
                    Some(hit) => self.ask_delete_permanently(&hit, cx),
                    None => false,
                }
            }
            // Text selected in the field: Ctrl+C and Ctrl+X are about the text.
            "c" | "x" if ctrl && !shift && !alt && on_file && !self.has_selection() => {
                self.clip_files(key == "x", cx)
            }
            // In a folder with nothing typed: paste the files (text pastes as usual).
            "v" if ctrl && !shift && !alt && browsing && self.query.is_empty() => {
                match self.folder.clone() {
                    Some(dir) => self.paste_files(dir, cx),
                    None => false,
                }
            }
            _ => false,
        }
    }
}
