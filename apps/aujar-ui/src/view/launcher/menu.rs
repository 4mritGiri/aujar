//! The actions menu (Ctrl+K or right-click) and the "..." menu in the search bar.

use super::grid::{APPS_AS_LIST, apps_as_list};
use super::launcher_view::{LauncherView, WINDOW_H};
use super::scope::Quick;
use crate::model::{Action, MenuItem, menu_items};
use crate::support::files::open_path;
use crate::support::web::is_web_url;
use gpui::{
    AnyElement, Context, MouseButton, MouseDownEvent, SharedString, Window, div, prelude::*, px,
    rgb, rgba,
};
use std::sync::atomic::Ordering;

pub struct ContextMenu {
    items: Vec<MenuItem>,
    selected: usize,
    /// Top-left corner in window coordinates.
    x: f32,
    y: f32,
}

const MENU_W: f32 = 232.0;

const MENU_ROW_H: f32 = 32.0;

/// The items of the "..." menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MoreAction {
    Grid,
    List,
    Tips,
    Settings,
}

impl LauncherView {
    /// Open the actions menu for result `index` at window position (`x`, `y`), or beside the
    /// selected row when opened from the keyboard.
    pub fn open_menu(&mut self, index: usize, at: Option<(f32, f32)>, cx: &mut Context<Self>) {
        if index >= self.results.len() {
            return;
        }

        if self.selected != index {
            self.selected = index;
            self.confirming = None;
            self.refresh_preview();
        }

        let items = menu_items(&self.results[index], self.can_look_up());

        if items.is_empty() {
            return;
        }

        let width = self.settings.appearance.width as f32;
        let height = items.len() as f32 * MENU_ROW_H + 12.0;

        // Keyboard: a fixed spot under the search bar, near the left of the list.
        let (x, y) = at.unwrap_or((width - MENU_W - 24.0, 120.0));

        self.menu = Some(ContextMenu {
            items,
            selected: 0,
            x: x.clamp(8.0, (width - MENU_W - 8.0).max(8.0)),
            y: y.clamp(8.0, (self.window_h - height - 8.0).max(8.0)),
        });

        cx.notify();
    }

    fn close_menu(&mut self, cx: &mut Context<Self>) {
        if self.menu.take().is_some() {
            cx.notify();
        }
    }

    /// Run a menu action on the selected result.
    fn perform(&mut self, action: Action, window: &mut Window, cx: &mut Context<Self>) {
        self.menu = None;

        let Some(hit) = self.results.get(self.selected).cloned() else {
            return;
        };

        match action {
            Action::Primary => self.launch_selected(false, window, cx),
            Action::Reveal => self.launch_selected(true, window, cx),
            Action::Copy => {
                cx.write_to_clipboard(self.clipboard_item_for(&hit));
                self.close(window, cx);
            }
            Action::LookUp => self.look_up(cx),
            Action::WebSearch => self.open_web_search(window, cx),
            Action::OpenLink => {
                let text = self.copy_text(&hit);
                let first = text.lines().next().unwrap_or_default().trim();

                if is_web_url(first) {
                    cx.open_url(first);
                    self.close(window, cx);
                }
            }
            Action::RemoveClip => self.ask_remove_clip(&hit, cx),
            Action::PinClip => self.toggle_pin(&hit, cx),
            Action::EditPicture => self.edit_picture(&hit, window, cx),
            Action::OpenClip => {
                if let Some(path) = self.clip_path(&hit) {
                    open_path(&path);
                    self.close(window, cx);
                }
            }
        }

        cx.notify();
    }

    /// Keys while the actions menu is open. Everything else is swallowed.
    pub fn on_menu_key(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(menu) = self.menu.as_mut() else {
            return;
        };

        let count = menu.items.len();

        match key {
            "escape" => self.close_menu(cx),
            "down" | "tab" => {
                menu.selected = (menu.selected + 1) % count;
                cx.notify();
            }
            "up" => {
                menu.selected = (menu.selected + count - 1) % count;
                cx.notify();
            }
            "enter" => {
                let action = menu.items[menu.selected].action;

                self.perform(action, window, cx);
            }
            _ => {}
        }
    }

