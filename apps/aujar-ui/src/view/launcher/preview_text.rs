//! The preview's text as text you can select, and for a clipboard entry also edit: its text
//! box and its name (the title). Edits go to the history as you type.
//!
//! The text areas are made when a preview with text is drawn ([`LauncherView::sync_preview_text`])
//! and dropped when the preview changes. Esc (or a key the area has no use for) gives the focus
//! back to the search field.

use super::launcher_view::LauncherView;
use crate::bridge::{UI_SENDER, UiMessage};
use crate::support::text::first_chars;
use crate::text_area::{TextArea, TextAreaEvent, TextAreaStyle};
use gpui::{
    AppContext, Context, Entity, Focusable, FontWeight, Subscription, Window, px, rgb, rgba,
};

/// A monospace font every desktop has.
pub const MONO: &str = if cfg!(windows) {
    "Consolas"
} else if cfg!(target_os = "macos") {
    "Menlo"
} else {
    "DejaVu Sans Mono"
};

/// The text areas of the current preview.
pub struct PreviewText {
    /// The result and the text they were made for.
    key: (String, String),
    pub body: Entity<TextArea>,
    /// A clipboard entry's name.
    pub title: Option<Entity<TextArea>>,
    /// A clipboard entry's text as the history knows it now (it changes while you edit).
    clip_text: Option<String>,
    _subscriptions: Vec<Subscription>,
}

impl LauncherView {
    /// How a preview text area looks, in the current palette.
    pub(super) fn text_area_style(
        &self,
        family: &str,
        size: f32,
        weight: FontWeight,
    ) -> TextAreaStyle {
        let pal = self.palette;

        TextAreaStyle {
            font_family: family.to_owned().into(),
            font_weight: weight,
            font_size: px(size),
            line_height: px((size * 1.45).round()),
            text: rgb(pal.text).into(),
            placeholder: rgb(pal.text_faint).into(),
            selection: rgba((pal.accent << 8) | 0x55).into(),
            caret: rgb(pal.accent).into(),
            highlight: rgba(0xffd60a55).into(),
            highlight_current: rgba(0xff9f0aaa).into(),
        }
    }

    /// Make (or keep) the text areas for the preview being shown.
    pub(super) fn sync_preview_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // A PDF's or picture's text when "Text" is chosen, else the preview's own text.
        let wanted = self.preview.as_ref().and_then(|preview| {
            let hit = self.results.get(self.selected)?;

            if let Some((path, text)) = self.file_text_shown() {
                if preview.file.as_deref() == Some(path) {
                    return Some((format!("{}#text", hit.id), text.to_owned(), hit.clone()));
                }
            }

            preview
                .text
                .clone()
                .map(|text| (hit.id.clone(), text, hit.clone()))
        });

        let Some((id, text, hit)) = wanted else {
            self.preview_text = None;

            // A PDF's text still being read keeps its find bar; anything else closes it.
            let reading = self.file_view.as_ref().is_some_and(|view| view.show_text);

            if !reading {
                self.find = None;
            }

            return;
        };

        if self
            .preview_text
            .as_ref()
            .is_some_and(|current| current.key.0 == id && current.key.1 == text)
        {
            return;
        }

        // A clipboard entry's text (not a picture or copied files) can be edited and named.
        let clip = (hit.kind == "clip" && hit.detail.is_none())
            .then(|| {
                super::clip_list::clip_index(&hit)
                    .and_then(|index| self.clips.get(index))
                    .cloned()
            })
            .flatten();
        let mono = self.text_area_style(MONO, 12., FontWeight::NORMAL);
        let body_text = text.clone();
        let editable = clip.is_some();
        let body = cx.new(|cx| TextArea::new(body_text, mono, cx).editable(editable));
        let mut subscriptions = vec![cx.subscribe_in(&body, window, Self::on_body_event)];

