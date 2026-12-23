//! The short value shown beside each page in the settings sidebar, so the current state is
//! readable without opening the page (`980px`, `14/17`, `HEX`, `Subnet`).

use crate::catalog::PageId;
use aujar_config::Settings;

/// Awake's state as the daemon reports it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AwakeLive {
    /// The computer sleeps as usual.
    Off,
    /// Kept awake until turned off.
    On,
    /// Kept awake for this many more seconds.
    Timed {
        /// Seconds left.
        remaining_seconds: u64,
    },
    /// The daemon cannot keep the computer awake.
    Unavailable,
}

/// The Android page's state as the daemon reports it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AndroidLive {
    /// adb is not installed.
    Missing,
    /// This many devices are connected and ready.
    Devices(usize),
}

/// Values that live outside `settings.toml` (the daemon's state, other config files). The UI
/// fills what it knows; `None` means "not loaded yet" and the page shows a neutral badge.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LiveStatus {
    /// Awake's state.
    pub awake: Option<AwakeLive>,
    /// Whether the NexDesk manager is installed.
    pub nexdesk_installed: Option<bool>,
    /// Android: whether adb is installed, and how many devices are ready.
    pub android: Option<AndroidLive>,
    /// Configured backup jobs.
    pub backup_jobs: Option<usize>,
    /// Bytes Aujar keeps on disk (Storage), once measured.
    pub storage_bytes: Option<u64>,
}

/// The badge for `page`, or `None` when the page has nothing worth summarising.
pub fn badge(page: PageId, settings: &Settings, live: &LiveStatus) -> Option<String> {
    match page {
        PageId::Appearance => Some(format!("{}px", settings.appearance.width)),
        PageId::Search => {
            let (on, total) = settings.plugins.enabled_count();

            Some(format!("{on}/{total}"))
        }
        PageId::Web => Some(settings.web.engine.name().to_owned()),
        PageId::Files => Some(count(settings.files.roots.len(), "root", "roots")),
        PageId::General => None,
        PageId::ColorPicker => color_picker(settings),
        PageId::TextExtractor => languages(&settings.text_extractor.languages),
        PageId::Awake => live.awake.map(awake),
        PageId::Patro => settings.plugins.nepali_date.then(|| "BS".to_owned()),
        PageId::MouseBorders => Some(mouse_borders(settings).to_owned()),
        PageId::NexDesk => Some(
            match live.nexdesk_installed {
                Some(false) => "Missing",
                Some(true) | None => "RDP",
            }
            .to_owned(),
        ),
        PageId::Android => live.android.map(|android| match android {
            AndroidLive::Missing => "Missing".to_owned(),
            AndroidLive::Devices(0) => "adb".to_owned(),
            AndroidLive::Devices(n) => count(n, "device", "devices"),
        }),
        PageId::Backup => live.backup_jobs.map(|n| count(n, "job", "jobs")),
        PageId::History => settings.plugins.clipboard.then(|| "Clip".to_owned()),
        PageId::Storage => live.storage_bytes.map(short_size),
    }
}

