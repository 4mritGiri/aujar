//! The app: startup, and the windows' lifecycle. Messages from the background threads (see
//! `bridge`) arrive here on the UI thread and open, update or close the launcher, settings, the
//! color editor and the snipping overlays.

use std::{
    cell::RefCell,
    rc::Rc,
    sync::atomic::Ordering,
    time::{Duration, Instant},
};

use aujar_config::{LauncherPosition, Settings};
use aujar_ipc::LauncherCommand;
use aujar_settings_model::PageId;
use gpui::{
    App, AppContext, Bounds, Context, Window, WindowBackgroundAppearance, WindowBounds,
    WindowHandle, WindowOptions, point, px, size,
};
use gpui_platform::application;

use crate::bridge::{UiMessage, UiRequest, socket_path, spawn_bridge, spawn_clipboard_watcher};
use crate::clips::ClipHistory;
use crate::model::has_loading;
use crate::notebook::Target;
use crate::support::time::now_ms;
use crate::view::{
    BLUR_IGNORE_UNTIL, DRAG_ACTIVE, LAUNCHER_ALIVE, LAUNCHER_GENERATION, LauncherView, MAX_POLLS,
    can_place_windows, debug, opening_height,
};
use crate::{assets, color_editor, color_picker, lookahead, snip, window_open};

/// Start the UI: one instance per session, the background threads, then the GPUI app that
/// turns their messages into windows.
pub fn run() {
    // Logs go to stderr, and to a file with AUJAR_LOG_FILE=1 (this program is usually started
    // from the desktop and has no terminal; on Windows and macOS the file is on by default).
    // GPUI's own messages arrive through the same path.
    aujar_log::init_desktop("aujar-ui");

    // `--background`: started at login (`aujar autostart`, the systemd unit), so stay out of
    // sight until the shortcut. Without it the user opened Aujar, and the launcher shows.
    let background = std::env::args_os().skip(1).any(|arg| arg == "--background");

    let Some(_instance) = ensure_single_instance() else {
        // Opening Aujar again (Start Menu, the app menu) shows the running one's launcher.
        // macOS never starts a second copy of an app; it tells the running one (`on_reopen`).
        if !background {
            crate::bridge::show_running_launcher(&socket_path());
        }

        eprintln!("aujar-ui: already running (stop it first: systemctl --user stop aujar-ui)");

        // EX_TEMPFAIL, not 0: with `Restart=always` a clean exit would respawn this process
        // every two seconds for as long as the other instance lives. The unit lists 75 in
        // `RestartPreventExitStatus=`.
        std::process::exit(75);
    };

    let (message_tx, message_rx) = async_channel::unbounded::<UiMessage>();
    let (request_tx, request_rx) = async_channel::unbounded::<UiRequest>();

    // The clipboard history is read (or its stale session pictures deleted) when the UI state
    // is made, below: see `ClipHistory::open`.

    spawn_clipboard_watcher(message_tx.clone());

    // The UI brings the daemon with it, and finishes the setup (`aujar setup --auto`): opening
    // Aujar is all anyone has to do. Opened by the user rather than at login, it shows the
    // launcher: an app with no window would otherwise seem to do nothing until its shortcut
    // works.
    crate::bridge::start_daemon_if_missing(&socket_path());
    crate::bridge::run_setup(message_tx.clone());

    if !background {
        let _ = message_tx.try_send(UiMessage::Launcher(LauncherCommand::Show));
    }

    #[cfg(target_os = "macos")]
    let reopen_tx = message_tx.clone();

    spawn_bridge(socket_path(), message_tx, request_rx);

    // Closing the launcher window (Esc / Enter) must not end the process: the UI has to
    // stay alive to receive the next toggle. By default GPUI quits with the last window.
    let app = application()
        .with_assets(assets::Assets)
        .with_quit_mode(gpui::QuitMode::Explicit);

    // macOS: opening Aujar.app while it runs (Finder, Spotlight, Launchpad) shows the launcher.
    #[cfg(target_os = "macos")]
    app.on_reopen(move |_| {
        let _ = reopen_tx.try_send(UiMessage::Launcher(LauncherCommand::Show));
    });

    app.run(move |cx: &mut App| {
        // Development builds: open the snip window on a picture, to work on it without
        // taking a screenshot each time.
        #[cfg(debug_assertions)]
        if let Some(picture) =
            std::env::var_os("AUJAR_DEV_SNIP_RESULT").and_then(|path| image::open(path).ok())
        {
            crate::snip_result::open(cx, picture.to_rgba8());
        }

        start_keeper(cx);

        if let Err(error) = cx
            .text_system()
            .add_fonts(vec![std::borrow::Cow::Borrowed(crate::theme::HAND_BYTES)])
        {
            tracing::warn!("the hand-written typeface was not loaded: {error:#}");
        }

        crate::notebook::sticky::restore(cx);

        cx.spawn(async move |cx| {
            let state: SharedState = Rc::default();

            while let Ok(message) = message_rx.recv().await {
                cx.update(|cx| handle_message(cx, &state, &request_tx, message));
            }
        })
        .detach();
    });
}

