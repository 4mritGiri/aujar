//! Settings, drawn inside the launcher (Ctrl+, or `aujar settings`): a sidebar of pages grouped
//! into sections with a live badge each, and the open page on the right.
//!
//! Every change is applied and saved immediately to `~/.config/aujar/settings.toml` and
//! announced with [`SettingsChanged`], so the launcher restyles itself while you watch (theme,
//! accent, opacity, corners, width). The daemon reloads its plugins and Mouse Borders when the
//! file changes.
//!
//! Which pages exist, how they are grouped, filtered and navigated, and what their badges say
//! is decided by the `aujar-settings-model` crate; this file draws it. Keys arrive from the
//! launcher, which owns the search field: typing there filters the pages here.
//!
//! This file is the shell (state, host API, sidebar, header and the building blocks); each page
//! lives in `settings_view/<page>.rs`.

use crate::theme::{Palette, rounded_px};
use aujar_config::Settings;
use aujar_settings_model::{
    BackAction, EscapeAction, Group, LiveStatus, ModelError, Navigator, NavigatorConfig, PageId,
    PanelLayout, Section, badge,
};
use gpui::{
    AnyElement, Context, EventEmitter, KeyDownEvent, SharedString, Stateful, Window, div,
    prelude::*, px, rgb, rgba, svg,
};
use slider::TrackBounds;
use std::fs;

/// What the inline text editor is changing.
#[derive(Debug, Clone, PartialEq, Eq)]
enum EditTarget {
    ColorFormat(Option<usize>),
    /// The NEPSE API key (kept in its own private file, never in settings.toml).
    NepseKey,
    /// A web shortcut as `keyword | Name | URL`: `Some(index)` edits one, `None` adds one.
    Shortcut(Option<usize>),
    /// A snippet as `keyword | text`: `Some(index)` edits one, `None` adds one.
    Snippet(Option<usize>),
    /// A time for Awake, such as `45m` or `1h30m`.
    AwakeTime,
    /// An application that keeps the computer awake while open (`vlc`, `org.videolan.VLC`).
    AwakeApp,
    /// A server for Backup as `name | user@host | port | key`.
    BackupServer,
    /// One setting of the open Backup job.
    BackupField(backup::Field),
    /// A default every new Backup job starts with.
    BackupDefault(backup::Setup),
    /// The `[snip] watermark` footer template.
    Watermark,
    /// Android: the 6-digit pairing code, optionally after the phone's `ip:port`.
    AdbPairCode,
    /// Android: the `ip:port` of a paired phone to connect to.
    AdbConnect,
}

#[derive(Debug, Clone)]
struct Editing {
    target: EditTarget,
    text: String,
    error: Option<String>,
}

/// `~/.config/aujar/nepse.key`, next to settings.toml. The launcher reads the same file.
fn nepse_key_path() -> std::path::PathBuf {
    Settings::path().with_file_name("nepse.key")
}

fn valid_nepse_key(key: &str) -> bool {
    (8..=200).contains(&key.len())
        && key.matches(' ').count() <= 1
        && key.chars().all(|c| {
            c.is_ascii_alphanumeric()
                || matches!(c, '.' | '_' | '-' | '~' | '+' | '/' | '=' | ' ' | ':')
        })
}

/// Save the key with owner-only permissions; an empty key removes the file.
fn save_nepse_key(key: &str) -> Result<(), String> {
    use std::io::Write;
    #[cfg(unix)]
    use std::os::unix::fs::OpenOptionsExt;

    let path = nepse_key_path();

    if key.is_empty() {
        return match fs::remove_file(&path) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(format!("Could not remove the key: {error}")),
        };
    }

    if !valid_nepse_key(key) {
        return Err(
            "That does not look like an API key (letters, digits and . _ - only).".to_owned(),
        );
    }

    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|error| format!("Could not save the key: {error}"))?;
    }

    let temp = path.with_extension("key.tmp");
    let mut options = fs::OpenOptions::new();

    options.write(true).create(true).truncate(true);
    // Owner-only on Unix; on Windows the file inherits the user profile's private ACL.
    #[cfg(unix)]
    options.mode(0o600);

    let written = options
        .open(&temp)
        .and_then(|mut file| writeln!(file, "{key}"))
        .and_then(|()| fs::rename(&temp, &path));

    written.map_err(|error| {
        let _ = fs::remove_file(&temp);

        format!("Could not save the key: {error}")
    })
}

/// `(saved, text)` for the settings row: never the whole key.
fn nepse_key_status() -> (bool, String) {
    if std::env::var_os("AUJAR_NEPSE_KEY").is_some_and(|value| !value.is_empty()) {
        return (true, "Using the key from AUJAR_NEPSE_KEY.".to_owned());
    }

    match fs::read_to_string(nepse_key_path()) {
        Ok(text) if !text.trim().is_empty() => {
            let key = text.trim();
            let tail: String = key
                .chars()
                .rev()
                .take(4)
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect();

            (
                true,
                format!(
                    "Key saved (ends in {tail}). Stored only in {}",
                    nepse_key_path().display()
                ),
            )
        }
        _ => (
            false,
            "No key yet. Paste it with Set key (Ctrl+V).".to_owned(),
        ),
    }
}

/// Dots for all but the last four characters.
fn mask_text(text: &str) -> String {
    let count = text.chars().count();

    if count <= 4 {
        return text.to_owned();
    }

    let tail: String = text.chars().skip(count - 4).collect();

    format!("{}{tail}", "\u{2022}".repeat(count - 4))
}

