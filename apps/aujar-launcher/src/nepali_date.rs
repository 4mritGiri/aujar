//! `aujar nepali-date ...`: today's Bikram Sambat date, a month calendar and conversions. The
//! Aujar GNOME Shell extension reads `--json` for its top-bar date and calendar.

use anyhow::{Result, anyhow};
use clap::Subcommand;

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

    /// Convert a date: `bs 2082-08-27` to AD, `ad 2026-12-13` to BS.
    Convert {
        /// The date, with `bs` or `ad` before or after it.
        #[arg(num_args = 1.., required = true)]
        date: Vec<String>,
    },
}

pub fn run(action: Option<NepaliDateAction>, json: bool) -> Result<()> {
    match action.unwrap_or(NepaliDateAction::Today) {
        NepaliDateAction::Today => {
            let day = aujar_nepali_date::today().map_err(|error| anyhow!(error))?;

            if json {
                println!("{}", serde_json::to_string(&day)?);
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
            let mut view = aujar_nepali_date::month(year, month).map_err(|error| anyhow!(error))?;

            // Festivals, holidays and tithis from Hamro Patro (kept for a week).
            if let Some(days) = aujar_nepali_date::patro::festivals(year, month, !offline) {
                aujar_nepali_date::patro::apply(&mut view, &days);
            }

            if json {
                println!("{}", serde_json::to_string(&view)?);
            } else {
                print_month(&view);
            }
        }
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
}
