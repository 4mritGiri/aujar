//! The "Activation shortcut" rows of Color Picker and Text Extractor. On GNOME the keys become
//! custom shortcuts (`aujar … shortcut-install`); on Windows and macOS the daemon binds them
//! itself, so the button only checks that it did.

use aujar_ipc::{Request, Response};
use std::time::Duration;

use super::SettingsView;
use gpui::Context;

/// Whether this desktop gets the keys from `aujar … shortcut-install` (GNOME custom
/// shortcuts) rather than from the daemon.
pub(super) const INSTALLS_KEYS: bool = cfg!(target_os = "linux");

/// The button on the shortcut row.
pub(super) const BUTTON: &str = if INSTALLS_KEYS {
    "Assign shortcut"
} else {
    "Check shortcut"
};

/// The row's description.
pub(super) fn hint(command: &str) -> String {
    if INSTALLS_KEYS {
        format!("Uses GNOME custom shortcuts; on other desktops bind `aujar {command}` yourself")
    } else if cfg!(target_os = "macos") {
        "Aujar listens for it while it runs (needs Accessibility in System Settings)".to_owned()
    } else {
        "Aujar listens for it while it runs".to_owned()
    }
}

/// What the daemon says about shortcut `id` (`color-picker`, `text-extractor`), as a line for
/// the status bar.
pub(super) fn describe(status: &str, id: &str, keys: &str) -> String {
    let pretty = keys.replace('+', " + ");
    let prefix = format!("{id} = ");
    let failed = format!("{id}: ");

    for part in status.split(" | ") {
        let list = part
            .strip_prefix("bound: ")
            .map(|list| (true, list))
            .or_else(|| part.strip_prefix("failed: ").map(|list| (false, list)));

        match list {
            Some((true, list)) if list.split(", ").any(|entry| entry.starts_with(&prefix)) => {
                return format!("{pretty} is ready");
            }
            Some((false, list)) => {
                if let Some(reason) = list
                    .split("; ")
                    .find_map(|entry| entry.strip_prefix(&failed))
                {
                    return format!(
                        "{pretty} could not be used: {reason}. Another program may own it"
                    );
                }
            }
            _ => {}
        }

        if let Some(reason) = part.strip_prefix("unavailable: ") {
            return format!("Shortcuts are not available yet: {reason}");
        }
    }

    if status.starts_with("disabled") {
        return format!("Global shortcuts are turned off: {status}");
    }

    format!(
        "{pretty} is not bound yet; restart Aujar to pick it up ({})",
        aujar_ipc::RESTART_DAEMON
    )
}

/// Ask the daemon what it bound. Blocking: run it off the UI thread.
fn hotkey_status() -> Result<String, String> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| error.to_string())?;

    runtime.block_on(async {
        let answer = tokio::time::timeout(
            Duration::from_secs(2),
            aujar_ipc::send(crate::bridge::socket_path(), Request::Status),
        )
        .await;

        match answer {
            Err(_) => Err("The Aujar daemon did not answer.".to_owned()),
            Ok(Err(_)) => Err(format!(
                "The Aujar daemon is not running: {}.",
                aujar_ipc::START_DAEMON
            )),
            Ok(Ok(Response::Status(status))) => Ok(status.hotkeys),
            Ok(Ok(Response::Error(message))) => Err(message),
            Ok(Ok(_)) => Err("The daemon sent an unexpected answer.".to_owned()),
        }
    })
}

impl SettingsView {
    /// Windows and macOS: show whether the daemon bound shortcut `id` with `keys`.
    pub(super) fn check_shortcut(
        &mut self,
        id: &'static str,
        keys: String,
        cx: &mut Context<Self>,
    ) {
        cx.spawn(async move |this, cx| {
            let status = cx
                .background_executor()
                .spawn(async { hotkey_status() })
                .await;
            let line = match status {
                Ok(status) => describe(&status, id, &keys),
                Err(error) => error,
            };

            let _ = this.update(cx, |this, cx| {
                this.status = Some(line);
                cx.notify();
            });
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::describe;

    #[test]
    fn a_bound_key_is_ready() {
        let status = "bound: toggle-launcher = CTRL+ALT+space, color-picker = SUPER+SHIFT+C";

        assert_eq!(
            describe(status, "color-picker", "SUPER+SHIFT+C"),
            "SUPER + SHIFT + C is ready"
        );
    }

    #[test]
    fn a_failed_key_says_why() {
        let status =
            "bound: toggle-launcher = CTRL+ALT+space | failed: text-extractor: already registered";
        let line = describe(status, "text-extractor", "SUPER+SHIFT+T");

        assert!(line.contains("already registered"), "{line}");
    }

    #[test]
    fn a_missing_key_asks_for_a_restart() {
        let line = describe(
            "bound: toggle-launcher = ALT+space",
            "color-picker",
            "CTRL+SHIFT+C",
        );

        assert!(line.contains("not bound yet"), "{line}");
    }
}
