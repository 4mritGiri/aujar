//! The clipboard on GNOME Wayland, through the Aujar GNOME Shell extension.
//!
//! GNOME lets no other program watch the clipboard, but the shell sees every copy. The
//! extension keeps the last few copies and answers `dev.aujar.Clipboard.Wait(serial)` with
//! those after `serial`, waiting up to half a minute for one when there is none. One `busctl`
//! call per copy (or per half minute when nothing is copied): no polling, no focus tricks.
//!
//! The extension answers only to `aujar-ui` (it checks the caller's program), skips copies a
//! password manager marks as secret, and hands pictures over as files in the runtime folder.

use std::{process::Command, sync::atomic::Ordering, time::Duration};

use aujar_config::Settings;
use serde::Deserialize;

use super::message::UiMessage;
use crate::view::{LAUNCHER_ALIVE, debug};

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

/// Read `busctl --json=short` output: `{"type":"s","data":["<the batch as JSON>"]}`.
pub fn parse_reply(output: &str) -> Option<Batch> {
    #[derive(Deserialize)]
    struct Reply {
        data: Vec<String>,
    }

    let reply: Reply = serde_json::from_str(output.trim()).ok()?;

    serde_json::from_str(reply.data.first()?).ok()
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

fn wait(serial: u32) -> Result<Batch, String> {
    let output = Command::new("busctl")
        .args([
            "--user",
            "--json=short",
            "--timeout=45",
            "call",
            BUS_NAME,
            OBJECT_PATH,
            INTERFACE,
            "Wait",
            "u",
        ])
        .arg(serial.to_string())
        .output()
        .map_err(|error| format!("could not run busctl: {error}"))?;

    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().to_owned());
    }

    parse_reply(&String::from_utf8_lossy(&output.stdout))
        .ok_or_else(|| "unexpected answer from the Aujar Shell extension".to_owned())
}

/// Follow the shell's copies until the UI goes away.
pub fn spawn(tx: async_channel::Sender<UiMessage>) {
    std::thread::spawn(move || {
        // 0 asks only for the current number, so copies from before the UI started (already
        // in a remembered history) are not taken again.
        let mut serial = 0;
        let mut warned = false;

        loop {
            if !Settings::load_or_default().plugins.clipboard {
                std::thread::sleep(Duration::from_secs(5));
                continue;
            }

            match wait(serial) {
                Ok(batch) => {
                    warned = false;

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
                    if !warned {
                        debug(&format!(
                            "clipboard: the Aujar Shell extension does not answer ({error}); \
                             run `aujar gnome-extension install` and log in again"
                        ));
                        warned = true;
                    }

                    // Installed later, or the shell restarting: look again now and then.
                    std::thread::sleep(Duration::from_secs(15));
                    serial = 0;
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
    fn replies_are_read_from_busctl_json() {
        let output = r#"{"type":"s","data":["{\"serial\":7,\"entries\":[{\"text\":\"hi\",\"app\":\"org.gnome.TextEditor.desktop\"},{\"image\":\"/run/user/1000/aujar-clipboard/7.png\"}]}"]}"#;
        let batch = parse_reply(output).expect("batch");

        assert_eq!(batch.serial, 7);
        assert_eq!(batch.entries.len(), 2);
        assert_eq!(batch.entries[0].text.as_deref(), Some("hi"));
        assert_eq!(
            batch.entries[0].app.as_deref(),
            Some("org.gnome.TextEditor.desktop")
        );
        assert!(batch.entries[1].text.is_none());

        // Only the number, at the start.
        let batch = parse_reply(r#"{"type":"s","data":["{\"serial\":3}"]}"#).expect("serial");
        assert_eq!(
            batch,
            Batch {
                serial: 3,
                entries: Vec::new()
            }
        );

        assert_eq!(parse_reply("not json"), None);
        assert_eq!(parse_reply(r#"{"type":"s","data":[]}"#), None);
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
