//! The preview of a Nepali date answer (`miti`, `bs 2082-08-27`, `ad 2026-12-13`): the answer,
//! then its BS month laid out like a printed patro. The month's name sits over full weekday
//! names, and each day is a lined cell with its AD day in the corner. The weeks are filled
//! with the neighbouring months' days, faded. Saturdays are red, today is filled green and the
//! answer's day ringed. Festivals, holidays and tithis come from Hamro Patro
//! ([`aujar_nepali_date::patro`]), loaded in the background and kept for a week. `आज` goes to
//! this month and the arrows move a month at a time; choosing another result goes back to the
//! answer's month.

use super::launcher_view::LauncherView;
use crate::theme::rounded_px;
use aujar_ipc::SearchHit;
use aujar_nepali_date::{GridDay, patro::PatroDay};
use gpui::{AnyElement, Context, FontWeight, Hsla, div, prelude::*, px, rgb, rgba};

/// Sunday and Saturday, the columns whose names are red (Saturday is the weekly holiday).
const SUNDAY: usize = 0;
const SATURDAY: usize = 6;
/// A patro's holiday red, and today's green.
const HOLIDAY: u32 = 0xd64545;
const TODAY: u32 = 0x2e7d4f;

/// `2083-08-27` as numbers.
pub fn parse_bs(text: &str) -> Option<(i32, u8, u8)> {
    let mut parts = text.trim().split('-');
    let year = parts.next()?.parse().ok()?;
    let month = parts.next()?.parse().ok()?;
    let day = parts.next()?.parse().ok()?;

    parts.next().is_none().then_some((year, month, day))
}

/// A month's festivals in the launcher, once asked for.
#[derive(Debug, Clone)]
pub enum Patro {
    Loading,
    Ready(Vec<PatroDay>),
    /// Not kept and Hamro Patro could not be reached.
    Missing,
}

impl LauncherView {
    /// The festivals of the BS month `key`: kept ones at once, else asked for in the
    /// background (the pane is drawn again when they come).
    fn festivals_for(&self, key: (i32, u8), cx: &mut Context<Self>) -> Patro {
        if let Some(state) = self.patro.borrow().get(&key) {
            return state.clone();
        }

        self.patro.borrow_mut().insert(key, Patro::Loading);

        cx.spawn(async move |this, cx| {
            let days = cx
                .background_executor()
                .spawn(async move { aujar_nepali_date::patro::festivals(key.0, key.1, true) })
                .await;

            let _ = this.update(cx, |this, cx| {
                let state = days.map_or(Patro::Missing, Patro::Ready);

                this.patro.borrow_mut().insert(key, state);
                cx.notify();
            });
        })
        .detach();

        Patro::Loading
    }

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
        let mut view = aujar_nepali_date::month(year, month).ok()?;
        let festivals = self.festivals_for((year, month), cx);

        if let Patro::Ready(days) = &festivals {
            aujar_nepali_date::patro::apply(&mut view, days);
        }
        let this_month = aujar_nepali_date::today()
            .ok()
            .map(|today| (today.bs_year, today.bs_month));
        let pal = self.palette;
        let line = rgba(pal.border);

        // The answer, compact: what Enter copies.
        let answer = div()
            .flex()
            .flex_row()
            .items_center()
            .gap_3()
            .child(self.leading(hit, 40.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w(px(0.))
                    .child(
                        div()
                            .text_base()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(pal.text))
                            .truncate()
                            .child(hit.title.clone()),
                    )
                    .children(hit.subtitle.clone().map(|subtitle| {
                        div()
                            .text_xs()
                            .text_color(rgb(pal.text_dim))
                            .truncate()
                            .child(subtitle)
                    })),
            );

