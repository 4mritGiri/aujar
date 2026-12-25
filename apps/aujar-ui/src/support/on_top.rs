//! Windows that stay above others, and where they are. GPUI has nothing for this: Windows and X11
//! are asked here, GNOME on Wayland through Aujar's Shell extension (`stickies.js`), and macOS
//! gives a floating window its level when it opens.

/// Keep `window` above others, or not any more. Nothing happens on Wayland and macOS: see
/// [`shell`] and [`BY_KIND`].
pub(crate) fn set(window: &gpui::Window, on: bool) {
    #[cfg(windows)]
    if let Err(error) = windows_set(window, on) {
        tracing::warn!("a window could not be kept on top: {error}");
    }

    #[cfg(target_os = "linux")]
    if let Err(error) = x11_set(window, on) {
        tracing::warn!("a window could not be kept on top: {error}");
    }

    #[cfg(not(any(windows, target_os = "linux")))]
    let _ = (window, on);
}

/// Whether being above is something a window is opened with, and cannot change later.
pub(crate) const BY_KIND: bool = cfg!(target_os = "macos");

#[cfg(windows)]
#[allow(unsafe_code)]
fn windows_set(window: &gpui::Window, on: bool) -> Result<(), String> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        HWND_NOTOPMOST, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetWindowPos,
    };

    let handle = HasWindowHandle::window_handle(window).map_err(|error| error.to_string())?;
    let RawWindowHandle::Win32(handle) = handle.as_raw() else {
        return Err("it is no Windows window".to_owned());
    };
    let after = if on { HWND_TOPMOST } else { HWND_NOTOPMOST };
    // SAFETY: the handle is that of `window`, which lives as long as it is borrowed here, and
    // the call keeps nothing.
    let done = unsafe {
        SetWindowPos(
            handle.hwnd.get() as _,
            after,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        )
    };

    if done == 0 {
        Err(std::io::Error::last_os_error().to_string())
    } else {
        Ok(())
    }
}

/// Ask the window manager, as the EWMH says (`_NET_WM_STATE_ABOVE`).
#[cfg(target_os = "linux")]
fn x11_set(window: &gpui::Window, on: bool) -> Result<(), Box<dyn std::error::Error>> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use x11rb::{
        connection::Connection,
        protocol::xproto::{ClientMessageEvent, ConnectionExt, EventMask},
    };

    // On Wayland: the extension does it.
    let RawWindowHandle::Xcb(handle) = HasWindowHandle::window_handle(window)?.as_raw() else {
        return Ok(());
    };
    let (connection, screen) = x11rb::connect(None)?;
    let atom = |name: &[u8]| -> Result<u32, Box<dyn std::error::Error>> {
        Ok(connection.intern_atom(false, name)?.reply()?.atom)
    };
    let root = connection
        .setup()
        .roots
        .get(screen)
        .ok_or("the display has no screen")?
        .root;
    let message = ClientMessageEvent::new(
        32,
        handle.window.get(),
        atom(b"_NET_WM_STATE")?,
        // From an ordinary program.
        [u32::from(on), atom(b"_NET_WM_STATE_ABOVE")?, 0, 1, 0],
    );

    connection
        .send_event(
            false,
            root,
            EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY,
            message,
        )?
        .check()?;
    Ok(())
}

/// GNOME on Wayland, through the extension. Every call answers "no" when it is not there.
pub(crate) mod shell {
    #[cfg(target_os = "linux")]
    async fn ask<T>(
        method: &str,
        body: &(impl serde::Serialize + zbus::zvariant::DynamicType + Sync),
    ) -> Option<T>
    where
        T: serde::de::DeserializeOwned + zbus::zvariant::Type,
    {
        let answer = async {
            let bus = zbus::connection::Builder::session()?
                .method_timeout(std::time::Duration::from_secs(3))
                .build()
                .await?;
            let reply = bus
                .call_method(
                    Some("dev.aujar.Windows"),
                    "/dev/aujar/Stickies",
                    Some("dev.aujar.Stickies"),
                    method,
                    body,
                )
                .await?;

            reply.body().deserialize::<T>()
        };

        answer
            .await
            .inspect_err(|error| tracing::debug!(%error, method, "the Shell extension"))
            .ok()
    }

    /// Find this program's window called `title`, move it `to` there and keep it above others or
    /// not. Its number there; none when it is not found (yet).
    pub(crate) async fn place(title: String, to: Option<(f32, f32)>, above: bool) -> Option<u32> {
        #[cfg(target_os = "linux")]
        {
            let (x, y) = to.unwrap_or_default();
            let body = (title, to.is_some(), x as i32, y as i32, above);

            ask::<u32>("Place", &body).await.filter(|id| *id != 0)
        }

        #[cfg(not(target_os = "linux"))]
        {
            let _ = (title, to, above);
            None
        }
    }

    pub(crate) async fn set_above(id: u32, above: bool) -> bool {
        #[cfg(target_os = "linux")]
        {
            ask::<bool>("SetAbove", &(id, above)).await == Some(true)
        }

        #[cfg(not(target_os = "linux"))]
        {
            let _ = (id, above);
            false
        }
    }

    /// Where the window is.
    pub(crate) async fn place_of(id: u32) -> Option<(f32, f32)> {
        #[cfg(target_os = "linux")]
        {
            ask::<(bool, i32, i32)>("Where", &(id,))
                .await
                .filter(|(found, _, _)| *found)
                .map(|(_, x, y)| (x as f32, y as f32))
        }

        #[cfg(not(target_os = "linux"))]
        {
            let _ = id;
            None
        }
    }
}
