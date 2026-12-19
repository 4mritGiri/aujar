//! A block of text you can select and, when allowed, edit: wrapped to its width, any number of
//! lines.
//!
//! * Mouse: press and drag to select, double-click for a word, triple-click for a line,
//!   Shift+click to extend.
//! * Keys: arrows, Home/End (Shift extends, Ctrl moves by word), Ctrl+A, Ctrl+C; when editable
//!   also typing, Backspace/Delete, Enter (a new line, or [`TextAreaEvent::Submit`] in a
//!   single-line field), Ctrl+X/V and input methods (IME).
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
    selecting: bool,
    style: TextAreaStyle,
    /// Search matches, and which one is current.
    highlights: Vec<Range<usize>>,
    current: Option<usize>,
    /// From the last paint, for the mouse and the input method.
    lines: Vec<LaidLine>,
    bounds: Option<Bounds<Pixels>>,
}

impl EventEmitter<TextAreaEvent> for TextArea {}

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
            selecting: false,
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
        cx.notify();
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

    fn copy(&self, cx: &mut Context<Self>) {
        if !self.selection.is_empty() {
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
            "escape" => {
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
                        previous_word(&self.text, caret)
                    } else {
                        previous_char(&self.text, caret)
                    }
                } else if !shift && !ctrl && !self.selection.is_empty() {
                    self.selection.end
                } else if ctrl {
                    next_word(&self.text, caret)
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
                    previous_word(&self.text, caret)..caret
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
                    caret..next_word(&self.text, caret)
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

    fn on_mouse_up(
        &mut self,
        _event: &MouseUpEvent,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) {
        self.selecting = false;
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
    } else {
        SharedString::from(area.text.clone())
    }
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
