//! Storage: everything Aujar keeps on this computer, how much room it takes, and a way to clean
//! it. Caches go at once (Aujar makes them again when needed); histories and logs ask first;
//! settings, keys and Aujar's own records are shown but never deleted here.
//!
//! Only the places listed in [`Place`] are measured or touched, each under Aujar's own folders
//! (cache, state, config), and links are removed, never followed.

use super::SettingsView;
use crate::support::files::{cache_dir, human_size, open_path};
use aujar_config::platform;
use gpui::{AnyElement, Context, SharedString, div, prelude::*};
use std::{
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

/// One kind of thing Aujar keeps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Place {
    Thumbs,
    FilePages,
    NepseDocs,
    Patro,
    Rates,
    AppIcons,
    OtherCache,
    Clipboard,
    History,
    ColorHistory,
    Timers,
    Logs,
    BackupLogs,
    AuditLog,
    Settings,
    Notes,
    Vault,
    Records,
}

/// How a place is cleaned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Clean {
    /// Delete what is in it; Aujar makes it again when needed.
    Cache,
    /// Delete it, after asking: it is gone for good.
    Delete,
    /// Clear the clipboard history through the launcher (pinned entries stay).
    Clipboard,
    /// Forget recent and frequent launches.
    History,
    /// Shown only: Aujar needs it.
    Keep,
}

/// The sections of the page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Cache,
    Data,
    Logs,
    Kept,
}

/// Cache entries that have a row of their own (the rest is "Other cached files"). `clips`
/// holds this session's copied pictures: part of the clipboard history, not a cache.
const CACHE_NAMED: [&str; 6] = [
    "thumbs",
    "file-pages",
    "nepse-docs",
    "patro",
    "rates.json",
    "clips",
];

/// State entries that have a row of their own (the rest is "Aujar's own records"). `cache` is
/// where caches live outside Linux.
const STATE_NAMED: [&str; 10] = [
    "app-icons",
    "clipboard",
    "history.toml",
    "timers",
    "logs",
    "aujar-mwb.log",
    "backup.log",
    "backup-runs.log",
    "mouse-borders-audit.log",
    "cache",
];

/// Aujar's folders.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Roots {
    pub cache: PathBuf,
    pub state: PathBuf,
    pub config: PathBuf,
    /// Notes and the vault.
    pub data: PathBuf,
    /// The Nepali calendar's months (`%LOCALAPPDATA%\aujar\patro` on Windows).
    pub patro: PathBuf,
    /// The currency converter's rates.
    pub rates: PathBuf,
}

impl Roots {
    fn current() -> Self {
        Roots {
            cache: cache_dir(),
            state: platform::state_dir(),
            config: aujar_config::Settings::path()
                .parent()
                .map_or_else(platform::config_dir, Path::to_path_buf),
            data: aujar_vault::data_dir(),
            patro: aujar_nepali_date::patro::cache_dir(),
            rates: rates_path(),
        }
    }
}

/// Where the currency converter keeps its rates (as `aujar_launcher::currency` does).
fn rates_path() -> PathBuf {
    std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| platform::home_dir().map(|home| home.join(".cache")))
        .unwrap_or_else(|| PathBuf::from("/tmp"))
        .join("aujar")
        .join("rates.json")
}

/// The entries of `dir` whose names are not in `named`.
fn others(dir: &Path, named: &[&str]) -> Vec<PathBuf> {
    fs::read_dir(dir)
        .map(|entries| {
            entries
                .flatten()
                .filter(|entry| !named.contains(&entry.file_name().to_string_lossy().as_ref()))
                .map(|entry| entry.path())
                .collect()
        })
        .unwrap_or_default()
}

