//! The search field: editing the query (selection, words, undo/redo), the mouse in the
//! field, and drawing it.

use super::launcher_view::{LauncherView, MAX_QUERY_CHARS};
use crate::model::is_inert;
use crate::support::text::first_chars;
use aujar_ipc::SearchHit;
use gpui::{
    AnyElement, Context, ElementInputHandler, MouseButton, MouseDownEvent, MouseMoveEvent,
    SharedString, canvas, div, prelude::*, px, rgb, rgba,
};

/// Results that the bar's grey " \u{2014} Title" and right-hand icon speak for: not the web-search
/// row, clipboard entries, or inert rows (hints).
pub fn speaks_in_the_bar(hit: &SearchHit) -> bool {
    !matches!(hit.kind.as_str(), "web" | "clip") && !is_inert(&hit.kind)
}

/// The grey completion after the typed text, like Spotlight's "weather in carmel \u{2014} Weather":
/// the title of the result Enter would open. Nothing when it only repeats what was typed.
pub fn ghost_text(query: &str, hit: &SearchHit) -> Option<String> {
    let query = query.trim();
    let title = hit.title.trim();

    if query.is_empty() || title.is_empty() || !speaks_in_the_bar(hit) {
        return None;
    }

    if title.to_lowercase() == query.to_lowercase() {
        return None;
    }

    Some(format!(" \u{2014} {}", first_chars(title, 40)))
}

impl LauncherView {
    pub fn selection(&self) -> (usize, usize) {
        (self.anchor.min(self.cursor), self.anchor.max(self.cursor))
    }

    pub fn has_selection(&self) -> bool {
        self.anchor != self.cursor
    }

    pub fn selected_text(&self) -> &str {
        let (start, end) = self.selection();

        &self.query[start..end]
    }

    pub fn prev_boundary(&self, from: usize) -> usize {
        self.query[..from]
            .char_indices()
            .next_back()
            .map_or(0, |(index, _)| index)
    }

    pub fn next_boundary(&self, from: usize) -> usize {
        self.query[from..]
            .chars()
            .next()
            .map_or(from, |c| from + c.len_utf8())
    }

    pub fn word_left(&self, from: usize) -> usize {
        let head = self.query[..from].trim_end();

        head.rfind(char::is_whitespace).map_or(0, |index| {
            index + head[index..].chars().next().map_or(1, char::len_utf8)
        })
    }

    pub fn word_right(&self, from: usize) -> usize {
        let rest = &self.query[from..];
        let skipped = rest.len() - rest.trim_start().len();
        let word = &rest[skipped..];
        let length = word.find(char::is_whitespace).unwrap_or(word.len());

        from + skipped + length
    }

    /// Start and end of the word around `index` (for double-click).
    fn word_bounds(&self, index: usize) -> (usize, usize) {
        let index = index.min(self.query.len());

        let start = self.query[..index]
            .rfind(char::is_whitespace)
            .map_or(0, |at| {
                at + self.query[at..].chars().next().map_or(1, char::len_utf8)
            });
        let end = self.query[index..]
            .find(char::is_whitespace)
            .map_or(self.query.len(), |at| index + at);

        (start, end.max(start))
    }

    /// Move the caret; with `extend` the anchor stays, so the text in between is selected.
    pub fn move_cursor(&mut self, to: usize, extend: bool, cx: &mut Context<Self>) {
        self.cursor = to.min(self.query.len());

        if !extend {
            self.anchor = self.cursor;
        }

        cx.notify();
    }

    /// The field as typed, with a keyword token written out (`weather pok|`), for undo and
    /// redo: restoring it turns the word back into a token.
    fn typed_state(&self) -> (String, usize, usize) {
        match &self.keyword {
            Some(keyword) => {
                let typed = keyword.typed();
                let prefix = typed.len();

                (
                    format!("{typed}{}", self.query),
                    self.anchor + prefix,
                    self.cursor + prefix,
                )
            }
            None => (self.query.clone(), self.anchor, self.cursor),
        }
    }

    pub fn snapshot(&mut self) {
        let state = self.typed_state();

        self.undo.push(state);

        if self.undo.len() > 100 {
            self.undo.remove(0);
        }

        self.redo.clear();
    }

    /// Replace the selection (or insert at the caret) and put the caret after the new text.
    pub fn replace_selection(&mut self, text: &str) {
        let room = MAX_QUERY_CHARS.saturating_sub(self.query.chars().count());
        let (start, end) = self.selection();
        let removed = self.query[start..end].chars().count();
        let text: String = text.chars().take(room + removed).collect();

        self.snapshot();
        self.query.replace_range(start..end, &text);
        self.cursor = start + text.len();
        self.anchor = self.cursor;
    }

