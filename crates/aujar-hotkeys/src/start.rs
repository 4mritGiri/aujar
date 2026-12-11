//! Starting the listener on Windows and macOS (each in its own module), the answer on
//! platforms without native hotkeys, and checking the triggers before anything is bound.

#[cfg(target_os = "macos")]
use crate::macos;
use crate::shortcut::{HotkeyEvent, ShortcutSpec};
use crate::trigger::Trigger;
#[cfg(windows)]
use crate::windows;
#[cfg(any(target_os = "linux", windows, target_os = "macos"))]
use tokio::sync::mpsc::UnboundedSender;
#[cfg(not(target_os = "linux"))]
use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};

/// Start listening for the given shortcuts on a background thread.
#[cfg(any(windows, target_os = "macos"))]
pub fn start(specs: Vec<ShortcutSpec>) -> UnboundedReceiver<HotkeyEvent> {
    let (tx, rx) = unbounded_channel();
    let parsed = parse_all(specs, &tx);

    #[cfg(windows)]
    windows::start(parsed, tx);
    #[cfg(target_os = "macos")]
    macos::start(parsed, tx);

    rx
}

/// Start listening for the given shortcuts on a background thread.
#[cfg(not(any(target_os = "linux", windows, target_os = "macos")))]
pub fn start(_specs: Vec<ShortcutSpec>) -> UnboundedReceiver<HotkeyEvent> {
    let (tx, rx) = unbounded_channel();
    let _ = tx.send(HotkeyEvent::Unavailable(
        "native global hotkeys are not implemented for this platform yet".to_owned(),
    ));
    rx
}

/// The specs whose triggers parse; the others are reported as [`HotkeyEvent::Failed`].
#[cfg(any(target_os = "linux", windows, target_os = "macos"))]
pub(crate) fn parse_all(
    specs: Vec<ShortcutSpec>,
    tx: &UnboundedSender<HotkeyEvent>,
) -> Vec<(ShortcutSpec, Trigger)> {
    specs
        .into_iter()
        .filter_map(|spec| match spec.trigger.parse::<Trigger>() {
            Ok(trigger) => Some((spec, trigger)),
            Err(reason) => {
                let _ = tx.send(HotkeyEvent::Failed {
                    id: spec.id,
                    reason,
                });
                None
            }
        })
        .collect()
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::sync::mpsc::unbounded_channel;

    #[test]
    fn invalid_triggers_are_reported_per_shortcut() {
        let (tx, mut rx) = unbounded_channel();
        let parsed = parse_all(
            vec![
                ShortcutSpec {
                    id: "good".into(),
                    description: String::new(),
                    trigger: "CTRL+ALT+space".into(),
                },
                ShortcutSpec {
                    id: "bad".into(),
                    description: String::new(),
                    trigger: "S".into(),
                },
            ],
            &tx,
        );

        assert_eq!(parsed.len(), 1);
        assert!(matches!(rx.try_recv(), Ok(HotkeyEvent::Failed { id, .. }) if id == "bad"));
    }
}

// endregion: --- Tests
