//! A block of text you can select and, when allowed, edit: wrapped to its width, any number of
//! lines.
//!
//! * Mouse: press and drag to select, double-click for a word, triple-click for a line,
//!   Shift+click to extend.
//! * Keys: arrows, Home/End (Shift extends, Ctrl moves by word), Ctrl+A, Ctrl+C; when editable
//!   also typing, Backspace/Delete, Enter (a new line, or [`TextAreaEvent::Submit`] in a
//!   single-line field), Ctrl+X/V and input methods (IME).
//! * A note's text ([`TextArea::rich`]) shows its Markdown as you type, and has undo.
//! * Matches of a search are painted behind the text ([`TextArea::set_highlights`]).
//!
//! Keys a read-only area has no use for (Up/Down, Enter, letters) go on to the window, and
//! the area says so ([`TextAreaEvent::Unhandled`]) so its owner can take the focus back.
//!
//! Offsets are byte offsets into the text, always on character boundaries.

use std::ops::Range;

use gpui::{
    App, Bounds, ClipboardItem, Context, CursorStyle, Element, ElementId, ElementInputHandler,
    Entity, EntityInputHandler, EventEmitter, FocusHandle, Focusable, GlobalElementId, Hsla,
    InspectorElementId, KeyDownEvent, LayoutId, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, Pixels, Point, SharedString, Style, TextAlign, TextRun, UTF16Selection, Window,
    WrappedLine, div, fill, point, prelude::*, px, size,
};

use crate::ime::{byte_to_utf16, range_to_byte, range_to_utf16, utf16_to_byte};

/// How the text looks.
#[derive(Debug, Clone)]
pub struct TextAreaStyle {
    pub font_family: SharedString,
    pub font_weight: gpui::FontWeight,
    pub font_size: Pixels,
    pub line_height: Pixels,
    pub text: Hsla,
    pub placeholder: Hsla,
    pub selection: Hsla,
    pub caret: Hsla,
    pub highlight: Hsla,
    pub highlight_current: Hsla,
}

/// The colors [`TextArea::rich`] adds.
#[derive(Debug, Clone, Copy, Default)]
pub struct RichInk {
    pub link: Hsla,
    pub link_bg: Hsla,
    pub code_bg: Hsla,
}

/// Undo steps kept.
const UNDO: usize = 200;

/// What a text area tells its owner.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TextAreaEvent {
    /// The text was edited.
    Changed,
    /// Enter in a single-line field.
    Submit,
    /// Esc: done here.
    Escape,
    /// Up (`true`) or Down in a single-line field: the owner's previous or next thing.
    Step { back: bool },
    /// A click on a `[[link]]`, with the title in it.
    Link(String),
    /// A key the area left to the window (a read-only area and a letter, Up, Enter, ...).
    Unhandled,
}

/// What a line looked like when last drawn: where it starts in the text, its layout, and how
/// far down the area it begins.
struct LaidLine {
    start: usize,
    top: Pixels,
    layout: WrappedLine,
}

pub struct TextArea {
    focus_handle: FocusHandle,
    text: String,
    placeholder: SharedString,
    /// Selected bytes; empty is a caret.
    selection: Range<usize>,
    /// The caret is at the start of the selection (it was made leftwards).
    reversed: bool,
    /// Text an input method is still composing.
    marked: Option<Range<usize>>,
    editable: bool,
    multiline: bool,
    /// A password: drawn as stars, never copied or handed to the input method.
    masked: bool,
    /// Holds a password (shown or not): wiped from memory when the field goes.
    secret: bool,
    selecting: bool,
    /// Markdown is shown as such, and `[[links]]` can be clicked.
    rich: bool,
    /// The color of links, and the backgrounds of links and code.
    ink: RichInk,
    undo: Vec<(String, usize)>,
    redo: Vec<(String, usize)>,
    /// The last edit typed on from here: the next letter joins its undo step.
    typing: Option<usize>,
    style: TextAreaStyle,
    /// Search matches, and which one is current.
    highlights: Vec<Range<usize>>,
    current: Option<usize>,
    /// From the last paint, for the mouse and the input method.
    lines: Vec<LaidLine>,
    bounds: Option<Bounds<Pixels>>,
}

impl EventEmitter<TextAreaEvent> for TextArea {}

impl Drop for TextArea {
    fn drop(&mut self) {
        if self.secret {
            drop(aujar_vault::Secret::new(std::mem::take(&mut self.text)));
        }
    }
}

impl Focusable for TextArea {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl TextArea {
    pub fn new(text: impl Into<String>, style: TextAreaStyle, cx: &mut Context<Self>) -> Self {
        Self {
            focus_handle: cx.focus_handle(),
            text: text.into(),
            placeholder: SharedString::default(),
            selection: 0..0,
            reversed: false,
            marked: None,
            editable: false,
            multiline: true,
            masked: false,
            secret: false,
            selecting: false,
            rich: false,
            ink: RichInk::default(),
            undo: Vec::new(),
            redo: Vec::new(),
            typing: None,
            style,
            highlights: Vec::new(),
            current: None,
            lines: Vec::new(),
            bounds: None,
        }
    }

    /// Let the text be edited (it is only selectable otherwise).
    pub fn editable(mut self, editable: bool) -> Self {
        self.editable = editable;
        self
    }

