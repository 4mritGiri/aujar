//! The clipboard watcher: feeds the clipboard history from a background thread where the
//! desktop allows it (X11, wlroots and KDE Wayland, Windows, macOS; GNOME Wayland goes through
//! the Aujar Shell extension instead).

use std::{
    fs,
    process::Command,
    sync::atomic::Ordering,
    time::{Duration, SystemTime},
};

use aujar_config::Settings;

use super::message::UiMessage;
use crate::view::{LAUNCHER_ALIVE, debug};

/// Whether polling the clipboard from the background is safe in this session.
///
/// X11 (`xclip`) is. On Wayland, `wl-paste` needs the compositor's data-control protocol. GNOME's
/// compositor (Mutter) does not offer it, so `wl-paste` falls back to mapping a tiny window just to
/// get focus and read the clipboard. Polling that every 1.5 s is what made the whole screen flash,
/// an "Unknown app" appear and vanish in the dash, typed characters go missing and right-click
/// menus close at once. It never fails either, so the "give up after 10 failures" logic below
/// cannot save us. Skip the watcher there; `open_launcher` still captures the clipboard each
/// time the launcher opens.
pub fn background_clipboard_is_safe(
    wayland: bool,
    current_desktop: Option<&str>,
    session_desktop: Option<&str>,
) -> bool {
    if !wayland {
        return true;
    }

    let is_gnome = |value: Option<&str>| {
        value.is_some_and(|value| value.to_ascii_lowercase().contains("gnome"))
    };

    !(is_gnome(current_desktop) || is_gnome(session_desktop))
}

/// Polls the system clipboard for the history (X11 via `xclip`, Wayland via `wl-paste`).
/// GNOME's Wayland session does not allow background clipboard reads, so there the watcher
/// does not run at all and history only gets what is on the clipboard when the launcher opens.
pub fn spawn_clipboard_watcher(tx: async_channel::Sender<UiMessage>) {
    // Windows and macOS: the system's own clipboard, through its change counter.
    if !cfg!(target_os = "linux") {
        spawn_system_watcher(tx);
        return;
    }

    let wayland = std::env::var_os("WAYLAND_DISPLAY").is_some();
    let current_desktop = std::env::var("XDG_CURRENT_DESKTOP").ok();
    let session_desktop = std::env::var("XDG_SESSION_DESKTOP").ok();

    if !background_clipboard_is_safe(
        wayland,
        current_desktop.as_deref(),
        session_desktop.as_deref(),
    ) {
        // The shell can: the Aujar GNOME Shell extension reports each copy.
        debug("clipboard: GNOME Wayland, following copies through the Aujar Shell extension");
        super::shell_clipboard::spawn(tx);
        return;
    }

    std::thread::spawn(move || {
        let (program, args): (&str, &[&str]) = if wayland {
            ("wl-paste", &["--no-newline", "--type", "text"])
        } else {
            ("xclip", &["-selection", "clipboard", "-o"])
        };

        let mut enabled = false;
        let mut settings_stamp: Option<SystemTime> = None;
        let mut failures = 0u32;
        let mut ticks = 0u32;
        let mut last = String::new();

        loop {
            std::thread::sleep(Duration::from_millis(1500));

            // The setting can change while we run; look at the file every few seconds, and
            // only parse it when it actually changed.
            if ticks % 4 == 0 {
                let stamp = fs::metadata(Settings::path())
                    .and_then(|meta| meta.modified())
                    .ok();

                if stamp != settings_stamp || ticks == 0 {
                    settings_stamp = stamp;
                    enabled = Settings::load_or_default().plugins.clipboard;
                }
            }

            ticks = ticks.wrapping_add(1);

            // Never poll while the launcher is open: `wl-paste` can take focus for a moment on
            // GNOME/Wayland, which closed the launcher. (open_launcher captures the clipboard
            // itself.)
            if !enabled || LAUNCHER_ALIVE.load(Ordering::SeqCst) {
                continue;
            }

            match Command::new(program).args(args).output() {
                Ok(output) if output.status.success() => {
                    failures = 0;

                    // Skip huge copies (a file's contents, an image as text): not history material.
                    if output.stdout.len() <= 64 * 1024 {
                        if let Ok(text) = String::from_utf8(output.stdout) {
                            if text != last {
                                last = text.clone();

                                if tx.send_blocking(UiMessage::Clipboard(text)).is_err() {
                                    return;
                                }
                            }
                        }
                    }
                }
                // An empty clipboard is an error exit for wl-paste, not a broken tool.
                Ok(output)
                    if String::from_utf8_lossy(&output.stderr).contains("Nothing is copied") => {}
                _ => {
                    failures += 1;

                    if failures >= 10 {
                        return;
                    }
                }
            }
        }
    });
}

/// Windows and macOS: look at the clipboard's change counter often (it costs nothing) and read
/// the text only when it moved. Copies a password manager marks as secret are skipped.
fn spawn_system_watcher(tx: async_channel::Sender<UiMessage>) {
    use aujar_clipboard::system::{SystemClip, change_count, read};

    if change_count().is_none() {
        return;
    }

    std::thread::spawn(move || {
        // What is on the clipboard at start was copied before; the launcher's first open is
        // not the moment to record it.
        let mut seen = change_count();
        let mut enabled = false;
        let mut settings_stamp: Option<SystemTime> = None;
        let mut ticks = 0u32;

        loop {
            std::thread::sleep(Duration::from_millis(700));

            if ticks % 8 == 0 {
                let stamp = fs::metadata(Settings::path())
                    .and_then(|meta| meta.modified())
                    .ok();

                if stamp != settings_stamp || ticks == 0 {
                    settings_stamp = stamp;
                    enabled = Settings::load_or_default().plugins.clipboard;
                }
            }

            ticks = ticks.wrapping_add(1);

            let count = change_count();

            if count == seen {
                continue;
            }

            seen = count;

            if !enabled {
                continue;
            }

            match read() {
                // Huge copies (a file's contents) are not history material.
                SystemClip::Text(text) if !text.trim().is_empty() && text.len() <= 64 * 1024 => {
                    if tx.send_blocking(UiMessage::Clipboard(text)).is_err() {
                        return;
                    }
                }
                SystemClip::Secret => debug("clipboard: a copy marked secret was skipped"),
                _ => {}
            }
        }
    });
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn background_clipboard_is_off_on_gnome_wayland_only() {
        // X11 is always fine, whatever the desktop.
        assert!(background_clipboard_is_safe(false, Some("GNOME"), None));
        assert!(background_clipboard_is_safe(false, None, None));

        // GNOME on Wayland (Ubuntu says "ubuntu:GNOME") must not be polled.
        assert!(!background_clipboard_is_safe(true, Some("GNOME"), None));
        assert!(!background_clipboard_is_safe(
            true,
            Some("ubuntu:GNOME"),
            None
        ));
        assert!(!background_clipboard_is_safe(true, None, Some("gnome")));

        // wlroots and KDE support data-control, so the watcher works there.
        assert!(background_clipboard_is_safe(
            true,
            Some("KDE"),
            Some("plasma")
        ));
        assert!(background_clipboard_is_safe(true, Some("sway"), None));
        assert!(background_clipboard_is_safe(true, None, None));
    }
}

// endregion: --- Tests
