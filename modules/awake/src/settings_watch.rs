//! The 'keep the screen on too' setting, re-read only when the settings file changes.

use aujar_config::Settings;
use std::{path::PathBuf, time::SystemTime};

/// Where the settings come from, and how to tell they changed (one `stat` per tick).
pub(crate) struct SettingsWatch {
    path: PathBuf,
    stamp: Option<SystemTime>,
    keep_screen_on: bool,
}

impl SettingsWatch {
    pub(crate) fn new(path: PathBuf) -> Self {
        Self {
            path,
            stamp: None,
            keep_screen_on: false,
        }
    }

    /// Whether the screen is kept on too, re-read only when the file changed.
    pub(crate) fn keep_screen_on(&mut self) -> bool {
        let stamp = std::fs::metadata(&self.path)
            .and_then(|meta| meta.modified())
            .ok();

        if stamp != self.stamp {
            self.stamp = stamp;
            self.keep_screen_on = Settings::load_from(&self.path).map_or_else(
                |_| Settings::default().awake.keep_screen_on,
                |settings| settings.awake.keep_screen_on,
            );
        }

        self.keep_screen_on
    }
}
