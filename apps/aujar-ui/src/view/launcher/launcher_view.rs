//! The launcher: a Spotlight-style search window with PowerToys-style
//! plugins, and settings shown inside it (Ctrl+, — see `settings.rs`).
//!
//! Design: the UI holds **no search logic**. A background thread (tokio) talks to the
//! daemon over IPC; the GPUI thread only renders state and forwards keystrokes.
//!
//! Keys: type to search, Left/Right/Home/End to edit, Up/Down/Tab to select, Enter to
//! launch, Ctrl+Enter to show a file in its folder, Ctrl+C to copy, Ctrl+L to look a word up,
//! Ctrl+K (or right-click) for the actions menu, Alt+1..9 to launch a row, Esc to clear/close.
//! Files can be dragged out of the window into other apps (Wayland). Input methods (IME, dead
//! keys, compose) work in the search field; see `ime.rs`.

use super::chips::{app_group, is_listing_query, scope_keeps};
use super::grid::apps_as_list;
use super::menu::ContextMenu;
use super::preview::Preview;
use super::scope::Quick;
use crate::bridge::UiRequest;
use crate::clips::ClipEntry;
use crate::model::{
    SECTION_COUNT, Section, define_query, definition_parts, is_dangerous, is_inert, section_of,
    suggestion_query, tool_settings_page,
};
use crate::settings_view::SettingsView;
use crate::support::files::open_path;
use crate::support::network;
use crate::support::time::now_ms;
use crate::support::web::{is_web_url, percent_encode, url_from_query, web_hit};
use crate::theme::Palette;
use crate::{keyword, lookahead, weather};
use aujar_config::{History, LauncherPosition, Settings};
use aujar_ipc::SearchHit;
use aujar_settings_model::PageId;
use gpui::{
    App, Bounds, ClipboardItem, Context, Entity, FocusHandle, Focusable, Pixels, ScrollHandle,
    Subscription, Window,
};
use std::{
    rc::Rc,
    sync::atomic::{AtomicBool, AtomicU64, Ordering},
    time::{Duration, Instant},
};

/// Window height; the card inside is content-sized and the rest is transparent.
pub const WINDOW_H: f32 = 640.0;
/// Re-asks per search (about 20 s), after which the placeholder stays.
pub const MAX_POLLS: u32 = 44;
/// Suggestion previews kept (one per query).
const LOOKAHEAD_CAPACITY: usize = 24;
/// How long the launcher takes to fade in and out (milliseconds), and how far it rises while
/// fading in (pixels). Turned off with `appearance.animations`.
pub const OPEN_MS: u64 = 150;
pub const CLOSE_MS: u64 = 110;
pub const OPEN_RISE: f32 = 6.0;

/// Fast at first, gentle at the end: `0.0 -> 0.0`, `1.0 -> 1.0`.
pub fn ease_out_cubic(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3)
}

/// Height of the search row (the pill and the round buttons), and the gap below it.
pub const ROW_H: f32 = 52.0;
pub const ROW_GAP: f32 = 8.0;

/// Height of the short results card (a notice or a few examples). The full card's height is a
/// setting (`appearance.height`, dragged at the card's bottom edge). The window is resized to
/// fit exactly, so no empty strip of window (and the shadow the compositor draws around it) is
/// left below the card.
pub const CARD_SHORT_H: f32 = 150.0;

/// The window height to open with: tall enough for the full card, so the first frame never
/// clips it before the window fits its content.
pub fn opening_height(settings: &Settings) -> f32 {
    (ROW_H + ROW_GAP + settings.appearance.height as f32).max(WINDOW_H)
}

/// Bumped each time the launcher opens, so a stale auto-close timer leaves a newer window alone.
pub static LAUNCHER_GENERATION: AtomicU64 = AtomicU64::new(0);
/// True while a launcher window exists (the clipboard watcher pauses then: `wl-paste` can steal
/// focus on GNOME/Wayland, which made the launcher close itself right after opening).
pub static LAUNCHER_ALIVE: AtomicBool = AtomicBool::new(false);
/// Until this time (ms since the epoch) focus loss may be caused by the compositor starting a
/// window move. The launcher is never reactivated during this interval; that steals user input.
pub static BLUR_IGNORE_UNTIL: AtomicU64 = AtomicU64::new(0);

/// Diagnostics at debug level: shown with `AUJAR_DEBUG=1` (as before), `RUST_LOG=debug`, or
/// `AUJAR_LOG_FILE=1 AUJAR_DEBUG=1` to keep them in a file.
pub fn debug(message: &str) {
    tracing::debug!("{message}");
}

pub fn ignore_blur_for(duration: Duration) {
    BLUR_IGNORE_UNTIL.fetch_max(now_ms() + duration.as_millis() as u64, Ordering::SeqCst);
}

/// "Suggestions" in the Files grid: how many of your most-opened recent files lead it.
const SUGGESTIONS_MAX: usize = 5;