/// `keyword | Name | URL` into a shortcut, or the reason it cannot be one.
fn parse_shortcut(
    text: &str,
    existing: &[aujar_config::WebShortcut],
    editing: Option<usize>,
) -> Result<aujar_config::WebShortcut, String> {
    let parts: Vec<&str> = text.splitn(3, '|').map(str::trim).collect();

    let [keyword, name, url] = parts.as_slice() else {
        return Err("Write it as: keyword | Name | URL".to_owned());
    };

    if keyword.is_empty() || name.is_empty() || url.is_empty() {
        return Err("Keyword, name and URL are all needed: keyword | Name | URL".to_owned());
    }

    if keyword.len() > 12
        || !keyword
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err("The keyword is one short word: letters, digits, - or _.".to_owned());
    }

    let keyword = keyword.to_lowercase();

    if existing.iter().enumerate().any(|(index, shortcut)| {
        Some(index) != editing && shortcut.keyword.eq_ignore_ascii_case(&keyword)
    }) {
        return Err(format!("`{keyword}` is already a shortcut."));
    }

    if !(url.starts_with("https://") || url.starts_with("http://"))
        || url.len() > 500
        || url.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return Err(
            "The URL must start with https:// and have no spaces. The search is added at its end."
                .to_owned(),
        );
    }

    Ok(aujar_config::WebShortcut {
        keyword,
        name: (*name).to_owned(),
        url: (*url).to_owned(),
    })
}

/// Narrowest the label and hint of a settings row get before the row's control wraps below.
const ROW_TEXT_MIN_W: f32 = 200.0;

/// Narrowest a [`SettingsView::tile`] gets before tiles wrap onto the next line.
const TILE_MIN_W: f32 = 250.0;

/// Icon of a page in the sidebar. Asset paths belong to the UI, not to the settings model.
fn page_icon(page: PageId) -> &'static str {
    match page {
        PageId::Appearance => "icons/sliders.svg",
        PageId::Search => "icons/search.svg",
        PageId::Web => "icons/globe.svg",
        PageId::Files => "icons/folder.svg",
        PageId::General => "icons/app.svg",
        PageId::ColorPicker => "icons/palette.svg",
        PageId::TextExtractor => "icons/file-text.svg",
        PageId::Awake => "icons/sun.svg",
        PageId::Patro => "icons/calendar.svg",
        PageId::MouseBorders => "icons/mouse.svg",
        PageId::NexDesk => "icons/window.svg",
        PageId::Android => "icons/smartphone.svg",
        PageId::Backup => "icons/database.svg",
        PageId::History => "icons/history.svg",
        PageId::Storage => "icons/hard-drive.svg",
    }
}

/// Announced after every change (saved, or only previewed while a slider is dragged) so the
/// launcher can restyle itself at once.
#[derive(Debug, Clone)]
pub struct SettingsChanged(pub Settings);

/// The settings panel the launcher shows in place of its results.
pub struct SettingsView {
    settings: Settings,
    palette: Palette,
    status: Option<String>,
    nav: Navigator,
    layout: PanelLayout,
    mouse_borders: mouse_borders::State,
    nexdesk: nexdesk::State,
    android: android::State,
    text_extractor: text_extractor::State,
    awake: awake::State,
    backup: backup::State,
    storage: storage::State,
    /// The inline text editor, while one is open.
    editing: Option<Editing>,
    /// Whether a NEPSE key is available, and the line describing it.
    nepse_key: (bool, String),
    /// The color the format previews are shown with.
    color_hex: String,
    /// Where each slider's track was painted.
    sliders: TrackBounds,
    /// The slider held down, while it is dragged.
    dragging: Option<slider::SliderId>,
    /// The delete button waiting for its second click (see [`SettingsView::confirm_button`]).
    confirming: Option<SharedString>,
    /// The global shortcut waiting for its new keys (Settings › General).
    recording: Option<global_keys::HotkeyId>,
}

impl EventEmitter<SettingsChanged> for SettingsView {}

impl SettingsView {
    /// A panel open on `start`, laid out with `layout`.
    pub fn new(
        start: PageId,
        layout: PanelLayout,
        nav: NavigatorConfig,
        cx: &mut Context<Self>,
    ) -> Self {
        let settings = Settings::load_or_default();
        let color_hex = crate::color_picker::load_history()
            .first()
            .map_or_else(|| "#6C8CFF".to_owned(), |color| color.to_hex());

        Self::keep_mouse_borders_status_fresh(cx);
        Self::keep_nexdesk_status_fresh(cx);
        Self::keep_android_status_fresh(cx);
        Self::keep_awake_status_fresh(cx);
        Self::keep_backup_fresh(cx);

        let mut view = Self {
            palette: Palette::from_settings(&settings),
            settings,
            status: None,
            nav: Navigator::new(nav, start),
            layout,
            mouse_borders: mouse_borders::State::default(),
            nexdesk: nexdesk::State::default(),
            android: android::State::default(),
            text_extractor: text_extractor::State::default(),
            awake: awake::State::default(),
            backup: backup::State::default(),
            storage: storage::State::default(),
            editing: None,
            recording: None,
            nepse_key: nepse_key_status(),
            color_hex,
            sliders: TrackBounds::default(),
            dragging: None,
            confirming: None,
        };

        view.page_shown(start, cx);
        view
    }

    // ---- Host API: what the launcher reads and calls ----

    /// The open page.
    pub fn page(&self) -> PageId {
        self.nav.current()
    }

    /// The active group chip; `None` is "All".
    pub fn group(&self) -> Option<Group> {
        self.nav.group()
    }

    /// The result of the last change (`Saved`, or why it failed), if any.
    pub fn status(&self) -> Option<&str> {
        self.status.as_deref()
    }

    /// The geometry the panel is drawn with.
    pub fn layout(&self) -> PanelLayout {
        self.layout
    }

    /// An inline editor is open and wants every key (the launcher forwards them).
    pub fn capturing_keys(&self) -> bool {
        self.editing.is_some() || self.recording.is_some()
    }

