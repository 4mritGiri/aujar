//! The menus of a right click in a document: over text, and over a table's cells.

use super::{
    Notebook,
    document::{Doc, Open},
    grid::{Cells, Way},
    handle::Side,
};
use aujar_vault::notes::blocks::{Block, Kind};
use gpui::{
    AnyElement, Context, Focusable, MouseDownEvent, Pixels, Point, SharedString, Window,
    prelude::*, px, rgb,
};

/// Where the right click was.
#[derive(Debug, Clone, Copy)]
pub(super) struct Clicked {
    pub(super) at: usize,
    /// The row and column in a table.
    pub(super) cell: Option<(usize, usize)>,
    pub(super) place: Point<Pixels>,
}

type Act = fn(&mut Notebook, &mut Window, &mut Context<Notebook>);
/// What is done to a table for these cells.
type Change = fn(&mut Block, &Cells);

impl Notebook {
    /// A right click on the block at `at`, or on a cell in it.
    pub(super) fn open_context(
        &mut self,
        at: usize,
        cell: Option<(usize, usize)>,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.stop_propagation();

        let Some(doc) = self.doc() else {
            return;
        };
        let Some(piece) = doc.pieces.get(at) else {
            return;
        };
        let picked = match cell {
            Some((row, column)) => doc
                .cells
                .as_ref()
                .is_some_and(|cells| cells.has(at, row, column)),
            None => doc
                .range()
                .is_some_and(|(first, last)| (first..=last).contains(&at)),
        };
        let area = match cell {
            Some((row, column)) => piece.cells.get(row).and_then(|row| row.get(column)),
            None => piece.kind.has_text().then_some(&piece.area),
        }
        .cloned();

        match area {
            // What is picked already is what the menu is for.
            _ if picked => {}
            Some(area) => {
                self.focus_area(&area, window, cx);
                area.update(cx, |area, cx| area.point_at(event.position, cx));
            }
            None => self.pick(at, at, window, cx),
        }

        if let Some(doc) = self.doc_mut() {
            doc.side = None;
            doc.open = Some(Open::Context);
            doc.clicked = Some(Clicked {
                at,
                cell,
                place: event.position,
            });
        }

        self.over.slash = None;
        cx.notify();
    }

    fn shut_context(&mut self) {
        if let Some(doc) = self.doc_mut() {
            doc.open = None;
            doc.side = None;
        }
    }

    /// A row that closes the menu and does `act`.
    fn context_row(
        &self,
        (label, icon): (&'static str, &'static str),
        key: &'static str,
        act: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        self.menu_row(
            SharedString::from(format!("context-{label}")),
            Some(icon),
            label,
        )
        .when(!key.is_empty(), |this| this.child(self.key(key)))
        .on_hover(cx.listener(|this, over: &bool, _, cx| {
            if *over {
                this.show_side(None, cx);
            }
        }))
        .on_click(cx.listener(move |this, _, window, cx| {
            cx.stop_propagation();
            this.shut_context();
            act(this, window, cx);
            cx.notify();
        }))
    }

    /// The menu, when one is open.
    pub(super) fn page_context(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let doc = self
            .doc()
            .filter(|doc| matches!(doc.open, Some(Open::Context | Open::Arrange)))?;
        let clicked = doc.clicked?;

        if doc.open == Some(Open::Arrange) {
            let rows = self.arrange_rows(clicked.at, cx);

            return Some(self.popup_at("arrange-menu", 220., rows, clicked.place, cx));
        }

        let rows = match clicked.cell {
            Some(cell) if !self.is_fixed() => self.cell_rows(doc, clicked.at, cell, cx),
            _ => self.text_rows(doc, clicked.at, cx),
        };

        (!rows.is_empty()).then(|| self.popup_at("context-menu", 240., rows, clicked.place, cx))
    }