    /// One line: Enter submits instead of breaking the line.
    pub fn single_line(mut self) -> Self {
        self.multiline = false;
        self
    }

    /// A single-line password field: see [`TextArea::set_masked`].
    pub fn password(mut self) -> Self {
        self.multiline = false;
        self.masked = true;
        self.secret = true;
        self
    }

    /// Show Markdown (`**bold**`, `# heading`, `[[link]]`) in the text as it is written.
    pub fn rich(mut self, ink: RichInk) -> Self {
        self.rich = true;
        self.ink = ink;
        self
    }

    /// Use the colors of another theme.
    pub fn recolor(&mut self, style: &TextAreaStyle, ink: RichInk, cx: &mut Context<Self>) {
        self.style = TextAreaStyle {
            font_family: self.style.font_family.clone(),
            font_weight: self.style.font_weight,
            font_size: self.style.font_size,
            line_height: self.style.line_height,
            ..style.clone()
        };
        self.ink = ink;
        cx.notify();
    }

    /// Private text (shown): wiped from memory when the field goes.
    pub fn private(mut self) -> Self {
        self.secret = true;
        self
    }

    /// Show the text as stars (or, unmasked, as it is).
    pub fn set_masked(&mut self, masked: bool, cx: &mut Context<Self>) {
        self.masked = masked;
        cx.notify();
    }

    pub fn placeholder(mut self, text: impl Into<SharedString>) -> Self {
        self.placeholder = text.into();
        self
    }

