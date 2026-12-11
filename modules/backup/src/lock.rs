//! One run per job at a time. The scheduled run, a catch-up run and a click in Settings can
//! start together; without a lock they would dump the same database twice and race to prune.
//!
//! The lock is `.aujar-backup.lock` in the job's folder, created only if absent, holding the
//! process id and start time. A lock left by a process that is gone (or older than
//! [`STALE_AFTER`]) is taken over; it is removed when the run ends.

use crate::error::BackupError;
use std::{
    fs, io,
    io::Write,
    path::{Path, PathBuf},
};

const FILE: &str = ".aujar-backup.lock";
/// A lock this old is abandoned even if its process id is in use again.
pub const STALE_AFTER: u64 = 24 * 3600;

/// Held while a job runs; dropping it releases the job.
#[derive(Debug)]
pub struct JobLock {
    path: PathBuf,
}

/// Whether process `pid` is running. Only Linux can tell (`/proc`); elsewhere a lock is
/// trusted until [`STALE_AFTER`].
fn alive(pid: u32) -> bool {
    if cfg!(target_os = "linux") {
        Path::new("/proc").join(pid.to_string()).exists()
    } else {
        true
    }
}

/// Whether the lock text `holder` (`<pid> <unix seconds>`) belongs to nobody any more.
fn abandoned(holder: &str, now: u64) -> bool {
    let mut parts = holder.split_whitespace();
    let pid = parts.next().and_then(|pid| pid.parse::<u32>().ok());
    let since = parts.next().and_then(|at| at.parse::<u64>().ok());

    match (pid, since) {
        (Some(pid), Some(since)) => !alive(pid) || now.saturating_sub(since) > STALE_AFTER,
        // Unreadable: written by a run that died while writing it.
        _ => true,
    }
}

impl JobLock {
    /// Take the lock for `job` in its folder `dir`, or say who holds it.
    pub fn take(dir: &Path, job: &str, now: u64) -> Result<Self, BackupError> {
        let path = dir.join(FILE);

        for _ in 0..2 {
            match fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path)
            {
                Ok(mut file) => {
                    let _ = writeln!(file, "{} {now}", std::process::id());

                    return Ok(Self { path });
                }
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                    let holder = fs::read_to_string(&path).unwrap_or_default();

                    if !abandoned(&holder, now) {
                        return Err(BackupError::Busy {
                            job: job.to_owned(),
                            holder: holder.split_whitespace().next().unwrap_or("?").to_owned(),
                        });
                    }

                    let _ = fs::remove_file(&path);
                }
                Err(error) => {
                    return Err(BackupError::io(
                        format!("cannot lock {}", path.display()),
                        error,
                    ));
                }
            }
        }

        Err(BackupError::Busy {
            job: job.to_owned(),
            holder: "?".to_owned(),
        })
    }
}

impl Drop for JobLock {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> Result<PathBuf, BackupError> {
        let dir = std::env::temp_dir().join(format!("aujar-lock-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);

        fs::create_dir_all(&dir).map_err(|e| BackupError::io("test", e))?;
        Ok(dir)
    }

    #[test]
    fn one_run_at_a_time() -> Result<(), BackupError> {
        let dir = temp_dir("busy")?;
        let held = JobLock::take(&dir, "db", 100)?;

        assert!(matches!(
            JobLock::take(&dir, "db", 101),
            Err(BackupError::Busy { .. })
        ));

        drop(held);
        assert!(JobLock::take(&dir, "db", 102).is_ok());

        let _ = fs::remove_dir_all(&dir);
        Ok(())
    }

    #[test]
    fn abandoned_locks_are_taken_over() -> Result<(), BackupError> {
        let dir = temp_dir("stale")?;
        let path = dir.join(FILE);
        let mine = std::process::id();

        // Too old, even though this process is alive.
        fs::write(&path, format!("{mine} 100\n")).map_err(|e| BackupError::io("test", e))?;
        assert!(JobLock::take(&dir, "db", 100 + STALE_AFTER + 1).is_ok());

        // Unreadable.
        fs::write(&path, "half").map_err(|e| BackupError::io("test", e))?;
        assert!(JobLock::take(&dir, "db", 5).is_ok());

        let _ = fs::remove_dir_all(&dir);
        Ok(())
    }

    #[test]
    fn who_holds_it() {
        let me = std::process::id();

        assert!(!abandoned(&format!("{me} 1000"), 1000));
        assert!(abandoned("garbage", 1000));
        assert!(abandoned(&format!("{me} 0"), STALE_AFTER + 1));

        if cfg!(target_os = "linux") {
            // Process ids stop well before u32::MAX.
            assert!(abandoned(&format!("{} 1000", u32::MAX), 1000));
        }
    }
}

// endregion: --- Tests
