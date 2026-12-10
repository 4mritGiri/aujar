//! The quote card in the preview pane, Spotlight style (stocks and NEPSE):
//!
//! - the symbol, name and today's high and low on the left; the market state, the price, large,
//!   and the change in green or red on the right;
//! - today's chart: an area under a line that draws itself in, a dashed line at the previous
//!   close, the high and low on the right and the hours underneath;
//! - a two-column grid of figures (open, volume, 52-week range, P/E, ...);
//! - "See more on ...", which opens the result like Enter.
//!
//! The numbers and chart geometry come from `aujar_market`; this module only draws them.

use crate::theme::Palette;
use crate::view::LauncherView;
use aujar_market::{Chart, QuoteCard, Stat, format};
use gpui::{
    Animation, AnimationExt, AnyElement, Bounds, Context, FontWeight, MouseButton, PathBuilder,
    Pixels, canvas, div, linear_color_stop, linear_gradient, point, prelude::*, px, rgb, rgba,
};
use std::time::Duration;

/// Height of the chart's plot area.
const CHART_H: f32 = 132.0;
/// Room on the right of the plot for the high and low.
const SCALE_W: f32 = 58.0;
/// Horizontal padding of the pane (`p_4`), both sides.
const PANE_PADDING: f32 = 32.0;
/// How long the line takes to draw itself in.
const DRAW_IN: Duration = Duration::from_millis(700);
/// Line width and the dash of the previous-close line.
const LINE_W: f32 = 1.6;
const DASH: f32 = 3.0;

/// `0xRRGGBB` with an alpha byte.
fn with_alpha(color: u32, alpha: u8) -> u32 {
    (color << 8) | alpha as u32
}

/// Ease out, so the line slows down as it reaches now.
fn ease_out(t: f32) -> f32 {
    1.0 - (1.0 - t).powi(3)
}

/// Paint the chart in `bounds`, revealed up to `progress` (0..1).
fn paint_chart(
    chart: &Chart,
    bounds: Bounds<Pixels>,
    progress: f32,
    line: u32,
    guide: u32,
    window: &mut gpui::Window,
) {
    let (left, top) = (f32::from(bounds.origin.x), f32::from(bounds.origin.y));
    let (width, height) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
    let at = |(x, y): (f32, f32)| point(px(left + x * width), px(top + y * height));
    let shown = chart.revealed(progress);

    if let Some(baseline) = chart.baseline() {
        let y = chart.y_of(baseline);
        let mut dashed = PathBuilder::stroke(px(1.)).dash_array(&[px(DASH), px(DASH)]);

        dashed.move_to(at((0.0, y)));
        dashed.line_to(at((1.0, y)));

        if let Ok(path) = dashed.build() {
            window.paint_path(path, rgba(guide));
        }
    }

    let (Some(first), Some(last)) = (shown.first().copied(), shown.last().copied()) else {
        return;
    };

    if shown.len() < 2 {
        return;
    }

    // The area under the line, fading downwards.
    let mut area = PathBuilder::fill();

    area.move_to(at((first.0, 1.0)));

    for point in &shown {
        area.line_to(at(*point));
    }

    area.line_to(at((last.0, 1.0)));
    area.close();

    if let Ok(path) = area.build() {
        window.paint_path(
            path,
            linear_gradient(
                180.,
                linear_color_stop(rgba(with_alpha(line, 0x48)), 0.),
                linear_color_stop(rgba(with_alpha(line, 0x00)), 1.),
            ),
        );
    }

    let mut stroke = PathBuilder::stroke(px(LINE_W));

    stroke.move_to(at(first));

    for point in shown.iter().skip(1) {
        stroke.line_to(at(*point));
    }

    if let Ok(path) = stroke.build() {
        window.paint_path(path, rgb(line));
    }
}

/// The plot as an element, revealed up to `progress`.
fn chart_canvas(chart: Chart, progress: f32, line: u32, guide: u32) -> AnyElement {
    canvas(
        |_bounds, _window, _cx| {},
        move |bounds, (), window, _cx| paint_chart(&chart, bounds, progress, line, guide, window),
    )
    .size_full()
    .into_any_element()
}

/// Figures in rows of two.
fn stat_rows(stats: &[Stat]) -> impl Iterator<Item = &[Stat]> {
    stats.chunks(2)
}

