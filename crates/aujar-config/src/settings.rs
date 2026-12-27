//! User-facing settings, shared by the daemon (which providers are on) and the UI
//! (look and feel). Stored as TOML in `~/.config/aujar/settings.toml`.
//!
//! Every field has a default, so a missing file or missing keys are fine.

use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    Dark,
    Light,
}

/// Where the launcher appears when it opens. Wayland compositors choose the position of a
/// new window themselves, so this is honoured on X11 and macOS-style setups only; dragging
/// the window works everywhere.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LauncherPosition {
    /// Centered on the screen.
    Center,
    /// Horizontally centered, in the upper part of the screen (like Spotlight).
    Top,
    /// Wherever it was when you last moved it.
    Remember,
}

impl LauncherPosition {
    pub const ALL: [LauncherPosition; 3] = [
        LauncherPosition::Top,
        LauncherPosition::Center,
        LauncherPosition::Remember,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            LauncherPosition::Center => "Center",
            LauncherPosition::Top => "Top",
            LauncherPosition::Remember => "Last place",
        }
    }
}

/// Where the launcher's icons come from.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum IconStyle {
    /// The desktop's icon theme (folders, file types, servers, the terminal, ...), and
    /// Aujar's own icon where the theme has none.
    #[default]
    System,
    /// Aujar's own icons everywhere (applications keep theirs).
    Aujar,
}

impl IconStyle {
    pub const ALL: [IconStyle; 2] = [IconStyle::System, IconStyle::Aujar];

    pub const fn name(self) -> &'static str {
        match self {
            IconStyle::System => "System",
            IconStyle::Aujar => "Aujar",
        }
    }
}

/// Which side of the results list the preview pane sits on.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PreviewSide {
    /// Left of the list.
    Left,
    /// Right of the list, like Spotlight.
    #[default]
    Right,
}

impl PreviewSide {
    pub const ALL: [PreviewSide; 2] = [PreviewSide::Left, PreviewSide::Right];