pub struct LauncherView {
    pub query: String,
    /// Selection anchor and caret: byte offsets into `query`, always on character boundaries.
    /// They are equal when nothing is selected.
    pub anchor: usize,
    pub cursor: usize,
    /// Undo/redo snapshots of `(query, anchor, cursor)`.
    pub undo: Vec<(String, usize, usize)>,
    pub redo: Vec<(String, usize, usize)>,
    /// Set while the left mouse button is held after pressing inside the search field.
    pub drag_anchor: Option<usize>,
    /// Text an input method is still composing: a byte range of `query`, shown underlined and
    /// not searched until it is committed.
    pub marked: Option<std::ops::Range<usize>>,
    /// Where the caret was last painted, for the input method's candidate window.
    pub caret_bounds: std::rc::Rc<std::cell::Cell<Option<Bounds<Pixels>>>>,
    pub results: Vec<SearchHit>,
    /// Section of each result, same length as `results`.
    pub sections: Vec<Section>,
    /// Everything the last search returned, before the chip filter (same lengths as each other).
    pub all_hits: Vec<SearchHit>,
    pub all_sections: Vec<Section>,
    /// The chip under the search field that narrows the results; `None` is "All".
    pub chip: Option<Section>,
    /// The group chip of the Applications grid; `None` is "All".
    pub group: Option<String>,
    /// The round button whose scope is on. It stays on while you type: the text then searches
    /// inside it (Spotlight's Applications, Files, Actions and Clipboard views).
    pub scope: Option<Quick>,
    /// The file-type chip of the Files view (`pdf`, `image`, ...); `None` is "All".
    pub file_kind: Option<&'static str>,
    /// The folder being browsed (a double-click on a folder); the Files view lists its contents.
    pub folder: Option<std::path::PathBuf>,
    /// A result to select once the next results arrive (the folder you just came up from).
    pub reselect: Option<String>,
    /// How far a long listing has loaded (more comes as you scroll).
    pub paging: super::paging::Paging,
    /// F2 / Rename: the search field holds the new name until Enter or Esc.
    pub renaming: Option<super::file_actions::Renaming>,
    /// How many tiles at the front of the Files grid are "Suggestions".
    pub suggested: usize,
    /// The launcher is fading out; its window goes when the fade is done.
    pub closing: bool,
    /// The height the window was last resized to.
    pub window_h: f32,
    /// The width the window was last resized to (wider while settings are shown).
    pub window_w: f32,
    /// The settings panel, while settings are shown in place of the results (Ctrl+,).
    pub settings_panel: Option<Entity<SettingsView>>,
    /// Keeps the launcher listening to the panel's changes (live restyle).
    pub settings_events: Option<Subscription>,
    /// An edge of the launcher is being dragged to resize it.
    pub resize: Option<aujar_settings_model::ResizeDrag>,
    /// The results card's height, fitted to what it shows (see `fit`).
    pub fit: super::fit::CardFit,
    /// Previews of suggestions (`weather Pokhara`), searched in the background.
    pub lookahead: lookahead::Lookahead,
    /// A keyword typed as a token (`weather `): its word is not in the field any more.
    pub keyword: Option<keyword::Token>,
    /// The weather shown now and when it appeared (rain and snow gather from then).
    pub weather_since: Option<(String, Instant)>,
    /// The weather simulation running over the card (see `weather`).
    pub live_weather: weather::SharedWeather,
    /// The divider between the results and the preview pane is being dragged.
    pub split: Option<aujar_settings_model::SplitDrag>,
    /// A quick setting changed and the results are fetched again shortly.
    pub quick_refreshing: bool,
    /// The "..." menu is open.
    pub more: bool,
    /// The tips panel replaces the results.
    pub tips: bool,
    /// Index of each result among the list's child elements (section headers count).
    row_index: Vec<usize>,
    pub scroll: ScrollHandle,
    /// Scroll position of the preview pane (reset whenever the selection changes).
    pub preview_scroll: ScrollHandle,
    /// Where the pointer is over the quote chart (0..1 across and down), while it is over it.
    pub quote_hover: Option<(f32, f32)>,
    /// The quote chart's zoomed or panned view, with the plot it belongs to
    /// ([`crate::quote_plot::Nav::key`]); `None` is the opening view.
    pub quote_view: Option<(String, crate::quote_zoom::View)>,
    /// A drag across the quote chart under way.
    pub quote_drag: Option<crate::quote_zoom::Drag>,
    /// The bar under the quote chart is being dragged (resizing the plot).
    pub chart_drag: Option<crate::quote_resize::ChartDrag>,
    /// The preview pane fills the card: the results list is hidden (the arrow keys still move
    /// through it).
    pub preview_full: bool,
    /// A NEPSE news item opened from the selected card ([`crate::news_detail`]).
    pub news_detail: Option<crate::news_detail::NewsDetail>,
    /// The BS month the Nepali date preview shows, once moved with its arrows; `None` is the
    /// month of the selected answer.
    pub bs_month: Option<(i32, u8)>,
    /// The day picked on the Nepali calendar (its day panel); `None` is the answer's day.
    pub bs_day: Option<(i32, u8, u8)>,
    /// The Nepali calendar's "go to a date" panel, while open.
    pub bs_jump: Option<super::patro_jump::Jump>,
    /// Your events and notes, read once per result shown (changes here read them again).
    pub patro_notes: std::cell::RefCell<Option<aujar_nepali_date::notes::Notes>>,
    /// Hamro Patro's festivals of the BS months shown so far, while the launcher runs.
    pub patro:
        std::cell::RefCell<std::collections::HashMap<(i32, u8), super::nepali_calendar::Patro>>,
    /// The PDF pages and copied text of the previewed file.
    pub(crate) file_view: Option<super::file_view::FileView>,
    pub selected: usize,
    pub status: Option<String>,
    /// A hint (not an error), shown dimmed.
    pub notice: Option<String>,
    /// Id of a dangerous result that is waiting for a second Enter.
    pub confirming: Option<String>,
    /// A delete waiting for its confirmation on the red bar (`confirm`).
    pub pending_delete: Option<super::confirm::PendingDelete>,
    pub preview: Option<Preview>,
    /// The preview's text as selectable (and for a clipboard entry editable) text areas.
    pub preview_text: Option<super::preview_text::PreviewText>,
    /// Ctrl+F: the find bar over the preview's text.
    pub find: Option<super::preview_text::Find>,
    /// The vault entry in the preview pane, and the question for the master password.
    pub(super) secrets: super::secrets::Secrets,
    /// The password generator, once its result was selected.
    pub(super) new_password: Option<super::new_password::NewPassword>,
    pub menu: Option<ContextMenu>,
    pub settings: Settings,
    pub palette: Palette,
    pub history: History,
    /// File history from the daemon (`kind:recent`), for the empty launcher.
    pub recent_files: Vec<SearchHit>,
    /// Snapshot of the clipboard history taken when the launcher opened (newest first).
    pub clips: Vec<ClipEntry>,
    /// Clipboard entries marked for a group delete (Ctrl/Shift+click, Shift+Up/Down), by text:
    /// indices move when the list changes.
    pub clip_marks: Vec<String>,
    pub requests: async_channel::Sender<UiRequest>,
    pub focus_handle: FocusHandle,
    /// Window position when the launcher opened, and the latest one (whole pixels), used to
    /// remember where you moved it. Only tracked where the app can place windows (not Wayland).
    pub first_origin: Option<(i32, i32)>,
    pub last_origin: Option<(i32, i32)>,
}

