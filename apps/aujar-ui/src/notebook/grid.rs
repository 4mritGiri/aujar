//! Tables in a document: bars over the columns and beside the rows to pick them, the toolbar
//! over what is picked, and what it does.

use super::{
    Grab, Notebook,
    database::Ghost,
    document::{Doc, Open, Piece},
};
use crate::theme::rounded_px;
use aujar_vault::notes::{
    blocks::{self, Block},
    shape::{self, Align},
};
use gpui::{
    AnyElement, Bounds, ClipboardItem, Context, CursorStyle, Focusable, FontWeight, KeyDownEvent,
    MouseButton, MouseDownEvent, MouseMoveEvent, Pixels, SharedString, Window, anchored, canvas,
    deferred, div, point, prelude::*, px, rgb, rgba,
};
use std::ops::Range;

/// The least a table's column takes while they share the room.
const COLUMN: f32 = 110.;
/// The bars over the columns and beside the rows.
const BAR: f32 = 13.;
/// How far from a border the mouse still is on it.
const NEAR: f32 = 9.;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Way {
    Columns,
    Rows,
    Cells,
}

/// Cells of the table at `at` that are picked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Cells {
    pub(super) at: usize,
    pub(super) rows: Range<usize>,
    pub(super) columns: Range<usize>,
    pub(super) way: Way,
}

impl Cells {
    pub(super) fn has(&self, at: usize, row: usize, column: usize) -> bool {
        self.at == at && self.rows.contains(&row) && self.columns.contains(&column)
    }
}

/// A row or a column carried with the mouse.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Line {
    at: usize,
    column: bool,
    index: usize,
}

/// Both ends of `a` and `b`, whichever comes first.
fn span(a: usize, b: usize) -> Range<usize> {
    a.min(b)..a.max(b) + 1
}

impl Notebook {
    // ---- What is done to a table -----------------------------------------------------------

    /// Change the table at `at`, through its block. Without cells it goes.
    pub(super) fn table(
        &mut self,
        at: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
        change: impl FnOnce(&mut Block),
    ) {
        let Some(mut block) = self
            .doc()
            .and_then(|doc| doc.blocks(cx).into_iter().nth(at))
            .filter(|block| !block.rows.is_empty())
        else {
            return;
        };

        change(&mut block);

        if block.columns() == 0 {
            self.put_blocks(at..at + 1, &[], window, cx);
            self.enter(at.min(self.last_block()), false, None, window, cx);
        } else {
            self.put_blocks(at..at + 1, &[block], window, cx);
        }

        if let Some(doc) = self.doc_mut() {
            doc.cells = None;
            doc.doomed = false;
        }

        self.doc_changed(None, cx);
        cx.notify();
    }

    pub(super) fn go_to_cell(
        &mut self,
        (at, row, column): (usize, usize, usize),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(area) = self
            .doc()
            .and_then(|doc| doc.pieces.get(at)?.cells.get(row)?.get(column))
            .cloned()
        {
            self.focus_area(&area, window, cx);
        }
    }

    pub(super) fn add_table_row(
        &mut self,
        at: usize,
        row: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.table(at, window, cx, |table| table.insert_row(row));
        self.go_to_cell((at, row, 0), window, cx);
    }

    pub(super) fn add_table_column(
        &mut self,
        at: usize,
        column: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.table(at, window, cx, |table| table.insert_column(column));
        self.go_to_cell((at, 0, column), window, cx);
    }

    fn move_line(&mut self, line: Line, to: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.table(line.at, window, cx, |table| {
            if line.column {
                table.move_column(line.index, to);
            } else {
                table.move_row(line.index, to);
            }
        });
        self.pick_line(Line { index: to, ..line }, false, window, cx);
    }

    /// Pick a row or a column, with `more` also those from the ones picked to it.
    fn pick_line(&mut self, line: Line, more: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(table) = self
            .doc()
            .and_then(|doc| doc.pieces.get(line.at))
            .map(Piece::bare)
        else {
            return;
        };
        let way = if line.column { Way::Columns } else { Way::Rows };
        let had = self
            .doc()
            .and_then(|doc| doc.cells.clone())
            .filter(|cells| more && cells.at == line.at && cells.way == way);
        let lines = had.map_or(line.index..line.index + 1, |cells| {
            let had = if line.column {
                cells.columns
            } else {
                cells.rows
            };

            had.start.min(line.index)..had.end.max(line.index + 1)
        });
        let (rows, columns) = if line.column {
            (0..table.rows.len(), lines)
        } else {
            (lines, 0..table.columns())
        };

        self.pick_cells(
            Cells {
                at: line.at,
                rows,
                columns,
                way,
            },
            window,
            cx,
        );
    }