    /// A key the launcher forwards while [`Self::capturing_keys`] is true.
    pub fn key_down(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        if self.recording.is_some() {
            self.record_key(event, cx);
        } else if self.editing.is_some() {
            self.edit_key_down(event, cx);
        }
    }

    /// Show `page`, clearing a chip or filter that would hide it.
    pub fn open_page(&mut self, page: PageId, cx: &mut Context<Self>) {
        if let Some(page) = self.nav.open(page) {
            self.page_shown(page, cx);
        }

        cx.notify();
    }

    /// The launcher's search text changed: filter the pages and follow the best match.
    pub fn set_filter(&mut self, query: &str, cx: &mut Context<Self>) -> Result<(), ModelError> {
        if let Some(page) = self.nav.set_query(query)? {
            self.page_shown(page, cx);
        }

        cx.notify();
        Ok(())
    }

    /// Choose a group chip (`None` is "All").
    pub fn set_group(&mut self, group: Option<Group>, cx: &mut Context<Self>) {
        if let Some(page) = self.nav.set_group(group) {
            self.page_shown(page, cx);
        }

        cx.notify();
    }

    /// Alt+Left / Alt+Right: the previous or next chip.
    pub fn cycle_group(&mut self, forward: bool, cx: &mut Context<Self>) {
        if let Some(page) = self.nav.cycle_group(forward) {
            self.page_shown(page, cx);
        }

        cx.notify();
    }

    /// Up / Down: the previous or next listed page.
    pub fn step(&mut self, delta: isize, cx: &mut Context<Self>) {
        if let Some(page) = self.nav.step(delta) {
            self.page_shown(page, cx);
            cx.notify();
        }
    }

    /// Esc: undo one layer (detail view, filter, chip). [`EscapeAction::Leave`] asks the
    /// launcher to leave settings; [`EscapeAction::ClearQuery`] to clear its search text.
    pub fn escape(&mut self, cx: &mut Context<Self>) -> EscapeAction {
        // A delete waiting for confirmation is the innermost layer.
        if self.confirming.take().is_some() {
            cx.notify();

            return EscapeAction::CloseDetail;
        }

        let action = self.nav.escape(self.detail_open());

        if action == EscapeAction::CloseDetail {
            self.close_detail();
        }

        cx.notify();
        action
    }

    /// The launcher was resized by dragging an edge: save the size and refresh the Width and
    /// Height sliders.
    pub fn set_launcher_size(&mut self, width: u32, height: u32, cx: &mut Context<Self>) {
        self.mutate(cx, |settings| {
            settings.appearance.width = width;
            settings.appearance.height = height;
        });
    }

    /// Backspace in an empty search field: close the detail view, or ask to leave.
    pub fn back(&mut self, cx: &mut Context<Self>) -> BackAction {
        let action = self.nav.back(self.detail_open());

        if action == BackAction::CloseDetail {
            self.close_detail();
            cx.notify();
        }

        action
    }

    // ---- Changes ----

