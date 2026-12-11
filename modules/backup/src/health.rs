//! Is each job actually protected? From its schedule, its newest backup and its last run in
//! the journal, a job is OK, STALE (it missed a run), FAILING (its last run failed), NEVER
//! (no backup exists) or MANUAL (no schedule, so nothing runs on its own).
//!
//! The same facts decide whether a catch-up run (`aujar backup run --due`) should run it now.

use crate::config::Job;
use crate::journal::{Run, last_run};
use crate::period::period_secs;
use crate::runner::{BackupFile, list_backups};

/// How late a backup may be before it counts as missed: the run itself takes time, and cron
/// may start a little late.
pub const GRACE: u64 = 3600;
/// After a failed run, wait at most this long before a catch-up tries again (less for jobs
/// that run more often), so a broken job does not hammer its server every hour.
pub const RETRY_AFTER: u64 = 3 * 3600;

/// The verdict on one job.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Health {
    /// Scheduled, and the newest backup is recent.
    Ok,
    /// Scheduled, but the newest backup is older than the schedule allows.
    Stale,
    /// The last run failed (after the newest backup, if any).
    Failing,
    /// No backup exists, and no run has failed either.
    Never,
    /// Has backups but no schedule: nothing keeps them coming.
    Manual,
}

impl Health {
    /// `OK`, `STALE`, `FAILING`, `NEVER` or `MANUAL`.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Ok => "OK",
            Self::Stale => "STALE",
            Self::Failing => "FAILING",
            Self::Never => "NEVER",
            Self::Manual => "MANUAL",
        }
    }

    pub const fn is_ok(self) -> bool {
        matches!(self, Self::Ok)
    }
}

/// What is known about one job.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JobHealth {
    pub job: String,
    pub health: Health,
    /// The newest backup, if any.
    pub newest: Option<BackupFile>,
    /// The most recent run in the journal, if any.
    pub last_run: Option<Run>,
    /// Longest time between scheduled runs, when scheduled.
    pub period: Option<u64>,
    /// Whether a catch-up run would run it now.
    pub due: bool,
}

/// The verdict for `job`, given its newest backup and the journal `runs` (oldest first).
pub fn assess(job: &Job, newest: Option<BackupFile>, runs: &[Run], now: u64) -> JobHealth {
    let period = job.schedule.as_deref().and_then(period_secs);
    let last_run = last_run(runs, &job.name).cloned();
    let taken_at = newest.as_ref().map(|file| file.taken_at);
    // A failure only counts if nothing has succeeded since.
    let failure = last_run
        .as_ref()
        .filter(|run| !run.ok && taken_at.is_none_or(|taken| run.at >= taken));
    let late =
        |period: u64| taken_at.is_none_or(|taken| now.saturating_sub(taken) > period + GRACE);

    let health = match (taken_at, failure, period) {
        (_, Some(_), _) => Health::Failing,
        (None, None, _) => Health::Never,
        (Some(_), None, None) => Health::Manual,
        (Some(_), None, Some(period)) if late(period) => Health::Stale,
        _ => Health::Ok,
    };

    let due = period.is_some_and(|period| {
        let backing_off =
            failure.is_some_and(|run| now.saturating_sub(run.at) < RETRY_AFTER.min(period));

        late(period) && !backing_off
    });

    JobHealth {
        job: job.name.clone(),
        health,
        newest,
        last_run,
        period,
        due,
    }
}

/// The verdict for `job` from its folder and the journal `runs`.
pub fn check(job: &Job, runs: &[Run], now: u64) -> JobHealth {
    assess(job, list_backups(job).into_iter().next(), runs, now)
}

/// `3 h`, `2 d`, `45 min`: how long ago, roughly.
pub fn age_text(seconds: u64) -> String {
    match seconds {
        0..120 => format!("{seconds} s"),
        120..7200 => format!("{} min", seconds / 60),
        7200..172_800 => format!("{} h", seconds / 3600),
        _ => format!("{} d", seconds / 86_400),
    }
}

// region:    --- Tests

#[cfg(test)]
#[path = "health_tests.rs"]
mod tests;

// endregion: --- Tests
