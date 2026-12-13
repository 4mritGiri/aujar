//! The Awake settings ('keep the screen on too', the apps that keep it awake), re-read only
//! when the settings file changes.

use aujar_config::Settings;
use std::{path::PathBuf, time::SystemTime};

/// Where the settings come from, and how to tell they changed (one `stat` per tick).
pub(crate) struct SettingsWatch {
    path: PathBuf,
    stamp: Option<SystemTime>,
    keep_screen_on: bool,
    apps: Vec<String>,
}

impl SettingsWatch {
    pub(crate) fn new(path: PathBuf) -> Self {
        Self {
            path,
            stamp: None,
            keep_screen_on: false,
            apps: Vec::new(),
        }
    }

    /// The applications that keep the computer awake while open.
    pub(crate) fn apps(&mut self) -> Vec<String> {
        self.refresh();
        self.apps.clone()
    }

    /// Whether the screen is kept on too, re-read only when the file changed.
    pub(crate) fn keep_screen_on(&mut self) -> bool {
        self.refresh();
        self.keep_screen_on
    }

    fn refresh(&mut self) {
        let stamp = std::fs::metadata(&self.path)
            .and_then(|meta| meta.modified())
            .ok();

        if stamp != self.stamp {
            self.stamp = stamp;
            let awake = Settings::load_from(&self.path)
                .map_or_else(|_| Settings::default().awake, |settings| settings.awake);

            self.keep_screen_on = awake.keep_screen_on;
            self.apps = awake.apps;
        }
    }
}
