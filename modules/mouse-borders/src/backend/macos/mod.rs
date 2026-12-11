//! macOS backends: a Quartz event tap to capture, posted Quartz events to inject, `arboard`
//! for the clipboard, `pmset`/`CGSession` to lock.
//!
//! **Not exercised on a real Mac yet**: it is type-checked against the macOS target and its
//! decision logic is unit-tested (`backend::macinput`), but nobody has run the event tap.
//! Treat it as experimental. The process needs *Input Monitoring* and *Accessibility*
//! permission (`aujar-mwb doctor` checks both).
// region:    --- Modules

mod backends;
mod capture;
mod clipboard;
mod desktop;
mod inject;
pub mod permissions;

pub use backends::backends;
pub use capture::TapSource;
pub use desktop::{MacDesktop, MacLocker, virtual_bounds};
pub use inject::QuartzSink;

// endregion: --- Modules
