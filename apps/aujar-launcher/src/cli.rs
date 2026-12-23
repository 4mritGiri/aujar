//! The command line: what `aujar` accepts (clap).

use crate::{adb, awake, backup, mouse_borders, nepali_date, nexdesk, shortcut, text, timer};
use aujar_ipc::LauncherCommand;
use clap::{Parser, Subcommand};
use clap_complete::Shell;
use std::path::PathBuf;

#[derive(Debug, Parser)]
#[command(
    name = "aujar",
    version,
    about = "Aujar — Cross-platform productivity toolkit"
)]
pub struct Cli {
    /// Log more to stderr: -v shows Aujar's debug messages, -vv its trace messages.
    /// `RUST_LOG` overrides this; see docs/DEVELOPMENT.md ("Logs and diagnostics").
    #[arg(short, long, global = true, action = clap::ArgAction::Count)]
    pub verbose: u8,

    #[command(subcommand)]
    pub command: Command,
}

#[derive(Debug, Clone, Copy, clap::ValueEnum)]
pub enum LauncherAction {
    Show,
    Hide,
    Toggle,
    /// Show settings in the launcher.
    Settings,
    /// Show the clipboard history in the launcher.
    Clipboard,
}

impl From<LauncherAction> for LauncherCommand {
    fn from(action: LauncherAction) -> Self {
        match action {
            LauncherAction::Show => Self::Show,
            LauncherAction::Hide => Self::Hide,
            LauncherAction::Toggle => Self::Toggle,
            LauncherAction::Settings => Self::Settings,
            LauncherAction::Clipboard => Self::Clipboard,
        }
    }
}

#[derive(Debug, Subcommand)]
pub enum RulerAction {
    /// Register the Screen Ruler shortcut in GNOME Keyboard Shortcuts.
    ShortcutInstall {
        /// Modifier names followed by one key (default: the settings, CTRL+SHIFT+SUPER+M).
        #[arg(long)]
        keys: Option<String>,
    },
}

#[derive(Debug, Subcommand)]
pub enum SnipAction {
    /// Let Aujar take screenshots without asking (GNOME): what "Allow" in GNOME's dialog
    /// stores, which cannot open for the background daemon. Needed for the snip overlay.
    Allow {
        /// Remove the permission again.
        #[arg(long)]
        revoke: bool,
    },

    /// Register the Aujar Snip shortcut in GNOME Keyboard Shortcuts.
    ShortcutInstall {
        /// Modifier names followed by one key (default: the settings, SUPER+SHIFT+S).
        #[arg(long)]
        keys: Option<String>,
    },
}

#[derive(Debug, Subcommand)]
pub enum AutostartAction {
    /// Open Aujar at login.
    Enable,
    /// Stop opening Aujar at login.
    Disable,
}

#[derive(Debug, Subcommand)]
pub enum ClipboardAction {
    /// Show the clipboard history in the launcher.
    Show,

    /// Register the clipboard history shortcut in GNOME Keyboard Shortcuts.
    ShortcutInstall {
        /// Modifier names followed by one key (default: the settings, SUPER+SHIFT+V).
        #[arg(long)]
        keys: Option<String>,
    },
}

#[derive(Debug, Subcommand)]
pub enum NotesAction {
    /// Add a note.
    Add {
        /// The note's text.
        #[arg(required = true)]
        text: Vec<String>,
    },

    /// Print your notes, or those with these words (`#label` for a label).
    List { words: Vec<String> },

    /// Bring in notes from Google Keep: an unpacked Google Takeout folder.
    Import { folder: PathBuf },
}

#[derive(Debug, Subcommand)]
pub enum ExtensionAction {
    /// Copy the extension into your GNOME Shell extensions and enable it.
    Install,

    /// Disable and remove the extension.
    Remove,

    /// Say whether the extension is installed, enabled and answering.
    Status,
}

#[derive(Debug, Subcommand)]
pub enum ShortcutAction {
    /// Add a GNOME custom shortcut that runs `aujar launcher toggle`.
    Install {
        /// Key combination in GNOME accelerator syntax.
        #[arg(long, default_value = shortcut::DEFAULT_KEYS)]
        keys: String,
    },

