//! UI logic that does not need a window: how results are grouped, which actions a result
//! offers, and how the daemon's `detail` text becomes card rows. Kept free of GPUI so it can
//! be unit-tested without a display.

use aujar_ipc::SearchHit;

// ---- Sections ---------------------------------------------------------------------------

/// Declaration order is display order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    Recent,
    RecentFiles,
    Frequent,
    /// Your notes (`note`, `notes`).
    Notes,
    /// Entries of the vault (`pw`): never their secrets.
    Vault,
    Answer,
    /// The emoji and symbol picker (`:fire`).
    Emoji,
    /// Your saved snippets (`;sig`).
    Snippets,
    /// Definitions, weather, quotes, scores, and the placeholders shown while they load.
    Lookup,
    /// Queries to try next (`weather Pokhara`).
    Suggestions,
    TopHit,
    Clipboard,
    Applications,
    Windows,
    Commands,
    Files,
    Web,
}

pub const SECTION_COUNT: usize = 17;

pub fn section_of(kind: &str) -> Section {
    match kind {
        "calculation" => Section::Answer,
        "emoji" => Section::Emoji,
        "snippet" => Section::Snippets,
        "note" => Section::Notes,
        "secret" => Section::Vault,
        "definition" | "weather" | "stock" | "sports" | "loading" | "notice" => Section::Lookup,
        "suggestion" => Section::Suggestions,
        "clip" => Section::Clipboard,
        "application" => Section::Applications,
        "window" => Section::Windows,
        "system" | "command" | "action" | "tool" => Section::Commands,
        "file" | "folder" | "network" => Section::Files,
        _ => Section::Web,
    }
}

pub fn section_title(section: Section) -> &'static str {
    match section {
        Section::Recent => "Recent",
        Section::RecentFiles => "Recent Files",
        Section::Frequent => "Frequently Used",
        Section::Answer => "Answer",
        Section::Emoji => "Emoji & Symbols",
        Section::Snippets => "Snippets",
        Section::Notes => "Notes",
        Section::Vault => "Vault",
        Section::Lookup => "Lookup",
        Section::Suggestions => "Suggestions",
        Section::TopHit => "Top Hit",
        Section::Clipboard => "Clipboard",
        Section::Applications => "Applications",
        Section::Windows => "Windows",
        Section::Commands => "Commands",
        Section::Files => "Files & Folders",
        Section::Web => "Web",
    }
}

/// (label shown at the right of a row, what Enter does) for a result kind.
pub fn kind_meta(kind: &str) -> (&'static str, &'static str) {
    match kind {
        "application" => ("Application", "Open"),
        "calculation" => ("Answer", "Copy"),
        "emoji" => ("Emoji", "Copy"),
        "snippet" => ("Snippet", "Copy"),
        "note" => ("Note", "Open"),
        "secret" => ("Vault", "Open"),
        "clip" => ("Clipboard", "Copy"),
        "file" => ("File", "Open"),
        "folder" => ("Folder", "Open"),
        "network" => ("Server", "Connect"),
        "system" => ("System", "Run"),
        "command" => ("Command", "Run"),
        "action" => ("Aujar", "Open"),
        "definition" => ("Dictionary", "Open entry"),
        "weather" => ("Weather", "Open forecast"),
        "stock" => ("Stocks", "Open quote"),
        "sports" => ("Sports", "Open game"),
        "window" => ("Window", "Switch"),
        "loading" => ("", "Wait"),
        "notice" => ("", "Dismiss"),
        "suggestion" => ("Suggestion", "Show"),
        "tool" => ("Aujar", "Run"),
        _ => ("Web", "Open"),
    }
}

/// What Enter does on a note or vault result, where it is not "Open".
pub fn keep_action(id: &str) -> Option<&'static str> {
    match id.split(':').nth(1)? {
        "new" if id.starts_with("keep:") => Some("Save"),
        "password" | "number" | "user" | "code" | "generate" if id.starts_with("vault:") => {
            Some("Copy")
        }
        "lock" if id.starts_with("vault:") => Some("Lock"),
        "unlock" if id.starts_with("vault:") => Some("Unlock"),
        "reveal" if id.starts_with("vault:") => Some("Show"),
        _ => None,
    }
}

/// Results that end the session or the machine ask for a second Enter.
pub fn is_dangerous(id: &str) -> bool {
    matches!(id, "system:restart" | "system:shutdown" | "system:logout")
}

