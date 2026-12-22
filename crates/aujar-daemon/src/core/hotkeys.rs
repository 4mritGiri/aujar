//! Global shortcuts turned into launcher events.

use aujar_core::Capability;
use aujar_hotkeys::HotkeyEvent;
use aujar_ipc::Event;
use std::sync::Arc;

use super::shared::{Shared, set_hotkey_status};

/// Bind the global shortcuts (launcher, Aujar Snip, Text Extractor) and turn presses into
/// launcher events.
pub(crate) fn start_hotkeys(shared: Arc<Shared>) {
    if shared.denied.contains(&Capability::GlobalHotkeys) {
        tracing::info!("global hotkeys are disabled by policy");
        set_hotkey_status(&shared, "disabled by policy (global_hotkeys)".to_owned());

        return;
    }

    let settings = aujar_config::Settings::load_or_default();
    let mut events = aujar_hotkeys::start(crate::shortcuts::specs(&settings));

    tokio::spawn(async move {
        let mut status = crate::shortcuts::Status::default();

        while let Some(event) = events.recv().await {
            if status.record(&event) {
                set_hotkey_status(&shared, status.text());
            }

            match event {
                HotkeyEvent::Bound { id, trigger } => {
                    tracing::info!(%id, %trigger, "global shortcut bound");
                }
                HotkeyEvent::Activated(id) => match crate::shortcuts::command(&id) {
                    Some(command) => {
                        let subscribers = shared.events.send(Event::Launcher(command)).unwrap_or(0);

                        tracing::info!(%id, subscribers, "global shortcut pressed");
                    }
                    None => tracing::debug!(%id, "unknown global shortcut activated"),
                },
                HotkeyEvent::Failed { id, reason } => {
                    tracing::warn!(%id, %reason, "global shortcut not bound");
                }
                HotkeyEvent::Unavailable(reason) => {
                    tracing::warn!(
                        %reason,
                        "global shortcuts unavailable; bind `aujar launcher toggle` in your desktop settings instead"
                    );
                }
            }
        }
    });
}
