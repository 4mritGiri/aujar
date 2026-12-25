//! A note on the desktop: a small window with nothing but the note, that is there again when
//! Aujar starts. It is a [`Notebook`] without everything around the note, so writing in it is
//! the same: formatting, lists, sums, links, saving, and changes made elsewhere.

use super::{
    Confirm, Notebook, Target,
    cards::Popup,
    look::corners,
    notes::{NoteForm, Tray},
};
use crate::{
    support::{on_top, text::first_chars},
    text_area::TextArea,
    theme::rounded_px,
    view::can_place_windows,
};
use aujar_config::Settings;
use aujar_vault::notes::{
    Color, Note, NoteKind, Notes, Place,
    stickies::{Stickies, Sticky as Kept},
};
use gpui::{
    AnyElement, App, Bounds, Context, FontWeight, KeyDownEvent, MouseButton, Pixels, Point,
    TitlebarOptions, Window, WindowBounds, WindowDecorations, WindowHandle, WindowKind,
    WindowOptions, div, point, prelude::*, px, rgb, rgba, size,
};
use std::{cell::RefCell, time::Duration};

const SIZE: (f32, f32) = (300., 300.);
const LEAST: (f32, f32) = (220., 150.);
/// Between a note and the next new one.
const STEP: f32 = 28.;
/// So much of a note has to be on a screen to be put back there.
const SEEN: f32 = 60.;
/// The size of its text and its title.
const TEXT: f32 = 14.;
const TITLE: f32 = 16.;
/// GPUI opens a window this much further right on X11: without taking it off, a note would move
/// at every start.
pub(super) const SHIFTED: f32 = if cfg!(target_os = "linux") { 2. } else { 0. };
/// How often GNOME is asked for a window until it is there, and how long between.
pub(super) const TRIES: usize = 20;
pub(super) const WAIT: Duration = Duration::from_millis(150);
/// GNOME is asked where the note is every so many seconds, while it is used.
const LOOK: u32 = 3;

thread_local! {
    /// The windows that are open, on the UI's thread.
    static OPEN: RefCell<Vec<WindowHandle<Notebook>>> = const { RefCell::new(Vec::new()) };
}

/// What a window knows as a note on the desktop.
pub(super) struct Sticky {
    top: bool,
    /// The number GNOME's window has, and where it was last.
    shell: Option<u32>,
    at: Option<(f32, f32)>,
    /// What was written down last.
    kept: Option<Kept>,
    /// The window's title.
    title: String,
    /// It was used since GNOME was asked where it is, and so may have been moved.
    used: bool,
    turns: u32,
    /// It came by itself, with the note's reminder, and goes when that is answered.
    called: bool,
    /// The text selected elsewhere, to be taken into a new note.
    offer: Option<String>,
}

/// The change of the file with their places. A failure is not worth a message: the note is safe.
fn change(change: impl FnOnce(&mut Stickies) -> std::io::Result<()>) {
    let changed = Stickies::open(&aujar_vault::stickies_path())
        .and_then(|mut stickies| change(&mut stickies));

    if let Err(error) = changed {
        tracing::warn!(%error, "the places of the sticky notes were not saved");
    }
}

/// Whether enough of a window at `at` is on one of `screens` to be seen and dragged.
pub(super) fn is_seen(at: (f32, f32), wide: f32, screens: &[Bounds<Pixels>]) -> bool {
    let (left, top) = (px(at.0), px(at.1));

    screens.iter().any(|screen| {
        left + px(wide - SEEN) >= screen.left()
            && left + px(SEEN) <= screen.right()
            && top >= screen.top() - px(4.)
            && top + px(SEEN / 2.) <= screen.bottom()
    })
}

/// Where a window is that was at `before`. Until it is first moved, GPUI says where it was asked to
/// be and not where it is: see [`SHIFTED`].
pub(super) fn moved(before: Option<(f32, f32)>, now: (f32, f32)) -> (f32, f32) {
    before
        .filter(|before| (before.0 - now.0).abs() <= SHIFTED && before.1 == now.1)
        .unwrap_or(now)
}