/// Kinds drawn as a larger card instead of a one-line row.
pub fn is_card(kind: &str) -> bool {
    matches!(
        kind,
        "calculation" | "definition" | "weather" | "stock" | "sports"
    )
}

/// Kinds that cannot be launched; Enter does nothing for them.
pub fn is_inert(kind: &str) -> bool {
    matches!(kind, "loading" | "notice")
}

/// Whether the list still contains a placeholder, i.e. the daemon is fetching something and
/// the UI should ask again shortly.
pub fn has_loading(hits: &[SearchHit]) -> bool {
    hits.iter().any(|hit| hit.kind == "loading")
}

/// The icon (an asset path) that stands for a result kind.
pub fn icon_for_kind(kind: &str, id: &str) -> &'static str {
    match kind {
        "folder" => "icons/folder.svg",
        "network" => "icons/globe.svg",
        "file" => "icons/file.svg",
        "application" => "icons/app.svg",
        "calculation" => "icons/calculator.svg",
        "snippet" => "icons/type.svg",
        "note" => "icons/note.svg",
        "secret" => "icons/lock.svg",
        "system" => "icons/power.svg",
        "command" => "icons/terminal.svg",
        "clip" => "icons/clipboard.svg",
        "action" => "icons/sliders.svg",
        "definition" => "icons/book.svg",
        "weather" => weather_icon(id),
        "stock" => "icons/trend.svg",
        "sports" => "icons/trophy.svg",
        "window" => "icons/window.svg",
        "loading" => "icons/loader.svg",
        "notice" => "icons/alert.svg",
        "suggestion" => suggestion_icon(id),
        "tool" => tool_icon(id),
        _ => "icons/globe.svg",
    }
}

/// The desktop icon theme's names for a result kind, most specific first (Settings ›
/// Appearance › Icons: System). Empty where Aujar's own glyph is the better picture (cards,
/// suggestions) or the result brings its own (applications, files, folders).
pub fn system_icon_names(kind: &str, id: &str) -> &'static [&'static str] {
    match kind {
        "network" => &["network-server", "folder-remote"],
        "command" => &["utilities-terminal", "org.gnome.Terminal", "terminal"],
        "calculation" => &["accessories-calculator", "org.gnome.Calculator"],
        "definition" => &["accessories-dictionary", "org.gnome.Dictionary"],
        "clip" => &["edit-paste", "accessories-clipboard"],
        "window" => &["preferences-system-windows", "window"],
        "system" => match id {
            "system:shutdown" => &["system-shutdown"],
            "system:restart" => &["system-reboot", "system-shutdown"],
            "system:logout" => &["system-log-out"],
            "system:lock" => &["system-lock-screen"],
            "system:suspend" | "system:sleep" => &["system-suspend"],
            _ => &["system-run", "preferences-system"],
        },
        "action" | "tool" => match id.split(':').nth(1).unwrap_or("") {
            "snip" | "ocr" => &["applets-screenshooter", "org.gnome.Screenshot"],
            "pick" => &["color-select", "gcolor3"],
            _ => &["preferences-system", "preferences-desktop"],
        },
        _ => &[],
    }
}

/// Tool ids look like `tool:<tool>:<action>` (`tool:awake:on`, `tool:settings:backup`).
pub fn tool_icon(id: &str) -> &'static str {
    match id.split(':').nth(1).unwrap_or("") {
        "snip" => "icons/crop.svg",
        "ocr" => "icons/scan-text.svg",
        "pick" => "icons/eyedropper.svg",
        "awake" => "icons/timer.svg",
        "timer" => "icons/clock.svg",
        "ruler" => "icons/frame.svg",
        "backup" => "icons/database.svg",
        _ => "icons/settings.svg",
    }
}

/// The settings page a `tool:settings:<page>` result opens.
pub fn tool_settings_page(id: &str) -> Option<&str> {
    id.strip_prefix("tool:settings:")
}

/// Suggestion ids look like `suggest:<icon-key>:<query>`.
pub fn suggestion_icon(id: &str) -> &'static str {
    match id.split(':').nth(1).unwrap_or("") {
        "place" => "icons/map-pin.svg",
        "server" => "icons/globe.svg",
        _ => "icons/search.svg",
    }
}

