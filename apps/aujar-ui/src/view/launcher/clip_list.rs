//! Clipboard history shown in the launcher: its rows, filter and header.

use super::grid::is_image_name;
use super::launcher_view::LauncherView;
use crate::bridge::{UI_SENDER, UiMessage};
use crate::clips::{ClipEntry, ClipView, clip_view};
use crate::model::Section;
use crate::support::files::{file_kind, human_size, thumb_prefix};
use crate::support::text::first_chars;
use crate::support::time::{Stamp, copied_text, local_stamp, now_secs};
use crate::support::web::{is_web_url, url_host};
use crate::{clips, thumbs};
use aujar_ipc::SearchHit;
use gpui::{AnyElement, ClipboardItem, Context, FontWeight, div, prelude::*, rgb, rgba};
use std::{
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

impl LauncherView {
    /// `clip foo` / `cb foo`: the text after the keyword, when clipboard history is on.
    pub fn clip_filter(&self) -> Option<String> {
        if !self.settings.plugins.clipboard {
            return None;
        }

        let lower = self.search_text().trim().to_lowercase();

        for keyword in ["clip", "cb"] {
            if lower == keyword {
                return Some(String::new());
            }

            if let Some(rest) = lower
                .strip_prefix(keyword)
                .filter(|rest| rest.starts_with(' '))
            {
                return Some(rest.trim().to_owned());
            }
        }

        None
    }

    /// The row of one history entry: text, a link, a picture, or files copied in the file
    /// manager (with a thumbnail where there is one).
    fn clip_hit(
        &self,
        index: usize,
        clip: &ClipEntry,
        now: u64,
        now_stamp: Option<Stamp>,
    ) -> SearchHit {
        let age = Duration::from_secs(now.saturating_sub(clip.copied_at));
        let copied = format!(
            "Copied {}",
            copied_text(now_stamp, local_stamp(clip.copied_at), age)
        );

        let mut hit = SearchHit {
            id: format!("clip:{index}"),
            title: String::new(),
            subtitle: None,
            kind: "clip".to_owned(),
            score: 0,
            icon: None,
            detail: None,
            weather: None,
            quote: None,
        };

        match clip_view(clip) {
            // "PNG image · 87.1 KB · Copied 11:56"
            ClipView::Image(image) => {
                hit.title = "Image".to_owned();
                hit.subtitle = Some(format!(
                    "{} image \u{b7} {} \u{b7} {copied}",
                    clips::image_label(image.extension),
                    human_size(image.size)
                ));
                hit.icon = Some(image.file.to_string_lossy().into_owned());
                hit.detail = Some("image".to_owned());
            }
            // "EPUB publication · 1.2 MB · Copied 11:58"
            ClipView::Files(files) => {
                let first = &files[0];
                let is_dir = first.is_dir();
                let name = first.file_name().map_or_else(
                    || first.display().to_string(),
                    |name| name.to_string_lossy().into_owned(),
                );

                hit.title = match files.len() {
                    1 => first_chars(&name, 90),
                    more => format!("{} and {} more", first_chars(&name, 60), more - 1),
                };

                let kind = if files.len() == 1 {
                    file_kind(first, is_dir)
                } else {
                    format!("{} items", files.len())
                };

                let size = (files.len() == 1 && !is_dir)
                    .then(|| fs::metadata(first).ok())
                    .flatten()
                    .map(|meta| human_size(meta.len()));

                hit.subtitle = Some(
                    [Some(kind), size, Some(copied)]
                        .into_iter()
                        .flatten()
                        .collect::<Vec<_>>()
                        .join(" \u{b7} "),
                );
                hit.icon = self.file_picture(first);
                hit.detail = Some("file".to_owned());
            }
            ClipView::Text => {
                let first = clip.text.lines().next().unwrap_or_default().trim();
                let is_url = is_web_url(first) && !first.contains(char::is_whitespace);

                // "URL · en.wikipedia.org · Copied 4:17 PM", "Text · Copied 4:19 PM".
                hit.subtitle = Some(match (is_url, url_host(first)) {
                    (true, Some(host)) => format!("URL \u{b7} {host} \u{b7} {copied}"),
                    (true, None) => format!("URL \u{b7} {copied}"),
                    (false, _) => format!("Text \u{b7} {copied}"),
                });
                hit.title = first_chars(first, 90);
            }
        }

        hit
    }

    /// A picture to show for a file: the file itself when it is a picture, else the cached
    /// preview of a PDF, video or document (asking for it to be made when it is not there yet).
    fn file_picture(&self, path: &Path) -> Option<String> {
        if !self.settings.appearance.show_icons || path.is_dir() {
            return None;
        }

        let name = path.file_name()?.to_string_lossy();

        if is_image_name(&name) {
            return Some(path.to_string_lossy().into_owned());
        }

        let extension = thumbs::extension_of(path);

        if !thumbs::wanted(&extension) {
            return None;
        }

        let png = thumb_prefix(path).with_extension("png");

        if png.is_file() {
            return Some(png.to_string_lossy().into_owned());
        }

        if thumbs::available(&extension) {
            self.request_thumb(path);
        }

        None
    }

    /// What goes on the clipboard for a history row: the picture itself for a picture, else text.
    pub fn clipboard_item_for(&self, hit: &SearchHit) -> ClipboardItem {
        let image = hit
            .id
            .strip_prefix("clip:")
            .and_then(|index| index.parse::<usize>().ok())
            .and_then(|index| self.clips.get(index))
            .and_then(|clip| clip.image.as_ref());

        match image {
            Some(image) => image.item.clone(),
            None => ClipboardItem::new_string(self.copy_text(hit)),
        }
    }

    /// The file a history row stands for: a saved picture, or the first of the copied files.
    pub fn clip_path(&self, hit: &SearchHit) -> Option<PathBuf> {
        let clip = hit
            .id
            .strip_prefix("clip:")
            .and_then(|index| index.parse::<usize>().ok())
            .and_then(|index| self.clips.get(index))?;

        match clip_view(clip) {
            ClipView::Image(image) => Some(image.file.clone()),
            ClipView::Files(files) => files.into_iter().next(),
            ClipView::Text => None,
        }
    }

    pub fn show_clips(&mut self, filter: &str) {
        let filter = filter.to_lowercase();
        let now = now_secs();
        let now_stamp = local_stamp(now);

        let hits: Vec<SearchHit> = self
            .clips
            .iter()
            .enumerate()
            .filter(|(_, clip)| filter.is_empty() || clip.text.to_lowercase().contains(&filter))
            .take(20)
            .map(|(index, clip)| self.clip_hit(index, clip, now, now_stamp))
            .collect();

        if self.clips.is_empty() {
            self.notice = Some(
                "Nothing here yet. Clipboard history records what you copy while Aujar's UI is running."
                    .to_owned(),
            );
        }

        let sections = vec![Section::Clipboard; hits.len()];

        self.install(hits, sections);
    }

    /// "Remove from History" on one clipboard entry, here and in the app.
    pub fn remove_clip(&mut self, hit: &SearchHit, cx: &mut Context<Self>) {
        let Some(index) = hit
            .id
            .strip_prefix("clip:")
            .and_then(|index| index.parse::<usize>().ok())
            .filter(|index| *index < self.clips.len())
        else {
            return;
        };

        let removed = self.clips.remove(index);

        if let Some(sender) = UI_SENDER.get() {
            let _ = sender.try_send(UiMessage::RemoveClip(removed.text));
        }

        // The list is rebuilt without it; the selection stays near where it was.
        let keep = self.selected;

        self.request_search();
        self.selected = keep.min(self.results.len().saturating_sub(1));
        self.refresh_preview();
        cx.notify();
    }

    /// "Clear history" in the clipboard view: forget every entry, here and in the app.
    fn clear_clips(&mut self, cx: &mut Context<Self>) {
        self.clips.clear();

        if let Some(sender) = UI_SENDER.get() {
            let _ = sender.try_send(UiMessage::ClearClips);
        }

        self.request_search();
        cx.notify();
    }

    /// The title bar of the clipboard view: an icon, "Clipboard", and "Clear history".
    pub fn render_clip_header(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        self.clip_filter()?;

        let pal = self.palette;

        Some(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap_3()
                .px_5()
                .pt_4()
                .pb_2()
                .child(self.glyph("icons/clipboard.svg", 18., pal.text_dim))
                .child(
                    div()
                        .flex_1()
                        .text_base()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgb(pal.text))
                        .child("Clipboard"),
                )
                .when(!self.clips.is_empty(), |this| {
                    this.child(
                        div()
                            .id("clip-clear")
                            .px_3()
                            .py_1()
                            .rounded_full()
                            .text_sm()
                            .cursor_pointer()
                            .bg(rgba(pal.pill))
                            .text_color(rgb(pal.text_dim))
                            .hover(|style| style.bg(rgba(pal.hover)))
                            .child("Clear history")
                            .on_click(cx.listener(|this, _event, _window, cx| {
                                this.clear_clips(cx);
                            })),
                    )
                })
                .into_any_element(),
        )
    }
}
