//! The clipboard on GNOME Wayland, through the Aujar GNOME Shell extension.
//!
//! GNOME lets no other program watch the clipboard, but the shell sees every copy. The
//! extension keeps the last few copies and answers `dev.aujar.Clipboard.Wait(serial)` with
//! those after `serial`, waiting up to half a minute for one when there is none. One D-Bus
//! call per copy (or per half minute when nothing is copied): no polling, no focus tricks.
//!
//! The extension answers only to `aujar-ui` (it checks the caller's program), skips copies a
//! password manager marks as secret, and hands pictures over as files in the runtime folder.

use std::{sync::atomic::Ordering, time::Duration};

use aujar_config::Settings;
use serde::Deserialize;

use super::message::UiMessage;
use crate::view::{LAUNCHER_ALIVE, debug};

/// Whether the Aujar Shell extension is answering: then it reports every copy, and the launcher
/// must not read the clipboard itself when it opens. On GNOME Wayland that read happens before
/// the launcher has focus, so it gets a stale clipboard and moved an old entry back to the top.
pub static LIVE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

const BUS_NAME: &str = "dev.aujar.Windows";
const OBJECT_PATH: &str = "/dev/aujar/Clipboard";
const INTERFACE: &str = "dev.aujar.Clipboard";

/// What `Wait` answers.
#[derive(Debug, Default, PartialEq, Eq, Deserialize)]
pub struct Batch {
    /// The newest copy's number: ask for what comes after it next time.
    pub serial: u32,
    #[serde(default)]
    pub entries: Vec<ShellCopy>,
}

/// One copy the shell saw.
#[derive(Debug, PartialEq, Eq, Deserialize)]
pub struct ShellCopy {
    #[serde(default)]
    pub text: Option<String>,
    /// A picture, saved by the extension in `$XDG_RUNTIME_DIR/aujar-clipboard/`.
    #[serde(default)]
    pub image: Option<String>,
    /// The desktop id of the application it was copied in.
    #[serde(default)]
    pub app: Option<String>,
}

/// Read what `Wait` answers: the batch as JSON.
pub fn parse_batch(json: &str) -> Option<Batch> {
    serde_json::from_str(json.trim()).ok()
}

/// Whether a picture path from the extension is one it may hand over: a file directly in its
/// runtime folder (anything else is ignored, never read or deleted).
pub fn is_handed_over(path: &std::path::Path) -> bool {
    let folder = aujar_config::platform::runtime_dir().join("aujar-clipboard");

    path.parent() == Some(folder.as_path())
        && path
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| !name.starts_with('.') && !name.contains('/'))
}

/// Ask the extension for the copies after `serial`. Called from this process, not through
/// `busctl`: the extension checks that the caller's program is `aujar-ui`, and a `busctl`
/// child was always refused, so no copy ever arrived this way.
#[cfg(target_os = "linux")]
fn wait(connection: &mut Option<zbus::Connection>, serial: u32) -> Result<Batch, String> {
    async_io::block_on(async {
        let bus = match connection {
            Some(bus) => bus.clone(),
            None => {
                let bus = zbus::connection::Builder::session()
                    .map_err(|error| format!("no session bus: {error}"))?
                    .method_timeout(Duration::from_secs(45))
                    .build()
                    .await
                    .map_err(|error| format!("no session bus: {error}"))?;

                connection.insert(bus).clone()
            }
        };

        let reply = bus
            .call_method(
                Some(BUS_NAME),
                OBJECT_PATH,
                Some(INTERFACE),
                "Wait",
                &(serial,),
            )
            .await
            .map_err(|error| error.to_string())?;
        let batch: String = reply.body().deserialize().map_err(|error| {
            format!("unexpected answer from the Aujar Shell extension: {error}")
        })?;

        parse_batch(&batch)
            .ok_or_else(|| "unexpected answer from the Aujar Shell extension".to_owned())
    })
}

#[cfg(not(target_os = "linux"))]
fn wait(_connection: &mut Option<()>, _serial: u32) -> Result<Batch, String> {
    Err("only GNOME Shell has the Aujar extension".to_owned())
}

/// Follow the shell's copies until the UI goes away.
pub fn spawn(tx: async_channel::Sender<UiMessage>) {
    std::thread::spawn(move || {
        // 0 asks only for the current number, so copies from before the UI started (already
        // in a remembered history) are not taken again. After that the number is kept, also
        // across a shell or extension restart (the screen lock restarts extensions): the
        // extension then answers with every copy it has, so none made meanwhile are lost.
        let mut serial = 0;
        let mut warned = false;
        let mut failures = 0u32;
        let mut connection = None;

        loop {
            if !Settings::load_or_default().plugins.clipboard {
                std::thread::sleep(Duration::from_secs(5));
                continue;
            }

            match wait(&mut connection, serial) {
                Ok(batch) => {
                    warned = false;
                    failures = 0;
                    LIVE.store(true, Ordering::Relaxed);

                    let first_answer = serial == 0;

                    serial = batch.serial;

                    if first_answer {
                        continue;
                    }

                    for copy in batch.entries {
                        let image = copy
                            .image
                            .map(std::path::PathBuf::from)
                            .filter(|path| is_handed_over(path));
                        let message = UiMessage::ShellClip {
                            text: copy.text,
                            image,
                            app: copy.app,
                        };

                        if tx.send_blocking(message).is_err() {
                            return;
                        }
                    }
                }
                Err(error) => {
                    LIVE.store(false, Ordering::Relaxed);

                    if !warned {
                        debug(&format!(
                            "clipboard: the Aujar Shell extension does not answer ({error}); \
                             run `aujar gnome-extension install` and log in again"
                        ));
                        warned = true;
                    }

                    // The shell restarting the extension (the screen lock does): look again
                    // soon. Not installed: now and then. The serial is kept (see above).
                    failures = failures.saturating_add(1);
                    std::thread::sleep(Duration::from_secs(if failures <= 5 { 2 } else { 15 }));
                }
            }

            // Not needed for correctness; keeps a busy launcher snappy.
            if LAUNCHER_ALIVE.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_millis(50));
            }
        }
    });
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn batches_are_read_from_the_extensions_answer() {
        let json = r#"{"serial":7,"entries":[{"text":"hi","app":"org.gnome.TextEditor.desktop"},{"image":"/run/user/1000/aujar-clipboard/7.png"}]}"#;
        let batch = parse_batch(json).expect("batch");

        assert_eq!(batch.serial, 7);
        assert_eq!(batch.entries.len(), 2);
        assert_eq!(batch.entries[0].text.as_deref(), Some("hi"));
        assert_eq!(
            batch.entries[0].app.as_deref(),
            Some("org.gnome.TextEditor.desktop")
        );
        assert!(batch.entries[1].text.is_none());

        // Only the number, at the start.
        assert_eq!(
            parse_batch(r#"{"serial":3}"#),
            Some(Batch {
                serial: 3,
                entries: Vec::new()
            })
        );

        assert_eq!(parse_batch("not json"), None);
    }

    #[test]
    fn only_pictures_in_the_extensions_folder_are_taken() {
        let folder = aujar_config::platform::runtime_dir().join("aujar-clipboard");

        assert!(is_handed_over(&folder.join("7.png")));
        assert!(!is_handed_over(&folder.join(".hidden.png")));
        assert!(!is_handed_over(&folder.join("sub").join("7.png")));
        assert!(!is_handed_over(std::path::Path::new("/home/me/secret.png")));
    }
}

// endregion: --- Tests
