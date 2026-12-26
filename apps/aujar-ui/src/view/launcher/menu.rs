//! The actions menu (Ctrl+K or right-click) and the "..." menu in the search bar.

use super::folders::file_path;
use super::grid::{APPS_AS_LIST, apps_as_list};
use super::launcher_view::{LauncherView, WINDOW_H};
use super::scope::Quick;
use crate::bridge::UiMessage;
use crate::color_picker::send_to_ui;
use crate::model::{Action, MenuItem, menu_items_in};
use crate::notebook::Target;
use crate::support::files::open_path;
use crate::support::open_with::{self, OpenWithApp};
use crate::support::web::is_web_url;
use gpui::{
    AnyElement, Context, MouseButton, MouseDownEvent, SharedString, Window, div, prelude::*, px,
    rgb, rgba,
};
use std::sync::atomic::Ordering;

pub struct ContextMenu {
    items: Vec<MenuItem>,
    selected: usize,
    /// While the "Open With" list is shown: the applications, and the menu to go back to.
    apps: Vec<OpenWithApp>,
    main: Option<Vec<MenuItem>>,
    /// Top-left corner in window coordinates.
    x: f32,
    y: f32,
}

/// Wide enough for "Open in File Manager  Shift+Enter".
const MENU_W: f32 = 268.0;

