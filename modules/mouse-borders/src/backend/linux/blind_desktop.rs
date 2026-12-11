//! A desktop whose pointer position cannot be read.

use std::path::Path;

use aujar_core::{Position, Size};

use super::{Session, drm, pointer_hide};
use crate::{
    backend::Desktop,
    config::EngineConfig,
    error::{Error, Result},
};

/// A desktop whose pointer position cannot be read (Wayland, or no session at all).
pub(super) struct BlindDesktop {
    size: Result<Size>,
    reason: &'static str,
}

impl Desktop for BlindDesktop {
    fn screen_size(&self) -> Result<Size> {
        match &self.size {
            Ok(size) => Ok(*size),
            Err(error) => Err(Error::Other(error.to_string())),
        }
    }

    fn pointer(&self) -> Result<Position> {
        Err(Error::unsupported("switching at screen edges", self.reason))
    }

    /// Only GNOME with the Aujar Windows extension can do this; elsewhere it quietly does not.
    fn set_cursor_visible(&self, visible: bool) -> Result<()> {
        pointer_hide::set_hidden(!visible);

        Ok(())
    }
}

pub(super) fn blind_desktop(config: &EngineConfig, session: Session) -> BlindDesktop {
    // An explicit setting beats guessing from the kernel's view of the outputs.
    let size = config
        .screen_override
        .map(Ok)
        .unwrap_or_else(|| drm::detect(Path::new("/sys/class/drm")));

    BlindDesktop {
        size,
        reason: match session {
            Session::Wayland => {
                "Wayland does not let applications read the pointer position; \
                 use the keyboard shortcuts (Ctrl+Alt+1..4) to switch"
            }
            _ => "there is no graphical session",
        },
    }
}