    pub const fn name(self) -> &'static str {
        match self {
            PreviewSide::Left => "Left",
            PreviewSide::Right => "Right",
        }
    }

    /// The other side.
    pub const fn flipped(self) -> Self {
        match self {
            PreviewSide::Left => PreviewSide::Right,
            PreviewSide::Right => PreviewSide::Left,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Accent {
    Blue,
    Purple,
    Pink,
    Orange,
    Green,
    Teal,
}

impl Accent {
    pub const ALL: [Accent; 6] = [
        Accent::Blue,
        Accent::Purple,
        Accent::Pink,
        Accent::Orange,
        Accent::Green,
        Accent::Teal,
    ];

    /// `0xRRGGBB`.
    pub const fn rgb(self) -> u32 {
        match self {
            Accent::Blue => 0x0a64d8,
            Accent::Purple => 0x7c4dff,
            Accent::Pink => 0xd6409f,
            Accent::Orange => 0xe5732d,
            Accent::Green => 0x2f9e5b,
            Accent::Teal => 0x13a3a8,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Engine {
    DuckDuckGo,
    Google,
    Brave,
    Bing,
    Startpage,
}

impl Engine {
    pub const ALL: [Engine; 5] = [
        Engine::DuckDuckGo,
        Engine::Google,
        Engine::Brave,
        Engine::Bing,
        Engine::Startpage,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Engine::DuckDuckGo => "DuckDuckGo",
            Engine::Google => "Google",
            Engine::Brave => "Brave",
            Engine::Bing => "Bing",
            Engine::Startpage => "Startpage",
        }
    }

    /// URL prefix; the percent-encoded query is appended.
    pub const fn url(self) -> &'static str {
        match self {
            Engine::DuckDuckGo => "https://duckduckgo.com/?q=",
            Engine::Google => "https://www.google.com/search?q=",
            Engine::Brave => "https://search.brave.com/search?q=",
            Engine::Bing => "https://www.bing.com/search?q=",
            Engine::Startpage => "https://www.startpage.com/do/search?q=",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Appearance {
    /// The key that shows or hides the launcher (`CTRL+ALT+space`). Windows and macOS bind it
    /// in the daemon; GNOME gets it as a custom shortcut (Settings › General).
    pub launcher_shortcut: String,
    pub theme: Theme,
    pub accent: Accent,
    /// Launcher width in pixels. Drag the launcher's right edge to change it.
    pub width: u32,
    /// Height of the results card below the search field, in pixels. Drag the card's bottom
    /// edge to change it.
    pub height: u32,
    /// Maximum application results shown (other sections are capped lower).
    pub max_results: u32,
    pub show_icons: bool,
    /// The desktop's icon theme, or Aujar's own icons.
    pub icons: IconStyle,
    /// Keyboard-hint bar at the bottom of the launcher.
    pub show_footer: bool,
    /// Fade the launcher in when it opens and out when it closes.
    pub animations: bool,
    /// Rain, snow and lightning across the launcher while a weather result is selected
    /// (needs `animations`).
    pub weather_effects: bool,
    /// Details panel beside the list showing the selected result.
    pub show_preview: bool,
    /// Width of the preview pane in pixels. Drag the line between the list and the pane.
    pub preview_width: u32,
    /// Which side of the list the preview pane is on.
    pub preview_side: PreviewSide,
    /// Height of a stock or NEPSE chart's plot in the preview, in pixels. Drag the bar under
    /// the chart.
    pub chart_height: u32,
    /// Recent and frequently used items when the search box is empty.
    pub show_recents: bool,
    /// Hide the launcher when it loses focus (click elsewhere).
    pub close_on_blur: bool,
    /// Window opacity in percent (both windows). Lower values let the desktop show through.
    pub opacity: u32,
    /// Corner radius of the windows, in pixels.
    pub corner_radius: u32,
    /// Ask the compositor to blur what is behind the windows, where it supports that.
    pub blur: bool,
    /// Draw macOS-style close / minimize / zoom buttons in the color editor window.
    pub traffic_lights: bool,
    /// The launcher can be moved by dragging its search bar.
    pub launcher_movable: bool,
    /// Where the launcher opens.
    pub launcher_position: LauncherPosition,
    /// Last launcher position (`x`, `y` in pixels), saved when you move it. Used when
    /// `launcher_position = "remember"`.
    pub launcher_origin: Option<(i32, i32)>,
}

impl Appearance {
    /// Allowed launcher widths, in pixels.
    pub const WIDTH_RANGE: std::ops::RangeInclusive<u32> = 480..=1000;
    /// Allowed results card heights, in pixels.
    pub const HEIGHT_RANGE: std::ops::RangeInclusive<u32> = 300..=900;
    /// Allowed preview pane widths, in pixels.
    pub const PREVIEW_WIDTH_RANGE: std::ops::RangeInclusive<u32> = 220..=560;
    /// Allowed chart plot heights, in pixels.
    pub const CHART_HEIGHT_RANGE: std::ops::RangeInclusive<u32> = 100..=460;
    /// Allowed result counts per section.
    pub const MAX_RESULTS_RANGE: std::ops::RangeInclusive<u32> = 3..=12;
    /// Allowed window opacity, in percent.
    pub const OPACITY_RANGE: std::ops::RangeInclusive<u32> = 60..=100;
    /// Allowed corner radius, in pixels.
    pub const CORNER_RADIUS_RANGE: std::ops::RangeInclusive<u32> = 0..=28;
}

impl Default for Appearance {
    fn default() -> Self {
        Self {
            // macOS: Ctrl+Option+Space is "next input source"; Option+Space as Alfred uses.
            launcher_shortcut: if cfg!(target_os = "macos") {
                "ALT+space"
            } else {
                "CTRL+ALT+space"
            }
            .to_owned(),
            theme: Theme::Dark,
            accent: Accent::Blue,
            width: 720,
            height: 500,
            max_results: 6,
            show_icons: true,
            icons: IconStyle::System,
            show_footer: true,
            animations: true,
            weather_effects: true,
            show_preview: true,
            preview_width: 304,
            preview_side: PreviewSide::Right,
            chart_height: 132,
            show_recents: true,
            close_on_blur: true,
            opacity: 96,
            corner_radius: 16,
            blur: false,
            traffic_lights: true,
            launcher_movable: true,
            launcher_position: LauncherPosition::Top,
            launcher_origin: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Plugins {
    pub applications: bool,
    pub calculator: bool,
    pub units: bool,
    /// Currency conversion. Downloads exchange rates (via `curl`) about twice a day,
    /// so it is off by default.
    pub currency: bool,
    /// Clipboard history (`clip` / `cb` in the launcher, Super+Shift+V). Records everything
    /// you copy (see [`Clipboard`] for what is kept and where), so it is off by default.
    pub clipboard: bool,
    /// Files and folders under `files.roots`.
    pub files: bool,
    /// Lock, sleep, restart, shut down, log out, system settings.
    pub system: bool,
    /// `> command` runs a shell command. Off by default: it runs arbitrary commands.
    pub shell: bool,
    /// `htop` runs a program found on `PATH` in a terminal, without arguments.
    pub commands: bool,
    /// `define word`. Only the word you typed is sent, to dictionaryapi.dev.
    pub dictionary: bool,
    /// `weather city`. Only the place you typed is sent, to Open-Meteo.
    pub weather: bool,
    /// `stock aapl`. Only the ticker you typed is sent, to Yahoo Finance.
    pub stocks: bool,
    /// `nepse nabil`. Only the symbol is sent, to the Fintech Nepal NEPSE API (needs a key).
    pub nepse: bool,
    /// `nba`, `premier league`. Only the league is sent, to ESPN.
    pub sports: bool,
    /// `< name` switches to an open window. Needs a backend for your session (GNOME
    /// extension, Sway, Hyprland or X11 with wmctrl).
    pub windows: bool,
    /// `rdp office` starts a saved NexDesk connection. Reads only the names of NexDesk's
    /// `.rdp` files; NexDesk itself asks for the password.
    pub nexdesk: bool,
    /// `wifi`, `bluetooth`, `display`... open that page of GNOME Settings.
    pub settings_panels: bool,
    /// `nepali date`, `bs 2082-08-27`, `ad 2026-12-13`: Bikram Sambat dates, worked out on
    /// this computer.
    pub nepali_date: bool,
    /// `:fire`, `emoji heart`, `symbol arrow`: emoji and symbols to copy, from a list built in.
    pub emoji: bool,
    /// `;sig`: your saved snippets of text to copy (see [`Snippet`]).
    pub snippets: bool,
    /// `note buy milk`: add and find notes (kept in a file only you can read).
    pub notes: bool,
    /// `pw mail`: copy passwords from the encrypted vault, once it is unlocked.
    pub vault: bool,
}

impl Plugins {
    /// Every provider switch, in declaration order. Adding a field to [`Plugins`] means adding
    /// it here too, so counts such as [`Plugins::enabled_count`] stay correct.
    pub const fn flags(&self) -> [bool; 22] {
        [
            self.applications,
            self.calculator,
            self.units,
            self.currency,
            self.clipboard,
            self.files,
            self.system,
            self.shell,
            self.commands,
            self.dictionary,
            self.weather,
            self.stocks,
            self.nepse,
            self.sports,
            self.windows,
            self.nexdesk,
            self.settings_panels,
            self.nepali_date,
            self.emoji,
            self.snippets,
            self.notes,
            self.vault,
        ]
    }

    /// `(enabled, total)` provider switches, e.g. for an `8/18` badge.
    pub fn enabled_count(&self) -> (usize, usize) {
        let flags = self.flags();

        (flags.iter().filter(|on| **on).count(), flags.len())
    }
}

impl Default for Plugins {
    fn default() -> Self {
        Self {
            applications: true,
            calculator: true,
            units: true,
            currency: false,
            clipboard: false,
            files: true,
            system: true,
            shell: false,
            commands: true,
            dictionary: true,
            weather: true,
            stocks: true,
            nepse: true,
            sports: true,
            windows: true,
            nexdesk: true,
            settings_panels: true,
            nepali_date: true,
            emoji: true,
            snippets: true,
            notes: true,
            vault: true,
        }
    }
}

/// A piece of text you use often, copied from the launcher by typing `;` and its keyword.
///
/// `{date}`, `{time}`, `{datetime}`, `{year}`, `{bs}` (today's Nepali date) and `{clipboard}`
/// are filled in when it is copied.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Snippet {
    pub keyword: String,
    pub text: String,
}

impl Snippet {
    /// Longest keyword.
    pub const KEYWORD_MAX: usize = 24;
    /// Longest text.
    pub const TEXT_MAX: usize = 2000;

    /// Whether `keyword` can be typed after `;`: letters, digits, `-`, `_`, `.`.
    pub fn valid_keyword(keyword: &str) -> bool {
        (1..=Self::KEYWORD_MAX).contains(&keyword.chars().count())
            && keyword
                .chars()
                .all(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | '.'))
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Weather {
    /// Fahrenheit and mph instead of Celsius and km/h.
    pub imperial: bool,
    /// Places suggested when you type `weather` alone (after the ones you looked up lately).
    pub places: Vec<String>,
}

impl Weather {
    /// Most suggested places kept.
    pub const MAX_PLACES: usize = 12;
}

impl Default for Weather {
    fn default() -> Self {
        Self {
            imperial: false,
            places: [
                "Kathmandu",
                "Pokhara",
                "Biratnagar",
                "London",
                "New York",
                "Tokyo",
            ]
            .map(str::to_owned)
            .to_vec(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Files {
    /// Directories to index. `~` is expanded.
    pub roots: Vec<String>,
    pub max_depth: u32,
}

impl Default for Files {
    fn default() -> Self {
        Self {
            roots: vec!["~".to_owned()],
            max_depth: 4,
        }
    }
}

/// `keyword query` opens `url` with the query appended (PowerToys-style web shortcuts).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WebShortcut {
    pub keyword: String,
    pub name: String,
    pub url: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Web {
    pub engine: Engine,
    pub shortcuts: Vec<WebShortcut>,
}

impl Web {
    /// The built-in shortcuts. New settings files start with all of them; the settings page
    /// can add back any that are missing from an older file.
    pub fn suggested_shortcuts() -> Vec<WebShortcut> {
        let shortcut = |keyword: &str, name: &str, url: &str| WebShortcut {
            keyword: keyword.to_owned(),
            name: name.to_owned(),
            url: url.to_owned(),
        };

        vec![
            shortcut("g", "Google", "https://www.google.com/search?q="),
            shortcut(
                "yt",
                "YouTube",
                "https://www.youtube.com/results?search_query=",
            ),
            shortcut("gh", "GitHub", "https://github.com/search?q="),
            shortcut(
                "w",
                "Wikipedia",
                "https://en.wikipedia.org/w/index.php?search=",
            ),
            shortcut(
                "maps",
                "OpenStreetMap",
                "https://www.openstreetmap.org/search?query=",
            ),
            shortcut(
                "so",
                "Stack Overflow",
                "https://stackoverflow.com/search?q=",
            ),
            shortcut("r", "Reddit", "https://www.reddit.com/search/?q="),
            shortcut("npm", "npm", "https://www.npmjs.com/search?q="),
            shortcut("crates", "crates.io", "https://crates.io/search?q="),
            shortcut("docs", "docs.rs", "https://docs.rs/releases/search?query="),
            shortcut("pypi", "PyPI", "https://pypi.org/search/?q="),
            shortcut(
                "mdn",
                "MDN Web Docs",
                "https://developer.mozilla.org/en-US/search?q=",
            ),
            shortcut("imdb", "IMDb", "https://www.imdb.com/find/?q="),
            shortcut("a", "Amazon", "https://www.amazon.com/s?k="),
            shortcut(
                "tr",
                "Google Translate",
                "https://translate.google.com/?sl=auto&tl=en&text=",
            ),
        ]
    }
}

impl Default for Web {
    fn default() -> Self {
        Self {
            engine: Engine::DuckDuckGo,
            shortcuts: Self::suggested_shortcuts(),
        }
    }
}

/// How machines are arranged on the desk: one row of up to four, a 2x2 matrix, or freely on
/// a board (4 columns by 3 rows) like the display arrangement in an operating system.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MatrixMode {
    Row,
    Grid,
    /// Slot `n` is column `n % 4`, row `n / 4` of a 4 x 3 board.
    Free,
}

/// When moving the pointer past a screen edge hands control to the neighbouring machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EasyMouse {
    /// Only the keyboard shortcuts switch machines.
    Disabled,
    /// Crossing an edge switches.
    Enabled,
    /// Crossing an edge switches only while Shift is held.
    RequireShift,
    /// Crossing an edge switches only while Ctrl is held.
    RequireCtrl,
}

/// Which keys jump straight to a machine (`Ctrl+Alt+<key>`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SwitchKeys {
    /// `1` to `4`. The default: nothing else binds these with Ctrl+Alt.
    Digits,
    /// `F1` to `F4`. Linux reserves Ctrl+Alt+F1..F7 for virtual terminals, so the desktop
    /// switches away while you are not controlling another machine.
    FunctionKeys,
}

/// One machine in the layout. `slot` is its place on the desk: `0..=3` left to right in `row`
/// mode, `0..=3` row-major (`0 1 / 2 3`) in `grid` mode, and `0..=11` (`row * 4 + column` of a
/// 4 x 3 board) in `free` mode.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Machine {
    pub name: String,
    pub slot: u8,
    /// `host` or `host:port` to dial. Empty means resolve `name` through the system
    /// resolver. Machines listed without an address still connect when they dial us.
    #[serde(default)]
    pub address: String,
}

/// Letters used with Ctrl+Alt. Physical (QWERTY) key positions, independent of layout.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct MouseBordersHotkeys {
    pub switch_keys: SwitchKeys,
    pub toggle_easy_mouse: String,
    pub lock_machines: String,
    pub reconnect: String,
    pub multi_machine_input: String,
    /// Open the web link on the clipboard on the other machine. Empty switches it off.
    pub open_link: String,
}

impl Default for MouseBordersHotkeys {
    fn default() -> Self {
        Self {
            switch_keys: SwitchKeys::Digits,
            toggle_easy_mouse: "e".to_owned(),
            lock_machines: "l".to_owned(),
            reconnect: "r".to_owned(),
            multi_machine_input: "m".to_owned(),
            open_link: "o".to_owned(),
        }
    }
}

/// Share one keyboard and mouse (and clipboard and files) between up to four Linux machines
/// running Aujar. Off by default: enabling it opens a network listener.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MouseBorders {
    pub enabled: bool,
    /// This machine's name in the layout. Empty means the hostname.
    pub machine_name: String,
    pub port: u16,
    pub matrix: MatrixMode,
    /// Every machine including this one. Identical on all machines, so one file can be
    /// copied around.
    pub machines: Vec<Machine>,
    /// Continue from the last machine back to the first (per row/column).
    pub wrap_mouse: bool,
    pub easy_mouse: EasyMouse,
    /// Ignore edge crossings that start in a screen corner.
    pub block_corners: bool,
    /// Hide the local pointer while another machine is controlled (X11 only).
    pub hide_mouse_at_edge: bool,
    /// On Wayland, use the desktop's input-capture portal to notice the pointer reaching a
    /// screen edge (the only way to switch machines by moving the mouse there). The desktop asks
    /// once per session whether Aujar may do this; turn it off to avoid that question.
    pub edge_portal: bool,
    /// Send relative motion instead of absolute positions: for machines with different
    /// resolutions or several monitors.
    pub move_relatively: bool,
    /// Refuse peers that are not on a subnet of one of this machine's interfaces.
    pub same_subnet_only: bool,
    pub share_clipboard: bool,
    pub transfer_files: bool,
    /// Largest file accepted, in MiB (hard cap 100).
    pub max_file_mb: u32,
    /// Where received files go. Empty means `~/Downloads/Aujar`.
    pub receive_dir: String,
    /// Keep every machine awake while sharing (no screen saver or idle lock).
    pub block_screensaver: bool,
    /// Let a connected machine lock this one (`Ctrl+Alt+L` on any of them).
    pub allow_remote_lock: bool,
    /// Let a connected machine open web links in this machine's browser (`Ctrl+Alt+O`).
    pub open_links: bool,
    /// Screen size override, `WIDTHxHEIGHT`, when it cannot be detected (Wayland).
    pub screen: String,
    /// Keep an audit log of connections, control hand-offs, file transfers and key changes.
    pub audit_log: bool,
    pub hotkeys: MouseBordersHotkeys,
}

impl MouseBorders {
    pub const DEFAULT_PORT: u16 = 15101;
    pub const MAX_FILE_MB: u32 = 100;
}

impl Default for MouseBorders {
    fn default() -> Self {
        Self {
            enabled: false,
            machine_name: String::new(),
            port: Self::DEFAULT_PORT,
            matrix: MatrixMode::Row,
            machines: Vec::new(),
            wrap_mouse: false,
            easy_mouse: EasyMouse::Enabled,
            block_corners: false,
            hide_mouse_at_edge: false,
            edge_portal: true,
            move_relatively: false,
            same_subnet_only: true,
            share_clipboard: true,
            transfer_files: true,
            max_file_mb: Self::MAX_FILE_MB,
            receive_dir: String::new(),
            block_screensaver: true,
            allow_remote_lock: true,
            open_links: true,
            screen: String::new(),
            audit_log: true,
            hotkeys: MouseBordersHotkeys::default(),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub appearance: Appearance,
    pub color_picker: ColorPicker,
    pub plugins: Plugins,
    pub files: Files,
    pub web: Web,
    pub weather: Weather,
    pub mouse_borders: MouseBorders,
    pub awake: Awake,
    pub text_extractor: TextExtractor,
    pub snip: Snip,
    pub clipboard: Clipboard,
    pub patro: Patro,
    pub vault: Vault,
    pub notes: Notes,
    /// Saved text for `;keyword` in the launcher (kept last: TOML writes tables after values).
    pub snippets: Vec<Snippet>,
}

/// The encrypted vault (passwords and private notes).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Vault {
    /// Lock it after this many minutes without use.
    pub lock_minutes: u32,
    /// Take a copied password off the clipboard after this many seconds.
    pub clear_seconds: u32,
    /// The launcher asks for the master password before it shows or copies a secret, once each
    /// time it is opened, even while the vault is unlocked.
    pub ask_in_launcher: bool,
    /// Ask haveibeenpwned.com whether the passwords are in known leaks. It gets the first five of
    /// the forty digits of each one's hash.
    pub check_leaks: bool,
}

impl Vault {
    pub const LOCK_RANGE: std::ops::RangeInclusive<u32> = 1..=240;
    pub const CLEAR_RANGE: std::ops::RangeInclusive<u32> = 10..=300;
}

impl Default for Vault {
    fn default() -> Self {
        Self {
            lock_minutes: 5,
            clear_seconds: 30,
            ask_in_launcher: true,
            check_leaks: false,
        }
    }
}

/// What the Notes & Vault window opens on.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NotesStart {
    #[default]
    Home,
    AllItems,
}

/// How its folders are shown.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NotesView {
    #[default]
    Folders,
    List,
    Cards,
}

/// The order of notes; pinned ones come first in each.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NotesOrder {
    #[default]
    Edited,
    Created,
    Title,
}

/// How wide the page of a new document is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NotesWidth {
    #[default]
    Standard,
    Wide,
    Full,
}

/// What happens to a sum with an `=` behind it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MathResults {
    /// The answer is shown, and Enter or Space writes it into the note.
    Insert,
    /// It is shown, and only Tab or Enter writes it.
    #[default]
    Suggest,
    Off,
}

impl MathResults {
    pub const ALL: [Self; 3] = [Self::Insert, Self::Suggest, Self::Off];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Insert => "Insert Results",
            Self::Suggest => "Suggest Results",
            Self::Off => "Off",
        }
    }
}

/// The Notes & Vault window: how it is when it opens.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Notes {
    pub start: NotesStart,
    pub view: NotesView,
    pub order: NotesOrder,
    /// Light or dark; none is as the rest of Aujar.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub theme: Option<Theme>,
    pub sidebar: bool,
    /// Ctrl+N starts a document, not a Markdown note.
    pub new_document: bool,
    pub width: NotesWidth,
    /// Keep the line being written in the middle.
    pub typewriter: bool,
    /// Only the paragraph written in is bright.
    pub paragraph: bool,
    /// What links to a note stands under it.
    pub references: bool,
    /// What a sum in a note is answered with.
    pub math: MathResults,
    /// The most digits after the point in an answer.
    pub math_places: u8,
    /// `12,50,000` rather than `1,250,000`.
    pub math_lakh: bool,
    /// What it is used for, which says what templates are offered: `students`, `stories` (see `aujar_vault::notes::kits`).
    pub kits: Vec<String>,
    /// Keys that open a small window for a new note: bound by the daemon on Windows and macOS,
    /// by `aujar notes shortcut-install` on GNOME.
    pub shortcut: String,
    /// How boards are drawn on (kept last: TOML writes tables after values).
    pub board: NotesBoard,
}

