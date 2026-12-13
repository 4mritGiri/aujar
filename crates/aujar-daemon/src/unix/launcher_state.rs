//! The launcher, rebuilt when the provider settings change.

use aujar_launcher::Launcher;
use std::{sync::Arc, time::Duration};

use super::shared::Shared;

/// The launcher plus the settings file it was built from. The launcher is rebuilt when the
/// file changes, so toggling a plugin in settings needs no daemon restart.
pub(crate) struct LauncherState {
    launcher: Arc<Launcher>,
    options: aujar_launcher::LauncherOptions,
    stamp: Option<std::time::SystemTime>,
    /// When the settings file was last looked at (one `stat` per second at most).
    checked: std::time::Instant,
}

/// How often the settings file is checked for changes.
const SETTINGS_RECHECK: Duration = Duration::from_secs(1);

fn settings_stamp() -> Option<std::time::SystemTime> {
    std::fs::metadata(aujar_config::Settings::path())
        .and_then(|meta| meta.modified())
        .ok()
}

fn launcher_options(settings: &aujar_config::Settings) -> aujar_launcher::LauncherOptions {
    aujar_launcher::LauncherOptions {
        applications: settings.plugins.applications,
        calculator: settings.plugins.calculator,
        units: settings.plugins.units,
        currency: settings.plugins.currency,
        files: settings.plugins.files,
        system: settings.plugins.system,
        shell: settings.plugins.shell,
        commands: settings.plugins.commands,
        dictionary: settings.plugins.dictionary,
        weather: settings.plugins.weather,
        imperial: settings.weather.imperial,
        weather_places: settings.weather.places.clone(),
        // Aujar's utilities run this same executable (`aujar snip`, `aujar awake for 2h`).
        aujar_exe: std::env::current_exe()
            .ok()
            .map(|path| path.to_string_lossy().into_owned()),
        stocks: settings.plugins.stocks,
        nepse: settings.plugins.nepse,
        sports: settings.plugins.sports,
        windows: settings.plugins.windows,
        nexdesk: settings.plugins.nexdesk,
        settings_panels: settings.plugins.settings_panels,
        nepali_date: settings.plugins.nepali_date,
        file_roots: settings.files.roots.clone(),
        file_depth: settings.files.max_depth as usize,
    }
}

pub(crate) fn current_options() -> aujar_launcher::LauncherOptions {
    launcher_options(&aujar_config::Settings::load_or_default())
}

impl LauncherState {
    pub(crate) fn new() -> Self {
        let options = current_options();

        Self {
            launcher: Arc::new(Launcher::with_options(&options)),
            options,
            stamp: settings_stamp(),
            checked: std::time::Instant::now(),
        }
    }
}

/// The current launcher, rebuilt only when a setting that affects the providers changed.
///
/// The lock is held just long enough to clone an `Arc`, so searches run concurrently and
/// outside it. Appearance-only edits (theme, width, ...) change the settings file but not the
/// options, so they no longer throw away the file index and rescan the disk.
pub(crate) fn current_launcher(shared: &Shared) -> Arc<Launcher> {
    let mut state = shared
        .launcher
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());

    if state.checked.elapsed() >= SETTINGS_RECHECK {
        state.checked = std::time::Instant::now();

        let stamp = settings_stamp();

        if stamp != state.stamp {
            state.stamp = stamp;

            let options = current_options();

            if options != state.options {
                tracing::info!("provider settings changed; rebuilding the launcher");

                state.launcher = Arc::new(Launcher::with_options(&options));
                state.options = options;
            }
        }
    }

    Arc::clone(&state.launcher)
}
