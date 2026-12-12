//! The clipboard shared between machines.

use async_trait::async_trait;

use crate::error::Result;

/// Content shared through the clipboard.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClipboardContent {
    Text(String),
    Png(Vec<u8>),
    /// Files and folders copied in a file manager (absolute local paths). Travels as a file
    /// transfer, not as clipboard data (see `paste`).
    Files(Vec<std::path::PathBuf>),
}

#[async_trait]
pub trait Clipboard: Send + Sync {
    /// A cheap value that changes whenever the clipboard does, where the OS offers one
    /// (Windows sequence number, macOS change count). Lets the engine skip reading (and
    /// re-encoding a large image) while nothing changed.
    fn change_token(&self) -> Option<u64> {
        None
    }

    /// Whether the engine may read the clipboard over and over from the background. `false` where
    /// every read is visible to the user (GNOME on Wayland: the read tool flashes a window and
    /// steals focus). The engine then reads it only when control moves between machines.
    fn polls_in_background(&self) -> bool {
        true
    }

    async fn read(&self) -> Result<Option<ClipboardContent>>;
    async fn write(&self, content: &ClipboardContent) -> Result<()>;
}
