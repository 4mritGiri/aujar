//! Festivals, holidays and tithis from Hamro Patro, for the calendar's days.
//!
//! The dates themselves stay npdatetime's: Hamro Patro's days are matched to them by their AD
//! date, so a gap in its answer leaves a day plain instead of shifting the month.
//!
//! The request is `https://www.hamropatro.com/_hp/calendar-month/<year>/<month>?locale=np`:
//! only the BS year and month are sent. Each month is kept for a week in the cache folder
//! (`~/.cache/aujar/patro/2083-08.json`), parsed into [`PatroDay`]s, never as Hamro Patro's
//! raw answer. After a week it is asked again; while that fails, the old copy is used.

use crate::calendar::MonthView;
use serde::{Deserialize, Serialize};
use std::{
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, SystemTime},
};

/// How long a fetched month is used before it is asked for again.
pub const FRESH_FOR: Duration = Duration::from_secs(7 * 24 * 60 * 60);
/// Hamro Patro's month is about 45 KB; anything far bigger is not its answer.
const MAX_BYTES: &str = "1000000";

/// One day's festivals and tithi.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PatroDay {
    /// The AD date it is for: `2026-12-13`.
    pub ad: String,
    /// `चतुर्थी`; `*` after it when the tithi changes during the day.
    #[serde(default)]
    pub tithi: Option<String>,
    /// Festivals and days of the date, in Nepali.
    #[serde(default)]
    pub events: Vec<String>,
    /// A public holiday (weekends included).
    #[serde(default)]
    pub holiday: bool,
    /// A weekend holiday (Saturday, and Sunday since Nepal's two-day weekend).
    #[serde(default)]
    pub weekend: bool,
}

/// Hamro Patro's address for the BS month.
pub fn url(year: i32, month: u8) -> String {
    format!("https://www.hamropatro.com/_hp/calendar-month/{year}/{month}?locale=np")
}

/// The days of Hamro Patro's answer (its month and the days around it).
pub fn parse(answer: &serde_json::Value) -> Result<Vec<PatroDay>, String> {
    let days = answer
        .get("days")
        .and_then(serde_json::Value::as_array)
        .ok_or("Hamro Patro's answer has no days")?;

    let text = |value: &serde_json::Value, key: &str| -> Option<String> {
        value
            .get(key)
            .and_then(serde_json::Value::as_str)
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .map(str::to_owned)
    };
    let number = |value: &serde_json::Value, key: &str| value.get(key)?.as_i64();
    let flag = |value: &serde_json::Value, key: &str| {
        value
            .get(key)
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false)
    };

    let mut out = Vec::with_capacity(days.len());

    for day in days {
        let (Some(year), Some(month), Some(date)) = (
            number(day, "year_ad"),
            number(day, "month_ad"),
            number(day, "day_ad"),
        ) else {
            continue;
        };

        let tithi = text(day, "tithiShort").map(|tithi| {
            if flag(day, "tithiShifted") {
                format!("{tithi}*")
            } else {
                tithi
            }
        });

        let events = day
            .get("patroEvent")
            .and_then(|event| event.get("items"))
            .and_then(serde_json::Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(|item| text(item, "titleNp").or_else(|| text(item, "titleEn")))
                    .collect()
            })
            .unwrap_or_default();

        out.push(PatroDay {
            ad: format!("{year}-{month:02}-{date:02}"),
            tithi,
            events,
            holiday: flag(day, "isHoliday"),
            weekend: flag(day, "isWeekendHoliday"),
        });
    }

    if out.is_empty() {
        return Err("Hamro Patro's answer has no dates".to_owned());
    }

    Ok(out)
}

/// Put the festivals on the month's days (and the neighbouring days in its grid).
pub fn apply(view: &mut MonthView, days: &[PatroDay]) {
    let find = |ad: &str| days.iter().find(|day| day.ad == ad);

    for day in view.days.iter_mut().chain(view.cells.iter_mut().flatten()) {
        if let Some(found) = find(&day.ad) {
            day.tithi = found.tithi.clone();
            day.events = found.events.clone();
            day.holiday = found.holiday;
            day.weekend = found.weekend;
        }
    }

    view.festivals = true;
}

