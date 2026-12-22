//! Folders and files as in a file manager, inside the launcher: a double-click (or Enter) on a
//! folder goes into it, Backspace in the empty field or Alt+Up goes back up, and a file or
//! folder can be opened in the file manager or moved to the Trash (after asking).
//!
//! The listing itself is the daemon's: the query carries `in:<folder>` (see
//! [`folder_token`]), and typing narrows the folder's contents.
//!
//! Network locations (`smb://nas/media`, `sftp://pi`, ...) are connected through gvfs (see
//! `support::network`) and browsed the same way, from the folder gvfs shows them as.

use super::confirm::PendingDelete;
use super::launcher_view::LauncherView;
use super::scope::Quick;
use crate::support::files::{folder_token, is_protected_folder, move_to_trash, open_path};
use crate::support::network::{self, ConnectError};
use crate::theme::rounded_px;
use aujar_ipc::SearchHit;
use gpui::{AnyElement, Context, MouseButton, Window, div, prelude::*, px, rgb, rgba};
use std::path::{Path, PathBuf};

/// The path of a file or folder result.
pub fn file_path(hit: &SearchHit) -> Option<PathBuf> {
    matches!(hit.kind.as_str(), "file" | "folder")
        .then(|| hit.id.strip_prefix("files:open:"))
        .flatten()
        .map(PathBuf::from)
}

/// `~` and absolute roots from the settings, as paths. `~` is the user's home: `HOME`, or
/// `USERPROFILE` on Windows (as the daemon expands it, so both agree on the roots).
fn expand(root: &str) -> Option<PathBuf> {
    let home = aujar_config::platform::home_dir();

    match root.strip_prefix('~') {
        Some("") => home,
        Some(rest) => rest
            .strip_prefix('/')
            .and_then(|rest| home.map(|home| home.join(rest))),
        None => Some(PathBuf::from(root)).filter(|path| path.is_absolute()),
    }
}

/// What a folder is called in the bar and above its tiles: its name, or for a network location
/// a readable one ("media on nas" for gvfs's `smb-share:server=nas,share=media`).
pub fn folder_label(folder: &Path) -> String {
    let name = folder.file_name().map_or_else(
        || folder.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    );

    if network::mounts_dir().as_deref() == Some(folder) {
        return "Network Locations".to_owned();
    }

    if network::is_location(folder) {
        return network::location_label(folder).unwrap_or(name);
    }

    name
}

/// The folder a step up from `folder` leads to, or `None` when `folder` is a root itself (the
/// daemon lists nothing above the indexed roots).
pub fn parent_within(folder: &Path, roots: &[PathBuf]) -> Option<PathBuf> {
    let parent = folder.parent()?;

    roots
        .iter()
        .any(|root| parent.starts_with(root))
        .then(|| parent.to_path_buf())
}

impl LauncherView {
    /// The folders the daemon indexes (Settings › Files), and the network locations gvfs has
    /// connected; only inside them can you browse.
    fn browse_roots(&self) -> Vec<PathBuf> {
        self.settings
            .files
            .roots
            .iter()
            .filter_map(|root| expand(root))
            .chain(network::mounts_dir())
            .collect()
    }

    /// Enter on "Connect to smb://nas/media": connect in the background, then browse it here.
    /// A server that wants a password opens in the file manager, which asks for it.
    pub fn connect_network(&mut self, address: String, cx: &mut Context<Self>) {
        // Windows and macOS have no ssh file system: ssh:// is a terminal session there.
        if !cfg!(target_os = "linux") && address.to_ascii_lowercase().starts_with("ssh://") {
            self.status = crate::support::terminal::ssh(&address).err();

            if self.status.is_none() {
                self.remember_server(&address);
                self.notice = Some(format!("Opened {address} in the terminal"));
            }

            cx.notify();
            return;
        }

        self.status = None;
        self.notice = Some(format!("Connecting to {address}\u{2026}"));
        cx.notify();

        cx.spawn(async move |this, cx| {
            let connected = cx
                .background_executor()
                .spawn({
                    let address = address.clone();

                    async move { network::connect(&address) }
                })
                .await;

            let _ = this.update(cx, |this, cx| {
                this.notice = None;

                match connected {
                    Ok(folder) => {
                        this.remember_server(&address);
                        this.enter_folder(folder, cx);
                        return;
                    }
                    Err(error @ ConnectError::SignIn(_)) => {
                        network::open_in_file_manager(&address);
                        this.status = Some(format!("{}, then connect again here", error.message()));
                    }
                    Err(error) => this.status = Some(error.message()),
                }

                cx.notify();
            });
        })
        .detach();
    }

    /// Show `folder`'s contents: the Files view, with the folder as the token in the bar.
    pub fn enter_folder(&mut self, folder: PathBuf, cx: &mut Context<Self>) {
        self.scope = Some(Quick::Files);
        self.folder = Some(folder);
        self.chip = None;
        self.group = None;
        self.file_kind = None;
        self.menu = None;
        self.notice = None;
        self.set_query("", cx);
    }