    /// Apply a change, save it, refresh the colors and tell the launcher.
    fn mutate(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut Settings)) {
        self.apply(change);
        self.status = Some(match self.settings.save() {
            Ok(()) => "Saved".to_owned(),
            Err(error) => {
                tracing::warn!(%error, "could not save settings");
                format!("Could not save: {error:#}")
            }
        });

        cx.emit(SettingsChanged(self.settings.clone()));
        cx.notify();
    }

    /// Apply a change without saving it (a slider being dragged), and tell the launcher.
    fn preview(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut Settings)) {
        self.apply(change);

        cx.emit(SettingsChanged(self.settings.clone()));
        cx.notify();
    }

    fn apply(&mut self, change: impl FnOnce(&mut Settings)) {
        change(&mut self.settings);

        self.settings = self.settings.clone().sanitized();
        self.palette = Palette::from_settings(&self.settings);
    }

    // ---- Navigation ----

    /// A page became the open one: drop any editor and fetch what it shows.
    fn page_shown(&mut self, page: PageId, cx: &mut Context<Self>) {
        self.editing = None;
        self.confirming = None;

        match page {
            PageId::MouseBorders => self.refresh_mouse_borders(cx),
            PageId::NexDesk => self.refresh_nexdesk(cx),
            PageId::Android => self.refresh_android(cx),
            PageId::Awake => self.refresh_awake(cx),
            PageId::TextExtractor => self.refresh_text_extractor(cx),
            PageId::Backup => self.refresh_backup(cx),
            PageId::Storage => self.refresh_storage(cx),
            _ => {}
        }
    }

    /// The open page shows a detail view (one backup job) instead of its overview.
    fn detail_open(&self) -> bool {
        self.page() == PageId::Backup && self.backup_detail().is_some()
    }

    fn close_detail(&mut self) {
        self.editing = None;
        self.confirming = None;
        self.close_backup_detail();
    }

    /// What the sidebar badges need beyond settings.toml.
    fn live_status(&self) -> LiveStatus {
        LiveStatus {
            awake: self.awake_live(),
            nexdesk_installed: self.nexdesk_installed(),
            android: self.android_live(),
            backup_jobs: self.backup_job_count(),
            storage_bytes: self.storage.total(),
        }
    }

    // ---- Inline text editor ----

    fn start_edit(&mut self, target: EditTarget, text: String, cx: &mut Context<Self>) {
        self.editing = Some(Editing {
            target,
            text,
            error: None,
        });
        cx.notify();
    }

    fn edit_key_down(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        let modifiers = &event.keystroke.modifiers;

        match key {
            "escape" => {
                self.editing = None;
                cx.notify();

                return;
            }
            "enter" => {
                self.commit_edit(cx);

                return;
            }
            _ => {}
        }

        let pasted = (key == "v" && modifiers.control)
            .then(|| cx.read_from_clipboard().and_then(|item| item.text()))
            .flatten();

        let Some(edit) = self.editing.as_mut() else {
            return;
        };

        edit.error = None;

        if key == "backspace" {
            edit.text.pop();
        } else if key == "u" && modifiers.control {
            edit.text.clear();
        } else if let Some(pasted) = pasted {
            let clean: String = pasted.chars().filter(|c| !c.is_control()).collect();

            edit.text.push_str(clean.trim());
        } else if !modifiers.control && !modifiers.alt && !modifiers.platform {
            if let Some(text) = event
                .keystroke
                .key_char
                .as_ref()
                .filter(|text| !text.chars().any(char::is_control))
            {
                edit.text.push_str(text);
            }
        }

        // Generous, but bounded.
        let limit = match edit.target {
            EditTarget::NepseKey => 200,
            EditTarget::Snippet(_) => aujar_config::Snippet::TEXT_MAX + 40,
            _ => 600,
        };

        while edit.text.chars().count() > limit {
            edit.text.pop();
        }

        cx.notify();
    }

    fn commit_edit(&mut self, cx: &mut Context<Self>) {
        let Some(edit) = self.editing.clone() else {
            return;
        };

        match edit.target {
            EditTarget::ColorFormat(index) => {
                let Some((name, pattern)) = edit.text.split_once('|') else {
                    if let Some(editing) = self.editing.as_mut() {
                        editing.error = Some("Use: format name | pattern with {r}, {g}, {b}, {hex}, {h}, {s}, {l}, {v}, {c}, {m}, {y}, {k}".to_owned());
                    }
                    cx.notify();
                    return;
                };
                let name = name.trim();
                let pattern = pattern.trim();
                if name.is_empty() || pattern.is_empty() || name.len() > 24 || pattern.len() > 120 {
                    if let Some(editing) = self.editing.as_mut() {
                        editing.error = Some(
                            "Name and pattern are required (up to 24 and 120 characters)."
                                .to_owned(),
                        );
                    }
                } else {
                    let name = name.to_owned();
                    let pattern = pattern.to_owned();
                    self.editing = None;
                    self.mutate(cx, move |settings| {
                        let format = aujar_config::ColorFormat {
                            name: name.clone(),
                            pattern: pattern.clone(),
                            enabled: true,
                        };
                        match index {
                            Some(i) if i < settings.color_picker.formats.len() => {
                                settings.color_picker.formats[i] = format
                            }
                            _ => settings.color_picker.formats.push(format),
                        }
                    });
                }
            }
            EditTarget::AwakeApp => {
                let app = edit.text.trim().to_owned();
                let taken = self
                    .settings
                    .awake
                    .apps
                    .iter()
                    .any(|have| have.eq_ignore_ascii_case(&app));

                if app.is_empty() || taken {
                    if let Some(editing) = self.editing.as_mut() {
                        editing.error = Some(if app.is_empty() {
                            "Type an application's name".to_owned()
                        } else {
                            "It is in the list already".to_owned()
                        });
                    }
                } else {
                    self.editing = None;
                    self.mutate(cx, |settings| settings.awake.apps.push(app));
                }
            }
            EditTarget::AwakeTime => {
                match aujar_awake::api::parse_duration(&edit.text)
                    .and_then(aujar_awake::api::check_seconds)
                {
                    Ok(seconds) => {
                        self.editing = None;
                        self.set_awake(aujar_ipc::AwakeRequest::For { seconds }, cx);
                    }
                    Err(error) => {
                        if let Some(editing) = self.editing.as_mut() {
                            editing.error = Some(error);
                        }
                    }
                }
            }
            EditTarget::BackupServer
            | EditTarget::BackupField(_)
            | EditTarget::BackupDefault(_) => {
                match self.commit_backup(&edit.target, edit.text.trim(), cx) {
                    Ok(()) => self.editing = None,
                    Err(error) => {
                        if let Some(editing) = self.editing.as_mut() {
                            editing.error = Some(error);
                        }
                    }
                }
            }
            EditTarget::AdbPairCode | EditTarget::AdbConnect => {
                match self.commit_android(&edit.target, edit.text.trim(), cx) {
                    Ok(()) => self.editing = None,
                    Err(error) => {
                        if let Some(editing) = self.editing.as_mut() {
                            editing.error = Some(error);
                        }
                    }
                }
            }
            EditTarget::Watermark => {
                let text = edit.text.trim().to_owned();

                if text.chars().count() > aujar_config::Snip::WATERMARK_MAX {
                    if let Some(editing) = self.editing.as_mut() {
                        editing.error = Some(format!(
                            "Up to {} characters.",
                            aujar_config::Snip::WATERMARK_MAX
                        ));
                    }
                } else {
                    self.editing = None;
                    self.mutate(cx, move |settings| settings.snip.watermark = text.clone());
                }
            }
            EditTarget::NepseKey => match save_nepse_key(edit.text.trim()) {
                Ok(()) => {
                    self.editing = None;
                    self.nepse_key = nepse_key_status();
                    self.status = Some(if edit.text.trim().is_empty() {
                        "NEPSE key removed".to_owned()
                    } else {
                        "NEPSE key saved".to_owned()
                    });
                }
                Err(error) => {
                    if let Some(editing) = self.editing.as_mut() {
                        editing.error = Some(error);
                    }
                }
            },
            EditTarget::Snippet(index) => {
                match crate::support::snippets::parse(&edit.text, &self.settings.snippets, index) {
                    Ok(snippet) => {
                        self.editing = None;
                        self.mutate(cx, move |settings| match index {
                            Some(index) if index < settings.snippets.len() => {
                                settings.snippets[index] = snippet.clone();
                            }
                            _ => settings.snippets.push(snippet.clone()),
                        });
                    }
                    Err(error) => {
                        if let Some(editing) = self.editing.as_mut() {
                            editing.error = Some(error);
                        }
                    }
                }
            }
            EditTarget::Shortcut(index) => {
                match parse_shortcut(&edit.text, &self.settings.web.shortcuts, index) {
                    Ok(shortcut) => {
                        self.editing = None;
                        self.mutate(cx, move |settings| match index {
                            Some(index) if index < settings.web.shortcuts.len() => {
                                settings.web.shortcuts[index] = shortcut;
                            }
                            _ => settings.web.shortcuts.push(shortcut),
                        });
                    }
                    Err(error) => {
                        if let Some(editing) = self.editing.as_mut() {
                            editing.error = Some(error);
                        }
                    }
                }
            }
        }

        cx.notify();
    }

    /// The editor box with Save and Cancel, for the row that is being edited.
    fn editor_row(&self, hint: &str, mask: bool, cx: &mut Context<Self>) -> Option<AnyElement> {
        let edit = self.editing.as_ref()?;
        let pal = self.palette;

        let shown = if mask {
            mask_text(&edit.text)
        } else {
            edit.text.clone()
        };

        Some(
            div()
                .flex()
                .flex_col()
                .gap_2()
                .px_4()
                .py_3()
                .bg(rgba(pal.hover))
                .child(
                    div()
                        .text_xs()
                        .text_color(rgb(pal.text_dim))
                        .child(hint.to_owned()),
                )
                .child(
                    rounded_px(div(), 8.)
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_end()
                        .gap_px()
                        .px_3()
                        .h(px(34.))
                        .overflow_hidden()
                        .border_1()
                        .border_color(rgb(pal.accent))
                        .bg(rgba(pal.subtle))
                        .text_sm()
                        .text_color(rgb(pal.text))
                        .child(div().flex_shrink_0().whitespace_nowrap().child(shown))
                        .child(
                            div()
                                .flex_shrink_0()
                                .w(px(2.))
                                .h(px(16.))
                                .bg(rgb(pal.accent)),
                        ),
                )
                .children(
                    edit.error
                        .clone()
                        .map(|error| div().text_xs().text_color(rgb(pal.danger)).child(error)),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_xs()
                                .text_color(rgb(pal.text_faint))
                                .child("Enter saves \u{b7} Esc cancels \u{b7} Ctrl+V pastes"),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .gap_2()
                                .child(
                                    self.pill(SharedString::from("edit-cancel"), "Cancel", false)
                                        .on_click(cx.listener(|this, _event, _window, cx| {
                                            this.editing = None;
                                            cx.notify();
                                        })),
                                )
                                .child(
                                    self.pill(SharedString::from("edit-save"), "Save", true)
                                        .on_click(cx.listener(|this, _event, _window, cx| {
                                            this.commit_edit(cx);
                                        })),
                                ),
                        ),
                )
                .into_any_element(),
        )
    }

    // ---- Building blocks ----

    /// A titled group of rows in a rounded card.
    fn section(&self, title: &str, rows: Vec<AnyElement>) -> AnyElement {
        let pal = self.palette;

        // `flex_shrink_0`: the page is a scrolling column, and a section must keep its height
        // when the page is taller than the window (it scrolls) instead of being squashed.
        div()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .gap_2()
            .child(
                div()
                    .px_1()
                    .text_xs()
                    .text_color(rgb(pal.text_faint))
                    .child(title.to_uppercase()),
            )
            .child(self.card(rows))
            .into_any_element()
    }

    /// One row in a rounded tile that shares a line with other tiles: tiles stretch to the
    /// tallest one, and each is at least `TILE_MIN_W` wide before the line wraps.
    fn tile(&self, row: AnyElement) -> gpui::Div {
        let pal = self.palette;

        rounded_px(div(), 12.)
            .flex()
            .items_center()
            .flex_1()
            .min_w(px(TILE_MIN_W))
            .border_1()
            .border_color(rgba(pal.border))
            .bg(rgba(pal.subtle))
            .child(div().w_full().child(row))
    }

    /// Rows in a rounded card, separated by hairlines, without a title.
    fn card(&self, rows: Vec<AnyElement>) -> AnyElement {
        let pal = self.palette;

        rounded_px(div(), 12.)
            .flex()
            .flex_col()
            .flex_shrink_0()
            .border_1()
            .border_color(rgba(pal.border))
            .bg(rgba(pal.subtle))
            .overflow_hidden()
            .children(rows.into_iter().enumerate().map(|(index, row)| {
                div()
                    .w_full()
                    .min_w(px(0.))
                    .when(index > 0, |this| {
                        this.border_t_1().border_color(rgba(pal.divider))
                    })
                    .child(row)
            }))
            .into_any_element()
    }

    fn row(&self, label: &str, hint: &str, control: impl IntoElement) -> AnyElement {
        self.row_with_badge(label, None, hint, control)
    }

    /// A row whose label may carry a small badge, e.g. `Online` for plugins that use the
    /// network.
    fn row_with_badge(
        &self,
        label: &str,
        badge: Option<&str>,
        hint: &str,
        control: impl IntoElement,
    ) -> AnyElement {
        let pal = self.palette;

        // The text keeps at least `ROW_TEXT_MIN_W`; when the control does not fit beside it
        // (several buttons and a long value), the control wraps onto its own line instead of
        // squeezing the text to one letter per line.
        div()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_x_4()
            .gap_y_2()
            .px_4()
            .py_3()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w(px(ROW_TEXT_MIN_W))
                    .gap_1()
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(rgb(pal.text))
                                    .child(label.to_owned()),
                            )
                            .children(badge.map(|badge| {
                                div()
                                    .px_2()
                                    .rounded_md()
                                    .border_1()
                                    .border_color(rgba(pal.keycap_border))
                                    .text_xs()
                                    .text_color(rgb(pal.text_dim))
                                    .child(badge.to_owned())
                            })),
                    )
                    .when(!hint.is_empty(), |this| {
                        this.child(
                            div()
                                .text_xs()
                                .text_color(rgb(pal.text_dim))
                                .child(hint.to_owned()),
                        )
                    }),
            )
            // `max_w_full`: a wrapped control may itself wrap (rows of pills) within the row.
            .child(div().flex().max_w_full().child(control))
            .into_any_element()
    }

    fn switch(&self, id: impl Into<SharedString>, on: bool) -> Stateful<gpui::Div> {
        let pal = self.palette;

        div()
            .id(id.into())
            .flex()
            .items_center()
            .w(px(40.))
            .h(px(22.))
            .px_1()
            .rounded_full()
            .cursor_pointer()
            .bg(rgb(if on { pal.accent } else { pal.switch_off }))
            .when(on, |this| this.justify_end())
            .child(div().size(px(16.)).rounded_full().bg(rgb(0xffffff)))
    }

    fn pill(&self, id: SharedString, label: &str, selected: bool) -> Stateful<gpui::Div> {
        let pal = self.palette;

        div()
            .id(id)
            .px_3()
            .py_1()
            .rounded_md()
            .cursor_pointer()
            .text_sm()
            .border_1()
            .border_color(rgba(pal.keycap_border))
            .when(selected, |this| {
                this.bg(rgb(pal.accent)).text_color(rgb(pal.on_accent))
            })
            .when(!selected, |this| {
                this.text_color(rgb(pal.text))
                    .hover(|style| style.bg(rgba(pal.hover)))
            })
            .child(label.to_owned())
    }

    /// A pill that deletes something: red text, and a red wash on hover.
    fn danger_pill(&self, id: SharedString, label: &str) -> Stateful<gpui::Div> {
        let pal = self.palette;
        let wash = (pal.danger << 8) | 0x2e;

        div()
            .id(id)
            .px_3()
            .py_1()
            .rounded_md()
            .cursor_pointer()
            .text_sm()
            .border_1()
            .border_color(rgba((pal.danger << 8) | 0x66))
            .text_color(rgb(pal.danger))
            .hover(move |style| style.bg(rgba(wash)))
            .child(label.to_owned())
    }

    /// A delete button that asks first. It is red; a click turns it into `question`, a Cancel
    /// pill and a solid red `label` button, and only that second click runs `confirmed`. Esc,
    /// Cancel or leaving the page puts it back.
    fn confirm_button(
        &self,
        id: impl Into<SharedString>,
        label: &str,
        question: &str,
        cx: &mut Context<Self>,
        confirmed: impl Fn(&mut Self, &mut Context<Self>) + 'static,
    ) -> AnyElement {
        let id = id.into();
        let pal = self.palette;

        if self.confirming.as_ref() != Some(&id) {
            return self
                .danger_pill(id.clone(), label)
                .on_click(cx.listener(move |this, _event, _window, cx| {
                    this.confirming = Some(id.clone());
                    cx.notify();
                }))
                .into_any_element();
        }

        let cancel = self
            .pill(SharedString::from(format!("{id}-cancel")), "Cancel", false)
            .on_click(cx.listener(|this, _event, _window, cx| {
                this.confirming = None;
                cx.notify();
            }));
        let yes = div()
            .id(SharedString::from(format!("{id}-yes")))
            .px_3()
            .py_1()
            .rounded_md()
            .cursor_pointer()
            .text_sm()
            .font_weight(gpui::FontWeight::MEDIUM)
            .bg(rgb(pal.danger))
            .text_color(rgb(0xffffff))
            .hover(|style| style.opacity(0.85))
            .child(label.to_owned())
            .on_click(cx.listener(move |this, _event, _window, cx| {
                this.confirming = None;
                confirmed(this, cx);
                cx.notify();
            }));

        div()
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .child(
                div()
                    .text_sm()
                    .text_color(rgb(pal.danger))
                    .child(question.to_owned()),
            )
            .child(cancel)
            .child(yes)
            .into_any_element()
    }

    /// A keyboard key, drawn as a small keycap.
    fn keycap(&self, label: &str) -> impl IntoElement {
        let pal = self.palette;

        div()
            .px_2()
            .py_0p5()
            .rounded_md()
            .border_1()
            .border_color(rgba(pal.keycap_border))
            .bg(rgba(pal.subtle))
            .text_xs()
            .text_color(rgb(pal.text_dim))
            .child(label.to_owned())
    }

    fn glyph(&self, path: &'static str, size: f32, color: u32) -> impl IntoElement {
        svg()
            .path(path)
            .size(px(size))
            .flex_shrink_0()
            .text_color(rgb(color))
    }

    /// A row of mutually exclusive choices.
    fn choices<E: IntoElement>(&self, pills: Vec<E>) -> AnyElement {
        div()
            .flex()
            .flex_row()
            .flex_wrap()
            .justify_end()
            .gap_2()
            .children(pills)
            .into_any_element()
    }

    // ---- Sidebar and header ----

    /// The page list: one heading per section, each page with its badge.
    fn sidebar(&self, cx: &mut Context<Self>) -> AnyElement {
        let pal = self.palette;
        let visible = self.nav.visible();
        let live = self.live_status();

        let mut column = div()
            .id("settings-sidebar")
            .flex()
            .flex_col()
            .flex_shrink_0()
            .w(px(self.layout.sidebar_width()))
            .h_full()
            .gap_0p5()
            .px_2()
            .py_3()
            .overflow_y_scroll()
            .bg(rgba(pal.sidebar))
            .border_r_1()
            .border_color(rgba(pal.divider));

        for section in Section::ALL {
            let pages: Vec<PageId> = PageId::in_section(section)
                .filter(|page| visible.contains(page))
                .collect();

            if pages.is_empty() {
                continue;
            }

            column = column
                .child(
                    div()
                        .px_2()
                        .pt_3()
                        .pb_1()
                        .text_xs()
                        .text_color(rgb(pal.text_faint))
                        .child(section.heading().to_uppercase()),
                )
                .children(pages.into_iter().map(|page| {
                    let value = badge(page, &self.settings, &live);

                    self.nav_item(page, value, cx)
                }));
        }

        if visible.is_empty() {
            column = column.child(
                div()
                    .px_2()
                    .py_2()
                    .text_sm()
                    .text_color(rgb(pal.text_faint))
                    .child("No matching settings"),
            );
        }

        column.into_any_element()
    }

    fn nav_item(&self, page: PageId, value: Option<String>, cx: &mut Context<Self>) -> AnyElement {
        let pal = self.palette;
        let selected = self.page() == page;
        let meta = page.meta();

        rounded_px(div(), 8.)
            .id(SharedString::from(format!("nav-{page:?}")))
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .px_2()
            .py(px(6.))
            .cursor_pointer()
            .text_sm()
            .when(selected, |this| {
                this.bg(rgb(pal.accent)).text_color(rgb(pal.on_accent))
            })
            .when(!selected, |this| {
                this.text_color(rgb(pal.text))
                    .hover(|style| style.bg(rgba(pal.hover)))
            })
            .child(self.glyph(
                page_icon(page),
                16.,
                if selected {
                    pal.on_accent
                } else {
                    pal.text_dim
                },
            ))
            .child(div().flex_1().min_w(px(0.)).truncate().child(meta.title))
            .children(value.map(|value| {
                div()
                    .flex_shrink_0()
                    .max_w(px(72.))
                    .truncate()
                    .text_xs()
                    .text_color(rgb(if selected {
                        pal.on_accent_dim
                    } else {
                        pal.text_faint
                    }))
                    .child(value)
            }))
            .on_click(cx.listener(move |this, _event, _window, cx| this.open_page(page, cx)))
            .into_any_element()
    }

    /// The open page's heading and blurb, with its badge on the right.
    fn page_header(&self, page: PageId) -> AnyElement {
        let pal = self.palette;
        let meta = page.meta();
        let value = badge(page, &self.settings, &self.live_status());

        div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap_4()
            .flex_shrink_0()
            .px_5()
            .pt_4()
            .pb_3()
            .border_b_1()
            .border_color(rgba(pal.divider))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .min_w(px(0.))
                    .gap_0p5()
                    .child(
                        div()
                            .text_base()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .child(meta.heading),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(pal.text_dim))
                            .child(meta.blurb),
                    ),
            )
            .children(value.map(|value| {
                div()
                    .flex_shrink_0()
                    .px_2()
                    .py_0p5()
                    .rounded_md()
                    .border_1()
                    .border_color(rgba(pal.keycap_border))
                    .bg(rgba(pal.subtle))
                    .text_xs()
                    .text_color(rgb(pal.accent_fg))
                    .child(value)
            }))
            .into_any_element()
    }

    /// "‹ All jobs  Backup / name" above a detail view; Backspace or Esc does the same.
    fn detail_crumb(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.page() != PageId::Backup {
            return None;
        }

        let name = self.backup_detail()?;
        let pal = self.palette;

        Some(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap_3()
                .flex_shrink_0()
                .px_5()
                .pt_3()
                .child(
                    self.pill(
                        SharedString::from("detail-back"),
                        "\u{2039} All jobs",
                        false,
                    )
                    .on_click(cx.listener(|this, _event, _window, cx| {
                        this.close_detail();
                        cx.notify();
                    })),
                )
                .child(
                    div()
                        .text_sm()
                        .text_color(rgb(pal.text_dim))
                        .child(format!("Backup / {name}")),
                )
                .into_any_element(),
        )
    }
}