impl Place {
    const ALL: [Place; 18] = [
        Place::Thumbs,
        Place::FilePages,
        Place::NepseDocs,
        Place::Patro,
        Place::Rates,
        Place::AppIcons,
        Place::OtherCache,
        Place::Clipboard,
        Place::History,
        Place::ColorHistory,
        Place::Timers,
        Place::Logs,
        Place::BackupLogs,
        Place::AuditLog,
        Place::Settings,
        Place::Notes,
        Place::Vault,
        Place::Records,
    ];

    fn name(self) -> &'static str {
        match self {
            Place::Thumbs => "File previews",
            Place::FilePages => "Document pages",
            Place::NepseDocs => "NEPSE documents",
            Place::Patro => "Nepali calendar months",
            Place::Rates => "Exchange rates",
            Place::AppIcons => "Application icons",
            Place::OtherCache => "Other cached files",
            Place::Clipboard => "Clipboard history",
            Place::History => "Launch history",
            Place::ColorHistory => "Picked colors",
            Place::Timers => "Running timers",
            Place::Logs => "Aujar logs",
            Place::BackupLogs => "Backup logs",
            Place::AuditLog => "Mouse Borders audit log",
            Place::Settings => "Settings and keys",
            Place::Notes => "Notes",
            Place::Vault => "Vault",
            Place::Records => "Aujar's own records",
        }
    }

    fn hint(self) -> &'static str {
        match self {
            Place::Thumbs => "Pictures of PDFs, videos, documents, SVGs and photos in the launcher",
            Place::FilePages => "PDF and document pages drawn for the preview",
            Place::NepseDocs => "Announcements and reports opened from NEPSE news",
            Place::Patro => "Festivals and tithis fetched for the calendar",
            Place::Rates => "The last currency rates, for working offline",
            Place::AppIcons => "Icons of Windows and macOS applications, turned into pictures",
            Place::OtherCache => "Anything else Aujar made to save time",
            Place::Clipboard => "What you copied, with its pictures. Clearing keeps pinned entries",
            Place::History => "Recent and frequent items on the empty launcher",
            Place::ColorHistory => "The Color Picker's recent colors",
            Place::Timers => {
                "Timers that are still counting; cancel them with `timer` in the launcher"
            }
            Place::Logs => "What Aujar's programs wrote down, for troubleshooting",
            Place::BackupLogs => "What each backup did, and the list of past runs",
            Place::AuditLog => "Who connected and what was shared, for security reviews",
            Place::Settings => "settings.toml, backup jobs and saved keys. Kept: Aujar needs them",
            Place::Notes => "Your notes and checklists. Delete them in the Notes window",
            Place::Vault => {
                "Passwords and private notes, encrypted. Copy this folder to back it up"
            }
            Place::Records => "Setup results and window positions. Kept: Aujar needs them",
        }
    }

    fn kind(self) -> Kind {
        match self {
            Place::Thumbs
            | Place::FilePages
            | Place::NepseDocs
            | Place::Patro
            | Place::Rates
            | Place::AppIcons
            | Place::OtherCache => Kind::Cache,
            Place::Clipboard | Place::History | Place::ColorHistory | Place::Timers => Kind::Data,
            Place::Logs | Place::BackupLogs | Place::AuditLog => Kind::Logs,
            Place::Settings | Place::Notes | Place::Vault | Place::Records => Kind::Kept,
        }
    }

    fn clean(self) -> Clean {
        match self.kind() {
            Kind::Cache => Clean::Cache,
            Kind::Logs => Clean::Delete,
            Kind::Kept => Clean::Keep,
            Kind::Data => match self {
                Place::Clipboard => Clean::Clipboard,
                Place::History => Clean::History,
                Place::ColorHistory => Clean::Delete,
                _ => Clean::Keep,
            },
        }
    }

    fn key(self) -> String {
        format!("{self:?}").to_lowercase()
    }

    /// The files and folders this place is made of.
    fn paths(self, roots: &Roots) -> Vec<PathBuf> {
        let state = |name: &str| vec![roots.state.join(name)];

        match self {
            Place::Thumbs => vec![roots.cache.join("thumbs")],
            Place::FilePages => vec![roots.cache.join("file-pages")],
            Place::NepseDocs => vec![roots.cache.join("nepse-docs")],
            Place::Patro => vec![roots.patro.clone()],
            Place::Rates => vec![roots.rates.clone()],
            Place::AppIcons => state("app-icons"),
            Place::OtherCache => others(&roots.cache, &CACHE_NAMED),
            Place::Clipboard => vec![roots.state.join("clipboard"), roots.cache.join("clips")],
            Place::History => state("history.toml"),
            Place::ColorHistory => vec![roots.config.join("color-history.txt")],
            Place::Timers => state("timers"),
            Place::Logs => vec![roots.state.join("logs"), roots.state.join("aujar-mwb.log")],
            Place::BackupLogs => vec![
                roots.state.join("backup.log"),
                roots.state.join("backup-runs.log"),
            ],
            Place::AuditLog => state("mouse-borders-audit.log"),
            Place::Settings => others(&roots.config, &["color-history.txt"]),
            Place::Notes => vec![roots.data.join("notes")],
            Place::Vault => vec![roots.data.join("vault")],
            Place::Records => others(&roots.state, &STATE_NAMED),
        }
    }

    /// The folder Open shows.
    fn folder(self, roots: &Roots) -> PathBuf {
        match self {
            Place::Settings | Place::ColorHistory => roots.config.clone(),
            Place::Records | Place::History | Place::Logs | Place::BackupLogs | Place::AuditLog => {
                roots.state.clone()
            }
            Place::OtherCache | Place::Rates => roots.cache.clone(),
            _ => self
                .paths(roots)
                .into_iter()
                .find(|path| path.is_dir())
                .unwrap_or_else(|| roots.cache.clone()),
        }
    }
}