/// The query a suggestion puts in the search field.
pub fn suggestion_query(id: &str) -> Option<&str> {
    let rest = id.strip_prefix("suggest:")?;

    rest.split_once(':')
        .map(|(_, query)| query)
        .filter(|query| !query.trim().is_empty())
}

/// Weather ids look like `weather:<icon-key>:<place>`.
pub fn weather_icon(id: &str) -> &'static str {
    match id.split(':').nth(1).unwrap_or("") {
        "clear" => "icons/sun.svg",
        "clear-night" => "icons/moon.svg",
        "rain" => "icons/rain.svg",
        "snow" => "icons/snow.svg",
        "storm" => "icons/storm.svg",
        "fog" => "icons/fog.svg",
        _ => "icons/cloud.svg",
    }
}

/// Tile color behind a glyph for kinds that have no application icon, `0xRRGGBB`.
pub fn tile_color(kind: &str, id: &str, accent: u32) -> u32 {
    match kind {
        "folder" => 0xe0a526,
        "network" => 0x2f8fd8,
        "file" => 0x6f7f95,
        "system" => 0xd8434f,
        "command" => 0x3f3f4a,
        "clip" => 0x6b5bd6,
        "action" => accent,
        "definition" => 0xc0392b,
        "weather" => match id.split(':').nth(1).unwrap_or("") {
            "clear" => 0xf0a30a,
            "clear-night" => 0x4a4e9c,
            "rain" | "storm" => 0x3d6fb4,
            "snow" => 0x5aa9d6,
            _ => 0x4f8fd4,
        },
        "stock" => 0x1f9d63,
        "sports" => 0xe5732d,
        "window" => 0x5e5ce6,
        "loading" | "notice" => 0x71717a,
        "tool" => 0x6b5bd6,
        "snippet" => 0x30a46c,
        "note" => 0xd9a514,
        "secret" => 0x4a6fa5,
        _ => 0x2f8fd8,
    }
}

// ---- Look up (Spotlight's Cmd+L) ----------------------------------------------------------

/// The `define <word>` query for whatever the person is looking at: the selected text, else the
/// query, else the selected result's title. `None` when there is no plausible word.
pub fn define_query(candidates: &[&str]) -> Option<String> {
    candidates.iter().find_map(|text| {
        let text = text.trim();
        let lower = text.to_lowercase();

        // Already a dictionary query: keep it.
        if let Some(word) = lower.strip_prefix("define ") {
            return plausible_word(word.trim()).map(|word| format!("define {word}"));
        }

        text.split(|c: char| !(c.is_alphabetic() || c == '-' || c == '\''))
            .find(|word| plausible_word(word).is_some())
            .and_then(plausible_word)
            .map(|word| format!("define {word}"))
    })
}

fn plausible_word(word: &str) -> Option<String> {
    let word = word.trim_matches(|c| c == '-' || c == '\'').to_lowercase();
    let count = word.chars().count();

    ((2..=40).contains(&count)
        && word
            .chars()
            .all(|c| c.is_alphabetic() || c == '-' || c == '\''))
    .then_some(word)
}

// ---- Context menu -------------------------------------------------------------------------

/// What a context-menu entry (or its shortcut) does to the selected result.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Same as Enter.
    Primary,
    /// Show a file or folder in the file manager.
    Reveal,
    /// Copy a path, link, answer, definition or text.
    Copy,
    /// Put `define <word>` in the search box.
    LookUp,
    /// Search the web for the query.
    WebSearch,
    /// Open the link in a clipboard entry in the browser.
    OpenLink,
    /// Pin a clipboard entry (kept on top, never trimmed), or unpin it.
    PinClip,
    /// Forget a clipboard entry.
    RemoveClip,
    /// Open a copied picture or file with its default program.
    OpenClip,
    /// Open a picture (a file or a copied one) in the Snip editor.
    EditPicture,
    /// Show a PDF, an e-book or an office document in the notes window.
    ReadInNotes,
    /// "Open With ›": the applications that can open the file, in place of the menu.
    OpenWith,
    /// One application of the "Open With" list (its position in it).
    OpenWithApp(usize),
    /// Back from the "Open With" list to the menu.
    MenuBack,
    /// A folder in the file manager rather than inside the launcher.
    OpenInFileManager,
    /// Move a file or folder to the Trash (after asking).
    MoveToTrash,
    /// The terminal in a folder (a file's folder), or `ssh` for an ssh:// address.
    OpenInTerminal,
    /// Cut, Copy: files for a paste (here, or in the file manager).
    Cut,
    CopyFile,
    /// Paste the cut or copied files into the selected folder.
    PasteInto,
    /// Paste them into the folder being browsed.
    Paste,
    /// A new name, typed in the search field.
    Rename,
    /// A copy beside it: "name (copy)".
    Duplicate,
    /// A new folder in the folder being browsed.
    NewFolder,
    /// `name.zip` beside it.
    Compress,
    /// An archive's contents into a folder beside it.
    Extract,
    /// The file manager's Properties window.
    Properties,
    /// Delete without the Trash (after asking).
    DeletePermanently,
}

