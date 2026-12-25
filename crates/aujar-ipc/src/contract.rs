//! The messages: requests, responses and events, the protocol version, and which
//! capability each request needs.

use aujar_core::{Capability, Health, WindowId};
use serde::{Deserialize, Serialize};

/// The IPC protocol version this build speaks (see `docs/IPC.md`, "Versioning").
///
/// Bump it only for an incompatible change: a renamed or removed variant or field, or a changed
/// meaning. New variants and new `#[serde(default)]` fields are additive and keep the version.
pub const PROTOCOL_VERSION: u16 = 1;

/// The oldest protocol version the daemon still answers. When the protocol is bumped, keep the
/// old version here for at least one release so older clients get answers (in their own
/// version) instead of errors.
pub const MIN_PROTOCOL_VERSION: u16 = 1;

/// Whether this build can talk protocol `version`.
pub fn supports_version(version: u16) -> bool {
    (MIN_PROTOCOL_VERSION..=PROTOCOL_VERSION).contains(&version)
}

/// Explains a version mismatch to a person, with the fix.
pub(crate) fn version_mismatch(theirs: u16, them: &str) -> String {
    let ours = if MIN_PROTOCOL_VERSION == PROTOCOL_VERSION {
        format!("v{PROTOCOL_VERSION}")
    } else {
        format!("v{MIN_PROTOCOL_VERSION} to v{PROTOCOL_VERSION}")
    };

    format!(
        "Aujar IPC protocol mismatch: the {them} uses v{theirs}, this program supports {ours}. \
         Install the same Aujar release for both and restart the daemon ({})",
        crate::client::RESTART_DAEMON
    )
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum Request {
    Ping,
    Health,
    Windows,
    Modules,
    Rename(RenameRequest),
    Search(SearchRequest),
    Execute(ExecuteRequest),
    /// Keep the connection open and receive [`Event`]s pushed by the daemon.
    Subscribe,
    /// Ask every subscribed UI to show, hide or toggle the launcher.
    Launcher(LauncherCommand),
    /// Let the user pick a color on screen; the response arrives once they choose or cancel.
    PickColor,
    /// Daemon diagnostics: connected UIs and global-shortcut state (see `aujar doctor`).
    Status,
    /// Share keyboard, mouse, clipboard and files with other machines.
    MouseBorders(MouseBordersRequest),
    /// Open the NexDesk remote-access manager, or ask whether it is installed.
    NexDesk(NexDeskRequest),
    /// Android wireless debugging: pair a phone (QR code or pairing code) and connect adb.
    /// A QR pairing answers once a phone scanned the code, or the wait ends.
    Adb(AdbRequest),
    /// Keep the computer from sleeping, or ask whether that is on.
    Awake(AwakeRequest),
    /// Let the user select part of the screen and recognise the text in it (Text Extractor).
    /// The response arrives once they choose an area or cancel.
    ExtractText(ExtractTextRequest),
    /// A picture of the whole screen, taken without asking the user to select anything, for
    /// the snipping overlay. The daemon writes it to an owner-only file; the client reads and
    /// deletes it.
    CaptureScreen,
    /// Which protocol versions the daemon speaks (older daemons do not know it
    /// and answer `Error`, which means "v1 only").
    Version,
}

/// Mouse Borders request and response types, shared with the standalone agent.
pub use aujar_mouse_borders::api::{
    MouseBordersPeer, MouseBordersRequest, MouseBordersResponse, MouseBordersStatus,
};

/// Android (adb) request and response types.
pub use aujar_adb::{
    AdbDevice, MdnsService, ServiceKind,
    api::{AdbRequest, AdbResponse, AdbStatus, Paired},
};
/// Awake request and response types.
pub use aujar_awake::{
    AwakeMode, AwakeStatus,
    api::{AwakeRequest, AwakeResponse},
};
/// NexDesk request and response types.
pub use aujar_nexdesk::api::{NexDeskRequest, NexDeskResponse, NexDeskStatus};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LauncherCommand {
    Show,
    Hide,
    Toggle,
    /// Show settings in the launcher (opening the launcher if needed).
    Settings,
    /// The color picker shortcut: pick from the screen, or open the editor first, as set up in
    /// the color picker settings.
    ColorPicker,
    /// Open the color editor with the color history.
    ColorEditor,
    /// Aujar Snip: freeze the screen and let the user select an area to copy, read or save.
    Snip,
    /// Aujar Snip straight to text: the selected area's text is recognised and copied.
    SnipText,
    /// Show the clipboard history in the launcher (opening the launcher if needed).
    Clipboard,
    /// Screen Ruler: freeze the screen and measure it in pixels.
    Ruler,
    /// Open the notes window.
    Notes,
    /// Open the notes window on the vault.
    Vault,
    /// Open a small window for a new note.
    NewNote,
}

/// Messages pushed by the daemon on a subscribed connection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Event {
    Launcher(LauncherCommand),
    /// The daemon is exiting; the stream ends after this event.
    Shutdown,
}

