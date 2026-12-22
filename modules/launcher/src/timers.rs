//! Timers (`timer 5m tea` in the launcher, `aujar timer start 5m tea`): each one is an
//! `aujar timer start` process that waits, then shows a notification.
//!
//! A running timer keeps a small file in `<state dir>/timers/<id>.json` so the launcher can
//! list it with the time left. Cancelling deletes the file; the process notices within a
//! second and ends without a notification. Works the same on every platform: no signals.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// The longest timer: a week.
pub const MAX_SECONDS: u64 = 7 * 24 * 3600;
/// The longest label.
pub const LABEL_MAX: usize = 60;

/// One running timer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Timer {
    /// Letters and digits only (it is part of a file name and a result id).
    pub id: String,
    /// What it is for (`tea`); may be empty.
    pub label: String,
    /// How long it was set for.
    pub seconds: u64,
    /// When it goes off, in seconds since the Unix epoch.
    pub ends: u64,
}

impl Timer {
    /// A timer for `seconds` from `now`.
    pub fn new(seconds: u64, label: &str, now: u64) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.subsec_nanos())
            .unwrap_or(0);

        Self {
            id: format!("{now:x}{nanos:08x}{:x}", std::process::id()),
            label: clean_label(label),
            seconds,
            ends: now + seconds,
        }
    }

    /// Seconds left at `now`.
    pub fn left(&self, now: u64) -> u64 {
        self.ends.saturating_sub(now)
    }

    /// `Tea` or `5 min timer`, for titles and notifications.
    pub fn name(&self) -> String {
        if self.label.is_empty() {
            format!("{} timer", describe(self.seconds))
        } else {
            self.label.clone()
        }
    }
}

/// Seconds since the Unix epoch.
pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// `5m`, `90s`, `1h30m`, `2h`, `1d`; a bare number is minutes. `None` for anything else, for
/// zero, or past [`MAX_SECONDS`].
pub fn parse_duration(text: &str) -> Option<u64> {
    let text = text.trim().to_lowercase();

    if text.is_empty() || text.len() > 16 || !text.starts_with(|c: char| c.is_ascii_digit()) {
        return None;
    }

    if text.chars().all(|c| c.is_ascii_digit()) {
        return text
            .parse::<u64>()
            .ok()?
            .checked_mul(60)
            .filter(|s| (1..=MAX_SECONDS).contains(s));
    }

    let mut total: u64 = 0;
    let mut number = String::new();

    for c in text.chars() {
        if c.is_ascii_digit() {
            number.push(c);
            continue;
        }

        let unit = match c {
            'd' => 86_400,
            'h' => 3_600,
            'm' => 60,
            's' => 1,
            _ => return None,
        };
        let value: u64 = std::mem::take(&mut number).parse().ok()?;

        total = total.checked_add(value.checked_mul(unit)?)?;
    }

    // `5m30` is not a duration: every number needs its unit.
    (number.is_empty() && (1..=MAX_SECONDS).contains(&total)).then_some(total)
}

/// `5 min`, `1 h 30 min`, `45 s`, `2 d`.
pub fn describe(seconds: u64) -> String {
    let parts = [
        (seconds / 86_400, "d"),
        (seconds % 86_400 / 3_600, "h"),
        (seconds % 3_600 / 60, "min"),
        (seconds % 60, "s"),
    ];
    let words: Vec<String> = parts
        .iter()
        .filter(|(value, _)| *value > 0)
        .map(|(value, unit)| format!("{value} {unit}"))
        .collect();

    if words.is_empty() {
        "0 s".to_owned()
    } else {
        words.join(" ")
    }
}

/// `4:05` or `1:02:03`: the time left, as a clock counts down.
pub fn clock(seconds: u64) -> String {
    let (hours, minutes, secs) = (seconds / 3600, seconds % 3600 / 60, seconds % 60);

    if hours > 0 {
        format!("{hours}:{minutes:02}:{secs:02}")
    } else {
        format!("{minutes}:{secs:02}")
    }
}

/// A label as it is kept: one line, no control characters, at most [`LABEL_MAX`] characters.
pub fn clean_label(label: &str) -> String {
    label
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .filter(|c| !c.is_control() && *c != ':')
        .take(LABEL_MAX)
        .collect()
}

/// Whether `id` could name a timer (so it is safe in a path).
pub fn valid_id(id: &str) -> bool {
    (1..=48).contains(&id.len()) && id.chars().all(|c| c.is_ascii_alphanumeric())
}

/// `<state dir>/timers`.
pub fn dir() -> PathBuf {
    aujar_config::platform::state_dir().join("timers")
}

fn file_in(dir: &Path, id: &str) -> PathBuf {
    dir.join(format!("{id}.json"))
}

