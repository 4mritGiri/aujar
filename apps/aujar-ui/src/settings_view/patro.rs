//! Patro: the Nepali calendar. What the calendars show (Hamro Patro's festivals and tithis,
//! your notes), what the top bar's date says, and where your notes are kept.

use super::SettingsView;
use aujar_config::PatroLabel;
use gpui::{AnyElement, Context, SharedString, div, prelude::*};

impl SettingsView {
    pub(super) fn patro_page(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let labels = self.choices(
            PatroLabel::ALL
                .into_iter()
                .map(|label| {
                    self.pill(
                        SharedString::from(format!("patro-label-{label:?}")),
                        label.name(),
                        self.settings.patro.top_bar == label,
                    )
                    .on_click(cx.listener(move |this, _event, _window, cx| {
                        this.mutate(cx, |settings| settings.patro.top_bar = label);
                    }))
                })
                .collect(),
        );

        let notes_path = aujar_nepali_date::notes::notes_path();

        vec![
            self.section(
                "Calendar",
                vec![
                    toggle_row!(
                        self,
                        cx,
                        "patro-plugin",
                        "Nepali dates in the launcher",
                        "miti, bs 2083-08-27, ad 2026-12-13, and event / note / notes",
                        plugins.nepali_date
                    ),
                    toggle_row!(
                        self,
                        cx,
                        "patro-festivals",
                        "Festivals and holidays",
                        "From Hamro Patro: only the BS year and month are sent, and each month is kept for a week (~/.cache/aujar/patro). Off: dates only, nothing is asked online",
                        patro.festivals
                    ),
                    toggle_row!(
                        self,
                        cx,
                        "patro-tithi",
                        "Tithi",
                        "Under each day (from Hamro Patro); * when it changes during the day",
                        patro.show_tithi
                    ),
                    toggle_row!(
                        self,
                        cx,
                        "patro-events",
                        "Festival names in the days",
                        "The first festival in each day's cell; all are listed under the month anyway",
                        patro.show_events
                    ),
                ],
            ),
            self.section(
                "Top bar",
                vec![self.row(
                    "Date next to the clock",
                    "२७ मंसिर, २७ मंसिर · चतुर्थी, or २७ मंसिर २०८३, आइतबार. Needs the Aujar GNOME extension (aujar gnome-extension install)",
                    labels,
                )],
            ),
            self.section(
                "Your events and notes",
                vec![
                    toggle_row!(
                        self,
                        cx,
                        "patro-notes",
                        "Show them on the calendar",
                        "Click a day for + Event / + Note, or type event 2083-08-27 Wedding | at 4 pm. notes lists the coming ones",
                        patro.show_notes
                    ),
                    self.row(
                        "Kept in",
                        &format!(
                            "{} \u{2014} on this computer only, readable by you alone. Also: aujar nepali-date note list|add|edit|remove",
                            notes_path.display()
                        ),
                        div(),
                    ),
                ],
            ),
        ]
    }
}
