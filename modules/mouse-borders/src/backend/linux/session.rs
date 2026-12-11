//! The kind of graphical session this process runs in.

/// Which kind of graphical session this process runs in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Session {
    X11,
    Wayland,
    /// No desktop session (a system service).
    Headless,
}

impl Session {
    pub fn detect() -> Self {
        let var = |name: &str| std::env::var(name).unwrap_or_default().to_lowercase();
        let session_type = var("XDG_SESSION_TYPE");

        match session_type.as_str() {
            "x11" => Self::X11,
            "wayland" => Self::Wayland,
            _ if std::env::var_os("WAYLAND_DISPLAY").is_some() => Self::Wayland,
            _ if std::env::var_os("DISPLAY").is_some() => Self::X11,
            _ => Self::Headless,
        }
    }
}
