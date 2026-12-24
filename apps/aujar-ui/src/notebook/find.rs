//! Find and replace in the open note (Ctrl+F, Ctrl+H): plain text or a regular expression. A
//! document is searched block by block, and stays the page it is.

use super::Notebook;
use crate::text_area::{TextArea, find_all};
use gpui::{
    AnyElement, Context, Entity, Focusable, MouseButton, Pixels, Window, div, point, prelude::*,
    px, rgb, rgba,
};
use regex::{Regex, RegexBuilder};
use std::ops::Range;

/// The bar over the note.
pub(super) struct Find {
    pub(super) needle: Entity<TextArea>,
    pub(super) with: Entity<TextArea>,
    /// The part with what replaces it is shown.
    replaces: bool,
    regex: bool,
    /// What is wrong with the regular expression.
    error: Option<String>,
    /// What was found, from the top, and which one is gone to.
    hits: Vec<(Entity<TextArea>, Range<usize>)>,
    now: usize,
}

impl Find {
    pub(super) fn has(&self, area: &Entity<TextArea>) -> bool {
        self.needle == *area || self.with == *area
    }
}

/// What is looked for.
enum Pattern {
    Text(String),
    Regex(Regex),
}

impl Pattern {
    fn new(text: &str, regex: bool) -> Result<Self, String> {
        if !regex {
            return Ok(Self::Text(text.to_owned()));
        }

        RegexBuilder::new(text)
            .case_insensitive(true)
            .multi_line(true)
            .size_limit(1 << 20)
            .build()
            .map(Self::Regex)
            // The last line says what is wrong; those before draw where.
            .map_err(|error| {
                let text = error.to_string();

                text.lines()
                    .last()
                    .unwrap_or_default()
                    .trim_start_matches("error: ")
                    .to_owned()
            })
    }

    fn matches(&self, text: &str) -> Vec<Range<usize>> {
        match self {
            Self::Text(needle) => find_all(text, needle),
            Self::Regex(regex) => regex
                .find_iter(text)
                .map(|found| found.range())
                .filter(|range| !range.is_empty())
                .collect(),
        }
    }

    /// What replaces the match at `range`: `$1` in `with` is a group of a regular expression.
    fn replacement(&self, text: &str, range: &Range<usize>, with: &str) -> String {
        let mut out = String::new();

        match self {
            Self::Text(_) => out.push_str(with),
            Self::Regex(regex) => {
                if let Some(groups) = regex.captures_at(text, range.start) {
                    groups.expand(with, &mut out);
                }
            }
        }

        out
    }

    fn replace_all(&self, text: &str, with: &str) -> (String, usize) {
        let matches = self.matches(text);
        let mut out = String::with_capacity(text.len());
        let mut from = 0;

        for range in &matches {
            out.push_str(&text[from..range.start]);
            out.push_str(&self.replacement(text, range, with));
            from = range.end;
        }

        out.push_str(&text[from..]);
        (out, matches.len())
    }
}

impl Notebook {
    /// The fields that are searched.
    fn searched(&self) -> Vec<Entity<TextArea>> {
        let Some(form) = &self.form else {
            return Vec::new();
        };

        match &form.doc {
            Some(doc) => doc.fields().cloned().collect(),
            None => vec![form.text.clone()],
        }
    }