/// Size and file count of one place.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct Usage {
    pub bytes: u64,
    pub files: u64,
}

/// Add up `path`: a file, or a folder and everything in it. Links count as themselves.
fn usage_of(path: &Path, usage: &mut Usage) {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return;
    };

    if meta.is_dir() {
        for entry in fs::read_dir(path).into_iter().flatten().flatten() {
            usage_of(&entry.path(), usage);
        }
    } else {
        usage.bytes += meta.len();
        usage.files += 1;
    }
}

fn measure(place: Place, roots: &Roots) -> Usage {
    let mut usage = Usage::default();

    for path in place.paths(roots) {
        usage_of(&path, &mut usage);
    }

    usage
}

/// Delete `path`: a file or link, or what is in a folder (the folder stays, so whatever writes
/// into it keeps working).
fn empty(path: &Path) -> std::io::Result<()> {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return Ok(());
    };

    if !meta.is_dir() {
        return fs::remove_file(path);
    }

    for entry in fs::read_dir(path)?.flatten() {
        let inner = entry.path();

        // `remove_dir_all` removes links inside without following them.
        if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            fs::remove_dir_all(&inner)?;
        } else {
            fs::remove_file(&inner)?;
        }
    }

    Ok(())
}

/// Delete the places in `places` that are deleted as files (caches, logs). Returns the bytes
/// freed and the first error.
fn delete(places: &[Place], roots: &Roots) -> (u64, Option<String>) {
    let mut freed = 0;
    let mut error = None;

    for place in places
        .iter()
        .filter(|place| matches!(place.clean(), Clean::Cache | Clean::Delete))
    {
        for path in place.paths(roots) {
            let mut usage = Usage::default();

            usage_of(&path, &mut usage);

            match empty(&path) {
                Ok(()) => freed += usage.bytes,
                Err(failure) => {
                    error.get_or_insert_with(|| format!("{}: {failure}", path.display()));
                }
            }
        }
    }

    (freed, error)
}

/// What the page knows.
#[derive(Debug, Default)]
pub(super) struct State {
    /// Each place's usage, once measured.
    usage: Option<Vec<(Place, Usage)>>,
    measuring: bool,
}