    fn text_rows(&self, doc: &Doc, at: usize, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let blocks = doc.range().is_some();
        let area = doc.field().cloned();
        let words = !blocks
            && area
                .as_ref()
                .is_some_and(|area| area.read(cx).has_selection());
        let fixed = self.is_fixed();
        let mut rows: Vec<AnyElement> = Vec::new();

        if words || blocks {
            if !fixed {
                rows.push(
                    self.context_row(
                        ("Cut", "icons/scissors.svg"),
                        "Ctrl+X",
                        move |this, window, cx| {
                            if blocks {
                                this.cut_blocks(window, cx);
                            } else {
                                this.format(window, cx, |area, cx| area.cut(cx));
                            }
                        },
                        cx,
                    )
                    .into_any_element(),
                );
            }

            rows.push(
                self.context_row(
                    ("Copy", "icons/copy.svg"),
                    "Ctrl+C",
                    move |this, window, cx| {
                        if blocks {
                            this.copy_blocks(cx);
                        } else {
                            this.format(window, cx, |area, cx| area.copy(cx));
                        }
                    },
                    cx,
                )
                .into_any_element(),
            );
        }

        if !fixed && !blocks && area.is_some() {
            rows.push(
                self.context_row(
                    ("Paste", "icons/clipboard.svg"),
                    "Ctrl+V",
                    |this, window, cx| this.paste_here(false, window, cx),
                    cx,
                )
                .into_any_element(),
            );
            rows.push(
                self.context_row(
                    ("Paste as plain text", "icons/type.svg"),
                    "",
                    |this, window, cx| this.paste_here(true, window, cx),
                    cx,
                )
                .into_any_element(),
            );
        }

        rows.push(
            self.context_row(
                ("Select all", "icons/selection.svg"),
                "",
                |this, window, cx| {
                    let last = this.last_block();

                    this.pick(0, last, window, cx);
                },
                cx,
            )
            .into_any_element(),
        );

        if words || blocks {
            rows.push(self.menu_line());
            rows.push(
                self.context_row(
                    ("Comment", "icons/comment.svg"),
                    "",
                    move |this, window, cx| {
                        if blocks {
                            this.remark_on_blocks(window, cx);
                        } else {
                            this.remark_on_words(window, cx);
                        }
                    },
                    cx,
                )
                .into_any_element(),
            );
        }

        if fixed {
            return rows;
        }

        if words || blocks {
            rows.push(
                self.context_row(
                    ("Move to Gathered", "icons/inbox.svg"),
                    "",
                    |this, window, cx| this.gather_picked(window, cx),
                    cx,
                )
                .into_any_element(),
            );
        }

        let kind = doc.pieces.get(at).map(|piece| piece.kind.clone());

        rows.push(self.menu_line());
        rows.push(self.beside_row(
            ("Insert", "icons/plus.svg", Side::Add),
            doc.side,
            |this, cx| this.add_menu(at, doc.side, cx),
            cx,
        ));
        rows.push(self.menu_line());

        if let Some(kind) = kind.filter(Kind::has_text) {
            rows.push(self.beside_row(
                ("Turn into", "icons/type.svg", Side::Turn),
                doc.side,
                |this, cx| {
                    gpui::div()
                        .w(px(190.))
                        .flex()
                        .flex_col()
                        .children(this.turn_rows(&kind, cx))
                        .into_any_element()
                },
                cx,
            ));
        }

        if doc
            .pieces
            .get(at)
            .is_some_and(|piece| piece.kind.can_align())
        {
            rows.push(self.beside_row(
                ("Align", "icons/align-left.svg", Side::Align),
                doc.side,
                |this, cx| this.align_menu(at, cx),
                cx,
            ));
        }

        rows.push(self.arrange_beside(at, doc.side, cx));

        for (label, icon, up) in [
            ("Move block up", "icons/chevron-up.svg", true),
            ("Move block down", "icons/chevron-down.svg", false),
        ] {
            rows.push(
                self.context_row(
                    (label, icon),
                    "",
                    move |this, _, cx| this.move_blocks(up, cx),
                    cx,
                )
                .into_any_element(),
            );
        }

        rows
    }

    /// The cells the menu is for: those picked, or the one clicked.
    fn clicked_cells(&self) -> Option<Cells> {
        let doc = self.doc()?;
        let clicked = doc.clicked?;
        let (row, column) = clicked.cell?;

        Some(
            doc.cells
                .clone()
                .filter(|cells| cells.has(clicked.at, row, column))
                .unwrap_or(Cells {
                    at: clicked.at,
                    rows: row..row + 1,
                    columns: column..column + 1,
                    way: Way::Cells,
                }),
        )
    }