/// Where fetched months are kept: `$XDG_CACHE_HOME/aujar/patro` (`%LOCALAPPDATA%` on
/// Windows).
pub fn cache_dir() -> PathBuf {
    let base = if cfg!(windows) {
        std::env::var_os("LOCALAPPDATA").map(PathBuf::from)
    } else {
        std::env::var_os("XDG_CACHE_HOME")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".cache")))
    };

    base.unwrap_or_else(std::env::temp_dir)
        .join("aujar")
        .join("patro")
}

fn cache_file(dir: &Path, year: i32, month: u8) -> PathBuf {
    dir.join(format!("{year}-{month:02}.json"))
}

/// The kept copy of the month, and whether it is still fresh.
pub fn cached(dir: &Path, year: i32, month: u8) -> Option<(Vec<PatroDay>, bool)> {
    let file = cache_file(dir, year, month);
    let text = std::fs::read_to_string(&file).ok()?;
    let days: Vec<PatroDay> = serde_json::from_str(&text).ok()?;
    let age = std::fs::metadata(&file)
        .and_then(|meta| meta.modified())
        .ok()
        .and_then(|modified| SystemTime::now().duration_since(modified).ok())
        .unwrap_or(Duration::MAX);

    Some((days, age < FRESH_FOR))
}

/// Keep the month (written whole, then renamed into place).
pub fn store(dir: &Path, year: i32, month: u8, days: &[PatroDay]) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|error| error.to_string())?;

    let file = cache_file(dir, year, month);
    let part = file.with_extension("json.part");
    let text = serde_json::to_string(days).map_err(|error| error.to_string())?;

    std::fs::write(&part, text).map_err(|error| error.to_string())?;
    std::fs::rename(&part, &file).map_err(|error| error.to_string())
}

/// Ask Hamro Patro for the month (with the system `curl`, HTTPS only).
pub fn fetch(year: i32, month: u8) -> Result<Vec<PatroDay>, String> {
    let output = Command::new("curl")
        .args([
            "-sS",
            "--fail",
            "--location",
            "--max-time",
            "10",
            "--max-filesize",
            MAX_BYTES,
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "--user-agent",
            "Mozilla/5.0 (X11; Linux x86_64) aujar/0.1",
            "--header",
            "Accept: application/json",
            "--",
            &url(year, month),
        ])
        .stdin(Stdio::null())
        .output()
        .map_err(|error| {
            if error.kind() == std::io::ErrorKind::NotFound {
                "`curl` is not installed".to_owned()
            } else {
                format!("could not run curl: {error}")
            }
        })?;

    if !output.status.success() {
        return Err(match output.status.code() {
            Some(6 | 7) => "no internet connection".to_owned(),
            Some(22) => "Hamro Patro refused the request".to_owned(),
            Some(28) => "Hamro Patro did not answer in time".to_owned(),
            _ => "the request to Hamro Patro failed".to_owned(),
        });
    }

    let answer: serde_json::Value = serde_json::from_slice(&output.stdout)
        .map_err(|_| "Hamro Patro's answer is not JSON".to_owned())?;

    parse(&answer)
}

/// The month's festivals: the kept copy while fresh, else Hamro Patro's (kept for next time),
/// else the old copy. With `online` false only the kept copy is read. `None` when there is
/// nothing to show.
pub fn festivals(year: i32, month: u8, online: bool) -> Option<Vec<PatroDay>> {
    let dir = cache_dir();
    let kept = cached(&dir, year, month);

    if let Some((days, true)) = &kept {
        return Some(days.clone());
    }

    if online {
        if let Ok(days) = fetch(year, month) {
            let _ = store(&dir, year, month, &days);

            return Some(days);
        }
    }

    kept.map(|(days, _)| days)
}

// region:    --- Tests

#[cfg(test)]
#[path = "patro_tests.rs"]
mod tests;

// endregion: --- Tests