impl State {
    /// Everything Aujar keeps, once measured.
    pub(super) fn total(&self) -> Option<u64> {
        self.usage
            .as_ref()
            .map(|usage| usage.iter().map(|(_, usage)| usage.bytes).sum())
    }

    fn of(&self, place: Place) -> Option<Usage> {
        self.usage
            .as_ref()?
            .iter()
            .find(|(each, _)| *each == place)
            .map(|(_, usage)| *usage)
    }

    fn bytes_of(&self, kind: Kind) -> u64 {
        self.usage.as_ref().map_or(0, |usage| {
            usage
                .iter()
                .filter(|(place, _)| place.kind() == kind)
                .map(|(_, usage)| usage.bytes)
                .sum()
        })
    }
}

/// `16.2 MB · 1,204 files`.
fn describe(usage: Usage) -> String {
    if usage.files == 0 {
        return "Empty".to_owned();
    }

    format!(
        "{} \u{b7} {} {}",
        human_size(usage.bytes),
        usage.files,
        if usage.files == 1 { "file" } else { "files" }
    )
}

impl SettingsView {
    /// Measure every place again (in the background).
    pub(super) fn refresh_storage(&mut self, cx: &mut Context<Self>) {
        if self.storage.measuring {
            return;
        }

        self.storage.measuring = true;
        cx.spawn(async move |this, cx| {
            let usage = cx
                .background_executor()
                .spawn(async {
                    let roots = Roots::current();

                    Place::ALL
                        .into_iter()
                        .map(|place| (place, measure(place, &roots)))
                        .collect::<Vec<_>>()
                })
                .await;

            let _ = this.update(cx, |this, cx| {
                this.storage.usage = Some(usage);
                this.storage.measuring = false;
                cx.notify();
            });
        })
        .detach();
    }

    /// Clean `places` (caches and logs are deleted; the clipboard and launch histories are
    /// cleared the way their own buttons do), then measure again.
    fn clean_storage(&mut self, places: Vec<Place>, cx: &mut Context<Self>) {
        for place in &places {
            match place.clean() {
                Clean::Clipboard => {
                    if let Some(sender) = crate::bridge::UI_SENDER.get() {
                        let _ = sender.try_send(crate::bridge::UiMessage::ClearClips);
                    }
                }
                Clean::History => {
                    if let Err(error) = aujar_config::History::default().save() {
                        self.status = Some(format!("Could not clear the history: {error:#}"));
                    }
                }
                Clean::Cache | Clean::Delete | Clean::Keep => {}
            }
        }

        self.status = Some("Cleaning\u{2026}".to_owned());
        cx.notify();
        cx.spawn(async move |this, cx| {
            let (freed, error) = cx
                .background_executor()
                .spawn(async move { delete(&places, &Roots::current()) })
                .await;

            // The launcher clears the clipboard on its own thread: give it a moment.
            cx.background_executor()
                .timer(Duration::from_millis(400))
                .await;

            let _ = this.update(cx, |this, cx| {
                this.status = Some(match error {
                    Some(error) => format!("Could not delete everything: {error}"),
                    None if freed > 0 => format!("Freed {}", human_size(freed)),
                    None => "Cleaned".to_owned(),
                });
                this.storage.measuring = false;
                this.refresh_storage(cx);
            });
        })
        .detach();
    }