    fn pick_cells(&mut self, cells: Cells, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(doc) = self.doc_mut() {
            doc.picked = None;
            doc.open = None;
            doc.doomed = false;
            doc.cells = Some(cells);
        }

        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    fn picked_cells(&self) -> Option<Cells> {
        self.doc()?.cells.clone()
    }

    /// Change what is picked, which stays picked.
    fn change_cells(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        change: impl FnOnce(&mut Block, &Cells),
    ) {
        if let Some(cells) = self.picked_cells() {
            self.table(cells.at, window, cx, |table| change(table, &cells));
            self.pick_cells(cells, window, cx);
        }
    }

    fn mark_cells(
        &mut self,
        (open, close): (&'static str, &'static str),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.change_cells(window, cx, |table, cells| {
            let mut words: Vec<&mut String> = table.rows[cells.rows.clone()]
                .iter_mut()
                .flat_map(|row| &mut row[cells.columns.clone()])
                .collect();

            shape::mark_cells(&mut words, open, close);
        });
    }

    fn plain_cells(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.change_cells(window, cx, |table, cells| {
            for row in &mut table.rows[cells.rows.clone()] {
                for cell in &mut row[cells.columns.clone()] {
                    *cell = crate::text_area::without_marks(cell);
                }
            }
        });
    }

    fn empty_cells(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.change_cells(window, cx, |table, cells| {
            table.clear_cells(cells.rows.clone(), cells.columns.clone());
        });
    }

    /// Put what the cells picked come to under them, or right of a row of them. In a cell alone
    /// it is of those above.
    fn sum_cells(&mut self, what: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(cells) = self.picked_cells() else {
            return;
        };
        let mut put = None;

        self.table(cells.at, window, cx, |table| {
            put = put_sum(table, &cells, what)
        });

        match put {
            Some((row, column)) => self.go_to_cell((cells.at, row, column), window, cx),
            None => {
                self.pick_cells(cells, window, cx);
                self.fail("Pick the numbers, or an empty cell under them");
            }
        }

        // The answer is seen, not what makes it.
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    fn merge_cells(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.change_cells(window, cx, |table, cells| {
            if is_one(table, cells) {
                table.split(&cells.rows, &cells.columns);
            } else {
                table.merge(cells.rows.clone(), cells.columns.clone());
            }
        });
    }

    /// Delete the rows or columns picked; of single cells the words. Ctrl+Z brings them back.
    fn drop_cells(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(cells) = self.picked_cells() else {
            return;
        };

        match cells.way {
            Way::Cells => self.empty_cells(window, cx),
            Way::Rows => {
                self.table(cells.at, window, cx, |table| table.remove_rows(cells.rows));
            }
            Way::Columns => {
                self.table(cells.at, window, cx, |table| {
                    table.remove_columns(cells.columns);
                });
            }
        }
    }

    pub(super) fn copy_cells(&mut self, cx: &mut Context<Self>) {
        let Some(cells) = self.picked_cells() else {
            return;
        };
        let Some(block) = self
            .doc()
            .and_then(|doc| doc.blocks(cx).into_iter().nth(cells.at))
        else {
            return;
        };
        let rows: Vec<Vec<String>> = block.rows[cells.rows]
            .iter()
            .map(|row| row[cells.columns.clone()].to_vec())
            .collect();
        let text = match rows.as_slice() {
            [row] if row.len() == 1 => row[0].clone(),
            _ => blocks::write(&[Block {
                rows,
                ..Block::table(1, 0)
            }]),
        };

        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.say("Copied");
    }

    /// Keys while cells are picked: `true` when it was one of theirs.
    pub(super) fn cells_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(cells) = self
            .picked_cells()
            .filter(|_| self.focus_handle.is_focused(window))
        else {
            return false;
        };
        let modifiers = &event.keystroke.modifiers;
        let command = modifiers.control || modifiers.platform;

        match event.keystroke.key.as_str() {
            // The menu of the toolbar first.
            "escape" if self.doc().is_some_and(|doc| doc.open.is_some()) => return false,
            "escape" => {
                if let Some(doc) = self.doc_mut() {
                    doc.cells = None;
                }
            }
            "backspace" | "delete" => self.empty_cells(window, cx),
            "c" if command => self.copy_cells(cx),
            "x" if command && modifiers.shift => self.mark_cells(("~~", "~~"), window, cx),
            "x" if command => {
                self.copy_cells(cx);
                self.empty_cells(window, cx);
            }
            "z" | "y" if command => {
                let again = modifiers.shift || event.keystroke.key == "y";

                self.doc_step(again, window, cx);
            }
            "b" if command => self.mark_cells(("**", "**"), window, cx),
            "i" if command => self.mark_cells(("*", "*"), window, cx),
            "u" if command => self.mark_cells(("<u>", "</u>"), window, cx),
            "e" if command => self.mark_cells(("`", "`"), window, cx),
            "a" if command => {
                if let Some(table) = self
                    .doc()
                    .and_then(|doc| doc.pieces.get(cells.at))
                    .map(Piece::bare)
                {
                    let all = Cells {
                        rows: 0..table.rows.len(),
                        columns: 0..table.columns(),
                        way: Way::Cells,
                        ..cells
                    };

                    self.pick_cells(all, window, cx);
                }
            }
            "enter" | "tab" | "up" | "down" | "left" | "right" => {
                self.go_to_cell(
                    (cells.at, cells.rows.start, cells.columns.start),
                    window,
                    cx,
                );
            }
            _ => return false,
        }

        cx.notify();
        true
    }

    /// The border right of a column was moved: give every column a width of its own.
    pub(super) fn size_column(&mut self, at: usize, column: usize, width: f32) {
        let Some(doc) = self.doc_mut() else {
            return;
        };
        let laid = doc.laid.borrow();
        let Some(piece) = doc.pieces.get_mut(at) else {
            return;
        };
        let count = piece.cells.first().map_or(0, Vec::len);

        if piece.shape.widths.len() != count {
            piece.shape.widths = (0..count)
                .map(|column| {
                    laid.get(&(at, true, column))
                        .map_or(COLUMN, |bounds| f32::from(bounds.size.width))
                })
                .map(whole)
                .collect();
        }

        if let Some(own) = piece.shape.widths.get_mut(column) {
            *own = whole(width);
        }
    }

    // ---- Drawing ---------------------------------------------------------------------------

    /// Keeps where it is drawn, for the toolbar and for the mouse.
    pub(super) fn lay(doc: &Doc, key: (usize, bool, usize)) -> AnyElement {
        let laid = doc.laid.clone();

        canvas(
            move |bounds, _, _| {
                laid.borrow_mut().insert(key, bounds);
            },
            |_, (), _, _| (),
        )
        .absolute()
        .inset_0()
        .into_any_element()
    }

    /// The `+` on the border before a row or a column.
    fn plus(&self, line: Line, after: bool, cx: &mut Context<Self>) -> AnyElement {
        let look = self.look;
        let Line { at, column, index } = line;
        let to = index + usize::from(after);
        let group = SharedString::from(format!("plus-{at}-{column}-{to}"));
        let tip = if column {
            "Insert column"
        } else {
            "Insert row"
        };
        let zone = div()
            .id(group.clone())
            .group(group.clone())
            .absolute()
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .tooltip(look.tip(tip))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(move |this, _, window, cx| {
                cx.stop_propagation();

                if column {
                    this.add_table_column(at, to, window, cx);
                } else {
                    this.add_table_row(at, to, window, cx);
                }
            }))
            .child(
                div()
                    .size(px(16.))
                    .flex_shrink_0()
                    .rounded_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .invisible()
                    .group_hover(group, |style| style.visible())
                    .bg(rgb(look.accent))
                    .child(self.icon("icons/plus.svg", 11., look.on_accent)),
            );

        match (column, after) {
            (true, false) => zone.left(px(-NEAR)).top_0().bottom_0().w(px(NEAR * 2.)),
            (true, true) => zone.right(px(-NEAR)).top_0().bottom_0().w(px(NEAR * 2.)),
            (false, false) => zone.top(px(-NEAR)).left_0().right_0().h(px(NEAR * 2.)),
            (false, true) => zone.bottom(px(-NEAR)).left_0().right_0().h(px(NEAR * 2.)),
        }
        .into_any_element()
    }