impl Action {
    /// It deletes something: drawn in red.
    pub fn is_destructive(self) -> bool {
        matches!(
            self,
            Action::RemoveClip | Action::MoveToTrash | Action::DeletePermanently
        )
    }

    /// It opens a list of its own rather than doing something: drawn with a chevron.
    pub fn opens_submenu(self) -> bool {
        matches!(self, Action::OpenWith)
    }
}

/// "Open With" is offered where the desktop says which applications open what (Linux).
pub const HAS_OPEN_WITH: bool = cfg!(target_os = "linux");

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MenuItem {
    pub action: Action,
    pub label: String,
    pub shortcut: &'static str,
}

fn item(action: Action, label: impl Into<String>, shortcut: &'static str) -> MenuItem {
    MenuItem {
        action,
        label: label.into(),
        shortcut,
    }
}

/// Whether a clipboard entry is a web link (its subtitle starts "URL \u{b7} host \u{b7} Copied ...").
fn is_link_clip(hit: &SearchHit) -> bool {
    hit.subtitle
        .as_deref()
        .is_some_and(|subtitle| subtitle.starts_with("URL"))
}

/// Whether a clipboard entry is pinned (its subtitle starts "Pinned \u{b7} ...").
pub fn is_pinned_clip(hit: &SearchHit) -> bool {
    hit.kind == "clip"
        && hit
            .subtitle
            .as_deref()
            .is_some_and(|subtitle| subtitle.starts_with("Pinned"))
}

/// The right-click menu for a result. `can_look_up` says whether a dictionary word is available.
/// A file result that is a picture (`files:open:<path>` with a picture's extension).
pub fn is_picture_file(hit: &SearchHit) -> bool {
    hit.kind == "file"
        && hit
            .id
            .strip_prefix("files:open:")
            .is_some_and(crate::support::files::is_image_name)
}

/// A file result the notes window shows as pages.
fn is_document(hit: &SearchHit) -> bool {
    hit.kind == "file"
        && hit
            .id
            .strip_prefix("files:open:")
            .is_some_and(crate::notebook::is_document)
}

/// Whether an address opens in a terminal with `ssh`.
fn is_ssh_address(hit: &SearchHit) -> bool {
    crate::support::network::address_of(hit)
        .is_some_and(|address| crate::support::terminal::ssh_target(address).is_some())
}

/// A file or folder result's name is an archive "Extract Here" can open.
fn is_archive_file(hit: &SearchHit) -> bool {
    hit.kind == "file"
        && hit
            .id
            .strip_prefix("files:open:")
            .and_then(|path| std::path::Path::new(path).file_name())
            .is_some_and(|name| crate::support::file_ops::is_archive(&name.to_string_lossy()))
}

#[cfg(test)]
pub fn menu_items(hit: &SearchHit, can_look_up: bool) -> Vec<MenuItem> {
    menu_items_in(hit, can_look_up, false)
}

