// region:    --- Modules

mod apps;
mod calculator;
mod commands;
mod currency;
mod dictionary;
mod files;
mod icons;
mod launcher;
mod model;
mod native_apps;
mod nepali_date;
mod nepse;
mod nexdesk;
mod options;
mod panels;
mod ranking;
mod recent;
mod shell;
mod sports;
mod stocks;
mod system;
pub mod timers;
mod tools;
mod units;
mod weather;
mod web;
mod windows;

pub use apps::{AppsProvider, DesktopEntry, default_dirs, parse_desktop_entry, parse_exec};
pub use calculator::{CalculatorProvider, evaluate};
pub use commands::CommandsProvider;
pub use currency::CurrencyProvider;
pub use dictionary::DictionaryProvider;
pub use files::{FilesProvider, folder_token};
pub use icons::resolve_icon;
pub use launcher::{Launcher, LauncherQuery};
pub use model::{LaunchSpec, Provider, ResultKind, SearchResult};
pub use nepali_date::NepaliDateProvider;
pub use nepse::{NepseProvider, spawn_alert_watcher as spawn_nepse_alert_watcher};
pub use nexdesk::NexDeskProvider;
pub use options::LauncherOptions;
pub use panels::SettingsPanelsProvider;
pub use ranking::{score, score_lowered, score_strict};
pub use shell::ShellProvider;
pub use sports::SportsProvider;
pub use stocks::StocksProvider;
pub use system::SystemProvider;
pub use units::{UnitsProvider, convert_query};
pub use weather::WeatherProvider;
pub use windows::{GNOME_BUS_NAME, GNOME_OBJECT_PATH, WindowsProvider};

// endregion: --- Modules
