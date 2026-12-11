//! Assembling the Windows backends.

use super::{
    HookSource, SendInputSink, WindowsDesktop, WindowsLocker,
    clipboard::{clipboard_is_concealed, clipboard_token},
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

    let source: Box<dyn InputSource> = match HookSource::new() {
        Ok(source) => Box::new(source),
        Err(error) => {
            notes.push(error.to_string());

            Box::new(UnavailableSource::new(error.reason()))
        }
    };

    let clipboard: Option<Box<dyn Clipboard>> = config.share_clipboard.then(|| {
        Box::new(ArboardClipboard::new(
            clipboard_is_concealed,
            clipboard_token,
        )) as Box<dyn Clipboard>
    });

    Backends {
        edges: None,
        source,
        sink: Box::new(SendInputSink),
        desktop: Box::new(WindowsDesktop),
        clipboard,
        locker: Box::new(WindowsLocker),
        notes,
    }
}