/// The menu for `hit`; `in_folder` when a folder is being browsed (Paste and New Folder go
/// there).
pub fn menu_items_in(hit: &SearchHit, can_look_up: bool, in_folder: bool) -> Vec<MenuItem> {
    let (_, primary) = kind_meta(&hit.kind);
    // A settings page opens in the launcher; nothing is run.
    let primary = if hit.id.starts_with("tool:settings:") {
        "Open"
    } else {
        keep_action(&hit.id).unwrap_or(primary)
    };
    let mut items = Vec::new();

    if is_inert(&hit.kind) {
        return items;
    }

    items.push(item(Action::Primary, primary, "Enter"));

    match hit.kind.as_str() {
        "file" | "folder" => {
            // Enter goes into a folder here; the file manager is one key further.
            if hit.kind == "folder" {
                items.push(item(
                    Action::OpenInFileManager,
                    "Open in File Manager",
                    "Shift+Enter",
                ));
            }

            if HAS_OPEN_WITH {
                items.push(item(Action::OpenWith, "Open With", ""));
            }

            if is_document(hit) {
                items.push(item(Action::ReadInNotes, "Read in Notes", ""));
            }

            items.push(item(Action::OpenInTerminal, "Open in Terminal", "Ctrl+."));
            items.push(item(Action::Reveal, "Show in Folder", "Ctrl+Enter"));

            if is_picture_file(hit) {
                items.push(item(Action::EditPicture, "Edit in Snip", ""));
            }

            items.push(item(Action::Cut, "Cut", "Ctrl+X"));
            items.push(item(Action::CopyFile, "Copy", "Ctrl+C"));

            if hit.kind == "folder" {
                items.push(item(Action::PasteInto, "Paste Into Folder", ""));
            }

            if in_folder {
                items.push(item(Action::Paste, "Paste", "Ctrl+V"));
            }

            items.push(item(Action::Copy, "Copy Path", "Ctrl+Shift+C"));
            items.push(item(Action::Rename, "Rename\u{2026}", "F2"));
            items.push(item(Action::Duplicate, "Duplicate", "Ctrl+D"));

            if in_folder {
                items.push(item(Action::NewFolder, "New Folder", "Ctrl+Shift+N"));
            }

            if is_archive_file(hit) {
                items.push(item(Action::Extract, "Extract Here", ""));
            } else {
                items.push(item(Action::Compress, "Compress to ZIP", ""));
            }

            items.push(item(Action::Properties, "Properties", "Alt+Enter"));
        }
        // Connected and browsed here; the file manager can ask for a password.
        "network" => {
            items.push(item(
                Action::OpenInFileManager,
                "Open in File Manager",
                "Shift+Enter",
            ));
            if is_ssh_address(hit) {
                items.push(item(Action::OpenInTerminal, "Open in Terminal", "Ctrl+."));
            }

            items.push(item(Action::Copy, "Copy Address", "Ctrl+C"));
        }
        "web" => items.push(item(Action::Copy, "Copy Link", "Ctrl+C")),
        "calculation" => items.push(item(Action::Copy, "Copy Answer", "Ctrl+C")),
        "definition" => items.push(item(Action::Copy, "Copy Definition", "Ctrl+C")),
        "weather" | "stock" | "sports" => items.push(item(Action::Copy, "Copy", "Ctrl+C")),
        // Enter already copies; a link can also be opened, and any entry can be forgotten.
        "clip" => {
            match hit.detail.as_deref() {
                // A copied picture, or files copied in the file manager.
                Some("image") => {
                    items.push(item(Action::OpenClip, "Open", ""));
                    items.push(item(Action::EditPicture, "Edit in Snip", ""));
                }
                Some("file") => {
                    items.push(item(Action::OpenClip, "Open", ""));
                    items.push(item(Action::Reveal, "Show in Folder", ""));
                }
                _ if is_link_clip(hit) => items.push(item(Action::OpenLink, "Open Link", "")),
                _ => {}
            }

            let pin = if is_pinned_clip(hit) { "Unpin" } else { "Pin" };

            items.push(item(Action::PinClip, pin, ""));
            items.push(item(Action::RemoveClip, "Remove from History", ""));
        }
        "application" | "system" | "command" | "action" | "window" | "secret" => {}
        _ => items.push(item(Action::Copy, "Copy", "Ctrl+C")),
    }

    let is_file = matches!(hit.kind.as_str(), "file" | "folder");

    // A file manager's menu has no dictionary or web search, and notes and passwords stay off
    // the internet; everything else does.
    if !is_file && !matches!(hit.kind.as_str(), "note" | "secret") {
        if can_look_up {
            items.push(item(Action::LookUp, "Look Up in Dictionary", "Ctrl+L"));
        }

        items.push(item(Action::WebSearch, "Search the Web", "Ctrl+B"));
    }

    // Last and red, as in a file manager; the red bar asks before anything goes.
    if is_file {
        items.push(item(Action::MoveToTrash, "Move to Trash", "Delete"));
        items.push(item(
            Action::DeletePermanently,
            "Delete Permanently",
            "Shift+Delete",
        ));
    }

    items
}