/// Where the launcher window goes, from the Appearance settings.
fn launcher_bounds(settings: &Settings, cx: &App) -> Bounds<gpui::Pixels> {
    let window_h = opening_height(settings);
    let launcher_size = size(px(settings.appearance.width as f32), px(window_h));
    let centered = Bounds::centered(None, launcher_size, cx);

    if !can_place_windows() {
        return centered;
    }

    match settings.appearance.launcher_position {
        LauncherPosition::Center => centered,
        // Horizontally centered in the upper part of the screen, like Spotlight. Only the
        // top of the (tall, transparent) window is painted.
        LauncherPosition::Top => match cx.primary_display() {
            Some(display) => {
                let area = display.bounds();
                let (left, top) = (f32::from(area.origin.x), f32::from(area.origin.y));
                let (screen_w, screen_h) =
                    (f32::from(area.size.width), f32::from(area.size.height));
                let x = left + (screen_w - settings.appearance.width as f32) / 2.0;
                let y = top + (screen_h * 0.16).min((screen_h - window_h).max(0.0));

                Bounds::new(point(px(x), px(y)), launcher_size)
            }
            None => centered,
        },
        LauncherPosition::Remember => match settings.appearance.launcher_origin {
            Some((x, y)) => Bounds::new(point(px(x as f32), px(y as f32)), launcher_size),
            None => centered,
        },
    }
}

pub fn background_for(settings: &Settings) -> WindowBackgroundAppearance {
    if settings.appearance.blur {
        WindowBackgroundAppearance::Blurred
    } else {
        WindowBackgroundAppearance::Transparent
    }
}

/// A copy arrived: an open launcher shows the history as it is now.
fn show_new_clips(state: &UiState, cx: &mut App) {
    if let Some(handle) = state.launcher.as_ref() {
        let snapshot = state.clips.snapshot();
        let _ = handle.update(cx, |view, _, cx| view.update_clips(snapshot, cx));
    }
}

