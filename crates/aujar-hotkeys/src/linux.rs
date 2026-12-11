//! Linux: the `org.freedesktop.portal.GlobalShortcuts` portal, on a thread with its own tokio
//! runtime.

use crate::shortcut::{APP_ID, HotkeyEvent, ShortcutSpec};
use crate::start::parse_all;
use anyhow::{Context, Result};
use ashpd::{
    AppID,
    desktop::global_shortcuts::{BindShortcutsOptions, GlobalShortcuts, NewShortcut},
};
use futures_util::StreamExt;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

/// Start listening for the given shortcuts on a background thread.
pub fn start(specs: Vec<ShortcutSpec>) -> UnboundedReceiver<HotkeyEvent> {
    {
        let (tx, rx) = unbounded_channel();
        let thread_tx = tx.clone();

        let spawned = std::thread::Builder::new()
            .name("aujar-hotkeys".into())
            .spawn(move || {
                let runtime = match tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                {
                    Ok(runtime) => runtime,
                    Err(error) => {
                        let _ = thread_tx.send(HotkeyEvent::Unavailable(error.to_string()));
                        return;
                    }
                };

                if let Err(error) = runtime.block_on(listen(&specs, &thread_tx)) {
                    let _ = thread_tx.send(HotkeyEvent::Unavailable(format!("{error:#}")));
                }
            });

        if let Err(error) = spawned {
            let _ = tx.send(HotkeyEvent::Unavailable(error.to_string()));
        }

        rx
    }
}

async fn listen(specs: &[ShortcutSpec], tx: &UnboundedSender<HotkeyEvent>) -> Result<()> {
    // Host (non-Flatpak) apps have no app id unless they register one. Best effort:
    // some portal backends refuse shortcuts for unidentified apps.
    match AppID::try_from(APP_ID) {
        Ok(app_id) => {
            if let Err(error) = ashpd::register_host_app(app_id).await {
                tracing::warn!(%error, "could not register the app id with the portal");
            }
        }
        Err(error) => tracing::warn!(%error, "invalid portal app id"),
    }

    let portal = GlobalShortcuts::new()
        .await
        .context("the GlobalShortcuts portal is not available on this desktop")?;

    let session = portal
        .create_session(Default::default())
        .await
        .context("failed to create a global shortcuts session")?;

    let shortcuts: Vec<NewShortcut> = parse_all(specs.to_vec(), tx)
        .iter()
        .map(|(spec, trigger)| {
            NewShortcut::new(spec.id.as_str(), spec.description.as_str())
                .preferred_trigger(trigger.xdg().as_str())
        })
        .collect();

    let bound = portal
        .bind_shortcuts(&session, &shortcuts, None, BindShortcutsOptions::default())
        .await
        .context("failed to bind global shortcuts")?
        .response()
        .context("the desktop did not accept the shortcuts")?;

    if bound.shortcuts().is_empty() {
        anyhow::bail!(
            "the desktop did not bind any shortcut (was the dialog dismissed, or is the key already taken?)"
        );
    }

    for shortcut in bound.shortcuts() {
        let _ = tx.send(HotkeyEvent::Bound {
            id: shortcut.id().to_string(),
            trigger: shortcut.trigger_description().to_string(),
        });
    }

    let mut activated = portal
        .receive_activated()
        .await
        .context("failed to subscribe to shortcut activations")?;

    while let Some(event) = activated.next().await {
        if tx
            .send(HotkeyEvent::Activated(event.shortcut_id().to_owned()))
            .is_err()
        {
            break;
        }
    }

    // Keep the session alive for as long as we listen.
    drop(session);

    Ok(())
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_id_is_a_valid_portal_app_id() {
        assert!(AppID::try_from(APP_ID).is_ok());
    }
}

// endregion: --- Tests