    pub(super) fn storage_page(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let roots = Roots::current();
        let state = &self.storage;
        let total = state.total();
        let caches = state.bytes_of(Kind::Cache);
        let shown = |bytes: u64| {
            if state.usage.is_some() {
                human_size(bytes)
            } else {
                "Measuring\u{2026}".to_owned()
            }
        };

        let clean_caches = if caches > 0 {
            self.confirm_button(
                "storage-clean-caches",
                "Clean caches",
                "Delete every cache?",
                cx,
                |this, cx| {
                    let caches = Place::ALL
                        .into_iter()
                        .filter(|place| place.kind() == Kind::Cache)
                        .collect();

                    this.clean_storage(caches, cx);
                },
            )
        } else {
            div().into_any_element()
        };
        let refresh = self
            .pill("storage-refresh".into(), "Measure again", false)
            .on_click(cx.listener(|this, _, _, cx| {
                this.refresh_storage(cx);
                cx.notify();
            }));

        let mut folders: Vec<(&str, PathBuf)> = vec![
            ("Settings folder", roots.config.clone()),
            ("Data folder", roots.state.clone()),
        ];

        if !roots.cache.starts_with(&roots.state) {
            folders.push(("Cache folder", roots.cache.clone()));
        }

        let folder_rows = folders.into_iter().map(|(label, path)| {
            let shown_path = path.display().to_string();
            let open = self
                .pill(
                    SharedString::from(format!("storage-open-{label}")),
                    "Open",
                    false,
                )
                .on_click(cx.listener(move |_, _, _, _| open_path(&path)));

            self.row(label, &shown_path, open)
        });

        let mut overview = vec![
            self.row(
                "Aujar uses",
                "Everything below, on this computer",
                self.keycap(&total.map_or_else(|| "Measuring\u{2026}".to_owned(), human_size)),
            ),
            self.row(
                "Caches",
                &format!(
                    "{}: safe to delete; Aujar makes them again when needed",
                    shown(caches)
                ),
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .child(clean_caches)
                    .child(refresh),
            ),
        ];

        overview.extend(folder_rows);

        // Empty caches are left out once measured; everything else always shows.
        let mut section = |kind: Kind| -> Vec<AnyElement> {
            Place::ALL
                .into_iter()
                .filter(|place| place.kind() == kind)
                .filter(|place| {
                    kind != Kind::Cache || state.of(*place).is_none_or(|usage| usage.files > 0)
                })
                .map(|place| self.storage_row(place, &roots, cx))
                .collect()
        };
        let cache_rows = section(Kind::Cache);
        let data_rows = section(Kind::Data);
        let log_rows = section(Kind::Logs);
        let kept_rows = section(Kind::Kept);

        let mut page = vec![self.section("Overview", overview)];

        for (title, rows) in [
            ("Caches", cache_rows),
            ("History", data_rows),
            ("Logs", log_rows),
            ("Kept", kept_rows),
        ] {
            if !rows.is_empty() {
                page.push(self.section(title, rows));
            }
        }

        page
    }

    fn storage_row(&self, place: Place, roots: &Roots, cx: &mut Context<Self>) -> AnyElement {
        let usage = self.storage.of(place);
        let empty = usage.is_some_and(|usage| usage.files == 0);
        let hint = match usage {
            Some(usage) => format!("{} \u{2014} {}", describe(usage), place.hint()),
            None => place.hint().to_owned(),
        };
        let folder = place.folder(roots);
        let open = self
            .pill(
                SharedString::from(format!("storage-open-{}", place.key())),
                "Open",
                false,
            )
            .on_click(cx.listener(move |_, _, _, _| open_path(&folder)));
        let action: Option<AnyElement> = match place.clean() {
            Clean::Keep => None,
            _ if empty => None,
            clean => {
                let (label, question) = match clean {
                    Clean::Cache => ("Delete", "Delete? Aujar makes it again when needed"),
                    Clean::Clipboard => ("Clear", "Clear the clipboard history?"),
                    Clean::History => ("Clear", "Forget recent and frequent?"),
                    _ => ("Delete", "Delete for good?"),
                };

                Some(self.confirm_button(
                    SharedString::from(format!("storage-delete-{}", place.key())),
                    label,
                    question,
                    cx,
                    move |this, cx| this.clean_storage(vec![place], cx),
                ))
            }
        };
        let controls = div()
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .child(open)
            .children(action);

        self.row(place.name(), &hint, controls)
    }
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    fn roots(base: &Path) -> Roots {
        Roots {
            cache: base.join("cache"),
            data: base.join("data"),
            state: base.join("state"),
            config: base.join("config"),
            patro: base.join("cache/patro"),
            rates: base.join("cache/rates.json"),
        }
    }

