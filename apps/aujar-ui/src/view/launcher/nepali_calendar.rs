//! The preview of a Nepali date answer (`miti`, `bs 2082-08-27`, `ad 2026-12-13`): the answer,
//! then a calendar of its BS month like a printed patro: Nepali day numbers with the AD day
//! under each, Saturdays in red, the answer's day filled and today ringed. The arrows move a
//! month at a time; choosing another result goes back to the answer's month.

use super::launcher_view::LauncherView;
use crate::theme::rounded_px;
use aujar_ipc::SearchHit;
use aujar_nepali_date::{GridDay, MonthView};
use gpui::{AnyElement, Context, FontWeight, div, prelude::*, px, rgb, rgba};

/// Saturday, the weekly holiday, in the grid's columns (Sunday first).
const SATURDAY: usize = 6;

/// `2083-08-27` as numbers.
pub fn parse_bs(text: &str) -> Option<(i32, u8, u8)> {
    let mut parts = text.trim().split('-');
    let year = parts.next()?.parse().ok()?;
    let month = parts.next()?.parse().ok()?;
    let day = parts.next()?.parse().ok()?;

    parts.next().is_none().then_some((year, month, day))
}

/// The month's days in weeks of seven, with blanks before day 1 and after the last day.
pub fn weeks(view: &MonthView) -> Vec<[Option<&GridDay>; 7]> {
    let mut cells: Vec<Option<&GridDay>> = vec![None; usize::from(view.first_weekday % 7)];

    cells.extend(view.days.iter().map(Some));

    while cells.len() % 7 != 0 {
        cells.push(None);
    }

    cells
        .chunks(7)
        .map(|week| std::array::from_fn(|index| week[index]))
        .collect()
}

impl LauncherView {
    /// The pane of a Nepali date answer; `None` for any other result.
    pub(super) fn render_nepali_calendar(
        &self,
        hit: &SearchHit,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if !hit.id.starts_with("nepdate:") {
            return None;
        }

        let chosen = parse_bs(hit.detail.as_deref()?)?;
        let (year, month) = self.bs_month.unwrap_or((chosen.0, chosen.1));
        let view = aujar_nepali_date::month(year, month).ok()?;
        let pal = self.palette;
        let red = pal.negative;

        let header = div()
            .flex()
            .flex_row()
            .items_center()
            .gap_3()
            .child(self.leading(hit, 44.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w(px(0.))
                    .gap_0p5()
                    .child(
                        div()
                            .text_lg()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(pal.text))
                            .child(hit.title.clone()),
                    )
                    .children(hit.subtitle.clone().map(|subtitle| {
                        div()
                            .text_xs()
                            .text_color(rgb(pal.text_dim))
                            .child(subtitle)
                    })),
            );

        let arrow = |id: &'static str, glyph: &'static str, to: (i32, u8)| {
            rounded_px(div(), 8.)
                .id(id)
                .flex()
                .items_center()
                .justify_center()
                .size(px(28.))
                .flex_shrink_0()
                .cursor_pointer()
                .text_base()
                .text_color(rgb(pal.text))
                .bg(rgba(pal.subtle))
                .border_1()
                .border_color(rgba(pal.border))
                .hover(|style| style.bg(rgba(pal.hover)))
                .child(glyph)
                .on_click(cx.listener(move |this, _event, _window, cx| {
                    this.bs_month = Some(to);
                    cx.notify();
                }))
        };

        let title = div()
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .child(arrow("bs-previous", "\u{2039}", view.previous))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .items_center()
                    .child(
                        div()
                            .text_base()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(pal.text))
                            .child(format!("{} \u{b7} {}", view.title_np, view.title_en)),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(pal.text_dim))
                            .child(view.ad_span.clone()),
                    ),
            )
            .child(arrow("bs-next", "\u{203a}", view.next));

        let weekdays =
            div()
                .flex()
                .flex_row()
                .gap_1()
                .children(view.weekdays.iter().enumerate().map(|(index, name)| {
                    div()
                        .flex_1()
                        .text_center()
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgb(if index == SATURDAY {
                            red
                        } else {
                            pal.text_faint
                        }))
                        .child(*name)
                }));

        let cell = |day: Option<&GridDay>, column: usize| {
            let base = rounded_px(div(), 8.)
                .flex_1()
                .min_w(px(0.))
                .h(px(44.))
                .flex()
                .flex_col()
                .items_center()
                .justify_center();

            let Some(day) = day else {
                return base;
            };

            let picked = (view.year, view.month, day.day) == chosen;
            let (number, under) = if picked {
                (pal.on_accent, pal.on_accent_dim)
            } else if column == SATURDAY {
                (red, red)
            } else {
                (pal.text, pal.text_faint)
            };

            base.when(picked, |this| this.bg(rgb(pal.accent)))
                .when(!picked && day.today, |this| {
                    this.border_2().border_color(rgb(pal.accent))
                })
                .when(!picked && !day.today, |this| this.bg(rgba(pal.subtle)))
                .child(
                    div()
                        .text_base()
                        .font_weight(if picked || day.today {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::NORMAL
                        })
                        .text_color(rgb(number))
                        .child(day.day_np.clone()),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(rgb(under))
                        .child(day.ad_day.to_string()),
                )
        };

        let grid = div()
            .flex()
            .flex_col()
            .gap_1()
            .children(weeks(&view).into_iter().map(|week| {
                div().flex().flex_row().gap_1().children(
                    week.into_iter()
                        .enumerate()
                        .map(|(column, day)| cell(day, column)),
                )
            }));

        let legend = div().text_xs().text_color(rgb(pal.text_faint)).child(
            "Small numbers are AD days \u{b7} Saturdays in red \u{b7} Enter copies the date",
        );

        let pane = div()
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
                    .child(header)
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_2()
                            .pt_3()
                            .border_t_1()
                            .border_color(rgba(pal.divider))
                            .child(title)
                            .child(weekdays)
                            .child(grid),
                    )
                    .child(legend),
            );

        Some(pane.into_any_element())
    }
}

// region:    --- Tests

#[cfg(test)]
#[path = "nepali_calendar_tests.rs"]
mod tests;

// endregion: --- Tests
