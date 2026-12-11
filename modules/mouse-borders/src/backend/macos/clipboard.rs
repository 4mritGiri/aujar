//! What the macOS pasteboard tells the shared clipboard.

use objc2_app_kit::NSPasteboard;

/// Password managers mark what they copy with this type so clipboard tools skip it.
const CONCEALED_TYPE: &str = "org.nspasteboard.ConcealedType";

pub(super) fn clipboard_is_concealed() -> bool {
    let pasteboard = NSPasteboard::generalPasteboard();

    pasteboard
        .types()
        .is_some_and(|types| types.iter().any(|kind| kind.to_string() == CONCEALED_TYPE))
}

pub(super) fn clipboard_token() -> Option<u64> {
    let count = NSPasteboard::generalPasteboard().changeCount();

    u64::try_from(count).ok()
}
