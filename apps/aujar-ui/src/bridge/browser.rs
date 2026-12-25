//! Browsers that fill in passwords: their questions come here and are handed to the UI thread,
//! where the unlocked vault is.

use super::{UiMessage, socket_path};
use aujar_vault::browser::{Answer, Message, read};
use std::time::Duration;

/// The UI answers at once, unless it hangs.
const PATIENCE: Duration = Duration::from_secs(20);

/// A question, and where its answer goes.
pub struct Asked {
    pub message: Message,
    pub answer: async_channel::Sender<Answer>,
}

async fn answer(line: String, ui: async_channel::Sender<UiMessage>) -> String {
    let answer = match read(&line) {
        Err(answer) => answer,
        Ok(message) => {
            let (sender, receiver) = async_channel::bounded(1);
            let asked = Asked {
                message,
                answer: sender,
            };

            if ui.send(UiMessage::Browser(asked)).await.is_err() {
                return String::new();
            }

            match tokio::time::timeout(PATIENCE, receiver.recv()).await {
                Ok(Ok(answer)) => answer,
                _ => Answer::error("Aujar did not answer"),
            }
        }
    };

    serde_json::to_string(&answer).unwrap_or_default()
}

/// Listen for browsers, on the bridge's thread.
pub async fn serve(ui: async_channel::Sender<UiMessage>) {
    let path = aujar_ipc::browser_socket(&socket_path());
    let served = aujar_ipc::serve_lines(&path, move |line| answer(line, ui.clone())).await;

    if let Err(error) = served {
        tracing::warn!("browsers cannot reach the vault: {error:#}");
    }
}