/// Wayland compositors decide where windows go and never tell the app where they are, so a
/// position can be set and read back on X11 only. Dragging a window works on both.
pub fn can_place_windows() -> bool {
    std::env::var_os("WAYLAND_DISPLAY").is_none()
}

impl Drop for LauncherView {
    /// Save the position the launcher was left at, when it should reopen there.
    fn drop(&mut self) {
        let remember = self.settings.appearance.launcher_position == LauncherPosition::Remember;

        if !remember || self.first_origin == self.last_origin {
            return;
        }

        if let Some(origin) = self.last_origin {
            let mut settings = Settings::load_or_default();

            settings.appearance.launcher_origin = Some(origin);

            let _ = settings.save();
        }
    }
}

/// Longest query accepted, in characters.
pub const MAX_QUERY_CHARS: usize = 300;

impl LauncherView {
    pub fn new(
        requests: async_channel::Sender<UiRequest>,
        settings: Settings,
        clips: Vec<ClipEntry>,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut view = Self {
            query: String::new(),
            anchor: 0,
            cursor: 0,
            undo: Vec::new(),
            redo: Vec::new(),
            drag_anchor: None,
            marked: None,
            caret_bounds: Default::default(),
            results: Vec::new(),
            sections: Vec::new(),
            all_hits: Vec::new(),
            all_sections: Vec::new(),
            chip: None,
            group: None,
            scope: None,
            file_kind: None,
            folder: None,
            reselect: None,
            paging: Default::default(),
            renaming: None,
            suggested: 0,
            closing: false,
            window_h: opening_height(&settings),
            window_w: settings.appearance.width as f32,
            settings_panel: None,
            settings_events: None,
            resize: None,
            fit: super::fit::CardFit::default(),
            lookahead: lookahead::Lookahead::new(LOOKAHEAD_CAPACITY),
            keyword: None,
            weather_since: None,
            live_weather: Rc::default(),
            split: None,
            quick_refreshing: false,
            more: false,
            tips: false,
            row_index: Vec::new(),
            scroll: ScrollHandle::new(),
            preview_scroll: ScrollHandle::new(),
            quote_hover: None,
            quote_view: None,
            quote_drag: None,
            chart_drag: None,
            preview_full: false,
            news_detail: None,
            bs_month: None,
            bs_day: None,
            bs_jump: None,
            patro_notes: Default::default(),
            patro: Default::default(),
            file_view: None,
            selected: 0,
            status: None,
            notice: None,
            confirming: None,
            pending_delete: None,
            preview: None,
            preview_text: None,
            find: None,
            secrets: Default::default(),
            new_password: None,
            menu: None,
            palette: Palette::from_settings(&settings),
            history: History::load_or_default(),
            recent_files: Vec::new(),
            settings,
            clips,
            clip_marks: Vec::new(),
            requests,
            focus_handle: cx.focus_handle(),
            first_origin: None,
            last_origin: None,
        };

        view.show_empty_state();

        view
    }

    pub fn request_search(&mut self) {
        self.selected = 0;
        self.status = None;
        self.notice = None;
        self.confirming = None;
        self.menu = None;
        self.drop_question();

        let query = self.search_text();

        if query.trim().is_empty() {
            self.clip_marks.clear();
            self.chip = None;
            self.show_empty_state();
            return;
        }

        if let Some(filter) = self.clip_filter() {
            self.show_clips(&filter);
            return;
        }

        // Marks belong to the clipboard view.
        self.clip_marks.clear();

        // Notes and passwords are looked up here: the daemon (and its online lookups) must not
        // see what is typed after `note` or `pw`.
        if self.keep_query(&query).is_some() {
            self.paging.started(&query, 0);
            self.set_results(Vec::new());
            return;
        }

        let limit = super::paging::first_limit(&query);

        self.paging.started(&query, limit);

        let _ = self.requests.try_send(UiRequest::Search {
            query,
            attempt: 0,
            limit,
        });
    }

