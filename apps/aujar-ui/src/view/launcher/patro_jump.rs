//! "Go to a date" on the Nepali calendar: click the month's name, choose BS or AD, step the
//! year, month and day (‹ ›), then छान्नुहोस् shows that day. An AD date is shown on its BS
//! day. Typing `bs 2083-05-01` or `ad 2026-08-17` in the search field does the same.

use super::launcher_view::LauncherView;
use crate::theme::rounded_px;
use aujar_nepali_date::names::{MONTHS_AD, MONTHS_NP, devanagari};
use gpui::{AnyElement, Context, FontWeight, SharedString, div, prelude::*, px, rgb, rgba};

/// Years the steppers stay within (npdatetime's BS tables cover about these, and their AD
/// years).
const BS_YEARS: std::ops::RangeInclusive<i32> = 1975..=2100;
const AD_YEARS: std::ops::RangeInclusive<i32> = 1918..=2043;

/// Which number a stepper changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Year,
    Month,
    Day,
}

/// The date being chosen, in BS or AD.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Jump {
    pub ad: bool,
    pub year: i32,
    pub month: u8,
    pub day: u8,
}

impl Jump {
    /// Starting from the BS day `date`.
    pub fn from_bs(date: (i32, u8, u8)) -> Self {
        Self {
            ad: false,
            year: date.0,
            month: date.1,
            day: date.2,
        }
    }

    /// Days in the chosen month (0 when it is outside the tables).
    pub fn month_length(&self) -> u8 {
        if self.ad {
            aujar_nepali_date::ad_month_length(self.year, self.month)
        } else {
            aujar_nepali_date::month_lengths(self.year)
                .ok()
                .and_then(|lengths| lengths.get(usize::from(self.month) - 1).copied())
                .unwrap_or(0)
        }
    }

    /// Move a number by `delta`: months and days go round (a month past Chaitra is next
    /// year's Baisakh), years stay within the tables. The day is kept within its month.
    pub fn step(&mut self, field: Field, delta: i32) {
        let years = if self.ad { AD_YEARS } else { BS_YEARS };

        match field {
            Field::Year => self.year = (self.year + delta).clamp(*years.start(), *years.end()),
            Field::Month => {
                let index = i32::from(self.month) - 1 + delta;
                let year = self.year + index.div_euclid(12);

                if years.contains(&year) {
                    self.year = year;
                    self.month = u8::try_from(index.rem_euclid(12) + 1).unwrap_or(1);
                }
            }
            Field::Day => {
                let length = i32::from(self.month_length().max(1));
                let day = (i32::from(self.day) - 1 + delta).rem_euclid(length) + 1;

                self.day = u8::try_from(day).unwrap_or(1);
            }
        }

        let length = self.month_length();

        if length > 0 && self.day > length {
            self.day = length;
        }
    }

    /// The same day in the other calendar.
    pub fn switch(&mut self, ad: bool) {
        if ad == self.ad {
            return;
        }

        let converted = if ad {
            aujar_nepali_date::day_info(self.year, self.month, self.day)
                .ok()
                .and_then(|day| aujar_nepali_date::notes::parse_bs(&day.ad))
        } else {
            self.target()
        };

        if let Some((year, month, day)) = converted {
            *self = Self {
                ad,
                year,
                month,
                day,
            };
        } else {
            self.ad = ad;
        }
    }

    /// The BS day it stands for.
    pub fn target(&self) -> Option<(i32, u8, u8)> {
        if self.ad {
            let day = aujar_nepali_date::day_info_ad(self.year, self.month, self.day).ok()?;

            Some((day.bs_year, day.bs_month, day.bs_day))
        } else {
            aujar_nepali_date::day_info(self.year, self.month, self.day)
                .ok()
                .map(|_| (self.year, self.month, self.day))
        }
    }

    /// The three numbers as shown: Nepali digits and month names in BS.
    pub fn shown(&self) -> [String; 3] {
        let month_index = usize::from(self.month.clamp(1, 12) - 1);

        if self.ad {
            [
                self.year.to_string(),
                MONTHS_AD[month_index].chars().take(3).collect(),
                self.day.to_string(),
            ]
        } else {
            [
                devanagari(&self.year.to_string()),
                MONTHS_NP[month_index].to_owned(),
                devanagari(&self.day.to_string()),
            ]
        }
    }
}

impl LauncherView {
    /// Open "go to a date" on the shown month (on the picked day when it is in it).
    pub(super) fn open_jump(
        &mut self,
        shown: (i32, u8),
        picked: (i32, u8, u8),
        cx: &mut Context<Self>,
    ) {
        let day = if (picked.0, picked.1) == shown {
            picked.2
        } else {
            1
        };

        self.bs_jump = Some(Jump::from_bs((shown.0, shown.1, day)));
        cx.notify();
    }

