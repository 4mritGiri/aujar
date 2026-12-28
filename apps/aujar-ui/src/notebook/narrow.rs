//! The window as small as a phone: one bar, one thing at a time, and the sidebar over it. A part
//! of a divided window keeps its tabs, which can be dragged to the other parts.

use super::{Notebook, Page, cards::Popup, look::corners, shell_place, tabs::Tab};
use aujar_vault::notes::{NoteKind, Place};
use gpui::{
    Animation, AnimationExt, AnyElement, Context, Focusable, FontWeight, MouseButton, SharedString,
    Window, div, ease_out_quint, prelude::*, px, relative, rgb, rgba,
};
use std::time::Duration;

/// Under this width there is one thing at a time.
const SMALL: f32 = 640.;
/// The bar at the top, with its line.
pub(super) const BAR: f32 = 46.;
/// Scrolled this far, the large name is gone and the bar has it.
const NAMED: f32 = 38.;

impl Notebook {
    /// Whether the window is as small as a phone.
    pub(super) fn is_small(&self) -> bool {
        self.wide < SMALL && !self.is_part() && self.sticky.is_none()
    }

    /// Note how wide the window is, before anything is drawn.
    pub(super) fn measure(&mut self, window: &Window) {
        self.wide = f32::from(self.room(window).width).max(shell_place::LEAST.0);

        if self.has_room_for_sidebar() {
            self.drawer = false;
        }
    }

    /// Show or hide the sidebar: over the rest when there is no room beside it.
    pub(super) fn toggle_sidebar(&mut self) {
        if self.has_room_for_sidebar() {
            self.sidebar = !self.sidebar;
        } else {
            self.drawer = !self.drawer;
        }
    }

    /// Whether something is open that takes the list's place in a small window.
    pub(super) fn is_inside(&self) -> bool {
        self.reader.is_some()
            || self.form.is_some()
            || self.vault.is_shown()
            || self.vault.shows_recovery_key()
    }

    /// One step out, as Escape does: from a note to its folder, from there to the one around it.
    fn step_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.remarks.take().is_some() || (self.form.is_some() && self.gathered.take().is_some())
        {
            // The note is under them.
        } else if self.prefs.is_some() {
            self.close_prefs(window, cx);
        } else if self.reader.is_some() {
            self.close_reader(window, cx);
        } else if self.form.is_some() {
            if self.may_leave(window, cx) {
                self.put_away();
                window.focus(&self.focus_handle, cx);
            }
        } else if self.shelf.take().is_none()
            && !self.vault_escape(window, cx)
            && let Some(around) = self.folder_around()
        {
            self.go(around, window, cx);
        }