    pub fn install(&mut self, hits: Vec<SearchHit>, sections: Vec<Section>) {
        self.all_hits = hits.clone();
        self.all_sections = sections.clone();

        // A chip that the new results no longer have falls back to "All".
        let chip_gone = self.chip.is_some_and(|chip| {
            !self
                .all_hits
                .iter()
                .any(|hit| section_of(&hit.kind) == chip)
        });

        if chip_gone {
            self.chip = None;
        }

        let (hits, sections): (Vec<SearchHit>, Vec<Section>) = match self.chip {
            None => (hits, sections),
            Some(chip) => hits
                .into_iter()
                .zip(sections)
                .filter(|(hit, _)| section_of(&hit.kind) == chip)
                .unzip(),
        };

        // The Applications grid has its own group chips.
        let grid = self.is_grid_list(&self.all_hits);
        let group_gone = !grid
            || self.group.as_ref().is_some_and(|group| {
                !self
                    .all_hits
                    .iter()
                    .any(|hit| app_group(hit) == Some(group.as_str()))
            });

        if group_gone {
            self.group = None;
        }

        let (hits, sections): (Vec<SearchHit>, Vec<Section>) = match &self.group {
            None => (hits, sections),
            Some(group) => hits
                .into_iter()
                .zip(sections)
                .filter(|(hit, _)| app_group(hit) == Some(group.as_str()))
                .unzip(),
        };

        // The Files grid leads with the recent files you open most from here ("Suggestions").
        let files_grid = self.is_files_grid(&self.all_hits);
        // The Applications grid, like Spotlight's, has a row of the ones you open most above
        // all of them (they stay in the full list too), while nothing narrows it down.
        let frequent_apps = grid
            && !apps_as_list()
            && self.group.is_none()
            && self.query.trim().is_empty()
            && !hits.is_empty();
        // A folder's contents stay A to Z, folders first: no "Suggestions" up front.
        let (hits, sections, suggested): (Vec<SearchHit>, Vec<Section>, usize) = if frequent_apps {
            let count = |index: usize| self.history.count_of(&hits[index].id);
            let mut leading: Vec<usize> =
                (0..hits.len()).filter(|&index| count(index) > 0).collect();

            leading.sort_by_key(|&index| std::cmp::Reverse(count(index)));
            leading.truncate(self.grid_cols());

            let order: Vec<usize> = leading.iter().copied().chain(0..hits.len()).collect();

            (
                order.iter().map(|&index| hits[index].clone()).collect(),
                order.iter().map(|&index| sections[index]).collect(),
                leading.len(),
            )
        } else if files_grid && self.folder.is_none() {
            let count = |index: usize| self.history.count_of(&hits[index].id);
            let mut leading: Vec<usize> =
                (0..hits.len()).filter(|&index| count(index) > 0).collect();

            leading.sort_by_key(|&index| std::cmp::Reverse(count(index)));
            leading.truncate(SUGGESTIONS_MAX);

            let mut order = leading.clone();

            order.extend((0..hits.len()).filter(|index| !leading.contains(index)));

            (
                order.iter().map(|&index| hits[index].clone()).collect(),
                order.iter().map(|&index| sections[index]).collect(),
                leading.len(),
            )
        } else {
            (hits, sections, 0)
        };

        self.suggested = suggested;

        self.request_file_thumbs(&hits);

        // Where each result sits among the list's children: a header precedes each section of
        // the list. The grids count their own rows (see `grid_layout_rows`).
        let mut row_index = Vec::with_capacity(sections.len());
        let mut headers = 0;
        let mut previous = None;

        for (index, section) in sections.iter().enumerate() {
            if previous != Some(*section) {
                headers += 1;
                previous = Some(*section);
            }

            row_index.push(index + headers);
        }

        self.results = hits;
        self.sections = sections;
        self.row_index = row_index;

        if self.grid_active() {
            self.sync_grid_rows();
        }
        self.selected = 0;

        // Coming up out of a folder selects that folder.
        if let Some(id) = self.reselect.take()
            && let Some(index) = self.results.iter().position(|hit| hit.id == id)
        {
            self.selected = index;
        }

        self.confirming = None;
        self.refresh_preview();

        // A further page of a listing keeps the scroll position (see `add_page`).
        if !self.paging.keeps_scroll() {
            self.scroll_to_selected();
        }
    }

    pub fn scroll_to_selected(&self) {
        if let Some(index) = self.row_index.get(self.selected) {
            // Show the section header too when the first result of a section is selected.
            let first_of_section = self
                .selected
                .checked_sub(1)
                .is_none_or(|before| self.sections[before] != self.sections[self.selected]);

            // Row 0 has no header above it (the Applications grid has no section headers).
            self.scroll.scroll_to_item(if first_of_section {
                index.saturating_sub(1)
            } else {
                *index
            });
        }
    }

    /// Scroll the preview pane by `delta` pixels (positive is down), within its content.
    /// A suggestion is selected: look its query up in the background for the preview.
    pub fn look_ahead(&mut self) {
        if !self.settings.appearance.show_preview {
            return;
        }

        let Some(query) = self
            .results
            .get(self.selected)
            .filter(|hit| hit.kind == "suggestion")
            .and_then(|hit| suggestion_query(&hit.id))
            .map(str::to_owned)
        else {
            return;
        };

        if self.lookahead.begin(&query) {
            let _ = self
                .requests
                .try_send(UiRequest::Lookahead { query, attempt: 0 });
        }
    }

