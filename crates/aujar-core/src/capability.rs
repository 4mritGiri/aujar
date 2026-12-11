//! The capabilities a request can need, which policy can deny.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Capability {
    ReadClipboard,
    WriteClipboard,
    ReadWindows,
    ControlWindows,
    ScreenCapture,
    GlobalHotkeys,
    ExecuteCommand,
    FileSystem,
    /// Capture local keyboard/mouse input and inject input into the local desktop.
    ControlInput,
    /// Listen for and connect to other machines on the network.
    Network,
    /// Keep the computer from sleeping (Awake).
    InhibitSleep,
}

impl Capability {
    pub const ALL: [Capability; 11] = [
        Self::ReadClipboard,
        Self::WriteClipboard,
        Self::ReadWindows,
        Self::ControlWindows,
        Self::ScreenCapture,
        Self::GlobalHotkeys,
        Self::ExecuteCommand,
        Self::FileSystem,
        Self::ControlInput,
        Self::Network,
        Self::InhibitSleep,
    ];

    /// Parse the stable snake_case name produced by [`Capability::as_str`].
    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|capability| capability.as_str() == name)
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ReadClipboard => "read_clipboard",
            Self::WriteClipboard => "write_clipboard",
            Self::ReadWindows => "read_windows",
            Self::ControlWindows => "control_windows",
            Self::ScreenCapture => "screen_capture",
            Self::GlobalHotkeys => "global_hotkeys",
            Self::ExecuteCommand => "execute_command",
            Self::FileSystem => "filesystem",
            Self::ControlInput => "control_input",
            Self::Network => "network",
            Self::InhibitSleep => "inhibit_sleep",
        }
    }
}

impl std::fmt::Display for Capability {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.as_str())
    }
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capability_names_round_trip() {
        for capability in Capability::ALL {
            assert_eq!(Capability::parse(capability.as_str()), Some(capability));
        }

        assert_eq!(Capability::parse("nope"), None);
    }
}

// endregion: --- Tests