    /// The bar over a column or beside a row.
    fn line_bar(
        &self,
        line: Line,
        (count, doc): (usize, &Doc),
        (group, live): (&SharedString, bool),
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let look = self.look;
        let Line { at, column, index } = line;
        let on = doc.cells.as_ref().is_some_and(|cells| {
            cells.at == at
                && match cells.way {
                    Way::Columns => column && cells.columns.contains(&index),
                    Way::Rows => !column && cells.rows.contains(&index),
                    Way::Cells => false,
                }
        });
        let ink = if on && doc.doomed {
            look.bad
        } else {
            look.accent
        };
        let own = SharedString::from(format!("bar-{at}-{column}-{index}"));
        let grip = div()
            .flex()
            .when(!column, gpui::Styled::flex_col)
            .gap(px(2.))
            .when(!on, |this| {
                this.invisible()
                    .group_hover(own.clone(), |style| style.visible())
            })
            .children((0..3).map(|_| div().size(px(2.5)).rounded_full().bg(rgb(look.on_accent))));
        let bar = div()
            .id(own.clone())
            .group(own.clone())
            .absolute()
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .child(
                div()
                    .absolute()
                    .map(|this| {
                        if column {
                            this.left(px(1.)).right(px(1.)).top(px(3.)).bottom(px(3.))
                        } else {
                            this.top(px(1.)).bottom(px(1.)).left(px(3.)).right(px(3.))
                        }
                    })
                    .when(!live, |this| {
                        this.invisible()
                            .group_hover(group.clone(), |style| style.visible())
                    })
                    .child(
                        rounded_px(div(), 3.)
                            .size_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .bg(if on { rgb(ink) } else { rgba(look.line2) })
                            .group_hover(own, move |style| style.bg(rgb(ink)))
                            .child(grip),
                    ),
            )
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(
                cx.listener(move |this, event: &gpui::ClickEvent, window, cx| {
                    this.pick_line(line, event.modifiers().shift, window, cx);
                }),
            )
            .on_drag(line, move |_, offset, _, cx| {
                let name = if column { "Column" } else { "Row" };
                let ghost = Ghost(
                    format!("{name} {}", index + 1).into(),
                    look.raise,
                    look.ink,
                    offset,
                );

                cx.new(|_| ghost)
            })
            .drag_over::<Line>(move |style, other, _, _| {
                if (other.at, other.column) == (at, column) {
                    style.bg(rgb(look.accent))
                } else {
                    style
                }
            })
            .on_drop(cx.listener(move |this, other: &Line, window, cx| {
                if (other.at, other.column) == (at, column) && other.index != index {
                    this.move_line(*other, index, window, cx);
                }
            }));
        let bar = if column {
            bar.left_0().right_0().top_0().bottom_0()
        } else {
            bar.top_0().bottom_0().left_0().right_0()
        };

        div()
            .relative()
            .child(Self::lay(doc, (at, column, index)))
            .child(bar)
            .child(self.plus(line, false, cx))
            .when(index + 1 == count, |this| {
                this.child(self.plus(line, true, cx))
            })
    }