/// Open the launcher. GPUI opens windows on the next turn of the loop: until then
/// `state.launcher_opening` is set and [`with_launcher`] queues what should happen to it.
fn open_launcher(
    cx: &mut App,
    shared: &SharedState,
    state: &mut UiState,
    requests: async_channel::Sender<UiRequest>,
) {
    if state.launcher_opening {
        return;
    }

    let clips = &mut state.clips;

    // Re-read the settings every time, so changes apply on the next open.
    let settings = Settings::load_or_default();
    let bounds = launcher_bounds(&settings, cx);

    // Best effort: whatever is on the clipboard now joins the history (on GNOME/Wayland the
    // background watcher cannot see the clipboard, so this is how entries get captured). Not on
    // Windows and macOS: their watcher sees every copy, and skips the ones marked secret, which
    // this read could not tell apart.
    if cfg!(target_os = "linux")
        && settings.plugins.clipboard
        && !crate::bridge::shell_clipboard::LIVE.load(Ordering::Relaxed)
    {
        if let Some(item) = cx.read_from_clipboard() {
            clips.capture(&item);
        }
    }

    let close_on_blur = settings.appearance.close_on_blur;
    let track_position =
        can_place_windows() && settings.appearance.launcher_position == LauncherPosition::Remember;
    let snapshot = clips.snapshot();

    // A new window: forget any earlier drag, and invalidate its auto-close timer.
    DRAG_ACTIVE.store(false, Ordering::SeqCst);
    LAUNCHER_GENERATION.fetch_add(1, Ordering::SeqCst);
    LAUNCHER_ALIVE.store(true, Ordering::SeqCst);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: None,
        window_background: background_for(&settings),
        // Match packaging/desktop/aujar.desktop so GNOME groups this surface under Aujar
        // instead of showing an unassociated "Unknown app" dash entry.
        app_id: Some("aujar".into()),
        ..Default::default()
    };

    state.launcher_opening = true;

    let shared = Rc::clone(shared);
    let build = move |window: &mut Window, cx: &mut App| {
        let view = cx.new(|cx| LauncherView::new(requests, settings, snapshot, cx));
        let focus_handle = view.read(cx).focus_handle.clone();

        // Without focus, key events never reach the view.
        window.focus(&focus_handle, cx);

        // Development builds only: each new launcher types the text of the file named by
        // AUJAR_DEV_QUERY_FILE, so a design change can be looked at (and captured) on a given
        // result without a keyboard. Change the file, show the launcher again. `@folder <path>`
        // browses a folder instead; a following `@menu` or `@openwith` line opens the first
        // row's actions menu (or its "Open With" list) once the results are in.
        #[cfg(debug_assertions)]
        if let Some(text) = std::env::var_os("AUJAR_DEV_QUERY_FILE")
            .and_then(|path| std::fs::read_to_string(path).ok())
            .map(|text| text.trim().to_owned())
            .filter(|query| !query.is_empty())
        {
            let mut lines = text.lines();
            let first = lines.next().unwrap_or_default().trim().to_owned();
            let menu = lines.next().map(|line| line.trim().to_owned());

            view.update(cx, |view, cx| match first.strip_prefix("@folder ") {
                Some(folder) => view.enter_folder(folder.trim().into(), cx),
                None => view.set_query(&first, cx),
            });

            if let Some(menu) = menu.filter(|line| matches!(line.as_str(), "@menu" | "@openwith")) {
                let view = view.downgrade();

                cx.spawn(async move |cx| {
                    cx.background_executor()
                        .timer(std::time::Duration::from_millis(900))
                        .await;
                    let _ = view.update(cx, |view, cx| view.dev_open_menu(menu == "@openwith", cx));
                })
                .detach();
            }
        }

        view.update(cx, |_view, cx| {
            cx.on_release(|_this, _cx| LAUNCHER_ALIVE.store(false, Ordering::SeqCst))
                .detach();
        });

        // Note where the window sits, so a drag can be remembered (X11 only).
        if track_position {
            view.update(cx, |_view, cx| {
                cx.observe_window_bounds(window, |this, window, _cx| {
                    let origin = window.bounds().origin;
                    let origin = (
                        f32::from(origin.x).round() as i32,
                        f32::from(origin.y).round() as i32,
                    );

                    this.first_origin.get_or_insert(origin);
                    this.last_origin = Some(origin);
                })
                .detach();
            });
        }

        // Click-away closes the launcher. The grace period ignores the focus churn that
        // compositors (especially Wayland) produce while a new window is being mapped.
        if close_on_blur {
            let opened = Instant::now();
            view.update(cx, |_view, cx| {
                cx.observe_window_activation(window, move |this, window, cx| {
                    if window.is_window_active() {
                        return;
                    }

                    if DRAG_ACTIVE.load(Ordering::SeqCst) {
                        return;
                    }

                    debug("window lost focus");

                    let now = now_ms();
                    let startup_grace = Duration::from_millis(500).saturating_sub(opened.elapsed());
                    let move_grace = Duration::from_millis(
                        BLUR_IGNORE_UNTIL.load(Ordering::SeqCst).saturating_sub(now),
                    );
                    let grace = startup_grace.max(move_grace);
                    if !grace.is_zero() {
                        debug("  delaying close during startup or compositor move");
                        // Check again after the grace period. Ignore expected compositor focus
                        // churn, but never reactivate the launcher over the app the user chose.
                        let handle = window.window_handle();
                        let generation = LAUNCHER_GENERATION.load(Ordering::SeqCst);
                        cx.spawn(async move |_view, cx| {
                            cx.background_executor().timer(grace).await;
                            let _ = cx.update(|cx| {
                                handle.update(cx, |_, window, _| {
                                    if generation == LAUNCHER_GENERATION.load(Ordering::SeqCst)
                                        && !window.is_window_active()
                                        && !DRAG_ACTIVE.load(Ordering::SeqCst)
                                    {
                                        window.remove_window();
                                    }
                                })
                            });
                        })
                        .detach();
                        return;
                    }

                    debug("  closing: click-away");
                    this.close(window, cx);
                })
                .detach();
            });
        }

        view
    };

    window_open::open_window_then(cx, options, build, move |handle, cx| {
        let queued = {
            let mut state = shared.borrow_mut();

            state.launcher_opening = false;
            state.launcher = handle;
            std::mem::take(&mut state.launcher_then)
        };

        // What was asked of the launcher while it was opening (settings, close, ...).
        if let Some(handle) = handle {
            for then in queued {
                let _ = handle.update(cx, |view, window, cx| then(view, window, cx));
            }
        }
    });
}

/// Something to do with the launcher once it is open.
type LauncherThen = Box<dyn FnOnce(&mut LauncherView, &mut Window, &mut Context<LauncherView>)>;

/// Do `then` with the launcher: now when it is open, once it is when it is opening.
fn with_launcher(cx: &mut App, state: &mut UiState, then: LauncherThen) {
    if let Some(handle) = state.launcher.as_ref() {
        let _ = handle.update(cx, |view, window, cx| then(view, window, cx));
    } else if state.launcher_opening {
        state.launcher_then.push(then);
    }
}

/// The UI state, shared with the tasks that finish opening windows.
pub type SharedState = Rc<RefCell<UiState>>;

