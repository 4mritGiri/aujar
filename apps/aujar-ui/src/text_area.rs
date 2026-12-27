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

use crate::formula;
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
    /// Of code: its keywords, texts, comments and numbers.
    pub code: [Hsla; 4],
    /// Of a tooltip: what is behind it, its letters, its border.
    pub tip: [u32; 3],
}

/// Something shown in the text that is not in it: what a sum comes to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ghost {
    pub at: usize,
    /// Stands in place of the whole text while that is not typed in.
    pub stands: bool,
    pub text: String,
    pub look: GhostLook,
    /// What the mouse is told on it.
    pub tip: Option<String>,
    /// What Tab puts into the text, and in place of what.
    pub commits: Option<(Range<usize>, String)>,
}

impl Ghost {
    /// What is drawn in place of `range`: behind a formula that is typed in, its answer.
    fn drawn(&self, range: &Range<usize>) -> std::borrow::Cow<'_, str> {
        if self.stands && range.is_empty() {
            format!("  = {}", self.text).into()
        } else {
            self.text.as_str().into()
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GhostLook {
    Answer,
    /// Something else is written there than the sum comes to.
    Stale,
    /// There is no answer, and `tip` says why.
    Trouble,
}

/// What a piece of a sum is, to be softly colored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tint {
    Name,
    Unit,
}

/// The sums in a text.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Sums {
    /// From first to last.
    pub ghosts: Vec<Ghost>,
    pub tints: Vec<(Range<usize>, Tint)>,
    /// Space writes an answer into the text too.
    pub eager: bool,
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
    /// A click on a `[name](address)`, with the address.
    Url(String),
    /// Enter in a part of a page: [`TextArea::split_off`] gives what goes into the next.
    Split,
    /// Backspace at the start of a part, or Delete at its end (`next`).
    Join { next: bool },
    /// The caret goes out of a part: Up or Left (`back`), Down or Right. `row` for Up and Down,
    /// which keep how far right it is; `extend` with Shift.
    Leave { back: bool, row: bool, extend: bool },
    /// Ctrl+A in a part that is selected already.
    All,
    /// Ctrl+V in a part of more than some words: the owner reads the clipboard.
    Paste,
    /// Ctrl+Z in a part, or (`again`) Ctrl+Y: the page has the steps.
    Undo { again: bool },
    /// A click on words marked with [`TextArea::set_noted`].
    Noted(usize),
    /// The mouse is on this place in a text with sums, or left it.
    Over(Option<usize>),
    /// A key the area left to the window (a read-only area and a letter, Up, Enter, ...).
    Unhandled,
}

/// A part of the text that is not drawn as it is written.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Fold {
    range: Range<usize>,
    /// How many letters stand for it: none, or as many as make room for its formula.
    shown: usize,
    /// The answer that stands there, by its number.
    ghost: Option<usize>,
}

impl Fold {
    fn gone(range: Range<usize>) -> Self {
        Self::room(range, 0)
    }

    fn room(range: Range<usize>, shown: usize) -> Self {
        Self {
            range,
            shown,
            ghost: None,
        }
    }
}

/// The place in the text for one in what is drawn.
fn unfolded(folds: &[Fold], shown: usize) -> usize {
    // How far what comes next is behind in what is drawn.
    let mut at = shown;

    for fold in folds {
        if fold.range.start > at {
            break;
        }

        if at < fold.range.start + fold.shown {
            // On a formula: before it, or behind it.
            return if (at - fold.range.start) * 2 < fold.shown {
                fold.range.start
            } else {
                fold.range.end
            };
        }

        at = at + fold.range.len() - fold.shown;
    }

    at
}

/// The place in what is drawn for one in the text.
fn folded_at(folds: &[Fold], offset: usize) -> usize {
    let (mut gone, mut more) = (0, 0);

    for fold in folds {
        // The caret stands before an answer, not behind it.
        if fold.ghost.is_some() && fold.range == (offset..offset) {
            break;
        }

        if fold.range.end <= offset {
            gone += fold.range.len();
            more += fold.shown;
        } else {
            if fold.range.start < offset {
                gone += offset - fold.range.start;
            }

            break;
        }
    }

    offset + more - gone
}

/// Keeps the room for a formula: a line is never broken between two of them.
const FILLER: &str = ".";

/// What a line looked like when last drawn: where it starts in the text, its layout, and how
/// far down the area it begins.
struct LaidLine {
    start: usize,
    top: Pixels,
    layout: WrappedLine,
    /// How far in each of its rows begins, and how wide it is.
    rows: Vec<(Pixels, Pixels)>,
}

/// Room for the caret behind the last letter, where that is at the edge.
const CARET_ROOM: Pixels = px(2.);

/// How wide a field is for its letters.
fn room_for(align: TextAlign, wide: Pixels) -> Pixels {
    match align {
        TextAlign::Right => (wide - CARET_ROOM).max(px(0.)),
        _ => wide,
    }
}

/// Where the rows of a line begin, and how wide they are.
fn rows_of(layout: &WrappedLine, align: TextAlign, wide: Pixels) -> Vec<(Pixels, Pixels)> {
    let ends = layout
        .wrap_boundaries()
        .iter()
        .filter_map(|end| {
            let run = layout.runs().get(end.run_ix)?;

            Some(run.glyphs.get(end.glyph_ix)?.position.x)
        })
        .chain([layout.unwrapped_layout.width]);
    let mut from = px(0.);

    ends.map(|end| {
        let long = end - from;

        from = end;

        let left = match align {
            TextAlign::Left => px(0.),
            TextAlign::Center => (wide - long) / 2.,
            TextAlign::Right => wide - long,
        };

        (left, long)
    })
    .collect()
}

impl LaidLine {
    /// The row at this height, and where it begins.
    fn row(&self, y: Pixels, high: Pixels) -> (Pixels, Pixels) {
        // In the middle of the row, where rounding does no harm.
        let at = ((y + high * 0.5) / high) as usize;

        self.rows.get(at).copied().unwrap_or_default()
    }