    /// The border right of a column, to drag it.
    fn sizer(
        &self,
        (at, column): (usize, usize),
        after: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let look = self.look;

        div()
            .id(SharedString::from(format!("sizer-{after}")))
            .absolute()
            .top_0()
            .bottom_0()
            .w(px(6.))
            .map(|this| {
                if after {
                    this.right(px(-1.))
                } else {
                    this.left(px(-3.))
                }
            })
            .cursor(CursorStyle::ResizeColumn)
            .flex()
            .justify_center()
            .group("sizer")
            .child(
                div()
                    .w(px(2.))
                    .h_full()
                    .invisible()
                    .group_hover("sizer", |style| style.visible())
                    .bg(rgb(look.accent)),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();

                    let width = this.doc().and_then(|doc| {
                        doc.laid
                            .borrow()
                            .get(&(at, true, column))
                            .map(|bounds| f32::from(bounds.size.width))
                    });

                    // Twice: as wide as the others again.
                    if event.click_count == 2 {
                        this.even_columns(at, cx);
                    } else if let Some(width) = width {
                        if let Some(doc) = this.doc_mut() {
                            doc.cell_from = None;
                        }

                        this.grab = Some(Grab::Line {
                            at,
                            column,
                            from: event.position.x,
                            width,
                        });
                    }
                }),
            )
            .into_any_element()
    }

    pub(super) fn even_columns(&mut self, at: usize, cx: &mut Context<Self>) {
        if let Some(piece) = self.doc_mut().and_then(|doc| doc.pieces.get_mut(at)) {
            piece.shape.widths.clear();
        }

        self.doc_changed(None, cx);
        cx.notify();
    }

    pub(super) fn table_block(
        &self,
        at: usize,
        (piece, group): (&Piece, &SharedString),
        doc: &Doc,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let look = self.look;
        let fixed = self.is_fixed();
        let table = piece.bare();
        let (count, columns) = (table.rows.len(), table.columns());
        let widths = &piece.shape.widths;
        let current = piece.cells.iter().enumerate().find_map(|(row, cells)| {
            cells
                .iter()
                .position(|cell| cell.focus_handle(cx).is_focused(window))
                .map(|column| (row, column))
        });
        let live =
            !fixed && (current.is_some() || doc.cells.as_ref().is_some_and(|cells| cells.at == at));
        // As wide as the columns it covers.
        let wide = |div: gpui::Div, from: usize, count: usize| {
            if widths.is_empty() {
                let mut div = div.flex_1().min_w(px(COLUMN * count as f32));

                div.style().flex_grow = Some(count as f32);
                div
            } else {
                let width: u32 = widths[from..from + count]
                    .iter()
                    .map(|width| u32::from(*width))
                    .sum();

                div.flex_shrink_0().w(px(width as f32))
            }
        };
        let picked = doc.cells.as_ref();
        let ink = if doc.doomed { look.bad } else { look.accent };
        let rows: Vec<AnyElement> = piece
            .cells
            .iter()
            .enumerate()
            .map(|(row, cells)| {
                let line = Line {
                    at,
                    column: false,
                    index: row,
                };
                let shown: Vec<AnyElement> = cells
                    .iter()
                    .enumerate()
                    .filter_map(|(column, cell)| {
                        let area = table.merged_at(row, column);

                        // Covered by the one left of it.
                        if area.is_some_and(|area| area.column != column) {
                            return None;
                        }

                        let first = area.is_none_or(|area| area.row == row);
                        let last = area.is_none_or(|area| area.row + area.rows == row + 1);
                        let across = area.map_or(1, |area| area.columns);
                        // A click under merged words goes to them.
                        let words = area.map_or(cell, |area| &piece.cells[area.row][area.column]);
                        let words = words.clone();
                        let header = (row == 0 && !table.shape.no_header)
                            || (column == 0 && table.shape.side);
                        let on = picked.is_some_and(|cells| cells.has(at, row, column));
                        let align = table.shape.aligns.get(column).copied().unwrap_or_default();

                        Some(
                            wide(div(), column, across)
                                .id(SharedString::from(format!("cell-{at}-{row}-{column}")))
                                .relative()
                                .flex()
                                .map(|this| match align {
                                    Align::Center => this.justify_center(),
                                    Align::Right => this.justify_end(),
                                    _ => this,
                                })
                                .px(px(10.))
                                .py(px(6.))
                                .cursor_text()
                                .border_color(rgba(look.line2))
                                .border_r_1()
                                .when(last, gpui::Styled::border_b_1)
                                .when(row == 0, gpui::Styled::border_t_1)
                                .when(column == 0, gpui::Styled::border_l_1)
                                .when(header, |this| this.bg(rgba(look.fill2)))
                                .when(current == Some((row, column)), |this| {
                                    this.bg(rgba(look.selected))
                                })
                                .when(on, |this| this.bg(rgba((ink << 8) | 0x30)))
                                .when(first, |this| {
                                    this.child(
                                        div()
                                            .min_w_0()
                                            .when(table.shape.cut, |this| this.overflow_hidden())
                                            .when(
                                                !matches!(align, Align::Center | Align::Right),
                                                gpui::Styled::flex_1,
                                            )
                                            .child(cell.clone()),
                                    )
                                })
                                .when(!first, |this| this.min_h(px(33.)))
                                .when(!fixed, |this| {
                                    this.when(column > 0, |this| {
                                        this.child(self.sizer((at, column - 1), false, cx))
                                    })
                                    .when(column + across == columns, |this| {
                                        this.child(self.sizer((at, columns - 1), true, cx))
                                    })
                                })
                                .capture_any_mouse_down(cx.listener(
                                    move |this, event: &MouseDownEvent, _, _| {
                                        if let Some(doc) = this.doc_mut() {
                                            doc.cell_from = (event.button == MouseButton::Left)
                                                .then_some((at, row, column));
                                        }
                                    },
                                ))
                                .on_mouse_down(
                                    MouseButton::Right,
                                    cx.listener(move |this, event, window, cx| {
                                        let cell = Some((row, column));

                                        this.open_context(at, cell, event, window, cx);
                                    }),
                                )
                                .on_mouse_move(cx.listener(
                                    move |this, event: &MouseMoveEvent, window, cx| {
                                        this.cells_to((at, row, column), event, window, cx);
                                    },
                                ))
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    if this.doc().is_some_and(|doc| doc.cells.is_none()) {
                                        this.focus_area(&words, window, cx);
                                    }
                                }))
                                .into_any_element(),
                        )
                    })
                    .collect();

                div()
                    .flex()
                    .when(!fixed, |this| {
                        this.child(
                            self.line_bar(line, (count, doc), (group, live), cx)
                                .w(px(BAR))
                                .flex_shrink_0(),
                        )
                    })
                    .children(shown)
                    .into_any_element()
            })
            .collect();
        let bars = (!fixed).then(|| {
            div()
                .flex()
                .h(px(BAR))
                .child(div().w(px(BAR)).flex_shrink_0())
                .children((0..columns).map(|index| {
                    let line = Line {
                        at,
                        column: true,
                        index,
                    };

                    wide(
                        self.line_bar(line, (columns, doc), (group, live), cx)
                            .h(px(BAR)),
                        index,
                        1,
                    )
                }))
        });
        let caption = piece.area.read(cx).text();
        let captioned = !caption.is_empty() || piece.area.focus_handle(cx).is_focused(window);

        div()
            .w_full()
            .child(
                div()
                    .id(SharedString::from(format!("table-{at}")))
                    .overflow_x_scroll()
                    .when(!fixed, |this| this.ml(px(-BAR)).pr(px(NEAR)).pb(px(NEAR)))
                    .child(
                        div()
                            .min_w(px(if widths.is_empty() {
                                columns as f32 * COLUMN + BAR
                            } else {
                                0.
                            }))
                            .children(bars)
                            .children(rows),
                    ),
            )
            .when(captioned, |this| {
                this.child(
                    div()
                        .w_full()
                        .flex()
                        .justify_center()
                        .pt(px(4.))
                        .child(div().w_full().max_w(px(480.)).child(piece.area.clone())),
                )
            })
            .into_any_element()
    }

    /// The mouse went over a cell with its button down, from another one: pick all between.
    fn cells_to(
        &mut self,
        (at, row, column): (usize, usize, usize),
        event: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if event.pressed_button != Some(MouseButton::Left)
            || cx.has_active_drag()
            || self.grab.is_some()
            || self.is_fixed()
        {
            return;
        }

        let Some(doc) = self.doc() else {
            return;
        };
        let Some((_, r, c)) = doc.cell_from.filter(|from| from.0 == at) else {
            return;
        };

        if (r, c) == (row, column) && doc.cells.is_none() {
            return;
        }

        let Some(table) = doc.pieces.get(at).map(Piece::bare) else {
            return;
        };
        let (rows, columns) = table.around(span(r, row), span(c, column));
        let cells = Cells {
            at,
            rows,
            columns,
            way: Way::Cells,
        };

        if doc.cells.as_ref() != Some(&cells) {
            self.pick_cells(cells, window, cx);
        }
    }

    /// The toolbar over the cells picked.
    pub(super) fn cells_bar(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let look = self.look;
        let doc = self.doc()?;
        let cells = doc.cells.as_ref()?;
        let table = doc.pieces.get(cells.at)?.bare();
        let here = {
            let laid = doc.laid.borrow();
            let column = laid.get(&(cells.at, true, cells.columns.start))?;
            let row = laid.get(&(cells.at, false, cells.rows.start))?;
            let top = if cells.rows.start == 0 {
                column.top()
            } else {
                row.top()
            };

            point(column.left(), top)
        };

        if !self.is_near_page(here) {
            return None;
        }

        let hint = |text: &'static str| look.tip(text);
        let mark = |id: &'static str,
                    label: gpui::Div,
                    tip: &'static str,
                    marks: (&'static str, &'static str),
                    cx: &mut Context<Self>| {
            self.chip(id, false, label)
                .tooltip(hint(tip))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.mark_cells(marks, window, cx);
                }))
        };
        let one = is_one(&table, cells);
        let single = !one && cells.rows.len() * cells.columns.len() < 2;
        let menu = |id: &'static str, label: &'static str, open: Open, cx: &mut Context<Self>| {
            let on = doc.open == Some(open);

            self.chip(id, on, label)
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(doc) = this.doc_mut() {
                        doc.open = (!on).then_some(open);
                    }

                    cx.notify();
                }))
        };
        let words = (doc.open == Some(Open::CellWords)).then(|| {
            let rows = vec![
                self.menu_row("cells-plain", Some("icons/type.svg"), "Plain text")
                    .on_click(cx.listener(|this, _, window, cx| this.plain_cells(window, cx)))
                    .into_any_element(),
                self.menu_row("cells-marker", Some("icons/highlighter.svg"), "Highlight")
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.mark_cells(("==", "=="), window, cx);
                    }))
                    .into_any_element(),
                self.menu_row("cells-empty", Some("icons/eraser.svg"), "Empty the cells")
                    .on_click(cx.listener(|this, _, window, cx| this.empty_cells(window, cx)))
                    .into_any_element(),
            ];

            self.popup("cell-words", 170., rows, cx)
        });
        let aligns = (doc.open == Some(Open::CellAlign)).then(|| {
            let now = table
                .shape
                .aligns
                .get(cells.columns.start)
                .copied()
                .unwrap_or_default();
            let rows = [
                ("Left", "icons/align-left.svg", Align::Auto),
                ("Center", "icons/align-center.svg", Align::Center),
                ("Right", "icons/align-right.svg", Align::Right),
            ]
            .map(|(label, icon, align)| {
                self.menu_row(label, Some(icon), label)
                    .when(now == align, |this| this.bg(rgba(look.selected)))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.change_cells(window, cx, |table, cells| {
                            table.align_columns(cells.columns.clone(), align);
                        });
                    }))
                    .into_any_element()
            });

            self.popup("cell-align", 150., rows, cx)
        });
        let sums = (doc.open == Some(Open::CellSum)).then(|| {
            let rows = [
                ("Sum", "sum"),
                ("Average", "average"),
                ("Smallest", "min"),
                ("Largest", "max"),
                ("Count", "count"),
            ]
            .map(|(label, what)| {
                self.menu_row(label, None, label)
                    .child(
                        self.dim(format!("={what}"))
                            .font_family(crate::theme::MONO)
                            .text_size(px(11.)),
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.sum_cells(what, window, cx);
                    }))
                    .into_any_element()
            });

            self.popup("cell-sum", 170., rows, cx)
        });
        let (drop, tip) = match cells.way {
            Way::Columns => ("cells-drop-columns", "Delete columns"),
            Way::Rows => ("cells-drop-rows", "Delete rows"),
            Way::Cells => ("cells-drop-words", "Empty the cells   Delete"),
        };
        let bar = self
            .raised(10.)
            .occlude()
            .flex()
            .items_center()
            .gap(px(1.))
            .p(px(4.))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .when(!single, |this| {
                this.child(
                    self.icon_button(
                        "cells-merge",
                        "icons/merge.svg",
                        if one { "Split cells" } else { "Merge cells" },
                        one,
                    )
                    .on_click(cx.listener(|this, _, window, cx| this.merge_cells(window, cx))),
                )
                .child(self.separator())
            })
            .child(
                div()
                    .child(menu("cells-words", "T \u{25be}", Open::CellWords, cx))
                    .children(words),
            )
            .child(
                div()
                    .child(menu(
                        "cells-align",
                        "\u{2261} \u{25be}",
                        Open::CellAlign,
                        cx,
                    ))
                    .children(aligns),
            )
            .child(
                div()
                    .child(menu("cells-sum", "\u{3a3} \u{25be}", Open::CellSum, cx))
                    .children(sums),
            )
            .child(self.separator())
            .child(mark(
                "cells-bold",
                div().font_weight(FontWeight::BOLD).child("B"),
                "Bold   Ctrl+B\nMarkdown: **text**",
                ("**", "**"),
                cx,
            ))
            .child(mark(
                "cells-strike",
                div().line_through().child("S"),
                "Strikethrough   Ctrl+Shift+X\nMarkdown: ~~text~~",
                ("~~", "~~"),
                cx,
            ))
            .child(mark(
                "cells-italic",
                div().italic().child("I"),
                "Italic   Ctrl+I\nMarkdown: *text*",
                ("*", "*"),
                cx,
            ))
            .child(mark(
                "cells-under",
                div().underline().child("U"),
                "Underline   Ctrl+U",
                ("<u>", "</u>"),
                cx,
            ))
            .child(mark(
                "cells-code",
                div().font_family(crate::theme::MONO).child("<>"),
                "Code   Ctrl+E\nMarkdown: `text`",
                ("`", "`"),
                cx,
            ))
            .child(mark(
                "cells-math",
                div().italic().child("fx"),
                "Formula\nMarkdown: $x^2$",
                ("$", "$"),
                cx,
            ))
            .child(self.separator())
            .child(
                self.icon_button(drop, "icons/trash.svg", tip, false)
                    .on_hover(cx.listener(|this, over: &bool, _, cx| {
                        if let Some(doc) = this.doc_mut() {
                            doc.doomed = *over;
                        }

                        cx.notify();
                    }))
                    .on_click(cx.listener(|this, _, window, cx| this.drop_cells(window, cx))),
            );

        Some(
            deferred(
                anchored()
                    .position(here - point(px(0.), px(44.)))
                    .snap_to_window_with_margin(px(8.))
                    .child(bar),
            )
            .into_any_element(),
        )
    }

    /// Whether something at `here` can be seen on the page.
    pub(super) fn is_near_page(&self, here: gpui::Point<Pixels>) -> bool {
        let page: Bounds<Pixels> = self.note_scroll.bounds();

        here.y > page.top() - px(30.) && here.y < page.bottom()
    }
}

