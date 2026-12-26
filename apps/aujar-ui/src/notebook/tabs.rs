//! Tabs: each has a view and what is open in it. Only the one shown is alive; the others keep
//! where they were.

use super::{
    Notebook, Page,
    cards::Popup,
    database::Ghost,
    home::Moved,
    layout::Side,
    notes::kind_icon,
    panes::{CarriedTab, carry},
};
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
    /// It stands before the others, and is not closed with them.
    pub(super) pinned: bool,
}

impl Tab {
    pub(super) fn new(page: Page) -> Self {
        Self {
            page,
            note: None,
            pinned: false,
        }
    }

    pub(super) fn with_note(page: Page, note: String) -> Self {
        Self {
            note: Some(note),
            ..Self::new(page)
        }
    }
}

/// Where the tab shown is after the one at `from` was put at `to`.
fn shown_after(shown: usize, from: usize, to: usize) -> usize {
    if shown == from {
        to
    } else {
        let without = shown - usize::from(from < shown);

        without + usize::from(to <= without)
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
    pub(super) fn keep_tab(&mut self, cx: &mut Context<Self>) {
        // It was noted when they, or the file, opened.
        if self.prefs.is_some() || self.reader.is_some() {
            return;
        }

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
            pinned: self.tabs[self.tab].pinned,
        };
    }

    /// Show what the tab at `at` has. What was open is put away already.
    pub(super) fn show_tab(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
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

    pub(super) fn switch_tab(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        if at == self.tab {
            self.close_prefs(window, cx);
            self.close_reader(window, cx);
            return;
        }

        if at >= self.tabs.len() {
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

    /// A tab after the one shown.
    pub(super) fn new_tab(&mut self, tab: Tab, window: &mut Window, cx: &mut Context<Self>) {
        self.keep_tab(cx);

        if self.may_leave(window, cx) {
            self.put_away();

            let at = self.place_for(self.tab + 1, tab.pinned);

            self.tabs.insert(at, tab);
            self.show_tab(at, window, cx);
        }
    }

    /// `at`, or as near to it as one that is `pinned` or not can be.
    pub(super) fn place_for(&self, at: usize, pinned: bool) -> usize {
        let first = self.tabs.iter().filter(|tab| tab.pinned).count();

        if pinned {
            at.min(first)
        } else {
            at.clamp(first, self.tabs.len())
        }
    }

    /// Put the tab at `from` before the one at `to`.
    pub(super) fn move_tab(&mut self, from: usize, to: usize, cx: &mut Context<Self>) {
        if from >= self.tabs.len() {
            return;
        }

        let tab = self.tabs.remove(from);
        let to = self.place_for(to - usize::from(from < to), tab.pinned);

        self.tabs.insert(to, tab);
        self.tab = shown_after(self.tab, from, to);
        cx.notify();
    }

    fn pin_tab(&mut self, at: usize, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.get_mut(at) else {
            return;
        };

        tab.pinned = !tab.pinned;

        // At the end of those pinned, or the first after them.
        let to = if tab.pinned { self.tabs.len() } else { 0 };

        self.move_tab(at, to, cx);
    }

    /// Close the tabs after the one at `at`, or all but it. Those pinned stay.
    fn close_others(
        &mut self,
        at: usize,
        after: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if at != self.tab {
            self.switch_tab(at, window, cx);

            // Something open there is not saved.
            if at != self.tab {
                return;
            }
        }

        let gone = |tab: &Tab| !after && !tab.pinned;
        let shown = at - self.tabs[..at].iter().filter(|tab| gone(tab)).count();
        let mut index = 0;

        self.tabs.retain(|tab| {
            let stays = index == at || tab.pinned || (after && index < at);

            index += 1;
            stays
        });
        self.tab = shown;
        cx.notify();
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
    pub(super) fn tab_name(&self, at: usize, cx: &Context<Self>) -> (String, &'static str) {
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
            if self.prefs.is_some() {
                return ("Settings".to_owned(), "icons/settings.svg");
            }

            if let Some(name) = self.reader_name() {
                return (name.to_string(), "icons/file.svg");
            }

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

    /// What a click with the right button on a tab offers.
    fn tab_menu(&self, at: usize, cx: &mut Context<Self>) -> AnyElement {
        type Act = fn(&mut Notebook, usize, &mut Window, &mut Context<Notebook>);

        let many = self.tabs.len() > 1;
        let last = at + 1 == self.tabs.len();
        let row = |label: &'static str,
                   icon: &'static str,
                   can: bool,
                   act: Act,
                   cx: &mut Context<Self>| {
            self.menu_row_if(label, Some(icon), label, can)
                .when(label == "Close", |this| this.child(self.key("Ctrl+W")))
                .on_click(cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();

                    if can {
                        this.pop = None;
                        act(this, at, window, cx);
                        cx.notify();
                    }
                }))
                .into_any_element()
        };
        let mut rows = vec![
            row(
                "Close",
                "icons/x.svg",
                many || self.is_part(),
                |this, at, window, cx| {
                    if !this.close_tab(at, window, cx) && !this.close_part(window, cx) {
                        this.take_heir(window, cx);
                    }
                },
                cx,
            ),
            row(
                "Close Other Tabs",
                "icons/layers.svg",
                many,
                |this, at, window, cx| this.close_others(at, false, window, cx),
                cx,
            ),
            row(
                "Close Tabs to the Right",
                "icons/chevron-right.svg",
                !last,
                |this, at, window, cx| this.close_others(at, true, window, cx),
                cx,
            ),
            self.menu_line(),
            row(
                if self.tab_is_pinned(at) {
                    "Unpin"
                } else {
                    "Pin"
                },
                "icons/pin.svg",
                true,
                |this, at, _, cx| this.pin_tab(at, cx),
                cx,
            ),
            self.menu_line(),
        ];

        let sides: [(&'static str, &'static str, Act); 4] = [
            (
                "Split Right",
                "icons/split-right.svg",
                |this, at, window, cx| this.split_tab(at, Side::Right, window, cx),
            ),
            (
                "Split Down",
                "icons/split-down.svg",
                |this, at, window, cx| this.split_tab(at, Side::Down, window, cx),
            ),
            (
                "Split Left",
                "icons/split-left.svg",
                |this, at, window, cx| this.split_tab(at, Side::Left, window, cx),
            ),
            ("Split Up", "icons/split-up.svg", |this, at, window, cx| {
                this.split_tab(at, Side::Up, window, cx)
            }),
        ];

        rows.extend(
            sides
                .into_iter()
                .map(|(label, icon, act)| row(label, icon, true, act, cx)),
        );

        if self.is_part() {
            rows.push(row(
                "Move to the Next Part",
                "icons/swap.svg",
                true,
                Self::pass_on,
                cx,
            ));
        }

        rows.push(row(
            "Open in New Window",
            "icons/window.svg",
            true,
            Self::pop_out,
            cx,
        ));
        self.popup("tab-menu", 230., rows, cx)
    }

    fn tab_is_pinned(&self, at: usize) -> bool {
        self.tabs.get(at).is_some_and(|tab| tab.pinned)
    }

    pub(super) fn tab_bar(&self, cx: &mut Context<Self>) -> AnyElement {
        let look = self.look;
        let many = self.tabs.len() > 1;
        let tabs: Vec<AnyElement> = (0..self.tabs.len())
            .map(|at| {
                let on = at == self.tab;
                let (title, icon) = self.tab_name(at, cx);
                let group = SharedString::from(format!("tab-{at}"));
                let pinned = self.tab_is_pinned(at);
                let menu = (self.pop == Some(Popup::Tab(at))).then(|| self.tab_menu(at, cx));
                let ghost = SharedString::from(title.clone());
                let carried = CarriedTab {
                    from: cx.entity().downgrade(),
                    at,
                };

                rounded_px(div(), 8.)
                    .id(("tab", at))
                    .group(group.clone())
                    .relative()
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
                    // It leaves its place while it is carried.
                    .when(self.carried == Some(at), |this| this.opacity(0.35))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.close_popups();
                            this.pop = Some(Popup::Tab(at));
                            cx.notify();
                        }),
                    )
                    .on_mouse_down(
                        MouseButton::Middle,
                        cx.listener(move |this, _, window, cx| {
                            if !this.tab_is_pinned(at) {
                                this.close_tab(at, window, cx);
                            }
                        }),
                    )
                    .on_drag(carried, move |carried, offset, _, cx| {
                        carry(carried, cx);

                        let ghost = Ghost(ghost.clone(), look.raise, look.ink, offset);

                        cx.new(|_| ghost)
                    })
                    .child(self.before_tab(at, group.clone(), cx))
                    .child(self.icon(icon, 14., if on { look.ink } else { look.ink3 }))
                    .child(div().flex_1().min_w_0().truncate().child(title))
                    .when(pinned, |this| {
                        this.child(
                            div()
                                .size(px(20.))
                                .flex_shrink_0()
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(self.icon("icons/pin.svg", 12., look.ink3)),
                        )
                    })
                    .children(menu)
                    .when(many && !pinned, |this| {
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
                        this.new_tab(Tab::new(Page::Folder(String::new())), window, cx);
                    })),
            )
            // The rest of the bar: a tab dropped there goes to the end.
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_w(px(8.))
                    .h(px(30.))
                    .child(self.before_tab(self.tabs.len(), "tab-rest".into(), cx)),
            )
            .into_any_element()
    }

    /// Takes tabs, folders and notes dropped before the tab at `at`, with a line where they go.
    fn before_tab(&self, at: usize, id: SharedString, cx: &mut Context<Self>) -> AnyElement {
        let ink = rgb(self.look.accent);

        div()
            .id(SharedString::from(format!("{id}-drop")))
            .absolute()
            .inset_0()
            .border_color(ink)
            .drag_over::<CarriedTab>(|style, _, _, _| style.border_l_2())
            .drag_over::<Moved>(|style, _, _, _| style.border_l_2())
            .on_drop(cx.listener(move |this, carried: &CarriedTab, window, cx| {
                this.drop_tab(carried, at, window, cx);
            }))
            .on_drop(cx.listener(move |this, moved: &Moved, window, cx| {
                this.drop_thing(&moved.0, at, window, cx);
            }))
            .into_any_element()
    }
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tab_shown_stays_the_one_shown() {
        for (from, to) in [(0, 2), (2, 0), (1, 1), (3, 1), (0, 3)] {
            for shown in 0..4 {
                let mut tabs = vec![0, 1, 2, 3];
                let tab = tabs.remove(from);

                tabs.insert(to, tab);
                assert_eq!(tabs[shown_after(shown, from, to)], shown, "{from} to {to}");
            }
        }
    }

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