    /// Where a letter is, from the start of the line.
    fn position(&self, index: usize, high: Pixels) -> Option<Point<Pixels>> {
        let at = self.layout.position_for_index(index, high)?;

        Some(point(at.x + self.row(at.y, high).0, at.y))
    }

    /// A place in the line, as it is when its rows begin at the left.
    fn unshifted(&self, place: Point<Pixels>, high: Pixels) -> Point<Pixels> {
        let left = self
            .rows
            .get((place.y / high) as usize)
            .map_or(px(0.), |(left, _)| *left);

        point(place.x - left, place.y)
    }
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
    /// One block of a page: it tells its owner when the caret leaves it, and its Markdown marks
    /// are hidden while it has no focus.
    part: bool,
    /// Enter breaks the line, also in a part.
    breaks: bool,
    /// Shown as code in this language.
    code: Option<String>,
    /// Its placeholder shows only while it has the focus.
    quiet: bool,
    /// How far in its first line starts.
    indent: Pixels,
    /// Only as wide as its text, for what is in the middle or at the right.
    hugs: bool,
    /// Where its rows are.
    align: TextAlign,
    /// The link the mouse went down on.
    pressed: Option<TextAreaEvent>,
    /// What was left out, or drawn as a formula, when last drawn.
    hidden: Vec<Fold>,
    /// The color of links, and the backgrounds of links and code.
    ink: RichInk,
    undo: Vec<(String, usize)>,
    redo: Vec<(String, usize)>,
    /// The last edit typed on from here: the next letter joins its undo step.
    typing: Option<usize>,
    style: TextAreaStyle,
    /// What its sums come to, once it was asked for.
    sums: Option<Sums>,
    /// Esc: the answers are not shown until the text changes.
    hushed: bool,
    /// Softly marked: what belongs to what the mouse is on.
    glow: Vec<Range<usize>>,
    /// Underlined: what a comment is about, and whether that one is looked at.
    noted: Vec<(Range<usize>, bool)>,
    /// One row while it is not typed in: what does not fit is not seen.
    cut: bool,
    /// Where the mouse is, and what it is told there.
    over: Option<usize>,
    tip: Option<String>,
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
            part: false,
            breaks: false,
            code: None,
            quiet: false,
            indent: px(0.),
            hugs: false,
            align: TextAlign::Left,
            pressed: None,
            hidden: Vec::new(),
            ink: RichInk::default(),
            undo: Vec::new(),
            redo: Vec::new(),
            typing: None,
            style,
            sums: None,
            hushed: false,
            glow: Vec::new(),
            noted: Vec::new(),
            cut: false,
            over: None,
            tip: None,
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

    /// The colors of its sums, in a text without Markdown.
    pub fn sum_ink(mut self, ink: RichInk) -> Self {
        self.ink = ink;
        self
    }

    /// Show Markdown (`**bold**`, `# heading`, `[[link]]`) in the text as it is written.
    pub fn rich(mut self, ink: RichInk) -> Self {
        self.rich = true;
        self.ink = ink;
        self
    }

    /// One block of a page.
    pub fn part(mut self) -> Self {
        self.part = true;
        self
    }

    /// Only as wide as its text.
    pub fn hugging(mut self, hugs: bool) -> Self {
        self.hugs = hugs;
        self
    }

    /// Its rows at the left, in the middle or at the right.
    pub fn set_align(&mut self, align: TextAlign, cx: &mut Context<Self>) {
        if self.align != align {
            self.align = align;
            cx.notify();
        }
    }

    /// What a part looks like now: `code` is a language, and `breaks` whether Enter stays in it.
    pub fn set_look(
        &mut self,
        style: TextAreaStyle,
        placeholder: impl Into<SharedString>,
        code: Option<String>,
        breaks: bool,
        quiet: bool,
        cx: &mut Context<Self>,
    ) {
        self.style = style;
        self.placeholder = placeholder.into();
        self.rich = code.is_none();
        self.code = code;
        self.breaks = breaks;
        self.quiet = quiet;
        cx.notify();
    }

    /// Whether it can be typed in. Without, its marks stay hidden and formulas drawn also while
    /// it is selected in.
    pub fn set_editable(&mut self, editable: bool, cx: &mut Context<Self>) {
        if self.editable != editable {
            self.editable = editable;
            self.marked = None;
            cx.notify();
        }
    }

    pub fn set_indent(&mut self, indent: Pixels, cx: &mut Context<Self>) {
        if self.indent != indent {
            self.indent = indent;
            cx.notify();
        }
    }

    /// Take the text after the caret away; returns it. Not reported as an edit.
    pub fn split_off(&mut self, cx: &mut Context<Self>) -> String {
        let end = self.selection.end;
        let rest = self.text.split_off(end);

        self.forget_sums();

        self.text.truncate(self.selection.start);
        self.put_caret(self.selection.start, cx);
        rest
    }

    pub fn put_caret(&mut self, offset: usize, cx: &mut Context<Self>) {
        let offset = clamp_boundary(&self.text, offset);

        self.move_to(offset, cx);
    }

    pub fn caret_offset(&self) -> usize {
        self.caret()
    }

    /// Put the caret on the last row (`back`) or the first one: as far right as `x`, else at
    /// the text's end or start.
    pub fn enter(&mut self, back: bool, x: Option<Pixels>, cx: &mut Context<Self>) {
        let offset = match (self.bounds, x) {
            (Some(bounds), Some(x)) => {
                let half = self.style.line_height * 0.5;
                let y = if back {
                    bounds.bottom() - half
                } else {
                    bounds.top() + half
                };

                self.index_for_point(point(x, y))
            }
            _ if back => self.text.len(),
            _ => 0,
        };

        self.move_to(offset, cx);
    }

    /// Where it was last drawn.
    pub fn bounds(&self) -> Option<Bounds<Pixels>> {
        self.bounds
    }

    pub fn has_selection(&self) -> bool {
        !self.selection.is_empty()
    }

    /// Whether the mouse is selecting now.
    pub fn is_selecting(&self) -> bool {
        self.selecting
    }

