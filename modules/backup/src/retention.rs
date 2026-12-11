//! How long a job keeps its backups, in the words people choose it by: continuous (keep
//! everything), 7 days, 30 days, a year, or the newest N. Also how much disk that takes at the
//! job's current backup size, so "continuous" on an 800 MB nightly dump is a visible choice.

use crate::config::{DEFAULT_KEEP_LAST, Defaults, Job};
use crate::period::period_secs;

const DAY: u64 = 86_400;

/// The day counts offered as one-click choices.
pub const PRESET_DAYS: [u32; 6] = [7, 14, 30, 90, 180, 365];

/// One retention rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Retention {
    /// Continuous: never delete.
    Forever,
    /// Delete backups older than this many days (the newest is always kept).
    Days(u32),
    /// Keep the newest N.
    Newest(usize),
    /// Keep the newest N, and none older than this many days.
    NewestWithin(usize, u32),
}

impl Retention {
    /// The one-click choices: continuous, then [`PRESET_DAYS`].
    pub fn presets() -> Vec<Self> {
        std::iter::once(Self::Forever)
            .chain(PRESET_DAYS.iter().map(|days| Self::Days(*days)))
            .collect()
    }

    /// Read a rule as typed: `continuous` (or `forever`), `7d`, `30 days`, `4w`, `1y`,
    /// `newest 14` (or `last 14`, or just `14`).
    pub fn parse(text: &str) -> Result<Self, String> {
        let text = text.trim().to_ascii_lowercase();
        let bad = || {
            format!("`{text}` is not a retention (use continuous, 7d, 30d, 4w, 1y or newest 14)")
        };
        let count = |digits: &str| -> Result<u32, String> {
            digits
                .trim()
                .parse::<u32>()
                .ok()
                .filter(|n| *n >= 1)
                .ok_or_else(bad)
        };

        if matches!(text.as_str(), "continuous" | "forever" | "all" | "keep all") {
            return Ok(Self::Forever);
        }

        if let Some(rest) = text
            .strip_prefix("newest")
            .or_else(|| text.strip_prefix("last"))
        {
            return Ok(Self::Newest(count(rest)? as usize));
        }

        if text.bytes().all(|b| b.is_ascii_digit()) {
            return Ok(Self::Newest(count(&text)? as usize));
        }

        let units: [(&[&str], u32); 3] = [
            (&["days", "day", "d"], 1),
            (&["weeks", "week", "w"], 7),
            (&["years", "year", "y"], 365),
        ];

        for (suffixes, days) in units {
            for suffix in suffixes {
                if let Some(number) = text.strip_suffix(suffix) {
                    return count(number)?
                        .checked_mul(days)
                        .map(Self::Days)
                        .ok_or_else(bad);
                }
            }
        }

        Err(bad())
    }

    /// What `job` keeps (with the default of the newest 14 when nothing is set).
    pub fn of(job: &Job) -> Self {
        if job.keep_forever {
            return Self::Forever;
        }

        match job.retention() {
            (Some(last), Some(days)) => Self::NewestWithin(last, days),
            (Some(last), None) => Self::Newest(last),
            (None, Some(days)) => Self::Days(days),
            (None, None) => Self::Forever,
        }
    }

    /// What new jobs start with, or `None` when the defaults leave it to the job default.
    pub fn of_defaults(defaults: &Defaults) -> Option<Self> {
        match (
            defaults.keep_forever,
            defaults.keep_last,
            defaults.keep_days,
        ) {
            (true, _, _) => Some(Self::Forever),
            (false, Some(last), Some(days)) => Some(Self::NewestWithin(last, days)),
            (false, Some(last), None) => Some(Self::Newest(last)),
            (false, None, Some(days)) => Some(Self::Days(days)),
            (false, None, None) => None,
        }
    }

    /// `(keep_last, keep_days, keep_forever)` for the config.
    fn fields(self) -> (Option<usize>, Option<u32>, bool) {
        match self {
            Self::Forever => (None, None, true),
            Self::Days(days) => (None, Some(days), false),
            Self::Newest(last) => (Some(last), None, false),
            Self::NewestWithin(last, days) => (Some(last), Some(days), false),
        }
    }

    /// Set this rule on `job`, replacing whatever it had.
    pub fn apply(self, job: &mut Job) {
        (job.keep_last, job.keep_days, job.keep_forever) = self.fields();
    }

    /// Make this rule what new jobs start with.
    pub fn apply_to_defaults(self, defaults: &mut Defaults) {
        (
            defaults.keep_last,
            defaults.keep_days,
            defaults.keep_forever,
        ) = self.fields();
    }

    /// `Continuous`, `7 days`, `1 year`, `newest 14`, `newest 14 within 30 days`.
    pub fn label(self) -> String {
        let days = |days: u32| match days {
            365 => "1 year".to_owned(),
            730 => "2 years".to_owned(),
            1 => "1 day".to_owned(),
            days => format!("{days} days"),
        };

        match self {
            Self::Forever => "Continuous".to_owned(),
            Self::Days(n) => days(n),
            Self::Newest(last) => format!("newest {last}"),
            Self::NewestWithin(last, n) => format!("newest {last} within {}", days(n)),
        }
    }

    /// About how many backups are kept when one is taken every `period` seconds; `None` for
    /// continuous (it only grows) or when the period is not known and days limit the count.
    pub fn copies(self, period: Option<u64>) -> Option<u64> {
        let by_days = |days: u32| period.map(|period| u64::from(days) * DAY / period.max(1) + 1);

        match self {
            Self::Forever => None,
            Self::Days(days) => by_days(days),
            Self::Newest(last) => Some(last as u64),
            Self::NewestWithin(last, days) => {
                Some(by_days(days).map_or(last as u64, |copies| copies.min(last as u64)))
            }
        }
    }
}

/// What the retention will take on disk at `backup_bytes` per backup, as a phrase:
/// `about 23.4 GiB (30 copies)`, or `grows about 23.4 GiB a month` for continuous.
pub fn disk_estimate(job: &Job, backup_bytes: u64) -> Option<String> {
    let period = job.schedule.as_deref().and_then(period_secs);
    let rule = Retention::of(job);

    match rule.copies(period) {
        Some(copies) => Some(format!(
            "about {} ({copies} copies)",
            crate::util::human_bytes(backup_bytes.saturating_mul(copies))
        )),
        None if rule == Retention::Forever => period.map(|period| {
            let per_month = (30 * DAY / period.max(1)).max(1);

            format!(
                "grows about {} a month",
                crate::util::human_bytes(backup_bytes.saturating_mul(per_month))
            )
        }),
        None => None,
    }
}

/// The default when a job sets nothing: the newest [`DEFAULT_KEEP_LAST`].
pub const DEFAULT: Retention = Retention::Newest(DEFAULT_KEEP_LAST);

// region:    --- Tests

#[cfg(test)]
#[path = "retention_tests.rs"]
mod tests;

// endregion: --- Tests
