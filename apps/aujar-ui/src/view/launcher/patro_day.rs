//! The picked day of the Nepali calendar (click a day; the answer's day at first): its date,
//! tithi and festivals, and your events and notes on it, with + Event / + Note. Those put
//! `event 2083-08-27 ` in the search field: type what it is (`| more` adds a longer note) and
//! Enter saves it. Each of yours can repeat every year on its BS day, or be removed.
//!
//! The notes are `aujar_nepali_date::notes`, in `~/.local/share/aujar/patro/notes.json`, the
//! file the top bar and `aujar nepali-date note` use too.

use super::confirm::PendingDelete;
use super::launcher_view::LauncherView;
use crate::theme::rounded_px;
use aujar_ipc::SearchHit;
use aujar_nepali_date::GridDay;
use aujar_nepali_date::notes::{self, Change, NoteKind, Notes};
use gpui::{AnyElement, Context, FontWeight, SharedString, div, prelude::*, px, rgb, rgba};

/// A patro holiday red.
const HOLIDAY: u32 = 0xd64545;

/// What a `nepnote:add` result asks to save (its `detail`).
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
pub struct Adding {
    pub kind: NoteKind,
    pub bs: String,
    pub title: String,
    #[serde(default)]
    pub text: String,
}

/// The BS day a result puts on the calendar: a date answer's, a new note's, or a listed note's.
pub fn calendar_date(hit: &SearchHit) -> Option<(i32, u8, u8)> {
    let detail = hit.detail.as_deref()?;

    if hit.id == "nepnote:add" {
        let adding: Adding = serde_json::from_str(detail).ok()?;

        return notes::parse_bs(&adding.bs);
    }

    (hit.id.starts_with("nepdate:") || hit.id.starts_with("nepnote:open:"))
        .then(|| notes::parse_bs(detail))
        .flatten()
}

impl LauncherView {
    /// Your events and notes (read once per result shown).
    pub(super) fn kept_notes(&self) -> Notes {
        if let Some(kept) = self.patro_notes.borrow().as_ref() {
            return kept.clone();
        }

        let kept = Notes::load(&notes::notes_path()).unwrap_or_default();

        self.patro_notes.replace(Some(kept.clone()));
        kept
    }

    /// Read the notes file, change it, write it back; the change's error is shown.
    fn change_notes(
        &mut self,
        change: impl FnOnce(&mut Notes) -> Result<(), String>,
        cx: &mut Context<Self>,
    ) -> bool {
        let path = notes::notes_path();
        let outcome = Notes::load(&path).and_then(|mut kept| {
            change(&mut kept)?;
            kept.save(&path)
        });

        self.patro_notes.replace(None);

        if let Err(error) = &outcome {
            self.notice = Some(format!("Could not save: {error}"));
        }

        cx.notify();
        outcome.is_ok()
    }

    /// Delete the event or note `id`, once confirmed (`confirm`).
    pub(super) fn remove_note(&mut self, id: &str, cx: &mut Context<Self>) {
        self.change_notes(
            |kept| {
                kept.remove(id);
                Ok(())
            },
            cx,
        );
    }

    /// Enter on `nepnote:` results: save a new event or note, or show a listed one's day.
    pub(super) fn patro_enter(&mut self, hit: &SearchHit, cx: &mut Context<Self>) {
        if hit.id == "nepnote:add" {
            let Some(adding) = hit
                .detail
                .as_deref()
                .and_then(|detail| serde_json::from_str::<Adding>(detail).ok())
            else {
                return;
            };

            if adding.title.trim().is_empty() {
                self.notice = Some("Type what it is after the date, then press Enter.".to_owned());
                cx.notify();
                return;
            }

            let Some(date) = notes::parse_bs(&adding.bs) else {
                return;
            };

            let saved = self.change_notes(
                |kept| {
                    kept.add(date, adding.kind, &adding.title, &adding.text, false)
                        .map(|_| ())
                },
                cx,
            );

            if saved {
                // Back to the calendar, on that day.
                self.set_query(&format!("bs {}", adding.bs), cx);
                self.notice = Some(format!("Saved \u{201c}{}\u{201d}", adding.title.trim()));
            }
        } else if hit.id.starts_with("nepnote:open:")
            && let Some(bs) = hit.detail.clone()
        {
            self.set_query(&format!("bs {bs}"), cx);
        }
    }

    /// The picked day's panel. `day` is its cell when the shown month has it.
    pub(super) fn render_patro_day(
        &self,
        date: (i32, u8, u8),
        day: Option<&GridDay>,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let info = aujar_nepali_date::day_info(date.0, date.1, date.2).ok()?;
        let pal = self.palette;
        let line = rgba(pal.border);
        let show_notes = self.settings.patro.show_notes;
        let mine: Vec<notes::Note> = if show_notes {
            self.kept_notes().on(date).into_iter().cloned().collect()
        } else {
            Vec::new()
        };

        let mut under = info.ad_text.clone();

        if let Some(tithi) = day.and_then(|day| day.tithi.as_deref()) {
            under.push_str(" \u{b7} ");
            under.push_str(tithi);
        }

        let header = div()
            .flex()
            .flex_col()
            .child(
                div()
                    .text_base()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(pal.text))
                    .child(info.text_np.clone()),
            )
            .child(div().text_xs().text_color(rgb(pal.text_dim)).child(under));

