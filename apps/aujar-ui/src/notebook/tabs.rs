//! Tabs: each has a view and what is open in it. Only the one shown is alive; the others keep
//! where they were.

use super::{Notebook, Page, notes::kind_icon};
use crate::theme::rounded_px;
use aujar_vault::notes::{NoteKind, Place};
use gpui::{
    AnyElement, Context, MouseButton, SharedString, Window, div, prelude::*, px, rgb, rgba,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Tab {
    page: Page,
    /// The note open in it.
    note: Option<String>,
}

impl Tab {
    pub(super) fn new(page: Page) -> Self {
        Self { page, note: None }
    }
}

/// Where `path` is after the folder `from` became `to`; `None` when it was not in it.
fn followed(path: &str, from: &str, to: &str) -> Option<String> {
    let rest = path.strip_prefix(from)?;

    (rest.is_empty() || rest.starts_with('/'))
        .then(|| format!("{to}{rest}").trim_matches('/').to_owned())
}

impl Notebook {
    /// Note where the tab shown is, before another one is shown.
    fn keep_tab(&mut self, cx: &mut Context<Self>) {
        // A new note has its id only once it is saved.
        self.save_note(cx);

        let note = self
            .form
            .as_ref()
            .and_then(|form| form.id())
            .map(str::to_owned);

        self.tabs[self.tab] = Tab {
            page: self.page.clone(),
            note,
        };
    }

    /// Show what the tab at `at` has. What was open is put away already.
    fn show_tab(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.get(at).cloned() else {
            return;
        };

        self.tab = at;
        self.go(tab.page, window, cx);

        if let Some(id) = tab.note
            && self.notes.get(&id).is_some()
        {
            self.open_note(&id, window, cx);
        }
    }

    fn switch_tab(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        if at == self.tab || at >= self.tabs.len() {
            return;
        }

        self.keep_tab(cx);

        if self.may_leave(window, cx) {
            self.put_away();
            self.show_tab(at, window, cx);
        }
    }

    /// The next tab, or the one before; from the last to the first.
    pub(super) fn step_tab(&mut self, back: bool, window: &mut Window, cx: &mut Context<Self>) {
        let count = self.tabs.len();
        let step = if back { count - 1 } else { 1 };

        self.switch_tab((self.tab + step) % count, window, cx);
    }

    /// A tab after the one shown, with `note` open in it.
    pub(super) fn new_tab(
        &mut self,
        page: Page,
        note: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.keep_tab(cx);

        if self.may_leave(window, cx) {
            self.put_away();
            self.tabs.insert(self.tab + 1, Tab { page, note });
            self.show_tab(self.tab + 1, window, cx);
        }
    }

    /// Close a tab: `false` when it is the only one.
    pub(super) fn close_tab(
        &mut self,
        at: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.tabs.len() < 2 || at >= self.tabs.len() {
            return false;
        }

        if at != self.tab {
            self.tabs.remove(at);
            self.tab -= usize::from(at < self.tab);
        } else if self.may_leave(window, cx) {
            self.put_away();
            self.tabs.remove(at);
            self.show_tab(at.min(self.tabs.len() - 1), window, cx);
        }

        cx.notify();
        true
    }

    /// The folder `from` is `to` now, in every tab.
    pub(super) fn follow_folder(&mut self, from: &str, to: &str) {
        for page in self
            .tabs
            .iter_mut()
            .map(|tab| &mut tab.page)
            .chain([&mut self.page])
        {
            if let Page::Folder(path) = page
                && let Some(new) = followed(path, from, to)
            {
                *path = new;
            }
        }
    }

    /// The folder is gone: tabs in it go to the one around it.
    pub(super) fn leave_folder(&mut self, gone: &str) {
        for page in self
            .tabs
            .iter_mut()
            .map(|tab| &mut tab.page)
            .chain([&mut self.page])
        {
            if let Page::Folder(path) = page
                && followed(path, gone, "").is_some()
            {
                *path = super::home::parent(gone).to_owned();
            }
        }
    }

    /// What a tab is called, and its icon.
    fn tab_name(&self, at: usize, cx: &Context<Self>) -> (String, &'static str) {
        let page = |page: &Page| (page.title(), page.icon());
        let named = |title: &str, kind: NoteKind| {
            let title = title.trim();

            (
                if title.is_empty() {
                    kind.label()
                } else {
                    title
                }
                .to_owned(),
                kind_icon(kind),
            )
        };

        if at == self.tab {
            return match &self.form {
                Some(form) => named(form.title.read(cx).text(), form.note.kind),
                None => page(&self.page),
            };
        }

        let tab = &self.tabs[at];

        tab.note
            .as_deref()
            .and_then(|id| self.notes.get(id))
            .filter(|note| note.place != Place::Trash)
            .map_or_else(|| page(&tab.page), |note| named(note.heading(), note.kind))
    }

    pub(super) fn tab_bar(&self, cx: &mut Context<Self>) -> AnyElement {
        let look = self.look;
        let many = self.tabs.len() > 1;
        let tabs: Vec<AnyElement> = (0..self.tabs.len())
            .map(|at| {
                let on = at == self.tab;
                let (title, icon) = self.tab_name(at, cx);
                let group = SharedString::from(format!("tab-{at}"));

                rounded_px(div(), 8.)
                    .id(("tab", at))
                    .group(group.clone())
                    .flex()
                    .items_center()
                    .gap(px(7.))
                    .h(px(30.))
                    .w(px(190.))
                    .min_w(px(54.))
                    .flex_shrink_1()
                    .pl(px(10.))
                    .pr(px(5.))
                    .cursor_pointer()
                    .text_size(px(13.))
                    .text_color(rgb(if on { look.ink } else { look.ink2 }))
                    .when(on, |this| this.bg(rgba(look.fill2)))
                    .when(!on, |this| {
                        this.hover(move |style| style.bg(rgba(look.fill)))
                    })
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_mouse_down(
                        MouseButton::Middle,
                        cx.listener(move |this, _, window, cx| {
                            this.close_tab(at, window, cx);
                        }),
                    )
                    .child(self.icon(icon, 14., if on { look.ink } else { look.ink3 }))
                    .child(div().flex_1().min_w_0().truncate().child(title))
                    .when(many, |this| {
                        this.child(
                            rounded_px(div(), 5.)
                                .id(("tab-close", at))
                                .size(px(20.))
                                .flex_shrink_0()
                                .flex()
                                .items_center()
                                .justify_center()
                                .hover(move |style| style.bg(rgba(look.fill2)))
                                .when(!on, |this| {
                                    this.invisible().group_hover(group, |style| style.visible())
                                })
                                .child(self.icon("icons/x.svg", 11., look.ink2))
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    cx.stop_propagation();
                                    this.close_tab(at, window, cx);
                                })),
                        )
                    })
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.switch_tab(at, window, cx);
                    }))
                    .into_any_element()
            })
            .collect();

        div()
            .flex_1()
            .min_w_0()
            .flex()
            .items_center()
            .gap(px(3.))
            .overflow_hidden()
            .children(tabs)
            .child(
                self.icon_button("tab-new", "icons/plus.svg", "New tab   Ctrl+T", false)
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.new_tab(Page::Folder(String::new()), None, window, cx);
                    })),
            )
            .into_any_element()
    }
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tabs_follow_a_folder_and_leave_those_beside_it() {
        assert_eq!(followed("Work", "Work", "Job").as_deref(), Some("Job"));
        assert_eq!(
            followed("Work/Trips", "Work", "Old/Work").as_deref(),
            Some("Old/Work/Trips")
        );
        assert_eq!(
            followed("Work/Trips", "Work/Trips", "").as_deref(),
            Some("")
        );
        assert_eq!(followed("Workshop", "Work", "Job"), None);
    }
}

// endregion: --- Tests