    /// Count the grid's rows again (after new results, or a resize changed the columns).
    pub fn sync_grid_rows(&mut self) {
        let rows = self.grid_layout_rows();

        if rows != self.row_index {
            self.row_index = rows;
        }
    }

    /// Add the UI-side results (settings, web), group into sections and cap each section.
    pub fn set_results(&mut self, hits: Vec<SearchHit>) {
        self.install_results(hits);
    }

    /// A bigger page of the same listing: the same selection and scroll position, so the rows
    /// simply continue below.
    pub fn add_page(&mut self, hits: Vec<SearchHit>) {
        let offset = self.scroll.offset();

        self.reselect = self.results.get(self.selected).map(|hit| hit.id.clone());
        self.paging.keep_scroll(true);
        self.install_results(hits);
        self.paging.keep_scroll(false);
        self.scroll.set_offset(offset);
    }

    fn install_results(&mut self, mut hits: Vec<SearchHit>) {
        let query = self.search_text().trim().to_owned();
        let lower = query.to_lowercase();
        let is_shell = query.starts_with('>');

        // `:fire` and `;sig` are pickers of their own: only their results, every one of them.
        let picker = self.picker_hits(&query);

        // Inside a scope the list is the whole point: no web row, no top hit, no section caps.
        let listing = self.scope.is_some() || is_listing_query(&lower) || picker.is_some();

        if let Some(picker) = picker {
            hits = picker;
        }

        if let Some(scope) = self.scope {
            hits.retain(|hit| scope_keeps(scope, &hit.kind));
        }

        // Files deleted or moved since the daemon last indexed them are not offered. Not
        // checked on a network location: the daemon has just listed it, and every check there
        // would wait on the network.
        let mounts = network::mounts_dir();

        hits.retain(|hit| {
            super::folders::file_path(hit).is_none_or(|path| {
                mounts.as_deref().is_some_and(|root| path.starts_with(root))
                    || path.symlink_metadata().is_ok()
            })
        });

        // Network locations by a readable name ("media on nas") and their protocol.
        for hit in hits.iter_mut().filter(|hit| hit.kind == "folder") {
            let Some(path) =
                super::folders::file_path(hit).filter(|path| network::is_location(path))
            else {
                continue;
            };

            hit.title = super::folders::folder_label(&path);
            hit.subtitle = Some(format!(
                "Network location \u{b7} {}",
                network::protocol_name(network::location_scheme(&path))
            ));
        }

        // The Network chip: the page's own tiles, and a hint for what to type.
        if self.on_network_page() {
            let (page, hint) = self.network_page_hits();

            hits = page;
            self.notice = hint;
        }

        // An empty folder (or nothing in it matching) says so instead of a blank card.
        if self.folder.is_some() && hits.is_empty() {
            let filtered = !self.query.trim().is_empty() || self.file_kind.is_some();

            self.notice = Some(
                if filtered {
                    "Nothing in this folder matches"
                } else {
                    "This folder is empty (hidden files aren't shown)"
                }
                .to_owned(),
            );
        }

        // Every settings page answers to its name and keywords (`android`, `appearance`).
        if !is_shell && !listing && self.keyword.is_none() {
            for page in settings_pages_for(&lower) {
                let id = format!("tool:settings:{}", page.key());

                if !hits.iter().any(|hit| hit.id == id) {
                    let meta = page.meta();

                    hits.push(SearchHit {
                        id,
                        title: format!("{} settings", meta.title),
                        subtitle: Some(meta.blurb.to_owned()),
                        kind: "tool".to_owned(),
                        score: 1500,
                        icon: None,
                        detail: None,
                        weather: None,
                        quote: None,
                    });
                }
            }
        }

        // A server address (`smb://nas/media`, `sftp://pi`): connect, then browse it here.
        if !is_shell
            && !listing
            && let Some((address, protocol)) = network::server_address(&query)
        {
            hits.push(network::connect_hit(&address, protocol));
        }

        // `network`, `server`: the addresses to type (as the file manager lists them), and the
        // locations connected now.
        if !is_shell
            && !listing
            && lower.len() >= 3
            && ["network", "servers", "connect to server"]
                .iter()
                .any(|word| word.starts_with(&lower))
        {
            let connected = network::connected();

            if let Some(mounts) = network::mounts_dir().filter(|_| !connected.is_empty()) {
                hits.push(SearchHit {
                    id: format!("files:open:{}", mounts.display()),
                    title: "Network Locations".to_owned(),
                    subtitle: Some(match connected.len() {
                        1 => "1 connected".to_owned(),
                        count => format!("{count} connected"),
                    }),
                    kind: "folder".to_owned(),
                    score: 1_600,
                    icon: None,
                    detail: Some(format!(
                        "caption:{}",
                        crate::support::files::items_label(connected.len() as u64)
                    )),
                    weather: None,
                    quote: None,
                });
            }

            for scheme in network::offered() {
                hits.push(SearchHit {
                    id: format!("suggest:server:{scheme}://"),
                    title: format!("Connect to {}", network::protocol_name(scheme)),
                    subtitle: Some(format!("{scheme}://")),
                    kind: "suggestion".to_owned(),
                    score: 1_000,
                    icon: None,
                    detail: None,
                    weather: None,
                    quote: None,
                });
            }
        }

        if !is_shell && lower.len() >= 3 && "aujar settings preferences".contains(&lower) {
            hits.push(SearchHit {
                id: "ui:settings".to_owned(),
                title: "Aujar Settings".to_owned(),
                subtitle: Some("Appearance, plugins and web search".to_owned()),
                kind: "action".to_owned(),
                score: 0,
                icon: None,
                detail: None,
                weather: None,
                quote: None,
            });
        }

        if !is_shell && !listing && !query.is_empty() {
            let engine = self.settings.web.engine;
            let mut web = Vec::new();

            if let Some(url) = url_from_query(&query) {
                web.push(web_hit(format!("Open {query}"), url.clone(), url));
            }

            // `g rust lifetimes`, `yt lofi`, ... and `? anything` for the default engine.
            if let Some((keyword, rest)) = query.split_once(char::is_whitespace) {
                let rest = rest.trim();

                if !rest.is_empty() {
                    if keyword == "?" {
                        web.push(web_hit(
                            format!("Search {} for \u{201c}{rest}\u{201d}", engine.name()),
                            "Default search engine".to_owned(),
                            format!("{}{}", engine.url(), percent_encode(rest)),
                        ));
                    } else if let Some(shortcut) = self
                        .settings
                        .web
                        .shortcuts
                        .iter()
                        .find(|shortcut| shortcut.keyword.eq_ignore_ascii_case(keyword))
                    {
                        web.push(web_hit(
                            format!("Search {} for \u{201c}{rest}\u{201d}", shortcut.name),
                            format!("Shortcut `{}`", shortcut.keyword),
                            format!("{}{}", shortcut.url, percent_encode(rest)),
                        ));
                    }
                }
            }

            web.push(web_hit(
                format!("Search {} for \u{201c}{query}\u{201d}", engine.name()),
                "Opens your default browser".to_owned(),
                format!("{}{}", engine.url(), percent_encode(&query)),
            ));

            hits.extend(web);
        }

        // Stable sort: sections in display order; inside a section, things you launch often
        // float up (a nudge, not an override of the daemon's ranking).
        let history = &self.history;

        hits.sort_by_key(|hit| {
            // A listing keeps the daemon's order (A to Z); usage must not reshuffle it.
            let boost = if listing {
                0
            } else {
                150 * history.count_of(&hit.id).min(5)
            };

            (
                section_of(&hit.kind) as usize,
                std::cmp::Reverse(hit.score + boost),
            )
        });

        let apps_cap = self.settings.appearance.max_results as usize;
        let mut counts = [0usize; SECTION_COUNT];

        hits.retain(|hit| {
            let section = section_of(&hit.kind);
            let cap = if listing {
                // A listing is the whole point of the query: the daemon already limits it.
                usize::MAX
            } else {
                match section {
                    Section::Answer => 2,
                    Section::Emoji | Section::Snippets => 40,
                    Section::Notes | Section::Vault => usize::MAX,
                    Section::Lookup => 6,
                    Section::Suggestions => 8,
                    Section::Windows => 8,
                    Section::Applications => apps_cap,
                    Section::Commands => 4,
                    Section::Files => apps_cap.min(6),
                    Section::Web => 3,
                    Section::Recent
                    | Section::RecentFiles
                    | Section::Frequent
                    | Section::TopHit
                    | Section::Clipboard => usize::MAX,
                }
            };

            counts[section as usize] += 1;
            counts[section as usize] <= cap
        });

        let mut sections: Vec<Section> = hits.iter().map(|hit| section_of(&hit.kind)).collect();

        // Top Hit (like Spotlight): one strong application/command match, shown first.
        // Skipped when there is an Answer: that already is the top result.
        if !listing && !sections.contains(&Section::Answer) {
            let best = hits
                .iter()
                .enumerate()
                .filter(|(index, hit)| {
                    matches!(sections[*index], Section::Applications | Section::Commands)
                        && hit.score >= 600
                })
                .max_by_key(|(_, hit)| hit.score)
                .map(|(index, _)| index);

            if let Some(position) = best {
                let hit = hits.remove(position);
                sections.remove(position);

                let slot = sections
                    .iter()
                    .take_while(|section| (**section as usize) < Section::TopHit as usize)
                    .count();

                hits.insert(slot, hit);
                sections.insert(slot, Section::TopHit);
            }
        }

        self.install(hits, sections);
        self.status = None;
    }