        cx.notify();
    }

    fn can_step_back(&self) -> bool {
        self.prefs.is_some()
            || self.is_inside()
            || self.shelf.is_some()
            || self.remarks.is_some()
            || self.folder_around().is_some()
    }

    /// What is after the window's lights: the sidebar, the way back, the name, the buttons.
    pub(super) fn small_bar(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut bar = vec![
            self.icon_button(
                "sidebar-toggle",
                "icons/sidebar.svg",
                "Sidebar",
                self.drawer,
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.toggle_sidebar();
                cx.notify();
            }))
            .into_any_element(),
        ];

        if self.can_step_back() {
            bar.push(
                self.icon_button("small-back", "icons/arrow-left.svg", "Back   Esc", false)
                    .on_click(cx.listener(|this, _, window, cx| this.step_back(window, cx)))
                    .into_any_element(),
            );
        }

        // Large on the page itself, until that is scrolled away.
        let free = !self.is_inside() && self.prefs.is_none();
        let large = free && self.in_gallery();
        let gone = large && self.home_scroll.offset().y < px(-NAMED);
        // Over a list and a board it is there anyway.
        let there = free
            || self.prefs.is_none()
                && self
                    .form
                    .as_ref()
                    .is_some_and(|form| form.note.kind == NoteKind::Board);
        let name = match self.reader_name() {
            Some(name) => name.to_string(),
            None => self.tab_name(self.tab, cx).0,
        };

        bar.push(
            div()
                .flex_1()
                .min_w_0()
                .px(px(6.))
                .truncate()
                .text_size(px(14.))
                .font_weight(FontWeight::SEMIBOLD)
                .when(!there || gone, |this| this.child(name))
                .into_any_element(),
        );

        if self.tabs.len() > 1 {
            bar.push(self.tabs_button(cx));
        }

        match &self.form {
            _ if self.reader.is_some() && self.prefs.is_none() => {
                bar.extend(self.reader_buttons(cx));
            }
            Some(form) if self.prefs.is_none() && !self.has_own_head(form) => {
                bar.extend(self.note_buttons(form, cx));
            }
            _ if large && self.shelf.is_none() => {
                // The first one is New, which has its own button here.
                bar.extend(self.home_buttons(cx).into_iter().skip(1));
            }
            _ => bar.push(
                self.icon_button("palette-open", "icons/search.svg", "Search   Ctrl+K", false)
                    .on_click(cx.listener(|this, _, window, cx| this.open_palette(window, cx)))
                    .into_any_element(),
            ),
        }

        bar
    }

    /// Boards write their name in a bar of their own, and the Trash asks what to do there.
    pub(super) fn has_own_head(&self, form: &super::notes::NoteForm) -> bool {
        form.note.kind == NoteKind::Board || form.note.place == Place::Trash
    }

    /// How many tabs there are; a click lists them.
    fn tabs_button(&self, cx: &mut Context<Self>) -> AnyElement {
        let look = self.look;
        let open = self.pop == Some(Popup::Tabs);
        let menu = open.then(|| {
            let mut rows: Vec<AnyElement> = (0..self.tabs.len())
                .map(|at| {
                    let (name, icon) = self.tab_name(at, cx);

                    self.menu_row(
                        SharedString::from(format!("small-tab-{at}")),
                        Some(icon),
                        name,
                    )
                    .when(at == self.tab, |this| this.bg(rgba(look.selected)))
                    .child(
                        self.icon_button(
                            format!("small-close-{at}"),
                            "icons/x.svg",
                            "Close",
                            false,
                        )
                        .size(px(20.))
                        .on_click(cx.listener(
                            move |this, _, window, cx| {
                                cx.stop_propagation();
                                this.close_tab(at, window, cx);
                            },
                        )),
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.pop = None;
                        this.switch_tab(at, window, cx);
                    }))
                    .into_any_element()
                })
                .collect();

            rows.push(self.menu_line());
            rows.push(
                self.menu_row("small-tab-new", Some("icons/plus.svg"), "New tab")
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.pop = None;
                        this.new_tab(Tab::new(Page::Folder(String::new())), window, cx);
                    }))
                    .into_any_element(),
            );
            self.popup("tabs-menu", 250., rows, cx)
        });

        div()
            .relative()
            .child(
                self.icon_button("small-tabs", "icons/square.svg", "Tabs", open)
                    .relative()
                    .child(
                        div()
                            .absolute()
                            .inset_0()
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(px(9.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(look.ink2))
                            .child(self.tabs.len().to_string()),
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.pop = Some(Popup::Tabs);
                        cx.notify();
                    })),
            )
            .children(menu)
            .into_any_element()
    }

    /// The filter under the bar: in a small window the sidebar, which has it, is not seen.
    pub(super) fn small_filter(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let look = self.look;
        let area = self.search.read(cx);
        let wanted = !area.text().is_empty() || self.search.focus_handle(cx).is_focused(window);

        if !self.is_small() || self.drawer || self.prefs.is_some() || self.is_inside() || !wanted {
            return None;
        }

        Some(
            div()
                .flex()
                .items_center()
                .flex_shrink_0()
                .gap(px(6.))
                .h(px(44.))
                .pl(px(18.))
                .pr(px(12.))
                .border_b_1()
                .border_color(rgba(look.line))
                .bg(rgb(look.canvas))
                .child(self.icon("icons/search.svg", 14., look.ink3))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .child(self.search.clone()),
                )
                .child(
                    self.icon_button("small-filter-end", "icons/x.svg", "Show all", false)
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.search.update(cx, |search, cx| search.set_text("", cx));
                            window.focus(&this.focus_handle, cx);
                            cx.notify();
                        })),
                )
                .into_any_element(),
        )
    }

    /// The sidebar over the rest, where there is no room beside it.
    pub(super) fn small_side(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.drawer {
            return None;
        }

        let look = self.look;
        let side = if self.prefs.is_some() {
            self.prefs_nav(cx)
        } else {
            self.sidebar(cx)
        };
        let side = corners(div(), self.round([0., 0., 0., self.corner]))
            .absolute()
            .top_0()
            .bottom_0()
            .bg(rgb(look.pane))
            .shadow(look.shadow())
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(side);
        let side = if self.settings.appearance.animations {
            side.with_animation(
                "small-side",
                Animation::new(Duration::from_millis(180)).with_easing(ease_out_quint()),
                |side, done| side.left(px(-super::SIDEBAR * (1. - done))),
            )
            .into_any_element()
        } else {
            side.left_0().into_any_element()
        };

        Some(
            corners(div(), self.round([0., 0., self.corner, self.corner]))
                .absolute()
                .top(px(BAR))
                .left_0()
                .right_0()
                .bottom_0()
                .occlude()
                .overflow_hidden()
                .bg(rgba(0x00000066))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        this.drawer = false;
                        cx.notify();
                    }),
                )
                .child(side)
                .into_any_element(),
        )
    }

    /// The round button for something new, over the cards or the list.
    pub(super) fn small_plus(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.is_small()
            || self.is_inside()
            || self.prefs.is_some()
            || self.manage.is_some()
            || self.shelf.is_some()
            || self.page == Page::Trash
        {
            return None;
        }

        let look = self.look;

        Some(
            div()
                .id("small-new")
                .absolute()
                .right(px(20.))
                .bottom(px(20.))
                .size(px(54.))
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .occlude()
                .cursor_pointer()
                .bg(rgb(look.ink))
                .shadow(look.shadow())
                .hover(|style| style.opacity(0.9))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .tooltip(look.tip("New\u{2026}"))
                .child(self.icon("icons/plus.svg", 22., look.canvas))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.menu = !this.menu;
                    cx.notify();
                }))
                .into_any_element(),
        )
    }

    /// The folder's name, large over its cards.
    pub(super) fn small_name(&self) -> Option<AnyElement> {
        self.is_small().then(|| {
            div()
                .pb(px(14.))
                .text_size(px(28.))
                .line_height(relative(1.2))
                .font_weight(FontWeight::BOLD)
                .child(self.page.title())
                .into_any_element()
        })
    }
}