/// Why a window opens.
#[derive(Clone, Copy, PartialEq, Eq)]
enum How {
    Asked,
    /// It was there when Aujar ended.
    Back,
    /// With its reminder.
    Called,
}

/// Open again the notes that were on the desktop when Aujar ended.
pub(crate) fn restore(cx: &mut App) {
    let stickies = match Stickies::open(&aujar_vault::stickies_path()) {
        Ok(stickies) => stickies,
        Err(error) => {
            tracing::warn!(%error, "the sticky notes could not be read");
            return;
        }
    };

    if !stickies.all().iter().any(|sticky| sticky.open) {
        return;
    }

    let notes = match Notes::open(&aujar_vault::notes_path()) {
        Ok(notes) => notes,
        Err(error) => {
            tracing::warn!(%error, "the notes could not be read for the desktop");
            return;
        }
    };

    for sticky in stickies.all().iter().filter(|sticky| sticky.open) {
        if notes
            .get(&sticky.note)
            .is_some_and(|note| note.place != Place::Trash)
        {
            open_new(cx, Some(sticky.note.clone()), None, How::Back);
        }
    }

    change(|stickies| stickies.keep(|id| notes.get(id).is_some()));
}

/// Show the note `id` on the desktop, or a new one: `near` another, when it is made from that.
pub(crate) fn open(cx: &mut App, id: Option<String>, near: Option<Point<Pixels>>) {
    // Not now: the caller may be the window that is asked.
    cx.defer(move |cx| {
        let shown = id.as_deref().is_some_and(|id| is_open(cx, id, true));

        if !shown {
            open_new(cx, id, near, How::Asked);
        }
    });
}

/// Whether the note `id` is on the desktop; brought to the `front` then.
fn is_open(cx: &mut App, id: &str, front: bool) -> bool {
    let handles = OPEN.with_borrow(Clone::clone);

    handles.into_iter().any(|handle| {
        handle
            .update(cx, |view, window, _| {
                let same = view.form.as_ref().and_then(NoteForm::id) == Some(id);

                if same && front {
                    window.activate_window();
                }

                same
            })
            .unwrap_or(false)
    })
}

/// The reminder of the note `id` came: show the note until that is answered. Others than texts
/// need the large window, and wait there.
pub(crate) fn ring(cx: &mut App, id: String) {
    cx.defer(move |cx| {
        let writes = Notes::open(&aujar_vault::notes_path())
            .is_ok_and(|notes| notes.get(&id).is_some_and(|note| note.kind.is_text()));

        if writes && !is_open(cx, &id, false) {
            open_new(cx, Some(id), None, How::Called);
        }
    });
}

