//! What is shown at the right of the board: the words found on it, and the library of things to
//! put on any board.

use super::{BoardUi, Shelf};
use crate::{
    notebook::{Confirm, Notebook},
    text_area::TextAreaEvent,
    theme::rounded_px,
};
use aujar_vault::notes::{board::Board, stock};
use gpui::{
    AnyElement, Context, Focusable, FontWeight, MouseButton, Window, div, prelude::*, px, rgb, rgba,
};

const WIDTH: f32 = 284.;
/// How many of the words found are listed.
const LISTED: usize = 60;

impl Notebook {
    /// Look for words on the board; close it when it has the keyboard.
    pub(in crate::notebook) fn find_on_board(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(ui) = self.board() else {
            return;
        };

        if ui.shelf == Some(Shelf::Find)
            && ui
                .needle
                .as_ref()
                .is_some_and(|field| field.focus_handle(cx).is_focused(window))
        {
            self.close_shelf(window, cx);
            return;
        }

        let field = match ui.needle.clone() {
            Some(field) => field,
            None => self.field_sized(
                "",
                "Find on this board",
                false,
                (13., FontWeight::NORMAL),
                window,
                cx,
            ),
        };

        field.update(cx, |field, cx| field.select_all(cx));
        window.focus(&field.focus_handle(cx), cx);

        let words = field.read(cx).text().to_owned();

        if let Some(ui) = self.board_mut() {
            ui.pop = None;
            ui.zen = false;
            ui.shelf = Some(Shelf::Find);
            ui.needle = Some(field);
        }

        self.seek(&words);
        cx.notify();
    }

    fn close_shelf(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(ui) = self.board_mut() {
            ui.shelf = None;
        }

        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    /// Something happened in the field of the search.
    pub(super) fn sought(
        &mut self,
        event: &TextAreaEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            TextAreaEvent::Escape => self.close_shelf(window, cx),
            TextAreaEvent::Changed => {
                let words = self
                    .board()
                    .and_then(|ui| ui.needle.as_ref())
                    .map(|field| field.read(cx).text().to_owned())
                    .unwrap_or_default();

                self.seek(&words);
            }
            TextAreaEvent::Submit => self.step_found(false),
            TextAreaEvent::Step { back } => self.step_found(*back),
            _ => {}
        }
    }

    fn step_found(&mut self, back: bool) {
        if let Some(ui) = self.board_mut()
            && !ui.found.is_empty()
        {
            let count = ui.found.len();

            ui.found_at = (ui.found_at + if back { count - 1 } else { 1 }) % count;
            self.show_found();
        }
    }

    // ---- The library -----------------------------------------------------------------------

    pub(super) fn open_library(&mut self, cx: &mut Context<Self>) {
        self.read_stock();

        if let Some(ui) = self.board_mut() {
            ui.pop = None;
            ui.shelf = Some(Shelf::Library);
        }

        cx.notify();
    }

    /// Read the library anew: another window may have changed it. `false` when it cannot be.
    fn read_stock(&mut self) -> bool {
        match stock::load(self.notes.path()) {
            Ok(items) => {
                if let Some(ui) = self.board_mut() {
                    ui.stock = Some(items);
                }

                true
            }
            Err(error) => {
                self.fail(format!("The library could not be read: {error}"));
                false
            }
        }
    }

    /// Change the library in its file.
    fn alter_stock(&mut self, change: impl FnOnce(&mut Vec<stock::Item>), cx: &mut Context<Self>) {
        // Writing over one that cannot be read would lose what is in it.
        if self.read_stock()
            && let Some(mut items) = self.board_mut().and_then(|ui| ui.stock.take())
        {
            change(&mut items);

            if let Err(error) = stock::save(self.notes.path(), &items) {
                self.fail(format!("The library was not saved: {error}"));
            }

            if let Some(ui) = self.board_mut() {
                ui.stock = Some(items);
            }
        }

        cx.notify();
    }

    /// Keep what is picked in the library.
    pub(super) fn keep_drawn(&mut self, cx: &mut Context<Self>) {
        let Some(ui) = self.board() else {
            return;
        };
        let mut item = ui.board.copy(&ui.board.with_frames(&ui.picked));
        let all = item.len();

        // A picture is a file of this note's.
        item.retain(|element| element.kind != "image");

        if item.is_empty() {
            self.fail("Pictures cannot be kept in the library");
            cx.notify();
            return;
        }

        let without = item.len() < all;

        self.alter_stock(|items| items.insert(0, item), cx);
        self.say(if without {
            "Added to the library, without its pictures"
        } else {
            "Added to the library"
        });

        if let Some(ui) = self.board_mut() {
            ui.shelf = Some(Shelf::Library);
        }
    }