    /// The top left of the selection when last drawn.
    pub fn selection_point(&self) -> Option<Point<Pixels>> {
        self.position_for(self.selection.start)
    }

    /// The text with what its sums come to, as it is shown while it is typed in.
    pub fn text_with_ghosts(&self) -> String {
        let mut out = self.text.clone();

        for ghost in self.ghosts().iter().rev() {
            if out.is_char_boundary(ghost.at) {
                out.insert_str(ghost.at, &ghost.drawn(&(ghost.at..ghost.at)));
            }
        }

        out
    }

    /// What is not shown as written while the text is not being edited: marks, and formulas.
    fn folded(&self, window: &Window) -> Vec<Fold> {
        let at_rest =
            self.highlights.is_empty() && !(self.editable && self.focus_handle.is_focused(window));
        let mut folds = self.folded_marks(at_rest, window);

        for (index, ghost) in self.ghosts().iter().enumerate() {
            let range = if ghost.stands && at_rest {
                folds.retain(|fold| fold.range == (0..0));
                0..self.text.len()
            } else {
                ghost.at..ghost.at
            };
            let inside =
                |fold: &Fold| fold.range.start < range.start && range.start < fold.range.end;

            if !folds.iter().any(inside) {
                folds.push(Fold {
                    shown: ghost.drawn(&range).len(),
                    range,
                    ghost: Some(index),
                });
            }
        }

        folds.sort_by_key(|fold| (fold.range.start, fold.range.end));
        folds
    }

    fn folded_marks(&self, at_rest: bool, window: &Window) -> Vec<Fold> {
        let fold = self.part && self.rich && self.marked.is_none() && at_rest;
        let mut hidden: Vec<Fold> = Vec::new();
        let mut filler = None;

        if self.indent > px(0.) && !self.text.is_empty() && self.marked.is_none() {
            let wide = *filler.get_or_insert_with(|| self.filler(window));

            hidden.push(Fold::room(
                0..0,
                (f32::from(self.indent) / wide).round() as usize,
            ));
        }

        if !fold {
            return hidden;
        }

        for span in inline_spans(&self.text) {
            match span.look {
                Look::Mark => hidden.push(Fold::gone(span.range)),
                Look::Link => {
                    // `[[Title|words]]` shows the words.
                    if let Some(bar) = self.text[span.range.clone()].find('|') {
                        hidden.push(Fold::gone(span.range.start..span.range.start + bar + 1));
                    }
                }
                Look::Math => {
                    let wide = *filler.get_or_insert_with(|| self.filler(window));
                    let size = f32::from(self.style.font_size) * MATH;

                    // One that cannot be drawn stays as it is written.
                    if let Some(room) =
                        formula::room(inside(&self.text[span.range.clone()]), false, size)
                    {
                        hidden.push(Fold::room(
                            span.range,
                            (room.wide / wide).ceil().max(1.) as usize,
                        ));
                    }
                }
                _ => {}
            }
        }

        hidden
    }

    // ---- Sums --------------------------------------------------------------------------

    /// What the sums in the text come to. `None` when nobody works them out.
    pub fn set_sums(&mut self, sums: Option<Sums>, cx: &mut Context<Self>) {
        if self.sums != sums {
            self.sums = sums;
            self.tip = None;
            cx.notify();
        }
    }

    /// Mark these places softly.
    pub fn set_glow(&mut self, glow: Vec<Range<usize>>, cx: &mut Context<Self>) {
        if self.glow != glow {
            self.glow = glow;
            cx.notify();
        }
    }

    /// Underline these words, which have comments; those of the one looked at are marked too.
    pub fn set_noted(&mut self, noted: Vec<(Range<usize>, bool)>, cx: &mut Context<Self>) {
        if self.noted != noted {
            self.noted = noted;
            cx.notify();
        }
    }

    pub fn set_cut(&mut self, cut: bool, cx: &mut Context<Self>) {
        if self.cut != cut {
            self.cut = cut;
            cx.notify();
        }
    }

    /// How wide its rows get: not limited while they are cut off.
    fn row_width(&self, room: Option<Pixels>, window: &Window) -> Option<Pixels> {
        room.filter(|_| !self.cut || self.focus_handle.is_focused(window))
    }

    /// Their places are not right any more.
    fn forget_sums(&mut self) {
        self.hushed = false;
        self.glow.clear();
        self.tip = None;

        if let Some(sums) = &mut self.sums {
            sums.ghosts.clear();
            sums.tints.clear();
        }
    }

    /// Text `range` becomes `len` long: what is after it moves along.
    fn shift_sums(&mut self, range: &Range<usize>, len: usize) {
        self.hushed = false;
        self.glow.clear();
        self.tip = None;

        let Some(sums) = &mut self.sums else {
            return;
        };
        let moved = |at: usize| at - range.end + range.start + len;

        // The one typed at is not known yet: it is worked out before this is drawn, except in
        // a very long note.
        sums.ghosts.retain_mut(|ghost| {
            ghost.commits = None;

            if ghost.stands {
                return false;
            }

            if ghost.at > range.end {
                ghost.at = moved(ghost.at);
                return true;
            }

            ghost.at < range.start
        });
        sums.tints.retain_mut(|(tint, _)| {
            if tint.start >= range.end {
                *tint = moved(tint.start)..moved(tint.end);
                return true;
            }

            tint.end <= range.start
        });
    }

    fn ghosts(&self) -> &[Ghost] {
        match &self.sums {
            Some(sums) if !self.hushed && self.marked.is_none() && !self.masked => &sums.ghosts,
            _ => &[],
        }
    }

    /// The answer the caret stands before, when it can be written there.
    fn offered(&self) -> Option<&Ghost> {
        let caret = self.caret();

        self.ghosts()
            .iter()
            .find(|ghost| ghost.at == caret && ghost.commits.is_some())
            .filter(|_| self.editable && self.selection.is_empty())
    }

    fn write_answer(&mut self, cx: &mut Context<Self>) -> bool {
        let Some((range, text)) = self.offered().and_then(|ghost| ghost.commits.clone()) else {
            return false;
        };

        self.replace(range, &text, cx);
        true
    }

