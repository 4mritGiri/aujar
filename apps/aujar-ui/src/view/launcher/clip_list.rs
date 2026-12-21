//! Clipboard history shown in the launcher: its rows, filter and header.

use super::confirm::PendingDelete;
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
use gpui::{AnyElement, ClipboardItem, Context, FontWeight, div, prelude::*, px, rgb, rgba};
use std::{
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

/// How a clipboard header button looks: plain, lit while it is on (paused), or red for an
/// action that deletes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tone {
    Plain,
    Lit,
    Danger,
}

/// The history index a clipboard row (`clip:<index>`) stands for.
pub fn clip_index(hit: &SearchHit) -> Option<usize> {
    hit.id.strip_prefix("clip:")?.parse().ok()
}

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
                    clips::image_label(&image.extension),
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

        // A name given in the preview replaces the first line.
        if let Some(title) = clip.title.as_deref() {
            hit.title = first_chars(title, 90);
        }

        // The menu looks for "Pinned" at the start.
        if clip.pinned {
            if let Some(subtitle) = hit.subtitle.as_mut() {
                *subtitle = format!("Pinned \u{b7} {subtitle}");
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
        let image = clip_index(hit)
            .and_then(|index| self.clips.get(index))
            .and_then(|clip| clip.image.as_ref());

        image
            .and_then(|image| clips::picture_item(&image.file, &image.extension))
            .unwrap_or_else(|| ClipboardItem::new_string(self.copy_text(hit)))
    }

    /// The file a history row stands for: a saved picture, or the first of the copied files.
    pub fn clip_path(&self, hit: &SearchHit) -> Option<PathBuf> {
        let clip = clip_index(hit).and_then(|index| self.clips.get(index))?;

        match clip_view(clip) {
            ClipView::Image(image) => Some(image.file.clone()),
            ClipView::Files(files) => files.into_iter().next(),
            ClipView::Text => None,
        }
    }

    /// The picture a result stands for: a picture file, or a copied picture.
    pub fn picture_path(&self, hit: &SearchHit) -> Option<PathBuf> {
        if crate::model::is_picture_file(hit) {
            return hit.id.strip_prefix("files:open:").map(PathBuf::from);
        }

        (hit.kind == "clip" && hit.detail.as_deref() == Some("image"))
            .then(|| self.clip_path(hit))
            .flatten()
    }

    /// "Edit in Snip": open the picture in the Snip editor (markup, crop, redact, copy, save)
    /// and close the launcher. The file is read off the UI thread; the original is not changed
    /// until the editor saves.
    pub fn edit_picture(
        &mut self,
        hit: &SearchHit,
        window: &mut gpui::Window,
        cx: &mut Context<Self>,
    ) {
        let Some(path) = self.picture_path(hit) else {
            return;
        };

        self.close(window, cx);

        cx.spawn(async move |_this, cx| {
            let picture = cx
                .background_executor()
                .spawn(async move { image::open(&path).map(|picture| picture.to_rgba8()) })
                .await;

            match picture {
                Ok(picture) => {
                    cx.update(|cx| crate::snip_result::open(cx, picture));
                }
                Err(error) => tracing::warn!(%error, "could not open the picture for editing"),
            }
        })
        .detach();
    }

    pub fn show_clips(&mut self, filter: &str) {
        // Not allowed yet: the card asks first (see `clip_consent`), with nothing listed.
        if !self.settings.clipboard.allowed() {
            self.install(Vec::new(), Vec::new());
            return;
        }

        let filter = filter.to_lowercase();
        let now = now_secs();
        let now_stamp = local_stamp(now);

        let hits: Vec<SearchHit> = self
            .clips
            .iter()
            .enumerate()
            .filter(|(_, clip)| {
                filter.is_empty()
                    || clip.text.to_lowercase().contains(&filter)
                    || clip
                        .title
                        .as_ref()
                        .is_some_and(|title| title.to_lowercase().contains(&filter))
            })
            .take(20)
            .map(|(index, clip)| self.clip_hit(index, clip, now, now_stamp))
            .collect();

        if self.clips.is_empty() {
            self.notice = Some(
                "Nothing here yet. Clipboard history records what you copy while Aujar's UI is running (on GNOME, with the Aujar Shell extension)."
                    .to_owned(),
            );
        }

        let sections = vec![Section::Clipboard; hits.len()];

        self.install(hits, sections);
    }

    /// The history changed while the launcher is open (something was copied): show it. The
    /// list is left alone while a menu or a delete confirmation refers to one of its rows.
    pub fn update_clips(&mut self, clips: Vec<ClipEntry>, cx: &mut Context<Self>) {
        self.clips = clips;

        if self.menu.is_some() || self.pending_delete.is_some() {
            return;
        }

        if let Some(filter) = self.clip_filter() {
            self.notice = None;
            self.show_clips(&filter);
            self.selected = 0;
            self.refresh_preview();
            cx.notify();
        }
    }

    /// "Remove from History" on one clipboard entry: ask first (`confirm`).
    pub fn ask_remove_clip(&mut self, hit: &SearchHit, cx: &mut Context<Self>) {
        let Some(clip) = clip_index(hit).and_then(|index| self.clips.get(index)) else {
            return;
        };

        let text = clip.text.clone();

        self.ask_delete(PendingDelete::RemoveClip(text), cx);
    }

    /// Remove the entry with `text`, here and in the app, once confirmed.
    pub(super) fn remove_clip_text(&mut self, text: &str, cx: &mut Context<Self>) {
        let Some(index) = self.clips.iter().position(|clip| clip.text == text) else {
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

    /// Remove several entries at once (the marked ones), once confirmed.
    pub(super) fn remove_clip_texts(&mut self, texts: &[String], cx: &mut Context<Self>) {
        self.clips.retain(|clip| !texts.contains(&clip.text));
        self.clip_marks.clear();

        if let Some(sender) = UI_SENDER.get() {
            for text in texts {
                let _ = sender.try_send(UiMessage::RemoveClip(text.clone()));
            }
        }

        let keep = self.selected;

        self.request_search();
        self.selected = keep.min(self.results.len().saturating_sub(1));
        self.refresh_preview();
        cx.notify();
    }

    /// The entry text of clipboard row `index`, when it is one.
    fn clip_text_at(&self, index: usize) -> Option<String> {
        let hit = self.results.get(index)?;

        clip_index(hit)
            .and_then(|clip| self.clips.get(clip))
            .map(|clip| clip.text.clone())
    }

    /// Whether clipboard row `index` is marked for a group delete.
    pub fn is_clip_marked(&self, index: usize) -> bool {
        !self.clip_marks.is_empty()
            && self
                .clip_text_at(index)
                .is_some_and(|text| self.clip_marks.contains(&text))
    }

    /// Ctrl+click: mark or unmark one row. Shift+click: mark every row from the selected one
    /// to this one. The selection moves to the clicked row.
    pub fn mark_clip(&mut self, index: usize, range: bool, cx: &mut Context<Self>) {
        let rows: Vec<usize> = if range {
            let (from, to) = (self.selected.min(index), self.selected.max(index));

            (from..=to).collect()
        } else {
            vec![index]
        };

        // A single Ctrl+click on a marked row unmarks it; a range only adds.
        if !range {
            if let Some(text) = self.clip_text_at(index) {
                if let Some(at) = self.clip_marks.iter().position(|mark| *mark == text) {
                    self.clip_marks.remove(at);
                } else {
                    self.clip_marks.push(text);
                }
            }
        } else {
            for row in rows {
                if let Some(text) = self.clip_text_at(row) {
                    if !self.clip_marks.contains(&text) {
                        self.clip_marks.push(text);
                    }
                }
            }
        }

        self.selected = index.min(self.results.len().saturating_sub(1));
        self.refresh_preview();
        cx.notify();
    }

    /// Shift+Up/Down in the clipboard view: mark the row and the next one, moving to it.
    pub fn extend_clip_marks(&mut self, delta: isize, cx: &mut Context<Self>) {
        if let Some(text) = self.clip_text_at(self.selected) {
            if !self.clip_marks.contains(&text) {
                self.clip_marks.push(text);
            }
        }

        let last = self.results.len().saturating_sub(1) as isize;
        let next = (self.selected as isize + delta).clamp(0, last) as usize;

        self.mark_clip(next, true, cx);
    }

    /// Delete with rows marked: ask to remove them all.
    pub fn ask_remove_marked(&mut self, cx: &mut Context<Self>) {
        if !self.clip_marks.is_empty() {
            self.ask_delete(PendingDelete::RemoveClips(self.clip_marks.clone()), cx);
        }
    }

    /// Esc with rows marked: unmark them (before Esc does anything else).
    pub fn clear_clip_marks(&mut self, cx: &mut Context<Self>) -> bool {
        if self.clip_marks.is_empty() {
            return false;
        }

        self.clip_marks.clear();
        cx.notify();
        true
    }

    /// "Pin" / "Unpin" on a clipboard entry, here and in the app.
    pub fn toggle_pin(&mut self, hit: &SearchHit, cx: &mut Context<Self>) {
        let Some(clip) = clip_index(hit).and_then(|index| self.clips.get_mut(index)) else {
            return;
        };

        clip.pinned = !clip.pinned;

        if let Some(sender) = UI_SENDER.get() {
            let _ = sender.try_send(UiMessage::PinClip(clip.text.clone(), clip.pinned));
        }

        // Pinned entries lead the list, the rest stay newest first.
        let pinned_text = clip.text.clone();
        let (mut pinned, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut self.clips)
            .into_iter()
            .partition(|clip| clip.pinned);

        pinned.sort_by_key(|clip| std::cmp::Reverse(clip.copied_at));
        pinned.extend(rest);
        self.clips = pinned;
        self.request_search();
        self.selected = self
            .clips
            .iter()
            .position(|clip| clip.text == pinned_text)
            .unwrap_or(0)
            .min(self.results.len().saturating_sub(1));
        self.refresh_preview();
        cx.notify();
    }

    /// "Clear history" in the clipboard view, once confirmed: forget every entry but the pinned
    /// ones, here and in the app.
    pub(super) fn clear_clips(&mut self, cx: &mut Context<Self>) {
        self.clips.retain(|clip| clip.pinned);

        if let Some(sender) = UI_SENDER.get() {
            let _ = sender.try_send(UiMessage::ClearClips);
        }

        self.request_search();
        cx.notify();
    }

    /// The title bar of the clipboard view: an icon, "Clipboard", then round icon buttons
    /// (named in a tooltip on hover): pause or resume recording, and clear the history.
    pub fn render_clip_header(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        self.clip_filter()?;

        if self.asking_clips() {
            return None;
        }

        let pal = self.palette;
        let paused = clips::paused();

        // Rows marked: the header is about them.
        if !self.clip_marks.is_empty() {
            let count = self.clip_marks.len();

            return Some(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .px_5()
                    .pt_4()
                    .pb_2()
                    .child(self.glyph("icons/check.svg", 16., pal.accent))
                    .child(
                        div()
                            .flex_1()
                            .text_base()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(pal.text))
                            .child(format!("{count} selected")),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(pal.text_faint))
                            .child("Shift+click a range \u{b7} Ctrl+click one"),
                    )
                    .child(
                        self.header_icon(
                            "clip-remove-marked",
                            "icons/trash.svg",
                            "Remove selected (Delete)",
                            Tone::Danger,
                        )
                        .on_click(cx.listener(
                            |this, _event, _window, cx| {
                                this.ask_remove_marked(cx);
                            },
                        )),
                    )
                    .child(
                        self.header_icon(
                            "clip-unmark",
                            "icons/x.svg",
                            "Clear selection (Esc)",
                            Tone::Plain,
                        )
                        .on_click(cx.listener(
                            |this, _event, _window, cx| {
                                this.clear_clip_marks(cx);
                            },
                        )),
                    )
                    .into_any_element(),
            );
        }

        Some(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap_2()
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
                        .child(if paused {
                            "Clipboard \u{b7} paused"
                        } else {
                            "Clipboard"
                        }),
                )
                // Start marking rows to remove several at once.
                .when(!self.results.is_empty(), |this| {
                    this.child(
                        self.header_icon(
                            "clip-select",
                            "icons/square.svg",
                            "Select several (Ctrl+click, Shift+click)",
                            Tone::Plain,
                        )
                        .on_click(cx.listener(
                            |this, _event, _window, cx| {
                                let index = this.selected;

                                this.mark_clip(index, false, cx);
                            },
                        )),
                    )
                })
                // Stop recording for a while (until resumed, or the UI restarts).
                .child(
                    self.header_icon(
                        "clip-pause",
                        if paused {
                            "icons/play.svg"
                        } else {
                            "icons/pause.svg"
                        },
                        if paused {
                            "Resume recording"
                        } else {
                            "Pause recording"
                        },
                        if paused { Tone::Lit } else { Tone::Plain },
                    )
                    .on_click(cx.listener(|_this, _event, _window, cx| {
                        clips::set_paused(!clips::paused());
                        cx.notify();
                    })),
                )
                .when(self.clips.iter().any(|clip| !clip.pinned), |this| {
                    this.child(
                        self.header_icon(
                            "clip-clear",
                            "icons/trash.svg",
                            "Clear history (pinned entries stay)",
                            Tone::Danger,
                        )
                        .on_click(cx.listener(
                            |this, _event, _window, cx| {
                                this.ask_delete(PendingDelete::ClearClips, cx);
                            },
                        )),
                    )
                })
                .into_any_element(),
        )
    }

    /// A round icon button of the clipboard header, in its tone.
    fn header_icon(
        &self,
        id: &'static str,
        icon: &'static str,
        tip: &'static str,
        tone: Tone,
    ) -> gpui::Stateful<gpui::Div> {
        let pal = self.palette;
        let (color, hover) = match tone {
            Tone::Plain => (pal.text_dim, pal.hover),
            Tone::Lit => (pal.accent, pal.hover),
            // Red, and a red wash on hover: it deletes.
            Tone::Danger => (pal.danger, (pal.danger << 8) | 0x2e),
        };

        div()
            .id(id)
            .flex()
            .items_center()
            .justify_center()
            .size(px(30.))
            .flex_shrink_0()
            .rounded_full()
            .cursor_pointer()
            .when(tone == Tone::Lit, |this| this.bg(rgba(pal.accent_soft)))
            .hover(move |style| style.bg(rgba(hover)))
            .tooltip(self.hover_tip(tip))
            .child(self.glyph(icon, 15., color))
    }
}

// region:    --- Tests

#[cfg(test)]
#[path = "clip_list_tests.rs"]
mod tests;

// endregion: --- Tests
