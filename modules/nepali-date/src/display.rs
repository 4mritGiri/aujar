//! A month as the calendars show it: npdatetime's days, with Hamro Patro's festivals and your
//! notes put on them as the Patro settings say. The launcher, the top bar (through
//! `aujar nepali-date month --json`) and the command line all draw from this.

use crate::calendar::{MonthView, month};
use crate::notes::{self, Notes};
use crate::patro;

/// What the calendar shows (the Patro settings).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Show {
    /// Festivals, holidays and tithis from Hamro Patro.
    pub festivals: bool,
    pub tithi: bool,
    /// The first festival in a day's cell.
    pub events: bool,
    /// Your events and notes.
    pub notes: bool,
}

impl Default for Show {
    fn default() -> Self {
        Self {
            festivals: true,
            tithi: true,
            events: true,
            notes: true,
        }
    }
}

/// The BS month `year`-`month` to draw. With `online` false, festivals come only from the
/// kept copy (nothing is asked). A notes file that cannot be read leaves the days without
/// notes; [`Notes::load`] says why.
pub fn month_shown(
    year: i32,
    month_number: u8,
    show: Show,
    online: bool,
) -> Result<MonthView, String> {
    let mut view = month(year, month_number)?;

    if show.festivals
        && let Some(days) = patro::festivals(year, month_number, online)
    {
        patro::apply(&mut view, &days);
    }

    if !show.tithi {
        for day in view.days.iter_mut().chain(view.cells.iter_mut().flatten()) {
            day.tithi = None;
        }
    }

    view.cell_events = show.events;

    if show.notes
        && let Ok(kept) = Notes::load(&notes::notes_path())
    {
        notes::apply(&mut view, &kept);
    }

    Ok(view)
}