/// Settings live in the launcher: open it if needed (or if it is fading out), then switch it to
/// settings, on `page` when given.
fn show_settings(
    cx: &mut App,
    shared: &SharedState,
    state: &mut UiState,
    requests: &async_channel::Sender<UiRequest>,
    page: Option<PageId>,
) {
    let usable = state.launcher.as_ref().is_some_and(|handle| {
        handle
            .update(cx, |view, _, _| !view.closing)
            .unwrap_or(false)
    });

    if !usable {
        state.launcher = None;
        open_launcher(cx, shared, state, requests.clone());
    }

    with_launcher(
        cx,
        state,
        Box::new(move |view, window, cx| view.enter_settings(page, window, cx)),
    );
}

/// The clipboard history in the launcher: open it if needed, then show `clip`.
fn show_clipboard(
    cx: &mut App,
    shared: &SharedState,
    state: &mut UiState,
    requests: &async_channel::Sender<UiRequest>,
) {
    let usable = state.launcher.as_ref().is_some_and(|handle| {
        handle
            .update(cx, |view, _, _| !view.closing)
            .unwrap_or(false)
    });

    if !usable {
        state.launcher = None;
        open_launcher(cx, shared, state, requests.clone());
    }

    with_launcher(
        cx,
        state,
        Box::new(|view, _window, cx| view.set_query("clip ", cx)),
    );
}

/// The Notes & Vault window on `target`: the open one, or a new one.
fn show_notebook(cx: &mut App, shared: &SharedState, state: &mut UiState, target: Target) {
    let shown = state.notebook.as_ref().is_some_and(|handle| {
        let target = target.clone();

        handle
            .update(cx, |view, window, cx| view.show(target, window, cx))
            .is_ok()
    });

    if shown || state.notebook_opening {
        return;
    }

    state.notebook_opening = true;

    let shared = Rc::clone(shared);

    crate::notebook::open_window(cx, target, move |handle, _cx| {
        let mut state = shared.borrow_mut();

        state.notebook_opening = false;
        state.notebook = handle;
    });
}

/// What a browser gets for its question. See `aujar_vault::browser`.
fn answer_browser(
    cx: &mut App,
    shared: &SharedState,
    state: &mut UiState,
    message: aujar_vault::browser::Message,
) -> aujar_vault::browser::Answer {
    use crate::support::{time::now_secs, vault_session};
    use aujar_vault::browser::{Answer, Ask, Browsers, code_of};

    let aujar_vault::browser::Message { token, ask } = message;
    let known = match Browsers::open(&aujar_vault::browsers_path()) {
        Ok(browsers) => browsers.knows(&token),
        Err(error) => {
            tracing::warn!(%error, "the list of browsers could not be read");
            return Answer::error("Aujar's list of browsers could not be read");
        }
    };

    match &ask {
        Ask::Hello { .. } if known => return Answer::Ready,
        Ask::Hello { name } => {
            let code = code_of(&token);

            show_notebook(
                cx,
                shared,
                state,
                Target::Browser(name.clone(), token.clone()),
            );
            return Answer::Waiting { code };
        }
        _ if !known => return Answer::Stranger,
        Ask::Open => {
            show_notebook(cx, shared, state, Target::Vault);
            return Answer::Ready;
        }
        Ask::New => {
            return match aujar_vault::generate::password(20, true) {
                Ok(password) => Answer::Password { password },
                Err(error) => Answer::error(error.to_string()),
            };
        }
        _ if !vault_session::exists() => return Answer::None,
        _ if !vault_session::is_unlocked() => {
            return Answer::Locked {
                pin: vault_session::takes_pin(),
            };
        }
        _ => {}
    }

    // Looking whether a page has an entry happens by itself: that is no use of the vault.
    if !matches!(
        ask,
        Ask::Find { .. } | Ask::Known { .. } | Ask::Cards { .. } | Ask::Addresses { .. }
    ) {
        vault_session::touch();
    }

    vault_session::refresh();

    let saves = matches!(ask, Ask::Save { .. } | Ask::KeepCode { .. });
    let answer = vault_session::with(|vault| aujar_vault::browser::answer(vault, &ask, now_secs()))
        .unwrap_or(Answer::Locked { pin: false });

    if saves && let Some(notebook) = &state.notebook {
        let _ = notebook.update(cx, |_, _, cx| cx.notify());
    }

    answer
}