    fn write(path: &Path, bytes: usize) {
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }

        let _ = fs::write(path, vec![b'x'; bytes]);
    }

    #[test]
    fn places_are_measured_and_cleaned_only_where_allowed() {
        let base = std::env::temp_dir().join(format!("aujar-storage-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let roots = roots(&base);

        write(&roots.cache.join("thumbs/a.png"), 1000);
        write(&roots.cache.join("thumbs/deep/b.png"), 500);
        write(&roots.cache.join("clips/picture.png"), 300);
        write(&roots.cache.join("odd.bin"), 7);
        write(&roots.state.join("logs/aujar.log"), 40);
        write(&roots.state.join("setup.json"), 20);
        write(&roots.config.join("settings.toml"), 10);
        write(&roots.config.join("color-history.txt"), 5);

        assert_eq!(
            measure(Place::Thumbs, &roots),
            Usage {
                bytes: 1500,
                files: 2
            }
        );
        // This session's clipboard pictures belong to the clipboard, not to "other" caches.
        assert_eq!(measure(Place::Clipboard, &roots).bytes, 300);
        assert_eq!(measure(Place::OtherCache, &roots).bytes, 7);
        assert_eq!(measure(Place::Records, &roots).bytes, 20);
        assert_eq!(measure(Place::Settings, &roots).bytes, 10);
        assert_eq!(measure(Place::ColorHistory, &roots).bytes, 5);

        // Caches and logs go; the folder stays for whatever writes into it.
        let (freed, error) = delete(&[Place::Thumbs, Place::Logs], &roots);
        assert_eq!((freed, error), (1540, None));
        assert!(roots.cache.join("thumbs").is_dir());
        assert_eq!(measure(Place::Thumbs, &roots), Usage::default());

        // Kept places and the clipboard are never deleted as files.
        let (freed, _) = delete(&[Place::Settings, Place::Records, Place::Clipboard], &roots);
        assert_eq!(freed, 0);
        assert!(roots.config.join("settings.toml").is_file());
        assert!(roots.state.join("setup.json").is_file());
        assert!(roots.cache.join("clips/picture.png").is_file());

        let _ = fs::remove_dir_all(&base);
    }

    #[cfg(unix)]
    #[test]
    fn links_are_removed_not_followed() {
        let base = std::env::temp_dir().join(format!("aujar-storage-link-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let roots = roots(&base);
        let outside = base.join("outside");

        write(&outside.join("precious.txt"), 9);
        let _ = fs::create_dir_all(roots.cache.join("thumbs"));
        let _ = std::os::unix::fs::symlink(&outside, roots.cache.join("thumbs/link"));

        let (_, error) = delete(&[Place::Thumbs], &roots);
        assert_eq!(error, None);
        assert!(outside.join("precious.txt").is_file());
        assert!(!roots.cache.join("thumbs/link").exists());

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn every_place_has_a_clean_rule_that_fits_its_kind() {
        for place in Place::ALL {
            match place.kind() {
                Kind::Cache => assert_eq!(place.clean(), Clean::Cache, "{place:?}"),
                Kind::Kept => assert_eq!(place.clean(), Clean::Keep, "{place:?}"),
                Kind::Logs => assert_eq!(place.clean(), Clean::Delete, "{place:?}"),
                Kind::Data => {}
            }
        }

        assert_eq!(
            describe(Usage {
                bytes: 2048,
                files: 1
            }),
            "2.0 KB \u{b7} 1 file"
        );
    }
}

// endregion: --- Tests