    /// The emoji picker's or the snippets' results, when the query asks for one of them
    /// (never inside a folder or a scope, where the query filters what is listed).
    fn picker_hits(&self, query: &str) -> Option<Vec<SearchHit>> {
        if let Some(keep) = self.keep_query(query) {
            return Some(crate::support::keep::hits(keep, &self.settings.plugins));
        }

        if self.folder.is_some() || self.scope.is_some() || self.keyword.is_some() {
            return None;
        }

        let plugins = &self.settings.plugins;

        if plugins.snippets
            && let Some(typed) = crate::support::snippets::query(query)
        {
            return Some(crate::support::snippets::hits(
                &self.settings.snippets,
                typed,
            ));
        }

        if plugins.emoji
            && let Some(term) = crate::support::emoji::query(query)
        {
            return Some(crate::support::emoji::hits(term));
        }

        None
    }

    /// A single click on a row or tile: select it and show its preview; nothing opens.
    pub fn select_row(&mut self, index: usize, cx: &mut Context<Self>) {
        if index >= self.results.len() {
            return;
        }

        if self.selected != index {
            self.selected = index;
            self.confirming = None;
            self.refresh_preview();
        }

        cx.notify();
    }

    pub fn move_selection(&mut self, delta: isize, cx: &mut Context<Self>) {
        let len = self.results.len() as isize;

        if len > 0 {
            self.selected = (self.selected as isize + delta).rem_euclid(len) as usize;
            self.confirming = None;
            self.refresh_preview();
            self.scroll_to_selected();
            cx.notify();
        }
    }