        // A round button that shows the BS month `to`.
        let button = |id: &'static str, to: (i32, u8)| {
            rounded_px(div(), 15.)
                .id(id)
                .flex()
                .items_center()
                .justify_center()
                .h(px(30.))
                .flex_shrink_0()
                .cursor_pointer()
                .border_1()
                .on_click(cx.listener(move |this, _event, _window, cx| {
                    this.bs_month = Some(to);
                    cx.notify();
                }))
        };

        let arrow = |id: &'static str, glyph: &'static str, to: (i32, u8)| {
            button(id, to)
                .w(px(30.))
                .text_base()
                .text_color(rgb(pal.text))
                .border_color(line)
                .hover(|style| style.bg(rgba(pal.hover)))
                .child(glyph)
        };

        let today_button = this_month.map(|(year, month)| {
            let here = (view.year, view.month) == (year, month);

            button("bs-today", (year, month))
                .px_3()
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .when(here, |this| {
                    this.bg(rgb(HOLIDAY))
                        .border_color(rgb(HOLIDAY))
                        .text_color(rgb(0xffffff))
                })
                .when(!here, |this| {
                    this.border_color(rgb(HOLIDAY))
                        .text_color(rgb(HOLIDAY))
                        .hover(|style| style.bg(rgba(pal.hover)))
                })
                .child("आज")
        });

        let month_name = view
            .title_en
            .split_whitespace()
            .next()
            .unwrap_or_default()
            .to_owned();

        let title = div()
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_baseline()
                    .flex_wrap()
                    .gap_x_2()
                    .flex_1()
                    .min_w(px(0.))
                    .child(
                        div()
                            .text_xl()
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(pal.text))
                            .child(view.title_np.clone()),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(pal.text_dim))
                            .child(format!("{month_name} \u{b7} {}", view.ad_short)),
                    ),
            )
            .children(today_button)
            .child(arrow("bs-previous", "\u{2039}", view.previous))
            .child(arrow("bs-next", "\u{203a}", view.next));

        let weekdays =
            div()
                .flex()
                .flex_row()
                .pb_1()
                .children(view.weekdays_long.iter().enumerate().map(|(column, name)| {
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .truncate()
                        .text_center()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(if column == SUNDAY || column == SATURDAY {
                            HOLIDAY
                        } else {
                            pal.text_dim
                        }))
                        .child(*name)
                }));

        // A day: its festival on top, the BS number, its tithi under it, the AD day in the
        // corner. Holidays (and, until Hamro Patro answers, Saturdays) are red.
        let cell = |day: Option<&GridDay>, column: usize| {
            let base = div()
                .relative()
                .flex_1()
                .min_w(px(0.))
                .h(px(if view.festivals { 76. } else { 54. }))
                .flex()
                .flex_col()
                .items_center()
                .justify_between()
                .px_1()
                .pt(px(14.))
                .pb_1()
                .border_r_1()
                .border_b_1()
                .border_color(line);

            let Some(day) = day else {
                return base;
            };

            let picked = day.in_month && (view.year, view.month, day.day) == chosen;
            let fill = day.today && day.in_month;
            let red = if view.festivals {
                day.holiday
            } else {
                column == SATURDAY
            };
            let event_red = day.holiday && !day.weekend;
            let white: Hsla = rgb(0xffffff).into();
            let soft: Hsla = rgba(0xffffffcc).into();
            let faint: Hsla = rgb(pal.text_faint).into();
            let (number, small) = match (fill, red) {
                (true, _) => (white, soft),
                (false, true) => (rgb(HOLIDAY).into(), faint),
                (false, false) => (rgb(pal.text).into(), faint),
            };
            let event_color: Hsla = if fill {
                white
            } else if event_red {
                rgb(HOLIDAY).into()
            } else {
                rgb(pal.text_dim).into()
            };

            base.when(fill, |this| this.bg(rgb(TODAY)))
                .when(!day.in_month, |this| this.opacity(0.4))
                .child(
                    div()
                        .absolute()
                        .top(px(2.))
                        .right(px(5.))
                        .text_size(px(10.))
                        .text_color(small)
                        .child(day.ad_day.to_string()),
                )
                .child(
                    div()
                        .w_full()
                        .h(px(12.))
                        .text_center()
                        .truncate()
                        .text_size(px(9.))
                        .text_color(event_color)
                        .child(day.events.first().cloned().unwrap_or_default()),
                )
                .child(
                    div()
                        .text_xl()
                        .font_weight(if fill || picked {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::NORMAL
                        })
                        .text_color(number)
                        .child(day.day_np.clone()),
                )
                .child(
                    div()
                        .h(px(12.))
                        .text_size(px(9.))
                        .text_color(small)
                        .child(day.tithi.clone().unwrap_or_default()),
                )
                // The asked-about day, when it is not today: ringed in the accent.
                .when(picked && !fill, |this| {
                    this.child(
                        rounded_px(div(), 6.)
                            .absolute()
                            .inset(px(2.))
                            .border_2()
                            .border_color(rgb(pal.accent)),
                    )
                })
        };

        let grid = rounded_px(div(), 10.)
            .flex()
            .flex_col()
            .overflow_hidden()
            .border_t_1()
            .border_l_1()
            .border_color(line)
            .children(view.cells.chunks(7).map(|week| {
                div().flex().flex_row().children(
                    week.iter()
                        .enumerate()
                        .map(|(column, day)| cell(day.as_ref(), column)),
                )
            }));

        let calendar = rounded_px(div(), 12.)
            .flex()
            .flex_col()
            .gap_3()
            .p_3()
            .bg(rgba(pal.subtle))
            .border_1()
            .border_color(line)
            .child(title)
            .child(div().flex().flex_col().child(weekdays).child(grid));

        // The month's festivals in full, a line each; holidays in red.
        let listed: Vec<&GridDay> = view
            .days
            .iter()
            .filter(|day| !day.events.is_empty())
            .collect();
        let list = (!listed.is_empty()).then(|| {
            div()
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgb(pal.text_faint))
                        .child("पर्व तथा दिवस"),
                )
                .children(listed.into_iter().map(|day| {
                    let red = day.holiday && !day.weekend;

                    div()
                        .flex()
                        .flex_row()
                        .gap_3()
                        .text_sm()
                        .child(
                            div()
                                .w(px(28.))
                                .flex_shrink_0()
                                .text_right()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(if red { HOLIDAY } else { pal.text }))
                                .child(day.day_np.clone()),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.))
                                .text_color(rgb(if red { HOLIDAY } else { pal.text_dim }))
                                .child(day.events.join(" / ")),
                        )
                }))
        });

        let source = match festivals {
            Patro::Ready(_) => "Festivals, holidays and tithis: Hamro Patro",
            Patro::Loading => "Loading festivals from Hamro Patro\u{2026}",
            Patro::Missing => "Festivals could not be loaded (offline?)",
        };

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
                    .child(answer)
                    .child(calendar)
                    .children(list)
                    .child(div().text_xs().text_color(rgb(pal.text_faint)).child(format!(
                        "{source} \u{b7} Corner numbers are AD days \u{b7} Enter copies the date"
                    ))),
            );

        Some(pane.into_any_element())
    }
}

// region:    --- Tests

#[cfg(test)]
#[path = "nepali_calendar_tests.rs"]
mod tests;

// endregion: --- Tests
