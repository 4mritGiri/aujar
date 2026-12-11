use super::*;

fn temp_journal(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("aujar-journal-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);

    dir.join("backup-runs.log")
}

fn run(at: u64, job: &str, ok: bool, message: &str) -> Run {
    Run {
        at,
        job: job.to_owned(),
        ok,
        bytes: if ok { 1024 } else { 0 },
        seconds: 3,
        message: message.to_owned(),
    }
}

#[test]
fn runs_round_trip() -> Result<(), BackupError> {
    let path = temp_journal("round-trip");

    record_to(&path, &run(10, "db", true, "/backups/db_1.dump"))?;
    record_to(
        &path,
        &run(
            20,
            "db",
            false,
            "pg_dumpall failed (exit 1):\nno such\tcluster",
        ),
    )?;

    let runs = read_from(&path);

    assert_eq!(runs.len(), 2);
    assert_eq!(runs[0], run(10, "db", true, "/backups/db_1.dump"));
    // Line breaks and tabs never split a record.
    assert_eq!(
        runs[1].message,
        "pg_dumpall failed (exit 1): no such cluster"
    );
    assert!(!runs[1].ok);

    let _ = fs::remove_dir_all(path.parent().unwrap_or(&path));
    Ok(())
}

#[test]
fn the_last_run_of_a_job() {
    let runs = [
        run(10, "a", true, ""),
        run(20, "b", false, ""),
        run(30, "a", false, "boom"),
    ];

    assert_eq!(last_run(&runs, "a").map(|r| r.at), Some(30));
    assert_eq!(last_run(&runs, "b").map(|r| r.ok), Some(false));
    assert!(last_run(&runs, "c").is_none());
}

#[test]
fn damaged_lines_are_skipped_and_a_missing_journal_is_empty() -> Result<(), BackupError> {
    let path = temp_journal("damaged");

    assert!(read_from(&path).is_empty());

    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| BackupError::io("test", e))?;
    }

    fs::write(
        &path,
        "garbage\n5\tdb\tmaybe\t0\t0\t\n7\tdb\tok\t9\t1\tfile\n",
    )
    .map_err(|e| BackupError::io("test", e))?;

    let runs = read_from(&path);

    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].bytes, 9);

    let _ = fs::remove_dir_all(path.parent().unwrap_or(&path));
    Ok(())
}

#[test]
fn a_big_journal_keeps_its_newest_lines() -> Result<(), BackupError> {
    let path = temp_journal("trim");
    let long = "x".repeat(MAX_MESSAGE);

    for at in 0..1200 {
        record_to(&path, &run(at, "db", false, &long))?;
    }

    let runs = read_from(&path);

    assert!(runs.len() < 1200, "{}", runs.len());
    assert!(
        fs::metadata(&path).map(|m| m.len()).unwrap_or(u64::MAX) <= MAX_BYTES,
        "the journal was not cut back"
    );
    assert_eq!(runs.last().map(|r| r.at), Some(1199));

    let _ = fs::remove_dir_all(path.parent().unwrap_or(&path));
    Ok(())
}

#[cfg(unix)]
#[test]
fn the_journal_is_private() -> Result<(), BackupError> {
    use std::os::unix::fs::PermissionsExt;

    let path = temp_journal("private");

    record_to(&path, &run(1, "db", true, ""))?;

    let mode = fs::metadata(&path)
        .map_err(|e| BackupError::io("test", e))?
        .permissions()
        .mode();

    assert_eq!(mode & 0o077, 0, "{mode:o}");

    let _ = fs::remove_dir_all(path.parent().unwrap_or(&path));
    Ok(())
}
