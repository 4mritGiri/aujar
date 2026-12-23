//! The preview pane: what it shows for the selected result, and how it is drawn.

use super::launcher_view::LauncherView;
use crate::bridge::UiRequest;
use crate::clips::{ClipEntry, ClipView, clip_view};
use crate::model::{
    definition_parts, is_inert, keep_action, kind_meta, scoreboard, stock_rows, suggestion_query,
    weather_parts,
};
use crate::support::files::{
    IMAGE_EXTENSIONS, TEXT_EXTENSIONS, file_kind, human_size, pretty_folder, read_text_preview,
    thumb_prefix,
};
use crate::support::text::first_chars;
use crate::support::time::{copied_text, local_stamp, now_secs};
use crate::{clips, lookahead, thumbs};
use aujar_config::PreviewSide;
use aujar_ipc::SearchHit;
use gpui::{AnyElement, Context, FontWeight, canvas, div, point, prelude::*, px, rgb, rgba};
use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

/// Details shown in the right-hand panel for the selected result.
pub struct Preview {
    pub(super) title: String,
    /// What it is, under the title: "PDF document", "Folder", "Application", ...
    pub(super) badge: String,
    pub(super) rows: Vec<(&'static str, String)>,
    /// A few names from inside a folder.
    pub(super) entries: Vec<String>,
    /// The start of a text file, or the text of a clipboard entry.
    pub(super) text: Option<String>,
    pub(super) image: Option<PathBuf>,
    /// The file previewed (not a folder): its pages and text are read by `file_view`.
    pub(super) file: Option<PathBuf>,
    /// A PDF, video or document whose picture is not cached yet; the view asks the bridge to
    /// make it.
    thumb_request: Option<PathBuf>,
}

impl Preview {
    /// The line under the title: its kind, and its size when it has one.
    pub(super) fn summary(&self) -> String {
        match self.rows.iter().find(|(name, _)| *name == "Size") {
            Some((_, size)) => format!("{} \u{b7} {size}", self.badge),
            None => self.badge.clone(),
        }
    }
}

/// What Enter does for a result, in words (NEPSE results are not stock quotes to open).
pub fn action_label_for(hit: &SearchHit) -> &'static str {
    if hit.id.starts_with("nepse:alert:") {
        "Set alert"
    } else if hit.id.starts_with("nepse:unalert:") {
        "Remove alert"
    } else if hit.id.starts_with("nepse:") {
        "Open NEPSE site"
    } else if hit.id.starts_with("tool:settings:") {
        // A settings page opens in the launcher; nothing is run.
        "Open"
    } else {
        keep_action(&hit.id).unwrap_or(kind_meta(&hit.kind).1)
    }
}

