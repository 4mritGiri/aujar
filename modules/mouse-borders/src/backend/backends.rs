//! The set of backends for this operating system.

#[cfg(all(target_os = "linux", feature = "linux-backend"))]
use super::linux;
#[cfg(target_os = "macos")]
use super::macos;
#[cfg(not(any(
    all(target_os = "linux", feature = "linux-backend"),
    windows,
    target_os = "macos"
)))]
use super::unavailable;
#[cfg(windows)]
use super::windows;
use super::{Clipboard, Desktop, EdgeWatcher, InputSink, InputSource, ScreenLocker};

/// The best backends this operating system supports: evdev/uinput/X11 on Linux, hooks and
/// `SendInput` on Windows, an event tap and Quartz events on macOS. Anywhere else the pieces
/// are stand-ins that report why nothing works.
pub fn platform_backends(config: &crate::config::EngineConfig) -> Backends {
    #[cfg(all(target_os = "linux", feature = "linux-backend"))]
    {
        linux::backends(config)
    }

    #[cfg(windows)]
    {
        windows::backends(config)
    }

    #[cfg(target_os = "macos")]
    {
        macos::backends(config)
    }

    #[cfg(not(any(
        all(target_os = "linux", feature = "linux-backend"),
        windows,
        target_os = "macos"
    )))]
    {
        let _ = config;
        let reason = "this operating system (or build) has no Mouse Borders backend";

        Backends {
            edges: None,
            source: Box::new(unavailable::UnavailableSource::new(reason)),
            sink: Box::new(unavailable::UnavailableSink::new(reason)),
            desktop: Box::new(unavailable::UnavailableDesktop::new(reason)),
            clipboard: None,
            locker: Box::new(unavailable::UnavailableLocker::new(reason)),
            notes: vec![reason.to_owned()],
        }
    }
}

/// Everything the engine needs from the desktop.
pub struct Backends {
    /// `None` where the pointer position can be read (or there is no way to watch the edges).
    pub edges: Option<Box<dyn EdgeWatcher>>,
    pub source: Box<dyn InputSource>,
    pub sink: Box<dyn InputSink>,
    pub desktop: Box<dyn Desktop>,
    /// `None` when clipboard sharing is unavailable or switched off.
    pub clipboard: Option<Box<dyn Clipboard>>,
    pub locker: Box<dyn ScreenLocker>,
    /// Things worth telling the user at startup (a backend that fell back or is unavailable).
    pub notes: Vec<String>,
}