    pub fn delete_range(&mut self, start: usize, end: usize) {
        self.snapshot();
        self.query.replace_range(start..end, "");
        self.cursor = start;
        self.anchor = start;
    }

    fn restore(&mut self, state: (String, usize, usize)) {
        self.query = state.0;
        self.anchor = state.1.min(self.query.len());
        self.cursor = state.2.min(self.query.len());
    }

    pub fn undo(&mut self, cx: &mut Context<Self>) {
        if let Some(previous) = self.undo.pop() {
            let state = self.typed_state();

            self.redo.push(state);
            self.keyword = None;
            self.restore(previous);
            self.edited(cx);
        }
    }

    pub fn redo(&mut self, cx: &mut Context<Self>) {
        if let Some(next) = self.redo.pop() {
            let state = self.typed_state();

            self.undo.push(state);
            self.keyword = None;
            self.restore(next);
            self.edited(cx);
        }
    }

    /// Call after the query text changed.
    pub fn edited(&mut self, cx: &mut Context<Self>) {
        // Any other edit ends a composition (the input-method paths clear it themselves).
        self.marked = None;

        // Typing a new name (Rename): nothing is searched.
        if self.renaming.is_some() {
            self.cursor = self.cursor.min(self.query.len());
            self.anchor = self.anchor.min(self.query.len());
            cx.notify();
            return;
        }

        self.more = false;
        self.tips = false;
        self.detect_keyword();
        self.cursor = self.cursor.min(self.query.len());
        self.anchor = self.anchor.min(self.query.len());

        if !self.filter_settings(cx) {
            self.request_search();
        }

        cx.notify();
    }

    /// `index` is the byte offset the pointer is closest to (left or right half of a character).
    fn mouse_down_at(&mut self, index: usize, clicks: usize, shift: bool, cx: &mut Context<Self>) {
        match clicks {
            0 | 1 => {
                if shift {
                    self.cursor = index;
                } else {
                    self.anchor = index;
                    self.cursor = index;
                }

                self.drag_anchor = Some(self.anchor);
            }
            2 => {
                // Double-click selects the word.
                let (start, end) = self.word_bounds(index);

                self.anchor = start;
                self.cursor = end;
                self.drag_anchor = None;
            }
            _ => {
                // Triple-click selects everything.
                self.anchor = 0;
                self.cursor = self.query.len();
                self.drag_anchor = None;
            }
        }

        cx.notify();
    }

    fn mouse_drag_to(&mut self, index: usize, left_button_down: bool, cx: &mut Context<Self>) {
        if let (true, Some(anchor)) = (left_button_down, self.drag_anchor) {
            self.anchor = anchor;
            self.cursor = index;
            cx.notify();
        }
    }

    /// The search field: one element per character so the mouse can place the caret
    /// (each character has a left and a right half), select by dragging, and double-click
    /// a word or triple-click everything.
    pub fn render_query(&self, cx: &mut Context<Self>) -> AnyElement {
        let entity = cx.entity();
        let focus = self.focus_handle.clone();

        // Registers the input-method handler over the field's area on every paint (GPUI needs
        // that to enable the platform's IME and deliver composed text).
        let input = canvas(
            |_, _, _| (),
            move |bounds, _, window, cx| {
                window.handle_input(&focus, ElementInputHandler::new(bounds, entity), cx);
            },
        )
        .absolute()
        .size_full();

        // `min_w(0)` lets the field shrink inside the bar instead of pushing its buttons out.
        div()
            .relative()
            .flex()
            .flex_row()
            .items_center()
            .flex_1()
            .min_w(px(0.))
            .child(self.render_query_field(cx))
            .child(input)
            .into_any_element()
    }