    /// What Ctrl+C copies for a result: a path, a URL, a clipboard entry or the answer.
    pub fn copy_text(&self, hit: &SearchHit) -> String {
        if let Some(path) = hit.id.strip_prefix("files:open:") {
            return path.to_owned();
        }

        if let Some(url) = hit.id.strip_prefix("url:") {
            return url.to_owned();
        }

        if let Some(address) = network::address_of(hit) {
            return address.to_owned();
        }

        if let Some(clip) = hit
            .id
            .strip_prefix("clip:")
            .and_then(|index| index.parse::<usize>().ok())
            .and_then(|index| self.clips.get(index))
        {
            return clip.text.clone();
        }

        match hit.kind.as_str() {
            "note" => hit.detail.clone().unwrap_or_else(|| hit.title.clone()),
            "definition" => match hit.detail.as_deref().map(definition_parts) {
                Some((first, _)) if !first.is_empty() => format!("{}: {first}", hit.title),
                _ => hit.title.clone(),
            },
            "weather" | "stock" | "sports" => match &hit.subtitle {
                Some(subtitle) => format!("{} \u{2014} {subtitle}", hit.title),
                None => hit.title.clone(),
            },
            _ => hit.title.clone(),
        }
    }

    /// Ctrl+B (Spotlight's Cmd+B): search the web for the query, whatever is selected.
    pub fn open_web_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let url = self
            .results
            .iter()
            .rev()
            .find(|hit| hit.kind == "web")
            .and_then(|hit| hit.id.strip_prefix("url:"))
            .filter(|url| is_web_url(url))
            .map(str::to_owned);

