//! `aujar nepali-date ...`: today's Bikram Sambat date, a month calendar, conversions and your
//! events and notes on its days. The Aujar GNOME Shell extension reads `--json` for its
//! top-bar date and calendar, and adds and removes notes through `note`. The Patro settings
//! (`[patro]`) decide what the calendar shows.

use anyhow::{Result, anyhow};
use aujar_config::{PatroLabel, Settings};
use aujar_nepali_date::notes::{self, Change, NoteKind, Notes};
use aujar_nepali_date::{Show, month_shown};
use clap::Subcommand;

#[derive(Debug, Subcommand)]
pub enum NoteAction {
    /// Add an event or note: `aujar nepali-date note add 2083-08-27 "Aama's birthday" --yearly`.
    Add {
        /// The BS date (`2083-08-27`); an AD date with `--ad`.
        date: String,
        /// What it is (shown on the calendar).
        #[arg(num_args = 1.., required = true)]
        title: Vec<String>,
        /// `event` (the default) or `note`.
        #[arg(long, default_value = "event")]
        kind: String,
        /// Longer text.
        #[arg(long, default_value = "")]
        text: String,
        /// Again every year on this BS day.
        #[arg(long)]
        yearly: bool,
        /// The date is AD.
        #[arg(long)]
        ad: bool,
    },

    /// Your events and notes: of a BS month (`2083 8`), matching `--find`, or all.
    List {
        year: Option<i32>,
        month: Option<u8>,
        /// Only those whose title or text holds these words.
        #[arg(long)]
        find: Option<String>,
    },

    /// Change one, by its id (from `list`).
    Edit {
        id: String,
        #[arg(long)]
        title: Option<String>,
        #[arg(long)]
        text: Option<String>,
        /// `true` or `false`.
        #[arg(long)]
        yearly: Option<bool>,
    },

    /// Remove one, by its id.
    Remove { id: String },
}

#[derive(Debug, Subcommand)]
pub enum NepaliDateAction {
    /// Today's date in BS (the default).
    Today,

    /// A month laid out as a calendar: `aujar nepali-date month 2082 8` (this month without
    /// numbers).
    Month {
        /// BS year, e.g. 2082.
        year: Option<i32>,
        /// BS month, 1 (Baisakh) to 12 (Chaitra).
        month: Option<u8>,
        /// Festivals only from the kept copy: never ask Hamro Patro (answers at once).
        #[arg(long)]
        offline: bool,
    },

    /// The number of days in each month of a BS year: `aujar nepali-date lengths 2083`.
    Lengths { year: i32 },

    /// Your events and notes on the days.
    Note {
        #[command(subcommand)]
        action: NoteAction,
    },

    /// Convert a date: `bs 2082-08-27` to AD, `ad 2026-12-13` to BS.
    Convert {
        /// The date, with `bs` or `ad` before or after it.
        #[arg(num_args = 1.., required = true)]
        date: Vec<String>,
    },
}

/// What the Patro settings say to show.
fn show(settings: &aujar_config::Patro) -> Show {
    Show {
        festivals: settings.festivals,
        tithi: settings.show_tithi,
        events: settings.show_events,
        notes: settings.show_notes,
    }
}

pub fn run(action: Option<NepaliDateAction>, json: bool) -> Result<()> {
    let settings = Settings::load_or_default().patro;

    match action.unwrap_or(NepaliDateAction::Today) {
        NepaliDateAction::Today => {
            let day = aujar_nepali_date::today().map_err(|error| anyhow!(error))?;

            if json {
                // Today's cell (tithi, festivals, notes), from the kept festivals only, and the
                // top bar's label as the settings say.
                let cell = month_shown(day.bs_year, day.bs_month, show(&settings), false)
                    .ok()
                    .and_then(|view| view.days.into_iter().find(|cell| cell.today));
                let tithi = cell.as_ref().and_then(|cell| cell.tithi.clone());
                let label = match (settings.top_bar, &tithi) {
                    (PatroLabel::DayMonthTithi, Some(tithi)) => {
                        format!("{} \u{b7} {}", day.short_np, tithi.trim_end_matches('*'))
                    }
                    (PatroLabel::Full, _) => day.text_np.clone(),
                    _ => day.short_np.clone(),
                };
                let mut out = serde_json::to_value(&day)?;

                out["label"] = label.into();
                out["tithi"] = tithi.into();
                out["events"] = cell
                    .as_ref()
                    .map(|cell| cell.events.clone())
                    .unwrap_or_default()
                    .into();
                out["notes"] =
                    serde_json::to_value(cell.map(|cell| cell.notes).unwrap_or_default())?;

                println!("{out}");
            } else {
                println!("{}", day.text_np);
                println!("{}", day.text_en);
                println!("{} AD \u{b7} FY {}", day.ad_text, day.fiscal_year);
            }
        }
        NepaliDateAction::Month {
            year,
            month,
            offline,
        } => {
            let (year, month) = match (year, month) {
                (Some(year), Some(month)) => (year, month),
                (None, None) => {
                    let today = aujar_nepali_date::today().map_err(|error| anyhow!(error))?;

                    (today.bs_year, today.bs_month)
                }
                _ => return Err(anyhow!("give both the year and the month, or neither")),
            };
            // Festivals, holidays and tithis from Hamro Patro (kept for a week), and your notes.
            let view = month_shown(year, month, show(&settings), !offline)
                .map_err(|error| anyhow!(error))?;

            if json {
                println!("{}", serde_json::to_string(&view)?);
            } else {
                print_month(&view);
            }
        }
        NepaliDateAction::Lengths { year } => {
            let lengths = aujar_nepali_date::month_lengths(year).map_err(|error| anyhow!(error))?;

            if json {
                println!("{}", serde_json::to_string(&lengths)?);
            } else {
                let names = aujar_nepali_date::names::MONTHS_EN;

                for (name, length) in names.iter().zip(&lengths) {
                    println!("{name:<10} {length}");
                }
            }
        }
        NepaliDateAction::Note { action } => run_note(action, json)?,
        NepaliDateAction::Convert { date } => {
            let query = date.join(" ");
            let answer = aujar_nepali_date::answer(&query).ok_or_else(|| {
                anyhow!("`{query}` is not a date to convert (try `bs 2082-08-27`)")
            })?;

            if json {
                println!(
                    "{}",
                    serde_json::json!({
                        "title": answer.title,
                        "subtitle": answer.subtitle,
                        "date": answer.copy,
                        "bs": answer.bs,
                    })
                );
            } else {
                println!("{}", answer.title);
                println!("{}", answer.subtitle);
            }
        }
    }

    Ok(())
}