        let title = clip.as_ref().map(|clip| {
            let style = self.text_area_style(
                crate::theme::ui_font(cx).as_deref().unwrap_or("Cantarell"),
                14.,
                FontWeight::SEMIBOLD,
            );
            let derived = derived_title(&clip.text);
            let name = clip.title.clone().unwrap_or_else(|| derived.clone());
            let area = cx.new(|cx| {
                TextArea::new(name, style, cx)
                    .editable(true)
                    .single_line()
                    .placeholder(derived)
            });

            subscriptions.push(cx.subscribe_in(&area, window, Self::on_title_event));
            area
        });

        // A search still open finds its matches in the new text.
        if let Some(find) = self.find.as_ref() {
            let needle = find.area.read(cx).text().to_owned();

            body.update(cx, |body, cx| body.set_highlights(&needle, cx));
        }

        self.preview_text = Some(PreviewText {
            key: (id, text),
            body,
            title,
            clip_text: clip.map(|clip| clip.text),
            _subscriptions: subscriptions,
        });
    }

    /// Ctrl+F: find in the preview's text. A PDF or picture shown as pages switches to its
    /// text first.
    pub fn open_find(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let file_text = self
            .file_view
            .as_ref()
            .is_some_and(|view| super::file_view::has_text_to_copy(&view.path));

        if self.preview_text.is_none() && !file_text {
            return false;
        }

        if file_text && self.preview_text.is_none() {
            self.show_file_text(true, cx);
        }

        let area = match self.find.as_ref() {
            Some(find) => find.area.clone(),
            None => {
                let style = self.text_area_style(
                    crate::theme::ui_font(cx).as_deref().unwrap_or("Cantarell"),
                    13.,
                    FontWeight::NORMAL,
                );
                let area = cx.new(|cx| {
                    TextArea::new("", style, cx)
                        .editable(true)
                        .single_line()
                        .placeholder("Find in text")
                });
                let subscription = cx.subscribe_in(&area, window, Self::on_find_event);

                self.find = Some(Find {
                    area: area.clone(),
                    _subscription: subscription,
                });
                area
            }
        };

        area.update(cx, |area, cx| area.select_all(cx));
        window.focus(&area.focus_handle(cx), cx);
        cx.notify();
        true
    }

    /// Close the find bar: the matches go, the focus returns to the search field.
    pub fn close_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.find = None;

        if let Some(text) = self.preview_text.as_ref() {
            text.body.update(cx, |body, cx| body.clear_highlights(cx));
        }

        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    /// The next (or previous) match, scrolled into view.
    pub fn find_next(&mut self, back: bool, cx: &mut Context<Self>) {
        if let Some(text) = self.preview_text.as_ref() {
            text.body
                .update(cx, |body, cx| body.next_highlight(back, cx));
            self.scroll_to_match(cx);
        }
    }

    /// The current match and how many there are, for "3 of 12".
    pub fn find_position(&self, cx: &gpui::App) -> (Option<usize>, usize) {
        self.preview_text
            .as_ref()
            .map_or((None, 0), |text| text.body.read(cx).highlight_position())
    }

    /// Scroll the preview so the current match sits a third of the way down.
    fn scroll_to_match(&mut self, cx: &mut Context<Self>) {
        let Some(y) = self
            .preview_text
            .as_ref()
            .and_then(|text| text.body.read(cx).current_highlight_y())
        else {
            return;
        };
        let viewport = self.preview_scroll.bounds();
        let target = viewport.top() + viewport.size.height / 3.;

        self.scroll_preview(f32::from(y - target), cx);
    }

    fn on_find_event(
        &mut self,
        area: &Entity<TextArea>,
        event: &TextAreaEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            TextAreaEvent::Changed => {
                let needle = area.read(cx).text().to_owned();

                if let Some(text) = self.preview_text.as_ref() {
                    text.body
                        .update(cx, |body, cx| body.set_highlights(&needle, cx));
                }

                self.scroll_to_match(cx);
                cx.notify();
            }
            TextAreaEvent::Submit => self.find_next(false, cx),
            TextAreaEvent::Escape => self.close_find(window, cx),
            // Up/Down: the previous or next match.
            TextAreaEvent::Step { back } => self.find_next(*back, cx),
            TextAreaEvent::Unhandled => {}
        }
    }

    fn on_body_event(
        &mut self,
        area: &Entity<TextArea>,
        event: &TextAreaEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            TextAreaEvent::Changed => {
                let new = area.read(cx).text().trim().to_owned();
                let Some(old) = self
                    .preview_text
                    .as_ref()
                    .and_then(|text| text.clip_text.clone())
                else {
                    return;
                };

                // An emptied box keeps the entry as it was (remove it to forget it).
                if new.is_empty() || new == old {
                    return;
                }

                if let Some(sender) = UI_SENDER.get() {
                    let _ = sender.try_send(UiMessage::EditClip {
                        old: old.clone(),
                        new: new.clone(),
                    });
                }

                // Another entry with the same text makes way, as in the history.
                if let Some(other) = self.clips.iter().position(|clip| clip.text == new) {
                    let pinned = self.clips.remove(other).pinned;

                    if let Some(clip) = self.clips.iter_mut().find(|clip| clip.text == old) {
                        clip.pinned |= pinned;
                    }
                }

                let mut named = false;

                if let Some(clip) = self.clips.iter_mut().find(|clip| clip.text == old) {
                    clip.text = new.clone();
                    named = clip.title.is_some();
                }

                if let Some(text) = self.preview_text.as_mut() {
                    text.clip_text = Some(new.clone());
                }

                // The row and the name's placeholder follow the first line.
                if !named {
                    if let Some(hit) = self.results.get_mut(self.selected) {
                        hit.title = derived_title(&new);
                    }
                }

                if let Some(title) = self
                    .preview_text
                    .as_ref()
                    .and_then(|text| text.title.clone())
                {
                    let derived = derived_title(&new);

                    title.update(cx, |title, cx| {
                        if !named {
                            title.set_text(derived.clone(), cx);
                        }

                        title.set_placeholder(derived, cx);
                    });
                }

                cx.notify();
            }
            TextAreaEvent::Escape | TextAreaEvent::Unhandled | TextAreaEvent::Submit => {
                window.focus(&self.focus_handle, cx);
            }
            TextAreaEvent::Step { .. } => {}
        }
    }

    fn on_title_event(
        &mut self,
        area: &Entity<TextArea>,
        event: &TextAreaEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            TextAreaEvent::Changed => {
                let Some(text) = self
                    .preview_text
                    .as_ref()
                    .and_then(|text| text.clip_text.clone())
                else {
                    return;
                };
                let typed = area.read(cx).text().trim().to_owned();
                let derived = derived_title(&text);
                // The first line typed back in is no name.
                let title = if typed == derived {
                    String::new()
                } else {
                    typed
                };

                if let Some(sender) = UI_SENDER.get() {
                    let _ = sender.try_send(UiMessage::RenameClip {
                        text: text.clone(),
                        title: title.clone(),
                    });
                }

                if let Some(clip) = self.clips.iter_mut().find(|clip| clip.text == text) {
                    clip.title = (!title.is_empty()).then(|| title.clone());
                }

                if let Some(hit) = self.results.get_mut(self.selected) {
                    hit.title = if title.is_empty() {
                        derived
                    } else {
                        first_chars(&title, 90)
                    };
                }

                cx.notify();
            }
            // Enter (or Esc) is done naming: back to the search field.
            TextAreaEvent::Submit | TextAreaEvent::Escape | TextAreaEvent::Unhandled => {
                window.focus(&self.focus_handle, cx);
            }
            TextAreaEvent::Step { .. } => {}
        }
    }
}

/// The find bar over the preview's text.
pub struct Find {
    pub area: Entity<TextArea>,
    _subscription: Subscription,
}

/// What a clipboard entry without a name is called: its first line, shortened.
pub fn derived_title(text: &str) -> String {
    first_chars(text.lines().next().unwrap_or_default().trim(), 90)
}