        if let Some(url) = url {
            cx.open_url(&url);
            self.close(window, cx);
        }
    }

    /// Replace the whole query (used by Look Up) and search for it.
    pub fn set_query(&mut self, text: &str, cx: &mut Context<Self>) {
        let text: String = text.chars().take(MAX_QUERY_CHARS).collect();

        self.snapshot();
        // The whole query is replaced: a keyword in it becomes a token again in `edited`.
        self.keyword = None;
        self.query = text;
        self.cursor = self.query.len();
        self.anchor = self.cursor;
        self.edited(cx);
    }

    /// Ctrl+L (Spotlight's Cmd+L): define the selected text, else the query, else the word in
    /// the selected result's title.
    pub fn look_up(&mut self, cx: &mut Context<Self>) {
        // The dictionary is online: no word of a note or a vault entry goes there.
        if self.private_selected() {
            return;
        }

        let selected = if self.has_selection() {
            self.selected_text().to_owned()
        } else {
            String::new()
        };
        let title = self
            .results
            .get(self.selected)
            .map(|hit| hit.title.clone())
            .unwrap_or_default();

        match define_query(&[selected.as_str(), self.query.as_str(), title.as_str()]) {
            Some(query) => self.set_query(&query, cx),
            None => {
                self.notice = Some("Select or type a word first, then press Ctrl+L.".to_owned());
                cx.notify();
            }
        }
    }

    /// A note or a vault entry is selected.
    fn private_selected(&self) -> bool {
        self.results
            .get(self.selected)
            .is_some_and(|hit| matches!(hit.kind.as_str(), "note" | "secret"))
    }

    /// Whether a dictionary word is available for the selected result (menu entry).
    pub fn can_look_up(&self) -> bool {
        let title = self
            .results
            .get(self.selected)
            .map(|hit| hit.title.as_str())
            .unwrap_or("");

        self.settings.plugins.dictionary
            && !self.private_selected()
            && define_query(&[self.query.as_str(), title]).is_some()
    }

    /// Remember a launch so it shows up under Recent and ranks a little higher next time.
    fn record_launch(&mut self, hit: &SearchHit) {
        let recordable = matches!(
            hit.kind.as_str(),
            "application" | "file" | "folder" | "system" | "action"
        );

        if recordable && !is_dangerous(&hit.id) {
            self.history.record(
                &hit.id,
                &hit.title,
                hit.subtitle.as_deref(),
                &hit.kind,
                hit.icon.as_deref(),
            );

            let _ = self.history.save();
        }
    }

    /// Enter (or Ctrl+Enter when `reveal` is set: show a file in its folder).
    pub fn launch_selected(&mut self, reveal: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(hit) = self.results.get(self.selected).cloned() else {
            return;
        };

        if is_inert(&hit.kind) {
            return;
        }

        // An Aujar settings page (`backup` → Backup settings) opens right here.
        if hit.kind == "tool"
            && let Some(page) = tool_settings_page(&hit.id)
        {
            self.enter_settings(PageId::from_key(page), window, cx);
            return;
        }

        // A suggestion is a query to try: it goes into the search field.
        if hit.kind == "suggestion" {
            if let Some(query) = suggestion_query(&hit.id) {
                self.set_query(query, cx);
            }

            return;
        }

        if is_dangerous(&hit.id) && self.confirming.as_deref() != Some(hit.id.as_str()) {
            self.confirming = Some(hit.id);
            cx.notify();
            return;
        }

        // Your events and notes on the Nepali calendar: saved, or shown, right here.
        if hit.id.starts_with("nepnote:") {
            self.patro_enter(&hit, cx);
            return;
        }

        // Notes and passwords: before `record_launch`, so nothing of them is remembered.
        if matches!(hit.kind.as_str(), "note" | "secret") {
            self.keep_enter(&hit, window, cx);
            return;
        }

        self.record_launch(&hit);

        match hit.kind.as_str() {
            // Calculations are not launchable: copy the answer instead. The UI process stays
            // alive, so it keeps owning the Wayland clipboard after the window closes.
            "calculation" => {
                // A Nepali date copies the date itself (`2082-08-27`), not the sentence.
                let answer = hit.id.strip_prefix("nepdate:").unwrap_or(&hit.title);

                cx.write_to_clipboard(ClipboardItem::new_string(answer.to_owned()));
            }
            "emoji" => {
                if let Some(character) = crate::support::emoji::character(&hit.id) {
                    cx.write_to_clipboard(ClipboardItem::new_string(character.to_owned()));
                }
            }
            // A snippet: its text, with `{date}`, `{clipboard}`... filled in now.
            "snippet" => {
                if let Some(snippet) =
                    crate::support::snippets::find(&self.settings.snippets, &hit.id)
                {
                    let clipboard = cx
                        .read_from_clipboard()
                        .and_then(|item| item.text())
                        .unwrap_or_default();
                    let fill = crate::support::snippets::Fill::now(clipboard);

                    cx.write_to_clipboard(ClipboardItem::new_string(
                        crate::support::snippets::expand(&snippet.text, &fill),
                    ));
                }
            }
            "clip" => match (reveal, self.clip_path(&hit)) {
                // "Show in Folder" on a picture or copied files.
                (true, Some(path)) => open_path(path.parent().unwrap_or(&path)),
                _ => cx.write_to_clipboard(self.clipboard_item_for(&hit)),
            },
            "web" => {
                if let Some(url) = hit.id.strip_prefix("url:").filter(|url| is_web_url(url)) {
                    cx.open_url(url);
                }
            }
            // The "Aujar Settings" result: settings open right here.
            "action" => {
                self.enter_settings(None, window, cx);
                return;
            }
            // A folder opens right here, like in a file manager (Shift+Enter: the file manager).
            "folder" if !reveal && self.open_folder_hit(&hit, cx) => return,
            // A server address: connected, then browsed right here.
            "network" => {
                if let Some(address) = crate::support::network::address_of(&hit) {
                    self.connect_network(address.to_owned(), cx);
                } else if let Some(prefix) = super::network_page::new_connection_prefix(&hit) {
                    // A protocol tile: its prefix in the field, the server is typed after it.
                    self.set_query(prefix, cx);
                }

                return;
            }
            "file" | "folder" if reveal => {
                if let Some(path) = hit.id.strip_prefix("files:open:") {
                    let _ = self
                        .requests
                        .try_send(UiRequest::Execute(format!("files:reveal:{path}")));
                }
            }
            _ => {
                let _ = self.requests.try_send(UiRequest::Execute(hit.id.clone()));
            }
        }

        self.close(window, cx);
    }
}

impl LauncherView {
    /// Close the launcher: fade it out, then remove its window (at once with animations off).
    pub fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.settings.appearance.animations {
            window.remove_window();
            return;
        }

        if self.closing {
            return;
        }

        self.closing = true;
        cx.notify();

        let handle = window.window_handle();

        cx.spawn(async move |_this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(CLOSE_MS))
                .await;

            let _ = cx.update(|cx| handle.update(cx, |_, window, _| window.remove_window()));
        })
        .detach();
    }
}

/// The settings pages a search names, at most two: pages whose title the query starts
/// (`appear`), else pages that have every word of it among their keywords (`adb`, `phone`).
/// "settings" itself is ignored, so `android settings` works too.
pub fn settings_pages_for(lower: &str) -> Vec<PageId> {
    let words: Vec<&str> = lower
        .split_whitespace()
        .filter(|word| !matches!(*word, "settings" | "setting" | "preferences"))
        .collect();
    let phrase = words.join(" ");

    if phrase.chars().count() < 3 {
        return Vec::new();
    }

    let by_title: Vec<PageId> = PageId::ALL
        .into_iter()
        .filter(|page| page.meta().title.to_lowercase().starts_with(&phrase))
        .collect();

    // A page named by its title wins outright (`nexdesk` is also a Search page keyword).
    if !by_title.is_empty() {
        return by_title.into_iter().take(2).collect();
    }

    PageId::ALL
        .into_iter()
        .filter(|page| {
            let keywords: Vec<&str> = page.meta().keywords.split_whitespace().collect();

            words.iter().all(|word| {
                keywords.iter().any(|keyword| {
                    *keyword == *word || (word.len() >= 4 && keyword.starts_with(word))
                })
            })
        })
        .take(2)
        .collect()
}

impl Focusable for LauncherView {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

// region:    --- Tests

#[cfg(test)]
#[path = "launcher_view_tests.rs"]
mod tests;

// endregion: --- Tests