fn open_new(cx: &mut App, id: Option<String>, near: Option<Point<Pixels>>, how: How) {
    let stickies = Stickies::open(&aujar_vault::stickies_path()).unwrap_or_default();
    let kept = id.as_deref().and_then(|id| stickies.get(id)).cloned();
    let top = kept
        .as_ref()
        .map_or_else(|| stickies.top(), |kept| kept.top);
    let (wide, high) = kept.as_ref().map_or(SIZE, |kept| {
        (kept.size.0.max(LEAST.0), kept.size.1.max(LEAST.1))
    });
    let screens: Vec<Bounds<Pixels>> = cx
        .displays()
        .iter()
        .map(|display| display.bounds())
        .collect();
    // One that was on a screen that is gone comes to this one.
    let at = kept
        .as_ref()
        .and_then(|kept| kept.at)
        .or_else(|| near.map(|near| (f32::from(near.x) + STEP, f32::from(near.y) + STEP)))
        .filter(|at| is_seen(*at, wide, &screens));
    let bounds = match at {
        Some((x, y)) => Bounds::new(point(px(x - SHIFTED), px(y)), size(px(wide), px(high))),
        None => {
            let mut bounds = Bounds::centered(None, size(px(wide), px(high)), cx);
            let step = px(STEP * (OPEN.with_borrow(Vec::len) % 8) as f32);

            bounds.origin += point(step, step);
            bounds
        }
    };
    // GNOME finds the window by this; then it gets the title of the note.
    let title = format!(
        "Aujar note {}",
        aujar_vault::new_id().unwrap_or_else(|_| "on the desktop".to_owned())
    );
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: Some(TitlebarOptions {
            title: Some(title.clone().into()),
            appears_transparent: true,
            traffic_light_position: None,
        }),
        window_decorations: Some(WindowDecorations::Client),
        window_background: crate::app::background_for(&Settings::load_or_default()),
        window_min_size: Some(size(px(LEAST.0), px(LEAST.1))),
        kind: if on_top::BY_KIND && top {
            WindowKind::Floating
        } else {
            WindowKind::Normal
        },
        // The others come by themselves, and leave the keys where they are.
        focus: how == How::Asked,
        app_id: Some("aujar".into()),
        ..Default::default()
    };

    crate::window_open::open_window_then(
        cx,
        options,
        move |window, cx| {
            let view = cx.new(|cx| Notebook::new(window, cx));

            view.update(cx, |view, cx| {
                view.sticky = Some(Sticky {
                    top,
                    shell: None,
                    at,
                    kept,
                    title,
                    used: false,
                    turns: 0,
                    called: how == How::Called,
                    offer: None,
                });
                view.start_sticky(id, window, cx);
            });

            let closing = view.downgrade();

            // Closed by the desktop: the same as with its button.
            window.on_window_should_close(cx, move |window, cx| {
                closing
                    .update(cx, |view, cx| view.put_off(window, cx))
                    .unwrap_or(true)
            });
            view
        },
        |handle, _| {
            if let Some(handle) = handle {
                OPEN.with_borrow_mut(|open| open.push(handle));
            }
        },
    );
}

impl Notebook {
    fn start_sticky(&mut self, id: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        match id {
            Some(id) => self.open_note(&id, window, cx),
            None => {
                self.start_note(
                    Note {
                        kind: NoteKind::Markdown,
                        color: Color::Yellow,
                        ..Note::default()
                    },
                    window,
                    cx,
                );
                self.offer_selection(window, cx);
            }
        }

        self.place_sticky(window, cx);
    }

    /// Text that is selected in another program can be taken in with a click. Only X11 and Wayland
    /// tell what is selected.
    fn offer_selection(&self, window: &Window, cx: &mut Context<Self>) {
        #[cfg(target_os = "linux")]
        cx.spawn_in(window, async move |this, cx| {
            // Wayland tells it only to the window that has the keys.
            cx.background_executor()
                .timer(Duration::from_millis(400))
                .await;

            let _ = this.update(cx, |this, cx| {
                let text = cx
                    .read_from_primary()
                    .and_then(|item| item.text())
                    .map(|text| text.trim().to_owned())
                    .filter(|text| !text.is_empty() && text.len() < 100_000);

                if let Some(sticky) = this.sticky.as_mut() {
                    sticky.offer = text;
                    cx.notify();
                }
            });
        })
        .detach();

        #[cfg(not(target_os = "linux"))]
        let _ = (window, cx);
    }