impl Request {
    /// Capability the daemon must grant before serving this request.
    pub fn required_capability(&self) -> Option<Capability> {
        match self {
            Self::Windows => Some(Capability::ReadWindows),
            Self::Rename(_) => Some(Capability::FileSystem),
            Self::Execute(_) => Some(Capability::ExecuteCommand),
            Self::PickColor | Self::ExtractText(_) | Self::CaptureScreen => {
                Some(Capability::ScreenCapture)
            }
            Self::MouseBorders(request) => request.required_capability(),
            Self::NexDesk(request) => request.required_capability(),
            Self::Adb(request) => request.required_capability(),
            Self::Awake(request) => request.required_capability(),
            Self::Ping
            | Self::Health
            | Self::Modules
            | Self::Search(_)
            | Self::Subscribe
            | Self::Status
            | Self::Version
            | Self::Launcher(_) => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StatusResponse {
    /// UIs currently subscribed to events.
    pub subscribers: usize,
    /// Human-readable state of the native global shortcut.
    pub hotkeys: String,
}

/// A picked color in the formats Aujar supports.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ColorResponse {
    pub hex: String,
    pub rgb: String,
    pub hsl: String,
}

/// Launch a previously returned search result by its id.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExecuteRequest {
    pub id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExecuteResponse {
    pub title: String,
    pub pid: Option<u32>,
}

/// The most results one search returns: long listings (a big folder, every application) are
/// asked for in pages up to this many.
pub const MAX_SEARCH_LIMIT: usize = 2000;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchRequest {
    pub query: String,
    /// Maximum results (daemon clamps to 1..=[`MAX_SEARCH_LIMIT`], default 10).
    #[serde(default)]
    pub limit: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RenameRequest {
    pub paths: Vec<String>,
    pub pattern: String,
    pub replacement: String,
    pub regex: bool,
    pub apply: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum Response {
    Pong,
    Health(Health),
    Windows(Vec<WindowId>),
    Modules(ModulesResponse),
    Rename(RenameResponse),
    Search(SearchResponse),
    Executed(ExecuteResponse),
    /// Acknowledges [`Request::Subscribe`]; events follow on the same connection.
    Subscribed,
    Color(ColorResponse),
    Status(StatusResponse),
    MouseBorders(MouseBordersResponse),
    NexDesk(NexDeskResponse),
    Adb(AdbResponse),
    Awake(AwakeResponse),
    /// A launcher command was broadcast to this many subscribers.
    Delivered {
        subscribers: usize,
    },
    Version(VersionResponse),
    Text(ExtractTextResponse),
    /// Answer to [`Request::CaptureScreen`]: an owner-only PNG for the client to read and delete.
    Screen {
        path: String,
        /// The visible windows at that moment, topmost first, in the desktop's logical pixels
        /// (for the overlay's window mode). Empty when the desktop does not say.
        #[serde(default)]
        windows: Vec<ScreenWindow>,
        /// Where each monitor is in the picture and on the desktop. Windows and macOS say;
        /// empty on Linux, where the client matches the picture to its own display list.
        #[serde(default)]
        monitors: Vec<ScreenMonitor>,
    },
    /// The request failed. This variant's shape is frozen across protocol versions, so a client
    /// of any version can read why the daemon refused it.
    Error(String),
}

/// Options for [`Request::ExtractText`]; empty fields use the Text Extractor settings.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExtractTextRequest {
    /// Tesseract language codes (`eng`, `nep`, or `eng+nep`). Empty: the configured ones.
    #[serde(default)]
    pub languages: Vec<String>,
    /// Join the text into one line (also on when the settings say so).
    #[serde(default)]
    pub single_line: bool,
}

/// Answer to [`Request::ExtractText`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExtractTextResponse {
    /// The recognised text; empty when the area held no readable text.
    pub text: String,
    /// The Tesseract languages used.
    pub languages: Vec<String>,
    /// The user closed the selection without choosing an area (not an error).
    #[serde(default)]
    pub cancelled: bool,
}

/// A monitor in a [`Response::Screen`] picture.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScreenMonitor {
    /// Logical bounds on the desktop (the layout the desktop shows).
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    /// Its rectangle in the picture, in physical pixels.
    pub picture_x: u32,
    pub picture_y: u32,
    pub picture_width: u32,
    pub picture_height: u32,
}

/// A window on screen when it was captured ([`Response::Screen`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScreenWindow {
    pub title: String,
    pub app: String,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

/// Answer to [`Request::Version`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VersionResponse {
    /// The newest protocol version the daemon speaks.
    pub protocol: u16,
    /// The oldest protocol version the daemon still answers.
    pub min_protocol: u16,
    /// The daemon's release (`0.1.1`).
    pub daemon: String,
}