fn build_preview(hit: &SearchHit, clips: &[ClipEntry]) -> Preview {
    let (badge, _) = kind_meta(&hit.kind);

    let mut preview = Preview {
        title: hit.title.clone(),
        badge: badge.to_owned(),
        rows: Vec::new(),
        entries: Vec::new(),
        text: None,
        image: None,
        file: None,
        thumb_request: None,
    };

    match hit.kind.as_str() {
        "file" | "folder" => {
            let Some(path) = hit.id.strip_prefix("files:open:").map(PathBuf::from) else {
                return preview;
            };

            if let Ok(meta) = fs::metadata(&path) {
                preview.badge = file_kind(&path, meta.is_dir());

                if meta.is_dir() {
                    if let Ok(entries) = fs::read_dir(&path) {
                        // Bounded: a huge directory must not stall the UI thread.
                        let mut count = 0usize;
                        let mut names: Vec<String> = Vec::new();

                        for entry in entries.take(5001).flatten() {
                            count += 1;

                            let name = entry.file_name().to_string_lossy().into_owned();

                            if names.len() < 60 && !name.starts_with('.') {
                                names.push(name);
                            }
                        }

                        names.sort_by_key(|name| name.to_lowercase());
                        names.truncate(8);
                        preview.entries = names;

                        preview.rows.push((
                            "Contains",
                            if count > 5000 {
                                "5,000+ items".to_owned()
                            } else {
                                format!("{count} items")
                            },
                        ));
                    }
                } else {
                    preview.rows.push(("Size", human_size(meta.len())));
                }

                // "yesterday 1:06 PM", as the row says it.
                let now = now_secs();
                let when = |time: std::io::Result<SystemTime>| {
                    let secs = time
                        .ok()?
                        .duration_since(SystemTime::UNIX_EPOCH)
                        .ok()?
                        .as_secs();
                    let age = Duration::from_secs(now.saturating_sub(secs));

                    Some(copied_text(local_stamp(now), local_stamp(secs), age))
                };

                if let Some(text) = when(meta.modified()) {
                    preview.rows.push(("Modified", text));
                }

                if let Some(text) = when(meta.created()) {
                    preview.rows.push(("Created", text));
                }

                if meta.is_file() {
                    preview.file = Some(path.clone());

                    let extension = path
                        .extension()
                        .and_then(|ext| ext.to_str())
                        .map(str::to_ascii_lowercase)
                        .unwrap_or_default();

                    if thumbs::is_svg(&extension)
                        && let Some((width, height)) = thumbs::svg_size(&path)
                    {
                        preview
                            .rows
                            .insert(1, ("Dimensions", format!("{width} \u{d7} {height}")));
                    }

                    if thumbs::wanted(&extension) {
                        // PDFs, videos, documents and SVG drawings get a picture made (and
                        // cached) for them.
                        let png = thumb_prefix(&path).with_extension("png");

                        if png.is_file() {
                            preview.image = Some(png);
                        } else if thumbs::available(&extension) {
                            preview.thumb_request = Some(path.clone());
                        }
                    } else if IMAGE_EXTENSIONS.contains(&extension.as_str())
                        && meta.len() < 15_000_000
                    {
                        preview.image = Some(path.clone());

                        // Read from the file's header only.
                        if let Ok((width, height)) = image::image_dimensions(&path) {
                            preview
                                .rows
                                .insert(1, ("Dimensions", format!("{width} \u{d7} {height}")));
                        }
                    } else if TEXT_EXTENSIONS.contains(&extension.as_str())
                        && meta.len() < 1_000_000
                    {
                        preview.text = read_text_preview(&path);
                    }
                }
            }

            // The row's subtitle now says kind, size and date; the location is the folder.
            let folder = path
                .parent()
                .map(pretty_folder)
                .filter(|folder| !folder.is_empty());

            if let Some(parent) = folder.or_else(|| hit.subtitle.clone()) {
                preview.rows.push(("Location", parent));
            }
        }
        "clip" => {
            let clip = hit
                .id
                .strip_prefix("clip:")
                .and_then(|index| index.parse::<usize>().ok())
                .and_then(|index| clips.get(index));

            match clip.map(|clip| (clip, clip_view(clip))) {
                // A copied picture: the picture, its type and size.
                Some((_, ClipView::Image(image))) => {
                    preview.badge = format!("{} image", clips::image_label(&image.extension));
                    preview.image = Some(image.file.clone());
                    preview.rows.push(("Size", human_size(image.size)));
                }
                // Copied files: what the first of them looks like in the file manager.
                Some((_, ClipView::Files(files))) => {
                    let file = SearchHit {
                        id: format!("files:open:{}", files[0].display()),
                        title: files[0]
                            .file_name()
                            .map_or_else(String::new, |name| name.to_string_lossy().into_owned()),
                        subtitle: None,
                        kind: if files[0].is_dir() { "folder" } else { "file" }.to_owned(),
                        score: 0,
                        icon: None,
                        detail: None,
                        weather: None,
                        quote: None,
                    };

                    preview = build_preview(&file, &[]);

                    if files.len() > 1 {
                        preview
                            .rows
                            .insert(0, ("Copied", format!("{} items", files.len())));
                    }
                }
                Some((clip, ClipView::Text)) => {
                    preview.rows.push((
                        "Length",
                        format!("{} characters", clip.text.chars().count()),
                    ));
                    preview.text = Some(first_chars(&clip.text, 20_000));
                }
                None => {}
            }
        }
        "note" => {
            if let Some(about) = &hit.subtitle {
                preview.rows.push(("About", about.clone()));
            }

            preview.text = hit.detail.as_deref().map(|text| first_chars(text, 20_000));
        }
        "calculation" => {
            if let Some(expression) = &hit.subtitle {
                preview
                    .rows
                    .push(("Input", expression.trim_start_matches("= ").to_owned()));
            }

            preview.rows.push(("Result", hit.title.clone()));
        }
        "web" => {
            if let Some(url) = hit.id.strip_prefix("url:") {
                preview.rows.push(("Address", url.to_owned()));
            }
        }
        // Drawn from `hit.detail` by `render_preview`.
        "definition" | "weather" | "stock" | "sports" => {}
        _ => {
            if let Some(subtitle) = &hit.subtitle {
                preview.rows.push(("About", subtitle.clone()));
            }
        }
    }

    preview
}