    /// One folder up, selecting the folder you came from; above a root, back to the Files view.
    /// `false` when not browsing.
    pub fn folder_up(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(folder) = self.folder.clone() else {
            return false;
        };

        if self.leave_location(&folder) {
            self.edited(cx);
            return true;
        }

        match parent_within(&folder, &self.browse_roots()) {
            Some(parent) => {
                self.reselect = Some(format!("files:open:{}", folder.display()));
                self.enter_folder(parent, cx);
            }
            None => {
                self.folder = None;
                self.edited(cx);
            }
        }

        true
    }

    /// What the daemon is asked while browsing: `in:<folder>`, the file-type chip, the text.
    pub fn folder_query(&self) -> Option<String> {
        let folder = self.folder.as_deref()?;
        let mut query = folder_token(folder);

        if let Some(kind) = self.file_kind {
            query.push_str(" kind:");
            query.push_str(kind);
        }

        let text = self.query.trim();

        if !text.is_empty() {
            query.push(' ');
            query.push_str(text);
        }

        Some(query)
    }

    /// Enter or a double-click on a folder: go into it.
    pub fn open_folder_hit(&mut self, hit: &SearchHit, cx: &mut Context<Self>) -> bool {
        match file_path(hit).filter(|_| hit.kind == "folder") {
            Some(folder) => {
                self.enter_folder(folder, cx);
                true
            }
            None => false,
        }
    }

    /// "Open in File Manager" (Shift+Enter): a folder in the file manager, a file with its
    /// default program.
    pub fn open_externally(
        &mut self,
        hit: &SearchHit,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(path) = file_path(hit) {
            open_path(&path);
            self.close(window, cx);
        } else if let Some(address) = network::address_of(hit) {
            network::open_in_file_manager(address);
            self.close(window, cx);
        }
    }

    /// "Move to Trash" (Delete): ask on the red bar first.
    pub fn ask_trash(&mut self, hit: &SearchHit, cx: &mut Context<Self>) -> bool {
        let Some(path) = file_path(hit) else {
            return false;
        };

        if is_protected_folder(&path) {
            self.status = Some("That folder can't go to the Trash".to_owned());
            cx.notify();
            return true;
        }

        self.ask_delete(
            PendingDelete::Trash {
                path,
                name: hit.title.clone(),
                folder: hit.kind == "folder",
            },
            cx,
        );
        true
    }

    /// Confirmed: move it to the Trash off the UI thread, then take its row away.
    pub(super) fn trash(&mut self, path: PathBuf, name: String, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let moved = cx
                .background_executor()
                .spawn({
                    let path = path.clone();

                    async move { move_to_trash(&path) }
                })
                .await;

            let _ = this.update(cx, |this, cx| {
                match moved {
                    Ok(()) => {
                        this.forget_path(&path);
                        this.notice = Some(format!("Moved \u{201c}{name}\u{201d} to the Trash"));
                    }
                    Err(error) => this.status = Some(error),
                }

                cx.notify();
            });
        })
        .detach();
    }

    /// Drop the rows of `path` (and anything inside it) and keep the selection where it was.
    fn forget_path(&mut self, path: &Path) {
        let gone = |hit: &SearchHit| file_path(hit).is_some_and(|other| other.starts_with(path));
        let keep = self.selected;
        let (hits, sections): (Vec<_>, Vec<_>) = self
            .all_hits
            .iter()
            .cloned()
            .zip(self.all_sections.iter().copied())
            .filter(|(hit, _)| !gone(hit))
            .unzip();

        self.install(hits, sections);
        self.selected = keep.min(self.results.len().saturating_sub(1));
        self.refresh_preview();
        self.scroll_to_selected();
    }

    /// The folder you are in, as the token in the search bar: its name after a back chevron.
    /// A click goes up a level.
    pub fn folder_token(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let folder = self.folder.as_deref()?;
        let pal = self.palette;
        let name = folder_label(folder);
        let up = match parent_within(folder, &self.browse_roots()) {
            Some(parent) => format!("Up to {} (Backspace)", folder_label(&parent)),
            None => "Back to Recent Files (Backspace)".to_owned(),
        };

        Some(
            rounded_px(div(), 9.)
                .id("folder-token")
                .tooltip(self.hover_tip(up))
                .flex()
                .flex_row()
                .items_center()
                .gap_1()
                .flex_shrink_0()
                .max_w(px(260.))
                .mr_2()
                .pl_1()
                .pr_2()
                .h(px(30.))
                .bg(rgba(pal.accent_soft))
                .hover(|style| style.bg(rgba(pal.hover)))
                .cursor_pointer()
                .text_color(rgb(pal.accent_fg))
                .text_lg()
                .on_mouse_down(MouseButton::Left, |_event, _window, cx| {
                    cx.stop_propagation()
                })
                .on_click(cx.listener(|this, _event, _window, cx| {
                    this.folder_up(cx);
                }))
                // The bar's own icon already says "Files"; the chevron says a click goes up.
                .child(self.glyph("icons/chevron-left.svg", 14., pal.accent_fg))
                .child(div().min_w(px(0.)).truncate().child(name))
                .into_any_element(),
        )
    }
}

// region:    --- Tests

#[cfg(test)]
#[path = "folders_tests.rs"]
mod tests;

// endregion: --- Tests