    /// Remove the Aujar shortcut again.
    Remove,
}

#[derive(Debug, Subcommand)]
pub enum ColorAction {
    /// Start the color picker: the same as the color picker shortcut. Without the Aujar UI
    /// running it falls back to the desktop's own picker and prints the color.
    Pick,

    /// Open the color editor with the color history.
    Editor,

    /// Show a hex color in every supported format.
    Convert {
        /// A hex color such as `#FF8800` or `f80`.
        value: String,
    },

    /// Register the screen picker shortcut in GNOME Keyboard Shortcuts.
    ShortcutInstall {
        /// Modifier names followed by one key, e.g. SUPER+SHIFT+C.
        #[arg(long, default_value = "SUPER+SHIFT+C")]
        keys: String,
    },
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Report the features supported by this operating system and desktop backend.
    Platform,

    /// Check whether the Aujar daemon is reachable.
    Ping,

    /// Display Aujar runtime health information.
    Health,

    /// List available windows.
    Windows,

    /// List the modules registered in the daemon.
    Modules,

    /// Search applications and calculations (what the launcher UI will show).
    Search {
        /// Search text, e.g. `fire` or `2*(3+4)`.
        query: String,

        /// Maximum number of results.
        #[arg(long, default_value_t = 10)]
        limit: usize,
    },

    /// Launch a search result by id (see `aujar search`).
    Run {
        /// Result id, e.g. `apps:firefox.desktop`.
        id: String,
    },

    /// Your notes: opens their window, or adds, lists and imports them here.
    Notes {
        #[command(subcommand)]
        action: Option<NotesAction>,
    },

    /// Open the encrypted vault (passwords and private notes) in the Aujar UI.
    Vault,

    /// Show, hide or toggle the launcher UI. Bind this to a keyboard shortcut.
    Launcher {
        #[arg(value_enum)]
        action: LauncherAction,
    },

    /// Check everything Aujar needs here, fix what it can, and say what is left. Runs by itself
    /// after installing and when Aujar starts; `--auto` is that unattended run.
    Setup {
        /// Unattended: make one-time changes once per version, print only the summary.
        #[arg(long)]
        auto: bool,
    },

    /// Open Aujar when you log in (Windows Run key, macOS LaunchAgent, systemd user units on
    /// Linux), or stop doing so.
    Autostart {
        #[command(subcommand)]
        action: AutostartAction,
    },

    /// Bring a window to the front (Windows and macOS; what the launcher's `< name` results
    /// run). The id comes from the window list.
    #[command(hide = true)]
    FocusWindow { id: String },

    /// Diagnose the daemon, UI connection and global shortcut.
    Doctor {
        /// Also show developer details: which socket this program uses and why, the
        /// environment variables that change Aujar's behaviour, log and settings locations,
        /// and the state of an installed daemon.
        #[arg(long)]
        dev: bool,
    },

    /// Manage the keyboard shortcut that shows the launcher (GNOME).
    Shortcut {
        #[command(subcommand)]
        action: ShortcutAction,
    },

    /// Clipboard history: show it, or install its shortcut (Super+Shift+V).
    Clipboard {
        #[command(subcommand)]
        action: ClipboardAction,
    },

    /// Install Aujar's GNOME Shell extension: window switching, clipboard history on Wayland,
    /// Awake in Quick Settings and the Nepali date in the top bar.
    GnomeExtension {
        #[command(subcommand)]
        action: ExtensionAction,
    },

    /// Aujar Snip: freeze the screen, select an area, then copy it, read its text or save it.
    /// Needs the Aujar UI running. Also `snip shortcut-install`.
    #[command(args_conflicts_with_subcommands = true)]
    Snip {
        #[command(subcommand)]
        action: Option<SnipAction>,
        /// Wait this many seconds first (time to open a menu or hover a tooltip).
        #[arg(long, value_name = "SECONDS", value_parser = clap::value_parser!(u64).range(0..=60))]
        delay: Option<u64>,
    },

