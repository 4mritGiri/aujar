//! The run journal: one line per backup run (from cron, the CLI, the Settings page or the
//! launcher), so "when did this job last work, and why did it fail?" always has an answer.
//!
//! `<state dir>/backup-runs.log` (`~/.local/state/aujar/backup-runs.log` on Linux), mode 600.
//! Each line is tab-separated: start time (unix seconds), job, `ok` or `fail`, bytes written,
//! seconds taken, and the error (or the file) on one line. The newest lines are kept when the
//! file grows past [`MAX_BYTES`].

use crate::error::BackupError;
use aujar_config::platform;
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

/// Past this size the journal is cut back to its newest [`KEEP_LINES`] lines.
pub const MAX_BYTES: u64 = 256 * 1024;
const KEEP_LINES: usize = 1000;
/// Longest message kept for one run.
const MAX_MESSAGE: usize = 400;

/// One backup run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Run {
    /// When it started, unix seconds.
    pub at: u64,
    pub job: String,
    pub ok: bool,
    /// Size of the backup written (0 when it failed).
    pub bytes: u64,
    pub seconds: u64,
    /// The backup file, or why it failed.
    pub message: String,
}

impl Run {
    /// The journal line, without the line break. Tabs and line breaks in the message become
    /// spaces, and a long message is cut short.
    fn line(&self) -> String {
        let message: String = self
            .message
            .chars()
            .map(|c| if c.is_control() { ' ' } else { c })
            .take(MAX_MESSAGE)
            .collect();

        format!(
            "{}\t{}\t{}\t{}\t{}\t{}",
            self.at,
            self.job,
            if self.ok { "ok" } else { "fail" },
            self.bytes,
            self.seconds,
            message.trim()
        )
    }

    /// A journal line back into a run; `None` for anything else.
    fn parse(line: &str) -> Option<Self> {
        let mut parts = line.splitn(6, '\t');
        let at = parts.next()?.parse().ok()?;
        let job = parts.next()?.to_owned();
        let ok = match parts.next()? {
            "ok" => true,
            "fail" => false,
            _ => return None,
        };

        Some(Self {
            at,
            job,
            ok,
            bytes: parts.next()?.parse().ok()?,
            seconds: parts.next()?.parse().ok()?,
            message: parts.next().unwrap_or_default().to_owned(),
        })
    }
}

/// Where the journal is kept.
pub fn journal_path() -> PathBuf {
    platform::state_dir().join("backup-runs.log")
}

fn append_private(path: &Path) -> io::Result<fs::File> {
    let mut options = fs::OpenOptions::new();

    options.append(true).create(true);

    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;

        options.mode(0o600);
    }

    options.open(path)
}

/// Add `run` to the journal at `path`, then cut the journal back if it has grown too big.
pub fn record_to(path: &Path, run: &Run) -> Result<(), BackupError> {
    let context = || format!("cannot write the backup journal {}", path.display());

    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| BackupError::io(context(), e))?;
    }

    let mut file = append_private(path).map_err(|e| BackupError::io(context(), e))?;

    writeln!(file, "{}", run.line()).map_err(|e| BackupError::io(context(), e))?;

    let size = file.metadata().map(|meta| meta.len()).unwrap_or(0);

    drop(file);

    if size > MAX_BYTES {
        trim(path)?;
    }

    Ok(())
}

/// Keep the newest lines only: at most [`KEEP_LINES`], and half of [`MAX_BYTES`] so the next
/// trim is a while away. Written aside and renamed, so a crash leaves a whole file.
fn trim(path: &Path) -> Result<(), BackupError> {
    let text = fs::read_to_string(path)
        .map_err(|e| BackupError::io(format!("cannot read {}", path.display()), e))?;
    let budget = (MAX_BYTES / 2) as usize;
    let mut size = 0;
    let mut kept: Vec<&str> = text
        .lines()
        .rev()
        .take(KEEP_LINES)
        .take_while(|line| {
            size += line.len() + 1;
            size <= budget
        })
        .collect();

    kept.reverse();

    crate::config::write_private(path, &format!("{}\n", kept.join("\n")))
}

/// Every run in the journal at `path`, oldest first. A missing journal has none; lines that
/// cannot be read are skipped.
pub fn read_from(path: &Path) -> Vec<Run> {
    fs::read_to_string(path)
        .map(|text| text.lines().filter_map(Run::parse).collect())
        .unwrap_or_default()
}

/// Add `run` to the journal.
pub fn record(run: &Run) -> Result<(), BackupError> {
    record_to(&journal_path(), run)
}

/// Every run in the journal, oldest first.
pub fn read() -> Vec<Run> {
    read_from(&journal_path())
}

/// The most recent run of `job` in `runs` (oldest first).
pub fn last_run<'a>(runs: &'a [Run], job: &str) -> Option<&'a Run> {
    runs.iter().rev().find(|run| run.job == job)
}

// region:    --- Tests

#[cfg(test)]
#[path = "journal_tests.rs"]
mod tests;

// endregion: --- Tests
