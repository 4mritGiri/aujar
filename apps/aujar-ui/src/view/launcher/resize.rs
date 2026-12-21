//! Resize the launcher by dragging its edges, and remember the size.
//!
//! - the right edge (search bar and card) changes the width;
//! - the card's bottom edge changes its height;
//! - the bottom-right corner changes both, and shows a grip when hovered;
//! - double-clicking any of them puts back the default size.
//!
//! The window grows from its top-left corner, so the pointer keeps one coordinate system for
//! the whole drag. Sizes are previewed live and saved once, when the button is released, as
//! `appearance.width` / `appearance.height`; the next launcher opens at that size. The rules
//! (which edge moves what, the limits) live in `aujar_settings_model::ResizeDrag`.

use super::settings::{PANEL_MIN_H, PANEL_MIN_W};
use crate::view::LauncherView;
use aujar_config::{Appearance, Settings};
use aujar_settings_model::{LauncherSize, ModelError, ResizeDrag, ResizeEdge, SizeLimits};
use gpui::{
    AnyElement, App, Context, CursorStyle, DispatchPhase, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, Pixels, Point, canvas, div, prelude::*, px, rgb, rgba,
};

/// How far in from an edge the pointer grabs it.
const EDGE_GRAB: f32 = 6.0;
/// Side of the square that grabs the bottom-right corner.
const CORNER_GRAB: f32 = 18.0;
/// Size of the grip glyph drawn in that corner.
const GRIP: f32 = 12.0;

fn cursor_for(edge: ResizeEdge) -> CursorStyle {
    match edge {
        ResizeEdge::Right => CursorStyle::ResizeLeftRight,
        ResizeEdge::Bottom => CursorStyle::ResizeUpDown,
        ResizeEdge::Corner => CursorStyle::ResizeUpLeftDownRight,
    }
}

/// The sizes a drag may produce: the settings limits, raised to what the settings panel needs
/// while it is shown.
fn limits(settings_mode: bool) -> Result<SizeLimits, ModelError> {
    let limits = SizeLimits::new(Appearance::WIDTH_RANGE, Appearance::HEIGHT_RANGE)?;

    Ok(if settings_mode {
        limits.at_least(LauncherSize {
            width: PANEL_MIN_W.ceil() as u32,
            height: PANEL_MIN_H.ceil() as u32,
        })
    } else {
        limits
    })
}

impl LauncherView {
    /// The size drawn right now (the settings panel may be larger than the setting, a card
    /// fitted to a few results smaller).
    fn drawn_size(&self, cx: &App) -> LauncherSize {
        let height = self
            .settings_card_height(cx)
            .or(self.fit.card_h)
            .unwrap_or(self.settings.appearance.height as f32);

        LauncherSize {
            width: self.content_width(cx).round() as u32,
            height: height.round() as u32,
        }
    }

    fn begin_resize(&mut self, edge: ResizeEdge, event: &MouseDownEvent, cx: &mut Context<Self>) {
        if event.click_count >= 2 {
            self.resize = None;
            self.reset_size(cx);
            return;
        }

        let limits = match limits(self.settings_mode()) {
            Ok(limits) => limits,
            Err(error) => {
                tracing::warn!(%error, "launcher resize unavailable");
                return;
            }
        };
        let pointer = (f32::from(event.position.x), f32::from(event.position.y));
        let drawn = self.drawn_size(cx);

        // A card fitted to its results is dragged from where it is drawn, not from the taller
        // height setting; a click that does not move puts the setting back (`end_resize`).
        if edge.moves_height() && self.fit.card_h.is_some() {
            self.fit.drag_from = Some((self.settings.appearance.height, drawn.height));
            self.settings.appearance.height = drawn.height;
        }

        self.resize = Some(ResizeDrag::begin(edge, pointer, drawn, limits));
        cx.notify();
    }

    /// The pointer moved during a drag: resize live (the window follows on the next frame).
    fn resize_to(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(drag) = &self.resize else {
            return;
        };
        let size = drag.size_at((f32::from(position.x), f32::from(position.y)));
        let edge = drag.edge();
        let appearance = &mut self.settings.appearance;
        let before = (appearance.width, appearance.height);

        // Only what the edge moves: a bottom drag must not save the panel's minimum width.
        if edge.moves_width() {
            appearance.width = size.width;
        }

        if edge.moves_height() {
            appearance.height = size.height;
        }

        if before != (appearance.width, appearance.height) {
            cx.notify();
        }
    }

