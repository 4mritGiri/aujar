//! The preview pane: what it shows for the selected result, and how it is drawn.

use super::launcher_view::LauncherView;
use crate::bridge::UiRequest;
use crate::clips::{ClipEntry, ClipView, clip_view};
use crate::model::{
    definition_parts, is_inert, kind_meta, scoreboard, stock_rows, suggestion_query, weather_parts,
};
use crate::support::files::{
    IMAGE_EXTENSIONS, TEXT_EXTENSIONS, file_kind, human_size, pretty_folder, read_text_preview,
    thumb_prefix,
};
use crate::support::text::first_chars;
use crate::support::time::age_text;
use crate::theme::rounded_px;
use crate::{clips, lookahead, thumbs};
use aujar_config::PreviewSide;
use aujar_ipc::SearchHit;
use gpui::{AnyElement, Context, FontWeight, canvas, div, img, point, prelude::*, px, rgb, rgba};
use std::{
    fs,
    path::{Path, PathBuf},
    time::SystemTime,
};

/// Details shown in the right-hand panel for the selected result.
pub struct Preview {
    title: String,
    /// What it is, under the title: "PDF document", "Folder", "Application", ...
    badge: String,
    rows: Vec<(&'static str, String)>,
    /// A few names from inside a folder.
    entries: Vec<String>,
    /// First lines of a text file, or the full text of a clipboard entry.
    text: Option<String>,
    image: Option<PathBuf>,
    /// A PDF, video or document whose picture is not cached yet; the view asks the bridge to
    /// make it.
    thumb_request: Option<PathBuf>,
}

/// What Enter does for a result, in words (NEPSE results are not stock quotes to open).
pub fn action_label_for(hit: &SearchHit) -> &'static str {
    if hit.id.starts_with("nepse:alert:") {
        "Set alert"
    } else if hit.id.starts_with("nepse:unalert:") {
        "Remove alert"
    } else if hit.id.starts_with("nepse:") {
        "Open NEPSE site"
    } else {
        kind_meta(&hit.kind).1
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

                let since = |time: std::io::Result<SystemTime>| {
                    time.and_then(|time| {
                        SystemTime::now()
                            .duration_since(time)
                            .map_err(std::io::Error::other)
                    })
                    .ok()
                };

                if let Some(elapsed) = since(meta.modified()) {
                    preview.rows.push(("Modified", age_text(elapsed)));
                }

                if let Some(elapsed) = since(meta.created()) {
                    preview.rows.push(("Created", age_text(elapsed)));
                }

                if meta.is_file() {
                    let extension = path
                        .extension()
                        .and_then(|ext| ext.to_str())
                        .map(str::to_ascii_lowercase)
                        .unwrap_or_default();

                    if thumbs::wanted(&extension) {
                        // PDFs, videos and documents get a picture made (and cached) for them.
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
                    preview.badge = format!("{} image", clips::image_label(image.extension));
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
                    preview.text = Some(first_chars(&clip.text, 700));
                }
                None => {}
            }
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

        if let Some(path) = self
            .preview
            .as_mut()
            .and_then(|preview| preview.thumb_request.take())
        {
            self.request_thumb(&path);
        }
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

        let header: AnyElement = if rich {
            div()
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
                )
                .into_any_element()
        } else {
            // The big preview: the image or PDF page, the start of a text file, or a large icon.
            let hero: AnyElement = if let Some(path) = preview.image.clone() {
                rounded_px(div(), 12.)
                    .flex()
                    .items_center()
                    .justify_center()
                    .w_full()
                    .h(px(176.))
                    .overflow_hidden()
                    .bg(rgba(pal.subtle))
                    .child(img(path).w_full().max_h(px(176.)))
                    .into_any_element()
            } else if let Some(text) = preview.text.clone() {
                rounded_px(div(), 12.)
                    .w_full()
                    .h(px(176.))
                    .p_3()
                    .overflow_hidden()
                    .bg(rgba(pal.subtle))
                    .text_xs()
                    .text_color(rgb(pal.text_dim))
                    .child(text)
                    .into_any_element()
            } else {
                rounded_px(div(), 12.)
                    .flex()
                    .items_center()
                    .justify_center()
                    .w_full()
                    .h(px(132.))
                    .bg(rgba(pal.subtle))
                    .child(self.leading(hit, 84.))
                    .into_any_element()
            };

            div()
                .flex()
                .flex_col()
                .gap_3()
                .child(hero)
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap_0p5()
                        .px_2()
                        .child(
                            div()
                                .text_base()
                                .font_weight(FontWeight::MEDIUM)
                                .text_center()
                                .text_color(rgb(pal.text))
                                .line_clamp(2)
                                .child(preview.title.clone()),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(rgb(pal.text_dim))
                                .child(preview.badge.clone()),
                        ),
                )
                .into_any_element()
        };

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

        let contents = (!preview.entries.is_empty()).then(|| {
            div()
                .flex()
                .flex_col()
                .gap_0p5()
                .pt_3()
                .border_t_1()
                .border_color(rgba(pal.divider))
                .child(label("Contents"))
                .children(preview.entries.iter().map(|name| {
                    div()
                        .text_xs()
                        .text_color(rgb(pal.text_dim))
                        .truncate()
                        .child(name.clone())
                }))
        });

        // Open / Show in Folder, like Quick Look's buttons.
        let button = |id: &'static str,
                      text: &'static str,
                      primary: bool,
                      reveal: bool,
                      cx: &mut Context<Self>| {
            rounded_px(div(), 8.)
                .id(id)
                .flex()
                .items_center()
                .justify_center()
                .flex_1()
                .h(px(32.))
                .cursor_pointer()
                .text_sm()
                .when(primary, |this| {
                    this.bg(rgb(pal.accent)).text_color(rgb(pal.on_accent))
                })
                .when(!primary, |this| {
                    this.bg(rgba(pal.subtle))
                        .border_1()
                        .border_color(rgba(pal.border))
                        .text_color(rgb(pal.text))
                        .hover(|style| style.bg(rgba(pal.hover)))
                })
                .on_click(cx.listener(move |this, _event, window, cx| {
                    this.launch_selected(reveal, window, cx);
                }))
                .child(text)
        };

        let is_file = matches!(hit.kind.as_str(), "file" | "folder");
        let launchable = is_file || hit.kind == "application";

        let buttons = launchable.then(|| {
            div()
                .flex()
                .flex_row()
                .gap_2()
                .pt_1()
                .child(button(
                    "preview-open",
                    kind_meta(&hit.kind).1,
                    true,
                    false,
                    cx,
                ))
                .when(is_file, |this| {
                    this.child(button("preview-reveal", "Show in Folder", false, true, cx))
                })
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
                    .children(contents)
                    .children(body)
                    .children(buttons),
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
