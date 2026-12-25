//! A note's reminder: it comes as a notification that can be put off, and until it is answered it
//! stands in the note too.

use super::{Notebook, Target, notes::NoteForm, when};
use crate::{
    bridge::{UI_SENDER, UiMessage},
    support::{
        ask::{Answer, ask},
        text::first_chars,
        time::now_secs,
    },
};
use aujar_vault::notes::{
    Note, Notes,
    remind::{Repeat, Unit},
};
use gpui::{AnyElement, Context, Div, FontWeight, Window, div, prelude::*, px, rgb, rgba};

const SHORT: u64 = 10 * 60;
const HOUR: u64 = 60 * 60;

/// Show the reminders that have come, each once. Called off the UI thread.
pub(crate) fn ring_due() {
    let now = now_secs();
    let due = Notes::open(&aujar_vault::notes_path())
        .and_then(|mut notes| notes.take_due(now, |repeat, at| when::next(repeat, at, now)));

    match due {
        Ok(due) => {
            for note in due {
                // Each waits for its answer.
                std::thread::spawn(move || ring(&note));
            }
        }
        Err(error) => tracing::warn!(%error, "could not read the notes for reminders"),
    }
}

fn ring(note: &Note) {
    let title = first_chars(note.heading(), 80);
    let body = body(note);
    let answer = ask(
        &title,
        &body,
        &[
            ("default", "Open"),
            ("done", "Done"),
            ("short", "In 10 minutes"),
            ("hour", "In 1 hour"),
        ],
    );
    let send = |message: UiMessage| {
        if let Some(sender) = UI_SENDER.get() {
            let _ = sender.try_send(message);
        }
    };
    let chosen = match &answer {
        Answer::Chosen(name) => name.as_str(),
        Answer::Closed => return,
        // It has no buttons: the note itself has them.
        Answer::Plain => return send(UiMessage::NoteRings(note.id.clone())),
    };
    let until = match chosen {
        "done" => None,
        "short" => Some(now_secs() + SHORT),
        "hour" => Some(now_secs() + HOUR),
        _ => return send(UiMessage::Notebook(Target::Note(note.id.clone()))),
    };
    let kept = Notes::open(&aujar_vault::notes_path())
        .and_then(|mut notes| settle(&mut notes, &note.id, note.rang, until));

    if let Err(error) = kept {
        tracing::warn!(%error, "the answer to a reminder was not saved");
    }
}

/// The note under its heading, which is its first line when it has no title.
fn body(note: &Note) -> String {
    let text = note.plain_text();
    let rest = text.strip_prefix(note.heading()).unwrap_or(&text);

    first_chars(rest.trim(), 300)
}

/// Answer the reminder that came at `rang`, or put it off. One already answered, or a newer one,
/// is left as it is.
fn settle(
    notes: &mut Notes,
    id: &str,
    rang: Option<u64>,
    until: Option<u64>,
) -> std::io::Result<()> {
    if rang.is_none() || notes.get(id).is_none_or(|note| note.rang != rang) {
        return Ok(());
    }

    notes
        .edit(id, None, |note| match until {
            Some(until) => note.snooze(until),
            None => note.answer(),
        })
        .map(drop)
}

/// When it reminds by itself, not when it was put off to.
fn own_time(note: &Note) -> Option<u64> {
    note.remind_at.or(note.snoozed)
}

/// What a note's reminder is, for a tip or a list.
pub(super) fn said(note: &Note, now: u64) -> Option<String> {
    let mut text = match (note.rang, note.next_reminder()) {
        (Some(rang), _) => format!("Came {}", when::text(rang, now)),
        (None, Some(at)) => when::text(at, now),
        _ => return None,
    };

    if let Some(repeat) = &note.repeat {
        text.push_str(", ");
        text.push_str(&when::repeat_text(repeat));
    }

    Some(text)
}

impl Notebook {
    /// Change the open note's reminder. It is written at once, also in a note that is locked
    /// against typing.
    fn change_reminder(&mut self, change: impl Fn(&mut Note), cx: &mut Context<Self>) {
        let Some(form) = self.form.as_mut() else {
            return;
        };

        change(&mut form.note);

        match form.id().map(str::to_owned) {
            Some(id) => {
                let kept = self.notes.edit(&id, None, change);

                self.report(kept.map_err(|error| error.to_string()));
                cx.notify();
            }
            // With the note, once there is something in it.
            None => self.note_changed(cx),
        }
    }

    pub(super) fn set_reminder(
        &mut self,
        at: Option<u64>,
        repeat: Option<Repeat>,
        cx: &mut Context<Self>,
    ) {
        self.change_reminder(|note| note.set_reminder(at, repeat.clone()), cx);
    }

    /// Repeat the reminder that is set, or not.
    fn repeat_reminder(&mut self, repeat: Option<Repeat>, cx: &mut Context<Self>) {
        let Some(at) = self.form.as_ref().and_then(|form| own_time(&form.note)) else {
            return;
        };
        let at = match &repeat {
            Some(repeat) => when::begin(repeat, at, now_secs()),
            None => Some(at),
        };

        self.set_reminder(at, repeat, cx);
    }

    fn settle_reminder(&mut self, until: Option<u64>, window: &mut Window, cx: &mut Context<Self>) {
        self.change_reminder(
            |note| match until {
                Some(until) => note.snooze(until),
                None => note.answer(),
            },
            cx,
        );
        self.sticky_answered(window, cx);
    }

