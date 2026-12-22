//! The Windows inhibitor: `SetThreadExecutionState` on a thread of its own.
//!
//! Windows ties the request to the thread that made it and drops it when the thread ends, so
//! the thread stays alive for as long as the daemon runs, and a crashed daemon can never leave
//! the computer unable to sleep.

// Win32 power FFI. Every `unsafe` block carries a `SAFETY:` comment.
#![allow(unsafe_code)]

use async_trait::async_trait;
use std::sync::mpsc::{Sender, channel};
use windows_sys::Win32::System::Power::{
    ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED, SetThreadExecutionState,
};

use crate::Inhibitor;

/// The flags for `screen`: the system always, the display too when asked. `ES_CONTINUOUS`
/// keeps them until they are changed; on its own it clears them.
pub(crate) fn flags(hold: Option<bool>) -> u32 {
    match hold {
        Some(true) => ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED,
        Some(false) => ES_CONTINUOUS | ES_SYSTEM_REQUIRED,
        None => ES_CONTINUOUS,
    }
}

pub struct WindowsInhibitor {
    /// `Some(screen)` to hold, `None` to release; the thread answers whether Windows agreed.
    requests: Sender<(Option<bool>, Sender<bool>)>,
}

impl Default for WindowsInhibitor {
    fn default() -> Self {
        let (requests, received) = channel::<(Option<bool>, Sender<bool>)>();

        let _ = std::thread::Builder::new()
            .name("aujar-awake".into())
            .spawn(move || {
                while let Ok((hold, reply)) = received.recv() {
                    // SAFETY: a documented call taking only flags; it affects this thread.
                    let previous = unsafe { SetThreadExecutionState(flags(hold)) };

                    let _ = reply.send(previous != 0);
                }

                // The daemon is going away: let the computer sleep.
                // SAFETY: as above.
                unsafe { SetThreadExecutionState(ES_CONTINUOUS) };
            });

        Self { requests }
    }
}

impl WindowsInhibitor {
    async fn ask(&self, hold: Option<bool>) -> bool {
        let (reply, answer) = channel();

        if self.requests.send((hold, reply)).is_err() {
            return false;
        }

        tokio::task::spawn_blocking(move || answer.recv().unwrap_or(false))
            .await
            .unwrap_or(false)
    }
}

#[async_trait]
impl Inhibitor for WindowsInhibitor {
    async fn hold(&mut self, screen: bool) -> Result<(), String> {
        if self.ask(Some(screen)).await {
            Ok(())
        } else {
            Err("Windows refused to keep the computer awake".into())
        }
    }

    async fn release(&mut self) {
        self.ask(None).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_display_is_held_only_when_asked() {
        assert_ne!(flags(Some(true)) & ES_DISPLAY_REQUIRED, 0);
        assert_eq!(flags(Some(false)) & ES_DISPLAY_REQUIRED, 0);
        assert_ne!(flags(Some(false)) & ES_SYSTEM_REQUIRED, 0);
        assert_eq!(flags(None), ES_CONTINUOUS);
    }
}
