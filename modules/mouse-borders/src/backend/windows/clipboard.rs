//! What the Windows clipboard tells the shared clipboard.

// Win32 clipboard FFI. Every `unsafe` block carries a `SAFETY:` comment.
#![allow(unsafe_code)]

use windows_sys::Win32::System::DataExchange::{
    GetClipboardSequenceNumber, IsClipboardFormatAvailable, RegisterClipboardFormatW,
};

/// Password managers mark what they copy with this format so history tools skip it.
pub(super) fn clipboard_is_concealed() -> bool {
    let name: Vec<u16> = "ExcludeClipboardContentFromMonitorProcessing\0"
        .encode_utf16()
        .collect();

    // SAFETY: `name` is a NUL-terminated UTF-16 string that outlives the calls.
    unsafe {
        let format = RegisterClipboardFormatW(name.as_ptr());

        format != 0 && IsClipboardFormatAvailable(format) != 0
    }
}

pub(super) fn clipboard_token() -> Option<u64> {
    // SAFETY: plain Win32 call.
    Some(u64::from(unsafe { GetClipboardSequenceNumber() }))
}
