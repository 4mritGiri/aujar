//! The handle left of a block, with what the block is on it, and its menu: further in, cut,
//! copy, delete, what a table has, what to add below.

use super::{
    Notebook,
    database::Ghost,
    document::{Doc, Open, Piece},
    page::Carried,
};
use crate::theme::rounded_px;
use aujar_vault::notes::{
    blocks::{Block, Kind, Tone},
    shape::{self, Align},
};
use gpui::{
    Anchor, AnyElement, Context, Focusable, MouseButton, SharedString, Window, anchored, canvas,
    deferred, div, prelude::*, px, rgb, rgba,
};

/// A menu beside the block's menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Side {
    Indent,
    Align,
    Arrange,
    Turn,
    Add,
    /// How large a table, beside [`Side::Add`].
    Size,
}

type Act = fn(&mut Notebook, &mut Window, &mut Context<Notebook>);

/// The largest table the menu makes.
const LARGEST: (usize, usize) = (9, 9);

/// What stands on a block's handle.
pub(super) fn sign(kind: &Kind) -> Result<&'static str, String> {
    Ok(match kind {
        Kind::Text => "icons/type.svg",
        Kind::Heading(level) => return Err(format!("H{level}")),
        Kind::Bullet => "icons/list.svg",
        Kind::Number(_) => "icons/numbers.svg",
        Kind::Todo(_) => "icons/checklist.svg",
        Kind::Quote => "icons/quote.svg",
        Kind::Callout(_) => "icons/info.svg",
        Kind::Code(language) if language == super::plot::CODE => "icons/trend.svg",
        Kind::Code(_) => "icons/code.svg",
        Kind::Math => "icons/sigma.svg",
        Kind::Table => "icons/table.svg",
        Kind::Rule => "icons/minus.svg",
        Kind::File { picture: true, .. } => "icons/image.svg",
        Kind::File { .. } => "icons/file.svg",
    })
}

impl Notebook {
    /// Fold what is under a heading away, or out again.
    fn fold(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        let mut inside = false;

        if let Some(doc) = self.doc_mut() {
            let Some(id) = doc.pieces.get(at).map(|piece| piece.area.entity_id()) else {
                return;
            };

            if !doc.folded.remove(&id) {
                inside = doc.under(at).contains(&doc.at());
                doc.folded.insert(id);
            }

            doc.picked = None;
            doc.cells = None;
        }

        // The caret does not stay where it is not seen.
        if inside {
            self.enter(at, true, None, window, cx);
        }

        cx.notify();
    }

    /// A new block after the one at `at`, ready to be typed in.
    pub(super) fn add_block(
        &mut self,
        at: usize,
        block: Block,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(to) = self.doc().map(|doc| {
            if doc.is_folded(at) {
                doc.under(at).end
            } else {
                at + 1
            }
        }) else {
            return;
        };

        self.put_blocks(to..to, &[block], window, cx);
        self.enter(to, false, None, window, cx);
        self.doc_changed(None, cx);
        cx.notify();
    }

    fn add_link(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.add_block(at, Block::default(), window, cx);
        self.link_words(window, cx);
    }

    /// Pictures and files below the block at `at`.
    fn add_picture(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.pick(at, at, window, cx);
        self.choose_files(window, cx);
    }

    /// Close the menu, with the block it is of picked, and do `act`.
    fn act_from_menu(
        &mut self,
        at: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
        act: impl FnOnce(&mut Self, &mut Window, &mut Context<Self>),
    ) {
        if let Some(doc) = self.doc_mut() {
            doc.open = None;
            doc.side = None;
            doc.picked = Some(doc.range().unwrap_or((at, at)));
        }

        act(self, window, cx);
        cx.notify();
    }

    fn act_row(
        &self,
        at: usize,
        (label, icon): (&'static str, &'static str),
        act: Act,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.menu_row(label, Some(icon), label)
            .on_hover(cx.listener(|this, over: &bool, _, cx| {
                if *over {
                    this.show_side(None, cx);
                }
            }))
            .on_click(cx.listener(move |this, _, window, cx| {
                cx.stop_propagation();
                this.act_from_menu(at, window, cx, act);
            }))
            .into_any_element()
    }