/// How one draws on the boards of Notes & Vault.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[expect(clippy::struct_excessive_bools, reason = "each is a switch of its own")]
pub struct NotesBoard {
    /// A box picks also what is only partly in it.
    pub overlap: bool,
    /// The wheel makes things larger; without, it moves the board, as two fingers do.
    pub mouse: bool,
    /// What is moved snaps in line with other things.
    pub snap: bool,
    pub grid: bool,
    /// Arrows hold on to the shapes they point at, and to the middles of their sides.
    pub binding: bool,
    pub midpoints: bool,
    /// What the tool does is written under the tools.
    pub hints: bool,
    /// The size and place of what is picked.
    pub numbers: bool,
}

impl Default for NotesBoard {
    fn default() -> Self {
        Self {
            overlap: false,
            mouse: false,
            snap: false,
            grid: false,
            binding: true,
            midpoints: true,
            hints: false,
            numbers: false,
        }
    }
}

impl Notes {
    pub const MATH_PLACES: std::ops::RangeInclusive<u32> = 0..=8;
}

impl Default for Notes {
    fn default() -> Self {
        Self {
            start: NotesStart::default(),
            view: NotesView::default(),
            order: NotesOrder::default(),
            theme: None,
            sidebar: true,
            new_document: false,
            width: NotesWidth::default(),
            typewriter: false,
            paragraph: false,
            references: true,
            math: MathResults::default(),
            math_places: 2,
            math_lakh: false,
            kits: Vec::new(),
            shortcut: if cfg!(target_os = "macos") {
                // Cmd+Shift+N is a new folder in Finder, and a private window in browsers.
                "CTRL+ALT+N".into()
            } else {
                "SUPER+SHIFT+N".into()
            },
            board: NotesBoard::default(),
        }
    }
}