/// `34 MB`, `512 KB`, `1.2 GB`: whole numbers below 10 of a unit get one decimal.
pub fn short_size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];

    let mut value = bytes as f64;
    let mut unit = 0;

    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }

    if unit == 0 || value >= 10.0 {
        format!("{value:.0} {}", UNITS[unit])
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

fn awake(state: AwakeLive) -> String {
    match state {
        AwakeLive::Off => "Off".to_owned(),
        AwakeLive::On => "On".to_owned(),
        AwakeLive::Unavailable => "N/A".to_owned(),
        AwakeLive::Timed { remaining_seconds } => duration(remaining_seconds),
    }
}

/// `1h 20m`, `45m`, `2h`, `<1m`.
fn duration(seconds: u64) -> String {
    let minutes = seconds / 60;
    let (hours, minutes) = (minutes / 60, minutes % 60);

    match (hours, minutes) {
        (0, 0) => "<1m".to_owned(),
        (0, m) => format!("{m}m"),
        (h, 0) => format!("{h}h"),
        (h, m) => format!("{h}h {m}m"),
    }
}

/// `1 root`, `3 roots`.
fn count(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

fn color_picker(settings: &Settings) -> Option<String> {
    if !settings.color_picker.enabled {
        return Some("Off".to_owned());
    }

    let format = settings.color_picker.default_format.trim();

    (!format.is_empty()).then(|| format.to_uppercase())
}

/// `eng+nep` for two languages; `eng +2` when there are more.
fn languages(languages: &[String]) -> Option<String> {
    match languages {
        [] => None,
        [one] => Some(one.clone()),
        [first, second] => Some(format!("{first}+{second}")),
        [first, rest @ ..] => Some(format!("{first} +{}", rest.len())),
    }
}

fn mouse_borders(settings: &Settings) -> &'static str {
    let mb = &settings.mouse_borders;

    match (mb.enabled, mb.same_subnet_only) {
        (false, _) => "Off",
        (true, true) => "Subnet",
        (true, false) => "On",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings() -> Settings {
        Settings::default()
    }

    #[test]
    fn appearance_shows_the_width() {
        let mut settings = settings();

        settings.appearance.width = 980;
        assert_eq!(
            badge(PageId::Appearance, &settings, &LiveStatus::default()).as_deref(),
            Some("980px")
        );
    }

    #[test]
    fn search_counts_enabled_plugins() {
        let settings = settings();
        let (on, total) = settings.plugins.enabled_count();

        assert_eq!(
            badge(PageId::Search, &settings, &LiveStatus::default()),
            Some(format!("{on}/{total}"))
        );
    }

    #[test]
    fn live_values_are_used_when_known() {
        let live = LiveStatus {
            awake: Some(AwakeLive::Timed {
                remaining_seconds: 4_800,
            }),
            nexdesk_installed: Some(false),
            android: Some(AndroidLive::Devices(2)),
            backup_jobs: Some(3),
            storage_bytes: Some(34 * 1024 * 1024),
        };
        let settings = settings();

        assert_eq!(
            badge(PageId::Awake, &settings, &live).as_deref(),
            Some("1h 20m")
        );
        assert_eq!(
            badge(PageId::NexDesk, &settings, &live).as_deref(),
            Some("Missing")
        );
        assert_eq!(
            badge(PageId::Android, &settings, &live).as_deref(),
            Some("2 devices")
        );
        assert_eq!(
            badge(PageId::Storage, &settings, &live).as_deref(),
            Some("34 MB")
        );
        assert_eq!(
            badge(PageId::Backup, &settings, &live).as_deref(),
            Some("3 jobs")
        );
    }

    #[test]
    fn unknown_live_values_fall_back() {
        let settings = settings();
        let live = LiveStatus::default();

        assert_eq!(badge(PageId::Awake, &settings, &live), None);
        assert_eq!(
            badge(PageId::NexDesk, &settings, &live).as_deref(),
            Some("RDP")
        );
        assert_eq!(badge(PageId::Backup, &settings, &live), None);
        assert_eq!(badge(PageId::Storage, &settings, &live), None);
        assert_eq!(short_size(512), "512 B");
        assert_eq!(short_size(34 * 1024 * 1024 + 300_000), "34 MB");
        assert_eq!(short_size(1_288_490_189), "1.2 GB");
    }

    #[test]
    fn durations_read_naturally() {
        assert_eq!(duration(30), "<1m");
        assert_eq!(duration(45 * 60), "45m");
        assert_eq!(duration(2 * 3600), "2h");
        assert_eq!(duration(3600 + 20 * 60 + 59), "1h 20m");
        assert_eq!(awake(AwakeLive::On), "On");
    }

    #[test]
    fn mouse_borders_reflects_enabled_and_subnet() {
        let mut settings = settings();

        settings.mouse_borders.enabled = false;
        assert_eq!(mouse_borders(&settings), "Off");

        settings.mouse_borders.enabled = true;
        settings.mouse_borders.same_subnet_only = true;
        assert_eq!(mouse_borders(&settings), "Subnet");

        settings.mouse_borders.same_subnet_only = false;
        assert_eq!(mouse_borders(&settings), "On");
    }

    #[test]
    fn language_lists_stay_short() {
        let langs =
            |list: &[&str]| -> Vec<String> { list.iter().map(|lang| (*lang).to_owned()).collect() };

        assert_eq!(languages(&[]), None);
        assert_eq!(languages(&langs(&["eng"])).as_deref(), Some("eng"));
        assert_eq!(
            languages(&langs(&["eng", "nep"])).as_deref(),
            Some("eng+nep")
        );
        assert_eq!(
            languages(&langs(&["eng", "nep", "hin"])).as_deref(),
            Some("eng +2")
        );
    }

    #[test]
    fn color_picker_shows_its_format_or_off() {
        let mut settings = settings();

        settings.color_picker.enabled = true;
        settings.color_picker.default_format = "hex".to_owned();
        assert_eq!(color_picker(&settings).as_deref(), Some("HEX"));

        settings.color_picker.enabled = false;
        assert_eq!(color_picker(&settings).as_deref(), Some("Off"));
    }
}
