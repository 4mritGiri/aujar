//! A note's reminder: when it comes, how it repeats, and what became of it. What day it is
//! somewhere is not known here: whoever asks for the reminders that have come says when a
//! repeated one comes next.

use super::Note;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Unit {
    Day,
    Week,
    Month,
    Year,
}

/// Every so many days, weeks, months or years.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Repeat {
    pub every: u16,
    pub unit: Unit,
    /// Of a week: on these days, 0 for Sunday. Empty for the day of the first one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub days: Vec<u8>,
    /// Of a month or a year: the day it began with, for months without a 31st.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub day: Option<u8>,
}

impl Repeat {
    pub const WORKDAYS: [u8; 5] = [1, 2, 3, 4, 5];

    pub fn new(every: u16, unit: Unit) -> Self {
        Self {
            every: every.max(1),
            unit,
            days: Vec::new(),
            day: None,
        }
    }

    /// Every week on these days, 0 for Sunday.
    pub fn on(days: &[u8]) -> Self {
        let mut days: Vec<u8> = days.iter().copied().filter(|day| *day < 7).collect();

        days.sort_unstable();
        days.dedup();

        Self {
            days,
            ..Self::new(1, Unit::Week)
        }
    }
}

impl Note {
    /// When it reminds next, put off or not.
    pub fn next_reminder(&self) -> Option<u64> {
        self.remind_at.into_iter().chain(self.snoozed).min()
    }

    /// Whether one is to come, or came and was not answered.
    pub fn has_reminder(&self) -> bool {
        self.next_reminder().is_some() || self.rang.is_some()
    }

    /// Remind at `at` and nothing else; not at all without it.
    pub fn set_reminder(&mut self, at: Option<u64>, repeat: Option<Repeat>) {
        self.remind_at = at;
        self.repeat = repeat.filter(|_| at.is_some());
        self.snoozed = None;
        self.rang = None;
    }

    /// Remind again `until` then. A repeated one still comes when it would.
    pub fn snooze(&mut self, until: u64) {
        self.snoozed = Some(until);
        self.rang = None;
    }

    /// What came is done with.
    pub fn answer(&mut self) {
        self.rang = None;
    }

    /// Have the reminder of `other`.
    pub fn take_reminder(&mut self, other: &Self) {
        self.remind_at = other.remind_at;
        self.repeat.clone_from(&other.repeat);
        self.snoozed = other.snoozed;
        self.rang = other.rang;
    }

    pub(super) fn is_due(&self, now: u64) -> bool {
        self.next_reminder().is_some_and(|at| at <= now)
    }

    /// It came: remember that, and when it comes `next`.
    pub(super) fn ring(&mut self, now: u64, next: impl Fn(&Repeat, u64) -> Option<u64>) {
        self.rang = self.next_reminder();
        self.snoozed = self.snoozed.filter(|at| *at > now);

        if let Some(at) = self.remind_at.filter(|at| *at <= now) {
            self.remind_at = self
                .repeat
                .as_ref()
                .and_then(|repeat| next(repeat, at))
                // Never the same again and again.
                .filter(|at| *at > now);

            if self.remind_at.is_none() {
                self.repeat = None;
            }
        }
    }
}