// ---- Card data (parsed from `SearchHit::detail`) -------------------------------------------

/// First line and the lines after it, for definitions: `(first definition, numbered lines)`.
pub fn definition_parts(detail: &str) -> (String, Vec<String>) {
    let mut lines = detail.lines();
    let first = lines.next().unwrap_or("").to_owned();

    (first, lines.map(str::to_owned).collect())
}

/// A day of the forecast: `(name, condition, high, low)`.
pub type ForecastDay = (String, String, String, String);

/// Weather detail: free-text facts, a blank line, then `name|condition|high|low` per day.
pub fn weather_parts(detail: &str) -> (Vec<String>, Vec<ForecastDay>) {
    let mut facts = Vec::new();
    let mut days = Vec::new();

    for line in detail.lines() {
        let fields: Vec<&str> = line.split('|').collect();

        if let [name, condition, high, low] = fields[..] {
            days.push((
                name.to_owned(),
                condition.to_owned(),
                high.to_owned(),
                low.to_owned(),
            ));
        } else if !line.trim().is_empty() {
            facts.push(line.to_owned());
        }
    }

    (facts, days)
}

/// Quote detail: `label|value` lines.
pub fn stock_rows(detail: &str) -> Vec<(String, String)> {
    detail
        .lines()
        .filter_map(|line| line.split_once('|'))
        .map(|(label, value)| (label.to_owned(), value.to_owned()))
        .collect()
}