    /// One that came and is not answered, over the note.
    pub(super) fn ringing(&self, form: &NoteForm, cx: &mut Context<Self>) -> Option<AnyElement> {
        let look = self.look;
        let rang = form.note.rang?;
        let now = now_secs();
        let later = [
            ("In 10 minutes", Some(now + SHORT)),
            ("In 1 hour", Some(now + HOUR)),
            ("Tomorrow", when::parse("tomorrow 9:00", now)),
        ];

        Some(
            self.reminder_row()
                .bg(rgba((look.warn << 8) | 0x24))
                .child(self.icon("icons/clock.svg", 14., look.warn))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(120.))
                        .text_size(px(13.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgb(look.ink))
                        .child(when::text(rang, now)),
                )
                .child(
                    self.button("reminder-done", "Done", true)
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.settle_reminder(None, window, cx);
                        })),
                )
                .children(later.into_iter().filter_map(|(label, until)| {
                    let until = until?;

                    Some(self.button(label, label, false).on_click(cx.listener(
                        move |this, _, window, cx| this.settle_reminder(Some(until), window, cx),
                    )))
                }))
                .into_any_element(),
        )
    }

    fn reminder_row(&self) -> Div {
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_2()
            .flex_shrink_0()
            .px_4()
            .py_2()
            .border_t_1()
            .border_color(rgba(self.look.line))
    }

    /// Under the note: when to remind, or what is set and how it repeats.
    pub(super) fn reminder_tray(&self, form: &NoteForm, cx: &mut Context<Self>) -> AnyElement {
        let now = now_secs();
        let row = self.reminder_row();
        let Some(at) = form.note.next_reminder() else {
            let quick = [
                ("In 1 hour", "1h"),
                ("Tonight", "today 20:00"),
                ("Tomorrow", "tomorrow 9:00"),
                ("Next week", "7d"),
            ];

            return row
                .children(quick.into_iter().filter_map(|(label, text)| {
                    let at = when::parse(text, now)?;

                    Some(self.button(label, label, false).on_click(
                        cx.listener(move |this, _, _, cx| this.set_reminder(Some(at), None, cx)),
                    ))
                }))
                .child(self.boxed(form.remind.clone()).min_w(px(200.)))
                .into_any_element();
        };
        let set = form.note.repeat.as_ref();
        let own_at = own_time(&form.note).unwrap_or(at);
        let ways = [
            ("Once", None),
            ("Daily", Some(Repeat::new(1, Unit::Day))),
            ("Weekdays", Some(Repeat::on(&Repeat::WORKDAYS))),
            ("Weekly", Some(Repeat::new(1, Unit::Week))),
            ("Monthly", Some(when::monthly(own_at, Unit::Month))),
            ("Yearly", Some(when::monthly(own_at, Unit::Year))),
        ];
        let is = |way: &Option<Repeat>| match (way, set) {
            (Some(way), Some(set)) => {
                (way.every, way.unit, &way.days) == (set.every, set.unit, &set.days)
            }
            (None, None) => true,
            _ => false,
        };
        let own = set.is_some() && !ways.iter().any(|(_, way)| is(way));
        let mut text = when::text(at, now);

        // The others are seen in what is picked.
        if let Some(repeat) = set.filter(|_| own) {
            text.push_str(", ");
            text.push_str(&when::repeat_text(repeat));
        }

        if form.note.snoozed == Some(at) {
            text.push_str(" (put off)");
        }

        row.child(self.dim(text).flex_1().min_w(px(150.)))
            .child(
                self.button("no-reminder", "Remove reminder", false)
                    .on_click(cx.listener(|this, _, _, cx| this.set_reminder(None, None, cx))),
            )
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_wrap()
                    .gap(px(4.))
                    .children(ways.into_iter().map(|(label, way)| {
                        self.chip(label, is(&way), label).on_click(cx.listener(
                            move |this, _, _, cx| {
                                this.repeat_reminder(way.clone(), cx);
                            },
                        ))
                    })),
            )
            .into_any_element()
    }
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_notification_says_its_title_once() {
        let mut note = Note::from_text("Call Sita\nabout the trip");

        assert_eq!(body(&note), "about the trip");
        note.title = "Trip".into();
        assert_eq!(body(&note), "Call Sita\nabout the trip");
        assert_eq!(body(&Note::from_text("Call Sita")), "");
    }

    #[test]
    fn only_the_reminder_that_was_shown_is_answered() {
        let dir = tempfile::tempdir().unwrap();
        let mut notes = Notes::open(&dir.path().join("notes.json")).unwrap();
        let mut note = Note::from_text("Call Sita");

        note.rang = Some(100);

        let id = notes.add(note, 1).unwrap();

        // The notification of an earlier one, still on the screen.
        settle(&mut notes, &id, Some(50), None).unwrap();
        assert_eq!(notes.get(&id).unwrap().rang, Some(100));
        settle(&mut notes, &id, Some(100), Some(700)).unwrap();
        assert_eq!(notes.get(&id).unwrap().next_reminder(), Some(700));
        // Clicked twice.
        settle(&mut notes, &id, Some(100), None).unwrap();
        assert_eq!(notes.get(&id).unwrap().snoozed, Some(700));
    }
}

// endregion: --- Tests