    /// Delete one thing of the library, or (`None`) all. It was asked before.
    pub(in crate::notebook) fn drop_stock(&mut self, at: Option<usize>, cx: &mut Context<Self>) {
        // The one that was shown there, if the file was changed since.
        let shown = at.and_then(|at| self.board()?.stock.as_ref()?.get(at).cloned());

        self.alter_stock(
            |items| match (at, shown) {
                (Some(_), Some(shown)) => {
                    if let Some(at) = items.iter().position(|item| *item == shown) {
                        items.remove(at);
                    }
                }
                (None, _) => items.clear(),
                _ => {}
            },
            cx,
        );
    }

    fn open_stock_file(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.ask_files(true, window, cx, |this, paths, _, cx| {
            for path in paths {
                let read = std::fs::read_to_string(&path)
                    .map_err(|error| error.to_string())
                    .and_then(|text| stock::read(&text));

                match read {
                    Ok(more) => {
                        let count = more.len();

                        this.alter_stock(|items| items.extend(more), cx);
                        this.say(format!("{count} added to the library"));
                    }
                    Err(error) => this.fail(format!("Not opened: {error}")),
                }
            }
        });
    }

    // ---- Drawing ---------------------------------------------------------------------------

    pub(super) fn shelf(&self, ui: &BoardUi, shelf: Shelf, cx: &mut Context<Self>) -> AnyElement {
        let body = match shelf {
            Shelf::Find => self.find_body(ui, cx),
            Shelf::Library => self.library_body(ui, cx),
        };

        self.raised(11.)
            .absolute()
            .occlude()
            .cursor_default()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
            .right(px(12.))
            .top(px(56.))
            .bottom(px(58.))
            .w(px(WIDTH))
            .flex()
            .flex_col()
            .child(
                div()
                    .flex()
                    .items_center()
                    .flex_shrink_0()
                    .gap(px(4.))
                    .p(px(8.))
                    .child(
                        self.icon_button(
                            "shelf-find",
                            "icons/search.svg",
                            "Find on canvas   Ctrl+F",
                            shelf == Shelf::Find,
                        )
                        .on_click(cx.listener(|this, _, window, cx| {
                            if this.board().is_some_and(|ui| ui.shelf != Some(Shelf::Find)) {
                                this.find_on_board(window, cx);
                            }
                        })),
                    )
                    .child(
                        self.icon_button(
                            "shelf-library",
                            "icons/book.svg",
                            "Library",
                            shelf == Shelf::Library,
                        )
                        .on_click(cx.listener(|this, _, window, cx| {
                            window.focus(&this.focus_handle, cx);
                            this.open_library(cx);
                        })),
                    )
                    .child(div().flex_1())
                    .child(
                        self.icon_button("shelf-close", "icons/x.svg", "Close   Esc", false)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.close_shelf(window, cx);
                            })),
                    ),
            )
            .child(body)
            .into_any_element()
    }

    fn find_body(&self, ui: &BoardUi, cx: &mut Context<Self>) -> AnyElement {
        let look = self.look;
        let empty = ui
            .needle
            .as_ref()
            .is_none_or(|field| field.read(cx).text().trim().is_empty());
        let count = ui.found.len();
        let rows: Vec<AnyElement> = ui
            .found
            .iter()
            .take(LISTED)
            .enumerate()
            .map(|(at, id)| {
                self.menu_row(
                    format!("found-{at}"),
                    Some("icons/type.svg"),
                    Self::find_on_board_words(ui, id),
                )
                .when(at == ui.found_at, |this| this.bg(rgba(look.selected)))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(ui) = this.board_mut() {
                        ui.found_at = at;
                    }

                    this.show_found();
                    cx.notify();
                }))
                .into_any_element()
            })
            .collect();

        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .gap(px(6.))
            .px(px(8.))
            .pb(px(8.))
            .children(
                ui.needle
                    .clone()
                    .map(|field| div().flex().flex_shrink_0().child(self.boxed(field))),
            )
            .child(
                self.dim(match count {
                    _ if empty => "Words in shapes, texts and names of frames".to_owned(),
                    0 => "Nothing found".to_owned(),
                    1 => "1 result".to_owned(),
                    count => format!("{} of {count}", ui.found_at + 1),
                })
                .text_size(px(11.))
                .px_1(),
            )
            .child(
                div()
                    .id("found-list")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .children(rows),
            )
            .into_any_element()
    }

    fn library_body(&self, ui: &BoardUi, cx: &mut Context<Self>) -> AnyElement {
        let look = self.look;
        let items = ui.stock.as_deref().unwrap_or_default();
        let picked = !ui.picked.is_empty();
        let tiles: Vec<AnyElement> = items
            .iter()
            .enumerate()
            .map(|(at, item)| {
                let elements = item.clone();

                rounded_px(div(), 8.)
                    .id(("stock", at))
                    .group("stock")
                    .relative()
                    .w(px(80.))
                    .h(px(80.))
                    .cursor_pointer()
                    .border_1()
                    .border_color(rgba(look.line2))
                    .hover(move |style| style.bg(rgba(look.fill2)))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        let middle = this.board().map(BoardUi::middle);

                        this.put_drawn(&Board::of(elements.clone()), middle, cx);
                        this.refit(window, cx);
                    }))
                    .child(self.miniature(ui, item, cx).size_full())
                    .child(
                        div()
                            .absolute()
                            .right(px(2.))
                            .top(px(2.))
                            .invisible()
                            .group_hover("stock", gpui::Styled::visible)
                            .child(
                                self.icon_button(
                                    format!("stock-drop-{at}"),
                                    "icons/x.svg",
                                    "Delete from the library",
                                    false,
                                )
                                .size(px(20.))
                                .bg(rgb(look.raise))
                                .on_click(cx.listener(
                                    move |this, _, window, cx| {
                                        cx.stop_propagation();
                                        this.ask(Confirm::DropStock(at), window, cx);
                                    },
                                )),
                            ),
                    )
                    .into_any_element()
            })
            .collect();
        let none = tiles.is_empty();

        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .gap(px(8.))
            .px(px(8.))
            .pb(px(8.))
            .child(
                div()
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .gap(px(4.))
                    .child(
                        self.dim("Library")
                            .flex_1()
                            .px_1()
                            .font_weight(FontWeight::MEDIUM),
                    )
                    .child(
                        self.icon_button(
                            "stock-add",
                            "icons/plus.svg",
                            "Add what is selected",
                            false,
                        )
                        .when(!picked, |this| this.opacity(0.4))
                        .on_click(cx.listener(|this, _, _, cx| {
                            if this.board().is_some_and(|ui| !ui.picked.is_empty()) {
                                this.keep_drawn(cx);
                            }
                        })),
                    )
                    .child(
                        self.icon_button("stock-open", "icons/folder.svg", "Open a library", false)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.open_stock_file(window, cx);
                            })),
                    )
                    .when(!none, |this| {
                        this.child(
                            self.icon_button("stock-save", "icons/save.svg", "Save to...", false)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let items = this
                                        .board()
                                        .and_then(|ui| ui.stock.clone())
                                        .unwrap_or_default();

                                    this.save_as(
                                        "library.excalidrawlib".to_owned(),
                                        move || Ok(stock::write(&items).into_bytes()),
                                        cx,
                                    );
                                })),
                        )
                        .child(
                            self.icon_button(
                                "stock-clear",
                                "icons/trash.svg",
                                "Delete everything in the library",
                                false,
                            )
                            .on_click(cx.listener(
                                |this, _, window, cx| {
                                    this.ask(Confirm::ClearStock, window, cx);
                                },
                            )),
                        )
                    }),
            )
            .when(none, |this| {
                this.child(
                    div()
                        .flex_1()
                        .flex()
                        .flex_col()
                        .items_center()
                        .justify_center()
                        .gap_2()
                        .p_4()
                        .child(
                            div()
                                .text_size(px(14.))
                                .text_color(rgb(look.ink2))
                                .child("No items added yet..."),
                        )
                        .child(
                            self.dim("Select an item on canvas to add it here.")
                                .text_center(),
                        ),
                )
            })
            .when(!none, |this| {
                this.child(
                    div()
                        .id("stock-list")
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scroll()
                        .child(div().flex().flex_wrap().gap(px(8.)).children(tiles)),
                )
            })
            .into_any_element()
    }
}