impl VersionResponse {
    /// What this build of the daemon answers.
    pub fn current() -> Self {
        Self {
            protocol: PROTOCOL_VERSION,
            min_protocol: MIN_PROTOCOL_VERSION,
            daemon: env!("CARGO_PKG_VERSION").to_owned(),
        }
    }

    /// Whether a client speaking `version` can talk to this daemon.
    pub fn accepts(&self, version: u16) -> bool {
        (self.min_protocol..=self.protocol).contains(&version)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchResponse {
    pub results: Vec<SearchHit>,
}

/// Wire format of a launcher result (kept independent of the launcher crate).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SearchHit {
    pub id: String,
    pub title: String,
    pub subtitle: Option<String>,
    pub kind: String,
    pub score: u32,
    /// Absolute path of an icon image (PNG/SVG), when one was found.
    #[serde(default)]
    pub icon: Option<String>,
    /// Longer text for a preview pane (definitions, forecast, quote details), one item per
    /// line. Additive: older clients ignore it, older daemons omit it.
    #[serde(default)]
    pub detail: Option<String>,
    /// The full weather card of a `weather` result. Additive like `detail`: older clients
    /// ignore it, older daemons omit it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weather: Option<aujar_weather::WeatherCard>,
    /// The full quote card of a `stock` result (stocks, NEPSE). Additive like `detail`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quote: Option<Box<aujar_market::QuoteCard>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModulesResponse {
    pub modules: Vec<ModuleInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModuleInfo {
    pub id: String,
    pub name: String,
    pub version: String,
    pub api_version: u16,
    pub description: String,
    pub capabilities: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RenameResponse {
    pub plan: aujar_rename::RenamePlan,
    pub applied: bool,
}

/// The name of an enum variant (`Search`, `Pong`, ...) without its contents.
///
/// For logging only: requests and responses can hold search text, file names, clipboard data or
/// key material, which must never reach a log.
fn variant_name<T: Serialize>(value: &T) -> String {
    match serde_json::to_value(value) {
        Ok(serde_json::Value::String(name)) => name,
        Ok(serde_json::Value::Object(map)) => {
            map.keys().next().cloned().unwrap_or_else(|| "?".to_owned())
        }
        _ => "?".to_owned(),
    }
}

impl Request {
    /// The kind of request, without its contents (safe to log).
    pub fn kind(&self) -> String {
        variant_name(self)
    }
}

impl Response {
    /// The kind of response, without its contents (safe to log).
    pub fn kind(&self) -> String {
        variant_name(self)
    }
}

// region:    --- Tests

#[cfg(test)]
#[path = "contract_tests.rs"]
mod tests;

// endregion: --- Tests
