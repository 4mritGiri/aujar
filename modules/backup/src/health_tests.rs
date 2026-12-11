use super::*;
use crate::config::Kind;
use std::path::PathBuf;

const DAY: u64 = 86_400;
const NOW: u64 = 1_800_000_000;

fn job(schedule: Option<&str>) -> Job {
    let mut job = Job::new("db", Kind::Postgres);

    job.schedule = schedule.map(str::to_owned);
    job
}

fn backup(age: u64) -> Option<BackupFile> {
    Some(BackupFile {
        path: PathBuf::from("/backups/db_x.dump"),
        bytes: 10,
        taken_at: NOW - age,
    })
}

fn run(age: u64, ok: bool) -> Run {
    Run {
        at: NOW - age,
        job: "db".to_owned(),
        ok,
        bytes: 0,
        seconds: 1,
        message: String::new(),
    }
}

#[test]
fn a_recent_scheduled_backup_is_ok_and_not_due() {
    let daily = job(Some("0 2 * * *"));
    let health = assess(&daily, backup(3 * 3600), &[run(3 * 3600, true)], NOW);

    assert_eq!(health.health, Health::Ok);
    assert_eq!(health.period, Some(DAY));
    assert!(!health.due);
}

#[test]
fn a_missed_run_is_stale_and_due() {
    // The laptop was off at 02:00: the newest backup is from yesterday's 02:00 and a bit.
    let health = assess(&job(Some("0 2 * * *")), backup(DAY + GRACE + 60), &[], NOW);

    assert_eq!(health.health, Health::Stale);
    assert!(health.due);
}

#[test]
fn a_failed_run_is_failing_and_retried_later() {
    let daily = job(Some("0 2 * * *"));
    let old = backup(2 * DAY);

    // Failed an hour ago: failing, but not hammered again yet.
    let soon = assess(&daily, old.clone(), &[run(3600, false)], NOW);

    assert_eq!(soon.health, Health::Failing);
    assert!(!soon.due);

    // Failed four hours ago: worth another try.
    let later = assess(&daily, old, &[run(4 * 3600, false)], NOW);

    assert_eq!(later.health, Health::Failing);
    assert!(later.due);
}

#[test]
fn a_failure_before_the_newest_backup_no_longer_counts() {
    let health = assess(
        &job(Some("0 2 * * *")),
        backup(3600),
        &[run(5 * 3600, false), run(2 * 3600, true)],
        NOW,
    );

    assert_eq!(health.health, Health::Ok);

    // Only the job's own runs matter.
    let mut other = run(60, false);

    other.job = "other".to_owned();

    assert_eq!(
        assess(&job(Some("0 2 * * *")), backup(3600), &[other], NOW).health,
        Health::Ok
    );
}

#[test]
fn unscheduled_jobs_are_manual_and_never_due() {
    let manual = job(None);

    assert_eq!(
        assess(&manual, backup(30 * DAY), &[], NOW).health,
        Health::Manual
    );
    assert!(!assess(&manual, backup(30 * DAY), &[], NOW).due);
    assert_eq!(assess(&manual, None, &[], NOW).health, Health::Never);
    assert_eq!(
        assess(&manual, None, &[run(60, false)], NOW).health,
        Health::Failing
    );
}

#[test]
fn a_scheduled_job_without_backups_is_due_at_once() {
    let health = assess(&job(Some("@daily")), None, &[], NOW);

    assert_eq!(health.health, Health::Never);
    assert!(health.due);
    assert!(!Health::Never.is_ok());
    assert_eq!(Health::Never.label(), "NEVER");
}

#[test]
fn ages_read_naturally() {
    assert_eq!(age_text(59), "59 s");
    assert_eq!(age_text(45 * 60), "45 min");
    assert_eq!(age_text(5 * 3600), "5 h");
    assert_eq!(age_text(11 * DAY), "11 d");
}