    fn render_query_field(&self, cx: &mut Context<Self>) -> AnyElement {
        let pal = self.palette;
        let caret_bounds = self.caret_bounds.clone();
        // The master password's field has the caret then.
        let asking = self.is_asking_master();

        let caret = move || {
            let caret_bounds = caret_bounds.clone();

            div()
                .w(px(2.))
                .h(px(26.))
                .flex_shrink_0()
                .when(!asking, |this| this.bg(rgb(pal.accent)))
                .child(
                    canvas(
                        |_, _, _| (),
                        move |bounds, _, _, _| caret_bounds.set(Some(bounds)),
                    )
                    .size_full(),
                )
        };

        // `min_w(0)`: without it the field is as wide as its text and pushes the bar's
        // buttons out; with it, long text is clipped and the placeholder ends in an ellipsis.
        let field = div()
            .flex()
            .flex_row()
            .items_center()
            .flex_1()
            .min_w(px(0.))
            .h(px(36.))
            .overflow_hidden()
            .cursor_text()
            .text_2xl();

        // Anywhere past the last character: caret to the end (double-click: select all).
        let filler = div()
            .flex_1()
            .h_full()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, _window, cx| {
                    let end = this.query.len();

                    // The search field edits text; only the bar around it moves the window.
                    cx.stop_propagation();
                    this.mouse_down_at(
                        end,
                        if event.click_count >= 2 { 3 } else { 1 },
                        event.modifiers.shift,
                        cx,
                    );
                }),
            )
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _window, cx| {
                let end = this.query.len();

                this.mouse_drag_to(end, event.pressed_button == Some(MouseButton::Left), cx);
            }));

        let token = self
            .rename_token()
            .or_else(|| self.folder_token(cx))
            .or_else(|| self.scope_token());

        // "Applications" waits in the empty field, like a placeholder, until you type; once a
        // chip is picked, its token stands in front of the caret instead.
        if let Some(quick) = self.scope.filter(|_| self.query.is_empty()) {
            return match token {
                Some(token) => field.child(token).child(caret()),
                None => field.child(caret()).child(
                    div()
                        .pl_1()
                        .text_color(rgb(pal.text_dim))
                        .child(quick.title()),
                ),
            }
            .child(filler)
            .into_any_element();
        }

        if self.query.is_empty() {
            let placeholder: SharedString = match (self.settings_mode(), &self.keyword) {
                (true, _) => "Search settings\u{2026}".into(),
                (false, Some(keyword)) => keyword.placeholder.clone().into(),
                (false, None) => "Search apps, files, windows, weather, math\u{2026}".into(),
            };

            return field
                .child(caret())
                .child(
                    div()
                        .min_w(px(0.))
                        .pl_1()
                        .truncate()
                        .text_color(rgb(pal.text_dim))
                        .child(placeholder),
                )
                .child(filler)
                .into_any_element();
        }

        let (selection_start, selection_end) = self.selection();
        let show_caret = !self.has_selection();

        // One half-character hit area: absolute, transparent, covers the left or right half.
        let hit_area = |index: usize, left_half: bool| {
            div()
                .absolute()
                .top_0()
                .h_full()
                .w_1_2()
                .when(left_half, |this| this.left_0())
                .when(!left_half, |this| this.right_0())
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, event: &MouseDownEvent, _window, cx| {
                        cx.stop_propagation();
                        this.mouse_down_at(index, event.click_count, event.modifiers.shift, cx);
                    }),
                )
                .on_mouse_move(
                    cx.listener(move |this, event: &MouseMoveEvent, _window, cx| {
                        this.mouse_drag_to(
                            index,
                            event.pressed_button == Some(MouseButton::Left),
                            cx,
                        );
                    }),
                )
        };

        let ghost = self
            .bar_hit()
            .and_then(|hit| ghost_text(&self.query, hit))
            .map(|text| {
                div()
                    .flex_shrink_0()
                    .whitespace_nowrap()
                    .text_lg()
                    .text_color(rgb(pal.text_faint))
                    .child(text)
                    .into_any_element()
            });

        let mut parts: Vec<AnyElement> = Vec::new();

        for (start, c) in self.query.char_indices() {
            let end = start + c.len_utf8();

            if show_caret && start == self.cursor {
                parts.push(caret().into_any_element());
            }

            let selected =
                start >= selection_start && end <= selection_end && selection_start < selection_end;
            let composing = self
                .marked
                .as_ref()
                .is_some_and(|marked| start >= marked.start && end <= marked.end);

            parts.push(
                div()
                    .relative()
                    .flex_shrink_0()
                    .text_color(rgb(pal.text))
                    .when(selected, |this| this.bg(rgba(pal.selection)))
                    .when(composing, |this| {
                        this.border_b_1().border_color(rgb(pal.text))
                    })
                    .child(c.to_string())
                    .child(hit_area(start, true))
                    .child(hit_area(end, false))
                    .into_any_element(),
            );
        }

        if show_caret && self.cursor >= self.query.len() {
            parts.push(caret().into_any_element());
        }

        field
            .children(token)
            .children(parts)
            .children(ghost)
            .child(filler)
            .into_any_element()
    }
}
