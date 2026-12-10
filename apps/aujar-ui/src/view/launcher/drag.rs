//! Dragging files out of the launcher into other apps, and moving the window itself.

use super::launcher_view::{LAUNCHER_GENERATION, ignore_blur_for};
use crate::bridge::{UI_SENDER, UiMessage};
use aujar_ipc::LauncherCommand;
use gpui::{Context, Window, div, prelude::*, rgb};
use std::{
    path::PathBuf,
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

/// A file result being dragged. Dropping it on another app (file manager, chat, mail) copies
/// or moves the real file; GPUI offers it to the compositor when the pointer leaves the window
/// (Wayland; elsewhere the drag stays inside the window and does nothing).
#[derive(Clone)]
pub struct DraggedFile {
    pub path: PathBuf,
    pub is_dir: bool,
    pub title: String,
}

/// What follows the pointer while dragging inside the window.
pub struct DragGhost {
    pub title: String,
    pub accent: u32,
}

impl Render for DragGhost {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .px_3()
            .py_2()
            .rounded_lg()
            .bg(rgb(self.accent))
            .text_color(rgb(0xffffff))
            .text_sm()
            .child(self.title.clone())
    }
}

/// Set while a file drag has been handed to the compositor: losing focus is expected then,
/// and must not close the window (that would cancel the drag).
pub static DRAG_ACTIVE: AtomicBool = AtomicBool::new(false);

/// Start moving the launcher with the compositor. The compositor grabs the pointer, so the
/// window briefly loses focus: that must not count as a click-away.
pub fn begin_window_move(window: &mut Window) {
    ignore_blur_for(Duration::from_secs(5));
    window.start_window_move();
}

/// How long the window stays alive after a drag leaves it, so the receiving app can read the
/// file list. Then it closes by itself.
const DRAG_LINGER: Duration = Duration::from_secs(30);

pub fn begin_external_drag() {
    DRAG_ACTIVE.store(true, Ordering::SeqCst);

    let generation = LAUNCHER_GENERATION.load(Ordering::SeqCst);

    std::thread::spawn(move || {
        std::thread::sleep(DRAG_LINGER);

        DRAG_ACTIVE.store(false, Ordering::SeqCst);

        if LAUNCHER_GENERATION.load(Ordering::SeqCst) == generation {
            if let Some(sender) = UI_SENDER.get() {
                let _ = sender.send_blocking(UiMessage::Launcher(LauncherCommand::Hide));
            }
        }
    });
}