    pub fn set_placeholder(&mut self, text: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.placeholder = text.into();
        cx.notify();
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn is_editable(&self) -> bool {
        self.editable
    }

    /// Replace the text (the selection goes to its end). Not reported as an edit.
    pub fn set_text(&mut self, text: impl Into<String>, cx: &mut Context<Self>) {
        self.text = text.into();
        self.selection = self.text.len()..self.text.len();
        self.marked = None;
        self.highlights.clear();
        self.current = None;
        self.undo.clear();
        self.redo.clear();
        self.typing = None;
        cx.notify();
    }

    /// Remember the text as it is before an edit. Letters typed in a row are one step. Text
    /// that must not stay in memory is never remembered.
    fn remember(&mut self, range: &Range<usize>, new_text: &str) {
        if self.secret {
            return;
        }

        let letter =
            range.is_empty() && !new_text.is_empty() && !new_text.contains(char::is_whitespace);
        let joins = letter && self.typing == Some(range.start);

        if !joins {
            self.undo.push((self.text.clone(), self.caret()));

            if self.undo.len() > UNDO {
                self.undo.remove(0);
            }
        }

        self.redo.clear();
        self.typing = letter.then_some(range.start + new_text.len());
    }

    /// Take back the last edit, or (`again`) make it once more.
    pub fn step_back(&mut self, again: bool, cx: &mut Context<Self>) {
        let (from, to) = if again {
            (&mut self.redo, &mut self.undo)
        } else {
            (&mut self.undo, &mut self.redo)
        };
        let Some((text, caret)) = from.pop() else {
            return;
        };

        to.push((std::mem::replace(&mut self.text, text), self.selection.end));
        self.selection = caret..caret;
        self.reversed = false;
        self.marked = None;
        self.typing = None;
        self.highlights.clear();
        self.current = None;
        cx.emit(TextAreaEvent::Changed);
        cx.notify();
    }

    /// Put `mark` around the selection (or the word at the caret), or take it away again.
    pub fn toggle_mark(&mut self, mark: &str, cx: &mut Context<Self>) {
        let (range, text) = marked(&self.text, &self.selection, mark);
        let start = range.start;

        self.replace(range, &text, cx);

        if text.is_empty() {
            return;
        }

        // An empty pair: the caret goes between its marks.
        self.selection = if text == mark.repeat(2) {
            start + mark.len()..start + mark.len()
        } else {
            start..start + text.len()
        };
        cx.notify();
    }

    /// Put `prefix` before every selected line, or take it away again.
    pub fn toggle_prefix(&mut self, prefix: &str, cx: &mut Context<Self>) {
        let range =
            line_start(&self.text, self.selection.start)..line_end(&self.text, self.selection.end);
        let text = prefixed(&self.text[range.clone()], prefix);

        self.replace(range, &text, cx);
    }

    /// Take the Markdown marks out of the selected lines.
    pub fn clear_marks(&mut self, cx: &mut Context<Self>) {
        let range =
            line_start(&self.text, self.selection.start)..line_end(&self.text, self.selection.end);
        let text = plain(&self.text[range.clone()]);

        self.replace(range, &text, cx);
    }

    /// Replace the selection, as typing does.
    pub fn insert(&mut self, text: &str, cx: &mut Context<Self>) {
        self.replace(self.selection.clone(), text, cx);
    }

    /// The text of the caret's line before it.
    pub fn before_caret(&self) -> &str {
        let caret = self.caret();

        &self.text[line_start(&self.text, caret)..caret]
    }

    /// Remove the `bytes` before the caret.
    pub fn remove_before(&mut self, bytes: usize, cx: &mut Context<Self>) {
        let caret = self.caret();
        let start = clamp_boundary(&self.text, caret.saturating_sub(bytes));

        self.replace(start..caret, "", cx);
    }

    /// Where the caret was last drawn: the bottom of its row, in window coordinates.
    pub fn caret_point(&self) -> Option<Point<Pixels>> {
        let top = self.position_for(self.caret())?;

        Some(point(top.x, top.y + self.style.line_height))
    }

    pub fn select_all(&mut self, cx: &mut Context<Self>) {
        self.selection = 0..self.text.len();
        self.reversed = false;
        cx.notify();
    }

    pub fn selected_text(&self) -> &str {
        &self.text[self.selection.clone()]
    }

    /// Mark every case-insensitive match of `needle`; the first one becomes current and is
    /// selected. Returns how many there are.
    pub fn set_highlights(&mut self, needle: &str, cx: &mut Context<Self>) -> usize {
        self.highlights = find_all(&self.text, needle);
        self.current = (!self.highlights.is_empty()).then_some(0);
        self.select_current();
        cx.notify();
        self.highlights.len()
    }

    /// Move to the next (or previous) match. Returns its number from 1, when there is one.
    pub fn next_highlight(&mut self, back: bool, cx: &mut Context<Self>) -> Option<usize> {
        let count = self.highlights.len();
        let current = self.current?;

        self.current = Some(if back {
            (current + count - 1) % count
        } else {
            (current + 1) % count
        });
        self.select_current();
        cx.notify();
        self.current.map(|current| current + 1)
    }

    /// The current match's number from 1, and how many there are.
    pub fn highlight_position(&self) -> (Option<usize>, usize) {
        (
            self.current.map(|current| current + 1),
            self.highlights.len(),
        )
    }

    /// Where the current match was last drawn (window coordinates, the top of its row), to
    /// scroll it into view.
    pub fn current_highlight_y(&self) -> Option<Pixels> {
        let range = self.highlights.get(self.current?)?;

        self.position_for(range.start).map(|position| position.y)
    }

    /// Clear the search matches.
    pub fn clear_highlights(&mut self, cx: &mut Context<Self>) {
        self.highlights.clear();
        self.current = None;
        cx.notify();
    }

    fn select_current(&mut self) {
        if let Some(range) = self
            .current
            .and_then(|current| self.highlights.get(current))
        {
            self.selection = range.clone();
            self.reversed = false;
        }
    }

    fn caret(&self) -> usize {
        if self.reversed {
            self.selection.start
        } else {
            self.selection.end
        }
    }

    fn move_to(&mut self, offset: usize, cx: &mut Context<Self>) {
        self.selection = offset..offset;
        self.reversed = false;
        cx.notify();
    }

    fn select_to(&mut self, offset: usize, cx: &mut Context<Self>) {
        if self.reversed {
            self.selection.start = offset;
        } else {
            self.selection.end = offset;
        }

        if self.selection.end < self.selection.start {
            self.reversed = !self.reversed;
            self.selection = self.selection.end..self.selection.start;
        }

        cx.notify();
    }

    fn go(&mut self, offset: usize, extend: bool, cx: &mut Context<Self>) {
        if extend {
            self.select_to(offset, cx);
        } else {
            self.move_to(offset, cx);
        }
    }

    fn replace(&mut self, range: Range<usize>, new_text: &str, cx: &mut Context<Self>) {
        let new_text = if self.multiline {
            new_text.replace("\r\n", "\n")
        } else {
            new_text.replace(['\r', '\n'], " ")
        };

        self.remember(&range, &new_text);

        self.text.replace_range(range.clone(), &new_text);

        let caret = range.start + new_text.len();

        self.selection = caret..caret;
        self.reversed = false;
        self.marked = None;
        self.highlights.clear();
        self.current = None;
        cx.emit(TextAreaEvent::Changed);
        cx.notify();
    }

    /// The word start before `caret`. Hidden text does not show where its words are.
    fn word_before(&self, caret: usize) -> usize {
        if self.masked {
            0
        } else {
            previous_word(&self.text, caret)
        }
    }

    fn word_after(&self, caret: usize) -> usize {
        if self.masked {
            self.text.len()
        } else {
            next_word(&self.text, caret)
        }
    }

    fn copy(&self, cx: &mut Context<Self>) {
        if self.selection.is_empty() || self.masked {
            return;
        }

        if self.secret {
            // Kept out of the clipboard history, and cleared again after a while.
            let text = aujar_vault::Secret::new(self.selected_text());

            if let Err(error) = crate::support::vault_session::copy(&text, cx) {
                tracing::warn!(%error, "private text was not copied");
            }
        } else {
            cx.write_to_clipboard(ClipboardItem::new_string(self.selected_text().to_owned()));
        }
    }

    // ---- Keys --------------------------------------------------------------------------

    fn on_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let keystroke = &event.keystroke;
        let modifiers = &keystroke.modifiers;
        let key = keystroke.key.as_str();
        let (ctrl, shift, alt) = (modifiers.control, modifiers.shift, modifiers.alt);
        let caret = self.caret();
        let handled = match key {
            "escape" if !shift => {
                cx.emit(TextAreaEvent::Escape);
                true
            }
            "a" if ctrl && !alt => {
                self.select_all(cx);
                true
            }
            "c" if ctrl && !alt => {
                self.copy(cx);
                true
            }
            "left" | "right" if !alt && (self.editable || shift) => {
                let target = if key == "left" {
                    if !shift && !ctrl && !self.selection.is_empty() {
                        self.selection.start
                    } else if ctrl {
                        self.word_before(caret)
                    } else {
                        previous_char(&self.text, caret)
                    }
                } else if !shift && !ctrl && !self.selection.is_empty() {
                    self.selection.end
                } else if ctrl {
                    self.word_after(caret)
                } else {
                    next_char(&self.text, caret)
                };

                self.go(target, shift, cx);
                true
            }
            "up" | "down" if !alt && !ctrl && !shift && self.editable && !self.multiline => {
                cx.emit(TextAreaEvent::Step { back: key == "up" });
                true
            }
            "up" | "down" if !alt && !ctrl && (shift || (self.editable && self.multiline)) => {
                let target = self.vertical(caret, if key == "up" { -1.0 } else { 1.0 });

                self.go(target, shift, cx);
                true
            }
            "home" | "end" if !alt && (self.editable || shift) => {
                let target = match (key, ctrl) {
                    ("home", true) => 0,
                    ("end", true) => self.text.len(),
                    ("home", false) => line_start(&self.text, caret),
                    _ => line_end(&self.text, caret),
                };

                self.go(target, shift, cx);
                true
            }
            _ if !self.editable => false,
            "z" if ctrl && !alt => {
                self.step_back(shift, cx);
                true
            }
            "y" if ctrl && !alt => {
                self.step_back(true, cx);
                true
            }
            "b" if ctrl && !alt && self.rich => {
                self.toggle_mark("**", cx);
                true
            }
            "i" if ctrl && !alt && self.rich => {
                self.toggle_mark("*", cx);
                true
            }
            // Cutting a hidden password would only lose it.
            "x" if ctrl && !alt && self.masked => true,
            "x" if ctrl && !alt => {
                self.copy(cx);

                if !self.selection.is_empty() {
                    self.replace(self.selection.clone(), "", cx);
                }

                true
            }
            "v" if ctrl && !alt => {
                if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                    self.replace(self.selection.clone(), &text, cx);
                }

                true
            }
            "backspace" if !alt => {
                let range = if !self.selection.is_empty() {
                    self.selection.clone()
                } else if ctrl {
                    self.word_before(caret)..caret
                } else {
                    previous_char(&self.text, caret)..caret
                };

                if !range.is_empty() {
                    self.replace(range, "", cx);
                }

                true
            }
            "delete" if !alt => {
                let range = if !self.selection.is_empty() {
                    self.selection.clone()
                } else if ctrl {
                    caret..self.word_after(caret)
                } else {
                    caret..next_char(&self.text, caret)
                };

                if !range.is_empty() {
                    self.replace(range, "", cx);
                }

                true
            }
            "enter" if !ctrl && !alt => {
                if self.multiline {
                    self.replace(self.selection.clone(), "\n", cx);
                } else {
                    cx.emit(TextAreaEvent::Submit);
                }

                true
            }
            "tab" => false,
            _ if ctrl || alt || modifiers.platform => false,
            _ => match keystroke
                .key_char
                .as_ref()
                .filter(|text| !text.chars().any(char::is_control))
            {
                Some(text) => {
                    let text = text.clone();

                    self.replace(self.selection.clone(), &text, cx);
                    true
                }
                None => false,
            },
        };

