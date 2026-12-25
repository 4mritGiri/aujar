//! The messages between the UI thread and the background threads (daemon bridge, clipboard
//! watcher, pickers).

use std::{path::PathBuf, sync::OnceLock};

use aujar_ipc::{LauncherCommand, SearchHit};
use aujar_settings_model::PageId;

use crate::snip;

/// Bridge thread -> UI thread.
pub enum UiMessage {
    Launcher(LauncherCommand),
    /// What the automatic setup (`aujar setup --auto`) left for the person; `None`: nothing.
    SetupNotice(Option<String>),
    Results {
        query: String,
        results: Vec<SearchHit>,
        /// 0 for a fresh search; counts the re-asks made while a lookup is loading.
        attempt: u32,
        /// How many results were asked for (a listing grows in pages).
        limit: usize,
    },
    Failed(String),
    /// The answer to a `Lookahead` request.
    Lookahead {
        query: String,
        results: Vec<SearchHit>,
        attempt: u32,
    },
    /// A `Lookahead` request was superseded or failed before it was answered.
    LookaheadDropped(String),
    /// Show settings in the launcher, on a page when given (opens the launcher if needed).
    OpenSettings(Option<PageId>),
    /// New text on the system clipboard (from the watcher thread).
    Clipboard(String),
    /// A copy reported by the GNOME Shell extension: its text or picture file, and the
    /// application it was made in.
    ShellClip {
        text: Option<String>,
        image: Option<std::path::PathBuf>,
        app: Option<String>,
    },
    /// Pin or unpin a clipboard entry (by its text).
    PinClip(String, bool),
    /// "Clear history" in the clipboard view.
    ClearClips,
    /// "Remove from History" on one clipboard entry (by its text).
    RemoveClip(String),
    /// A clipboard entry's text edited in the launcher: the old text, the new one.
    EditClip {
        old: String,
        new: String,
    },
    /// A clipboard entry (by text) named in the launcher; empty takes the name off.
    RenameClip {
        text: String,
        title: String,
    },
    /// Recently used files (file history) for the empty launcher.
    RecentFiles(Vec<SearchHit>),
    /// A thumbnail (PDF page, video frame, ...) was made; redraw the preview and the tiles.
    ThumbReady,
    /// Start picking a color from the screen with the desktop's own picker.
    ColorPick,
    /// A color was picked: copy it, remember it and show it in the editor.
    ColorPicked(aujar_color::Rgb),
    /// The reminder of this note came, and nothing else here can be answered.
    NoteRings(String),
    /// Open the Notes & Vault window on a note, a vault entry, ...
    Notebook(crate::notebook::Target),
    /// A browser asks for something in the vault.
    Browser(super::Asked),
    /// Open the color editor.
    ColorEditor,
    /// Aujar Snip has the picture of the screen: open the overlay.
    SnipReady(snip::Shot),
    /// The Screen Ruler has the picture of the screen: open it.
    RulerReady(crate::ruler::Shot),
}

/// UI thread -> bridge thread.
pub enum UiRequest {
    /// `attempt` > 0 is a re-ask for a lookup that was still loading: it waits a moment first.
    Search {
        query: String,
        attempt: u32,
        /// Most results wanted (see `view::launcher::paging`).
        limit: usize,
    },
    Execute(String),
    /// Search a selected suggestion's query in the background, for its preview. `attempt`
    /// works as for `Search`.
    Lookahead {
        query: String,
        attempt: u32,
    },
    /// Ask the daemon for the file history (`kind:recent`).
    Recents,
    /// Make the picture for a PDF, video or document in the thumbnail cache.
    Thumbnail(PathBuf),
}

pub static UI_SENDER: OnceLock<async_channel::Sender<UiMessage>> = OnceLock::new();