    fn cell_rows(
        &self,
        doc: &Doc,
        at: usize,
        (row, column): (usize, usize),
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let look = self.look;
        let Some(cells) = self.clicked_cells() else {
            return Vec::new();
        };
        let cut = doc.pieces.get(at).is_some_and(|piece| piece.shape.cut);
        let words = doc.cells.is_none()
            && doc
                .field()
                .is_some_and(|area| area.read(cx).has_selection());
        let mut rows = Vec::new();
        let (rows_picked, columns_picked) = (cells.rows.len() > 1, cells.columns.len() > 1);

        if words || doc.cells.is_some() {
            rows.push(
                self.context_row(
                    ("Copy", "icons/copy.svg"),
                    "Ctrl+C",
                    move |this, window, cx| {
                        if words {
                            this.format(window, cx, |area, cx| area.copy(cx));
                        } else {
                            this.copy_cells(cx);
                        }
                    },
                    cx,
                )
                .into_any_element(),
            );
        }

        if doc.cells.is_none() {
            rows.push(
                self.context_row(
                    ("Paste", "icons/clipboard.svg"),
                    "Ctrl+V",
                    |this, window, cx| this.paste_here(false, window, cx),
                    cx,
                )
                .into_any_element(),
            );
        }

        if words {
            rows.push(
                self.context_row(
                    ("Comment", "icons/comment.svg"),
                    "",
                    |this, window, cx| this.remark_on_words(window, cx),
                    cx,
                )
                .into_any_element(),
            );
        }

        rows.push(self.menu_line());

        let (above, below) = (cells.rows.start, cells.rows.end);
        let (left, right) = (cells.columns.start, cells.columns.end);
        let adds: [(&'static str, &'static str, bool, usize); 4] = [
            ("Insert row above", "icons/row-above.svg", true, above),
            ("Insert row below", "icons/row-below.svg", true, below),
            ("Insert column left", "icons/column-left.svg", false, left),
            (
                "Insert column right",
                "icons/column-right.svg",
                false,
                right,
            ),
        ];

        for (label, icon, is_row, to) in adds {
            rows.push(
                self.context_row(
                    (label, icon),
                    "",
                    move |this, window, cx| {
                        if is_row {
                            this.add_table_row(at, to, window, cx);
                            this.go_to_cell((at, to, column), window, cx);
                        } else {
                            this.add_table_column(at, to, window, cx);
                            this.go_to_cell((at, row, to), window, cx);
                        }
                    },
                    cx,
                )
                .into_any_element(),
            );
        }

        rows.push(self.menu_line());
        rows.push(
            self.menu_row("context-wrap", Some("icons/wrap.svg"), "Wrap lines")
                .child(self.knob(!cut))
                .on_click(cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    this.table(at, window, cx, |table| table.shape.cut = !table.shape.cut);
                    this.back_to_cell(at, (row, column), window, cx);

                    // It stays open, to see what it did.
                    if let Some(doc) = this.doc_mut() {
                        doc.open = Some(Open::Context);
                    }

                    cx.notify();
                }))
                .into_any_element(),
        );
        rows.push(self.menu_line());

        let acts: [(&'static str, &'static str, bool, Change); 3] = [
            (
                "Clear contents",
                "icons/minus.svg",
                false,
                |table, cells| table.clear_cells(cells.rows.clone(), cells.columns.clone()),
            ),
            (
                if rows_picked {
                    "Delete rows"
                } else {
                    "Delete row"
                },
                "icons/trash.svg",
                true,
                |table, cells| table.remove_rows(cells.rows.clone()),
            ),
            (
                if columns_picked {
                    "Delete columns"
                } else {
                    "Delete column"
                },
                "icons/trash.svg",
                true,
                |table, cells| table.remove_columns(cells.columns.clone()),
            ),
        ];

        for (index, (label, icon, red, act)) in acts.into_iter().enumerate() {
            let cells = cells.clone();

            if index == 1 {
                rows.push(self.menu_line());
            }

            rows.push(
                self.menu_row_colored(
                    SharedString::from(format!("context-{label}")),
                    (icon, if red { look.bad } else { look.ink2 }),
                    label,
                )
                .when(red, |this| this.text_color(rgb(look.bad)))
                .on_click(cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    this.shut_context();
                    this.table(cells.at, window, cx, |table| act(table, &cells));

                    let first = (cells.rows.start, cells.columns.start);

                    this.back_to_cell(cells.at, first, window, cx);
                    cx.notify();
                }))
                .into_any_element(),
            );
        }

        rows.push(
            self.menu_row_colored(
                "context-drop-table",
                ("icons/trash.svg", look.bad),
                "Delete table",
            )
            .text_color(rgb(look.bad))
            .on_click(cx.listener(move |this, _, window, cx| {
                cx.stop_propagation();
                this.shut_context();
                this.pick(at, at, window, cx);
                this.drop_blocks(window, cx);
                this.say("Deleted. Ctrl+Z brings it back");
                cx.notify();
            }))
            .into_any_element(),
        );
        rows
    }

    /// The table was made anew: the keys go to the cell that is there now, or Ctrl+Z would do
    /// nothing.
    fn back_to_cell(
        &mut self,
        at: usize,
        (row, column): (usize, usize),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let size = self
            .doc()
            .and_then(|doc| doc.pieces.get(at))
            .map(|piece| (piece.cells.len(), piece.cells.first().map_or(0, Vec::len)));

        match size {
            Some((rows, columns)) if rows > 0 && columns > 0 => {
                self.go_to_cell((at, row.min(rows - 1), column.min(columns - 1)), window, cx);
            }
            _ => self.enter(at.min(self.last_block()), false, None, window, cx),
        }
    }

    /// The menu of a right click in a note that is one long text.
    pub(super) fn open_text_context(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(area) = self.form.as_ref().map(|form| form.area().clone()) else {
            return;
        };

        cx.stop_propagation();
        window.focus(&area.focus_handle(cx), cx);
        area.update(cx, |area, cx| area.point_at(event.position, cx));
        self.pop = Some(super::cards::Popup::Text(event.position));
        cx.notify();
    }

    pub(super) fn text_context_menu(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let Some(super::cards::Popup::Text(place)) = self.pop else {
            return None;
        };
        let area = self.form.as_ref()?.area();
        let words = area.read(cx).has_selection();
        let free = area.read(cx).is_editable();
        let acts: [(&'static str, &'static str, &'static str, bool, Act); 5] = [
            (
                "Cut",
                "icons/scissors.svg",
                "Ctrl+X",
                words && free,
                |this, window, cx| {
                    this.format(window, cx, |area, cx| area.cut(cx));
                },
            ),
            (
                "Copy",
                "icons/copy.svg",
                "Ctrl+C",
                words,
                |this, window, cx| {
                    this.format(window, cx, |area, cx| area.copy(cx));
                },
            ),
            (
                "Paste",
                "icons/clipboard.svg",
                "Ctrl+V",
                free,
                |this, window, cx| {
                    if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                        this.format(window, cx, |area, cx| area.insert(&text, cx));
                    }
                },
            ),
            (
                "Select all",
                "icons/selection.svg",
                "Ctrl+A",
                true,
                |this, window, cx| {
                    this.format(window, cx, |area, cx| area.select_all(cx));
                },
            ),
            (
                "Comment",
                "icons/comment.svg",
                "",
                words,
                |this, window, cx| {
                    this.remark_on_words(window, cx);
                },
            ),
        ];
        let rows: Vec<AnyElement> = acts
            .into_iter()
            .filter(|(_, _, _, can, _)| *can)
            .map(|(label, icon, key, _, act)| {
                self.menu_row(
                    SharedString::from(format!("text-{label}")),
                    Some(icon),
                    label,
                )
                .when(!key.is_empty(), |this| this.child(self.key(key)))
                .on_click(cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    this.pop = None;
                    act(this, window, cx);
                    cx.notify();
                }))
                .into_any_element()
            })
            .collect();

        Some(self.popup_at("text-menu", 210., rows, place, cx))
    }
}