/// Read the QR code in a picture of a page. It takes a moment, so it is done on another thread, and
/// one at a time.
fn scan_for_browser(
    cx: &mut App,
    token: &aujar_vault::Secret,
    size: (u32, u32),
    pixels: String,
    reply: async_channel::Sender<aujar_vault::browser::Answer>,
) {
    use aujar_vault::browser::{Answer, Browsers, scanned};
    use std::sync::atomic::{AtomicBool, Ordering};

    static BUSY: AtomicBool = AtomicBool::new(false);

    let known =
        Browsers::open(&aujar_vault::browsers_path()).is_ok_and(|browsers| browsers.knows(token));
    let now = if !known {
        Some(Answer::Stranger)
    } else if BUSY.swap(true, Ordering::AcqRel) {
        Some(Answer::error("Aujar is still reading the last picture"))
    } else {
        None
    };

    if let Some(answer) = now {
        let _ = reply.try_send(answer);
        return;
    }

    cx.background_executor()
        .spawn(async move {
            let answer = match codes_in(size, &pixels) {
                None => Answer::error("The picture of the page cannot be read"),
                Some(codes) => codes
                    .iter()
                    .find(|text| text.starts_with("otpauth"))
                    .or(codes.first())
                    .map_or_else(
                        || {
                            Answer::error(
                                "There is no QR code in sight. Scroll until all of it is shown",
                            )
                        },
                        |text| scanned(text),
                    ),
            };

            BUSY.store(false, Ordering::Release);
            let _ = reply.try_send(answer);
        })
        .detach();
}

/// The QR codes in a picture of `size`, a byte of gray for each pixel in Base64.
fn codes_in((width, height): (u32, u32), pixels: &str) -> Option<Vec<String>> {
    use base64::Engine;

    let gray = base64::engine::general_purpose::STANDARD
        .decode(pixels)
        .ok()?;
    let picture = image::GrayImage::from_raw(width, height, gray)?;
    let picture = image::DynamicImage::ImageLuma8(picture).into_rgba8();

    Some(
        aujar_text_extractor::codes::find(&picture)
            .into_iter()
            .map(|code| code.text)
            .collect(),
    )
}

/// Unlock with the password or PIN someone typed in the browser. Deriving the key is slow on purpose, so
/// it is done on another thread, and one at a time: a browser cannot try many at once.
fn unlock_for_browser(
    cx: &mut App,
    token: &aujar_vault::Secret,
    password: aujar_vault::Secret,
    reply: async_channel::Sender<aujar_vault::browser::Answer>,
) {
    use crate::support::vault_session;
    use aujar_vault::browser::{Answer, Browsers};
    use std::sync::atomic::{AtomicBool, Ordering};

    static BUSY: AtomicBool = AtomicBool::new(false);

    let known =
        Browsers::open(&aujar_vault::browsers_path()).is_ok_and(|browsers| browsers.knows(token));
    let now = if !known {
        Some(Answer::Stranger)
    } else if !vault_session::exists() {
        Some(Answer::None)
    } else if vault_session::is_unlocked() {
        vault_session::touch();
        Some(Answer::Ready)
    } else if BUSY.swap(true, Ordering::AcqRel) {
        Some(Answer::error("Aujar is still trying the last password"))
    } else {
        None
    };

    if let Some(answer) = now {
        let _ = reply.try_send(answer);
        return;
    }

    let work = cx
        .background_executor()
        .spawn(async move { vault_session::open(&password) });

    cx.spawn(async move |cx| {
        let opened = work.await;

        BUSY.store(false, Ordering::Release);

        let answer = match opened {
            Ok(vault) => {
                cx.update(|_| {
                    // One that was opened meanwhile may have an edit going on in the window.
                    if !vault_session::is_unlocked() {
                        vault_session::unlocked(vault);
                    }
                });
                Answer::Ready
            }
            Err(error) => Answer::error(error),
        };
        let _ = reply.try_send(answer);
    })
    .detach();
}

/// How often reminders are looked at, and whether the vault should lock itself.
const KEEPER_EVERY: Duration = Duration::from_secs(10);

/// While the UI runs: note reminders, and the vault's lock. A reminder that came due while Aujar
/// was not running shows when it starts.
fn start_keeper(cx: &mut App) {
    cx.spawn(async move |cx| {
        loop {
            let minutes = Settings::load_or_default().vault.lock_minutes;

            let key = cx.update(|_| {
                crate::support::vault_session::lock_when_idle(minutes);
                crate::support::vault_session::refresh();
                crate::support::vault_session::key()
            });

            cx.background_executor()
                .spawn(async {
                    crate::notebook::reminders::ring_due();
                    crate::support::notes_sync::look(key);
                    crate::support::phones::look();
                    crate::support::links::look();
                })
                .await;
            cx.background_executor().timer(KEEPER_EVERY).await;
        }
    })
    .detach();
}

#[derive(Default)]
pub struct UiState {
    launcher: Option<WindowHandle<LauncherView>>,
    /// The launcher window has been asked for and is not open yet.
    launcher_opening: bool,
    /// What to do with the launcher once it is open (see [`with_launcher`]).
    launcher_then: Vec<LauncherThen>,
    pub color_editor: Option<WindowHandle<color_editor::ColorEditorView>>,
    notebook: Option<WindowHandle<crate::notebook::Notebook>>,
    /// The notes window has been asked for and is not open yet.
    notebook_opening: bool,
    /// The snipping overlays (one per monitor), while they are open.
    snip: Vec<WindowHandle<snip::SnipView>>,
    /// Clipboard history (pinned first, newest first), saved when remembered.
    clips: ClipHistory,
    /// What the automatic setup left for the person, shown when the launcher opens.
    setup_notice: Option<String>,
    /// When the setup last ran while something was left: it runs again on opening the
    /// launcher, at most this often, so the notice goes away once the person has done it.
    setup_checked: Option<std::time::Instant>,
}

