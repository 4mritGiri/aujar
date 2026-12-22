//! Global shortcuts turned into launcher events.
//!
//! On Windows and macOS the daemon owns the keys, so a shortcut changed in Settings is bound
//! again while Aujar runs: the settings file is looked at every couple of seconds, and when the
//! shortcuts in it differ, the old listener is dropped (it lets go of its keys) and a new one
//! binds the new keys. On Linux the desktop owns them (portal, GNOME custom shortcuts).

use aujar_core::Capability;
use aujar_hotkeys::{HotkeyEvent, ShortcutSpec};
use aujar_ipc::Event;
use std::{sync::Arc, time::Duration, time::SystemTime};

use super::shared::{Shared, set_hotkey_status};

/// Whether shortcuts changed in the settings are bound again while the daemon runs.
const REBINDS: bool = cfg!(any(windows, target_os = "macos"));
/// How often the settings file is checked for changed shortcuts.
const RECHECK: Duration = Duration::from_secs(2);
/// Time for the old listener to notice it was dropped and let go of its keys (it looks every
/// 300 ms on Windows, 500 ms on macOS).
const RELEASE: Duration = Duration::from_millis(700);

fn settings_stamp() -> Option<SystemTime> {
    std::fs::metadata(aujar_config::Settings::path())
        .and_then(|meta| meta.modified())
        .ok()
}

fn current_specs() -> Vec<ShortcutSpec> {
    crate::shortcuts::specs(&aujar_config::Settings::load_or_default())
}

/// Bind the global shortcuts (launcher, Aujar Snip, Text Extractor, Screen Ruler, ...) and turn
/// presses into launcher events.
pub(crate) fn start_hotkeys(shared: Arc<Shared>) {
    if shared.denied.contains(&Capability::GlobalHotkeys) {
        tracing::info!("global hotkeys are disabled by policy");
        set_hotkey_status(&shared, "disabled by policy (global_hotkeys)".to_owned());

        return;
    }

    let mut specs = current_specs();
    let mut events = aujar_hotkeys::start(specs.clone());

    tokio::spawn(async move {
        let mut status = crate::shortcuts::Status::default();
        let mut stamp = settings_stamp();
        let mut recheck = tokio::time::interval(RECHECK);
        // False once the listener has ended (nothing could be bound), until it is restarted.
        let mut listening = true;

        recheck.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);

        loop {
            tokio::select! {
                event = events.recv(), if listening => {
                    let Some(event) = event else {
                        // The listener ended (no keys at all); only a settings change restarts it.
                        if !REBINDS {
                            break;
                        }

                        listening = false;
                        continue;
                    };

                    if status.record(&event) {
                        set_hotkey_status(&shared, status.text());
                    }

                    handle(&shared, event);
                }
                _ = recheck.tick(), if REBINDS => {
                    let now = settings_stamp();

                    if now == stamp {
                        continue;
                    }

                    stamp = now;

                    let changed = current_specs();

                    if changed == specs {
                        continue;
                    }

                    tracing::info!("shortcuts changed in the settings; binding them again");
                    // Dropping the receiver tells the listener to let go of its keys.
                    drop(std::mem::replace(&mut events, tokio::sync::mpsc::unbounded_channel().1));
                    tokio::time::sleep(RELEASE).await;

                    status = crate::shortcuts::Status::default();
                    set_hotkey_status(&shared, status.text());
                    events = aujar_hotkeys::start(changed.clone());
                    specs = changed;
                    listening = true;
                }
            }
        }
    });
}

fn handle(shared: &Shared, event: HotkeyEvent) {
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