    /// Put the window where it was, and above others.
    fn place_sticky(&self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(sticky) = &self.sticky else {
            return;
        };
        let (title, at, top) = (sticky.title.clone(), sticky.at, sticky.top);

        cx.spawn_in(window, async move |this, cx| {
            if can_place_windows() {
                // Once it is on the screen: a window manager knows none before that.
                cx.background_executor().timer(WAIT * 2).await;

                let _ = this.update_in(cx, |this, window, _| {
                    if let Some(sticky) = this.sticky.as_ref().filter(|sticky| sticky.top) {
                        on_top::set(window, sticky.top);
                    }
                });
            } else {
                for _ in 0..TRIES {
                    cx.background_executor().timer(WAIT).await;

                    let place = on_top::shell::place(title.clone(), at, top);
                    let Some(id) = cx.background_executor().spawn(place).await else {
                        continue;
                    };
                    let _ = this.update(cx, |this, _| {
                        if let Some(sticky) = this.sticky.as_mut() {
                            sticky.shell = Some(id);
                        }
                    });

                    break;
                }
            }

            let _ = this.update_in(cx, |this, window, cx| {
                this.name_sticky(window, cx);

                // Changed while the window was looked for.
                if this.sticky.as_ref().is_some_and(|sticky| sticky.top != top) {
                    this.raise_sticky(window, cx);
                }
            });
        })
        .detach();
    }

    /// The window is called like its note.
    fn name_sticky(&mut self, window: &mut Window, cx: &App) {
        let Some(form) = &self.form else {
            return;
        };
        let title = if form.id().is_some() {
            first_chars(form.note(cx).heading(), 60)
        } else {
            "New note".to_owned()
        };

        if let Some(sticky) = self.sticky.as_mut()
            && sticky.title != title
        {
            window.set_window_title(&title);
            sticky.title = title;
        }
    }

    fn raise_sticky(&self, window: &Window, cx: &mut Context<Self>) {
        let Some(sticky) = &self.sticky else {
            return;
        };
        let top = sticky.top;

        on_top::set(window, top);

        if let Some(id) = sticky.shell {
            cx.background_executor()
                .spawn(on_top::shell::set_above(id, top))
                .detach();
        }
    }

    fn toggle_top(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(sticky) = self.sticky.as_mut() else {
            return;
        };

        sticky.top = !sticky.top;
        self.save_note(cx);
        self.keep_sticky(window);

        let id = self.form.as_ref().and_then(NoteForm::id).map(str::to_owned);

        if let (true, Some(id)) = (on_top::BY_KIND, id) {
            // As another kind of window, in the same place.
            window.remove_window();
            let how = if self.sticky.as_ref().is_some_and(|sticky| sticky.called) {
                How::Called
            } else {
                How::Asked
            };

            cx.defer(move |cx| open_new(cx, Some(id), None, how));
        } else {
            self.raise_sticky(window, cx);
        }

        cx.notify();
    }

    /// Write down where it is, once its note is saved.
    fn keep_sticky(&mut self, window: &Window) {
        let Some(id) = self.form.as_ref().and_then(NoteForm::id).map(str::to_owned) else {
            return;
        };
        let Some(sticky) = self.sticky.as_mut() else {
            return;
        };
        let bounds = window.bounds();

        if can_place_windows() {
            sticky.at = Some(moved(
                sticky.at,
                (bounds.origin.x.into(), bounds.origin.y.into()),
            ));
        }

        let now = Kept {
            note: id,
            open: true,
            top: sticky.top,
            at: sticky.at,
            size: (bounds.size.width.into(), bounds.size.height.into()),
        };

        if sticky.kept.as_ref() != Some(&now) {
            change(|stickies| stickies.put(now.clone()));
            sticky.kept = Some(now);
        }
    }