        if handled {
            // Not the window's (the launcher would also take it) nor the platform's (it would
            // insert the character a second time).
            cx.stop_propagation();
        } else {
            cx.emit(TextAreaEvent::Unhandled);
        }

        let _ = window;
    }

    // ---- Mouse -------------------------------------------------------------------------

    fn on_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.focus(&self.focus_handle, cx);

        let offset = self.index_for_point(event.position);

        match event.click_count {
            2 if self.masked => self.select_all(cx),
            2 => {
                self.selection = word_at(&self.text, offset);
                self.reversed = false;
            }
            count if count >= 3 => {
                self.selection = line_start(&self.text, offset)..line_end(&self.text, offset);
                self.reversed = false;
            }
            _ if event.modifiers.shift => self.select_to(offset, cx),
            _ => self.move_to(offset, cx),
        }

        self.selecting = true;
        cx.stop_propagation();
        cx.notify();
    }

    fn on_mouse_move(
        &mut self,
        event: &MouseMoveEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.selecting && event.pressed_button == Some(MouseButton::Left) {
            let offset = self.index_for_point(event.position);

            self.select_to(offset, cx);
        } else if self.selecting {
            self.selecting = false;
        }
    }

    fn on_mouse_up(&mut self, event: &MouseUpEvent, _window: &mut Window, cx: &mut Context<Self>) {
        let clicked = std::mem::take(&mut self.selecting) && self.selection.is_empty();

        if clicked && self.rich && event.click_count == 1 {
            let caret = self.caret();
            let link = spans(&self.text)
                .into_iter()
                .find(|span| span.look == Look::Link && span.range.contains(&caret));

            // Only on the letters: past the end of the line is for the caret.
            if let Some(link) = link
                && self
                    .rects_for(&link.range, self.bounds.unwrap_or_default())
                    .iter()
                    .any(|rect| rect.contains(&event.position))
            {
                cx.emit(TextAreaEvent::Link(self.text[link.range].trim().to_owned()));
            }
        }
    }

    // ---- Geometry (from the last paint) --------------------------------------------------

    fn line_for(&self, offset: usize) -> Option<&LaidLine> {
        self.lines.iter().rev().find(|line| line.start <= offset)
    }

    /// Where `offset` was drawn, in window coordinates (the top of its row).
    fn position_for(&self, offset: usize) -> Option<Point<Pixels>> {
        let bounds = self.bounds?;
        let line = self.line_for(offset)?;
        let local = line
            .layout
            .position_for_index(offset - line.start, self.style.line_height)?;

        Some(point(
            bounds.left() + local.x,
            bounds.top() + line.top + local.y,
        ))
    }

    /// The offset nearest to a window position.
    fn index_for_point(&self, position: Point<Pixels>) -> usize {
        let Some(bounds) = self.bounds else {
            return self.text.len();
        };

        if position.y < bounds.top() {
            return 0;
        }

        let y = position.y - bounds.top();
        let Some(line) = self.lines.iter().rev().find(|line| line.top <= y) else {
            return 0;
        };
        let local = point(position.x - bounds.left(), y - line.top);
        let height = line.layout.size(self.style.line_height).height;

        if local.y >= height {
            // Past the last row of the last line.
            return if std::ptr::eq(line, self.lines.last().unwrap_or(line)) {
                self.text.len()
            } else {
                line.start + line.layout.len()
            };
        }

        let index = match line
            .layout
            .closest_index_for_position(local, self.style.line_height)
        {
            Ok(index) | Err(index) => index,
        };

        clamp_boundary(&self.text, line.start + index)
    }

    /// The offset a row above (`-1`) or below (`1`) the caret, at the same x.
    fn vertical(&self, offset: usize, rows: f32) -> usize {
        match self.position_for(offset) {
            Some(position) => {
                let line_height = self.style.line_height;
                let target = point(
                    position.x,
                    position.y + line_height * rows + line_height / 2.,
                );

                self.index_for_point(target)
            }
            None if rows < 0. => 0,
            None => self.text.len(),
        }
    }

    /// The rectangles covering `range`, one per drawn row.
    fn rects_for(&self, range: &Range<usize>, bounds: Bounds<Pixels>) -> Vec<Bounds<Pixels>> {
        let line_height = self.style.line_height;
        let mut out = Vec::new();

        if range.is_empty() {
            return out;
        }

        for (index, line) in self.lines.iter().enumerate() {
            let end = line.start + line.layout.len();

            if range.end < line.start || range.start > end {
                continue;
            }

            let from = range.start.max(line.start) - line.start;
            let to = range.end.min(end) - line.start;
            let (Some(first), Some(last)) = (
                line.layout.position_for_index(from, line_height),
                line.layout.position_for_index(to, line_height),
            ) else {
                continue;
            };
            // A selection that runs on past this line covers its line break as a little space.
            let past = range.end > end && index + 1 < self.lines.len();
            let tail = if past { px(6.) } else { px(0.) };
            let top = bounds.top() + line.top;
            let mut y = first.y;

            while y <= last.y {
                let left = if y == first.y { first.x } else { px(0.) };
                let right = if y == last.y {
                    last.x + tail
                } else {
                    bounds.size.width
                };

                if right > left {
                    out.push(Bounds::from_corners(
                        point(bounds.left() + left, top + y),
                        point(bounds.left() + right, top + y + line_height),
                    ));
                }

                y += line_height;
            }
        }

        out
    }

    fn runs(&self, len: usize) -> Vec<TextRun> {
        let font = gpui::Font {
            weight: self.style.font_weight,
            ..gpui::font(self.style.font_family.clone())
        };
        let base = TextRun {
            len,
            font,
            color: if self.text.is_empty() {
                self.style.placeholder
            } else {
                self.style.text
            },
            background_color: None,
            underline: None,
            strikethrough: None,
        };

        if self.rich && self.marked.is_none() && !self.text.is_empty() {
            return self.rich_runs(&base);
        }

        match self.marked.as_ref() {
            Some(marked) if !self.text.is_empty() => [
                TextRun {
                    len: marked.start,
                    ..base.clone()
                },
                TextRun {
                    len: marked.end - marked.start,
                    underline: Some(gpui::UnderlineStyle {
                        color: Some(base.color),
                        thickness: px(1.),
                        wavy: false,
                    }),
                    ..base.clone()
                },
                TextRun {
                    len: len - marked.end,
                    ..base
                },
            ]
            .into_iter()
            .filter(|run| run.len > 0)
            .collect(),
            _ => vec![base],
        }
    }
}