/// A switch row bound to a boolean field of [`Settings`].
macro_rules! toggle_row {
    ($this:ident, $cx:ident, $id:literal, $label:expr, $hint:expr, $($field:tt)+) => {{
        let on = $this.settings.$($field)+;
        let control = $this.switch($id, on).on_click($cx.listener(|this, _event, _window, cx| {
            this.mutate(cx, |settings| settings.$($field)+ = !settings.$($field)+);
        }));

        $this.row($label, $hint, control)
    }};
}

/// Like [`toggle_row!`], with a badge next to the label.
macro_rules! toggle_row_badged {
    ($this:ident, $cx:ident, $id:literal, $label:expr, $badge:expr, $hint:expr, $($field:tt)+) => {{
        let on = $this.settings.$($field)+;
        let control = $this.switch($id, on).on_click($cx.listener(|this, _event, _window, cx| {
            this.mutate(cx, |settings| settings.$($field)+ = !settings.$($field)+);
        }));

        $this.row_with_badge($label, Some($badge), $hint, control)
    }};
}

/// `- value +` stepper bound to a `u32` field, moving by `$step` within the clamp in `sanitized`.
macro_rules! stepper_row {
    ($this:ident, $cx:ident, $id:literal, $label:expr, $hint:expr, $step:expr, $suffix:expr, $($field:tt)+) => {{
        let value = $this.settings.$($field)+;
        let pal = $this.palette;

        let minus = $this
            .pill(SharedString::from(concat!($id, "-minus")), "\u{2212}", false)
            .on_click($cx.listener(|this, _event, _window, cx| {
                this.mutate(cx, |settings| {
                    settings.$($field)+ = settings.$($field)+.saturating_sub($step)
                });
            }));
        let plus = $this
            .pill(SharedString::from(concat!($id, "-plus")), "+", false)
            .on_click($cx.listener(|this, _event, _window, cx| {
                this.mutate(cx, |settings| {
                    settings.$($field)+ = settings.$($field)+.saturating_add($step)
                });
            }));

        let control = div()
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .child(minus)
            .child(
                div()
                    .min_w(px(64.))
                    .flex()
                    .justify_center()
                    .text_sm()
                    .text_color(rgb(pal.text))
                    .child(format!("{value}{}", $suffix)),
            )
            .child(plus);

        $this.row($label, $hint, control)
    }};
}