        let festivals = day.filter(|day| !day.events.is_empty()).map(|day| {
            let red = day.holiday && !day.weekend;

            div()
                .text_sm()
                .text_color(rgb(if red { HOLIDAY } else { pal.text_dim }))
                .child(day.events.join(" / "))
        });

        let small_pill = |id: SharedString, label: String, on: bool| {
            rounded_px(div(), 6.)
                .id(id)
                .flex_shrink_0()
                .px_2()
                .py_0p5()
                .cursor_pointer()
                .text_xs()
                .border_1()
                .when(on, |this| {
                    this.bg(rgb(pal.accent))
                        .border_color(rgb(pal.accent))
                        .text_color(rgb(pal.on_accent))
                })
                .when(!on, |this| {
                    this.border_color(line)
                        .text_color(rgb(pal.text_dim))
                        .hover(|style| style.bg(rgba(pal.hover)))
                })
                .child(label)
        };

        let rows = mine.into_iter().map(|note| {
            let id = note.id.clone();
            let yearly = note.yearly;
            let kind = match note.kind {
                NoteKind::Event => "Event",
                NoteKind::Note => "Note",
            };

            let toggle_id = id.clone();
            let remove_id = id.clone();
            let remove_title = note.title.clone();

            rounded_px(div(), 8.)
                .flex()
                .flex_row()
                .items_start()
                .gap_2()
                .p_2()
                .bg(rgba(pal.subtle))
                .border_1()
                .border_color(line)
                .child(
                    div()
                        .flex_shrink_0()
                        .mt(px(5.))
                        .size(px(8.))
                        .rounded_full()
                        .bg(rgb(if note.kind == NoteKind::Event {
                            pal.accent
                        } else {
                            pal.text_faint
                        })),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w(px(0.))
                        .child(
                            div()
                                .text_sm()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(rgb(pal.text))
                                .child(note.title.clone()),
                        )
                        .when(!note.text.is_empty(), |this| {
                            this.child(
                                div()
                                    .text_xs()
                                    .text_color(rgb(pal.text_dim))
                                    .child(note.text.clone()),
                            )
                        })
                        .child(div().text_xs().text_color(rgb(pal.text_faint)).child(kind)),
                )
                .child(
                    small_pill(
                        SharedString::from(format!("note-yearly-{id}")),
                        "\u{21bb} Every year".to_owned(),
                        yearly,
                    )
                    .tooltip(self.hover_tip(if yearly {
                        "Repeats every year on this BS day: click to stop"
                    } else {
                        "Repeat every year on this BS day"
                    }))
                    .on_click(cx.listener(move |this, _event, _window, cx| {
                        let id = toggle_id.clone();

                        this.change_notes(
                            |kept| {
                                kept.update(
                                    &id,
                                    Change {
                                        yearly: Some(!yearly),
                                        ..Change::default()
                                    },
                                )
                                .map(|_| ())
                            },
                            cx,
                        );
                    })),
                )
                .child(
                    // Deletes: red, with a red wash on hover.
                    rounded_px(div(), 6.)
                        .id(SharedString::from(format!("note-remove-{id}")))
                        .flex_shrink_0()
                        .px_2()
                        .py_0p5()
                        .cursor_pointer()
                        .text_xs()
                        .text_color(rgb(pal.danger))
                        .hover(move |style| style.bg(rgba((pal.danger << 8) | 0x2e)))
                        .tooltip(self.hover_tip("Remove"))
                        .child("\u{2715}")
                        .on_click(cx.listener(move |this, _event, _window, cx| {
                            this.ask_delete(
                                PendingDelete::RemoveNote {
                                    id: remove_id.clone(),
                                    title: remove_title.clone(),
                                },
                                cx,
                            );
                        })),
                )
        });

        let bs = info.bs.clone();
        let add = |id: &'static str, label: &'static str, word: &'static str| {
            let bs = bs.clone();

            rounded_px(div(), 8.)
                .id(id)
                .px_3()
                .py_1()
                .cursor_pointer()
                .text_sm()
                .border_1()
                .border_color(line)
                .text_color(rgb(pal.text))
                .hover(|style| style.bg(rgba(pal.hover)))
                .child(label)
                .on_click(cx.listener(move |this, _event, _window, cx| {
                    this.set_query(&format!("{word} {bs} "), cx);
                }))
        };

        Some(
            rounded_px(div(), 12.)
                .flex()
                .flex_col()
                .gap_2()
                .p_3()
                .bg(rgba(pal.subtle))
                .border_1()
                .border_color(line)
                .child(header)
                .children(festivals)
                .children(rows)
                .when(show_notes, |this| {
                    this.child(
                        div()
                            .flex()
                            .flex_row()
                            .gap_2()
                            .child(add("patro-add-event", "+ Event", "event"))
                            .child(add("patro-add-note", "+ Note", "note")),
                    )
                })
                .into_any_element(),
        )
    }
}

// region:    --- Tests

#[cfg(test)]
#[path = "patro_day_tests.rs"]
mod tests;

// endregion: --- Tests
