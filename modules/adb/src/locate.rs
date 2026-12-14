//! Finding the `adb` executable.
//!
//! Order: `AUJAR_ADB_BIN`, then `PATH`, then the Android SDK's `platform-tools` folder
//! (`ANDROID_HOME`, `ANDROID_SDK_ROOT`, then where Android Studio puts the SDK by default).
//! The SDK folders matter because the daemon runs as a systemd user service, whose `PATH`
//! usually lacks what a shell profile adds. If `AUJAR_ADB_BIN` is set but does not point at
//! an executable file, nothing is found: a wrong override is reported, not silently ignored.

use std::{
    env,
    ffi::OsStr,
    path::{Path, PathBuf},
};

/// Environment variable that overrides where the `adb` executable is looked for.
pub const BIN_ENV: &str = "AUJAR_ADB_BIN";

/// File name of the adb executable.
pub const BIN_NAME: &str = if cfg!(windows) { "adb.exe" } else { "adb" };

/// Where Android Studio installs the SDK, relative to the home folder (Linux, macOS), or to
/// `%LOCALAPPDATA%` (Windows).
const DEFAULT_SDK: &str = if cfg!(target_os = "macos") {
    "Library/Android/sdk"
} else {
    "Android/Sdk"
};

/// What [`locate_in`] looks at.
#[derive(Debug, Default, Clone)]
pub struct Search<'a> {
    pub explicit: Option<&'a OsStr>,
    pub path_var: Option<&'a OsStr>,
    /// SDK folders, most preferred first (`ANDROID_HOME`, `ANDROID_SDK_ROOT`, the default).
    pub sdk_dirs: Vec<PathBuf>,
}

/// Locate the executable using the real environment.
pub fn locate() -> Option<PathBuf> {
    let explicit = env::var_os(BIN_ENV);
    let path_var = env::var_os("PATH");

    let mut sdk_dirs: Vec<PathBuf> = ["ANDROID_HOME", "ANDROID_SDK_ROOT"]
        .into_iter()
        .filter_map(env::var_os)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .collect();

    let base = if cfg!(windows) {
        env::var_os("LOCALAPPDATA")
    } else {
        env::var_os("HOME")
    };

    if let Some(base) = base.filter(|value| !value.is_empty()) {
        sdk_dirs.push(PathBuf::from(base).join(DEFAULT_SDK));
    }

    locate_in(&Search {
        explicit: explicit.as_deref(),
        path_var: path_var.as_deref(),
        sdk_dirs,
    })
}

/// Locate the executable from explicit inputs (what [`locate`] feeds in).
pub fn locate_in(search: &Search<'_>) -> Option<PathBuf> {
    if let Some(explicit) = search.explicit.filter(|value| !value.is_empty()) {
        let candidate = PathBuf::from(explicit);

        return is_executable(&candidate).then_some(candidate);
    }

    let on_path = search
        .path_var
        .into_iter()
        .flat_map(env::split_paths)
        .map(|dir| dir.join(BIN_NAME));

    let in_sdk = search
        .sdk_dirs
        .iter()
        .map(|sdk| sdk.join("platform-tools").join(BIN_NAME));

    on_path
        .chain(in_sdk)
        .find(|candidate| is_executable(candidate))
}

#[cfg(unix)]
fn is_executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;

    std::fs::metadata(path)
        .map(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
        .unwrap_or(false)
}

#[cfg(not(unix))]
fn is_executable(path: &Path) -> bool {
    std::fs::metadata(path)
        .map(|meta| meta.is_file())
        .unwrap_or(false)
}

#[cfg(test)]
#[cfg(unix)]
mod tests {
    use super::*;
    use std::{fs, os::unix::fs::PermissionsExt};

    fn fake_adb(dir: &Path) -> PathBuf {
        fs::create_dir_all(dir).unwrap();

        let path = dir.join(BIN_NAME);

        fs::write(&path, b"#!/bin/sh\n").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();

        path
    }

    #[test]
    fn path_comes_before_the_sdk() {
        let temp = tempfile::tempdir().unwrap();
        let on_path = fake_adb(&temp.path().join("bin"));
        let sdk = temp.path().join("sdk");
        fake_adb(&sdk.join("platform-tools"));

        let path_var = temp.path().join("bin").into_os_string();
        let found = locate_in(&Search {
            explicit: None,
            path_var: Some(&path_var),
            sdk_dirs: vec![sdk],
        });

        assert_eq!(found, Some(on_path));
    }

    #[test]
    fn the_sdk_is_used_when_path_has_no_adb() {
        let temp = tempfile::tempdir().unwrap();
        let sdk = temp.path().join("sdk");
        let in_sdk = fake_adb(&sdk.join("platform-tools"));

        let path_var = temp.path().join("empty").into_os_string();
        let found = locate_in(&Search {
            explicit: None,
            path_var: Some(&path_var),
            sdk_dirs: vec![temp.path().join("missing-sdk"), sdk],
        });

        assert_eq!(found, Some(in_sdk));
    }

    #[test]
    fn a_wrong_override_finds_nothing() {
        let temp = tempfile::tempdir().unwrap();
        let sdk = temp.path().join("sdk");
        fake_adb(&sdk.join("platform-tools"));

        let explicit = temp.path().join("nope").into_os_string();
        let found = locate_in(&Search {
            explicit: Some(&explicit),
            path_var: None,
            sdk_dirs: vec![sdk],
        });

        assert_eq!(found, None);
    }

    #[test]
    fn a_non_executable_file_is_skipped() {
        let temp = tempfile::tempdir().unwrap();
        let tools = temp.path().join("sdk").join("platform-tools");
        fs::create_dir_all(&tools).unwrap();
        fs::write(tools.join(BIN_NAME), b"not a program").unwrap();

        let found = locate_in(&Search {
            explicit: None,
            path_var: None,
            sdk_dirs: vec![temp.path().join("sdk")],
        });

        assert_eq!(found, None);
    }
}