// Pages come after the macros so they can use them.
mod android;
mod appearance;
mod awake;
mod backup;
mod files;
mod general;
mod global_keys;
mod history;
mod mouse_borders;
mod nexdesk;
mod patro;
mod plugins;
mod shortcut_keys;
mod slider;
mod storage;
mod text_extractor;
mod web;

impl Render for SettingsView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let pal = self.palette;
        let page = self.page();

        let content = match page {
            PageId::Appearance => self.appearance_page(cx),
            PageId::ColorPicker => self.color_picker_page(cx),
            PageId::Search => self.plugins_page(cx),
            PageId::Web => self.web_page(cx),
            PageId::MouseBorders => self.mouse_borders_page(cx),
            PageId::Awake => self.awake_page(cx),
            PageId::Patro => self.patro_page(cx),
            PageId::NexDesk => self.nexdesk_page(cx),
            PageId::Android => self.android_page(cx),
            PageId::TextExtractor => self.text_extractor_page(cx),
            PageId::Files => self.files_page(cx),
            PageId::History => self.history_page(cx),
            PageId::Backup => self.backup_page(cx),
            PageId::General => self.general_page(cx),
            PageId::Storage => self.storage_page(cx),
        };

        let pane = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w(px(0.))
            .h_full()
            .child(self.page_header(page))
            .children(self.detail_crumb(cx))
            .child(
                div()
                    .id(SharedString::from(format!("scroll-{page:?}")))
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h(px(0.))
                    .gap_4()
                    .px_5()
                    .py_4()
                    .overflow_y_scroll()
                    .children(content),
            );

        div()
            .flex()
            .flex_row()
            .size_full()
            .min_h(px(0.))
            .text_color(rgb(pal.text))
            .on_mouse_move(
                cx.listener(|this, event: &gpui::MouseMoveEvent, _window, cx| {
                    this.slider_mouse_move(event, cx);
                }),
            )
            .on_mouse_up(
                gpui::MouseButton::Left,
                cx.listener(|this, _event, _window, cx| this.end_drag(cx)),
            )
            .child(self.sidebar(cx))
            .child(pane)
    }
}