impl TextArea {
    /// The text's runs with its Markdown shown.
    fn rich_runs(&self, base: &TextRun) -> Vec<TextRun> {
        let mut runs = Vec::new();
        let mut at = 0;
        let plain = |len: usize| TextRun {
            len,
            ..base.clone()
        };

        for Span { range, look } in spans(&self.text) {
            if range.start > at {
                runs.push(plain(range.start - at));
            }

            let mut run = plain(range.len());

            match look {
                Look::Mark => run.color = self.style.placeholder,
                Look::Bold => run.font.weight = gpui::FontWeight::BOLD,
                Look::Italic => run.font.style = gpui::FontStyle::Italic,
                Look::Strike => {
                    run.strikethrough = Some(gpui::StrikethroughStyle {
                        thickness: px(1.),
                        color: None,
                    });
                }
                Look::Code => {
                    run.font.family = crate::theme::MONO.into();
                    run.background_color = Some(self.ink.code_bg);
                }
                Look::Link => {
                    run.color = self.ink.link;
                    run.background_color = Some(self.ink.link_bg);
                    run.font.weight = gpui::FontWeight::MEDIUM;
                }
            }

            at = range.end;
            runs.push(run);
        }

        if at < base.len {
            runs.push(plain(base.len - at));
        }

        runs
    }
}