    /// Once a second. `false` when its note is gone, and the window with it.
    pub(super) fn sticky_tick(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let gone = match &self.form {
            None => true,
            Some(form) => form.id().is_some_and(|id| {
                self.notes
                    .get(id)
                    .is_none_or(|note| note.place == Place::Trash)
            }),
        };

        if gone {
            self.leave_desktop(window);
            return false;
        }

        // Answered in the notification or in the large window.
        let answered = self
            .form
            .as_ref()
            .and_then(NoteForm::id)
            .and_then(|id| self.notes.get(id))
            .is_some_and(|note| note.rang.is_none());

        if answered && self.sticky.as_ref().is_some_and(|sticky| sticky.called) {
            self.close_sticky(window, cx);
            return false;
        }

        self.keep_sticky(window);

        let active = window.is_window_active();
        let Some(sticky) = self.sticky.as_mut() else {
            return true;
        };

        sticky.turns = sticky.turns.wrapping_add(1);
        sticky.used |= active;

        // Until it was found, GNOME looks for the title it had first.
        if can_place_windows() || sticky.shell.is_some() {
            if sticky.used
                && sticky.turns % LOOK == 0
                && let Some(id) = sticky.shell
            {
                sticky.used = false;
                cx.spawn(async move |this, cx| {
                    let place = on_top::shell::place_of(id);
                    let at = cx.background_executor().spawn(place).await;
                    let _ = this.update(cx, |this, _| {
                        if let (Some(sticky), Some(at)) = (this.sticky.as_mut(), at) {
                            sticky.at = Some(at);
                        }
                    });
                })
                .detach();
            }

            self.name_sticky(window, cx);
        }

        true
    }

    /// Its note is gone: nothing is saved.
    pub(super) fn leave_desktop(&mut self, window: &mut Window) {
        self.form = None;

        if let Some(kept) = self.sticky.as_ref().and_then(|sticky| sticky.kept.as_ref()) {
            change(|stickies| stickies.close(&kept.note));
        }

        window.remove_window();
    }

    /// Take the note off the desktop. `false` when it could not be saved and stays.
    fn put_off(&mut self, window: &Window, cx: &mut Context<Self>) -> bool {
        self.save_note(cx);
        self.keep_sticky(window);

        if !self.close_note(cx) {
            cx.notify();
            return false;
        }

        if let Some(kept) = self.sticky.as_ref().and_then(|sticky| sticky.kept.as_ref()) {
            change(|stickies| stickies.close(&kept.note));
        }

        true
    }

    /// The reminder is answered: a window that came with it goes.
    pub(super) fn sticky_answered(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.sticky.as_ref().is_some_and(|sticky| sticky.called) {
            self.close_sticky(window, cx);
        }
    }

    fn close_sticky(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.put_off(window, cx) {
            window.remove_window();
        }
    }

    /// The shortcuts of the large window that make sense here.
    pub(super) fn sticky_shortcut(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let modifiers = &event.keystroke.modifiers;
        let command = modifiers.control || modifiers.platform;

        if self.confirm.is_some() {
            return false;
        }

        match event.keystroke.key.as_str() {
            key @ ("up" | "down" | "enter" | "escape") if self.over.slash.is_some() => {
                self.slash_key(key, window, cx);
                true
            }
            _ if self.sum_key(event, window, cx) || self.doc_key(event, window, cx) => true,
            "n" if command && !modifiers.shift && !modifiers.alt => {
                open(cx, None, Some(self.corner_of(window)));
                true
            }
            "w" if command => {
                self.close_sticky(window, cx);
                true
            }
            "s" if command => {
                self.save_now(window, cx);
                true
            }
            _ => false,
        }
    }

    /// Where the window is on the screen.
    fn corner_of(&self, window: &Window) -> Point<Pixels> {
        match self.sticky.as_ref().and_then(|sticky| sticky.at) {
            Some((x, y)) if !can_place_windows() => point(px(x), px(y)),
            _ => window.bounds().origin,
        }
    }

    /// Show the note `id` on the desktop. A database or a board needs more room than that.
    pub(super) fn put_on_desktop(&mut self, id: String, cx: &mut Context<Self>) {
        let writes = self.notes.get(&id).is_some_and(|note| note.kind.is_text());

        if writes {
            self.save_note(cx);
            open(cx, Some(id), None);
        } else {
            self.fail("Only documents and Markdown notes can be put on the desktop");
        }
    }

    /// Open something in the large window.
    pub(super) fn show_in_window(&mut self, target: Target, cx: &mut Context<Self>) {
        self.save_note(cx);

        if let Some(sender) = crate::bridge::UI_SENDER.get() {
            let _ = sender.try_send(crate::bridge::UiMessage::Notebook(target));
        }
    }