/// How often opening the launcher runs the setup again while it still shows a notice.
const SETUP_RECHECK: std::time::Duration = std::time::Duration::from_secs(30);

/// Pick a color from the screen: Linux asks the desktop's own picker; Windows and macOS pick on
/// Aujar Snip's frozen screen, with its magnifier.
fn pick_color(cx: &mut App, state: &mut UiState) {
    if cfg!(target_os = "linux") {
        color_picker::start_pick(cx);
    } else if Settings::load_or_default().color_picker.enabled {
        start_snip(cx, state, snip::Mode::Color);
    }
}

/// Open Aujar Snip in `mode` (unless it is already up), out of the launcher's way.
fn start_snip(cx: &mut App, state: &mut UiState, mode: snip::Mode) {
    let open = state
        .snip
        .iter()
        .any(|handle| handle.update(cx, |_, _, _| ()).is_ok());

    // A second press while the overlay is up does nothing.
    if open {
        return;
    }

    // The launcher must not be over the screen being snipped.
    if let Some(handle) = state.launcher.take() {
        let _ = handle.update(cx, |_, window, _| window.remove_window());
    } else if state.launcher_opening {
        state
            .launcher_then
            .push(Box::new(|_, window, _| window.remove_window()));
    }

    // Picking a color always uses Aujar's overlay; the desktop's selection has no color tool.
    if mode == snip::Mode::Color
        || aujar_config::Settings::load_or_default()
            .snip
            .uses_overlay()
    {
        snip::start(cx, mode);
    } else {
        // The desktop's own selection (GNOME by default): its tools show at once.
        snip::start_desktop(cx, mode);
    }
}