    /// The right-click / Ctrl+K actions menu, with a transparent backdrop that dismisses it.
    pub fn render_menu(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let menu = self.menu.as_ref()?;
        let pal = self.palette;

        let rows = menu.items.iter().enumerate().map(|(index, item)| {
            let action = item.action;
            let selected = index == menu.selected;
            // Deleting is red: the text, and the row when it is selected.
            let (fill, ink) = if action.is_destructive() {
                (pal.danger, pal.danger)
            } else {
                (pal.accent, pal.text)
            };

            div()
                .id(SharedString::from(format!("menu-{index}")))
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap_4()
                .mx_1()
                .px_3()
                .h(px(MENU_ROW_H))
                .rounded_md()
                .cursor_pointer()
                .when(selected, |this| {
                    this.bg(rgb(fill)).text_color(rgb(pal.on_accent))
                })
                .when(!selected, |this| {
                    this.text_color(rgb(ink))
                        .hover(|style| style.bg(rgba(pal.hover)))
                })
                .on_click(cx.listener(move |this, _event, window, cx| {
                    this.perform(action, window, cx);
                }))
                .child(div().text_sm().child(item.label.clone()))
                .child(
                    div()
                        .text_xs()
                        .text_color(if selected {
                            rgba(pal.on_accent_dim)
                        } else {
                            rgb(pal.text_faint)
                        })
                        .child(item.shortcut),
                )
        });

        let dismiss = |this: &mut Self,
                       _event: &MouseDownEvent,
                       _window: &mut Window,
                       cx: &mut Context<Self>| {
            this.close_menu(cx);
        };

        Some(
            div()
                .absolute()
                .top_0()
                .left_0()
                .w_full()
                .h(px(self.window_h.max(WINDOW_H)))
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .size_full()
                        .on_mouse_down(MouseButton::Left, cx.listener(dismiss))
                        .on_mouse_down(MouseButton::Right, cx.listener(dismiss)),
                )
                .child(
                    div()
                        .absolute()
                        .left(px(menu.x))
                        .top(px(menu.y))
                        .w(px(MENU_W))
                        .py_1()
                        .rounded_lg()
                        .border_1()
                        .border_color(rgba(pal.border))
                        .bg(rgba(pal.menu))
                        .occlude()
                        .children(rows),
                )
                .into_any_element(),
        )
    }

    /// Run the same search again so the list is laid out afresh (grid or list).
    fn relayout(&mut self) {
        let hits = self.all_hits.clone();
        let sections = self.all_sections.clone();

        self.install(hits, sections);
    }

    fn more_action(&mut self, action: MoreAction, window: &mut Window, cx: &mut Context<Self>) {
        self.more = false;

        match action {
            MoreAction::Grid => {
                APPS_AS_LIST.store(false, Ordering::Relaxed);
                self.relayout();
            }
            MoreAction::List => {
                APPS_AS_LIST.store(true, Ordering::Relaxed);
                self.relayout();
            }
            MoreAction::Tips => self.tips = true,
            MoreAction::Settings => {
                self.enter_settings(None, window, cx);
                return;
            }
        }

        cx.notify();
    }

    /// The "..." menu under the search bar: view options of the current view, tips, settings.
    pub fn render_more(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.more {
            return None;
        }

        let pal = self.palette;
        let mut items: Vec<(MoreAction, &'static str, bool)> = Vec::new();

        if matches!(self.scope, Some(Quick::Applications | Quick::Files)) {
            items.push((MoreAction::Grid, "View as Grid", !apps_as_list()));
            items.push((MoreAction::List, "View as List", apps_as_list()));
        }

        items.push((MoreAction::Tips, "Tips & shortcuts", false));
        items.push((MoreAction::Settings, "Settings", false));

        let rows: Vec<AnyElement> = items
            .into_iter()
            .enumerate()
            .map(|(index, (action, label, checked))| {
                div()
                    .id(SharedString::from(format!("more-{index}")))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .mx_1()
                    .px_3()
                    .h(px(MENU_ROW_H))
                    .rounded_md()
                    .cursor_pointer()
                    .text_color(rgb(pal.text))
                    .hover(|style| style.bg(rgba(pal.hover)))
                    .child(
                        div()
                            .w(px(14.))
                            .flex_shrink_0()
                            .text_sm()
                            .text_color(rgb(pal.accent_fg))
                            .child(if checked { "\u{2713}" } else { "" }),
                    )
                    .child(div().text_sm().child(label))
                    .on_click(cx.listener(move |this, _event, window, cx| {
                        this.more_action(action, window, cx);
                    }))
                    .into_any_element()
            })
            .collect();

        let dismiss = |this: &mut Self,
                       _event: &MouseDownEvent,
                       _window: &mut Window,
                       cx: &mut Context<Self>| {
            this.more = false;
            cx.notify();
        };

        Some(
            div()
                .absolute()
                .top_0()
                .left_0()
                .w_full()
                .h(px(self.window_h.max(WINDOW_H)))
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .size_full()
                        .on_mouse_down(MouseButton::Left, cx.listener(dismiss))
                        .on_mouse_down(MouseButton::Right, cx.listener(dismiss)),
                )
                .child(
                    div()
                        .absolute()
                        .top(px(60.))
                        .right(px(256.))
                        .w(px(MENU_W))
                        .py_1()
                        .rounded_lg()
                        .border_1()
                        .border_color(rgba(pal.border))
                        .bg(rgba(pal.menu))
                        .occlude()
                        .children(rows),
                )
                .into_any_element(),
        )
    }
}
