//! Process-wide Windows settings.

use windows_sys::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
};

/// Call once at startup. Without per-monitor DPI awareness Windows reports scaled coordinates
/// and screen sizes, which would make machines disagree about where the screen edges are.
#[allow(unsafe_code)]
pub fn init_process() {
    // SAFETY: plain Win32 call; failure (already set by a manifest) is fine.
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
}