fn handle_message(
    cx: &mut App,
    shared: &SharedState,
    requests: &async_channel::Sender<UiRequest>,
    message: UiMessage,
) {
    let mut guard = shared.borrow_mut();
    let state = &mut *guard;

    // Forget handles of windows the user already closed (Esc, Enter, window manager).
    if state
        .launcher
        .as_ref()
        .is_some_and(|handle| handle.update(cx, |_, _, _| ()).is_err())
    {
        state.launcher = None;
    }

    if state
        .color_editor
        .as_ref()
        .is_some_and(|handle| handle.update(cx, |_, _, _| ()).is_err())
    {
        state.color_editor = None;
    }

    match message {
        UiMessage::Launcher(LauncherCommand::Notes) => {
            show_notebook(cx, shared, state, Target::Notes)
        }
        UiMessage::Launcher(LauncherCommand::Vault) => {
            show_notebook(cx, shared, state, Target::Vault)
        }
        UiMessage::Launcher(LauncherCommand::NewNote) => {
            crate::notebook::sticky::open(cx, None, None);
        }
        UiMessage::NoteRings(id) => crate::notebook::sticky::ring(cx, id),
        UiMessage::Notebook(target) => show_notebook(cx, shared, state, target),
        UiMessage::Browser(asked) => {
            if let aujar_vault::browser::Ask::Unlock { password } = &asked.message.ask {
                unlock_for_browser(cx, &asked.message.token, password.clone(), asked.answer);
                return;
            }

            if let aujar_vault::browser::Ask::Scan {
                width,
                height,
                pixels,
            } = asked.message.ask
            {
                scan_for_browser(
                    cx,
                    &asked.message.token,
                    (width, height),
                    pixels,
                    asked.answer,
                );
                return;
            }

            let answer = answer_browser(cx, shared, state, asked.message);

            // Not wanted any more: the browser was closed.
            let _ = asked.answer.try_send(answer);
        }
        UiMessage::Launcher(LauncherCommand::Settings) => {
            show_settings(cx, shared, state, requests, None)
        }
        UiMessage::OpenSettings(page) => show_settings(cx, shared, state, requests, page),
        UiMessage::Launcher(LauncherCommand::Clipboard) => {
            show_clipboard(cx, shared, state, requests)
        }
        UiMessage::Launcher(LauncherCommand::ColorPicker) => {
            let settings = Settings::load_or_default();

            if settings.color_picker.enabled {
                match settings.color_picker.activation_behavior {
                    aujar_config::ColorPickerActivation::PickColorFirst => pick_color(cx, state),
                    aujar_config::ColorPickerActivation::OpenEditor => {
                        color_picker::open_editor(cx, shared, state)
                    }
                }
            }
        }
        UiMessage::Launcher(LauncherCommand::ColorEditor) | UiMessage::ColorEditor => {
            color_picker::open_editor(cx, shared, state)
        }
        UiMessage::Launcher(command @ (LauncherCommand::Snip | LauncherCommand::SnipText)) => {
            let mode = if command == LauncherCommand::SnipText {
                snip::Mode::Text
            } else {
                snip::Mode::Picture
            };

            start_snip(cx, state, mode);
        }
        UiMessage::Launcher(LauncherCommand::Ruler) => {
            // The launcher must not be in the picture being measured.
            if let Some(handle) = state.launcher.take() {
                let _ = handle.update(cx, |_, window, _| window.remove_window());
            }

            crate::ruler::start(cx);
        }
        UiMessage::RulerReady(shot) => crate::ruler::open(cx, shot),
        UiMessage::SnipReady(shot) => {
            let shared = Rc::clone(shared);

            snip::open(cx, shot, move |overlays, _cx| {
                shared.borrow_mut().snip = overlays;
            });
        }
        UiMessage::ColorPick => pick_color(cx, state),
        UiMessage::ColorPicked(color) => color_picker::picked(cx, shared, state, color),
        UiMessage::Launcher(command) => {
            let is_open = state.launcher.is_some() || state.launcher_opening;
            debug(&format!(
                "launcher command: {} (open: {is_open})",
                match command {
                    LauncherCommand::Show => "show",
                    LauncherCommand::Hide => "hide",
                    _ => "toggle",
                }
            ));

            let want_open = match command {
                LauncherCommand::Show => true,
                LauncherCommand::Hide => false,
                _ => !is_open,
            };

            match (is_open, want_open) {
                (false, true) => {
                    open_launcher(cx, shared, state, requests.clone());
                    show_setup_notice(cx, state);
                }
                (true, false) => {
                    if let Some(handle) = state.launcher.take() {
                        let _ = handle.update(cx, |view, window, cx| view.close(window, cx));
                    } else {
                        // Still opening: close it as soon as it is there.
                        with_launcher(
                            cx,
                            state,
                            Box::new(|view, window, cx| view.close(window, cx)),
                        );
                    }
                }
                _ => {}
            }
        }
        UiMessage::Results {
            query,
            results,
            attempt,
            limit,
        } => {
            if let Some(handle) = state.launcher.as_ref() {
                let _ = handle.update(cx, |view, _, cx| {
                    // Ignore answers for a query the user has already edited.
                    // Settings mode shows no results: a search still in flight is dropped.
                    if view.search_text() == query && !view.settings_mode() {
                        if view.paging.answered(&query, limit, results.len()) {
                            // A further page of the same listing: stay where you were.
                            view.add_page(results);
                        } else {
                            view.set_results(results);
                        }

                        // A lookup (definition, weather, ...) is still being fetched: ask
                        // again shortly; the daemon answers from its cache once it is done.
                        if has_loading(&view.results) && attempt < MAX_POLLS {
                            let _ = view.requests.try_send(UiRequest::Search {
                                query,
                                attempt: attempt + 1,
                                limit,
                            });
                        }

                        cx.notify();
                    }
                });
            }
        }
        UiMessage::Lookahead {
            query,
            results,
            attempt,
        } => {
            if let Some(handle) = state.launcher.as_ref() {
                let _ = handle.update(cx, |view, _, cx| {
                    let outcome = view.lookahead.finish(&query, &results);

                    if outcome == lookahead::Outcome::AskAgain && attempt < MAX_POLLS {
                        let _ = view.requests.try_send(UiRequest::Lookahead {
                            query,
                            attempt: attempt + 1,
                        });
                    }

                    cx.notify();
                });
            }
        }
        UiMessage::LookaheadDropped(query) => {
            if let Some(handle) = state.launcher.as_ref() {
                let _ = handle.update(cx, |view, _, cx| {
                    view.lookahead.forget(&query);
                    // Still selected: ask again.
                    view.look_ahead();
                    cx.notify();
                });
            }
        }
        UiMessage::Clipboard(text) => {
            state.clips.add_text(text, None);
            show_new_clips(state, cx);
        }
        UiMessage::ShellClip { text, image, app } => {
            match (text, image) {
                (Some(text), _) => state.clips.add_text(text, app),
                (None, Some(file)) => {
                    // The extension's copy lives in the runtime folder: take it in, then drop it.
                    let extension = crate::thumbs::extension_of(&file);

                    if let Ok(bytes) = std::fs::read(&file) {
                        state.clips.add_picture(&bytes, &extension, app);
                    }

                    let _ = std::fs::remove_file(&file);
                }
                (None, None) => {}
            }

            show_new_clips(state, cx);
        }
        UiMessage::ClearClips => state.clips.clear(),
        UiMessage::RemoveClip(text) => state.clips.remove(&text),
        UiMessage::PinClip(text, pinned) => state.clips.set_pinned(&text, pinned),
        UiMessage::EditClip { old, new } => state.clips.replace_text(&old, &new),
        UiMessage::RenameClip { text, title } => state.clips.set_title(&text, &title),
        UiMessage::RecentFiles(files) => {
            if let Some(handle) = state.launcher.as_ref() {
                let _ = handle.update(cx, |view, _, cx| {
                    view.recent_files = files;

                    // Only the empty launcher shows file history. The search text, not the
                    // field: `clip` (or a scope) leaves the field empty, and the recents
                    // answering late must not replace the clipboard list it shows.
                    if view.search_text().trim().is_empty() {
                        view.build_empty_state();
                        cx.notify();
                    }
                });
            }
        }
        UiMessage::ThumbReady => {
            if let Some(handle) = state.launcher.as_ref() {
                let _ = handle.update(cx, |view, _, cx| {
                    view.rebuild_preview();
                    cx.notify();
                });
            }
        }
        UiMessage::SetupNotice(notice) => {
            state.setup_notice = notice;
            state.setup_checked = Some(std::time::Instant::now());
            show_setup_notice(cx, state);
        }
        UiMessage::Failed(message) => {
            if let Some(handle) = state.launcher.as_ref() {
                let _ = handle.update(cx, |view, _, cx| {
                    view.status = Some(message);
                    cx.notify();
                });
            }
        }
    }
}

