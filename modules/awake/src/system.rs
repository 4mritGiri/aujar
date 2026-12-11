//! What keeps this computer awake: the desktop portal on Linux, nothing elsewhere yet.

use crate::core::Inhibitor;
#[cfg(target_os = "linux")]
use crate::portal;
#[cfg(not(target_os = "linux"))]
use async_trait::async_trait;

/// Used where nothing can keep the computer awake (other platforms, for now).
#[cfg(not(target_os = "linux"))]
struct Unsupported;

#[cfg(not(target_os = "linux"))]
#[async_trait]
impl Inhibitor for Unsupported {
    async fn hold(&mut self, _screen: bool) -> Result<(), String> {
        Err("keeping the computer awake is not supported on this platform yet".into())
    }

    async fn release(&mut self) {}
}

#[cfg(target_os = "linux")]
pub(crate) fn system_inhibitor() -> Box<dyn Inhibitor> {
    Box::new(portal::PortalInhibitor::default())
}

#[cfg(not(target_os = "linux"))]
pub(crate) fn system_inhibitor() -> Box<dyn Inhibitor> {
    Box::new(Unsupported)
}