impl Render for TextArea {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id(ElementId::from(("text-area", cx.entity_id())))
            .track_focus(&self.focus_handle)
            .w_full()
            .cursor(CursorStyle::IBeam)
            .on_key_down(cx.listener(Self::on_key_down))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .child(TextAreaElement { area: cx.entity() })
    }
}

impl EntityInputHandler for TextArea {
    fn text_for_range(
        &mut self,
        range_utf16: Range<usize>,
        actual_range: &mut Option<Range<usize>>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<String> {
        if self.masked {
            return None;
        }

        let range = range_to_byte(&self.text, &range_utf16);

        actual_range.replace(range_to_utf16(&self.text, &range));
        self.text.get(range).map(str::to_owned)
    }

    fn selected_text_range(
        &mut self,
        _ignore_disabled_input: bool,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: range_to_utf16(&self.text, &self.selection),
            reversed: self.reversed,
        })
    }

    fn set_selected_text_range(
        &mut self,
        range_utf16: Range<usize>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.selection = range_to_byte(&self.text, &range_utf16);
        self.reversed = false;
        cx.notify();
    }

    fn marked_text_range(
        &self,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Range<usize>> {
        self.marked
            .as_ref()
            .map(|range| range_to_utf16(&self.text, range))
    }

    fn unmark_text(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        self.marked = None;
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.editable {
            return;
        }

        let range = range_utf16
            .map(|range| range_to_byte(&self.text, &range))
            .or_else(|| self.marked.clone())
            .unwrap_or_else(|| self.selection.clone());

        self.replace(range, new_text, cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        new_selected_range_utf16: Option<Range<usize>>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.editable {
            return;
        }

        let range = range_utf16
            .map(|range| range_to_byte(&self.text, &range))
            .or_else(|| self.marked.clone())
            .unwrap_or_else(|| self.selection.clone());

        self.text.replace_range(range.clone(), new_text);
        self.marked = (!new_text.is_empty()).then(|| range.start..range.start + new_text.len());

        let start_utf16 = byte_to_utf16(&self.text, range.start);
        let inserted_utf16 = new_text.encode_utf16().count();

        self.selection = match new_selected_range_utf16 {
            Some(selected) => {
                let start =
                    utf16_to_byte(&self.text, start_utf16 + selected.start.min(inserted_utf16));
                let end = utf16_to_byte(&self.text, start_utf16 + selected.end.min(inserted_utf16));

                start..end.max(start)
            }
            None => {
                let caret = range.start + new_text.len();

                caret..caret
            }
        };
        self.reversed = false;
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        bounds: Bounds<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let range = range_to_byte(&self.text, &range_utf16);
        let start = self.position_for(range.start)?;
        let end = self.position_for(range.end).unwrap_or(start);
        let _ = bounds;

        Some(Bounds::from_corners(
            start,
            point(end.x.max(start.x), start.y + self.style.line_height),
        ))
    }

    fn character_index_for_point(
        &mut self,
        point: Point<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        let offset = self.index_for_point(point);

        Some(byte_to_utf16(&self.text, offset))
    }
}

/// Draws the text, the selection, the search matches and the caret.
struct TextAreaElement {
    area: Entity<TextArea>,
}

/// The text to lay out: the placeholder when there is none (laid out the same way).
fn display_text(area: &TextArea) -> SharedString {
    if area.text.is_empty() {
        area.placeholder.clone()
    } else if area.masked {
        SharedString::from(mask(&area.text))
    } else {
        SharedString::from(area.text.clone())
    }
}

/// Stars for `text`, as many bytes long as it is, so every offset into it stays valid.
fn mask(text: &str) -> String {
    "*".repeat(text.len())
}

impl Element for TextAreaElement {
    type RequestLayoutState = ();
    type PrepaintState = Vec<LaidLine>;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let area = self.area.read(cx);
        let text = display_text(area);
        let runs = area.runs(text.len());
        let font_size = area.style.font_size;
        let line_height = area.style.line_height;
        let mut style = Style::default();

        style.size.width = gpui::relative(1.).into();

        let layout = window.request_measured_layout(style, move |known, available, window, _cx| {
            let width = known.width.or(match available.width {
                gpui::AvailableSpace::Definite(width) => Some(width),
                _ => None,
            });
            let height = window
                .text_system()
                .shape_text(text.clone(), font_size, &runs, width, None)
                .map(|lines| {
                    lines
                        .iter()
                        .map(|line| line.size(line_height).height)
                        .fold(px(0.), |sum, height| sum + height)
                })
                .unwrap_or(line_height)
                .max(line_height);

            size(width.unwrap_or(px(0.)), height)
        });

        (layout, ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        let area = self.area.read(cx);
        let text = display_text(area);
        let runs = area.runs(text.len());
        let line_height = area.style.line_height;
        let shaped = window
            .text_system()
            .shape_text(
                text,
                area.style.font_size,
                &runs,
                Some(bounds.size.width),
                None,
            )
            .unwrap_or_default();
        let mut laid = Vec::with_capacity(shaped.len());
        let mut start = 0;
        let mut top = px(0.);

        for layout in shaped {
            let len = layout.len();
            let height = layout.size(line_height).height;

            laid.push(LaidLine { start, top, layout });
            start += len + 1;
            top += height;
        }

        laid
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        lines: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let lines = std::mem::take(lines);

        // Hand the laid-out lines to the area first: its geometry helpers use them.
        self.area.update(cx, |area, _| {
            area.lines = lines;
            area.bounds = Some(bounds);
        });

        let area = self.area.read(cx);
        let focus_handle = area.focus_handle.clone();
        let focused = focus_handle.is_focused(window);
        let style = area.style.clone();
        let empty = area.text.is_empty();
        let mut quads = Vec::new();

        if !empty {
            for (index, range) in area.highlights.iter().enumerate() {
                let color = if Some(index) == area.current {
                    style.highlight_current
                } else {
                    style.highlight
                };

                for rect in area.rects_for(range, bounds) {
                    quads.push(fill(rect, color));
                }
            }

            for rect in area.rects_for(&area.selection, bounds) {
                quads.push(fill(rect, style.selection));
            }
        }

        let caret = (focused && area.editable && area.selection.is_empty())
            .then(|| area.position_for(if empty { 0 } else { area.caret() }))
            .flatten()
            .or_else(|| (focused && area.editable && empty).then_some(bounds.origin))
            .map(|position| {
                fill(
                    Bounds::new(position, size(px(1.5), style.line_height)),
                    style.caret,
                )
            });
        let editable = area.editable;

        for quad in quads {
            window.paint_quad(quad);
        }

        // Painting needs `cx` mutably: take the lines out of the area for it.
        let lines = self
            .area
            .update(cx, |area, _| std::mem::take(&mut area.lines));

        for line in &lines {
            let origin = point(bounds.left(), bounds.top() + line.top);
            let _ = line.layout.paint(
                origin,
                style.line_height,
                TextAlign::Left,
                Some(bounds),
                window,
                cx,
            );
        }

        self.area.update(cx, |area, _| area.lines = lines);

        if let Some(caret) = caret {
            window.paint_quad(caret);
        }

        if editable {
            window.handle_input(
                &focus_handle,
                ElementInputHandler::new(bounds, self.area.clone()),
                cx,
            );
        }
    }
}

// ---- Markdown ----------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Look {
    /// The marks themselves.
    Mark,
    Bold,
    Italic,
    Strike,
    Code,
    Link,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Span {
    range: Range<usize>,
    look: Look,
}

const MARKS: [(&str, &str, Look); 5] = [
    ("[[", "]]", Look::Link),
    ("**", "**", Look::Bold),
    ("~~", "~~", Look::Strike),
    ("`", "`", Look::Code),
    ("*", "*", Look::Italic),
];
const PREFIXES: [&str; 5] = ["### ", "## ", "# ", "> ", "- "];

/// The parts of `text` that Markdown shows differently, in order, never overlapping.
fn spans(text: &str) -> Vec<Span> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut push = |range: Range<usize>, look| out.push(Span { range, look });

    for line in text.split('\n') {
        let end = start + line.len();
        let mut at = start;

        if let Some(prefix) = PREFIXES.into_iter().find(|prefix| line.starts_with(prefix)) {
            at += prefix.len();
            push(start..at, Look::Mark);

            if prefix.starts_with('#') {
                if at < end {
                    push(at..end, Look::Bold);
                }

                start = end + 1;
                continue;
            }
        }

        while at < end {
            let rest = &text[at..end];
            let found = MARKS.into_iter().find_map(|(open, close, look)| {
                let inner = rest.strip_prefix(open)?;
                let length = inner.find(close)?;
                let words = &inner[..length];
                // `2 * 3 * 4` is not italic.
                let tight = !words.is_empty()
                    && (look == Look::Link
                        || (!words.starts_with(char::is_whitespace)
                            && !words.ends_with(char::is_whitespace)));

                tight.then_some((open.len(), length, close.len(), look))
            });

            match found {
                Some((open, length, close, look)) => {
                    let inner = at + open;

                    push(at..inner, Look::Mark);
                    push(inner..inner + length, look);
                    push(inner + length..inner + length + close, Look::Mark);
                    at = inner + length + close;
                }
                None => at = next_char(text, at),
            }
        }

        start = end + 1;
    }

    out
}