    /// Open the panel, looking for what is selected; close it when it has the keyboard.
    pub(super) fn toggle_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open_find(false, window, cx);
    }

    pub(super) fn open_find(
        &mut self,
        replaces: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(form) = self.form.as_mut().filter(|form| form.writes()) else {
            return;
        };

        if let Some(find) = &mut form.find {
            let field = find.needle.focus_handle(cx);

            if field.is_focused(window) && find.replaces == replaces {
                self.close_find(window, cx);
            } else {
                find.replaces = replaces;
                window.focus(&field, cx);
            }

            cx.notify();
            return;
        }

        let selected = form.area().read(cx).selected_text().to_owned();
        let selected = if selected.contains('\n') {
            String::new()
        } else {
            selected
        };
        let needle = self.field(&selected, "Find in document", false, window, cx);
        let with = self.field("", "Enter text", false, window, cx);

        needle.update(cx, |needle, cx| needle.select_all(cx));
        window.focus(&needle.focus_handle(cx), cx);

        if let Some(form) = self.form.as_mut() {
            form.find = Some(Find {
                needle,
                with,
                replaces,
                regex: false,
                error: None,
                hits: Vec::new(),
                now: 0,
            });
        }

        self.look_again(true, cx);
    }

    /// Close the panel: `false` when it was not open. The caret goes to the match shown.
    pub(super) fn close_find(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(find) = self.form.as_mut().and_then(|form| form.find.take()) else {
            return false;
        };

        for area in self.searched() {
            area.update(cx, |area, cx| area.clear_highlights(cx));
        }

        match find.hits.get(find.now) {
            Some((area, range)) if self.doc().is_some() => {
                area.update(cx, |area, cx| area.put_caret(range.end, cx));
                self.focus_area(&area.clone(), window, cx);
            }
            hit => {
                if let Some((area, range)) = hit {
                    area.update(cx, |area, cx| area.put_caret(range.end, cx));
                }

                self.focus_text(window, cx);
            }
        }

        cx.notify();
        true
    }

    fn pattern(&mut self, cx: &Context<Self>) -> Option<Pattern> {
        let find = self.form.as_mut()?.find.as_mut()?;
        let pattern = Pattern::new(find.needle.read(cx).text(), find.regex);

        match pattern {
            Ok(pattern) => {
                find.error = None;
                Some(pattern)
            }
            Err(error) => {
                find.error = Some(error);
                None
            }
        }
    }

    /// Mark the matches again: the note or what is looked for changed. `first` goes to the
    /// first one.
    pub(super) fn look_again(&mut self, first: bool, cx: &mut Context<Self>) {
        if self.form.as_ref().is_none_or(|form| form.find.is_none()) {
            return;
        }

        let pattern = self.pattern(cx);
        let mut hits = Vec::new();

        for area in self.searched() {
            let found = pattern
                .as_ref()
                .map_or_else(Vec::new, |pattern| pattern.matches(area.read(cx).text()));

            hits.extend(found.iter().map(|range| (area.clone(), range.clone())));
            area.update(cx, |area, cx| area.mark_ranges(found, false, cx));
        }

        if let Some(find) = self.form.as_mut().and_then(|form| form.find.as_mut()) {
            find.now = if first {
                0
            } else {
                find.now.min(hits.len().saturating_sub(1))
            };
            find.hits = hits;
        }

        self.mark_current(first, cx);
    }

    /// Show which match is the current one, and with `go` scroll to it.
    fn mark_current(&mut self, go: bool, cx: &mut Context<Self>) {
        let Some((hits, now)) = self
            .form
            .as_ref()
            .and_then(|form| form.find.as_ref())
            .map(|find| (find.hits.clone(), find.now))
        else {
            return;
        };

        for area in self.searched() {
            // Which of the field's own it is.
            let own = hits
                .get(now)
                .filter(|(hit, _)| *hit == area)
                .map(|_| hits[..now].iter().filter(|(hit, _)| *hit == area).count());

            area.update(cx, |area, cx| area.set_current(own, cx));
        }

        if go && let Some((area, _)) = hits.get(now) {
            let id = area.entity_id();

            if let Some(doc) = self.doc_mut()
                && let Some((at, _)) = doc.spot(id)
            {
                doc.reveal(at);
            }

            if let Some(y) = area.read(cx).current_highlight_y() {
                let page = self.note_scroll.bounds();

                // The panel is over the upper part.
                if y < page.top() + px(20.) || y > page.bottom() - px(60.) {
                    self.scroll_note_to(y, 0.4);
                }
            }
        }

        cx.notify();
    }

    pub(super) fn step_match(&mut self, back: bool, cx: &mut Context<Self>) {
        if let Some(find) = self.form.as_mut().and_then(|form| form.find.as_mut()) {
            let count = find.hits.len();

            if count > 0 {
                find.now = (find.now + if back { count - 1 } else { 1 }) % count;
            }
        }

        self.mark_current(true, cx);
    }

    fn may_replace(&mut self, cx: &mut Context<Self>) -> bool {
        let fixed = self.is_fixed();

        if fixed {
            self.fail("The note is only read now, so nothing is replaced");
            cx.notify();
        }

        !fixed
    }

    /// Replace the current match and go to the next one.
    pub(super) fn replace_match(&mut self, cx: &mut Context<Self>) {
        if !self.may_replace(cx) {
            return;
        }

        let Some(pattern) = self.pattern(cx) else {
            return;
        };
        let Some(find) = self.form.as_ref().and_then(|form| form.find.as_ref()) else {
            return;
        };
        let with = find.with.read(cx).text().to_owned();
        let Some((area, range)) = find.hits.get(find.now).cloned() else {
            return;
        };
        let end = area.update(cx, |area, cx| {
            let new = pattern.replacement(area.text(), &range, &with);

            area.replace_range(range.clone(), &new, cx);
            range.start + new.len()
        });

        self.look_again(false, cx);

        // The next one after what was put there, else the first.
        let order: Vec<_> = self.searched();
        let place = |hit: &Entity<TextArea>| order.iter().position(|other| other == hit);
        let here = (place(&area), end);

        if let Some(find) = self.form.as_mut().and_then(|form| form.find.as_mut()) {
            find.now = find
                .hits
                .iter()
                .position(|(hit, range)| (place(hit), range.start) >= here)
                .unwrap_or(0);
        }

        self.mark_current(true, cx);
    }

    fn replace_matches(&mut self, cx: &mut Context<Self>) {
        if !self.may_replace(cx) {
            return;
        }

        let Some(pattern) = self.pattern(cx) else {
            return;
        };
        let Some(find) = self.form.as_ref().and_then(|form| form.find.as_ref()) else {
            return;
        };
        let with = find.with.read(cx).text().to_owned();
        let page = self.doc().is_some();
        let mut all = 0;

        for area in self.searched() {
            let (new, count) = pattern.replace_all(area.read(cx).text(), &with);

            if count > 0 {
                all += count;
                // One edit, so one Ctrl+Z takes it back.
                area.update(cx, |area, cx| {
                    if page {
                        area.set_text(new, cx);
                    } else {
                        let end = area.text().len();

                        area.replace_range(0..end, &new, cx);
                    }
                });
            }
        }

        if all > 0 && page {
            self.doc_changed(None, cx);
        }

        self.look_again(true, cx);
        self.say(match all {
            0 => "Nothing to replace".to_owned(),
            1 => "Replaced 1".to_owned(),
            count => format!("Replaced {count}. Ctrl+Z in the text takes it back"),
        });
        cx.notify();
    }

    /// Scroll the note so that `y` (in the window) is a third of the way down.
    pub(super) fn scroll_note_to(&self, y: Pixels, part: f32) {
        let view = self.note_scroll.bounds();
        let offset = self.note_scroll.offset();
        let most = self.note_scroll.max_offset().y.abs();
        let wanted = offset.y - (y - (view.top() + view.size.height * part));

        self.note_scroll
            .set_offset(point(offset.x, wanted.clamp(-most, px(0.))));
    }

    /// Keep the line being written in sight, once it is drawn: in typewriter mode in the middle.
    pub(super) fn center_caret(&self, window: &mut Window, cx: &mut Context<Self>) {
        cx.on_next_frame(window, |this, _, cx| {
            let caret = this
                .form
                .as_ref()
                .filter(|form| form.writes())
                .and_then(|form| form.area().read(cx).caret_point());
            let Some(caret) = caret else {
                return;
            };
            let view = this.note_scroll.bounds();
            let part = if this.typewriter {
                0.5
            } else if caret.y > view.bottom() - px(24.) {
                0.85
            } else if caret.y < view.top() + px(24.) {
                0.15
            } else {
                return;
            };

            this.scroll_note_to(caret.y, part);
            cx.notify();
        });
    }

    /// The panel over the note, at its right.
    pub(super) fn find_panel(&self, find: &Find, cx: &mut Context<Self>) -> AnyElement {
        let look = self.look;
        let typed = !find.needle.read(cx).text().is_empty();
        let count = find.hits.len();
        let current = if count == 0 { 0 } else { find.now + 1 };
        let wrong = find.error.clone().filter(|_| typed);
        let tab =
            |id: &'static str, label: &'static str, replaces: bool, cx: &mut Context<Self>| {
                let on = find.replaces == replaces;

                div()
                    .id(id)
                    .h(px(34.))
                    .flex()
                    .items_center()
                    .px(px(4.))
                    .mr(px(10.))
                    .cursor_pointer()
                    .border_b_2()
                    .border_color(if on { rgb(look.accent) } else { rgba(0) })
                    .text_color(rgb(if on { look.ink } else { look.ink2 }))
                    .child(label)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(find) = this.form.as_mut().and_then(|form| form.find.as_mut()) {
                            find.replaces = replaces;
                        }

                        cx.notify();
                    }))
            };
        let label = |text: &'static str| self.dim(text).pt(px(10.)).pb(px(4.));

        self.raised(12.)
            .id("find-panel")
            .occlude()
            .absolute()
            .top(px(10.))
            .right(px(14.))
            .w(px(340.))
            .flex()
            .flex_col()
            .text_size(px(13.))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .flex()
                    .items_center()
                    .pl(px(12.))
                    .pr(px(6.))
                    .border_b_1()
                    .border_color(rgba(look.line))
                    .child(tab("find-tab", "Find", false, cx))
                    .child(tab("replace-tab", "Replace", true, cx))
                    .child(div().flex_1())
                    .child(
                        self.icon_button("find-close", "icons/x.svg", "Close   Esc", false)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.close_find(window, cx);
                            })),
                    ),
            )
            .child(
                div()
                    .px(px(12.))
                    .pb(px(12.))
                    .flex()
                    .flex_col()
                    .child(label("Find"))
                    .child(
                        self.boxed("")
                            .flex_none()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .pr(px(4.))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .child(find.needle.clone()),
                            )
                            .child(
                                self.dim(format!("{current} / {count}"))
                                    .flex_shrink_0()
                                    .text_size(px(11.5)),
                            )
                            .child(
                                self.chip("find-regex", find.regex, ".*")
                                    .h(px(22.))
                                    .tooltip(crate::theme::tooltip(
                                        "Regular expression",
                                        (look.raise << 8) | 0xff,
                                        look.ink,
                                        look.line2,
                                    ))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        if let Some(find) =
                                            this.form.as_mut().and_then(|form| form.find.as_mut())
                                        {
                                            find.regex = !find.regex;
                                        }

                                        this.look_again(true, cx);
                                    })),
                            ),
                    )
                    .when(find.replaces, |this| {
                        this.child(label("Replace with"))
                            .child(self.boxed(find.with.clone()).flex_none())
                    })
                    .children(wrong.map(|error| {
                        div()
                            .pt(px(6.))
                            .text_size(px(11.5))
                            .text_color(rgb(look.bad))
                            .child(error)
                    }))
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .justify_end()
                            .gap(px(6.))
                            .pt(px(12.))
                            .when(find.replaces, |this| {
                                this.child(
                                    self.button("replace-all", "Replace all", false).on_click(
                                        cx.listener(|this, _, _, cx| this.replace_matches(cx)),
                                    ),
                                )
                                .child(
                                    self.button("replace-one", "Replace", false).on_click(
                                        cx.listener(|this, _, _, cx| this.replace_match(cx)),
                                    ),
                                )
                            })
                            .child(
                                self.icon_button(
                                    "find-back",
                                    "icons/chevron-up.svg",
                                    "Previous match   Up",
                                    false,
                                )
                                .on_click(cx.listener(|this, _, _, cx| this.step_match(true, cx))),
                            )
                            .child(
                                self.icon_button(
                                    "find-next",
                                    "icons/chevron-down.svg",
                                    "Next match   Enter",
                                    false,
                                )
                                .on_click(cx.listener(|this, _, _, cx| this.step_match(false, cx))),
                            ),
                    ),
            )
            .into_any_element()
    }
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_text_is_replaced_as_it_is() {
        let pattern = Pattern::new("a.b", false).unwrap();

        assert_eq!(
            pattern.replace_all("a.b axb A.B", "$1"),
            ("$1 axb $1".to_owned(), 2)
        );
    }

    #[test]
    fn groups_fill_in_the_replacement() {
        let pattern = Pattern::new(r"^(\w+): (\d+)$", true).unwrap();

        assert_eq!(
            pattern.replace_all("rice: 2\noil: x\ndal: 3", "$2 $1"),
            ("2 rice\noil: x\n3 dal".to_owned(), 2)
        );
        assert!(Pattern::new("x*", true).unwrap().matches("aaa").is_empty());
        assert!(Pattern::new("(", true).is_err());
    }
}

// endregion: --- Tests