/// `true` for a rise, `false` for a fall, from the arrow that starts a quote's subtitle.
pub fn price_direction(subtitle: &str) -> Option<bool> {
    match subtitle.trim_start().chars().next() {
        Some('\u{25b2}') => Some(true),
        Some('\u{25bc}') => Some(false),
        _ => None,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scoreboard {
    pub away: String,
    pub home: String,
    pub away_score: String,
    pub home_score: String,
    /// `"away"`, `"home"` or empty.
    pub winner: String,
}

/// Sports detail: `away|home|away score|home score|winner`.
pub fn scoreboard(detail: &str) -> Option<Scoreboard> {
    let fields: Vec<&str> = detail.lines().next()?.split('|').collect();

    let [away, home, away_score, home_score, winner] = fields[..] else {
        return None;
    };

    Some(Scoreboard {
        away: away.to_owned(),
        home: home.to_owned(),
        away_score: away_score.to_owned(),
        home_score: home_score.to_owned(),
        winner: winner.to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hit(kind: &str, id: &str) -> SearchHit {
        SearchHit {
            id: id.to_owned(),
            title: "t".to_owned(),
            subtitle: None,
            kind: kind.to_owned(),
            score: 0,
            icon: None,
            detail: None,
            weather: None,
            quote: None,
        }
    }

    #[test]
    fn every_kind_has_a_section_icon_and_meta() {
        for kind in [
            "application",
            "calculation",
            "file",
            "folder",
            "system",
            "command",
            "clip",
            "action",
            "definition",
            "weather",
            "stock",
            "sports",
            "window",
            "loading",
            "notice",
            "suggestion",
            "tool",
            "web",
            "network",
        ] {
            let _ = section_of(kind);
            assert!(icon_for_kind(kind, "x:y:z").starts_with("icons/"));
            assert!(!kind_meta(kind).1.is_empty());
        }

        assert_eq!(section_of("weather"), Section::Lookup);
        assert_eq!(section_of("window"), Section::Windows);
        assert!((Section::Web as usize) < SECTION_COUNT);
    }

    #[test]
    fn section_order_puts_answers_before_applications() {
        assert!((Section::Answer as usize) < (Section::Lookup as usize));
        assert!((Section::Lookup as usize) < (Section::TopHit as usize));
        assert!((Section::Lookup as usize) < (Section::Suggestions as usize));
    }

    #[test]
    fn tools_have_icons_and_settings_pages() {
        assert_eq!(tool_icon("tool:awake:for:2h"), "icons/timer.svg");
        assert_eq!(tool_icon("tool:settings:backup"), "icons/settings.svg");
        assert_eq!(tool_settings_page("tool:settings:backup"), Some("backup"));
        assert_eq!(tool_settings_page("tool:awake:on"), None);
    }

    #[test]
    fn suggestions_carry_their_query() {
        assert_eq!(
            suggestion_query("suggest:place:weather Paris, Texas"),
            Some("weather Paris, Texas")
        );
        assert_eq!(suggestion_query("suggest:place: "), None);
        assert_eq!(suggestion_query("weather:clear:x"), None);
        assert_eq!(suggestion_icon("suggest:place:x"), "icons/map-pin.svg");
        assert!((Section::Applications as usize) < (Section::Files as usize));
    }

    #[test]
    fn loading_is_detected() {
        assert!(has_loading(&[
            hit("application", "a"),
            hit("loading", "loading:x")
        ]));
        assert!(!has_loading(&[hit("notice", "n")]));
    }

    #[test]
    fn weather_ids_pick_icons() {
        assert_eq!(weather_icon("weather:rain:Paris"), "icons/rain.svg");
        assert_eq!(weather_icon("weather:clear-night:X"), "icons/moon.svg");
        assert_eq!(weather_icon("weather:???:X"), "icons/cloud.svg");
    }

    #[test]
    fn look_up_prefers_the_first_usable_source() {
        assert_eq!(
            define_query(&["", "serendipity"]).as_deref(),
            Some("define serendipity")
        );
        assert_eq!(
            define_query(&["Ubiquitous", "other"]).as_deref(),
            Some("define ubiquitous")
        );
        assert_eq!(define_query(&["define cat"]).as_deref(), Some("define cat"));
        assert_eq!(define_query(&["a 12 b"]), None);
        assert_eq!(
            define_query(&["Mozilla Firefox"]).as_deref(),
            Some("define mozilla")
        );
        assert_eq!(define_query(&[]), None);
    }

    #[test]
    fn menus_depend_on_the_kind() {
        let file = menu_items(&hit("file", "files:open:/x"), true);
        let labels: Vec<&str> = file.iter().map(|item| item.label.as_str()).collect();

        let mut expected = vec!["Open"];

        if HAS_OPEN_WITH {
            expected.push("Open With");
        }

        expected.extend([
            "Open in Terminal",
            "Show in Folder",
            "Cut",
            "Copy",
            "Copy Path",
            "Rename\u{2026}",
            "Duplicate",
            "Compress to ZIP",
            "Properties",
            "Move to Trash",
            "Delete Permanently",
        ]);
        assert_eq!(labels, expected);
        assert!(
            menu_items(&hit("file", "files:open:/x/A.PDF"), true)
                .iter()
                .any(|item| item.action == Action::ReadInNotes)
        );
        assert!(file.last().unwrap().action.is_destructive());

        // A folder opens here; the file manager is offered right after.
        let folder = menu_items(&hit("folder", "files:open:/home/u/Docs"), false);

        assert_eq!(folder[0].action, Action::Primary);
        assert_eq!(folder[1].action, Action::OpenInFileManager);
        assert!(folder.iter().any(|item| item.action == Action::PasteInto));
        assert_eq!(folder.last().unwrap().action, Action::DeletePermanently);

        // Browsing a folder: Paste and New Folder go into it.
        let browsing: Vec<Action> = menu_items_in(&hit("file", "files:open:/d/a.zip"), false, true)
            .iter()
            .map(|item| item.action)
            .collect();

        assert!(browsing.contains(&Action::Paste));
        assert!(browsing.contains(&Action::NewFolder));
        assert!(browsing.contains(&Action::Extract));
        assert!(!browsing.contains(&Action::Compress));

        // An ssh:// server opens in a terminal; a Samba one does not.
        let terminal = |id: &str| {
            menu_items(&hit("network", id), false)
                .iter()
                .any(|item| item.action == Action::OpenInTerminal)
        };

        assert!(terminal("net:connect:ssh://pi@raspberrypi"));
        assert!(!terminal("net:connect:smb://nas/media"));

        // A picture file can be edited in Snip; another file cannot.
        let has_edit = |id: &str| {
            menu_items(&hit("file", id), false)
                .iter()
                .any(|item| item.action == Action::EditPicture)
        };

        assert!(has_edit("files:open:/tmp/shot.PNG"));
        assert!(!has_edit("files:open:/tmp/notes.txt"));

        let app = menu_items(&hit("application", "apps:x"), false);

        assert_eq!(app.len(), 2);
        assert_eq!(app[0].action, Action::Primary);

        // A clipboard entry: Enter copies, so the menu offers to open a link and to remove it.
        let mut text_clip = hit("clip", "clip:0");
        text_clip.subtitle = Some("Text \u{b7} Copied 4:19 PM".to_owned());
        let actions: Vec<Action> = menu_items(&text_clip, false)
            .iter()
            .map(|item| item.action)
            .collect();

        assert_eq!(
            actions,
            [
                Action::Primary,
                Action::PinClip,
                Action::RemoveClip,
                Action::WebSearch
            ]
        );

        // A copied picture and copied files (the row says which in its detail).
        let mut picture = hit("clip", "clip:2");
        picture.detail = Some("image".to_owned());
        let actions: Vec<Action> = menu_items(&picture, false)
            .iter()
            .map(|item| item.action)
            .collect();

        assert_eq!(
            actions,
            [
                Action::Primary,
                Action::OpenClip,
                Action::EditPicture,
                Action::PinClip,
                Action::RemoveClip,
                Action::WebSearch
            ]
        );

        let mut files = hit("clip", "clip:3");
        files.detail = Some("file".to_owned());
        let actions: Vec<Action> = menu_items(&files, false)
            .iter()
            .map(|item| item.action)
            .collect();

        assert_eq!(
            actions,
            [
                Action::Primary,
                Action::OpenClip,
                Action::Reveal,
                Action::PinClip,
                Action::RemoveClip,
                Action::WebSearch
            ]
        );

        let mut link_clip = hit("clip", "clip:1");
        link_clip.subtitle = Some("URL \u{b7} example.com \u{b7} Copied 4:17 PM".to_owned());
        let actions: Vec<Action> = menu_items(&link_clip, false)
            .iter()
            .map(|item| item.action)
            .collect();

        assert_eq!(
            actions,
            [
                Action::Primary,
                Action::OpenLink,
                Action::PinClip,
                Action::RemoveClip,
                Action::WebSearch
            ]
        );
        let mut pinned = text_clip.clone();
        pinned.subtitle = Some("Pinned \u{b7} Text \u{b7} Copied 4:19 PM".to_owned());
        assert!(is_pinned_clip(&pinned) && !is_pinned_clip(&text_clip));
        assert_eq!(menu_items(&pinned, false)[1].label, "Unpin");
        assert_eq!(menu_items(&text_clip, false)[1].label, "Pin");

        assert!(menu_items(&hit("loading", "loading:x"), true).is_empty());
        assert!(menu_items(&hit("notice", "notice:x"), true).is_empty());
    }

    #[test]
    fn parses_weather_detail() {
        let (facts, days) = weather_parts(
            "Partly cloudy\nHumidity 62%\n\nToday|Partly cloudy|20\u{b0}C|11\u{b0}C\nMon|Light rain|17\u{b0}C|10\u{b0}C",
        );

        assert_eq!(facts, ["Partly cloudy", "Humidity 62%"]);
        assert_eq!(days.len(), 2);
        assert_eq!(days[1].0, "Mon");
    }

    #[test]
    fn parses_stock_and_score_detail() {
        assert_eq!(stock_rows("Volume|48M\nbad line\nExchange|Nasdaq").len(), 2);
        assert_eq!(price_direction("\u{25b2} 2.48 (1.10%)"), Some(true));
        assert_eq!(price_direction("\u{25bc} 1"), Some(false));
        assert_eq!(price_direction("No change data"), None);

        let board = scoreboard("Lakers|Celtics|99|102|home").unwrap();

        assert_eq!(board.home_score, "102");
        assert_eq!(board.winner, "home");
        assert!(scoreboard("nonsense").is_none());
    }

    #[test]
    fn splits_definition_detail() {
        let (first, lines) =
            definition_parts("The first.\n1. The first.\n   \u{201c}Example\u{201d}");

        assert_eq!(first, "The first.");
        assert_eq!(lines.len(), 2);
    }

    #[test]
    fn only_deleting_is_drawn_red() {
        assert!(Action::RemoveClip.is_destructive());
        assert!(!Action::PinClip.is_destructive());
        assert!(!Action::Primary.is_destructive());
    }

    #[test]
    fn dangerous_actions_need_confirmation() {
        assert!(is_dangerous("system:shutdown"));
        assert!(!is_dangerous("system:lock"));
        assert!(is_card("weather") && !is_card("application"));
        assert!(is_inert("notice") && !is_inert("window"));
    }
}