impl LauncherView {
    /// The quote pane: header, chart, figures and the source link.
    pub(crate) fn render_quote_pane(&self, card: &QuoteCard, cx: &mut Context<Self>) -> AnyElement {
        let pal = self.palette;

        div()
            .id("preview")
            .flex()
            .flex_col()
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.preview_scroll)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_shrink_0()
                    .gap_3()
                    .w_full()
                    .p_4()
                    .text_color(rgb(pal.text))
                    .child(self.quote_header(card))
                    .children(
                        card.chart
                            .as_ref()
                            .map(|chart| self.quote_chart(card, chart)),
                    )
                    .child(self.quote_stats(card))
                    .children(
                        card.source
                            .as_ref()
                            .map(|source| self.quote_source(&source.label, cx)),
                    ),
            )
            .into_any_element()
    }

    fn trend_color(&self, card: &QuoteCard) -> u32 {
        if card.is_up() {
            self.palette.positive
        } else {
            self.palette.negative
        }
    }

    fn quote_header(&self, card: &QuoteCard) -> AnyElement {
        let pal = self.palette;
        let small = |text: String, color: u32| {
            div()
                .text_xs()
                .text_color(rgb(color))
                .truncate()
                .child(text)
        };

        div()
            .flex()
            .flex_row()
            .justify_between()
            .gap_3()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w(px(0.))
                    .gap(px(2.))
                    .child(
                        div()
                            .text_xl()
                            .font_weight(FontWeight::MEDIUM)
                            .truncate()
                            .child(card.symbol.clone()),
                    )
                    .children(card.name.clone().map(|name| small(name, pal.text_dim)))
                    .children(
                        card.range_lines()
                            .into_iter()
                            .map(|line| small(line, pal.text_dim)),
                    )
                    // `As of 2026-12-07 14:32` / `Business date 2026-12-07`: how fresh it is.
                    .children(card.as_of_text().map(|line| small(line, pal.text_faint))),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_end()
                    .flex_shrink_0()
                    .gap(px(2.))
                    .child(small(card.state.label().to_owned(), pal.text_faint))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_baseline()
                            .gap_1()
                            .child(
                                div()
                                    .text_size(px(36.))
                                    .line_height(px(40.))
                                    .font_weight(FontWeight::LIGHT)
                                    .child(card.price_text()),
                            )
                            .children(
                                card.currency
                                    .clone()
                                    .map(|currency| small(currency, pal.text_faint)),
                            ),
                    )
                    .children(card.change_text().map(|change| {
                        div()
                            .text_sm()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(self.trend_color(card)))
                            .child(change)
                    })),
            )
            .into_any_element()
    }

    /// The plot with the high and low on its right and the hours under it.
    fn quote_chart(&self, card: &QuoteCard, chart: &Chart) -> AnyElement {
        let pal = self.palette;
        let line = self.trend_color(card);
        let guide = with_alpha(pal.text_faint, 0x88);
        let plot_w = (self.preview_width() - PANE_PADDING - SCALE_W).max(1.0);
        let animate = self.settings.appearance.animations;
        let owned = chart.clone();
        let plot = div().relative().w(px(plot_w)).h(px(CHART_H));
        let plot = if animate {
            plot.with_animation(
                gpui::ElementId::Name(format!("quote-chart-{}", card.symbol).into()),
                Animation::new(DRAW_IN),
                move |plot, t| plot.child(chart_canvas(owned.clone(), ease_out(t), line, guide)),
            )
            .into_any_element()
        } else {
            plot.child(chart_canvas(owned, 1.0, line, guide))
                .into_any_element()
        };

        let scale = div()
            .flex()
            .flex_col()
            .justify_between()
            .items_end()
            .w(px(SCALE_W))
            .h(px(CHART_H))
            .text_xs()
            .text_color(rgb(pal.text_faint))
            .child(format::price(chart.high()))
            .child(format::price(chart.low()));

        let hours = div()
            .relative()
            .w(px(plot_w))
            .h(px(14.))
            .text_xs()
            .text_color(rgb(pal.text_faint))
            .children(chart.labels().iter().map(|label| {
                div()
                    .absolute()
                    .top_0()
                    .left(px(label.at * plot_w - 8.0))
                    .w(px(16.))
                    .flex()
                    .justify_center()
                    .child(label.text.clone())
            }));

        div()
            .flex()
            .flex_col()
            .gap_1()
            .pt_1()
            .border_t_1()
            .border_b_1()
            .pb_2()
            .border_color(rgba(pal.divider))
            .child(div().flex().flex_row().pt_2().child(plot).child(scale))
            .child(hours)
            .into_any_element()
    }

    /// Two figures per row, label left and value right, with hairlines between rows.
    fn quote_stats(&self, card: &QuoteCard) -> AnyElement {
        let pal = self.palette;
        let cell = |stat: &Stat| {
            div()
                .flex()
                .flex_row()
                .justify_between()
                .items_center()
                .gap_2()
                .flex_1()
                .min_w(px(0.))
                .child(
                    div()
                        .text_xs()
                        .text_color(rgb(pal.text_faint))
                        .truncate()
                        .child(stat.label.to_uppercase()),
                )
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .truncate()
                        .child(stat.value.clone()),
                )
        };

        div()
            .flex()
            .flex_col()
            .children(stat_rows(&card.stats).map(|row| {
                div()
                    .flex()
                    .flex_row()
                    .gap_5()
                    .py(px(7.))
                    .border_b_1()
                    .border_color(rgba(pal.divider))
                    .children(row.iter().map(cell))
                    .when(row.len() == 1, |this| this.child(div().flex_1()))
            }))
            .into_any_element()
    }

    /// "See more on Yahoo Finance ↗": opens the result, like Enter.
    fn quote_source(&self, label: &str, cx: &mut Context<Self>) -> AnyElement {
        let pal: Palette = self.palette;

        div()
            .id("quote-source")
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .py_1()
            .cursor_pointer()
            .text_sm()
            .text_color(rgb(pal.text_dim))
            .hover(move |style| style.text_color(rgb(pal.text)))
            .child(label.to_owned())
            .child(
                gpui::svg()
                    .path("icons/arrow-up-right.svg")
                    .size(px(14.))
                    .text_color(rgb(pal.text_faint)),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _event, window, cx| {
                    cx.stop_propagation();
                    this.launch_selected(false, window, cx);
                }),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alpha_is_appended() {
        assert_eq!(with_alpha(0x1f9d63, 0x48), 0x1f9d6348);
    }

    #[test]
    fn easing_starts_fast_and_ends_at_one() {
        assert_eq!(ease_out(0.0), 0.0);
        assert_eq!(ease_out(1.0), 1.0);
        assert!(ease_out(0.5) > 0.5);
    }

    #[test]
    fn stats_pair_up() {
        let stats: Vec<Stat> = (0..5).map(|i| Stat::new(format!("L{i}"), "v")).collect();
        let sizes: Vec<usize> = stat_rows(&stats).map(<[Stat]>::len).collect();

        assert_eq!(sizes, [2, 2, 1]);
    }
}