    // ---- Drawing ---------------------------------------------------------------------------

    /// The note, with a bar to move it by.
    pub(super) fn sticky_page(
        &self,
        form: &NoteForm,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let look = self.look;
        let body = match &form.doc {
            Some(doc) => self.page(doc, window, cx),
            None => div()
                .flex()
                .flex_col()
                .gap(px(6.))
                .child(self.text(form, cx))
                .children(self.checks(form, cx))
                .into_any_element(),
        };
        let titled = !form.title.read(cx).text().trim().is_empty();
        let markdown = form.doc.is_none() && !self.is_fixed();

        rounded_px(div(), self.corner)
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(look.canvas))
            // Beside the text the keys stay in it, also when the note is dragged.
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
            .child(
                rounded_px(div(), self.corner)
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .when_some(look.tint(form.note.color), |this, tint| this.bg(tint))
                    .child(self.sticky_bar(form, window, cx))
                    .child(
                        div()
                            .id("sticky-body")
                            .track_scroll(&self.note_scroll)
                            .flex_1()
                            .min_h_0()
                            .overflow_y_scroll()
                            .child(
                                div()
                                    .min_h_full()
                                    .flex()
                                    .flex_col()
                                    .px(px(GUTTER))
                                    .pt(px(10.))
                                    .pb_2()
                                    .when(titled, |this| {
                                        this.child(
                                            div()
                                                .flex_shrink_0()
                                                .pb(px(6.))
                                                .child(form.title.clone()),
                                        )
                                    })
                                    .children(
                                        self.sketch_of(form, cx)
                                            .map(|sketch| div().pb_2().child(sketch)),
                                    )
                                    .child(body)
                                    // A click under the text goes on writing.
                                    .child(
                                        div()
                                            .id("sticky-rest")
                                            .flex_1()
                                            .min_h(px(20.))
                                            .cursor_text()
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                if this.doc().is_some() {
                                                    this.write_on(window, cx);
                                                } else {
                                                    this.format(window, cx, |_, _| ());
                                                }
                                            })),
                                    ),
                            ),
                    )
                    .children(self.ringing(form, cx))
                    .children(form.tray.map(|tray| self.tray(form, tray, cx)))
                    .children(self.offered(cx))
                    .when(markdown && window.is_window_active(), |this| {
                        this.child(self.sticky_tools(cx))
                    }),
            )
            .into_any_element()
    }

    fn sticky_bar(&self, form: &NoteForm, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let look = self.look;
        let top = self.sticky.as_ref().is_some_and(|sticky| sticky.top);
        let strong = form
            .note
            .color
            .rgb()
            .map_or(rgba(look.side), |color| rgba((color << 8) | 0x59));
        let button = |id: &'static str, icon: &'static str, tip: &'static str, on: bool| {
            self.icon_button(id, icon, tip, on)
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        };
        let menu = (self.pop == Some(Popup::Sticky)).then(|| {
            let rows = self.sticky_rows(form, cx);

            self.popup("sticky-menu", 214., rows, cx)
        });

        corners(div(), [self.corner, self.corner, 0., 0.])
            .flex()
            .items_center()
            .gap(px(2.))
            .flex_shrink_0()
            .h(px(34.))
            .px(px(5.))
            .bg(strong)
            .on_mouse_down(MouseButton::Left, |_, window, _| window.start_window_move())
            .child(
                button("sticky-new", "icons/plus.svg", "New note   Ctrl+N", false).on_click(
                    cx.listener(|this, _, window, cx| {
                        open(cx, None, Some(this.corner_of(window)));
                    }),
                ),
            )
            .child(div().flex_1())
            .when(window.is_window_active(), |this| {
                this.child(
                    button(
                        "sticky-top",
                        "icons/pin.svg",
                        if top {
                            "It stays above other windows"
                        } else {
                            "Keep it above other windows"
                        },
                        top,
                    )
                    .on_click(cx.listener(|this, _, window, cx| this.toggle_top(window, cx))),
                )
                .child(
                    div()
                        .relative()
                        .child(
                            button("sticky-more", "icons/more.svg", "More", menu.is_some())
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.pop = Some(Popup::Sticky);
                                    cx.notify();
                                })),
                        )
                        .children(menu),
                )
            })
            .child(
                button(
                    "sticky-close",
                    "icons/x.svg",
                    "Take it off the desktop. The note is kept   Ctrl+W",
                    false,
                )
                .on_click(cx.listener(|this, _, window, cx| this.close_sticky(window, cx))),
            )
            .into_any_element()
    }

    fn sticky_rows(&self, form: &NoteForm, cx: &mut Context<Self>) -> Vec<AnyElement> {
        type Act = fn(&mut Notebook, &mut Window, &mut Context<Notebook>);

        let look = self.look;
        let fixed = self.is_open_locked();
        let row = |label: &'static str, icon: &'static str, act: Act, cx: &mut Context<Self>| {
            self.menu_row(label, Some(icon), label)
                .when(label == "Delete", |this| this.text_color(rgb(look.bad)))
                .on_click(cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    this.pop = None;
                    act(this, window, cx);
                    cx.notify();
                }))
                .into_any_element()
        };
        let colors = Color::ALL.map(|color| {
            let on = form.note.color == color;

            div()
                .id(color.label())
                .size(px(22.))
                .rounded_full()
                .cursor_pointer()
                .border_2()
                .border_color(if on {
                    rgb(look.accent)
                } else {
                    rgba(look.line2)
                })
                .bg(color.rgb().map_or(rgba(look.fill2), rgb))
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.color_note(color, cx);
                }))
        });
        let mut rows = Vec::new();

        if !fixed {
            rows.push(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(8.))
                    .px_2()
                    .py(px(8.))
                    .children(colors)
                    .into_any_element(),
            );
            rows.push(self.menu_line());
            rows.push(row(
                "Remind me\u{2026}",
                "icons/clock.svg",
                |this, window, cx| this.toggle_tray(Tray::Reminder, window, cx),
                cx,
            ));
        }

        if form.id().is_some() {
            rows.push(row(
                "Open in Notes & Vault",
                "icons/window.svg",
                |this, _, cx| {
                    if let Some(id) = this.form.as_ref().and_then(NoteForm::id) {
                        this.show_in_window(Target::Note(id.to_owned()), cx);
                    }
                },
                cx,
            ));
        }

        rows.push(row(
            "All Notes",
            "icons/note.svg",
            |this, _, cx| this.show_in_window(Target::Notes, cx),
            cx,
        ));

        if form.id().is_some() && !fixed {
            rows.push(self.menu_line());
            rows.push(row(
                "Delete",
                "icons/trash.svg",
                |this, window, cx| {
                    if let Some(id) = this.form.as_ref().and_then(NoteForm::id) {
                        this.ask(Confirm::TrashNote(id.to_owned()), window, cx);
                    }
                },
                cx,
            ));
        }

        rows
    }

    /// What is selected in another program, to be taken in.
    fn offered(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let look = self.look;
        let text = self.sticky.as_ref()?.offer.as_ref()?;
        let line = text.split_whitespace().collect::<Vec<_>>().join(" ");

        Some(
            div()
                .flex()
                .items_center()
                .gap(px(4.))
                .flex_shrink_0()
                .px_2()
                .py(px(5.))
                .child(
                    rounded_px(div(), 7.)
                        .id("sticky-take")
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .px_2()
                        .py(px(4.))
                        .cursor_pointer()
                        .bg(rgba(look.fill2))
                        .hover(move |style| style.bg(rgba(look.selected)))
                        .text_size(px(12.))
                        .child(self.icon("icons/plus.svg", 12., look.ink2))
                        .child(
                            div()
                                .font_weight(FontWeight::MEDIUM)
                                .flex_shrink_0()
                                .child("Add selected"),
                        )
                        .child(
                            div()
                                .min_w_0()
                                .truncate()
                                .text_color(rgb(look.ink2))
                                .child(first_chars(&line, 60)),
                        )
                        .on_click(cx.listener(|this, _, window, cx| {
                            let text = this.sticky.as_mut().and_then(|sticky| sticky.offer.take());

                            if let Some(text) = text {
                                this.format(window, cx, |area, cx| area.insert(&text, cx));
                            }
                        })),
                )
                .child(
                    self.icon_button("sticky-no-offer", "icons/x.svg", "Not this", false)
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Some(sticky) = this.sticky.as_mut() {
                                sticky.offer = None;
                            }

                            cx.notify();
                        })),
                )
                .into_any_element(),
        )
    }

    fn sticky_tools(&self, cx: &mut Context<Self>) -> AnyElement {
        type Change = fn(&mut TextArea, &mut Context<TextArea>);

        let word = |id: &'static str, label: gpui::Div, change: Change, cx: &mut Context<Self>| {
            self.chip(id, false, label)
                .on_click(cx.listener(move |this, _, window, cx| this.format(window, cx, change)))
        };

        div()
            .flex()
            .items_center()
            .gap(px(2.))
            .flex_shrink_0()
            .px_2()
            .py(px(3.))
            .border_t_1()
            .border_color(rgba(self.look.line))
            .child(word(
                "sticky-bold",
                div().font_weight(FontWeight::BOLD).child("B"),
                |text, cx| text.toggle_mark("**", cx),
                cx,
            ))
            .child(word(
                "sticky-italic",
                div().italic().child("I"),
                |text, cx| text.toggle_mark("*", cx),
                cx,
            ))
            .child(word(
                "sticky-strike",
                div().line_through().child("S"),
                |text, cx| text.toggle_mark("~~", cx),
                cx,
            ))
            .child(
                self.icon_button("sticky-list", "icons/list.svg", "List", false)
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.format(window, cx, |text, cx| text.toggle_prefix("- ", cx));
                    })),
            )
            .child(
                self.icon_button("sticky-check", "icons/checklist.svg", "Checklist", false)
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.add_check(usize::MAX, window, cx);
                    })),
            )
            .into_any_element()
    }

    /// The sizes of the title and the text of a note that is opened.
    pub(super) fn note_sizes(&self) -> (f32, f32) {
        if self.sticky.is_some() {
            (TITLE, TEXT)
        } else {
            (28., super::notes::TEXT)
        }
    }
}

/// Left and right of the text.
pub(super) const GUTTER: f32 = 14.;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_note_does_not_creep_at_every_start() {
        let at = (552., 300.);

        assert_eq!(moved(None, at), at);
        assert_eq!(moved(Some(at), (at.0 - SHIFTED, at.1)), at);
        assert_eq!(moved(Some(at), (540., 300.)), (540., 300.));
        assert_eq!(moved(Some(at), (552., 301.)), (552., 301.));
    }

    #[test]
    fn a_note_on_a_screen_that_is_gone_is_not_put_back_there() {
        let screen = |x: f32, y: f32| Bounds::new(point(px(x), px(y)), size(px(1920.), px(1080.)));
        let both = [screen(0., 0.), screen(1920., 0.)];

        assert!(is_seen((2000., 100.), 300., &both));
        assert!(!is_seen((2000., 100.), 300., &both[..1]));
        // Partly outside, but there is enough to drag it back.
        assert!(is_seen((-200., 100.), 300., &both));
        assert!(!is_seen((-280., 100.), 300., &both));
        assert!(!is_seen((100., 1070.), 300., &both));
        // Its bar would be above the screen.
        assert!(!is_seen((100., -40.), 300., &both));
    }
}