impl LauncherView {
    /// The card a selected suggestion previews, once its look-ahead has found one.
    pub(crate) fn previewed_card(&self) -> Option<&SearchHit> {
        let hit = self.results.get(self.selected)?;

        if hit.kind != "suggestion" {
            return Some(hit);
        }

        match self.lookahead.get(suggestion_query(&hit.id)?)? {
            lookahead::Peek::Ready(card) => Some(card),
            lookahead::Peek::Pending | lookahead::Peek::Nothing | lookahead::Peek::Failed(_) => {
                None
            }
        }
    }

    pub fn scroll_preview(&self, delta: f32, cx: &mut Context<Self>) {
        let offset = self.preview_scroll.offset();
        let furthest = f32::from(self.preview_scroll.max_offset().y).abs();
        let y = (f32::from(offset.y) - delta).clamp(-furthest, 0.0);

        self.preview_scroll.set_offset(point(offset.x, px(y)));
        cx.notify();
    }

    pub fn refresh_preview(&mut self) {
        // A news detail stays open while its result does (prices refresh underneath it).
        let still_there = self.news_detail.as_ref().is_some_and(|detail| {
            self.results
                .get(self.selected)
                .is_some_and(|hit| hit.id == detail.result)
        });

        if still_there {
            return;
        }

        self.news_detail = None;
        self.bs_month = None;
        self.bs_day = None;
        self.bs_jump = None;
        self.patro_notes.replace(None);
        self.preview_scroll.set_offset(point(px(0.), px(0.)));
        self.quote_hover = None;
        self.quote_drag = None;
        self.look_ahead();

        self.preview = if self.settings.appearance.show_preview {
            self.results
                .get(self.selected)
                // A suggestion is only a query to try: nothing to preview.
                .filter(|hit| hit.kind != "suggestion")
                .map(|hit| build_preview(hit, &self.clips))
        } else {
            None
        };

        self.after_preview_built();
    }

    /// Build the preview of the same result again (its picture has just been made), keeping
    /// where the pane is scrolled to.
    pub fn rebuild_preview(&mut self) {
        let Some(hit) = self.results.get(self.selected) else {
            return;
        };

        if self.preview.is_none() || hit.kind == "suggestion" {
            return;
        }

        self.preview = Some(build_preview(hit, &self.clips));
        self.after_preview_built();
    }

    fn after_preview_built(&mut self) {
        if let Some(path) = self
            .preview
            .as_mut()
            .and_then(|preview| preview.thumb_request.take())
        {
            self.request_thumb(&path);
        }

        let file = self
            .preview
            .as_ref()
            .and_then(|preview| preview.file.clone());

        self.follow_file(file);
    }

    /// Ask for the picture of a file, unless it is already being made or failed before.
    pub fn request_thumb(&self, path: &Path) {
        if thumbs::begin(path) {
            let _ = self
                .requests
                .try_send(UiRequest::Thumbnail(path.to_path_buf()));
        }
    }