/// What the Nepali date in the top bar says.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PatroLabel {
    /// `२७ मंसिर`.
    #[default]
    DayMonth,
    /// `२७ मंसिर · चतुर्थी`.
    DayMonthTithi,
    /// `२७ मंसिर २०८३, आइतबार`.
    Full,
}

impl PatroLabel {
    pub const ALL: [PatroLabel; 3] = [
        PatroLabel::DayMonth,
        PatroLabel::DayMonthTithi,
        PatroLabel::Full,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            PatroLabel::DayMonth => "Day and month",
            PatroLabel::DayMonthTithi => "With tithi",
            PatroLabel::Full => "Full date",
        }
    }
}

/// The Nepali calendar (patro): the launcher's date answers, the top-bar date and calendar,
/// and your notes on its days.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Patro {
    /// Festivals, public holidays and tithis from Hamro Patro (only the BS year and month
    /// are sent; each month is kept for a week). Off: dates only, nothing is asked online.
    pub festivals: bool,
    /// The tithi under each day.
    pub show_tithi: bool,
    /// The first festival of a day in its cell (all are listed under the month anyway).
    pub show_events: bool,
    /// Your events and notes on the calendar.
    pub show_notes: bool,
    /// What the top bar's date says.
    pub top_bar: PatroLabel,
}

impl Default for Patro {
    fn default() -> Self {
        Self {
            festivals: true,
            show_tithi: true,
            show_events: true,
            show_notes: true,
            top_bar: PatroLabel::DayMonth,
        }
    }
}

/// Clipboard history (switched on with `plugins.clipboard`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Clipboard {
    /// Keep the history after logging out, in `~/.local/share/aujar/clipboard` (owner-only).
    /// Off: memory only, gone when the UI stops.
    pub remember: bool,
    /// Entries kept, newest first; pinned entries come on top of these.
    pub max_entries: u32,
    /// Pictures kept among them (each can be up to 12 MB).
    pub max_images: u32,
    /// Forget entries older than this many days (pinned ones stay). 0 keeps them until
    /// `max_entries` pushes them out.
    pub keep_days: u32,
    /// Copies made in these applications are never recorded (desktop ids or names, matched
    /// without regard to case, e.g. `org.keepassxc.KeePassXC`). Password managers that mark
    /// their copies as secret are skipped anyway.
    pub excluded_apps: Vec<String>,
    /// Keys that open the clipboard history: bound by the daemon on Windows and macOS, by
    /// `aujar clipboard shortcut-install` on GNOME.
    pub shortcut: String,
    /// The answer to "Allow Clipboard History?", asked the first time the clipboard view
    /// opens. Unset until then; nothing is recorded unless it is `true`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub allowed: Option<bool>,
}

