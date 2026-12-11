//! The quote card in the preview pane, Spotlight style (stocks and NEPSE):
//!
//! - the symbol, name and today's high and low on the left; the market state, the price, large,
//!   and the change in green or red on the right;
//! - the plot ([`crate::quote_plot`]): today's line with a dashed previous close, or daily
//!   candles for a NEPSE company, drawing itself in, with the high and low on the right and
//!   the hours or months underneath; the pointer over it shows that point's time and price
//!   (or the candle's date, open, high, low and close);
//! - a two-column grid of figures (open, volume, 52-week range, P/E, ...);
//! - "See more on ...", which opens the result like Enter.
//!
//! The numbers and chart geometry come from `aujar_market`; this module only draws them.

use crate::quote_plot::{Ink, Plot, plot_canvas, with_alpha};
use crate::theme::Palette;
use crate::view::LauncherView;
use aujar_market::{QuoteCard, Stat, format};
use gpui::{
    Animation, AnimationExt, AnyElement, Context, FontWeight, MouseButton, div, prelude::*, px,
    rgb, rgba,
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
/// Width of a label under the plot (centred on its place).
const LABEL_W: f32 = 48.0;

/// Ease out, so the line slows down as it reaches now.
fn ease_out(t: f32) -> f32 {
    1.0 - (1.0 - t).powi(3)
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
                    .children(Plot::of(card).map(|plot| self.quote_chart(card, plot, cx)))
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

    /// The plot with the high and low on its right, the hours (or months) under it, and the
    /// hovered point's text over it.
    fn quote_chart(&self, card: &QuoteCard, plot: Plot, cx: &mut Context<Self>) -> AnyElement {
        let pal = self.palette;
        let ink = Ink {
            line: self.trend_color(card),
            rising: pal.positive,
            falling: pal.negative,
            guide: with_alpha(pal.text_faint, 0x88),
            cross: with_alpha(pal.text_faint, 0x40),
        };
        let plot_w = (self.preview_width() - PANE_PADDING - SCALE_W).max(1.0);
        let animate = self.settings.appearance.animations;
        let hover = self.quote_hover;
        let view = cx.entity().downgrade();
        let tip = hover
            .and_then(|x| plot.nearest(x))
            .and_then(|index| Some((plot.hover_lines(index), plot.x_of(index)?)))
            .filter(|(lines, _)| !lines.is_empty());
        let high = format::price(plot.high());
        let low = format::price(plot.low());
        let labels = plot.labels().to_vec();
        let id = format!("quote-chart-{}-{}", card.symbol, plot.kind());
        let area = div().relative().w(px(plot_w)).h(px(CHART_H));
        let area = if animate {
            area.with_animation(
                gpui::ElementId::Name(id.into()),
                Animation::new(DRAW_IN),
                move |area, t| {
                    area.child(plot_canvas(
                        plot.clone(),
                        ease_out(t),
                        hover,
                        ink,
                        view.clone(),
                    ))
                },
            )
            .into_any_element()
        } else {
            area.child(plot_canvas(plot, 1.0, hover, ink, view))
                .into_any_element()
        };

        // The hovered point's text, in the top corner away from the point.
        let area = div().relative().child(area).children(tip.map(|(lines, x)| {
            let tip = div()
                .absolute()
                .top_0()
                .px_1p5()
                .py(px(1.))
                .rounded_sm()
                .bg(rgba(pal.menu))
                .text_xs()
                .text_color(rgb(pal.text))
                .children(lines);

            if x > 0.5 { tip.left_0() } else { tip.right_0() }
        }));

        let scale = div()
            .flex()
            .flex_col()
            .justify_between()
            .items_end()
            .w(px(SCALE_W))
            .h(px(CHART_H))
            .text_xs()
            .text_color(rgb(pal.text_faint))
            .child(high)
            .child(low);

        let ticks = div()
            .relative()
            .w(px(plot_w))
            .h(px(14.))
            .text_xs()
            .text_color(rgb(pal.text_faint))
            .children(labels.into_iter().map(|label| {
                div()
                    .absolute()
                    .top_0()
                    .left(px(label.at * plot_w - LABEL_W / 2.0))
                    .w(px(LABEL_W))
                    .flex()
                    .justify_center()
                    .child(label.text)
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
            .child(div().flex().flex_row().pt_2().child(area).child(scale))
            .child(ticks)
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
