//! Assembling the macOS backends.

use super::{
    MacDesktop, MacLocker, QuartzSink, TapSource,
    clipboard::{clipboard_is_concealed, clipboard_token},
    permissions,
};
use crate::{
    backend::{
        Backends, Clipboard, InputSource, clipboard_arboard::ArboardClipboard,
        unavailable::UnavailableSource,
    },
    config::EngineConfig,
};

pub fn backends(config: &EngineConfig) -> Backends {
    let mut notes = Vec::new();

    let source: Box<dyn InputSource> = match TapSource::new() {
        Ok(source) => Box::new(source),
        Err(error) => {
            // The first request shows macOS's own permission prompts.
            permissions::request_all();
            notes.push(error.to_string());

            Box::new(UnavailableSource::new(error.reason()))
        }
    };

    if !permissions::post_events_allowed() {
        notes.push(
            "this Mac cannot be controlled yet: allow this program under System Settings → \
             Privacy & Security → Accessibility"
                .to_owned(),
        );
    }

    let clipboard: Option<Box<dyn Clipboard>> = config.share_clipboard.then(|| {
        Box::new(ArboardClipboard::new(
            clipboard_is_concealed,
            clipboard_token,
        )) as Box<dyn Clipboard>
    });

    Backends {
        edges: None,
        source,
        sink: Box::new(QuartzSink::new()),
        desktop: Box::new(MacDesktop::new()),
        clipboard,
        locker: Box::new(MacLocker),
        notes,
    }
}