impl Clipboard {
    pub const MAX_ENTRIES_RANGE: std::ops::RangeInclusive<u32> = 10..=2000;
    pub const MAX_IMAGES_RANGE: std::ops::RangeInclusive<u32> = 0..=200;
    pub const KEEP_DAYS_MAX: u32 = 3650;

    /// Whether copies may be recorded: only once the user has allowed it.
    pub fn allowed(&self) -> bool {
        self.allowed == Some(true)
    }

    /// Whether a copy made in `app` (a desktop id such as `org.keepassxc.KeePassXC.desktop`, or
    /// a name) must not be recorded.
    pub fn excludes(&self, app: &str) -> bool {
        let app = app.trim().trim_end_matches(".desktop").to_lowercase();

        !app.is_empty()
            && self.excluded_apps.iter().any(|excluded| {
                let excluded = excluded.trim().trim_end_matches(".desktop").to_lowercase();

                !excluded.is_empty() && (app == excluded || app.ends_with(&format!(".{excluded}")))
            })
    }
}

impl Default for Clipboard {
    fn default() -> Self {
        Self {
            remember: true,
            max_entries: 200,
            max_images: 30,
            keep_days: 30,
            excluded_apps: [
                "org.keepassxc.KeePassXC",
                "com.bitwarden.desktop",
                "bitwarden",
                "1password",
                "me.proton.Pass",
                "org.gnome.seahorse.Application",
                "org.gnome.World.Secrets",
            ]
            .map(str::to_owned)
            .to_vec(),
            // macOS: Cmd+Shift+V is Paste and Match Style in most apps.
            shortcut: if cfg!(target_os = "macos") {
                "CTRL+SHIFT+V"
            } else {
                "SUPER+SHIFT+V"
            }
            .to_owned(),
            allowed: None,
        }
    }
}

/// Aujar Snip: Aujar's own snipping overlay.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Snip {
    /// Keys for `aujar snip shortcut-install`.
    pub shortcut: String,
    /// Which selection opens for Snip and Text Extractor: `auto` (the desktop's own on GNOME,
    /// Aujar's overlay elsewhere), `aujar` (Aujar's overlay), or `desktop` (the desktop's own
    /// screenshot selection, Linux only). See [`Snip::uses_overlay`].
    pub overlay: String,
    /// Where Ctrl+S saves. Empty means `~/Pictures/Screenshots`.
    pub folder: String,
    /// `aujar text` uses the overlay (when the UI runs) instead of the desktop's area selection.
    pub text_extractor: bool,
    /// How Auto-Redact covers what it finds: `solid` (the pixels are gone) or `pixelate`.
    pub redact_style: String,
    /// Add who took a snip and on which machine to the PNG's metadata (for tracing leaks).
    /// Off by default: shared pictures would otherwise carry your user and computer names.
    pub audit_metadata: bool,
    /// A visible footer on every saved or copied snip, such as `CONFIDENTIAL · {user}@{machine}
    /// · {time}`. Empty: no footer. See [`Snip::WATERMARK_MAX`].
    pub watermark: String,
    /// Clear what a snip put on the clipboard after this many minutes, if it is still there.
    /// 0 keeps it.
    pub clear_clipboard_minutes: u32,
    /// The key that opens the Screen Ruler (PowerToys uses Win+Ctrl+Shift+M too).
    pub ruler_shortcut: String,
}

impl Default for Snip {
    fn default() -> Self {
        Self {
            // Windows keeps Win+Shift+S for its own Snipping Tool; macOS uses Cmd+Shift+S for
            // Save As.
            shortcut: if cfg!(windows) {
                "SUPER+SHIFT+X"
            } else if cfg!(target_os = "macos") {
                "CTRL+SHIFT+S"
            } else {
                "SUPER+SHIFT+S"
            }
            .to_owned(),
            overlay: "auto".to_owned(),
            folder: String::new(),
            text_extractor: true,
            redact_style: "solid".to_owned(),
            audit_metadata: false,
            watermark: String::new(),
            clear_clipboard_minutes: 0,
            ruler_shortcut: if cfg!(target_os = "macos") {
                "CTRL+SHIFT+M"
            } else {
                "CTRL+SHIFT+SUPER+M"
            }
            .to_owned(),
        }
    }
}

impl Snip {
    /// The longest watermark template, in characters.
    pub const WATERMARK_MAX: usize = 120;

    /// Whether Snip opens Aujar's overlay rather than the desktop's own screenshot selection.
    ///
    /// GNOME paints black behind see-through full-screen windows, so Aujar's overlay must freeze
    /// the screen first there, while GNOME's own selection shows its tools at once; `auto`
    /// therefore picks the desktop's selection on GNOME. Only Linux desktops have a selection
    /// to borrow, so Windows and macOS always use the overlay.
    pub fn uses_overlay(&self) -> bool {
        let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();

        overlay_for(&self.overlay, cfg!(target_os = "linux"), &desktop)
    }
}

/// [`Snip::uses_overlay`] for a given `overlay` setting, platform and `XDG_CURRENT_DESKTOP`.
fn overlay_for(setting: &str, linux: bool, current_desktop: &str) -> bool {
    if !linux {
        return true;
    }

    match setting.trim().to_ascii_lowercase().as_str() {
        "desktop" => false,
        "aujar" => true,
        // `auto` and anything unknown.
        _ => !current_desktop
            .split(':')
            .any(|desktop| desktop.eq_ignore_ascii_case("GNOME")),
    }
}

/// Text Extractor: select part of the screen and copy the text in it (OCR with Tesseract).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TextExtractor {
    /// Languages to recognise: `["auto"]` (English and Nepali together, whichever are
    /// installed) or Tesseract codes such as `["eng", "nep"]`, each installed (`tesseract
    /// --list-langs`). More languages are slower and can confuse similar scripts.
    pub languages: Vec<String>,
    /// 2 once `languages` moved from the old default `["eng"]` to `["auto"]`; files written
    /// before have none (0), so they move once and a later choice of English alone stays.
    #[serde(default)]
    pub languages_version: u32,
    /// Join the recognised text into one line.
    pub single_line: bool,
    /// How the area is selected: `auto`, `portal`, `grim` (with slurp), `maim` or `scrot`.
    pub backend: String,
    /// Which engine reads the text: `auto` (Windows OCR / Apple Vision when they read the
    /// language, else Tesseract), `native` or `tesseract`.
    pub engine: String,
    /// Keys for `aujar text shortcut-install`.
    pub shortcut: String,
}

impl Default for TextExtractor {
    fn default() -> Self {
        Self {
            languages: vec![TextExtractor::AUTO.to_owned()],
            languages_version: TextExtractor::LANGUAGES_VERSION,
            single_line: false,
            backend: "auto".to_owned(),
            engine: "auto".to_owned(),
            // macOS: Cmd+Shift+T reopens a closed tab in browsers.
            shortcut: if cfg!(target_os = "macos") {
                "CTRL+SHIFT+T"
            } else {
                "SUPER+SHIFT+T"
            }
            .to_owned(),
        }
    }
}

