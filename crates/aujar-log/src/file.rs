//! The optional log file (`AUJAR_LOG_FILE`): where it goes, and rotating it when it grows.

use std::ffi::OsStr;
use std::fs::{self, File, OpenOptions};
use std::path::{Path, PathBuf};

/// A log file larger than this is moved to `<name>.log.1` before a new one is started.
const MAX_LOG_BYTES: u64 = 5 * 1024 * 1024;

/// Where `AUJAR_LOG_FILE` makes `app` write its log, if it is set.
pub fn log_file_path(app: &str) -> Option<PathBuf> {
    path_for(app, false)
}

/// Where the desktop programs (daemon and UI) write their log: [`log_file_path`] on Linux, where
/// systemd keeps their stderr. Windows and macOS start them without a terminal, so there an
/// unset `AUJAR_LOG_FILE` means the standard file (`0` still turns it off).
pub fn desktop_log_file_path(app: &str) -> Option<PathBuf> {
    path_for(app, DESKTOP_FILE_BY_DEFAULT)
}

/// Whether the desktop programs log to a file when `AUJAR_LOG_FILE` is unset.
pub(crate) const DESKTOP_FILE_BY_DEFAULT: bool = !cfg!(target_os = "linux");

fn path_for(app: &str, on_by_default: bool) -> Option<PathBuf> {
    let value = std::env::var_os("AUJAR_LOG_FILE");
    let value = value
        .as_deref()
        .or(on_by_default.then_some(OsStr::new("1")));

    resolve_log_path(value, app, &aujar_config::platform::state_dir())
}

/// Interpret the value of `AUJAR_LOG_FILE`: unset, empty or `0` means no file; `1` or `default`
/// the standard place under the state directory; anything else is the path itself.
fn resolve_log_path(value: Option<&OsStr>, app: &str, state_dir: &Path) -> Option<PathBuf> {
    let value = value?;

    if value.is_empty() || value == "0" {
        return None;
    }

    if value == "1" || value == "default" {
        return Some(state_dir.join("logs").join(format!("{app}.log")));
    }

    Some(PathBuf::from(value))
}

pub(crate) fn open_log_file(app: &str, on_by_default: bool) -> Option<File> {
    let path = path_for(app, on_by_default)?;

    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }

    rotate_if_large(&path);

    let mut options = OpenOptions::new();
    options.create(true).append(true);

    // Logs can contain file names and desktop details: readable by the owner only.
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;

        options.mode(0o600);
    }

    match options.open(&path) {
        Ok(file) => Some(file),
        Err(error) => {
            eprintln!(
                "aujar: cannot write the log file {}: {error}",
                path.display()
            );

            None
        }
    }
}

/// Move a log that has grown past [`MAX_LOG_BYTES`] to `<name>.1`, replacing an older backup.
fn rotate_if_large(path: &Path) {
    let too_big = fs::metadata(path).is_ok_and(|meta| meta.len() > MAX_LOG_BYTES);

    if too_big {
        let mut backup = path.as_os_str().to_owned();
        backup.push(".1");

        let _ = fs::rename(path, backup);
    }
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn log_file_value_is_interpreted() {
        let state = Path::new("/state");

        assert_eq!(resolve_log_path(None, "aujar-ui", state), None);
        assert_eq!(
            resolve_log_path(Some(OsStr::new("")), "aujar-ui", state),
            None
        );
        assert_eq!(
            resolve_log_path(Some(OsStr::new("0")), "aujar-ui", state),
            None
        );
        assert_eq!(
            resolve_log_path(Some(OsStr::new("1")), "aujar-ui", state),
            Some(PathBuf::from("/state/logs/aujar-ui.log"))
        );
        assert_eq!(
            resolve_log_path(Some(OsStr::new("default")), "aujar-daemon", state),
            Some(PathBuf::from("/state/logs/aujar-daemon.log"))
        );
        assert_eq!(
            resolve_log_path(Some(OsStr::new("/tmp/x.log")), "aujar-ui", state),
            Some(PathBuf::from("/tmp/x.log"))
        );
    }

    #[test]
    fn an_oversized_log_is_rotated_and_a_small_one_is_kept() {
        let dir = std::env::temp_dir().join(format!("aujar-log-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let small = dir.join("small.log");
        fs::write(&small, b"short").unwrap();
        rotate_if_large(&small);
        assert!(small.exists());
        assert!(!dir.join("small.log.1").exists());

        let big = dir.join("big.log");
        fs::write(&big, vec![b'x'; (MAX_LOG_BYTES + 1) as usize]).unwrap();
        rotate_if_large(&big);
        assert!(!big.exists());
        assert!(dir.join("big.log.1").exists());

        let _ = fs::remove_dir_all(&dir);
    }
}

// endregion: --- Tests
