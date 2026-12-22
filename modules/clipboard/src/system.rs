//! The system clipboard on Windows and macOS, for the history: a cheap change counter to poll,
//! and the text when it changed. Copies a password manager marks as secret are reported as
//! such, so they are never recorded:
//!
//! * Windows: the `ExcludeClipboardContentFromMonitorProcessing` format (and
//!   `CanIncludeInClipboardHistory` set to 0), which Windows' own clipboard history honours.
//! * macOS: the `org.nspasteboard.ConcealedType` and `TransientType` markers (nspasteboard.org).
//!
//! Linux reads the clipboard with `wl-paste` / `xclip` in the UI instead.

/// What is on the clipboard.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SystemClip {
    Text(String),
    /// Marked as secret or not for history: must not be recorded.
    Secret,
    /// Nothing readable as text (a picture, files, or empty).
    Other,
}

/// A number that changes every time something is copied (`None` where unsupported).
pub fn change_count() -> Option<u64> {
    imp::change_count()
}

/// The clipboard's text, unless it is marked secret.
pub fn read() -> SystemClip {
    imp::read()
}

#[cfg(windows)]
#[allow(unsafe_code)]
mod imp {
    use super::SystemClip;
    use windows_sys::Win32::{
        Foundation::HANDLE,
        System::{
            DataExchange::{
                CloseClipboard, GetClipboardData, GetClipboardSequenceNumber,
                IsClipboardFormatAvailable, OpenClipboard, RegisterClipboardFormatW,
            },
            Memory::{GlobalLock, GlobalSize, GlobalUnlock},
        },
    };

    /// `CF_UNICODETEXT`.
    const UNICODE_TEXT: u32 = 13;

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn format(name: &str) -> u32 {
        let name = wide(name);

        // SAFETY: a NUL-terminated UTF-16 string.
        unsafe { RegisterClipboardFormatW(name.as_ptr()) }
    }

    pub(super) fn change_count() -> Option<u64> {
        // SAFETY: takes nothing, only reads a counter.
        Some(u64::from(unsafe { GetClipboardSequenceNumber() }))
    }

    /// The clipboard, opened for as short a time as possible and always closed.
    struct Open;

    impl Open {
        fn new() -> Option<Self> {
            // SAFETY: no owner window; fails while another program has it open.
            (unsafe { OpenClipboard(std::ptr::null_mut()) } != 0).then_some(Self)
        }
    }

    impl Drop for Open {
        fn drop(&mut self) {
            // SAFETY: this thread opened it.
            unsafe { CloseClipboard() };
        }
    }

    /// A `DWORD`-sized format's value (e.g. `CanIncludeInClipboardHistory`).
    fn dword(handle: HANDLE) -> Option<u32> {
        // SAFETY: a global memory handle owned by the clipboard; locked only while read.
        unsafe {
            let pointer = GlobalLock(handle).cast::<u32>();

            if pointer.is_null() {
                return None;
            }

            let value = (GlobalSize(handle) >= 4).then(|| pointer.read_unaligned());

            GlobalUnlock(handle);
            value
        }
    }

    pub(super) fn read() -> SystemClip {
        let Some(_open) = Open::new() else {
            return SystemClip::Other;
        };

        // SAFETY: the clipboard is open on this thread for all the calls below.
        unsafe {
            if IsClipboardFormatAvailable(format("ExcludeClipboardContentFromMonitorProcessing"))
                != 0
            {
                return SystemClip::Secret;
            }

            let history = format("CanIncludeInClipboardHistory");

            if IsClipboardFormatAvailable(history) != 0 {
                let handle = GetClipboardData(history);

                if !handle.is_null() && dword(handle) == Some(0) {
                    return SystemClip::Secret;
                }
            }

            if IsClipboardFormatAvailable(UNICODE_TEXT) == 0 {
                return SystemClip::Other;
            }

            let handle = GetClipboardData(UNICODE_TEXT);

            if handle.is_null() {
                return SystemClip::Other;
            }

            let pointer = GlobalLock(handle).cast::<u16>();

            if pointer.is_null() {
                return SystemClip::Other;
            }

            // At most the block's size, up to the first NUL.
            let units = GlobalSize(handle) / 2;
            let slice = std::slice::from_raw_parts(pointer, units);
            let end = slice.iter().position(|unit| *unit == 0).unwrap_or(units);
            let text = String::from_utf16_lossy(&slice[..end]);

            GlobalUnlock(handle);

            SystemClip::Text(text)
        }
    }
}

#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
mod imp {
    use super::SystemClip;
    use objc2_app_kit::{NSPasteboard, NSPasteboardTypeString};

    /// Markers that ask clipboard managers to leave a copy alone (nspasteboard.org).
    const SECRET_TYPES: [&str; 3] = [
        "org.nspasteboard.ConcealedType",
        "org.nspasteboard.TransientType",
        "org.nspasteboard.AutoGeneratedType",
    ];

    pub(super) fn change_count() -> Option<u64> {
        let pasteboard = NSPasteboard::generalPasteboard();

        u64::try_from(pasteboard.changeCount()).ok()
    }

    pub(super) fn read() -> SystemClip {
        let pasteboard = NSPasteboard::generalPasteboard();

        if let Some(types) = pasteboard.types() {
            let secret = types
                .iter()
                .any(|kind| SECRET_TYPES.contains(&kind.to_string().as_str()));

            if secret {
                return SystemClip::Secret;
            }
        }

        // SAFETY: an immutable string constant from AppKit.
        let string_type = unsafe { NSPasteboardTypeString };

        match pasteboard.stringForType(string_type) {
            Some(text) => SystemClip::Text(text.to_string()),
            None => SystemClip::Other,
        }
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
mod imp {
    use super::SystemClip;

    pub(super) fn change_count() -> Option<u64> {
        None
    }

    pub(super) fn read() -> SystemClip {
        SystemClip::Other
    }
}