impl TextExtractor {
    /// English and Nepali together, whichever are installed.
    pub const AUTO: &str = "auto";
    const LANGUAGES_VERSION: u32 = 2;

    /// Move the old default (English only) to `auto`, once.
    fn upgrade_languages(&mut self) {
        if self.languages_version < Self::LANGUAGES_VERSION {
            if self.languages.is_empty() || self.languages == ["eng"] {
                self.languages = vec![Self::AUTO.to_owned()];
            }

            self.languages_version = Self::LANGUAGES_VERSION;
        }
    }
}

/// Awake: keeping the computer from sleeping while you are away from the keyboard.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Awake {
    /// Also keep the screen on and the session from locking (otherwise only sleep is stopped).
    pub keep_screen_on: bool,
    /// Keep the computer awake by itself while one of these applications is open: a program
    /// name (`vlc`, `zoom`), or a desktop or Flatpak id (`org.videolan.VLC`). Matched without
    /// regard to case against your own running programs.
    pub apps: Vec<String>,
}

/// Preferences for the screen color picker and its editor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ColorPicker {
    pub enabled: bool,
    pub shortcut: String,
    pub activation_behavior: ColorPickerActivation,
    pub default_format: String,
    pub show_color_name: bool,
    pub formats: Vec<ColorFormat>,
}