    /// The button was released: keep the size.
    fn end_resize(&mut self, cx: &mut Context<Self>) {
        if self.resize.take().is_none() {
            return;
        }

        if let Some((before, start)) = self.fit.drag_from.take() {
            if self.settings.appearance.height == start {
                // Pressed and let go: nothing was resized.
                self.settings.appearance.height = before;
                cx.notify();
                return;
            }
        }

        self.save_size(cx);
    }

    /// Double-click on an edge: back to the default size.
    fn reset_size(&mut self, cx: &mut Context<Self>) {
        let defaults = Appearance::default();

        self.settings.appearance.width = defaults.width;
        self.settings.appearance.height = defaults.height;
        self.save_size(cx);
    }

    /// Save the launcher's current width and height. The settings panel, when shown, saves
    /// them itself so its sliders follow; otherwise only these two values are written over
    /// what is on disk.
    fn save_size(&mut self, cx: &mut Context<Self>) {
        let (width, height) = (
            self.settings.appearance.width,
            self.settings.appearance.height,
        );

        tracing::debug!(width, height, "launcher size");

        if let Some(panel) = self.settings_panel.clone() {
            panel.update(cx, |panel, cx| panel.set_launcher_size(width, height, cx));
            cx.notify();
            return;
        }

        self.save_settings("the launcher size", cx, |settings| {
            settings.appearance.width = width;
            settings.appearance.height = height;
        });
    }

    /// Apply `change` to the launcher's settings and to what is on disk, touching nothing
    /// else in the file. `what` names the change in the error shown if saving fails.
    pub(crate) fn save_settings(
        &mut self,
        what: &str,
        cx: &mut Context<Self>,
        change: impl Fn(&mut Settings),
    ) {
        change(&mut self.settings);

        let mut stored = Settings::load_or_default();

        change(&mut stored);

        if let Err(error) = stored.sanitized().save() {
            tracing::warn!(%error, what, "could not save settings");
            self.status = Some(format!("Could not save {what}: {error:#}"));
        }

        cx.notify();
    }

    /// The pointer moved while an edge or the preview divider is held.
    fn pointer_drag_to(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        if self.resize.is_some() {
            self.resize_to(position, cx);
        } else if self.chart_drag.is_some() {
            self.chart_resize_to(position, cx);
        } else {
            self.split_to(position, cx);
        }
    }

    /// The button was released (or found up): finish whichever drag is running.
    fn pointer_drag_end(&mut self, cx: &mut Context<Self>) {
        self.end_resize(cx);
        self.end_split(cx);
        self.end_chart_resize(cx);
    }

    /// The grab areas on the launcher's edges, drawn above everything else. `card` is whether
    /// the full-height card is shown (only then does the bottom edge resize).
    pub(crate) fn render_resize_handles(
        &self,
        card: bool,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let mut handles = vec![
            self.resize_handle("resize-right", ResizeEdge::Right, cx)
                .top_0()
                .right_0()
                .h_full()
                .w(px(EDGE_GRAB))
                .into_any_element(),
        ];

        if card {
            handles.push(
                self.resize_handle("resize-bottom", ResizeEdge::Bottom, cx)
                    .left_0()
                    .bottom_0()
                    .w_full()
                    .h(px(EDGE_GRAB))
                    .into_any_element(),
            );
            handles.push(self.resize_corner(cx));
        }

        if let Some(tracker) = self.resize_tracker(cx) {
            handles.push(tracker);
        }

        handles
    }

