//! Linux backends: evdev/uinput for input, X11 for the pointer, CLI tools for the clipboard.
//!
//! Works on X11 and Wayland alike for input, with one difference: only X11 lets us read the
//! pointer position, so on Wayland switching at screen edges is unavailable (shortcuts still
//! work). Whatever is missing is reported in [`Backends::notes`] and the status.
//!
//! [`Backends::notes`]: crate::backend::Backends::notes
// region:    --- Modules

mod backends;
mod blind_desktop;
mod buttons;
mod clipboard_cli;
mod drm;
mod evdev_source;
mod logind;
mod pointer_hide;
mod portal_edges;
mod session;
mod uinput_sink;
mod x11;

pub use backends::{backends, backends_for};
pub use clipboard_cli::CliClipboard;
pub use evdev_source::EvdevSource;
pub use logind::LogindLocker;
pub use portal_edges::PortalEdges;
pub use session::Session;
pub use uinput_sink::{UinputSink, VIRTUAL_PREFIX};
pub use x11::X11Desktop;

use buttons::{button_from_evdev, button_to_evdev};

// endregion: --- Modules