    /// A key pressed while an answer is offered at the caret; `true` when it was for that.
    /// Tab writes it, Esc hides it, and Enter writes it, and then goes on when `eager`.
    pub fn sum_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) -> bool {
        let modifiers = &event.keystroke.modifiers;

        if modifiers.control || modifiers.alt || modifiers.platform || modifiers.shift {
            return false;
        }

        let Some(look) = self.offered().map(|ghost| ghost.look) else {
            return false;
        };
        let eager = self.sums.as_ref().is_some_and(|sums| sums.eager);
        let fresh = look == GhostLook::Answer;

        match event.keystroke.key.as_str() {
            "tab" => self.write_answer(cx),
            "enter" if fresh => self.write_answer(cx) && !eager,
            "space" if fresh && eager => {
                self.write_answer(cx);
                false
            }
            "escape" => {
                self.hushed = true;
                cx.notify();
                true
            }
            _ => false,
        }
    }

    /// Change a part of the text that follows from another: no edit of its own, and the caret
    /// stays where it is.
    pub fn follow(&mut self, range: Range<usize>, text: &str, cx: &mut Context<Self>) {
        if self.text.get(range.clone()).is_none() {
            return;
        }

        let moved = |at: usize| {
            if at >= range.end {
                at - range.end + range.start + text.len()
            } else {
                at.min(range.start)
            }
        };

        self.selection = moved(self.selection.start)..moved(self.selection.end);
        self.typing = self.typing.map(moved);
        self.shift_sums(&range, text.len());
        self.text.replace_range(range, text);
        self.highlights.clear();
        self.current = None;
        cx.notify();
    }

    /// The mouse is at `position`, or not on the text: tell what is there.
    fn look_at(&mut self, position: Option<Point<Pixels>>, cx: &mut Context<Self>) {
        let busy = self
            .sums
            .as_ref()
            .is_some_and(|sums| !sums.ghosts.is_empty() || !sums.tints.is_empty());

        if !busy && self.over.is_none() && self.tip.is_none() {
            return;
        }

        let index = position.filter(|_| busy).and_then(|at| self.letter_at(at));
        let ghost = index.and_then(|index| {
            let fold = self.hidden.iter().find(|fold| {
                let start = folded_at(&self.hidden, fold.range.start);

                fold.ghost.is_some() && (start..start + fold.shown).contains(&index)
            })?;

            self.ghosts().get(fold.ghost?)
        });
        let tip = ghost.and_then(|ghost| ghost.tip.clone());
        let over = match ghost {
            Some(ghost) => Some(ghost.at),
            None => index.map(|index| self.unfolded(index)),
        };

        if self.tip != tip {
            self.tip = tip;
            cx.notify();
        }

        if self.over != over {
            self.over = over;
            cx.emit(TextAreaEvent::Over(over));
        }
    }

    /// The letter drawn at a window position, by its place in what is drawn.
    fn letter_at(&self, position: Point<Pixels>) -> Option<usize> {
        let bounds = self.bounds?;
        let line = self.lines.iter().find(|line| {
            line.top <= position.y - bounds.top() && {
                let height = line.layout.size(self.style.line_height).height;

                position.y < bounds.top() + line.top + height
            }
        })?;
        let local = line.unshifted(
            point(
                position.x - bounds.left(),
                position.y - bounds.top() - line.top,
            ),
            self.style.line_height,
        );
        let index = line
            .layout
            .index_for_position(local, self.style.line_height)
            .ok()?;

        Some(line.start + index)
    }

    /// How wide one [`FILLER`] is.
    fn filler(&self, window: &Window) -> f32 {
        const MANY: usize = 20;
        let run = TextRun {
            len: MANY,
            font: gpui::font(self.style.font_family.clone()),
            color: self.style.text,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let line = window.text_system().shape_line(
            FILLER.repeat(MANY).into(),
            self.style.font_size,
            &[run],
            None,
        );

        (f32::from(line.width) / MANY as f32).max(1.)
    }

    /// The place in the text of one in what is drawn.
    fn unfolded(&self, shown: usize) -> usize {
        unfolded(&self.hidden, shown).min(self.text.len())
    }

    /// Where a place in the text is in what is drawn.
    fn shown_at(&self, offset: usize) -> usize {
        folded_at(&self.hidden, offset)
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
        self.forget_sums();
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
        if self.secret || self.part {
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
        self.forget_sums();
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

    /// Put a mark that opens and closes differently around the selection, the caret in it.
    pub fn toggle_mark_pair(&mut self, open: &str, close: &str, cx: &mut Context<Self>) {
        let words = self.selected_text().to_owned();
        let caret = self.selection.start + open.len() + words.len();

        self.replace(self.selection.clone(), &format!("{open}{words}{close}"), cx);
        self.move_to(caret, cx);
    }

    /// Put a mark that opens and closes differently around the selection, or take it away.
    pub fn toggle_mark_around(&mut self, open: &str, close: &str, cx: &mut Context<Self>) {
        let range = self.selection.clone();
        let words = &self.text[range.clone()];
        let around =
            self.text[..range.start].ends_with(open) && self.text[range.end..].starts_with(close);
        let inner = words
            .strip_prefix(open)
            .and_then(|words| words.strip_suffix(close));
        let (whole, new, start) = if around {
            (
                range.start - open.len()..range.end + close.len(),
                words.to_owned(),
                range.start - open.len(),
            )
        } else if let Some(inner) = inner {
            (range.clone(), inner.to_owned(), range.start)
        } else {
            (
                range.clone(),
                format!("{open}{words}{close}"),
                range.start + open.len(),
            )
        };
        let end = start
            + if inner.is_some() && !around {
                new.len()
            } else {
                words.len()
            };

        self.replace(whole, &new, cx);
        self.selection = start..end;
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

    /// Like [`TextArea::set_highlights`] with matches found elsewhere (in this text, in order).
    /// Without `select` the caret stays where it is.
    pub fn mark_ranges(&mut self, ranges: Vec<Range<usize>>, select: bool, cx: &mut Context<Self>) {
        self.highlights = ranges;
        self.current = (!self.highlights.is_empty()).then_some(0);

        if select {
            self.select_current();
        }

        cx.notify();
    }

    /// Replace a part of the text, as one step to undo.
    pub fn replace_range(&mut self, range: Range<usize>, text: &str, cx: &mut Context<Self>) {
        self.replace(range, text, cx);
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

    /// Which match is the current one, if any is here.
    pub fn set_current(&mut self, current: Option<usize>, cx: &mut Context<Self>) {
        self.current = current.filter(|at| *at < self.highlights.len());
        cx.notify();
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
        self.shift_sums(&range, new_text.len());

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

    /// The mouse went down at `position` with another button: the caret goes there, unless that
    /// is in the selection.
    pub fn point_at(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        let offset = self.index_for_point(position);

        if self.selection.is_empty()
            || !(self.selection.start..=self.selection.end).contains(&offset)
        {
            self.move_to(offset, cx);
        }
    }

    /// Where `offset` was last drawn: the top of its row.
    pub fn point_of(&self, offset: usize) -> Option<Point<Pixels>> {
        self.position_for(clamp_boundary(&self.text, offset))
    }

    pub fn selection(&self) -> Range<usize> {
        self.selection.clone()
    }

    pub fn cut(&mut self, cx: &mut Context<Self>) {
        self.copy(cx);

        if !self.selection.is_empty() && self.editable && !self.masked {
            self.replace(self.selection.clone(), "", cx);
        }
    }

    pub fn copy(&self, cx: &mut Context<Self>) {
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
            "a" if ctrl && !alt && self.part && self.selection == (0..self.text.len()) => {
                cx.emit(TextAreaEvent::All);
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
            "left" | "right"
                if self.part
                    && !alt
                    && !shift
                    && self.selection.is_empty()
                    && caret == if key == "left" { 0 } else { self.text.len() } =>
            {
                cx.emit(TextAreaEvent::Leave {
                    back: key == "left",
                    row: false,
                    extend: false,
                });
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
            "up" | "down" if self.part && !alt && !ctrl && self.is_at_edge(caret, key == "up") => {
                cx.emit(TextAreaEvent::Leave {
                    back: key == "up",
                    row: true,
                    extend: shift,
                });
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
            "z" | "y" if self.part && ctrl && !alt => {
                cx.emit(TextAreaEvent::Undo {
                    again: shift || key == "y",
                });
                true
            }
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
            "x" if ctrl && !alt && shift && self.rich => {
                self.toggle_mark("~~", cx);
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
            "v" if ctrl && !alt && self.part && !self.breaks && has_more_than_words(cx) => {
                cx.emit(TextAreaEvent::Paste);
                true
            }
            "v" if ctrl && !alt => {
                if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                    self.replace(self.selection.clone(), &text, cx);
                }

                true
            }
            "u" if ctrl && !alt && self.rich => {
                if self.editable {
                    self.toggle_mark_around("<u>", "</u>", cx);
                }
                true
            }
            "e" if ctrl && !alt && self.rich && self.part => {
                self.toggle_mark("`", cx);
                true
            }
            "backspace" if self.part && caret == 0 && self.selection.is_empty() => {
                cx.emit(TextAreaEvent::Join { next: false });
                true
            }
            "delete" if self.part && caret == self.text.len() && self.selection.is_empty() => {
                cx.emit(TextAreaEvent::Join { next: true });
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
                if self.part && !self.breaks && !shift {
                    cx.emit(TextAreaEvent::Split);
                } else if self.multiline {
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
        // In a part the marks come back once it has the focus, and the link moves away.
        if self.part && event.click_count == 1 && !event.modifiers.shift {
            self.pressed = self.link_at(event.position);

            if self.pressed.is_some() {
                cx.stop_propagation();
                return;
            }
        }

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
        } else {
            self.look_at(Some(event.position), cx);
        }
    }

    fn on_hover(&mut self, over: &bool, _window: &mut Window, cx: &mut Context<Self>) {
        if !*over {
            self.look_at(None, cx);
        }
    }

    fn on_mouse_up(&mut self, event: &MouseUpEvent, _window: &mut Window, cx: &mut Context<Self>) {
        if let Some(link) = self.pressed.take() {
            cx.emit(link);
            return;
        }

        let clicked = std::mem::take(&mut self.selecting) && self.selection.is_empty();

        if clicked && self.rich && event.click_count == 1 {
            let caret = self.caret();

            if let Some(link) = self.link_at(event.position) {
                cx.emit(link);
            } else if self.noted.iter().any(|(range, _)| range.contains(&caret)) {
                cx.emit(TextAreaEvent::Noted(caret));
            }
        }
    }

    /// The link drawn at a window position: only on its letters, past them is for the caret.
    fn link_at(&self, position: Point<Pixels>) -> Option<TextAreaEvent> {
        let index = self.letter_at(position).filter(|_| self.rich)?;
        let at = self.unfolded(index);
        let link = self
            .spans()
            .into_iter()
            .find(|span| matches!(span.look, Look::Link | Look::Url) && span.range.contains(&at))?;

        if link.look == Look::Link {
            return Some(TextAreaEvent::Link(self.text[link.range].trim().to_owned()));
        }

        let address = self.text[link.range.end..]
            .strip_prefix("](")?
            .split(')')
            .next()?;

        Some(TextAreaEvent::Url(address.to_owned()))
    }

    // ---- Geometry (from the last paint) --------------------------------------------------

    fn line_for(&self, offset: usize) -> Option<&LaidLine> {
        self.lines.iter().rev().find(|line| line.start <= offset)
    }

    /// Where `offset` was drawn, in window coordinates (the top of its row).
    fn position_for(&self, offset: usize) -> Option<Point<Pixels>> {
        let bounds = self.bounds?;
        let offset = self.shown_at(offset);
        let line = self.line_for(offset)?;
        let local = line.position(offset - line.start, self.style.line_height)?;

        Some(point(
            bounds.left() + local.x,
            bounds.top() + line.top + local.y,
        ))
    }

    /// The formulas in the text, and where the line each stands on starts.
    fn formulas(&self, lines: &[LaidLine], bounds: Bounds<Pixels>) -> Vec<(String, Point<Pixels>)> {
        let row = self.style.line_height;

        self.hidden
            .iter()
            .filter(|fold| fold.shown > 0 && !fold.range.is_empty() && fold.ghost.is_none())
            .filter_map(|fold| {
                let at = self.shown_at(fold.range.start);
                let line = lines.iter().rev().find(|line| line.start <= at)?;
                let start = line.position(at - line.start, row)?;
                let end = line.position(at + fold.shown - line.start, row)?;
                let text = inside(self.text.get(fold.range.clone())?).to_owned();
                let room = formula::room(&text, false, f32::from(self.style.font_size) * MATH)?;
                let (left, wide) = if start.y == end.y {
                    (start.x, end.x - start.x)
                } else {
                    let (left, _) = line.row(end.y, row);

                    (left, end.x - left)
                };
                let layout = &line.layout;
                let down = (row - layout.ascent() - layout.descent()) / 2. + layout.ascent();

                Some((
                    text,
                    point(
                        bounds.left() + left + (wide - px(room.wide)) / 2.,
                        bounds.top() + line.top + end.y + down,
                    ),
                ))
            })
            .collect()
    }

    /// Whether the row above (`up`) or below the caret is outside of the area.
    fn is_at_edge(&self, caret: usize, up: bool) -> bool {
        let (Some(position), Some(bounds)) = (self.position_for(caret), self.bounds) else {
            return true;
        };
        let row = self.style.line_height;

        if up {
            position.y - row * 0.5 < bounds.top()
        } else {
            position.y + row * 1.5 > bounds.bottom()
        }
    }

    /// The offset nearest to a window position.
    fn index_for_point(&self, position: Point<Pixels>) -> usize {
        let index = self.shown_index(position);

        clamp_boundary(&self.text, self.unfolded(index))
    }

    fn shown_index(&self, position: Point<Pixels>) -> usize {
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
            return line.start + line.layout.len();
        }

        let index = match line.layout.closest_index_for_position(
            line.unshifted(local, self.style.line_height),
            self.style.line_height,
        ) {
            Ok(index) | Err(index) => index,
        };

        line.start + index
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

        let range = self.shown_at(range.start)..self.shown_at(range.end);

        for (index, line) in self.lines.iter().enumerate() {
            let end = line.start + line.layout.len();

            if range.end < line.start || range.start > end {
                continue;
            }

            let from = range.start.max(line.start) - line.start;
            let to = range.end.min(end) - line.start;
            let (Some(first), Some(last)) = (
                line.position(from, line_height),
                line.position(to, line_height),
            ) else {
                continue;
            };
            // A selection that runs on past this line covers its line break as a little space.
            let past = range.end > end && index + 1 < self.lines.len();
            let tail = if past { px(6.) } else { px(0.) };
            let top = bounds.top() + line.top;
            let mut y = first.y;

            while y <= last.y {
                let (row, long) = line.row(y, line_height);
                let left = if y == first.y { first.x } else { row };
                let right = if y == last.y {
                    last.x + tail
                } else if self.align == TextAlign::Center {
                    row + long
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
        let mut font = gpui::Font {
            weight: self.style.font_weight,
            ..gpui::font(self.style.font_family.clone())
        };

        // Numbers under each other line up. Words on a board are drawn without this.
        if self.sums.is_some() && !self.hugs {
            font.features = gpui::FontFeatures(std::sync::Arc::new(vec![("tnum".to_owned(), 1)]));
        }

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

        if (self.rich || self.code.is_some()) && self.marked.is_none() && !self.text.is_empty() {
            let runs = self.rich_runs(&base);

            return match &self.sums {
                Some(sums) if !sums.tints.is_empty() => self.tinted(runs, &sums.tints),
                _ => runs,
            };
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
            _ => match &self.sums {
                Some(sums) if !sums.tints.is_empty() && !self.text.is_empty() => {
                    self.tinted(vec![base], &sums.tints)
                }
                _ => vec![base],
            },
        }
    }
}

impl TextArea {
    /// The names and units of sums in their colors, where the text has no other.
    fn tinted(&self, runs: Vec<TextRun>, tints: &[(Range<usize>, Tint)]) -> Vec<TextRun> {
        let mut cutter = Cutter::new(runs);
        let mut out = Vec::new();

        for (range, tint) in tints {
            if range.start < cutter.at || range.end > self.text.len() {
                continue;
            }

            cutter.until(range.start, &mut out);

            let from = out.len();

            cutter.until(range.end, &mut out);

            for run in &mut out[from..] {
                if run.color == self.style.text {
                    run.color = self.ink.code[match tint {
                        Tint::Name => 0,
                        Tint::Unit => 1,
                    }]
                    .opacity(0.85);
                }
            }
        }

        cutter.until(usize::MAX, &mut out);
        out
    }

    /// The colors of an answer.
    fn ghost_run(&self, ghost: &Ghost, fold: &Fold, like: &TextRun) -> TextRun {
        TextRun {
            len: fold.shown,
            font: like.font.clone(),
            color: match ghost.look {
                // The value of a cell: what is read there.
                GhostLook::Answer if !fold.range.is_empty() => self.style.text,
                GhostLook::Answer => self.ink.link.opacity(0.85),
                GhostLook::Stale => self.ink.code[3].opacity(0.85),
                GhostLook::Trouble => self.style.placeholder,
            },
            background_color: None,
            underline: None,
            strikethrough: None,
        }
    }

    fn spans(&self) -> Vec<Span> {
        match &self.code {
            Some(language) => crate::code_ink::parts(&self.text, language)
                .into_iter()
                .map(|(range, ink)| Span {
                    range,
                    look: Look::Ink(ink as u8),
                })
                .collect(),
            None if self.part => inline_spans(&self.text),
            None => spans(&self.text),
        }
    }

    /// The text's runs with its Markdown shown.
    fn rich_runs(&self, base: &TextRun) -> Vec<TextRun> {
        let mut runs = Vec::new();
        let mut at = 0;
        let plain = |len: usize| TextRun {
            len,
            ..base.clone()
        };

        for Span { range, look } in self.spans() {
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
                Look::Under => {
                    run.underline = Some(gpui::UnderlineStyle {
                        color: None,
                        thickness: px(1.),
                        wavy: false,
                    });
                }
                Look::Math => run.color = self.ink.code[1],
                Look::Code => {
                    run.font.family = crate::theme::MONO.into();
                    run.background_color = Some(self.ink.code_bg);
                }
                Look::Url => {
                    run.color = self.ink.link;
                    run.underline = Some(gpui::UnderlineStyle {
                        color: Some(self.ink.link.opacity(0.5)),
                        thickness: px(1.),
                        wavy: false,
                    });
                }
                Look::Marker => run.background_color = Some(self.style.highlight),
                Look::Ink(ink) => run.color = self.ink.code[usize::from(ink).min(3)],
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
            .when(!self.hugs, gpui::Styled::w_full)
            .cursor(CursorStyle::IBeam)
            .on_key_down(cx.listener(Self::on_key_down))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .when(self.sums.is_some(), |this| {
                this.on_hover(cx.listener(Self::on_hover))
            })
            .when_some(self.tip.clone(), |this, tip| {
                let [back, letters, border] = self.ink.tip;

                this.tooltip(crate::theme::tooltip(tip, back, letters, border))
            })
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

        // An input method kept the key to itself.
        if new_text == " "
            && range_utf16.is_none()
            && self.sums.as_ref().is_some_and(|sums| sums.eager)
            && self
                .offered()
                .is_some_and(|ghost| ghost.look == GhostLook::Answer)
        {
            self.write_answer(cx);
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

        self.shift_sums(&range, new_text.len());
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

/// Whether the clipboard has several lines, or a picture and no text.
fn has_more_than_words(cx: &App) -> bool {
    cx.read_from_clipboard().is_some_and(|item| {
        item.text().map_or_else(
            || !item.entries().is_empty(),
            |text| text.trim_end().contains('\n'),
        )
    })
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

/// What is drawn and how, and the parts of the text that are left out.
fn drawn(area: &TextArea, window: &Window) -> (SharedString, Vec<TextRun>, Vec<Fold>) {
    if area.quiet && area.text.is_empty() && !area.focus_handle.is_focused(window) {
        return (SharedString::default(), Vec::new(), Vec::new());
    }

    let text = display_text(area);
    let runs = area.runs(text.len());
    let hidden = area.folded(window);

    if hidden.is_empty() {
        return (text, runs, hidden);
    }

    let mut shown = String::with_capacity(text.len());
    let mut cutter = Cutter::new(runs);
    let mut woven = Vec::new();
    let mut at = 0;

    for fold in &hidden {
        shown.push_str(&text[at..fold.range.start]);
        cutter.until(fold.range.start, &mut woven);
        at = fold.range.end;

        if fold.shown > 0
            && let Some(like) = cutter.next().cloned().or_else(|| woven.last().cloned())
        {
            let ghost = fold.ghost.and_then(|ghost| area.ghosts().get(ghost));

            match ghost {
                Some(ghost) => shown.push_str(&ghost.drawn(&fold.range)),
                None => shown.push_str(&FILLER.repeat(fold.shown)),
            }

            woven.push(match ghost {
                Some(ghost) => area.ghost_run(ghost, fold, &like),
                // Room for a formula, or before the first line.
                None => TextRun {
                    len: fold.shown,
                    color: gpui::transparent_black(),
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                    ..like
                },
            });
        }

        cutter.until(fold.range.end, &mut Vec::new());
    }

    shown.push_str(&text[at..]);
    cutter.until(usize::MAX, &mut woven);
    (shown.into(), woven, hidden)
}

/// Runs of a text, given out from its start in pieces that end where it is asked for.
struct Cutter {
    runs: std::collections::VecDeque<TextRun>,
    at: usize,
}

impl Cutter {
    fn new(runs: Vec<TextRun>) -> Self {
        Self {
            runs: runs.into(),
            at: 0,
        }
    }

    fn next(&self) -> Option<&TextRun> {
        self.runs.front()
    }

    fn until(&mut self, end: usize, out: &mut Vec<TextRun>) {
        while self.at < end
            && let Some(run) = self.runs.front_mut()
        {
            let len = run.len.min(end - self.at);

            if len > 0 {
                out.push(TextRun { len, ..run.clone() });
            }

            run.len -= len;
            self.at += len;

            if run.len == 0 {
                self.runs.pop_front();
            }
        }
    }
}

/// Stars for `text`, as many bytes long as it is, so every offset into it stays valid.
fn mask(text: &str) -> String {
    "*".repeat(text.len())
}

impl Element for TextAreaElement {
    type RequestLayoutState = ();
    type PrepaintState = (Vec<LaidLine>, Vec<Fold>);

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
        let (text, runs, _) = drawn(area, window);
        let font_size = area.style.font_size;
        let line_height = area.style.line_height;
        let mut style = Style::default();

        let hugs = area.hugs;
        let cut = area.row_width(Some(px(0.)), window).is_none();

        if !hugs {
            style.size.width = gpui::relative(1.).into();
        }

        let layout = window.request_measured_layout(style, move |known, available, window, _cx| {
            let width = known.width.or(match available.width {
                gpui::AvailableSpace::Definite(width) => Some(width),
                _ => None,
            });
            let lines = window
                .text_system()
                .shape_text(text.clone(), font_size, &runs, width.filter(|_| !cut), None)
                .unwrap_or_default();
            let (wide, height) = lines
                .iter()
                .map(|line| line.size(line_height))
                .fold((px(0.), px(0.)), |(wide, height), line| {
                    (wide.max(line.width), height + line.height)
                });
            let height = height.max(line_height);

            if hugs {
                // With room for the caret behind the last letter.
                let wide = wide.ceil() + CARET_ROOM;

                return size(width.map_or(wide, |most| wide.min(most)), height);
            }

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
        let (text, runs, hidden) = drawn(area, window);
        let line_height = area.style.line_height;
        let shaped = window
            .text_system()
            .shape_text(
                text,
                area.style.font_size,
                &runs,
                area.row_width(Some(bounds.size.width), window),
                None,
            )
            .unwrap_or_default();
        let mut laid = Vec::with_capacity(shaped.len());
        let mut start = 0;
        let mut top = px(0.);
        let room = room_for(area.align, bounds.size.width);

        for layout in shaped {
            let len = layout.len();
            let height = layout.size(line_height).height;
            let rows = rows_of(&layout, area.align, room);

            laid.push(LaidLine {
                start,
                top,
                layout,
                rows,
            });
            start += len + 1;
            top += height;
        }

        (laid, hidden)
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        drawn: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let (lines, hidden) = std::mem::take(drawn);

        // Hand the laid-out lines to the area first: its geometry helpers use them.
        self.area.update(cx, |area, _| {
            area.lines = lines;
            area.hidden = hidden;
            area.bounds = Some(bounds);
        });

        let area = self.area.read(cx);
        let focus_handle = area.focus_handle.clone();
        let focused = focus_handle.is_focused(window);
        let style = area.style.clone();
        let empty = area.text.is_empty();
        let mut quads = Vec::new();

        if !empty {
            for range in &area.glow {
                for rect in area.rects_for(range, bounds) {
                    let mut quad = fill(rect.dilate(px(1.)), area.ink.link_bg);

                    quad.corner_radii = gpui::Corners::all(px(4.));
                    quads.push(quad);
                }
            }

            for (range, looked_at) in &area.noted {
                let mut ink = area.ink.link;

                ink.a *= if *looked_at { 1. } else { 0.65 };

                for rect in area.rects_for(range, bounds) {
                    if *looked_at {
                        quads.push(fill(rect, area.ink.link_bg));
                    }

                    quads.push(fill(
                        Bounds::new(
                            point(rect.left(), rect.bottom() - px(2.)),
                            size(rect.size.width, px(1.5)),
                        ),
                        ink,
                    ));
                }
            }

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

            if focused || !area.part {
                for rect in area.rects_for(&area.selection, bounds) {
                    quads.push(fill(rect, style.selection));
                }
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
        let align = area.align;
        let room = Bounds::new(
            bounds.origin,
            size(room_for(align, bounds.size.width), bounds.size.height),
        );

        for quad in quads {
            window.paint_quad(quad);
        }

        // Painting needs `cx` mutably: take the lines out of the area for it.
        let lines = self
            .area
            .update(cx, |area, _| std::mem::take(&mut area.lines));

        for line in &lines {
            let origin = point(bounds.left(), bounds.top() + line.top);
            let _ = line.layout.paint_background(
                origin,
                style.line_height,
                align,
                Some(room),
                window,
                cx,
            );
            let _ = line
                .layout
                .paint(origin, style.line_height, align, Some(room), window, cx);
        }

        for (text, start) in self.area.read(cx).formulas(&lines, bounds) {
            let letters = f32::from(style.font_size) * MATH;

            formula::paint(&text, false, (letters, style.text), start, window, cx);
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
    /// `<u>words</u>`: Markdown has no mark of its own for it.
    Under,
    Code,
    Link,
    /// The name in `[name](address)`.
    Url,
    /// `==marked==`.
    Marker,
    /// `$x^2$`, with its marks.
    Math,
    /// Part of code: see [`crate::code_ink::Ink`].
    Ink(u8),
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Span {
    range: Range<usize>,
    look: Look,
}

const MARKS: [(&str, &str, Look); 7] = [
    ("<u>", "</u>", Look::Under),
    ("[[", "]]", Look::Link),
    ("**", "**", Look::Bold),
    ("~~", "~~", Look::Strike),
    ("==", "==", Look::Marker),
    ("`", "`", Look::Code),
    ("*", "*", Look::Italic),
];
const PREFIXES: [&str; 5] = ["### ", "## ", "# ", "> ", "- "];

/// A formula's letters are smaller than those around it: so much larger they look the same.
const MATH: f32 = 1.12;

/// `$x$` without its marks.
fn inside(math: &str) -> &str {
    math.trim_matches('$')
}

/// The parts of `text` that Markdown shows differently, in order, never overlapping.
fn spans(text: &str) -> Vec<Span> {
    spans_with(text, true)
}

/// The same for a part of a page, whose heading or list mark is not in its text.
fn inline_spans(text: &str) -> Vec<Span> {
    spans_with(text, false)
}

/// The lengths in `[name](address)` at the start of `text`.
fn named_link(text: &str) -> Option<(usize, usize)> {
    let (name, rest) = text.strip_prefix('[')?.split_once("](")?;
    let (address, _) = rest.split_once(')')?;
    // `book:` leads to another place in the e-book that is open.
    let web = ["http://", "https://", "mailto:", "book:"]
        .iter()
        .any(|start| address.starts_with(start));

    (web && !name.is_empty() && !name.contains(['[', ']']) && !address.contains(' '))
        .then_some((name.len(), address.len()))
}

fn spans_with(text: &str, prefixes: bool) -> Vec<Span> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut push = |range: Range<usize>, look| out.push(Span { range, look });

    for line in text.split('\n') {
        let end = start + line.len();
        let mut at = start;

        if let Some(prefix) = PREFIXES
            .into_iter()
            .find(|prefix| prefixes && line.starts_with(prefix))
        {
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
                None => {
                    if let Some(length) = formula::inline(rest) {
                        push(at..at + length, Look::Math);
                        at += length;
                    } else if let Some((name, address)) = named_link(rest) {
                        push(at..at + 1, Look::Mark);
                        push(at + 1..at + 1 + name, Look::Url);
                        push(at + 1 + name..at + name + address + 4, Look::Mark);
                        at += name + address + 4;
                    } else {
                        at = next_char(text, at);
                    }
                }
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

/// `text` without its marks for bold, italic and the like.
pub fn without_marks(text: &str) -> String {
    plain(text)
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
