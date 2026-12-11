//! Local input coming in, and input going out to the local desktop.

use async_trait::async_trait;
use aujar_core::{Position, Size};

use crate::{error::Result, input::Button};

/// Local input as captured from the keyboard and mouse.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CapturedInput {
    PointerMotion {
        dx: i32,
        dy: i32,
    },
    Button {
        button: Button,
        pressed: bool,
    },
    /// 120 units per notch.
    Wheel {
        horizontal: i32,
        vertical: i32,
    },
    /// A key by USB HID usage.
    Key {
        key: u16,
        pressed: bool,
    },
}

/// Reads local input devices.
#[async_trait]
pub trait InputSource: Send {
    /// The next captured event; `Ok(None)` when the source has closed. Must be cancel-safe:
    /// the engine races it against other work.
    async fn next(&mut self) -> Result<Option<CapturedInput>>;

    /// While grabbed, captured input no longer reaches the local desktop.
    fn set_grab(&mut self, grabbed: bool) -> Result<()>;
}

/// Low-level input injection into the local desktop. Use [`Injector`] rather than calling
/// this directly: it tracks what is held down.
///
/// [`Injector`]: super::Injector
pub trait InputSink: Send {
    /// Warp the pointer to an absolute position in desktop coordinates.
    fn pointer_abs(&mut self, position: Position) -> Result<()>;
    fn pointer_rel(&mut self, dx: i32, dy: i32) -> Result<()>;
    fn button(&mut self, button: Button, pressed: bool) -> Result<()>;
    /// 120 units per notch.
    fn wheel(&mut self, horizontal: i32, vertical: i32) -> Result<()>;
    /// Press or release a key, by USB HID usage.
    fn key(&mut self, key: u16, pressed: bool) -> Result<()>;
    /// Produce harmless input that resets idle timers (screen saver, auto-lock).
    fn nudge(&mut self) -> Result<()>;
    /// Tell the sink the desktop size, for backends that map absolute positions.
    fn set_screen(&mut self, _size: Size) {}
}
