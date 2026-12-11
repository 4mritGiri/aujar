//! The divider between the results list and the preview pane.
//!
//! - drag the divider to make the pane wider or narrower (the list keeps room for itself);
//! - double-click it to put back the default width;
//! - the swap button in the pane's corner (or Appearance → Preview side) moves the pane to the
//!   other side of the list;
//! - the full-width button above it lets the pane fill the card (a chart gets the room); the
//!   list is hidden, the arrow keys still move through it, and the button brings it back.
//!
//! Both are saved at once (`appearance.preview_width`, `appearance.preview_side`) and kept for
//! the next launcher. The rules live in `aujar_settings_model::SplitDrag`; the pointer is
//! followed by the launcher's shared drag tracker (see `resize`).

use crate::view::LauncherView;
use aujar_config::{Appearance, PreviewSide};
use aujar_settings_model::{ModelError, SplitDrag, SplitLimits};
use gpui::{
    AnyElement, Context, CursorStyle, MouseButton, MouseDownEvent, Pixels, Point, div, prelude::*,
    px, rgb, rgba,
};

/// The narrowest the results list is squeezed to by a wide preview pane.
const MIN_LIST_W: u32 = 280;
/// Width of the divider's grab area; the visible line is drawn in its middle.
const DIVIDER_W: f32 = 7.0;
/// Size of the round "move to the other side" button.
const SWAP_BUTTON: f32 = 26.0;

fn split_limits() -> Result<SplitLimits, ModelError> {
    SplitLimits::new(Appearance::PREVIEW_WIDTH_RANGE, MIN_LIST_W)
}

impl LauncherView {
    /// The preview pane's width as drawn in the current card.
    pub(crate) fn preview_width(&self) -> f32 {
        if self.preview_full {
            // The card's width, inside its border.
            return (self.window_w - 2.0).max(1.0);
        }

        let wanted = self.settings.appearance.preview_width;

        match split_limits() {
            Ok(limits) => limits.fit(wanted, self.window_w - DIVIDER_W) as f32,
            Err(error) => {
                tracing::warn!(%error, "preview divider misconfigured");
                wanted as f32
            }
        }
    }

    /// Which side of the list the preview pane is on.
    pub(crate) fn preview_side(&self) -> PreviewSide {
        self.settings.appearance.preview_side
    }

    fn begin_split(&mut self, event: &MouseDownEvent, cx: &mut Context<Self>) {
        if event.click_count >= 2 {
            self.split = None;
            let width = Appearance::default().preview_width;

            self.save_settings("the preview width", cx, |settings| {
                settings.appearance.preview_width = width;
            });
            return;
        }

        let limits = match split_limits() {
            Ok(limits) => limits,
            Err(error) => {
                tracing::warn!(%error, "preview divider unavailable");
                return;
            }
        };

        self.split = Some(SplitDrag::begin(
            self.preview_side(),
            f32::from(event.position.x),
            self.preview_width().round() as u32,
            self.window_w - DIVIDER_W,
            limits,
        ));
        cx.notify();
    }

    /// The pointer moved while the divider is held: resize the pane live.
    pub(crate) fn split_to(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(drag) = &self.split else {
            return;
        };
        let width = drag.width_at(f32::from(position.x));

        if width != self.settings.appearance.preview_width {
            self.settings.appearance.preview_width = width;
            cx.notify();
        }
    }

    /// The divider was released: keep the width.
    pub(crate) fn end_split(&mut self, cx: &mut Context<Self>) {
        if self.split.take().is_some() {
            let width = self.settings.appearance.preview_width;

            self.save_settings("the preview width", cx, |settings| {
                settings.appearance.preview_width = width;
            });
        }
    }

    /// Move the preview pane to the other side of the list.
    pub(crate) fn flip_preview_side(&mut self, cx: &mut Context<Self>) {
        let side = self.preview_side().flipped();

        tracing::debug!(?side, "preview side");
        self.save_settings("the preview side", cx, |settings| {
            settings.appearance.preview_side = side;
        });
    }