    pub fn render_preview(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let hit = self.results.get(self.selected)?;

        // A suggestion previews what its query finds (the weather of that place).
        if hit.kind == "suggestion" {
            return self.render_suggestion_preview(hit, cx);
        }

        let preview = self.preview.as_ref()?;
        let pal = self.palette;

        if is_inert(&hit.kind) {
            return None;
        }

        // A weather card from the daemon: Spotlight's forecast on an animated sky.
        if let Some(card) = hit.weather.as_ref() {
            let quick = self.render_quick_settings(&hit.kind, true, cx);
            let pane = self.render_weather_pane(card, quick);

            return Some(self.preview_frame(pane, cx));
        }

        // A quote card (stocks, NEPSE): price, change, today's chart and the key figures.
        if let Some(card) = hit.quote.as_deref() {
            // A headline was opened: its detail screen, with the way back.
            let pane = match self.news_detail_for(&hit.id) {
                Some(detail) => self.render_news_detail(detail, cx),
                None => self.render_quote_pane(card, cx),
            };

            return Some(self.preview_frame(pane, cx));
        }

        // A Nepali date: the calendar of its month.
        if let Some(pane) = self.render_nepali_calendar(hit, cx) {
            return Some(self.preview_frame(pane, cx));
        }

        let label = |text: &str| {
            div()
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(rgb(pal.text_faint))
                .child(text.to_owned())
        };

        // Kind-specific body, built from the daemon's `detail` text.
        let mut body: Vec<AnyElement> = Vec::new();

        match (hit.kind.as_str(), hit.detail.as_deref()) {
            ("definition", Some(detail)) => {
                for line in definition_parts(detail).1 {
                    let example = line.starts_with("   ");

                    body.push(
                        div()
                            .text_sm()
                            .text_color(rgb(if example { pal.text_dim } else { pal.text }))
                            .when(example, |this| this.italic())
                            .child(line.trim_start().to_owned())
                            .into_any_element(),
                    );
                }
            }
            ("weather", Some(detail)) => {
                let (facts, days) = weather_parts(detail);

                for fact in facts {
                    body.push(
                        div()
                            .text_sm()
                            .text_color(rgb(pal.text))
                            .child(fact)
                            .into_any_element(),
                    );
                }

                if !days.is_empty() {
                    body.push(label("FORECAST").into_any_element());
                }

                for (name, condition, high, low) in days {
                    body.push(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .w_full()
                            .text_sm()
                            .child(
                                div()
                                    .w(px(42.))
                                    .flex_shrink_0()
                                    .text_color(rgb(pal.text))
                                    .child(name),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(0.))
                                    .truncate()
                                    .text_color(rgb(pal.text_dim))
                                    .child(condition),
                            )
                            .child(div().flex_shrink_0().text_color(rgb(pal.text)).child(high))
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .w(px(34.))
                                    .text_right()
                                    .text_color(rgb(pal.text_faint))
                                    .child(low),
                            )
                            .into_any_element(),
                    );
                }
            }
            ("stock", Some(detail)) => {
                for (name, value) in stock_rows(detail) {
                    body.push(
                        div()
                            .flex()
                            .flex_col()
                            .child(label(&name))
                            .child(div().text_sm().text_color(rgb(pal.text)).child(value))
                            .into_any_element(),
                    );
                }
            }
            ("sports", Some(detail)) => {
                if let Some(board) = scoreboard(detail) {
                    let team = |name: String, score: String, won: bool| {
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(
                                div()
                                    .flex_1()
                                    .truncate()
                                    .text_sm()
                                    .font_weight(if won {
                                        FontWeight::SEMIBOLD
                                    } else {
                                        FontWeight::NORMAL
                                    })
                                    .text_color(rgb(if won { pal.text } else { pal.text_dim }))
                                    .child(name),
                            )
                            .child(div().text_xl().text_color(rgb(pal.text)).child(score))
                    };

                    let away_won = board.winner == "away";
                    let home_won = board.winner == "home";

                    body.push(team(board.away, board.away_score, away_won).into_any_element());
                    body.push(team(board.home, board.home_score, home_won).into_any_element());
                }
            }
            _ => {}
        }

        // Answer cards (definitions, weather, stocks, scores) keep a compact header with their
        // details below; everything else gets a Spotlight-style preview.
        let rich = matches!(
            hit.kind.as_str(),
            "definition" | "weather" | "stock" | "sports"
        );

        // A vault entry, or the password generator: its fields, each with its buttons.
        if hit.kind == "secret"
            && let Some(pane) = self
                .render_secret_pane(hit, cx)
                .or_else(|| self.render_new_password(hit, cx))
        {
            return Some(self.preview_frame(pane, cx));
        }

        // Files, folders, applications, clips: the item pane (header, actions, contents).
        if !rich {
            let pane = self.render_item_pane(hit, preview, cx);

            return Some(self.preview_frame(pane, cx));
        }

        let header = div()
            .flex()
            .flex_col()
            .gap_3()
            .child(self.leading(hit, 56.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .text_lg()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(pal.text))
                            .child(preview.title.clone()),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(pal.text_dim))
                            .child(preview.badge.clone()),
                    ),
            );

        // "Information": label on the left, value on the right.
        let info = (!preview.rows.is_empty()).then(|| {
            div()
                .flex()
                .flex_col()
                .gap_1p5()
                .pt_3()
                .border_t_1()
                .border_color(rgba(pal.divider))
                .child(label("Information"))
                .children(preview.rows.iter().map(|(name, value)| {
                    div()
                        .flex()
                        .flex_row()
                        .gap_3()
                        .text_sm()
                        .child(
                            div()
                                .w(px(72.))
                                .flex_shrink_0()
                                .text_color(rgb(pal.text_faint))
                                .child((*name).to_owned()),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.))
                                .text_color(rgb(pal.text))
                                .truncate()
                                .child(value.clone()),
                        )
                }))
        });

        // The pane scrolls; its content keeps its natural height (flex_shrink_0) and overflows
        // the pane's maximum height instead of being squeezed or cut off. Its width is dragged
        // at the divider; the swap button (shown on hover) moves it to the other side.
        let quick = self.render_quick_settings(&hit.kind, false, cx);
        let pane = div()
            .id("preview")
            .flex()
            .flex_col()
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.preview_scroll)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_shrink_0()
                    .gap_3()
                    .w_full()
                    .p_4()
                    .child(header)
                    // Settings for this kind of result, changed in place (°C / °F).
                    .children(quick)
                    .children(info)
                    .children(body),
            );

        Some(self.preview_frame(pane.into_any_element(), cx))
    }

    /// The preview of a selected suggestion: its card once looked up, a short "Looking up"
    /// line meanwhile, nothing when its query has no card.
    fn render_suggestion_preview(
        &self,
        hit: &SearchHit,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if !self.settings.appearance.show_preview {
            return None;
        }

        let pane = match self.lookahead.get(suggestion_query(&hit.id)?)? {
            lookahead::Peek::Ready(card) => match (&card.weather, &card.quote) {
                (Some(weather), _) => {
                    let quick = self.render_quick_settings(&card.kind, true, cx);

                    self.render_weather_pane(weather, quick)
                }
                (None, Some(quote)) => self.render_quote_pane(quote, cx),
                (None, None) => return None,
            },
            lookahead::Peek::Pending => {
                let pal = self.palette;

                div()
                    .size_full()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap_2()
                    .text_sm()
                    .text_color(rgb(pal.text_dim))
                    .child(self.glyph("icons/loader.svg", 20., pal.text_faint))
                    .child(format!("Looking up {}\u{2026}", hit.title))
                    .into_any_element()
            }
            lookahead::Peek::Failed(reason) => {
                let pal = self.palette;

                div()
                    .size_full()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap_2()
                    .px_6()
                    .text_sm()
                    .text_color(rgb(pal.text_dim))
                    .child(self.glyph("icons/alert.svg", 20., pal.text_faint))
                    .child(div().text_center().child(reason.clone()))
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(pal.text_faint))
                            .child("Select it again to retry"),
                    )
                    .into_any_element()
            }
            lookahead::Peek::Nothing => return None,
        };

        Some(self.preview_frame(pane, cx))
    }

    /// The pane's frame: its dragged width, and the swap button shown on hover.
    fn preview_frame(&self, pane: AnyElement, cx: &mut Context<Self>) -> AnyElement {
        div()
            .group("preview-pane")
            .relative()
            .w(px(self.preview_width()))
            .max_w_full()
            .min_h(px(0.))
            .flex_shrink_0()
            .child(pane)
            // Full width, there is no list to swap sides with.
            .when(!self.preview_full, |this| {
                this.child(self.render_swap_button(cx))
            })
            .child(self.render_full_button(cx))
            .children(self.render_scroll_hint(cx))
            .into_any_element()
    }

    /// Whether the preview pane has more to show below what is in view.
    fn preview_has_more_below(&self) -> bool {
        has_more_below(
            f32::from(self.preview_scroll.offset().y),
            f32::from(self.preview_scroll.max_offset().y),
        )
    }

    /// "PgUp/PgDn Scroll" over the bottom of the preview pane while it has more below.
    ///
    /// It floats over the pane, so showing it never changes the pane's size. (In the footer it
    /// could wrap the footer onto a second row, which shrank the pane until it overflowed and
    /// so kept the hint on: two layouts were stable and which one appeared depended on timing.)
    ///
    /// How far the pane can scroll is only known once it is laid out, so an empty canvas checks
    /// it then and asks for another frame if the hint drawn now is stale; the next frame is
    /// final, since the hint does not affect the measurement.
    fn render_scroll_hint(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let shown = self.preview_has_more_below();
        let scroll = self.preview_scroll.clone();
        let view = cx.entity_id();
        let check = canvas(
            move |_bounds, window, _cx| {
                let now = has_more_below(
                    f32::from(scroll.offset().y),
                    f32::from(scroll.max_offset().y),
                );

                // A notify while drawing would not schedule a frame; ask for the next one.
                if now != shown {
                    window.on_next_frame(move |_window, cx| cx.notify(view));
                }
            },
            |_bounds, (), _window, _cx| {},
        )
        .absolute()
        .size_0();

        let pal = self.palette;
        let hint = shown.then(|| {
            let hint = div()
                .absolute()
                .bottom(px(8.))
                .flex()
                .flex_row()
                .items_center()
                .gap_1p5()
                .px_2()
                .py_1()
                .rounded_full()
                .bg(rgba(pal.menu))
                .border_1()
                .border_color(rgba(pal.border))
                .child(self.keycap("PgUp/PgDn"))
                .child(
                    div()
                        .text_xs()
                        .text_color(rgb(pal.text_faint))
                        .child("Scroll"),
                );

            // The inner corner: the swap button has the outer one.
            match self.preview_side() {
                PreviewSide::Right => hint.left(px(8.)),
                PreviewSide::Left => hint.right(px(8.)),
            }
        });

        Some(div().child(check).children(hint).into_any_element())
    }
}

/// Whether a scrolled pane has more below: `offset_y` is how far it is scrolled (GPUI's offset,
/// zero or negative) and `max_offset_y` how far it can scroll at most (either sign).
pub fn has_more_below(offset_y: f32, max_offset_y: f32) -> bool {
    let furthest = max_offset_y.abs();

    furthest > 0.5 && offset_y.abs() < furthest - 0.5
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn more_below_when_the_pane_overflows_and_is_at_the_top() {
        assert!(has_more_below(0.0, 120.0));
        assert!(has_more_below(0.0, -120.0));
    }

    #[test]
    fn nothing_below_when_the_pane_fits() {
        assert!(!has_more_below(0.0, 0.0));
        assert!(!has_more_below(0.0, 0.4));
    }

    #[test]
    fn nothing_below_once_scrolled_to_the_end() {
        assert!(has_more_below(-60.0, 120.0));
        assert!(!has_more_below(-120.0, 120.0));
        assert!(!has_more_below(-119.8, -120.0));
    }
}

// endregion: --- Tests
