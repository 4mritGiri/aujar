//! Find and replace in the open note (Ctrl+H): plain text or a regular expression.

use super::Notebook;
use crate::text_area::{TextArea, find_all};
use gpui::{
    AnyElement, Context, Entity, Focusable, Pixels, Window, div, point, prelude::*, px, rgb, rgba,
};
use regex::{Regex, RegexBuilder};
use std::ops::Range;

/// The bar over the note.
pub(super) struct Find {
    pub(super) needle: Entity<TextArea>,
    pub(super) with: Entity<TextArea>,
    regex: bool,
    /// What is wrong with the regular expression.
    error: Option<String>,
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
    /// Ctrl+H: open the bar, looking for what is selected; close it when it has the keyboard.
    pub(super) fn toggle_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(form) = self.form.as_ref().filter(|form| form.writes()) else {
            return;
        };

        if let Some(find) = &form.find {
            if find.needle.focus_handle(cx).is_focused(window) {
                self.close_find(window, cx);
            } else {
                window.focus(&find.needle.focus_handle(cx), cx);
            }

            return;
        }

        let selected = form.area().read(cx).selected_text().to_owned();
        let selected = if selected.contains('\n') {
            String::new()
        } else {
            selected
        };
        let needle = self.field(&selected, "Find in this note", false, window, cx);
        let with = self.field("", "Replace with", false, window, cx);

        // It works on the text, so a document shows it for as long.
        self.show_source(true, window, cx);
        needle.update(cx, |needle, cx| needle.select_all(cx));
        window.focus(&needle.focus_handle(cx), cx);

        if let Some(form) = self.form.as_mut() {
            form.find = Some(Find {
                needle,
                with,
                regex: false,
                error: None,
            });
        }

        self.look_again(true, cx);
    }

    /// Close the bar: `false` when it was not open.
    pub(super) fn close_find(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(form) = self.form.as_mut().filter(|form| form.find.is_some()) else {
            return false;
        };

        form.find = None;
        form.text.update(cx, |text, cx| text.clear_highlights(cx));
        self.show_source(false, window, cx);
        self.focus_text(window, cx);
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

    /// Mark the matches again: the note or what is looked for changed. `select` goes to one.
    pub(super) fn look_again(&mut self, select: bool, cx: &mut Context<Self>) {
        if self.form.as_ref().is_none_or(|form| form.find.is_none()) {
            return;
        }

        let pattern = self.pattern(cx);

        if let Some(form) = &self.form {
            form.text.update(cx, |text, cx| {
                let found = pattern.map_or_else(Vec::new, |pattern| pattern.matches(text.text()));

                text.mark_ranges(found, select, cx);
            });
        }

        if select {
            self.show_match(cx);
        }

        cx.notify();
    }

    pub(super) fn step_match(&mut self, back: bool, cx: &mut Context<Self>) {
        if let Some(form) = &self.form {
            form.text.update(cx, |text, cx| {
                text.next_highlight(back, cx);
            });
        }

        self.show_match(cx);
        cx.notify();
    }

    /// Replace the current match and go to the next one.
    pub(super) fn replace_match(&mut self, cx: &mut Context<Self>) {
        let Some(pattern) = self.pattern(cx) else {
            return;
        };
        let Some(form) = &self.form else {
            return;
        };
        let Some(find) = &form.find else {
            return;
        };
        let with = find.with.read(cx).text().to_owned();
        let after = form.text.update(cx, |text, cx| {
            let range = text.current_highlight()?;
            let new = pattern.replacement(text.text(), &range, &with);

            text.replace_range(range.clone(), &new, cx);
            Some(range.start + new.len())
        });

        if let Some(after) = after {
            form.text.update(cx, |text, cx| {
                let found = pattern.matches(text.text());

                text.mark_ranges(found, false, cx);
                text.current_from(after, cx);
            });
            self.show_match(cx);
        }

        cx.notify();
    }

    fn replace_matches(&mut self, cx: &mut Context<Self>) {
        let Some(pattern) = self.pattern(cx) else {
            return;
        };
        let Some(form) = &self.form else {
            return;
        };
        let Some(find) = &form.find else {
            return;
        };
        let with = find.with.read(cx).text().to_owned();
        let count = form.text.update(cx, |text, cx| {
            let (new, count) = pattern.replace_all(text.text(), &with);

            if count > 0 {
                // One edit, so one Ctrl+Z takes it back.
                text.replace_range(0..text.text().len(), &new, cx);
            }

            count
        });

        self.say(match count {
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

    fn show_match(&self, cx: &Context<Self>) {
        let y = self
            .form
            .as_ref()
            .and_then(|form| form.text.read(cx).current_highlight_y());

        if let Some(y) = y {
            self.scroll_note_to(y, 0.33);
        }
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

    pub(super) fn find_bar(&self, find: &Find, cx: &mut Context<Self>) -> AnyElement {
        let look = self.look;
        let (current, count) = self
            .form
            .as_ref()
            .map_or((None, 0), |form| form.text.read(cx).highlight_position());
        let typed = !find.needle.read(cx).text().is_empty();
        let (label, ink) = match (&find.error, current) {
            (Some(error), _) if typed => (error.clone(), look.bad),
            (_, Some(current)) => (format!("{current} of {count}"), look.ink3),
            _ if typed => ("No matches".to_owned(), look.ink3),
            _ => (String::new(), look.ink3),
        };

        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(6.))
            .flex_shrink_0()
            .px_4()
            .py_2()
            .border_b_1()
            .border_color(rgba(look.line))
            .child(self.boxed(find.needle.clone()).min_w(px(150.)))
            .child(
                self.chip("find-regex", find.regex, ".*")
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(find) = this.form.as_mut().and_then(|form| form.find.as_mut()) {
                            find.regex = !find.regex;
                        }

                        this.look_again(true, cx);
                    })),
            )
            .child(
                self.icon_button("find-back", "icons/chevron-up.svg", "Previous match", false)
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
            )
            .child(self.boxed(find.with.clone()).min_w(px(150.)))
            .child(
                self.button("replace-one", "Replace", false)
                    .on_click(cx.listener(|this, _, _, cx| this.replace_match(cx))),
            )
            .child(
                self.button("replace-all", "All", false)
                    .on_click(cx.listener(|this, _, _, cx| this.replace_matches(cx))),
            )
            .child(
                self.icon_button("find-close", "icons/x.svg", "Close   Esc", false)
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.close_find(window, cx);
                    })),
            )
            .child(
                div()
                    .text_size(px(11.5))
                    .text_color(rgb(ink))
                    .max_w(px(320.))
                    .truncate()
                    .child(label),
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
