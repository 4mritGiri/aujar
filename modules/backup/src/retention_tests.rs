use super::*;
use crate::config::Kind;
use crate::runner::{BackupFile, expired};
use std::path::PathBuf;

fn job() -> Job {
    Job::new("db", Kind::Postgres)
}

#[test]
fn presets_are_continuous_then_days() {
    let labels: Vec<String> = Retention::presets()
        .into_iter()
        .map(Retention::label)
        .collect();

    assert_eq!(
        labels,
        [
            "Continuous",
            "7 days",
            "14 days",
            "30 days",
            "90 days",
            "180 days",
            "1 year"
        ]
    );
}

#[test]
fn a_job_reads_back_the_rule_it_was_given() {
    for rule in [
        Retention::Forever,
        Retention::Days(7),
        Retention::Newest(5),
        Retention::NewestWithin(10, 30),
    ] {
        let mut job = job();

        rule.apply(&mut job);
        assert_eq!(Retention::of(&job), rule);
    }

    // Nothing set: the default.
    assert_eq!(Retention::of(&job()), DEFAULT);
}

#[test]
fn continuous_never_deletes() {
    let mut job = job();

    // Even with leftovers from an older rule.
    job.keep_last = Some(2);
    job.keep_forever = true;

    assert_eq!(job.retention(), (None, None));

    let (keep_last, keep_days) = job.retention();
    let files: Vec<BackupFile> = (0..50)
        .map(|age| BackupFile {
            path: PathBuf::from(format!("/b/db_{age}")),
            bytes: 1,
            taken_at: 1_000_000_000 - age * DAY,
        })
        .collect();

    assert!(expired(&files, keep_last, keep_days, 1_000_000_000).is_empty());
}

#[test]
fn seven_days_removes_only_older_backups() {
    let mut job = job();

    Retention::Days(7).apply(&mut job);

    let (keep_last, keep_days) = job.retention();
    let now = 1_000_000_000;
    let files: Vec<BackupFile> = (0..10)
        .map(|age| BackupFile {
            path: PathBuf::from(format!("/b/db_{age}")),
            bytes: 1,
            taken_at: now - age * DAY,
        })
        .collect();
    let gone: Vec<u64> = expired(&files, keep_last, keep_days, now)
        .into_iter()
        .map(|file| (now - file.taken_at) / DAY)
        .collect();

    assert_eq!(gone, [8, 9]);
}

#[test]
fn defaults_carry_every_kind_of_rule_to_new_jobs() {
    let mut config = crate::config::Config::default();

    Retention::Days(30).apply_to_defaults(&mut config.defaults);
    assert_eq!(
        Retention::of_defaults(&config.defaults),
        Some(Retention::Days(30))
    );

    let mut new = job();

    config.apply_defaults(&mut new);
    assert_eq!(Retention::of(&new), Retention::Days(30));

    Retention::Forever.apply_to_defaults(&mut config.defaults);

    let mut new = job();

    config.apply_defaults(&mut new);
    assert_eq!(Retention::of(&new), Retention::Forever);
    assert!(config.defaults.validate().is_ok());

    // A job that already chose keeps its choice.
    let mut chosen = job();

    Retention::Newest(3).apply(&mut chosen);
    config.apply_defaults(&mut chosen);
    assert_eq!(Retention::of(&chosen), Retention::Newest(3));
}

#[test]
fn disk_estimates_follow_the_schedule() {
    let mut daily = job();
    let gib = 1024 * 1024 * 1024;

    daily.schedule = Some("0 2 * * *".to_owned());

    Retention::Days(30).apply(&mut daily);
    assert_eq!(
        disk_estimate(&daily, gib).as_deref(),
        Some("about 31.0 GiB (31 copies)")
    );

    Retention::NewestWithin(7, 30).apply(&mut daily);
    assert_eq!(Retention::of(&daily).copies(Some(DAY)), Some(7));

    Retention::Forever.apply(&mut daily);
    assert_eq!(
        disk_estimate(&daily, gib).as_deref(),
        Some("grows about 30.0 GiB a month")
    );

    // Unscheduled and limited only by days: unknown.
    let mut manual = job();

    Retention::Days(7).apply(&mut manual);
    assert_eq!(disk_estimate(&manual, gib), None);
}

#[test]
fn old_configs_without_the_flag_still_load() -> Result<(), toml::de::Error> {
    let job: Job = toml::from_str("name = \"db\"\nkind = \"postgres\"\nkeep_days = 7\n")?;

    assert!(!job.keep_forever);
    assert_eq!(Retention::of(&job), Retention::Days(7));

    // And continuous is written only when chosen.
    let mut forever = job.clone();

    Retention::Forever.apply(&mut forever);

    let text = toml::to_string(&forever).unwrap_or_default();

    assert!(text.contains("keep_forever = true"), "{text}");
    assert!(
        !toml::to_string(&job)
            .unwrap_or_default()
            .contains("keep_forever")
    );

    Ok(())
}

#[test]
fn rules_are_read_as_typed() {
    assert_eq!(Retention::parse("continuous"), Ok(Retention::Forever));
    assert_eq!(Retention::parse(" Forever "), Ok(Retention::Forever));
    assert_eq!(Retention::parse("7d"), Ok(Retention::Days(7)));
    assert_eq!(Retention::parse("30 days"), Ok(Retention::Days(30)));
    assert_eq!(Retention::parse("4w"), Ok(Retention::Days(28)));
    assert_eq!(Retention::parse("1y"), Ok(Retention::Days(365)));
    assert_eq!(Retention::parse("newest 14"), Ok(Retention::Newest(14)));
    assert_eq!(Retention::parse("last 3"), Ok(Retention::Newest(3)));
    assert_eq!(Retention::parse("10"), Ok(Retention::Newest(10)));

    for bad in ["", "0d", "-7d", "7x", "soon", "newest", "99999999999d"] {
        assert!(Retention::parse(bad).is_err(), "{bad}");
    }
}
