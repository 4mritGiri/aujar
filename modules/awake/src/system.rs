//! What keeps this computer awake: the desktop portal on Linux, `SetThreadExecutionState` on
//! Windows, `caffeinate` on macOS.

use crate::core::Inhibitor;

#[cfg(target_os = "linux")]
pub(crate) fn system_inhibitor() -> Box<dyn Inhibitor> {
    Box::new(crate::portal::PortalInhibitor::default())
}

#[cfg(windows)]
pub(crate) fn system_inhibitor() -> Box<dyn Inhibitor> {
    Box::new(crate::windows_power::WindowsInhibitor::default())
}

#[cfg(target_os = "macos")]
pub(crate) fn system_inhibitor() -> Box<dyn Inhibitor> {
    Box::new(crate::caffeinate::CaffeinateInhibitor::default())
}

/// Used where nothing can keep the computer awake (the BSDs, for now).
#[cfg(not(any(target_os = "linux", windows, target_os = "macos")))]
pub(crate) fn system_inhibitor() -> Box<dyn Inhibitor> {
    struct Unsupported;

    #[async_trait::async_trait]
    impl Inhibitor for Unsupported {
        async fn hold(&mut self, _screen: bool) -> Result<(), String> {
            Err("keeping the computer awake is not supported on this platform".into())
        }

        async fn release(&mut self) {}
    }

    Box::new(Unsupported)
}