mod color_picker;

#[cfg(test)]
mod editor_tests {
    use super::*;
    use aujar_config::{Web, WebShortcut};

    fn existing() -> Vec<WebShortcut> {
        Web::suggested_shortcuts()
    }

    #[test]
    fn parses_a_shortcut_line() {
        let shortcut = parse_shortcut(
            "SO | Stack Overflow | https://stackoverflow.com/search?q=",
            &[],
            None,
        )
        .unwrap();

        assert_eq!(shortcut.keyword, "so");
        assert_eq!(shortcut.name, "Stack Overflow");
        assert_eq!(shortcut.url, "https://stackoverflow.com/search?q=");
    }

    #[test]
    fn a_url_may_contain_pipes_and_equals() {
        let shortcut =
            parse_shortcut("tr | Translate | https://x.test/?a=b|c&q=", &[], None).unwrap();

        assert_eq!(shortcut.url, "https://x.test/?a=b|c&q=");
    }

    #[test]
    fn rejects_bad_shortcuts() {
        assert!(parse_shortcut("only one part", &[], None).is_err());
        assert!(parse_shortcut("a | b", &[], None).is_err());
        assert!(parse_shortcut(" | Name | https://x.test/?q=", &[], None).is_err());
        assert!(parse_shortcut("two words | N | https://x.test/?q=", &[], None).is_err());
        assert!(parse_shortcut("waytoolongkeyword | N | https://x.test/?q=", &[], None).is_err());
        assert!(parse_shortcut("k | N | ftp://x.test/", &[], None).is_err());
        assert!(parse_shortcut("k | N | javascript:alert(1)", &[], None).is_err());
        assert!(parse_shortcut("k | N | https://x.test/a b", &[], None).is_err());
    }

