//! Opening windows with GPUI 0.3, where `App::open_window` returns a task: the window exists
//! once the task has run (on the next turn of the main loop), not when the call returns.
//!
//! [`open_window_then`] opens a window and hands its handle (or `None` when it could not be
//! opened) to a callback, so callers keep one place that records the new window.

use gpui::{App, Entity, Render, Window, WindowHandle, WindowOptions};

/// Open a window built by `build`, then call `done` with its handle (`None` if opening
/// failed, which is logged).
pub(crate) fn open_window_then<V: Render + 'static>(
    cx: &mut App,
    options: WindowOptions,
    build: impl FnOnce(&mut Window, &mut App) -> Entity<V> + 'static,
    done: impl FnOnce(Option<WindowHandle<V>>, &mut App) + 'static,
) {
    let opening = cx.open_window(options, build);

    cx.spawn(async move |cx| {
        let handle = opening
            .await
            .inspect_err(|error| tracing::warn!(%error, "could not open a window"))
            .ok();

        cx.update(|cx| done(handle, cx));
    })
    .detach();
}