    /// Show the chosen day, and close the panel.
    fn finish_jump(&mut self, cx: &mut Context<Self>) {
        let Some(jump) = self.bs_jump.take() else {
            return;
        };

        if let Some(date) = jump.target() {
            self.bs_month = Some((date.0, date.1));
            self.bs_day = Some(date);
        } else {
            self.notice = Some("That date is not in the calendar's tables.".to_owned());
        }

        cx.notify();
    }

    pub(super) fn render_jump(&self, jump: Jump, cx: &mut Context<Self>) -> AnyElement {
        let pal = self.palette;
        let line = rgba(pal.border);

        let calendar_pill = |id: &'static str, label: &'static str, ad: bool| {
            let on = jump.ad == ad;

            rounded_px(div(), 6.)
                .id(id)
                .px_3()
                .py_1()
                .cursor_pointer()
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .when(on, |this| {
                    this.bg(rgb(pal.text)).text_color(rgb(pal.card >> 8))
                })
                .when(!on, |this| {
                    this.bg(rgba(pal.subtle))
                        .text_color(rgb(pal.text_dim))
                        .hover(|style| style.bg(rgba(pal.hover)))
                })
                .child(label)
                .on_click(cx.listener(move |this, _event, _window, cx| {
                    if let Some(jump) = this.bs_jump.as_mut() {
                        jump.switch(ad);
                        cx.notify();
                    }
                }))
        };

        let shown = jump.shown();
        let labels = if jump.ad {
            ["Year", "Month", "Day"]
        } else {
            ["वर्ष", "महिना", "गते"]
        };

        let stepper = |index: usize, field: Field| {
            let arrow = |glyph: &'static str, delta: i32| {
                div()
                    .id(SharedString::from(format!("jump-{index}-{delta}")))
                    .flex()
                    .items_center()
                    .justify_center()
                    .w(px(24.))
                    .h_full()
                    .cursor_pointer()
                    .text_color(rgb(pal.text_dim))
                    .hover(|style| style.text_color(rgb(pal.text)))
                    .child(glyph)
                    .on_click(cx.listener(move |this, _event, _window, cx| {
                        if let Some(jump) = this.bs_jump.as_mut() {
                            jump.step(field, delta);
                            cx.notify();
                        }
                    }))
            };

            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w(px(0.))
                .gap_1()
                .child(
                    div()
                        .text_xs()
                        .text_color(rgb(pal.text_faint))
                        .child(labels[index]),
                )
                .child(
                    rounded_px(div(), 8.)
                        .flex()
                        .flex_row()
                        .items_center()
                        .h(px(34.))
                        .border_1()
                        .border_color(line)
                        .bg(rgba(pal.subtle))
                        .child(arrow("\u{2039}", -1))
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.))
                                .text_center()
                                .truncate()
                                .text_sm()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(pal.text))
                                .child(shown[index].clone()),
                        )
                        .child(arrow("\u{203a}", 1)),
                )
        };

        let button = |id: &'static str, label: &'static str, primary: bool| {
            rounded_px(div(), 8.)
                .id(id)
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .h(px(34.))
                .cursor_pointer()
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .when(primary, |this| {
                    this.bg(rgb(0xb3261e)).text_color(rgb(0xffffff))
                })
                .when(!primary, |this| {
                    this.border_1()
                        .border_color(line)
                        .text_color(rgb(pal.text))
                        .hover(|style| style.bg(rgba(pal.hover)))
                })
                .child(label)
        };

        rounded_px(div(), 12.)
            .flex()
            .flex_col()
            .gap_3()
            .p_3()
            .bg(rgba(pal.menu))
            .border_1()
            .border_color(line)
            .shadow_md()
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap_2()
                    .child(calendar_pill("jump-bs", "BS", false))
                    .child(calendar_pill("jump-ad", "AD", true)),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap_2()
                    .child(stepper(0, Field::Year))
                    .child(stepper(1, Field::Month))
                    .child(stepper(2, Field::Day)),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap_2()
                    .child(
                        button("jump-cancel", "रद्द गर्नुहोस्", false).on_click(cx.listener(
                            |this, _event, _window, cx| {
                                this.bs_jump = None;
                                cx.notify();
                            },
                        )),
                    )
                    .child(
                        button("jump-go", "छान्नुहोस्", true).on_click(
                            cx.listener(|this, _event, _window, cx| this.finish_jump(cx)),
                        ),
                    ),
            )
            .into_any_element()
    }
}

// region:    --- Tests

#[cfg(test)]
#[path = "patro_jump_tests.rs"]
mod tests;

// endregion: --- Tests