fn run_note(action: NoteAction, json: bool) -> Result<()> {
    let path = notes::notes_path();
    let mut kept = Notes::load(&path).map_err(|error| anyhow!(error))?;

    match action {
        NoteAction::Add {
            date,
            title,
            kind,
            text,
            yearly,
            ad,
        } => {
            let kind = NoteKind::parse(&kind)
                .ok_or_else(|| anyhow!("--kind is `event` or `note`, not `{kind}`"))?;
            let parsed = notes::parse_bs(&aujar_nepali_date::names::ascii_digits(&date))
                .ok_or_else(|| anyhow!("`{date}` is not a date like 2083-08-27"))?;
            let date = if ad {
                let day = aujar_nepali_date::day_info_ad(parsed.0, parsed.1, parsed.2)
                    .map_err(|error| anyhow!(error))?;

                (day.bs_year, day.bs_month, day.bs_day)
            } else {
                parsed
            };
            let id = kept
                .add(date, kind, &title.join(" "), &text, yearly)
                .map_err(|error| anyhow!(error))?;

            kept.save(&path).map_err(|error| anyhow!(error))?;

            if json {
                println!("{}", serde_json::json!({ "id": id }));
            } else {
                println!("Added ({id}).");
            }
        }
        NoteAction::List { year, month, find } => {
            let mut found: Vec<&notes::Note> = match (&find, year, month) {
                (Some(words), _, _) => kept.search(words),
                (None, Some(year), Some(month)) => kept
                    .notes
                    .iter()
                    .filter(|note| {
                        note.date().is_some_and(|(y, m, _)| {
                            m == month && (y == year || (note.yearly && y < year))
                        })
                    })
                    .collect(),
                (None, None, None) => kept.notes.iter().collect(),
                _ => return Err(anyhow!("give both the year and the month, or neither")),
            };

            found.sort_by(|a, b| a.bs.cmp(&b.bs));

            if json {
                println!("{}", serde_json::to_string(&found)?);
            } else if found.is_empty() {
                println!("No events or notes.");
            } else {
                for note in found {
                    let repeat = if note.yearly { " (every year)" } else { "" };

                    println!(
                        "{}  {}  {}{repeat}  [{}]",
                        note.bs,
                        note.id,
                        note.title,
                        match note.kind {
                            NoteKind::Event => "event",
                            NoteKind::Note => "note",
                        }
                    );

                    if !note.text.is_empty() {
                        println!("            {}", note.text);
                    }
                }
            }
        }
        NoteAction::Edit {
            id,
            title,
            text,
            yearly,
        } => {
            let changed = kept
                .update(
                    &id,
                    Change {
                        title,
                        text,
                        yearly,
                    },
                )
                .map_err(|error| anyhow!(error))?;

            if !changed {
                return Err(anyhow!("no event or note `{id}`"));
            }

            kept.save(&path).map_err(|error| anyhow!(error))?;
            println!("Changed.");
        }
        NoteAction::Remove { id } => {
            if !kept.remove(&id) {
                return Err(anyhow!("no event or note `{id}`"));
            }

            kept.save(&path).map_err(|error| anyhow!(error))?;
            println!("Removed.");
        }
    }

    Ok(())
}

/// The month as a text grid, Sunday first.
fn print_month(view: &aujar_nepali_date::MonthView) {
    println!("{}  ({})", view.title_np, view.ad_span);
    println!("{}", view.weekdays.join("  "));

    let mut line = "     ".repeat(usize::from(view.first_weekday));

    for day in &view.days {
        let mark = if day.today { '*' } else { ' ' };

        line.push_str(&format!("{:>3}{mark} ", day.day));

        if day.weekday == 6 {
            println!("{}", line.trim_end());
            line.clear();
        }
    }

    if !line.is_empty() {
        println!("{}", line.trim_end());
    }

    // The month's festivals, a line each (holidays marked).
    let festive: Vec<_> = view
        .days
        .iter()
        .filter(|day| !day.events.is_empty())
        .collect();

    if !festive.is_empty() {
        println!();
    }

    for day in festive {
        let mark = if day.holiday && !day.weekend {
            " (holiday)"
        } else {
            ""
        };

        println!("{:>3}  {}{mark}", day.day, day.events.join(" / "));
    }

    // Your events and notes.
    let noted: Vec<_> = view
        .days
        .iter()
        .filter(|day| !day.notes.is_empty())
        .collect();

    if !noted.is_empty() {
        println!("\nYours:");
    }

    for day in noted {
        for note in &day.notes {
            println!("{:>3}  {}  [{}]", day.day, note.title, note.id);
        }
    }
}