/// What to replace, and with what, to put `mark` around the selection or take it away.
fn marked(text: &str, selection: &Range<usize>, mark: &str) -> (Range<usize>, String) {
    let mut range = selection.clone();

    if range.is_empty() && text[range.start..].starts_with(is_word) {
        range = word_at(text, range.start);
    }

    let words = &text[range.clone()];
    let around = text[..range.start].ends_with(mark) && text[range.end..].starts_with(mark);

    if around && !words.is_empty() {
        return (
            range.start - mark.len()..range.end + mark.len(),
            words.to_owned(),
        );
    }

    match words
        .strip_prefix(mark)
        .and_then(|words| words.strip_suffix(mark))
    {
        Some(inner) if !inner.is_empty() => (range.clone(), inner.to_owned()),
        // A mark holds within one line only.
        _ => {
            let lines: Vec<String> = words
                .split('\n')
                .map(|line| {
                    if line.trim().is_empty() && words.contains('\n') {
                        line.to_owned()
                    } else {
                        format!("{mark}{line}{mark}")
                    }
                })
                .collect();

            (range, lines.join("\n"))
        }
    }
}

/// `lines` with `prefix` before each, or without it when all have it.
fn prefixed(lines: &str, prefix: &str) -> String {
    let all = lines.split('\n').all(|line| line.starts_with(prefix));

    lines
        .split('\n')
        .map(|line| {
            if all {
                line[prefix.len()..].to_owned()
            } else {
                let bare = PREFIXES
                    .into_iter()
                    .find_map(|prefix| line.strip_prefix(prefix))
                    .unwrap_or(line);

                format!("{prefix}{bare}")
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// `text` without Markdown marks. Links stay links.
fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut at = 0;

    for span in spans(text) {
        out.push_str(&text[at..span.range.start]);

        let words = &text[span.range.clone()];

        if span.look != Look::Mark || matches!(words, "[[" | "]]") {
            out.push_str(words);
        }

        at = span.range.end;
    }

    out.push_str(&text[at..]);

    // Marks inside a heading show once its own is gone.
    if out.len() < text.len() {
        plain(&out)
    } else {
        out
    }
}

// ---- Text positions ----------------------------------------------------------------------

/// `offset`, moved back to a character boundary when it is inside one.
fn clamp_boundary(text: &str, offset: usize) -> usize {
    let mut offset = offset.min(text.len());

    while !text.is_char_boundary(offset) {
        offset -= 1;
    }

    offset
}

pub fn previous_char(text: &str, offset: usize) -> usize {
    text[..offset]
        .char_indices()
        .next_back()
        .map_or(0, |(index, _)| index)
}

pub fn next_char(text: &str, offset: usize) -> usize {
    text[offset..]
        .chars()
        .next()
        .map_or(text.len(), |c| offset + c.len_utf8())
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// The start of the word before `offset` (skipping spaces and punctuation first).
pub fn previous_word(text: &str, offset: usize) -> usize {
    let before: Vec<(usize, char)> = text[..offset].char_indices().collect();
    let mut index = before.len();

    while index > 0 && !is_word(before[index - 1].1) {
        index -= 1;
    }

    while index > 0 && is_word(before[index - 1].1) {
        index -= 1;
    }

    before.get(index).map_or(0, |(at, _)| *at)
}

/// The end of the word after `offset`.
pub fn next_word(text: &str, offset: usize) -> usize {
    let mut chars = text[offset..].char_indices().peekable();
    let mut end = offset;

    while let Some((at, c)) = chars.peek().copied() {
        if is_word(c) {
            break;
        }

        end = offset + at + c.len_utf8();
        chars.next();
    }

    while let Some((at, c)) = chars.peek().copied() {
        if !is_word(c) {
            break;
        }

        end = offset + at + c.len_utf8();
        chars.next();
    }

    end.max(offset)
}

/// The word (or run of other characters) around `offset`.
pub fn word_at(text: &str, offset: usize) -> Range<usize> {
    let offset = clamp_boundary(text, offset);
    let Some(c) = text[offset..]
        .chars()
        .next()
        .or_else(|| text[..offset].chars().next_back())
    else {
        return offset..offset;
    };
    let same =
        |other: char| is_word(other) == is_word(c) && !other.is_whitespace() == !c.is_whitespace();
    let start = text[..offset]
        .char_indices()
        .rev()
        .take_while(|(_, other)| same(*other))
        .last()
        .map_or(offset, |(index, _)| index);
    let end = text[offset..]
        .char_indices()
        .take_while(|(_, other)| same(*other))
        .last()
        .map_or(offset, |(index, other)| offset + index + other.len_utf8());

    start..end
}

pub fn line_start(text: &str, offset: usize) -> usize {
    text[..offset].rfind('\n').map_or(0, |index| index + 1)
}

pub fn line_end(text: &str, offset: usize) -> usize {
    text[offset..]
        .find('\n')
        .map_or(text.len(), |index| offset + index)
}

/// Every case-insensitive match of `needle` in `text`, as byte ranges of `text`.
pub fn find_all(text: &str, needle: &str) -> Vec<Range<usize>> {
    let needle: Vec<char> = needle.trim().chars().flat_map(char::to_lowercase).collect();

    if needle.is_empty() {
        return Vec::new();
    }

    // Lower-casing can change lengths, so compare character by character on the original.
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let mut out = Vec::new();
    let mut index = 0;

    while index < chars.len() {
        let mut matched = 0;
        let mut cursor = index;
        let mut needle_at = 0;

        while needle_at < needle.len() && cursor < chars.len() {
            let lower: Vec<char> = chars[cursor].1.to_lowercase().collect();

            if needle[needle_at..].starts_with(&lower) {
                needle_at += lower.len();
                cursor += 1;
                matched += 1;
            } else {
                break;
            }
        }

        if needle_at == needle.len() && matched > 0 {
            let start = chars[index].0;
            let end = chars.get(cursor).map_or(text.len(), |(at, _)| *at);

            out.push(start..end);
            index = cursor;
        } else {
            index += 1;
        }
    }

    out
}

// region:    --- Tests

#[cfg(test)]
#[path = "text_area_tests.rs"]
mod tests;

// endregion: --- Tests