    /// The divider: a hairline that turns accent-coloured when pointed at or dragged.
    pub(crate) fn render_split_divider(&self, cx: &mut Context<Self>) -> AnyElement {
        let pal = self.palette;
        let active = self.split.is_some();

        div()
            .id("preview-divider")
            .group("preview-divider")
            .flex()
            .flex_row()
            .justify_center()
            .w(px(DIVIDER_W))
            .h_full()
            .flex_shrink_0()
            .cursor(CursorStyle::ResizeLeftRight)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, _window, cx| {
                    cx.stop_propagation();
                    this.begin_split(event, cx);
                }),
            )
            .child(
                div()
                    .h_full()
                    .w(px(if active { 2.0 } else { 1.0 }))
                    .rounded_full()
                    .bg(if active {
                        rgb(pal.accent)
                    } else {
                        rgba(pal.divider)
                    })
                    .group_hover("preview-divider", |style| {
                        style.w(px(2.0)).bg(rgb(pal.accent))
                    }),
            )
            .into_any_element()
    }

    /// The round button in the pane's outer bottom corner that moves the pane across (the top
    /// holds the pane's headline figures). It shows while the pointer is over the pane (group
    /// `preview-pane`).
    /// The round button that lets the pane fill the card, or brings the list back. Always
    /// faintly there (so it can be found), clear on hover; in the pane's outer bottom corner,
    /// above the swap button.
    pub(crate) fn render_full_button(&self, cx: &mut Context<Self>) -> AnyElement {
        let pal = self.palette;
        let (icon, tip, bottom) = if self.preview_full {
            ("icons/minimize.svg", "Show the results list again", 8.)
        } else {
            (
                "icons/maximize.svg",
                "Full-width preview",
                8. + SWAP_BUTTON + 6.,
            )
        };
        let button = div()
            .id("preview-full")
            .absolute()
            .bottom(px(bottom))
            .flex()
            .items_center()
            .justify_center()
            .size(px(SWAP_BUTTON))
            .rounded_full()
            .cursor_pointer()
            .bg(rgba(pal.menu))
            .border_1()
            .border_color(rgba(pal.border))
            .opacity(0.55)
            .group_hover("preview-pane", |style| style.opacity(1.0))
            .hover(|style| style.bg(rgba(pal.hover)))
            .tooltip(self.hover_tip(tip))
            .child(
                gpui::svg()
                    .path(icon)
                    .size(px(14.))
                    .text_color(rgb(pal.text_dim)),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _event, _window, cx| {
                    cx.stop_propagation();
                    this.preview_full = !this.preview_full;
                    // The chart's crosshair was measured for the old width.
                    this.quote_hover = None;
                    cx.notify();
                }),
            );

        match self.preview_side() {
            PreviewSide::Right => button.right(px(8.)),
            PreviewSide::Left => button.left(px(8.)),
        }
        .into_any_element()
    }

    pub(crate) fn render_swap_button(&self, cx: &mut Context<Self>) -> AnyElement {
        let pal = self.palette;
        let tip = match self.preview_side() {
            PreviewSide::Right => "Move preview to the left",
            PreviewSide::Left => "Move preview to the right",
        };
        let button = div()
            .id("preview-swap")
            .absolute()
            .bottom(px(8.))
            .flex()
            .items_center()
            .justify_center()
            .size(px(SWAP_BUTTON))
            .rounded_full()
            .cursor_pointer()
            .bg(rgba(pal.menu))
            .border_1()
            .border_color(rgba(pal.border))
            .opacity(0.0)
            .group_hover("preview-pane", |style| style.opacity(1.0))
            .hover(|style| style.bg(rgba(pal.hover)))
            .tooltip(self.hover_tip(tip))
            .child(
                gpui::svg()
                    .path("icons/swap.svg")
                    .size(px(14.))
                    .text_color(rgb(pal.text_dim)),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _event, _window, cx| {
                    cx.stop_propagation();
                    this.flip_preview_side(cx);
                }),
            );

        // The outer corner: away from the list, so it never covers the divider.
        match self.preview_side() {
            PreviewSide::Right => button.right(px(8.)),
            PreviewSide::Left => button.left(px(8.)),
        }
        .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_width_fits_the_default_launcher() -> Result<(), ModelError> {
        let defaults = Appearance::default();
        let limits = split_limits()?;
        let card = defaults.width as f32 - DIVIDER_W;

        assert_eq!(
            limits.fit(defaults.preview_width, card),
            defaults.preview_width
        );

        Ok(())
    }

    #[test]
    fn the_narrowest_launcher_keeps_a_usable_list() -> Result<(), ModelError> {
        let limits = split_limits()?;
        let card = *Appearance::WIDTH_RANGE.start() as f32 - DIVIDER_W;
        let pane = limits.fit(*Appearance::PREVIEW_WIDTH_RANGE.end(), card);

        assert!(card - pane as f32 >= *Appearance::PREVIEW_WIDTH_RANGE.start() as f32);

        Ok(())
    }
}