    /// Text Extractor: select part of the screen and copy the text in it (OCR). Also
    /// `--file PICTURE`, `text languages` and `text shortcut-install`.
    Text(text::TextArgs),

    /// Color tools.
    Color {
        #[command(subcommand)]
        action: ColorAction,
    },

    /// Resize an image without requiring a running daemon or desktop integration.
    Image {
        #[command(subcommand)]
        action: ImageAction,
    },

    /// Share one keyboard, mouse, clipboard and files between your machines.
    #[command(alias = "mwb")]
    MouseBorders {
        #[command(subcommand)]
        action: mouse_borders::MwbAction,
    },

    /// Back up databases and folders (local or any server over SSH) to this computer, with
    /// optional encryption, retention and cron scheduling.
    Backup {
        #[command(subcommand)]
        action: backup::BackupAction,
    },

    /// Keep the computer from sleeping: on, off, or for a set time.
    #[command(name = "awake")]
    Awake {
        #[command(subcommand)]
        action: awake::AwakeAction,
        /// Print the resulting state as JSON (for scripts and the GNOME extension).
        #[arg(long, global = true)]
        json: bool,
    },

    /// Screen Ruler: freeze the screen and measure distances and boxes in pixels.
    Ruler {
        #[command(subcommand)]
        action: Option<RulerAction>,
        /// Wait this many seconds first (to open a menu or hover a tooltip).
        #[arg(long)]
        delay: Option<u64>,
    },

    /// Countdown timers that end with a notification: start, list, cancel.
    Timer {
        #[command(subcommand)]
        action: timer::TimerAction,
    },

    /// Nepali (Bikram Sambat) dates: today, a month calendar, BS/AD conversion.
    #[command(name = "nepali-date", alias = "bs")]
    NepaliDate {
        #[command(subcommand)]
        action: Option<nepali_date::NepaliDateAction>,
        /// Print JSON (for scripts and the GNOME extension).
        #[arg(long, global = true)]
        json: bool,
    },

    /// Open the NexDesk remote-access manager (RDP, remote control), or check it is installed.
    #[command(name = "nexdesk")]
    NexDesk {
        #[command(subcommand)]
        action: nexdesk::NexDeskAction,
    },

    /// Android wireless debugging: pair a phone with a QR code or pairing code, connect adb.
    #[command(name = "adb", alias = "android")]
    Adb {
        #[command(subcommand)]
        action: adb::AdbAction,
    },

    /// Print daemon events as they happen (debugging and scripting).
    Events,

    /// Print a shell completion script (bash, zsh, fish, elvish, powershell).
    Completions {
        /// Shell to generate completions for.
        shell: Shell,
    },

    /// Run the Aujar daemon.
    Daemon {
        /// Unix socket path used by the daemon.
        #[arg(long)]
        socket: Option<PathBuf>,
    },

    /// Preview or execute a batch rename operation.
    Rename {
        /// Search pattern.
        #[arg(long)]
        pattern: String,

        /// Replacement text.
        #[arg(long)]
        replacement: String,

        /// Interpret the pattern as a regular expression.
        #[arg(long)]
        regex: bool,

        /// Actually execute the rename.
        #[arg(long)]
        apply: bool,

        /// Files or directories to rename.
        #[arg(required = true)]
        paths: Vec<String>,
    },
}

#[derive(Debug, Subcommand)]
pub enum ImageAction {
    /// Resize one image while preserving its aspect ratio.
    Resize {
        /// Source image path.
        input: PathBuf,

        /// Destination image path; its extension selects PNG, JPEG, WebP, etc.
        output: PathBuf,

        /// Maximum output width in pixels.
        #[arg(long)]
        width: Option<u32>,

        /// Maximum output height in pixels.
        #[arg(long)]
        height: Option<u32>,

        /// Never enlarge an image that already fits the requested bounds.
        #[arg(long)]
        shrink_only: bool,
    },
}
