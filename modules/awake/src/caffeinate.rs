//! The macOS inhibitor: the system's own `caffeinate`, watching the daemon (`-w <pid>`), so it
//! ends by itself if the daemon stops for any reason.

use async_trait::async_trait;
use tokio::process::{Child, Command};

use crate::Inhibitor;

/// `caffeinate`'s arguments: no idle sleep (`-i`), and no display sleep (`-d`) when the screen
/// stays on too; `-w` ends it with process `pid`.
pub(crate) fn arguments(screen: bool, pid: u32) -> Vec<String> {
    vec![
        if screen { "-di" } else { "-i" }.to_owned(),
        "-w".to_owned(),
        pid.to_string(),
    ]
}

#[derive(Default)]
pub struct CaffeinateInhibitor {
    /// The running `caffeinate`, and whether it holds the screen too.
    held: Option<(bool, Child)>,
}

#[async_trait]
impl Inhibitor for CaffeinateInhibitor {
    async fn hold(&mut self, screen: bool) -> Result<(), String> {
        if let Some((held_screen, child)) = &mut self.held
            && *held_screen == screen
            && matches!(child.try_wait(), Ok(None))
        {
            return Ok(());
        }

        // The new one before the old one goes, so there is no moment when the Mac may sleep.
        let child = Command::new("caffeinate")
            .args(arguments(screen, std::process::id()))
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .kill_on_drop(true)
            .spawn()
            .map_err(|error| format!("could not start caffeinate ({error})"))?;

        if let Some((_, mut old)) = self.held.replace((screen, child)) {
            let _ = old.kill().await;
        }

        Ok(())
    }

    async fn release(&mut self) {
        if let Some((_, mut child)) = self.held.take() {
            let _ = child.kill().await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_display_is_held_only_when_asked() {
        assert_eq!(arguments(false, 42), ["-i", "-w", "42"]);
        assert_eq!(arguments(true, 42), ["-di", "-w", "42"]);
    }
}