    #[test]
    fn duplicate_keywords_are_refused_except_when_editing_that_one() {
        let list = existing();
        let github = list
            .iter()
            .position(|shortcut| shortcut.keyword == "gh")
            .unwrap();

        assert!(parse_shortcut("gh | Other | https://x.test/?q=", &list, None).is_err());
        assert!(parse_shortcut("GH | Other | https://x.test/?q=", &list, None).is_err());
        assert!(parse_shortcut("gh | GitHub 2 | https://x.test/?q=", &list, Some(github)).is_ok());
    }

    #[test]
    fn the_built_in_shortcuts_are_all_valid_and_unique() {
        let list = Web::suggested_shortcuts();

        assert!(list.len() >= 10);

        for (index, shortcut) in list.iter().enumerate() {
            let line = format!(
                "{} | {} | {}",
                shortcut.keyword, shortcut.name, shortcut.url
            );
            let others: Vec<_> = list
                .iter()
                .enumerate()
                .filter(|(other, _)| *other != index)
                .map(|(_, shortcut)| shortcut.clone())
                .collect();

            assert!(parse_shortcut(&line, &others, None).is_ok(), "{line}");
        }
    }

    #[test]
    fn masks_all_but_the_last_four() {
        assert_eq!(
            mask_text("abcdefgh"),
            "\u{2022}\u{2022}\u{2022}\u{2022}efgh"
        );
        assert_eq!(mask_text("abc"), "abc");
        assert!(valid_nepse_key("5aYZuryN.hXlFFefyZytA9JEjRhg1MgjGrUg5uShx"));
        assert!(!valid_nepse_key("bad key\nvalue"));
    }
}