    fn resize_handle(
        &self,
        id: &'static str,
        edge: ResizeEdge,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        div()
            .id(id)
            .absolute()
            .occlude()
            .cursor(cursor_for(edge))
            // The search bar moves the window on mouse-down; its edge must not.
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, _window, cx| {
                    cx.stop_propagation();
                    this.begin_resize(edge, event, cx);
                }),
            )
    }

    /// The corner: both dimensions, with a grip that fades in on hover and while dragging.
    fn resize_corner(&self, cx: &mut Context<Self>) -> AnyElement {
        let pal = self.palette;
        let active = self
            .resize
            .as_ref()
            .is_some_and(|drag| drag.edge() == ResizeEdge::Corner);
        // Inside the rounded corner, so the grip never sits on the card's border.
        let inset = (pal.radius * 0.3).clamp(3.0, 8.0);

        self.resize_handle("resize-corner", ResizeEdge::Corner, cx)
            .right_0()
            .bottom_0()
            .size(px(CORNER_GRAB + inset))
            .flex()
            .items_end()
            .justify_end()
            .pr(px(inset))
            .pb(px(inset))
            .opacity(if active { 1.0 } else { 0.0 })
            .hover(|style| style.opacity(1.0))
            .child(
                gpui::svg()
                    .path("icons/grip.svg")
                    .size(px(GRIP))
                    .text_color(rgb(pal.text_faint)),
            )
            .into_any_element()
    }

    /// While dragging an edge or the preview divider, follow the pointer even outside the
    /// window (the press grabs it) and end on release wherever it happens.
    fn resize_tracker(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.resize.is_none() && self.split.is_none() && self.chart_drag.is_none() {
            return None;
        }

        let view = cx.entity().downgrade();

        Some(
            canvas(
                |_bounds, _window, _cx| {},
                move |_bounds, (), window, _cx| {
                    let moved = view.clone();

                    window.on_mouse_event(move |event: &MouseMoveEvent, phase, _window, cx| {
                        if phase != DispatchPhase::Bubble {
                            return;
                        }

                        // A release lost outside the window ends the drag at the next move.
                        let pressed = event.pressed_button == Some(MouseButton::Left);
                        let _ = moved.update(cx, |this, cx| {
                            if pressed {
                                this.pointer_drag_to(event.position, cx);
                            } else {
                                this.pointer_drag_end(cx);
                            }
                        });
                    });

                    let released = view.clone();

                    window.on_mouse_event(move |event: &MouseUpEvent, phase, _window, cx| {
                        if phase == DispatchPhase::Bubble && event.button == MouseButton::Left {
                            let _ = released.update(cx, |this, cx| this.pointer_drag_end(cx));
                        }
                    });
                },
            )
            .absolute()
            .size_full()
            .into_any_element(),
        )
    }

    /// A small `760 × 520` label while dragging, inside the card's bottom-right corner.
    pub(crate) fn render_resize_label(&self, cx: &App) -> Option<AnyElement> {
        self.resize.as_ref()?;

        let pal = self.palette;
        let size = self.drawn_size(cx);

        Some(
            div()
                .absolute()
                .bottom(px(CORNER_GRAB + 8.0))
                .right(px(CORNER_GRAB + 8.0))
                .px_2()
                .py_1()
                .rounded_md()
                .bg(rgba(pal.menu))
                .border_1()
                .border_color(rgba(pal.border))
                .text_xs()
                .text_color(rgb(pal.text_dim))
                .child(format!("{} \u{d7} {}", size.width, size.height))
                .into_any_element(),
        )
    }

    /// The cursor for the whole launcher while dragging, so it does not flicker back to the
    /// arrow when the pointer runs ahead of the edge or divider.
    pub(crate) fn resize_cursor(&self) -> Option<CursorStyle> {
        match (&self.resize, &self.split) {
            (Some(drag), _) => Some(cursor_for(drag.edge())),
            (None, Some(_)) => Some(CursorStyle::ResizeLeftRight),
            (None, None) => self.chart_drag.map(|_| CursorStyle::ResizeUpDown),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_settings_panel_raises_the_minimum() -> Result<(), ModelError> {
        let search = limits(false)?;
        let settings = limits(true)?;

        assert_eq!(*search.width().start(), *Appearance::WIDTH_RANGE.start());
        assert!(*settings.width().start() >= PANEL_MIN_W as u32);
        assert!(*settings.height().start() >= PANEL_MIN_H as u32);
        assert_eq!(settings.width().end(), Appearance::WIDTH_RANGE.end());

        Ok(())
    }

    #[test]
    fn every_edge_has_a_resize_cursor() {
        assert_eq!(cursor_for(ResizeEdge::Right), CursorStyle::ResizeLeftRight);
        assert_eq!(cursor_for(ResizeEdge::Bottom), CursorStyle::ResizeUpDown);
        assert_eq!(
            cursor_for(ResizeEdge::Corner),
            CursorStyle::ResizeUpLeftDownRight
        );
    }
}