impl Default for ColorPicker {
    fn default() -> Self {
        Self {
            enabled: true,
            // macOS: Cmd+Shift+C belongs to apps (browsers' element picker, Terminal).
            shortcut: if cfg!(target_os = "macos") {
                "CTRL+SHIFT+C"
            } else {
                "SUPER+SHIFT+C"
            }
            .into(),
            activation_behavior: ColorPickerActivation::OpenEditor,
            default_format: "HEX".into(),
            show_color_name: true,
            formats: vec![
                ColorFormat {
                    name: "HEX".into(),
                    pattern: "%ReX%GrX%BlX".into(),
                    enabled: true,
                },
                ColorFormat {
                    name: "RGB".into(),
                    pattern: "rgb(%Re, %Gr, %Bl)".into(),
                    enabled: true,
                },
                ColorFormat {
                    name: "HSL".into(),
                    pattern: "hsl(%Hu, %Sl%, %Ll%)".into(),
                    enabled: true,
                },
                ColorFormat {
                    name: "HSV".into(),
                    pattern: "hsv(%Hu, %Sb%, %Va%)".into(),
                    enabled: true,
                },
                ColorFormat {
                    name: "CMYK".into(),
                    pattern: "cmyk(%Cy%, %Ma%, %Ye%, %Bk%)".into(),
                    enabled: true,
                },
                ColorFormat {
                    name: "HSB".into(),
                    pattern: "hsb(%Hu, %Sb%, %Br%)".into(),
                    enabled: true,
                },
                ColorFormat {
                    name: "HSI".into(),
                    pattern: "hsi(%Hu, %Si%, %In%)".into(),
                    enabled: true,
                },
                ColorFormat {
                    name: "HWB".into(),
                    pattern: "hwb(%Hu, %Wh%, %Bn%)".into(),
                    enabled: true,
                },
                ColorFormat {
                    name: "NCol".into(),
                    pattern: "%Hn, %Wh%, %Bn%".into(),
                    enabled: true,
                },
                ColorFormat {
                    name: "CIEXYZ".into(),
                    pattern: "XYZ(%Xv, %Yv, %Zv)".into(),
                    enabled: true,
                },
                ColorFormat {
                    name: "CIELAB".into(),
                    pattern: "CIELab(%Lc, %Ca, %Cb)".into(),
                    enabled: true,
                },
                ColorFormat {
                    name: "OKLCH".into(),
                    pattern: "oklch(%Lo% %Co %Ho)".into(),
                    enabled: true,
                },
                ColorFormat {
                    name: "VEC4".into(),
                    pattern: "(%Ref, %Grf, %Blf, 1f)".into(),
                    enabled: true,
                },
                ColorFormat {
                    name: "Decimal".into(),
                    pattern: "%Dv".into(),
                    enabled: true,
                },
                ColorFormat {
                    name: "HEX Int".into(),
                    pattern: "0xFF%ReX%GrX%BlX".into(),
                    enabled: true,
                },
            ],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ColorPickerActivation {
    OpenEditor,
    PickColorFirst,
}

impl ColorPickerActivation {
    pub const ALL: [Self; 2] = [Self::OpenEditor, Self::PickColorFirst];
    pub const fn label(self) -> &'static str {
        match self {
            Self::OpenEditor => "Open editor",
            Self::PickColorFirst => "Pick a color first",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ColorFormat {
    pub name: String,
    pub pattern: String,
    pub enabled: bool,
}

impl Default for ColorFormat {
    fn default() -> Self {
        Self {
            name: String::new(),
            pattern: "%ReX%GrX%BlX".into(),
            enabled: true,
        }
    }
}

impl Settings {
    /// The settings file: `$XDG_CONFIG_HOME/aujar/settings.toml` on Linux (else
    /// `~/.config/aujar/settings.toml`), `~/Library/Application Support/Aujar/settings.toml`
    /// on macOS, `%APPDATA%\Aujar\settings.toml` on Windows.
    pub fn path() -> PathBuf {
        crate::platform::config_dir().join("settings.toml")
    }

    /// Parse a settings file. A missing file gives the defaults.
    pub fn load_from(path: &Path) -> anyhow::Result<Self> {
        let loaded: anyhow::Result<Self> = match fs::read_to_string(path) {
            Ok(content) => Ok(toml::from_str(&content)?),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(error.into()),
        };

        loaded.map(Self::sanitized)
    }

    /// Never fails: a broken file falls back to the defaults.
    pub fn load_or_default() -> Self {
        Self::load_from(&Self::path()).unwrap_or_default()
    }

    pub fn save(&self) -> anyhow::Result<()> {
        let path = Self::path();

        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }

        // Write-then-rename so a crash never leaves a half-written file.
        let temp = path.with_extension("toml.tmp");
        fs::write(&temp, toml::to_string_pretty(self)?)?;
        fs::rename(&temp, &path)?;

        Ok(())
    }

    /// Clamp values into ranges the UI can render.
    pub fn sanitized(mut self) -> Self {
        self.text_extractor.upgrade_languages();

        let clamp = |value: u32, range: std::ops::RangeInclusive<u32>| {
            value.clamp(*range.start(), *range.end())
        };

        self.appearance.width = clamp(self.appearance.width, Appearance::WIDTH_RANGE);
        self.appearance.height = clamp(self.appearance.height, Appearance::HEIGHT_RANGE);
        self.appearance.preview_width = clamp(
            self.appearance.preview_width,
            Appearance::PREVIEW_WIDTH_RANGE,
        );
        self.appearance.chart_height =
            clamp(self.appearance.chart_height, Appearance::CHART_HEIGHT_RANGE);
        self.appearance.max_results =
            clamp(self.appearance.max_results, Appearance::MAX_RESULTS_RANGE);
        self.appearance.opacity = clamp(self.appearance.opacity, Appearance::OPACITY_RANGE);
        self.appearance.corner_radius = clamp(
            self.appearance.corner_radius,
            Appearance::CORNER_RADIUS_RANGE,
        );
        self.files.max_depth = self.files.max_depth.clamp(1, 8);
        self.notes.math_places = clamp(u32::from(self.notes.math_places), Notes::MATH_PLACES) as u8;
        self.vault.lock_minutes = clamp(self.vault.lock_minutes, Vault::LOCK_RANGE);
        self.vault.clear_seconds = clamp(self.vault.clear_seconds, Vault::CLEAR_RANGE);
        self.weather.places.retain(|place| {
            let place = place.trim();

            !place.is_empty() && place.chars().count() <= 100 && !place.contains(['\n', '\r'])
        });
        self.weather.places.truncate(Weather::MAX_PLACES);
        self.snip.clear_clipboard_minutes = self.snip.clear_clipboard_minutes.min(240);
        self.clipboard.max_entries =
            clamp(self.clipboard.max_entries, Clipboard::MAX_ENTRIES_RANGE);
        self.clipboard.max_images = clamp(self.clipboard.max_images, Clipboard::MAX_IMAGES_RANGE);
        self.clipboard.keep_days = self.clipboard.keep_days.min(Clipboard::KEEP_DAYS_MAX);
        self.clipboard
            .excluded_apps
            .retain(|app| !app.trim().is_empty() && app.len() <= 200);
        // One line of text: the footer has room for nothing else.
        self.snip.watermark = self
            .snip
            .watermark
            .chars()
            .filter(|c| !c.is_control())
            .take(Snip::WATERMARK_MAX)
            .collect::<String>()
            .trim()
            .to_owned();
        // Migrate the original default before the shortcut was switched to Super+Shift+C
        // (on macOS Ctrl+Shift+C is the default).
        if !cfg!(target_os = "macos")
            && self
                .color_picker
                .shortcut
                .eq_ignore_ascii_case("CTRL+SHIFT+C")
        {
            self.color_picker.shortcut = "SUPER+SHIFT+C".into();
        }

        self.color_picker.formats.truncate(24);
        self.color_picker.formats.retain(|format| {
            !format.name.trim().is_empty()
                && format.name.len() <= 24
                && !format.pattern.trim().is_empty()
                && format.pattern.len() <= 120
        });
        if self.color_picker.formats.is_empty() {
            self.color_picker.formats = ColorPicker::default().formats;
        }
        if !self
            .color_picker
            .formats
            .iter()
            .any(|format| format.enabled)
        {
            self.color_picker.formats[0].enabled = true;
        }
        if !self.color_picker.formats.iter().any(|format| {
            format.enabled
                && format
                    .name
                    .eq_ignore_ascii_case(&self.color_picker.default_format)
        }) {
            self.color_picker.default_format = self
                .color_picker
                .formats
                .iter()
                .find(|format| format.enabled)
                .map(|format| format.name.clone())
                .unwrap_or_else(|| self.color_picker.formats[0].name.clone());
        }

        let mb = &mut self.mouse_borders;
        if mb.port == 0 {
            mb.port = MouseBorders::DEFAULT_PORT;
        }
        mb.max_file_mb = mb.max_file_mb.clamp(1, MouseBorders::MAX_FILE_MB);
        self
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn text_extractor_moves_to_auto_languages_once() {
        let old: Settings = toml::from_str("[text_extractor]\nlanguages = [\"eng\"]\n")
            .unwrap_or_else(|error| panic!("{error}"));
        let old = old.sanitized();

        assert_eq!(old.text_extractor.languages, ["auto"]);

        // English chosen again afterwards stays English.
        let mut chosen = old.clone();
        chosen.text_extractor.languages = vec!["eng".to_owned()];
        let written = toml::to_string(&chosen).unwrap_or_else(|error| panic!("{error}"));
        let read: Settings = toml::from_str(&written).unwrap_or_else(|error| panic!("{error}"));

        assert_eq!(read.sanitized().text_extractor.languages, ["eng"]);

        // Other choices are left alone.
        let hindi: Settings = toml::from_str("[text_extractor]\nlanguages = [\"hin\"]\n")
            .unwrap_or_else(|error| panic!("{error}"));

        assert_eq!(hindi.sanitized().text_extractor.languages, ["hin"]);
        assert_eq!(Settings::default().text_extractor.languages, ["auto"]);
    }

    #[test]
    fn the_notes_window_keeps_what_was_chosen() {
        let mut settings = Settings::default();

        assert!(
            !toml::to_string(&settings)
                .unwrap()
                .contains("[notes]\ntheme")
        );

        settings.notes.theme = Some(Theme::Light);
        settings.notes.order = NotesOrder::Title;

        let written = toml::to_string_pretty(&settings).unwrap();
        let read: Settings = toml::from_str(&written).unwrap();

        assert_eq!(read.notes, settings.notes);
        // A file from before there were any.
        assert_eq!(
            toml::from_str::<Settings>("").unwrap().notes,
            Notes::default()
        );
    }

    #[test]
    fn plugin_count_follows_the_switches() {
        let mut plugins = Plugins::default();
        let (on, total) = plugins.enabled_count();

        assert_eq!(total, 22);
        // currency, clipboard and shell are off by default.
        assert_eq!(on, total - 3);

        plugins.shell = true;
        assert_eq!(plugins.enabled_count().0, on + 1);
    }

    #[test]
    fn clipboard_exclusions_match_ids_and_names() {
        let clipboard = Clipboard::default();

        assert!(clipboard.remember);
        assert!(clipboard.excludes("org.keepassxc.KeePassXC.desktop"));
        assert!(clipboard.excludes("ORG.KEEPASSXC.KEEPASSXC"));
        assert!(clipboard.excludes("com.bitwarden.desktop"));
        assert!(!clipboard.excludes("org.gnome.TextEditor.desktop"));
        assert!(!clipboard.excludes(""));
        // A name matches the last part of an id, not any substring.
        assert!(clipboard.excludes("flatpak.1password"));
        assert!(!clipboard.excludes("not1password"));
    }

    #[test]
    fn clipboard_history_waits_to_be_allowed() {
        let unasked: Clipboard = toml::from_str("remember = true").unwrap();

        assert_eq!(unasked.allowed, None);
        assert!(!unasked.allowed());
        // Not written until the user has answered.
        assert!(!toml::to_string(&unasked).unwrap().contains("allowed"));

        let declined: Clipboard = toml::from_str("allowed = false").unwrap();

        assert!(!declined.allowed());

        let allowed: Clipboard = toml::from_str("allowed = true").unwrap();

        assert!(allowed.allowed());
        assert!(
            toml::to_string(&allowed)
                .unwrap()
                .contains("allowed = true")
        );
    }

    #[test]
    fn clipboard_limits_are_clamped() {
        let mut settings = Settings::default();

        settings.clipboard.max_entries = 1;
        settings.clipboard.max_images = 9999;
        settings.clipboard.keep_days = 99_999;
        settings.clipboard.excluded_apps = vec![String::new(), "app".into()];

        let settings = settings.sanitized();

        assert_eq!(settings.clipboard.max_entries, 10);
        assert_eq!(settings.clipboard.max_images, 200);
        assert_eq!(settings.clipboard.keep_days, Clipboard::KEEP_DAYS_MAX);
        assert_eq!(settings.clipboard.excluded_apps, ["app"]);
    }

    #[test]
    fn snip_uses_the_desktops_selection_on_gnome_by_default() {
        assert!(!overlay_for("auto", true, "ubuntu:GNOME"));
        assert!(!overlay_for("auto", true, "GNOME"));
        assert!(overlay_for("auto", true, "KDE"));
        assert!(overlay_for("auto", true, "sway"));
        assert!(overlay_for("aujar", true, "GNOME"));
        assert!(!overlay_for("desktop", true, "KDE"));
        // Windows and macOS have no desktop selection to borrow.
        assert!(overlay_for("desktop", false, ""));
        assert_eq!(Snip::default().overlay, "auto");
    }

    use super::*;

    #[test]
    fn an_older_color_picker_section_keeps_its_formats() {
        let settings: Settings = toml::from_str(
            r##"
            [color_picker]
            default_format = "HEX"

            [[color_picker.formats]]
            name = "HEX"
            pattern = "{hex}"
            enabled = true
            "##,
        )
        .unwrap();
        let settings = settings.sanitized();

        assert_eq!(settings.color_picker.formats.len(), 1);
        assert_eq!(settings.color_picker.formats[0].pattern, "{hex}");
    }

    #[test]
    fn empty_file_gives_defaults() {
        let settings: Settings = toml::from_str("").unwrap();

        assert_eq!(settings, Settings::default());
    }

    #[test]
    fn partial_file_keeps_other_defaults() {
        let settings: Settings = toml::from_str("[plugins]\nshell = true\n").unwrap();

        assert!(settings.plugins.shell);
        assert!(settings.plugins.files);
        assert_eq!(settings.appearance, Appearance::default());
    }

    #[test]
    fn round_trips_through_toml() {
        let mut settings = Settings::default();
        settings.appearance.theme = Theme::Light;
        settings.appearance.accent = Accent::Pink;
        settings.web.engine = Engine::Brave;

        let text = toml::to_string_pretty(&settings).unwrap();

        assert_eq!(toml::from_str::<Settings>(&text).unwrap(), settings);
    }

    #[test]
    fn new_plugins_default_on_and_old_files_still_load() {
        // A settings file written before these options existed.
        let settings: Settings = toml::from_str("[plugins]\nfiles = false\n").unwrap();

        assert!(settings.plugins.dictionary && settings.plugins.windows);
        assert!(!settings.plugins.files);
        assert!(!settings.weather.imperial);
    }

    #[test]
    fn sanitized_clamps() {
        let mut settings = Settings::default();
        settings.appearance.width = 5;
        settings.appearance.height = 5000;
        settings.appearance.preview_width = 1;
        settings.appearance.chart_height = 9000;
        settings.appearance.max_results = 500;

        let settings = settings.sanitized();

        assert_eq!(settings.appearance.width, 480);
        assert_eq!(settings.appearance.height, 900);
        assert_eq!(settings.appearance.preview_width, 220);
        assert_eq!(settings.appearance.chart_height, 460);
        assert_eq!(settings.appearance.max_results, 12);
    }

    #[test]
    fn math_results_are_kept_and_bounded() {
        let settings: Settings =
            toml::from_str("[notes]\nmath = \"insert\"\nmath_places = 40\n").unwrap();
        let settings = settings.sanitized();

        assert_eq!(settings.notes.math, MathResults::Insert);
        assert_eq!(settings.notes.math_places, 8);

        let text = toml::to_string_pretty(&settings).unwrap();

        assert_eq!(toml::from_str::<Settings>(&text).unwrap(), settings);
    }

    #[test]
    fn the_watermark_is_one_bounded_line() {
        let mut settings = Settings::default();
        settings.snip.watermark = "  CONFIDENTIAL\n{user}\t ".to_owned();

        assert_eq!(settings.sanitized().snip.watermark, "CONFIDENTIAL{user}");

        let mut settings = Settings::default();
        settings.snip.watermark = "x".repeat(500);

        assert_eq!(
            settings.sanitized().snip.watermark.chars().count(),
            Snip::WATERMARK_MAX
        );
        assert!(Settings::default().snip.watermark.is_empty());
    }

    #[test]
    fn sanitized_clamps_window_look() {
        let mut settings = Settings::default();
        settings.appearance.opacity = 3;
        settings.appearance.corner_radius = 400;

        let settings = settings.sanitized();

        assert_eq!(settings.appearance.opacity, 60);
        assert_eq!(settings.appearance.corner_radius, 28);
    }

    #[test]
    fn old_appearance_files_get_the_new_window_defaults() {
        let settings: Settings = toml::from_str("[appearance]\nwidth = 600\n").unwrap();

        assert_eq!(settings.appearance.width, 600);
        assert!(settings.appearance.launcher_movable);
        assert!(settings.appearance.traffic_lights);
        assert_eq!(settings.appearance.launcher_position, LauncherPosition::Top);
        assert_eq!(settings.appearance.launcher_origin, None);
    }

    #[test]
    fn launcher_origin_round_trips() {
        let mut settings = Settings::default();
        settings.appearance.launcher_position = LauncherPosition::Remember;
        settings.appearance.launcher_origin = Some((-40, 220));

        let text = toml::to_string_pretty(&settings).unwrap();

        assert_eq!(toml::from_str::<Settings>(&text).unwrap(), settings);
    }

    #[test]
    fn mouse_borders_is_off_and_subnet_restricted_by_default() {
        let settings = Settings::default().mouse_borders;

        assert!(!settings.enabled);
        assert!(settings.same_subnet_only);
        assert_eq!(settings.port, MouseBorders::DEFAULT_PORT);
    }

    #[test]
    fn mouse_borders_parses_a_layout() {
        let text = r#"
            [mouse_borders]
            enabled = true
            matrix = "grid"
            easy_mouse = "require_ctrl"

            [[mouse_borders.machines]]
            name = "desk"
            slot = 0

            [[mouse_borders.machines]]
            name = "laptop"
            slot = 1
            address = "192.168.1.20:15101"
        "#;
        let settings: Settings = toml::from_str(text).unwrap();
        let mb = settings.mouse_borders;

        assert!(mb.enabled);
        assert_eq!(mb.matrix, MatrixMode::Grid);
        assert_eq!(mb.easy_mouse, EasyMouse::RequireCtrl);
        assert_eq!(mb.machines.len(), 2);
        assert_eq!(mb.machines[0].address, "");
        assert_eq!(mb.machines[1].slot, 1);
    }

    #[test]
    fn the_free_board_arrangement_round_trips() {
        let mut settings = Settings::default();
        settings.mouse_borders.matrix = MatrixMode::Free;

        let text = toml::to_string_pretty(&settings).unwrap();

        assert!(text.contains("matrix = \"free\""), "{text}");
        assert_eq!(toml::from_str::<Settings>(&text).unwrap(), settings);
    }

    #[test]
    fn sanitized_bounds_mouse_borders_values() {
        let mut settings = Settings::default();
        settings.mouse_borders.port = 0;
        settings.mouse_borders.max_file_mb = 5000;

        let settings = settings.sanitized();

        assert_eq!(settings.mouse_borders.port, MouseBorders::DEFAULT_PORT);
        assert_eq!(settings.mouse_borders.max_file_mb, 100);
    }
}