/// Record `timer` as running.
pub fn save_in(dir: &Path, timer: &Timer) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(dir)?;

    let path = file_in(dir, &timer.id);
    let json = serde_json::to_vec(timer).map_err(std::io::Error::other)?;

    std::fs::write(&path, json)?;
    Ok(path)
}

/// The running timers, soonest first. Files of timers long past (a process that was killed)
/// are tidied away.
pub fn list_in(dir: &Path, now: u64) -> Vec<Timer> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };

    let mut timers: Vec<Timer> = entries
        .flatten()
        .filter(|entry| entry.path().extension().is_some_and(|ext| ext == "json"))
        .filter_map(|entry| {
            let timer: Timer = serde_json::from_slice(&std::fs::read(entry.path()).ok()?).ok()?;

            // A minute after it went off, its process is surely gone.
            if timer.ends + 60 < now || !valid_id(&timer.id) {
                let _ = std::fs::remove_file(entry.path());
                return None;
            }

            Some(timer)
        })
        .collect();

    timers.sort_by_key(|timer| timer.ends);
    timers
}

/// Cancel the timer `id` (or every timer, for `all`); how many were cancelled.
pub fn cancel_in(dir: &Path, id: &str) -> usize {
    let ids: Vec<String> = if id == "all" {
        list_in(dir, now())
            .into_iter()
            .map(|timer| timer.id)
            .collect()
    } else if valid_id(id) {
        vec![id.to_owned()]
    } else {
        Vec::new()
    };

    ids.iter()
        .filter(|id| std::fs::remove_file(file_in(dir, id)).is_ok())
        .count()
}

/// The running timers.
pub fn list() -> Vec<Timer> {
    list_in(&dir(), now())
}

/// Wait for `timer` (recorded at `path`) to go off. `true` when it did, `false` when it was
/// cancelled (its file deleted) first.
pub fn wait(timer: &Timer, path: &Path) -> bool {
    loop {
        if !path.exists() {
            return false;
        }

        let left = timer.left(now());

        if left == 0 {
            let _ = std::fs::remove_file(path);
            return true;
        }

        std::thread::sleep(Duration::from_secs(left.min(1)));
    }
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn durations() {
        assert_eq!(parse_duration("5"), Some(300));
        assert_eq!(parse_duration("5m"), Some(300));
        assert_eq!(parse_duration("90s"), Some(90));
        assert_eq!(parse_duration("1h30m"), Some(5400));
        assert_eq!(parse_duration("1D"), Some(86_400));
        assert_eq!(parse_duration("0m"), None);
        assert_eq!(parse_duration("5m30"), None);
        assert_eq!(parse_duration("8d"), None);
        assert_eq!(parse_duration("tea"), None);
        assert_eq!(parse_duration("m5"), None);
        assert_eq!(parse_duration("99999999999999999"), None);
    }

    #[test]
    fn words_and_clocks() {
        assert_eq!(describe(300), "5 min");
        assert_eq!(describe(5430), "1 h 30 min 30 s");
        assert_eq!(clock(245), "4:05");
        assert_eq!(clock(3723), "1:02:03");
        assert_eq!(Timer::new(300, "", 0).name(), "5 min timer");
        assert_eq!(
            Timer::new(300, "  tea\n time: now ", 0).label,
            "tea time now"
        );
    }

    #[test]
    fn save_list_cancel() {
        let dir = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
        let now = now();
        let soon = Timer::new(60, "soon", now);
        let mut later = Timer::new(600, "later", now);
        later.id.push('x');
        let mut stale = Timer::new(5, "old", now - 3600);
        stale.id.push('y');

        for timer in [&later, &soon, &stale] {
            assert!(save_in(dir.path(), timer).is_ok());
        }

        let names: Vec<String> = list_in(dir.path(), now).iter().map(Timer::name).collect();

        assert_eq!(names, ["soon", "later"]);
        assert_eq!(cancel_in(dir.path(), &soon.id), 1);
        assert_eq!(cancel_in(dir.path(), "../etc"), 0);
        assert_eq!(list_in(dir.path(), now).len(), 1);
        assert_eq!(cancel_in(dir.path(), "all"), 1);
        assert!(list_in(dir.path(), now).is_empty());
    }

    #[test]
    fn cancelled_timer_does_not_go_off() {
        let dir = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
        let timer = Timer::new(30, "x", now());
        let path = save_in(dir.path(), &timer).unwrap_or_else(|error| panic!("{error}"));

        std::fs::remove_file(&path).unwrap_or_else(|error| panic!("{error}"));
        assert!(!wait(&timer, &path));
    }
}

// endregion: --- Tests