/// Rows a little tighter than the results: a file's menu has many of them.
const MENU_ROW_H: f32 = 30.0;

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

        let items = menu_items_in(
            &self.results[index],
            self.can_look_up(),
            self.folder.is_some(),
        );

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
            apps: Vec::new(),
            main: None,
            x: x.clamp(8.0, (width - MENU_W - 8.0).max(8.0)),
            y: y.clamp(8.0, (self.window_h - height - 8.0).max(8.0)),
        });

        cx.notify();
    }

    /// Development builds: open the selected row's menu (and its "Open With" list) for a capture.
    #[cfg(debug_assertions)]
    pub fn dev_open_menu(&mut self, open_with: bool, cx: &mut Context<Self>) {
        self.open_menu(self.selected, Some((40.0, 140.0)), cx);

        if open_with {
            self.show_open_with(cx);
        }
    }

    fn close_menu(&mut self, cx: &mut Context<Self>) {
        if self.menu.take().is_some() {
            cx.notify();
        }
    }

    /// "Open With ›": the menu turns into the applications that can open the file, the
    /// desktop's default first, under a row that leads back.
    fn show_open_with(&mut self, cx: &mut Context<Self>) {
        let Some(path) = self.results.get(self.selected).and_then(file_path) else {
            return;
        };
        let apps = open_with::apps_for(&path);
        let window_h = self.window_h;
        let Some(menu) = self.menu.as_mut() else {
            return;
        };
        let row = |action: Action, label: String| MenuItem {
            action,
            label,
            shortcut: "",
        };
        let mut items = vec![row(Action::MenuBack, "Open With".to_owned())];

        if apps.is_empty() {
            items.push(row(Action::MenuBack, "No applications found".to_owned()));
        }

        items.extend(apps.iter().enumerate().map(|(index, app)| {
            let label = if app.default {
                format!("{} (default)", app.name)
            } else {
                app.name.clone()
            };

            row(Action::OpenWithApp(index), label)
        }));

        let height = items.len() as f32 * MENU_ROW_H + 12.0;

        menu.selected = 1;
        menu.main = Some(std::mem::replace(&mut menu.items, items));
        menu.apps = apps;
        menu.y = menu.y.min(window_h - height - 8.0).max(8.0);
        cx.notify();
    }

    /// Back from the "Open With" list to the menu, on its "Open With" row.
    fn menu_back(&mut self, cx: &mut Context<Self>) {
        let Some(menu) = self.menu.as_mut() else {
            return;
        };

        if let Some(main) = menu.main.take() {
            menu.selected = main
                .iter()
                .position(|item| item.action.opens_submenu())
                .unwrap_or(0);
            menu.items = main;
            menu.apps.clear();
            cx.notify();
        }
    }

    /// Run a menu action on the selected result.
    fn perform(&mut self, action: Action, window: &mut Window, cx: &mut Context<Self>) {
        match action {
            Action::OpenWith => return self.show_open_with(cx),
            Action::MenuBack => return self.menu_back(cx),
            _ => {}
        }

        let apps = self.menu.take().map(|menu| menu.apps).unwrap_or_default();

        let Some(hit) = self.results.get(self.selected).cloned() else {
            return;
        };

        if self.perform_file_action(action, window, cx) {
            return;
        }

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
            Action::ReadInNotes => {
                if let Some(path) = file_path(&hit) {
                    send_to_ui(UiMessage::Notebook(Target::File(path)));
                    self.close(window, cx);
                }
            }
            Action::OpenClip => {
                if let Some(path) = self.clip_path(&hit) {
                    open_path(&path);
                    self.close(window, cx);
                }
            }
            Action::OpenWithApp(index) => {
                if let (Some(app), Some(path)) = (apps.get(index), file_path(&hit)) {
                    match open_with::launch(app, &path) {
                        Ok(()) => self.close(window, cx),
                        Err(error) => self.status = Some(error),
                    }
                }
            }
            Action::OpenInFileManager => self.open_externally(&hit, window, cx),
            Action::MoveToTrash => {
                self.ask_trash(&hit, cx);
            }
            Action::OpenWith
            | Action::MenuBack
            | Action::OpenInTerminal
            | Action::Cut
            | Action::CopyFile
            | Action::PasteInto
            | Action::Paste
            | Action::Rename
            | Action::Duplicate
            | Action::NewFolder
            | Action::Compress
            | Action::Extract
            | Action::Properties
            | Action::DeletePermanently => {}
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
            // Right opens "Open With", Left comes back from it.
            "right" if menu.items[menu.selected].action.opens_submenu() => {
                self.show_open_with(cx);
            }
            "left" if menu.main.is_some() => self.menu_back(cx),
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

        let in_list = menu.main.is_some();
        let rows = menu.items.iter().enumerate().map(|(index, item)| {
            let action = item.action;
            let selected = index == menu.selected;
            // Chevrons are RGB glyphs; the shortcut text may be translucent on the accent.
            let faint = if selected {
                pal.on_accent
            } else {
                pal.text_faint
            };
            let shortcut_ink = if selected {
                rgba(pal.on_accent_dim)
            } else {
                rgb(pal.text_faint)
            };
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
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_1()
                        .min_w(px(0.))
                        // The row that leads back from "Open With" starts with a back chevron.
                        .when(in_list && index == 0, |this| {
                            this.child(self.glyph("icons/chevron-left.svg", 12., faint))
                        })
                        .child(div().text_sm().truncate().child(item.label.clone())),
                )
                .when(action.opens_submenu(), |this| {
                    this.child(self.glyph("icons/chevron-right.svg", 12., faint))
                })
                .when(!action.opens_submenu(), |this| {
                    this.child(
                        div()
                            .text_xs()
                            .text_color(shortcut_ink)
                            .child(item.shortcut),
                    )
                })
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
    /// The "..." menu, opening upward from its button at the end of the footer; `card_bottom`
    /// is where the card (and so the footer) ends.
    pub fn render_more(&self, card_bottom: f32, cx: &mut Context<Self>) -> Option<AnyElement> {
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

        // Above the footer (36 high) with a little air; never above the window's top.
        let menu_h = items.len() as f32 * MENU_ROW_H + 10.0;
        let top = (card_bottom - 36.0 - 6.0 - menu_h).max(6.0);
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
                .h(px(card_bottom.max(top + menu_h)))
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
                        .top(px(top))
                        .right(px(10.))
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