/// A width in whole pixels, as far as they go.
fn whole(width: f32) -> u16 {
    width.round().clamp(
        f32::from(*shape::WIDTHS.start()),
        f32::from(*shape::WIDTHS.end()),
    ) as u16
}

/// `B3` for the third row's second cell.
fn cell_name(row: usize, column: usize) -> String {
    let mut letters = String::new();
    let mut rest = column + 1;

    while rest > 0 {
        letters.insert(0, char::from(b'A' + ((rest - 1) % 26) as u8));
        rest = (rest - 1) / 26;
    }

    format!("{letters}{}", row + 1)
}

/// Write `=sum` (or `what`) of `cells` into `table`; returns where the first one went. `None`
/// when there is nothing to count.
fn put_sum(table: &mut Block, cells: &Cells, what: &str) -> Option<(usize, usize)> {
    let head = usize::from(!table.shape.no_header);
    let formula = |text: &str| text.trim_start().starts_with('=');
    let counts = |text: &str| formula(text) || text.chars().any(char::is_numeric);
    // Empty, or an answer like it.
    let free = |text: &str| {
        let text = text.trim().to_lowercase();

        text.is_empty()
            || ["=sum", "=average", "=min", "=max", "=count"]
                .iter()
                .any(|start| text.starts_with(start))
    };
    let (first, columns) = (cells.rows.start.max(head), cells.columns.clone());

    // One cell: of what is above it.
    if cells.rows.len() * columns.len() == 1 {
        let (row, column) = (cells.rows.start, columns.start);
        let above = table.rows.get(head..row)?;

        if !free(&table.rows[row][column]) || !above.iter().any(|cells| counts(&cells[column])) {
            return None;
        }

        table.rows[row][column] = format!("={what}");
        return Some((row, column));
    }

    if cells.rows.len() == 1 && cells.way != Way::Columns {
        let row = cells.rows.start;
        let start = columns
            .clone()
            .find(|column| row >= head && counts(&table.rows[row][*column]))?;
        let mut end = columns.end;

        // The last one is for the answer when it is empty.
        if end - start > 1 && table.rows[row][end - 1].trim().is_empty() {
            end -= 1;
        }

        if end >= table.columns() || !free(&table.rows[row][end]) {
            table.insert_column(end);
        }

        table.rows[row][end] = format!(
            "={what}({}:{})",
            cell_name(row, start),
            cell_name(row, end - 1)
        );
        return Some((row, end));
    }

    let mut end = cells.rows.end;

    // The last row is for the answers when it has none but those.
    if end > first + 1
        && table.rows[end - 1][columns.clone()]
            .iter()
            .all(|text| free(text))
    {
        end -= 1;
    }

    let numbers: Vec<usize> = columns
        .filter(|column| {
            table.rows[first.min(end)..end]
                .iter()
                .any(|row| counts(&row[*column]))
        })
        .collect();
    let place = (end, *numbers.first()?);

    if end >= table.rows.len() || !numbers.iter().all(|column| free(&table.rows[end][*column])) {
        table.insert_row(end);
    }

    for column in numbers {
        table.rows[end][column] = if first == head {
            format!("={what}")
        } else {
            format!(
                "={what}({}:{})",
                cell_name(first, column),
                cell_name(end - 1, column)
            )
        };
    }

    Some(place)
}

