//! The local desktop and its screen lock.

use async_trait::async_trait;
use aujar_core::{Position, Size};

use crate::error::{Error, Result};

/// What the engine needs to know about the local desktop.
pub trait Desktop: Send + Sync {
    /// Size of the whole desktop (bounding box of all monitors).
    fn screen_size(&self) -> Result<Size>;

    /// Absolute pointer position. Backends that cannot read it (most Wayland compositors)
    /// return [`Error::Unsupported`]; edge switching is then unavailable, shortcuts still work.
    fn pointer(&self) -> Result<Position>;

    fn set_cursor_visible(&self, _visible: bool) -> Result<()> {
        Err(Error::unsupported(
            "hiding the pointer",
            "this session does not allow it",
        ))
    }

    /// Open a web link (already checked by `links::web_link`) in the default browser.
    fn open_link(&self, link: &str) -> Result<()> {
        crate::links::open(link)
    }
}

#[async_trait]
pub trait ScreenLocker: Send + Sync {
    async fn lock(&self) -> Result<()>;
}
