//! Everything that touches the desktop, behind traits.
//!
//! The engine only talks to these traits, so the same logic runs against the real backends
//! (Linux, Windows, macOS), the in-memory ones used by tests, or a future Wayland InputCapture
//! backend. Backends speak the platform-neutral vocabulary of [`crate::input`] and
//! [`crate::keymap`]; converting to native codes is their job.
//! A backend that cannot do something returns [`Error::Unsupported`] with the reason, and the
//! engine reports it instead of failing silently.
//!
//! [`Error::Unsupported`]: crate::error::Error::Unsupported

// region:    --- Modules

#[cfg(any(windows, target_os = "macos"))]
pub mod clipboard_arboard;
#[cfg(all(target_os = "linux", feature = "linux-backend"))]
pub mod linux;
pub mod macinput;
#[cfg(target_os = "macos")]
pub mod macos;
pub mod memory;
pub mod unavailable;
#[cfg(windows)]
pub mod windows;
pub mod winput;

mod backends;
mod clipboard;
mod desktop;
mod edge;
mod injector;
mod input;

pub use backends::{Backends, platform_backends};
pub use clipboard::{Clipboard, ClipboardContent};
pub use desktop::{Desktop, ScreenLocker};
pub use edge::{EdgeControl, EdgeEvent, EdgeHit, EdgeWatcher};
pub use injector::Injector;
pub use input::{CapturedInput, InputSink, InputSource};

// endregion: --- Modules