/// Whether the cells picked are merged ones, and nothing else.
fn is_one(table: &Block, cells: &Cells) -> bool {
    table
        .merged_at(cells.rows.start, cells.columns.start)
        .is_some_and(|area| (area.rows, area.columns) == (cells.rows.len(), cells.columns.len()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table(rows: &[&[&str]]) -> Block {
        let mut table = Block::table(rows[0].len(), rows.len() - 1);

        for (row, cells) in table.rows.iter_mut().zip(rows) {
            for (cell, text) in row.iter_mut().zip(*cells) {
                *cell = (*text).to_owned();
            }
        }

        table
    }

    fn cells(rows: Range<usize>, columns: Range<usize>, way: Way) -> Cells {
        Cells {
            at: 0,
            rows,
            columns,
            way,
        }
    }

    #[test]
    fn a_sum_goes_under_a_column() {
        let mut bill = table(&[&["Item", "Price"], &["Rice", "80"], &["Oil", "240"]]);

        assert_eq!(
            put_sum(&mut bill, &cells(0..3, 0..2, Way::Columns), "sum"),
            Some((3, 1))
        );
        assert_eq!(bill.rows[3], ["", "=sum"]);

        // Again: in the same row, not one more.
        put_sum(&mut bill, &cells(0..4, 1..2, Way::Columns), "max");
        assert_eq!(bill.rows.len(), 4);
        assert_eq!(bill.rows[3][1], "=max");

        // A number alone is not written over; an empty cell is of what is above it.
        let alone = cells(2..3, 1..2, Way::Cells);

        assert_eq!(put_sum(&mut bill, &alone, "sum"), None);
        bill.rows[2][1].clear();
        assert_eq!(put_sum(&mut bill, &alone, "sum"), Some((2, 1)));
        assert_eq!(bill.rows[2][1], "=sum");
    }

    #[test]
    fn a_sum_goes_right_of_a_row() {
        let mut marks = table(&[&["Name", "1", "2"], &["Sita", "40", "35"]]);

        assert_eq!(
            put_sum(&mut marks, &cells(1..2, 0..3, Way::Rows), "sum"),
            Some((1, 3))
        );
        assert_eq!(marks.rows[1][3], "=sum(B2:C2)");
    }

    #[test]
    fn a_part_of_a_column_is_named_and_words_have_no_sum() {
        let mut bill = table(&[&["Item"], &["1"], &["2"], &["3"], &["x"]]);

        put_sum(&mut bill, &cells(2..4, 0..1, Way::Cells), "sum");
        // What was there is not written over.
        assert_eq!(bill.rows[4][0], "=sum(A3:A4)");
        assert_eq!(bill.rows[5][0], "x");

        let mut words = table(&[&["Item"], &["Rice"], &["Oil"]]);

        assert_eq!(
            put_sum(&mut words, &cells(1..3, 0..1, Way::Cells), "sum"),
            None
        );
        assert_eq!(cell_name(0, 25), "Z1");
        assert_eq!(cell_name(11, 26), "AA12");
    }
}
