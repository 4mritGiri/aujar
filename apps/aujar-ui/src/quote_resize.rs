//! Making the quote card's chart taller or shorter: drag the bar under the plot (down for
//! more room), double-click it for the default height. The height is saved at once as
//! `appearance.chart_height`, like the preview pane's width, and the launcher's shared drag
//! tracker (see `view::launcher::resize`) follows the pointer while the bar is held.

use crate::view::LauncherView;
use aujar_config::Appearance;
use gpui::{
    AnyElement, Context, CursorStyle, MouseButton, MouseDownEvent, Pixels, Point, div, prelude::*,
    px, rgb, rgba,
};

/// Height of the bar's grab area; the visible grip is drawn in its middle.
const GRIP_H: f32 = 9.0;
/// Width of the visible grip.
const GRIP_W: f32 = 36.0;

/// A drag of the chart's bar under way.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct ChartDrag {
    /// Where the pointer went down, in window pixels down.
    pub y: f32,
    /// The plot's height then.
    pub height: u32,
}

impl ChartDrag {
    /// The plot's height with the pointer at `y`: it follows the pointer, within
    /// [`Appearance::CHART_HEIGHT_RANGE`].
    pub(crate) fn height_at(&self, y: f32) -> u32 {
        let range = Appearance::CHART_HEIGHT_RANGE;
        let wanted = self.height as f32 + (y - self.y);

        (wanted.round().max(0.0) as u32).clamp(*range.start(), *range.end())
    }
}

impl LauncherView {
    /// The chart plot's height, in pixels.
    pub(crate) fn chart_height(&self) -> f32 {
        let range = Appearance::CHART_HEIGHT_RANGE;

        self.settings
            .appearance
            .chart_height
            .clamp(*range.start(), *range.end()) as f32
    }

    fn begin_chart_resize(&mut self, event: &MouseDownEvent, cx: &mut Context<Self>) {
        if event.click_count >= 2 {
            self.chart_drag = None;
            let height = Appearance::default().chart_height;

            self.save_settings("the chart height", cx, |settings| {
                settings.appearance.chart_height = height;
            });
            return;
        }

        self.chart_drag = Some(ChartDrag {
            y: f32::from(event.position.y),
            height: self.chart_height().round() as u32,
        });
        // The crosshair would be measured against the old height.
        self.quote_hover = None;
        cx.notify();
    }

    /// The pointer moved while the bar is held: resize the plot live.
    pub(crate) fn chart_resize_to(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(drag) = self.chart_drag else {
            return;
        };
        let height = drag.height_at(f32::from(position.y));

        if height != self.settings.appearance.chart_height {
            self.settings.appearance.chart_height = height;
            cx.notify();
        }
    }

    /// The bar was released: keep the height.
    pub(crate) fn end_chart_resize(&mut self, cx: &mut Context<Self>) {
        if self.chart_drag.take().is_some() {
            let height = self.settings.appearance.chart_height;

            self.save_settings("the chart height", cx, |settings| {
                settings.appearance.chart_height = height;
            });
        }
    }

    /// The bar under the plot: a short grip that turns accent-coloured when pointed at or
    /// dragged.
    pub(crate) fn render_chart_grip(&self, cx: &mut Context<Self>) -> AnyElement {
        let pal = self.palette;
        let active = self.chart_drag.is_some();

        div()
            .id("quote-chart-grip")
            .group("quote-chart-grip")
            .flex()
            .items_center()
            .justify_center()
            .w_full()
            .h(px(GRIP_H))
            .cursor(CursorStyle::ResizeUpDown)
            .tooltip(self.hover_tip("Drag to resize the chart; double-click for the default"))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, _window, cx| {
                    cx.stop_propagation();
                    this.begin_chart_resize(event, cx);
                }),
            )
            .child(
                div()
                    .w(px(GRIP_W))
                    .h(px(if active { 3.0 } else { 2.0 }))
                    .rounded_full()
                    .bg(if active {
                        rgb(pal.accent)
                    } else {
                        rgba(pal.divider)
                    })
                    .group_hover("quote-chart-grip", |style| {
                        style.h(px(3.0)).bg(rgb(pal.accent))
                    }),
            )
            .into_any_element()
    }
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_plot_follows_the_pointer_within_its_range() {
        let drag = ChartDrag {
            y: 300.0,
            height: 132,
        };

        assert_eq!(drag.height_at(300.0), 132);
        assert_eq!(drag.height_at(400.0), 232);
        assert_eq!(drag.height_at(250.0), 100);
        assert_eq!(drag.height_at(5000.0), 460);
        assert_eq!(drag.height_at(-5000.0), 100);
    }
}

// endregion: --- Tests