    pub(super) fn show_side(&mut self, side: Option<Side>, cx: &mut Context<Self>) {
        if let Some(doc) = self.doc_mut().filter(|doc| doc.side != side) {
            doc.side = side;
            doc.size = (0, 0);
            cx.notify();
        }
    }

    /// A row with a menu right of it, which opens under the mouse.
    pub(super) fn beside_row(
        &self,
        (label, icon, side): (&'static str, &'static str, Side),
        now: Option<Side>,
        menu: impl FnOnce(&Self, &mut Context<Self>) -> AnyElement,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let look = self.look;
        let open = now == Some(side) || (side == Side::Add && now == Some(Side::Size));

        self.menu_row_colored(
            label,
            (
                icon,
                if side == Side::Size {
                    look.warn
                } else {
                    look.ink2
                },
            ),
            label,
        )
        .relative()
        .when(open, |this| this.bg(rgba(look.selected)))
        .child(self.icon("icons/chevron-right.svg", 13., look.ink3))
        .on_hover(cx.listener(move |this, over: &bool, _, cx| {
            if *over && !open {
                this.show_side(Some(side), cx);
            }
        }))
        .on_click(cx.listener(move |this, _, _, cx| {
            cx.stop_propagation();
            this.show_side(Some(side), cx);
        }))
        .when(open, |this| {
            let place = if side == Side::Size {
                self.further.clone()
            } else {
                self.beside.clone()
            };
            let menu = menu(self, cx);

            this.child(
                div().absolute().right(px(-9.)).top(px(-5.)).child(
                    deferred(
                        anchored()
                            .anchor(Anchor::TopLeft)
                            .snap_to_window_with_margin(px(8.))
                            .child(
                                self.raised(10.)
                                    .id(SharedString::from(format!("beside-{side:?}")))
                                    .occlude()
                                    .relative()
                                    .flex()
                                    .flex_col()
                                    .p(px(5.))
                                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                        cx.stop_propagation();
                                    })
                                    .child(
                                        canvas(
                                            move |bounds, _, _| place.set(bounds),
                                            |_, (), _, _| (),
                                        )
                                        .absolute()
                                        .inset_0(),
                                    )
                                    .child(menu),
                            ),
                    )
                    .with_priority(if side == Side::Size { 3 } else { 2 }),
                ),
            )
        })
        .into_any_element()
    }

    /// A sign of a kind of block, to click.
    fn kind_square(
        &self,
        (what, tip): (&'static str, &'static str),
        kind: &Kind,
        on: bool,
    ) -> gpui::Stateful<gpui::Div> {
        let look = self.look;
        let sign = sign(kind);

        rounded_px(div(), 6.)
            .id(SharedString::from(format!("{what}-{tip}")))
            .size(px(30.))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .text_size(px(12.))
            .text_color(rgb(if on { look.accent_ink } else { look.ink }))
            .when(on, |this| this.bg(rgba(look.selected)))
            .hover(move |style| style.bg(rgba(look.selected)))
            .tooltip(look.tip(tip))
            .map(|this| match sign {
                Ok(icon) => {
                    this.child(self.icon(icon, 15., if on { look.accent_ink } else { look.ink2 }))
                }
                Err(letters) => this.child(letters),
            })
    }

    /// What the block at `at` can be instead, with what it is marked.
    fn turn_squares(&self, at: usize, now: &Kind, cx: &mut Context<Self>) -> AnyElement {
        let row = |kinds: [(&'static str, Kind); 6], cx: &mut Context<Self>| {
            div()
                .flex()
                .justify_between()
                .children(kinds.map(|(tip, kind)| {
                    let on = match (&kind, now) {
                        (Kind::Heading(level), Kind::Heading(other)) => level == other,
                        (kind, now) => std::mem::discriminant(kind) == std::mem::discriminant(now),
                    };

                    self.kind_square(("turn", tip), &kind, on)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            cx.stop_propagation();
                            this.act_from_menu(at, window, cx, |this, window, cx| {
                                if on {
                                    this.enter(at, true, None, window, cx);
                                } else {
                                    this.turn(&kind, window, cx);
                                }
                            });
                        }))
                }))
        };

        div()
            .id("turn-squares")
            .flex_shrink_0()
            .flex()
            .flex_col()
            .gap(px(2.))
            .on_hover(cx.listener(|this, over: &bool, _, cx| {
                if *over {
                    this.show_side(None, cx);
                }
            }))
            .child(row(
                [
                    ("Text", Kind::Text),
                    ("Heading 1", Kind::Heading(1)),
                    ("Heading 2", Kind::Heading(2)),
                    ("Heading 3", Kind::Heading(3)),
                    ("Heading 4", Kind::Heading(4)),
                    ("Heading 5", Kind::Heading(5)),
                ],
                cx,
            ))
            .child(row(
                [
                    ("Numbered list", Kind::Number(1)),
                    ("Bulleted list", Kind::Bullet),
                    ("To-do list", Kind::Todo(false)),
                    ("Code", Kind::Code(String::new())),
                    ("Quote", Kind::Quote),
                    ("Callout", Kind::Callout(Tone::Note)),
                ],
                cx,
            ))
            .into_any_element()
    }

    /// What can be added below: signs for what is common, and rows for the rest.
    pub(super) fn add_menu(
        &self,
        at: usize,
        now: Option<Side>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let look = self.look;
        let title = |text: &'static str| {
            self.dim(text)
                .px_2()
                .pt(px(4.))
                .pb(px(3.))
                .text_size(px(11.))
        };
        let basic: [(&'static str, Kind); 11] = [
            ("Text", Kind::Text),
            ("Heading 1", Kind::Heading(1)),
            ("Heading 2", Kind::Heading(2)),
            ("Heading 3", Kind::Heading(3)),
            ("Heading 4", Kind::Heading(4)),
            ("Heading 5", Kind::Heading(5)),
            ("Numbered list", Kind::Number(1)),
            ("Bulleted list", Kind::Bullet),
            ("Code", Kind::Code(String::new())),
            ("Quote", Kind::Quote),
            ("Divider", Kind::Rule),
        ];
        let mut squares: Vec<AnyElement> = basic
            .into_iter()
            .map(|(tip, kind)| {
                self.kind_square(("add", tip), &kind, false)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();

                        let block = Block::new(kind.clone(), "");

                        this.act_from_menu(at, window, cx, |this, window, cx| {
                            this.add_block(at, block, window, cx);
                        });
                    }))
                    .into_any_element()
            })
            .collect();

        squares.push(
            rounded_px(div(), 6.)
                .id("add-link")
                .size(px(30.))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(move |style| style.bg(rgba(look.selected)))
                .tooltip(look.tip("Link"))
                .child(self.icon("icons/link.svg", 15., look.ink2))
                .on_click(cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    this.act_from_menu(at, window, cx, |this, window, cx| {
                        this.add_link(at, window, cx);
                    });
                }))
                .into_any_element(),
        );

        let row = |label: &'static str,
                   (icon, color): (&'static str, u32),
                   kind: Kind,
                   cx: &mut Context<Self>| {
            self.menu_row_colored(
                SharedString::from(format!("add-row-{label}")),
                (icon, color),
                label,
            )
            .on_hover(cx.listener(|this, over: &bool, _, cx| {
                if *over {
                    this.show_side(Some(Side::Add), cx);
                }
            }))
            .on_click(cx.listener(move |this, _, window, cx| {
                cx.stop_propagation();

                let block = Block::new(kind.clone(), "");

                this.act_from_menu(at, window, cx, |this, window, cx| {
                    this.add_block(at, block, window, cx);
                });
            }))
        };

        div()
            .w(px(190.))
            .flex()
            .flex_col()
            .child(title("Basic"))
            .child(div().flex().flex_wrap().children(squares))
            .child(self.menu_line())
            .child(title("Common"))
            .child(row(
                "Task",
                ("icons/checklist.svg", look.accent),
                Kind::Todo(false),
                cx,
            ))
            .child(
                self.menu_row_colored("add-image", ("icons/image.svg", look.good), "Image")
                    .on_hover(cx.listener(|this, over: &bool, _, cx| {
                        if *over {
                            this.show_side(Some(Side::Add), cx);
                        }
                    }))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.act_from_menu(at, window, cx, |this, window, cx| {
                            this.add_picture(at, window, cx);
                        });
                    })),
            )
            .child(self.beside_row(
                ("Table", "icons/table.svg", Side::Size),
                now,
                |this, cx| this.size_menu(at, cx),
                cx,
            ))
            .child(row(
                "Equation",
                ("icons/sigma.svg", look.bad),
                Kind::Math,
                cx,
            ))
            .child(row(
                "Graph",
                ("icons/trend.svg", look.accent),
                super::plot::kind(),
                cx,
            ))
            .into_any_element()
    }

    /// Squares to say how large a table is made.
    fn size_menu(&self, at: usize, cx: &mut Context<Self>) -> AnyElement {
        let look = self.look;
        let (wide, high) = self.doc().map_or((0, 0), |doc| doc.size);
        let rows = (1..=LARGEST.1).map(|row| {
            div().flex().children((1..=LARGEST.0).map(|column| {
                let on = column <= wide && row <= high;

                div()
                    .id(SharedString::from(format!("size-{column}-{row}")))
                    .p(px(1.5))
                    .cursor_pointer()
                    .child(rounded_px(div(), 3.).size(px(17.)).map(|this| {
                        if on {
                            this.bg(rgb(look.accent))
                        } else {
                            this.bg(rgba(look.fill2))
                        }
                    }))
                    .on_hover(cx.listener(move |this, over: &bool, _, cx| {
                        if let Some(doc) = this.doc_mut().filter(|_| *over) {
                            doc.size = (column, row);
                            cx.notify();
                        }
                    }))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.act_from_menu(at, window, cx, |this, window, cx| {
                            // Its first row is the header.
                            this.add_block(at, Block::table(column, row - 1), window, cx);
                        });
                    }))
            }))
        });

        div()
            .p(px(5.))
            .flex()
            .flex_col()
            .child(
                div()
                    .flex()
                    .justify_between()
                    .pb(px(6.))
                    .px(px(1.5))
                    .child(self.dim("Insert a table"))
                    .child(self.dim(if wide == 0 {
                        "\u{2014}".to_owned()
                    } else {
                        format!("{wide} \u{d7} {high}")
                    })),
            )
            .children(rows)
            .into_any_element()
    }

    fn indent_menu(&self, at: usize, cx: &mut Context<Self>) -> AnyElement {
        let row = |label: &'static str, icon: &'static str, back: bool, cx: &mut Context<Self>| {
            self.menu_row(label, Some(icon), label)
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();

                    let (first, last) = this.doc().and_then(Doc::range).unwrap_or((at, at));

                    // Stays open: once is often not enough.
                    this.indent(first..last + 1, back, cx);
                    this.doc_changed(None, cx);
                }))
        };

        div()
            .w(px(170.))
            .flex()
            .flex_col()
            .child(row("Increase indent", "icons/indent.svg", false, cx))
            .child(row("Decrease indent", "icons/arrow-left.svg", true, cx))
            .into_any_element()
    }

    /// Where the lines of a block are.
    pub(super) fn align_menu(&self, at: usize, cx: &mut Context<Self>) -> AnyElement {
        let now = self
            .doc()
            .and_then(|doc| doc.pieces.get(at))
            .map_or(Align::Auto, |piece| piece.shape.align);
        let rows = [
            ("Left", "icons/align-left.svg", "Ctrl+Shift+L", Align::Left),
            (
                "Center",
                "icons/align-center.svg",
                "Ctrl+Shift+E",
                Align::Center,
            ),
            (
                "Right",
                "icons/align-right.svg",
                "Ctrl+Shift+R",
                Align::Right,
            ),
        ]
        .map(|(label, icon, keys, align)| {
            let on = now == align || now == Align::Auto && align == Align::Left;

            self.menu_row(label, Some(icon), label)
                .when(on, |this| this.bg(rgba(self.look.selected)))
                .child(self.dim(keys).text_size(px(11.)))
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();

                    let (first, last) = this.doc().and_then(Doc::range).unwrap_or((at, at));

                    // Stays open, to see what it did.
                    this.align_blocks(first..last + 1, align, cx);
                }))
        });

        div()
            .w(px(200.))
            .flex()
            .flex_col()
            .children(rows)
            .into_any_element()
    }

    /// The rows only a table has.
    fn table_rows(
        &self,
        at: usize,
        shape: &shape::Shape,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        type Flip = fn(&mut shape::Shape);

        let switch = |label: &'static str,
                      icon: &'static str,
                      on: bool,
                      flip: Flip,
                      cx: &mut Context<Self>| {
            self.menu_row(label, Some(icon), label)
                .child(self.knob(on))
                .on_hover(cx.listener(|this, over: &bool, _, cx| {
                    if *over {
                        this.show_side(None, cx);
                    }
                }))
                .on_click(cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    this.table(at, window, cx, |table| flip(&mut table.shape));

                    // It stays open, to see what it did.
                    if let Some(doc) = this.doc_mut() {
                        doc.open = Some(Open::Block(at));
                    }
                }))
                .into_any_element()
        };

        vec![
            self.menu_line(),
            switch(
                "Header row",
                "icons/table.svg",
                !shape.no_header,
                |shape| shape.no_header = !shape.no_header,
                cx,
            ),
            switch(
                "Header column",
                "icons/sidebar.svg",
                shape.side,
                |shape| shape.side = !shape.side,
                cx,
            ),
            self.menu_row(
                "Distribute columns evenly",
                Some("icons/width.svg"),
                "Distribute columns evenly",
            )
            .on_click(cx.listener(move |this, _, window, cx| {
                cx.stop_propagation();
                this.act_from_menu(at, window, cx, |this, _, cx| this.even_columns(at, cx));
            }))
            .into_any_element(),
            self.menu_row("Add caption", Some("icons/caption.svg"), "Add caption")
                .on_click(cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    this.act_from_menu(at, window, cx, |this, window, cx| {
                        let area = this
                            .doc()
                            .and_then(|doc| doc.pieces.get(at))
                            .map(|piece| piece.area.clone());

                        if let Some(area) = area {
                            this.focus_area(&area, window, cx);
                        }
                    });
                }))
                .into_any_element(),
        ]
    }

    fn block_menu(
        &self,
        at: usize,
        (piece, side): (&Piece, Option<Side>),
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut rows = Vec::new();

        if piece.kind.has_text() {
            rows.extend([self.turn_squares(at, &piece.kind, cx), self.menu_line()]);
        }

        if piece.kind.can_align() {
            rows.push(self.beside_row(
                ("Align", "icons/align-left.svg", Side::Align),
                side,
                |this, cx| this.align_menu(at, cx),
                cx,
            ));
        }

        rows.push(self.arrange_beside(at, side, cx));
        rows.extend([
            self.beside_row(
                ("Indent", "icons/indent.svg", Side::Indent),
                side,
                |this, cx| this.indent_menu(at, cx),
                cx,
            ),
            self.menu_line(),
            self.act_row(at, ("Cut", "icons/scissors.svg"), Self::cut_blocks, cx),
            self.act_row(
                at,
                ("Copy", "icons/copy.svg"),
                |this, _, cx| {
                    this.copy_blocks(cx);
                    this.say("Copied");
                },
                cx,
            ),
            self.act_row(
                at,
                ("Comment", "icons/comment.svg"),
                Self::remark_on_blocks,
                cx,
            ),
            self.act_row(at, ("Delete", "icons/trash.svg"), Self::drop_blocks, cx),
        ]);

        if piece.kind == Kind::Table {
            rows.extend(self.table_rows(at, &piece.shape, cx));
        }

        rows.push(self.menu_line());

        rows.extend([
            self.act_row(
                at,
                ("Duplicate", "icons/duplicate.svg"),
                Self::copy_under,
                cx,
            ),
            self.act_row(
                at,
                ("Move up", "icons/chevron-up.svg"),
                |this, _, cx| this.move_blocks(true, cx),
                cx,
            ),
            self.act_row(
                at,
                ("Move down", "icons/chevron-down.svg"),
                |this, _, cx| this.move_blocks(false, cx),
                cx,
            ),
            self.menu_line(),
            self.beside_row(
                ("Add below", "icons/plus.svg", Side::Add),
                side,
                |this, cx| this.add_menu(at, side, cx),
                cx,
            ),
        ]);
        self.popup("block-menu", 226., rows, cx)
    }

    /// The pill left of a block: what it is, and a grip to carry it; a heading folds there too.
    pub(super) fn handle(
        &self,
        at: usize,
        (piece, group): (&Piece, &SharedString),
        doc: &Doc,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let look = self.look;
        let open = doc.open == Some(Open::Block(at));
        let folded = doc.is_folded(at);
        let heading = matches!(piece.kind, Kind::Heading(_));
        let top = match piece.kind {
            Kind::Heading(1) => 7.,
            Kind::Heading(2) => 4.,
            Kind::Heading(_) => 1.,
            Kind::Callout(_) | Kind::Code(_) => 8.,
            Kind::Table => 16.,
            _ => 2.,
        };
        let words = piece.area.read(cx).text();
        let ghost = SharedString::from(match words.trim() {
            "" => "Block".to_owned(),
            words => crate::support::text::first_chars(words, 40),
        });
        // Seen while it is written in, too: a table has bars of its own there.
        let near = piece.area.focus_handle(cx).is_focused(window) && doc.picked.is_none();
        let pill = rounded_px(div(), 6.)
            .id(SharedString::from(format!("block-grip-{at}")))
            .flex()
            .items_center()
            .gap(px(1.))
            .h(px(22.))
            .pl(px(4.))
            .pr(px(1.))
            .cursor_pointer()
            .border_1()
            .border_color(rgba(look.line2))
            .bg(if open {
                rgba(look.selected)
            } else {
                rgb(look.raise)
            })
            .text_size(px(11.))
            .text_color(rgb(look.ink2))
            .hover(move |style| style.border_color(rgba(look.ink3 << 8 | 0x90)))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .map(|this| match sign(&piece.kind) {
                Ok(icon) => this.child(self.icon(icon, 13., look.ink2)),
                Err(letters) => this.child(letters),
            })
            .child(self.icon("icons/dots.svg", 13., look.ink3))
            .on_click(cx.listener(move |this, _, window, cx| {
                let inside = this
                    .doc()
                    .and_then(Doc::range)
                    .is_some_and(|(first, last)| (first..=last).contains(&at));

                if !inside {
                    this.pick(at, at, window, cx);
                }

                if let Some(doc) = this.doc_mut() {
                    doc.open = Some(Open::Block(at));
                    doc.side = None;
                }

                cx.notify();
            }))
            .on_drag(Carried(at), move |_, offset, _, cx| {
                let ghost = Ghost(ghost.clone(), look.raise, look.ink, offset);

                cx.new(|_| ghost)
            });
        let arrow = heading.then(|| {
            div()
                .id(SharedString::from(format!("fold-{at}")))
                .size(px(16.))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .when(!folded && !open, |this| {
                    this.invisible()
                        .group_hover(group.clone(), |style| style.visible())
                })
                .tooltip(look.tip(if folded { "Unfold" } else { "Fold" }))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(self.icon(
                    if folded {
                        "icons/chevron-right.svg"
                    } else {
                        "icons/chevron-down.svg"
                    },
                    13.,
                    look.ink3,
                ))
                .on_click(cx.listener(move |this, _, window, cx| this.fold(at, window, cx)))
        });

        div()
            .absolute()
            .right_full()
            .mr(px(if piece.kind == Kind::Table { 16. } else { 5. }))
            .top(px(top))
            .flex()
            .items_center()
            .gap(px(1.))
            .child(
                div()
                    .when(!open && !near, |this| {
                        this.invisible()
                            .group_hover(group.clone(), |style| style.visible())
                    })
                    .child(pill)
                    .when(open, |this| {
                        this.child(self.block_menu(at, (piece, doc.side), cx))
                    }),
            )
            .children(arrow)
            .into_any_element()
    }
}