/// Show what the setup left for the person in the launcher (if it is open), and look again
/// in the background when the last look is old.
fn show_setup_notice(cx: &mut App, state: &mut UiState) {
    let Some(notice) = state.setup_notice.clone() else {
        return;
    };

    with_launcher(
        cx,
        state,
        Box::new(move |view, _, cx| {
            if view.status.is_none() {
                view.status = Some(notice);
                cx.notify();
            }
        }),
    );

    let stale = state
        .setup_checked
        .is_none_or(|checked| checked.elapsed() >= SETUP_RECHECK);

    if !stale {
        return;
    }

    if let Some(sender) = crate::bridge::UI_SENDER.get() {
        state.setup_checked = Some(std::time::Instant::now());
        crate::bridge::run_setup(sender.clone());
    }
}

/// Only one UI per user session. A second one (say, the installed service plus a dev build)
/// would also subscribe to the daemon, so every shortcut press opened two launchers that
/// fought over focus and closed each other.
#[cfg(windows)]
#[allow(unsafe_code)]
fn ensure_single_instance() -> Option<isize> {
    use std::hash::{Hash, Hasher};
    use windows_sys::Win32::{
        Foundation::{ERROR_ALREADY_EXISTS, GetLastError},
        System::Threading::CreateMutexW,
    };

    // A named mutex in this session (`Local\`). As on Unix, a UI started against another
    // daemon (AUJAR_SOCKET) gets its own name. The handle is kept for the life of the process
    // and Windows releases it when the process ends, crash or not.
    let name = match std::env::var_os("AUJAR_SOCKET") {
        Some(socket) if !socket.is_empty() => {
            let mut hasher = std::collections::hash_map::DefaultHasher::new();
            socket.hash(&mut hasher);

            format!("Local\\aujar-ui-{:016x}", hasher.finish())
        }
        _ => "Local\\aujar-ui".to_owned(),
    };
    let wide: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();

    // SAFETY: `wide` is a NUL-terminated UTF-16 string that outlives the call; no security
    // attributes; not initially owned.
    let handle = unsafe { CreateMutexW(std::ptr::null(), 0, wide.as_ptr()) };
    // SAFETY: reads this thread's last error, set by the call above.
    let already = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;

    if handle.is_null() {
        // Cannot tell: running twice is better than not running.
        return Some(0);
    }

    (!already).then_some(handle as isize)
}

#[cfg(unix)]
fn ensure_single_instance() -> Option<std::os::unix::net::UnixListener> {
    use std::{
        fs,
        os::unix::net::{UnixListener, UnixStream},
        path::PathBuf,
    };

    let dir = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);

    // One UI per daemon. A UI started against another daemon (AUJAR_SOCKET, as `just dev`
    // does) must not be refused because the installed UI is running, so the lock is named
    // after the socket in that case. Without AUJAR_SOCKET nothing changes.
    let name = match std::env::var_os("AUJAR_SOCKET") {
        Some(socket) if !socket.is_empty() => {
            use std::hash::{Hash, Hasher};

            let mut hasher = std::collections::hash_map::DefaultHasher::new();
            socket.hash(&mut hasher);

            format!("aujar-ui-{:016x}.lock", hasher.finish())
        }
        _ => "aujar-ui.lock".to_owned(),
    };
    let path = dir.join(name);

    match UnixListener::bind(&path) {
        Ok(listener) => Some(listener),
        Err(_) => {
            // Taken: a live instance answers; a stale file left by a crash does not.
            if UnixStream::connect(&path).is_ok() {
                return None;
            }

            let _ = fs::remove_file(&path);
            UnixListener::bind(&path).ok()
        }
    }
}
