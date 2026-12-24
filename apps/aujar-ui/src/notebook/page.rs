//! How a document looks: its blocks, the handle beside each, and the toolbar over selected
//! words.

use super::{
    Notebook,
    document::{Doc, Open, Piece},
    notes::NoteForm,
};
use crate::theme::rounded_px;
use aujar_vault::notes::{
    Place, Width,
    blocks::{self, Block, Kind, Tone},
    files,
};
use gpui::{
    AnyElement, ClipboardItem, Context, ExternalPaths, Focusable, FontWeight, MouseButton,
    MouseMoveEvent, SharedString, Window, anchored, deferred, div, img, point, prelude::*, px, rgb,
    rgba,
};

/// The page's width, and the room left of it for the handles.
const PAGE: f32 = 780.;
const WIDE: f32 = 1040.;
const GUTTER: f32 = 58.;
const INDENT: f32 = 26.;
/// Pictures are at most this high.
const HIGHEST: f32 = 520.;
/// The least a table's column takes.
const COLUMN: f32 = 110.;
const LANGUAGES: [&str; 20] = [
    "",
    "rust",
    "python",
    "javascript",
    "typescript",
    "html",
    "css",
    "json",
    "yaml",
    "toml",
    "bash",
    "sql",
    "java",
    "kotlin",
    "c",
    "cpp",
    "go",
    "php",
    "ruby",
    "text",
];

/// What the menus turn a block into.
pub(super) const TURNS: [(&str, &str, Kind); 11] = [
    ("Text", "icons/type.svg", Kind::Text),
    ("Heading 1", "icons/heading.svg", Kind::Heading(1)),
    ("Heading 2", "icons/heading.svg", Kind::Heading(2)),
    ("Heading 3", "icons/heading.svg", Kind::Heading(3)),
    ("Bulleted list", "icons/list.svg", Kind::Bullet),
    ("Numbered list", "icons/numbers.svg", Kind::Number(1)),
    ("To-do list", "icons/checklist.svg", Kind::Todo(false)),
    ("Quote", "icons/quote.svg", Kind::Quote),
    ("Callout", "icons/info.svg", Kind::Callout(Tone::Note)),
    ("Code", "icons/code.svg", Kind::Code(String::new())),
    ("Equation", "icons/sigma.svg", Kind::Math),
];

/// A block carried with the mouse.
struct Carried(usize);

struct Ghost(SharedString, u32, u32);

impl Render for Ghost {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .max_w(px(320.))
            .px_3()
            .py_1()
            .rounded(px(8.))
            .truncate()
            .text_size(px(13.))
            .bg(rgb(self.1))
            .text_color(rgb(self.2))
            .opacity(0.9)
            .child(self.0.clone())
    }
}

impl Notebook {
    fn tone(&self, tone: Tone) -> (u32, &'static str) {
        let look = self.look;

        match tone {
            Tone::Note => (look.accent, "icons/info.svg"),
            Tone::Tip => (look.good, "icons/check.svg"),
            Tone::Warning => (look.warn, "icons/alert.svg"),
            Tone::Danger => (look.bad, "icons/alert.svg"),
        }
    }

    /// The field, or what is shown instead of it while it is not typed in.
    fn math_or_field(&self, piece: &Piece, window: &Window, cx: &Context<Self>) -> AnyElement {
        let text = piece.area.read(cx).text();

        if text.trim().is_empty() || piece.area.focus_handle(cx).is_focused(window) {
            return piece.area.clone().into_any_element();
        }

        let area = piece.area.clone();
        let drawn = crate::formula::block(text, 20., rgb(self.look.ink).into());

        if let Some(formula) = drawn {
            return div()
                .id(SharedString::from(format!("math-{:?}", area.entity_id())))
                .w_full()
                .py(px(6.))
                .overflow_x_scroll()
                .cursor_text()
                .flex()
                // In the middle, but a long one from its start.
                .child(div().flex_shrink_0().mx_auto().child(formula))
                .on_click(move |_, window, cx| window.focus(&area.focus_handle(cx), cx))
                .into_any_element();
        }

        // Letters no formula font has, as in Nepali.
        div()
            .id("math")
            .w_full()
            .py_1()
            .text_center()
            .text_size(px(18.))
            .line_height(px(28.))
            .cursor_text()
            .child(blocks::math(text))
            .on_click(move |_, window, cx| window.focus(&area.focus_handle(cx), cx))
            .into_any_element()
    }

    fn code_block(
        &self,
        at: usize,
        (piece, language): (&Piece, &str),
        open: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let look = self.look;
        let area = piece.area.clone();
        let name = if language.is_empty() {
            "Plain code"
        } else {
            language
        };
        let languages = open.then(|| {
            let rows = LANGUAGES.map(|other| {
                self.menu_row(
                    format!("language-{other}"),
                    None,
                    if other.is_empty() {
                        "plain code"
                    } else {
                        other
                    },
                )
                .on_click(cx.listener(move |this, _, _, cx| this.set_language(at, other, cx)))
                .into_any_element()
            });

            self.popup("languages", 160., rows, cx)
        });

        rounded_px(div(), 10.)
            .w_full()
            .bg(rgba(look.fill))
            .border_1()
            .border_color(rgba(look.line))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .pl(px(8.))
                    .pr(px(6.))
                    .pt(px(4.))
                    .child(
                        div()
                            .relative()
                            .child(
                                self.chip(format!("code-{at}"), open, name.to_owned())
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if let Some(doc) = this.doc_mut() {
                                            doc.open = (doc.open != Some(Open::Language(at)))
                                                .then_some(Open::Language(at));
                                        }

                                        cx.notify();
                                    })),
                            )
                            .children(languages),
                    )
                    .child(
                        self.icon_button(
                            format!("code-copy-{at}"),
                            "icons/copy.svg",
                            "Copy",
                            false,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let text = area.read(cx).text().to_owned();

                            cx.write_to_clipboard(ClipboardItem::new_string(text));
                            this.say("Copied");
                            cx.notify();
                        })),
                    ),
            )
            .child(
                div()
                    .px(px(14.))
                    .pb(px(12.))
                    .pt(px(2.))
                    .child(piece.area.clone()),
            )
            .into_any_element()
    }

    fn table_block(
        &self,
        at: usize,
        (piece, group): (&Piece, &SharedString),
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let look = self.look;
        let columns = piece.cells.first().map_or(0, Vec::len);
        let current = piece.cells.iter().enumerate().find_map(|(row, cells)| {
            cells
                .iter()
                .position(|cell| cell.focus_handle(cx).is_focused(window))
                .map(|column| (row, column))
        });
        let rows: Vec<AnyElement> = piece
            .cells
            .iter()
            .enumerate()
            .map(|(row, cells)| {
                div()
                    .flex()
                    .when(row > 0, |this| {
                        this.border_t_1().border_color(rgba(look.line2))
                    })
                    .when(row == 0, |this| {
                        this.bg(rgba(look.fill2)).font_weight(FontWeight::SEMIBOLD)
                    })
                    .children(cells.iter().enumerate().map(|(column, cell)| {
                        let area = cell.clone();

                        div()
                            .id(SharedString::from(format!("cell-{at}-{row}-{column}")))
                            .flex_1()
                            .min_w(px(COLUMN))
                            .px(px(10.))
                            .py(px(6.))
                            .cursor_text()
                            .when(column > 0, |this| {
                                this.border_l_1().border_color(rgba(look.line2))
                            })
                            .when(current == Some((row, column)), |this| {
                                this.bg(rgba(look.selected))
                            })
                            .child(cell.clone())
                            .on_click(move |_, window, cx| {
                                window.focus(&area.focus_handle(cx), cx);
                            })
                    }))
                    .into_any_element()
            })
            .collect();
        let tools = current.map(|(row, column)| {
            div().absolute().top(px(-36.)).right_0().child(
                self.raised(8.)
                    .flex()
                    .p(px(2.))
                    .child(self.chip("row-under", false, "+ Row").on_click(cx.listener(
                        move |this, _, window, cx| {
                            this.add_table_row(at, row + 1, window, cx);
                        },
                    )))
                    .child(
                        self.chip("column-after", false, "+ Column")
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.add_table_column(at, column + 1, window, cx);
                            })),
                    )
                    .child(
                        self.chip("row-drop", false, "Delete row")
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.drop_table_row(at, row, window, cx);
                            })),
                    )
                    .child(
                        self.chip("column-drop", false, "Delete column")
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.drop_table_column(at, column, window, cx);
                            })),
                    ),
            )
        });
        let last = piece.cells.len();
        let add = |id: &'static str| {
            rounded_px(div(), 6.)
                .id(SharedString::from(format!("{id}-{at}")))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .invisible()
                .group_hover(group.clone(), |style| style.visible())
                .bg(rgba(look.fill))
                .hover(move |style| style.bg(rgba(look.fill2)))
                .child(self.icon("icons/plus.svg", 12., look.ink3))
        };

        div()
            .relative()
            .w_full()
            .pb(px(18.))
            .child(
                div()
                    .flex()
                    .child(
                        div()
                            .id(SharedString::from(format!("table-{at}")))
                            .flex_1()
                            .min_w_0()
                            .overflow_x_scroll()
                            .child(
                                rounded_px(div(), 8.)
                                    .min_w(px(columns as f32 * COLUMN))
                                    .border_1()
                                    .border_color(rgba(look.line2))
                                    .overflow_hidden()
                                    .children(rows),
                            ),
                    )
                    .child(
                        add("column-add")
                            .ml(px(4.))
                            .w(px(16.))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.add_table_column(at, columns, window, cx);
                            })),
                    ),
            )
            .child(
                add("row-add")
                    .absolute()
                    .bottom_0()
                    .left_0()
                    .right(px(20.))
                    .h(px(16.))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.add_table_row(at, last, window, cx);
                    })),
            )
            .children(tools)
            .into_any_element()
    }

    fn file_block(
        &self,
        at: usize,
        piece: &Piece,
        (picture, path): (bool, &str),
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let look = self.look;
        let here = files::find(self.notes.path(), path);
        let web = path.starts_with("https://") || path.starts_with("http://");
        let link = path.to_owned();
        let shown = picture && here.is_some();
        let open = cx.listener(move |this, _: &gpui::ClickEvent, window, cx| {
            if shown {
                this.view_in_note(&link, window, cx);
            } else if web {
                this.open_address(&link, cx);
            } else {
                this.open_attachment(&link, cx);
            }
        });

        if picture && let Some(file) = &here {
            return div()
                .w_full()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(6.))
                .child(
                    div()
                        .id(SharedString::from(format!("picture-{at}")))
                        .cursor_pointer()
                        .map(|this| match self.shape_of(file) {
                            // As wide as there is room, and as high as that makes it.
                            Some((wide, high)) => {
                                let widest = wide.min(HIGHEST * wide / high);
                                let mut this = this.w_full().max_w(px(widest));

                                this.style().aspect_ratio = Some(wide / high);
                                this.child(img(file.clone()).size_full().rounded(px(10.)))
                            }
                            None => this.child(
                                img(file.clone())
                                    .max_w_full()
                                    .max_h(px(HIGHEST))
                                    .rounded(px(10.)),
                            ),
                        })
                        .on_click(open),
                )
                .child(div().w_full().max_w(px(480.)).child(piece.area.clone()))
                .into_any_element();
        }

        let name = piece.area.read(cx).text();
        let name = if name.trim().is_empty() {
            path.rsplit('/').next().unwrap_or(path).to_owned()
        } else {
            name.to_owned()
        };
        let about = match (&here, web) {
            // Loading it would tell its server that the note was opened.
            (_, true) => "On the web, not loaded. Click to open it in the browser".to_owned(),
            (Some(file), _) => std::fs::metadata(file).map_or_else(
                |_| "File".to_owned(),
                |data| crate::support::files::human_size(data.len()),
            ),
            (None, _) => format!("{path} is missing"),
        };

        rounded_px(div(), 10.)
            .id(SharedString::from(format!("file-{at}")))
            .flex()
            .items_center()
            .gap_3()
            .px_3()
            .py_2()
            .cursor_pointer()
            .border_1()
            .border_color(rgba(look.line2))
            .bg(rgba(look.fill))
            .hover(move |style| style.bg(rgba(look.fill2)))
            .child(self.icon(
                if picture {
                    "icons/image.svg"
                } else {
                    "icons/file.svg"
                },
                18.,
                look.ink2,
            ))
            .child(
                div()
                    .min_w_0()
                    .child(div().truncate().text_size(px(13.5)).child(name))
                    .child(self.dim(about).text_size(px(11.5)).truncate()),
            )
            .on_click(open)
            .into_any_element()
    }

    /// What a block shows, without its handle.
    fn block(
        &self,
        at: usize,
        (piece, number): (&Piece, Option<u32>),
        (doc, group): (&Doc, &SharedString),
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let look = self.look;
        let area = || div().flex_1().min_w_0().child(piece.area.clone());
        let marker = |child: AnyElement| {
            div()
                .flex()
                .w_full()
                .pl(px(f32::from(piece.indent) * INDENT))
                .child(
                    div()
                        .flex()
                        .justify_center()
                        .flex_shrink_0()
                        .w(px(INDENT))
                        .text_size(px(15.))
                        .line_height(px(26.))
                        .child(child),
                )
        };

        match &piece.kind {
            Kind::Text | Kind::Heading(_) => area().w_full().into_any_element(),
            Kind::Bullet => marker(
                div()
                    .mt(px(10.))
                    .size(px(6.))
                    .map(|dot| match piece.indent % 3 {
                        0 => dot.rounded_full().bg(rgb(look.accent)),
                        1 => dot.rounded_full().border_1().border_color(rgb(look.accent)),
                        _ => dot.bg(rgb(look.accent)),
                    })
                    .into_any_element(),
            )
            .child(area())
            .into_any_element(),
            Kind::Number(_) => marker(
                div()
                    .text_color(rgb(look.accent_ink))
                    .child(format!("{}.", number.unwrap_or(1)))
                    .into_any_element(),
            )
            .child(area())
            .into_any_element(),
            Kind::Todo(done) => marker(
                self.tick_box(*done, 17.)
                    .mt(px(4.))
                    .id(SharedString::from(format!("todo-{at}")))
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| this.tick_block(at, cx)))
                    .into_any_element(),
            )
            .child(area().when(*done, |this| this.opacity(0.5)))
            .into_any_element(),
            Kind::Quote => div()
                .w_full()
                .pl_4()
                .border_l_2()
                .border_color(rgb(look.accent))
                .text_color(rgb(look.ink2))
                .child(area())
                .into_any_element(),
            Kind::Callout(tone) => {
                let (color, icon) = self.tone(*tone);

                rounded_px(div(), 10.)
                    .w_full()
                    .flex()
                    .gap(px(8.))
                    .px_3()
                    .py(px(9.))
                    .bg(rgba((color << 8) | 0x1c))
                    .border_1()
                    .border_color(rgba((color << 8) | 0x38))
                    .child(
                        div()
                            .id(SharedString::from(format!("tone-{at}")))
                            .pt(px(4.))
                            .cursor_pointer()
                            .child(self.icon(icon, 16., color))
                            .on_click(cx.listener(move |this, _, _, cx| this.next_tone(at, cx))),
                    )
                    .child(area())
                    .into_any_element()
            }
            Kind::Code(language) => {
                let open = doc.open == Some(Open::Language(at));

                self.code_block(at, (piece, language), open, cx)
            }
            Kind::Math => rounded_px(div(), 10.)
                .w_full()
                .px_3()
                .py_2()
                .bg(rgba(look.fill))
                .child(self.math_or_field(piece, window, cx))
                .into_any_element(),
            Kind::Table => self.table_block(at, (piece, group), window, cx),
            Kind::Rule => div()
                .w_full()
                .py(px(11.))
                .child(div().w_full().h(px(1.)).bg(rgba(look.line2)))
                .into_any_element(),
            Kind::File { picture, path } => self.file_block(at, piece, (*picture, path), cx),
        }
    }

    /// A square to tick.
    pub(super) fn tick_box(&self, done: bool, side: f32) -> gpui::Div {
        let look = self.look;

        rounded_px(div(), side * 0.28)
            .size(px(side))
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center()
            .border_1()
            .border_color(rgb(if done { look.accent } else { look.ink3 }))
            .when(done, |this| {
                this.bg(rgb(look.accent)).child(self.icon(
                    "icons/check.svg",
                    side * 0.7,
                    look.on_accent,
                ))
            })
    }

    /// A row of a small menu.
    pub(super) fn menu_row(
        &self,
        id: impl Into<SharedString>,
        icon: Option<&'static str>,
        label: impl Into<SharedString>,
    ) -> gpui::Stateful<gpui::Div> {
        let look = self.look;

        rounded_px(div(), 6.)
            .id(id.into())
            .flex()
            .items_center()
            .flex_shrink_0()
            .gap_2()
            .h(px(28.))
            .px_2()
            .cursor_pointer()
            .text_size(px(13.))
            .font_weight(FontWeight::NORMAL)
            .text_color(rgb(look.ink))
            .hover(move |style| style.bg(rgba(look.selected)))
            .children(icon.map(|icon| self.icon(icon, 14., look.ink2)))
            .child(div().flex_1().min_w_0().truncate().child(label.into()))
    }

    /// A menu under the element it is a child of, over everything; a click beside it closes it.
    pub(super) fn popup(
        &self,
        id: &'static str,
        width: f32,
        rows: impl IntoIterator<Item = AnyElement>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        // The long one gets the room there is.
        let most = if id == "note-menu" {
            self.tall
        } else {
            self.tall.min(420.)
        };
        let menu = deferred(
            anchored().snap_to_window_with_margin(px(8.)).child(
                self.raised(10.)
                    .id(id)
                    .occlude()
                    .mt(px(4.))
                    .w(px(width))
                    .max_h(px(most))
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .p(px(5.))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_mouse_down_out(cx.listener(|this, event: &gpui::MouseDownEvent, _, cx| {
                        // In the menu beside it is not outside.
                        if !this.beside.get().contains(&event.position) {
                            this.close_popups();
                            cx.notify();
                        }
                    }))
                    .children(rows),
            ),
        )
        .with_priority(1);

        // Under all of the parent, wherever that puts its children.
        div()
            .absolute()
            .left_0()
            .top_full()
            .child(menu)
            .into_any_element()
    }

    /// Close the small menus of what is open: `false` when there were none.
    pub(super) fn close_popups(&mut self) -> bool {
        self.pop.take().is_some()
            || self.doc_mut().is_some_and(|doc| doc.open.take().is_some())
            || self.db_mut().is_some_and(super::database::Db::close_menu)
    }

    fn block_menu(&self, at: usize, has_text: bool, cx: &mut Context<Self>) -> AnyElement {
        type Act = fn(&mut Notebook, &mut Window, &mut Context<Notebook>);

        let acts: [(&'static str, &'static str, Act); 5] = [
            ("Duplicate", "icons/duplicate.svg", |this, window, cx| {
                this.copy_under(window, cx);
            }),
            ("Copy", "icons/copy.svg", |this, _, cx| this.copy_blocks(cx)),
            ("Move up", "icons/chevron-up.svg", |this, _, cx| {
                this.move_blocks(true, cx);
            }),
            ("Move down", "icons/chevron-down.svg", |this, _, cx| {
                this.move_blocks(false, cx);
            }),
            ("Delete", "icons/trash.svg", |this, window, cx| {
                this.drop_blocks(window, cx);
            }),
        ];
        let mut rows: Vec<AnyElement> = acts
            .into_iter()
            .map(|(label, icon, act)| {
                self.menu_row(label, Some(icon), label)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        if let Some(doc) = this.doc_mut() {
                            doc.open = None;
                            doc.picked = Some(doc.range().unwrap_or((at, at)));
                        }

                        act(this, window, cx);
                        cx.notify();
                    }))
                    .into_any_element()
            })
            .collect();

        if has_text {
            rows.push(self.menu_line());
            rows.extend(self.turn_rows(cx));
        }

        self.popup("block-menu", 200., rows, cx)
    }

    pub(super) fn menu_line(&self) -> AnyElement {
        div()
            .h(px(1.))
            .flex_shrink_0()
            .my(px(4.))
            .bg(rgba(self.look.line))
            .into_any_element()
    }

    fn turn_rows(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        TURNS
            .into_iter()
            .map(|(label, icon, kind)| {
                self.menu_row(label, Some(icon), label)
                    .on_click(cx.listener(move |this, _, window, cx| this.turn(&kind, window, cx)))
                    .into_any_element()
            })
            .collect()
    }

    /// The `+` and the grip left of a block.
    fn handle(
        &self,
        at: usize,
        (piece, group): (&Piece, &SharedString),
        open: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let look = self.look;
        let top = match piece.kind {
            Kind::Heading(1) => 6.,
            Kind::Heading(2) => 3.,
            Kind::Callout(_) | Kind::Code(_) | Kind::Table => 8.,
            _ => 1.,
        };
        let words = piece.area.read(cx).text();
        let ghost = SharedString::from(match words.trim() {
            "" => "Block".to_owned(),
            words => crate::support::text::first_chars(words, 40),
        });
        let small = |id: String, icon: &'static str| {
            rounded_px(div(), 5.)
                .id(SharedString::from(id))
                .size(px(22.))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(move |style| style.bg(rgba(look.fill2)))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(self.icon(icon, 14., look.ink3))
        };

        div()
            .absolute()
            .left(px(-50.))
            .top(px(top))
            .flex()
            .when(!open, |this| {
                this.invisible()
                    .group_hover(group.clone(), |style| style.visible())
            })
            .child(
                small(format!("block-add-{at}"), "icons/plus.svg").on_click(
                    cx.listener(move |this, _, window, cx| this.add_under(at, window, cx)),
                ),
            )
            .child(
                div()
                    .child(
                        small(format!("block-grip-{at}"), "icons/dots.svg")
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
                                }

                                cx.notify();
                            }))
                            .on_drag(Carried(at), move |_, _, _, cx| {
                                let ghost = Ghost(ghost.clone(), look.raise, look.ink);

                                cx.new(|_| ghost)
                            }),
                    )
                    .when(open, |this| {
                        this.child(self.block_menu(at, piece.kind.has_text(), cx))
                    }),
            )
            .into_any_element()
    }

    /// The document's blocks, with their handles.
    pub(super) fn page(&self, doc: &Doc, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let look = self.look;
        // Only what tells the numbers.
        let bare: Vec<Block> = doc
            .pieces
            .iter()
            .map(|piece| Block {
                kind: piece.kind.clone(),
                indent: piece.indent,
                ..Block::default()
            })
            .collect();
        let numbers = blocks::numbers(&bare);
        let range = doc.range();
        let fixed = self.is_fixed();
        // Only the paragraph written in is bright.
        let bright = (self.view.paragraph && !fixed).then(|| doc.at());
        let marked = self.form.as_ref().and_then(NoteForm::marked_at);
        let mut before: Option<&Kind> = None;
        let mut rows = Vec::with_capacity(doc.pieces.len());

        for (at, (piece, number)) in doc.pieces.iter().zip(numbers).enumerate() {
            let group = SharedString::from(format!("block-{at}"));
            let picked = range.is_some_and(|(first, last)| (first..=last).contains(&at));
            let space = match (&piece.kind, before) {
                (_, None) => 0.,
                (Kind::Heading(1), _) => 24.,
                (Kind::Heading(2), _) => 20.,
                (Kind::Heading(_), _) => 14.,
                (kind, Some(before)) if kind.is_list() && before.is_list() => 2.,
                _ => 8.,
            };

            before = Some(&piece.kind);
            rows.push(
                div()
                    .id(("block", at))
                    .group(group.clone())
                    .relative()
                    .flex_shrink_0()
                    .pt(px(space))
                    // Over the gutter too, so that the handle stays while the mouse goes there.
                    .ml(px(-GUTTER))
                    .pl(px(GUTTER))
                    .capture_any_mouse_down(cx.listener(move |this, _, _, cx| {
                        if let Some(doc) = this.doc_mut() {
                            doc.from = Some(at);

                            if doc.open.is_none() && doc.picked.take().is_some() {
                                cx.notify();
                            }
                        }
                    }))
                    .on_mouse_move(
                        cx.listener(move |this, event: &MouseMoveEvent, window, cx| {
                            let dragging = event.pressed_button == Some(MouseButton::Left)
                                && !cx.has_active_drag();
                            let from = this.doc().and_then(|doc| doc.from).filter(|_| dragging);

                            if let Some(from) = from
                                && (from != at
                                    || this.doc().is_some_and(|doc| doc.picked.is_some()))
                            {
                                this.pick(from, at, window, cx);
                            }
                        }),
                    )
                    .drag_over::<Carried>(move |style, _, _, _| style.bg(rgba(look.selected)))
                    .on_drop(cx.listener(move |this, carried: &Carried, _, cx| {
                        this.drag_block(carried.0, at, cx);
                    }))
                    .child(
                        rounded_px(div(), 6.)
                            .relative()
                            .w_full()
                            .when(picked, |this| this.bg(rgba(look.selected)))
                            .when(bright.is_some_and(|bright| bright != at), |this| {
                                this.opacity(0.32)
                            })
                            .when(!fixed, |this| {
                                this.child(self.handle(
                                    at,
                                    (piece, &group),
                                    doc.open == Some(Open::Block(at)),
                                    cx,
                                ))
                            })
                            .when(marked == Some(at), |this| {
                                this.child(
                                    div()
                                        .absolute()
                                        .left(px(-10.))
                                        .top(px(2.))
                                        .bottom(px(2.))
                                        .w(px(3.))
                                        .rounded_full()
                                        .bg(rgb(look.warn)),
                                )
                            })
                            .child(self.block(at, (piece, number), (doc, &group), window, cx)),
                    )
                    .into_any_element(),
            );
        }

        div()
            .flex_shrink_0()
            .w_full()
            .flex()
            .flex_col()
            .children(rows)
            .into_any_element()
    }

    /// The headings, to go to them.
    fn outline(&self, doc: &Doc, cx: &mut Context<Self>) -> AnyElement {
        let look = self.look;
        let rows: Vec<AnyElement> = doc
            .pieces
            .iter()
            .enumerate()
            .filter_map(|(at, piece)| {
                let Kind::Heading(level) = piece.kind else {
                    return None;
                };
                let title = piece.area.read(cx).text().to_owned();

                Some(
                    self.menu_row(format!("outline-{at}"), None, title)
                        .pl(px(8. + f32::from(level.min(4) - 1) * 12.))
                        .text_size(px(12.5))
                        .text_color(rgb(if level == 1 { look.ink } else { look.ink2 }))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            let top = this
                                .doc()
                                .and_then(|doc| doc.pieces.get(at))
                                .and_then(|piece| piece.area.read(cx).bounds());

                            this.enter(at, true, None, window, cx);

                            if let Some(bounds) = top {
                                this.scroll_note_to(bounds.top(), 0.08);
                            }
                        }))
                        .into_any_element(),
                )
            })
            .collect();
        let none = rows.is_empty();

        div()
            .id("outline")
            .w(px(210.))
            .h_full()
            .flex_shrink_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(px(1.))
            .px_2()
            .py_3()
            .border_r_1()
            .border_color(rgba(look.line))
            .child(self.dim("Outline").px_2().pb_2())
            .children(rows)
            .when(none, |this| {
                this.child(self.dim("Headings show up here").px_2())
            })
            .into_any_element()
    }

    /// Everything under the bar of an open document.
    pub(super) fn page_body(
        &self,
        form: &NoteForm,
        doc: &Doc,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let title = form.title.read(cx).text().to_owned();
        let sketch = self.sketch_of(form, cx);
        let references = self
            .view
            .references
            .then(|| self.references(form.id(), &title, cx))
            .flatten();
        let article = div()
            .w_full()
            .map(|this| match form.note.width {
                Width::Standard => this.max_w(px(PAGE + 2. * GUTTER)),
                Width::Wide => this.max_w(px(WIDE + 2. * GUTTER)),
                Width::Full => this,
            })
            .min_h_full()
            .flex()
            .flex_col()
            .px(px(GUTTER))
            .pt(px(34.))
            .pb_8()
            .child(div().flex_shrink_0().pb(px(14.)).child(form.title.clone()))
            .children(sketch.map(|sketch| div().pb_3().child(sketch)))
            .child(self.page(doc, window, cx))
            .children(references)
            // A click under the text goes on writing.
            .child(
                div()
                    .id("page-rest")
                    .flex_1()
                    .min_h(px(120.))
                    .cursor_text()
                    .on_click(cx.listener(|this, _, window, cx| this.write_on(window, cx))),
            );

        div()
            .flex_1()
            .min_h_0()
            .flex()
            .when(doc.outline, |this| this.child(self.outline(doc, cx)))
            .child(
                div()
                    .id("page-body")
                    .track_scroll(&self.note_scroll)
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .overflow_y_scroll()
                    .on_drop(cx.listener(|this, dropped: &ExternalPaths, window, cx| {
                        this.add_files(dropped.paths().to_vec(), window, cx);
                    }))
                    .child(div().min_h_full().flex().justify_center().child(article))
                    .when(self.typewriter, |this| {
                        this.child(div().h(self.note_scroll.bounds().size.height * 0.5))
                    }),
            )
            .into_any_element()
    }

    /// The toolbar over selected words.
    pub(super) fn words_bar(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let form = self.form.as_ref()?;
        let doc = form
            .doc
            .as_ref()
            .filter(|_| form.note.place != Place::Trash)?;
        let area = doc.field()?;
        let at = doc.at();
        let here = {
            let area = area.read(cx);

            // Not while the mouse still selects, and never without the words.
            (area.has_selection() && !area.is_selecting())
                .then(|| area.selection_point())
                .flatten()?
        };
        let kind = &doc.pieces.get(at)?.kind;

        if !area.focus_handle(cx).is_focused(window)
            || matches!(kind, Kind::Code(_) | Kind::Math)
            || !self.note_scroll.bounds().contains(&here)
        {
            return None;
        }

        let mark = |id: &'static str,
                    label: gpui::Div,
                    tip: &'static str,
                    mark: &'static str,
                    cx: &mut Context<Self>| {
            self.chip(id, false, label)
                .tooltip(crate::theme::tooltip(
                    tip,
                    (self.look.raise << 8) | 0xff,
                    self.look.ink,
                    self.look.line2,
                ))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.format(window, cx, |area, cx| area.toggle_mark(mark, cx));
                }))
        };
        let open = doc.open == Some(Open::Turn(at));
        let turn = (kind.has_text() && doc.spot(area.entity_id())?.1.is_none()).then(|| {
            let label = TURNS
                .iter()
                .find(|(_, _, other)| std::mem::discriminant(other) == std::mem::discriminant(kind))
                .map_or("Text", |(label, _, _)| *label);
            let label = match kind {
                Kind::Heading(level) => format!("Heading {level}"),
                _ => label.to_owned(),
            };

            div()
                .child(
                    self.chip("words-turn", open, format!("{label} \u{25be}"))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(doc) = this.doc_mut() {
                                doc.open = (!open).then_some(Open::Turn(at));
                            }

                            cx.notify();
                        })),
                )
                .when(open, |this| {
                    this.child(self.popup("turn", 190., self.turn_rows(cx), cx))
                })
        });
        let shell = self
            .raised(10.)
            .occlude()
            .flex()
            .items_center()
            .gap(px(1.))
            .p(px(4.))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());
        let comment = self
            .icon_button(
                "words-comment",
                "icons/comment.svg",
                "Comment on these words",
                false,
            )
            .on_click(cx.listener(|this, _, window, cx| this.remark_on_words(window, cx)));
        let place = |bar: gpui::Div| {
            deferred(
                anchored()
                    .position(here - point(px(12.), px(46.)))
                    .snap_to_window_with_margin(px(8.))
                    .child(bar),
            )
            .into_any_element()
        };

        if self.is_fixed() {
            return Some(place(shell.child(comment)));
        }

        let bar = shell
            .children(turn)
            .child(mark(
                "words-bold",
                div().font_weight(FontWeight::BOLD).child("B"),
                "Bold   Ctrl+B",
                "**",
                cx,
            ))
            .child(mark(
                "words-italic",
                div().italic().child("I"),
                "Italic   Ctrl+I",
                "*",
                cx,
            ))
            .child(mark(
                "words-strike",
                div().line_through().child("S"),
                "Strikethrough",
                "~~",
                cx,
            ))
            .child(mark(
                "words-code",
                div().font_family(crate::theme::MONO).child("<>"),
                "Code   Ctrl+E",
                "`",
                cx,
            ))
            .child(mark(
                "words-marker",
                div()
                    .px(px(3.))
                    .rounded(px(3.))
                    .bg(rgba(0xffd60a66))
                    .child("A"),
                "Highlight",
                "==",
                cx,
            ))
            .child(
                self.icon_button(
                    "words-link",
                    "icons/link.svg",
                    "Link to the address on the clipboard, else to the note of that name",
                    false,
                )
                .on_click(cx.listener(|this, _, window, cx| this.link_words(window, cx))),
            )
            .child(
                self.icon_button(
                    "words-plain",
                    "icons/clear-format.svg",
                    "Clear formatting",
                    false,
                )
                .on_click(cx.listener(|this, _, window, cx| {
                    this.format(window, cx, crate::text_area::TextArea::clear_marks);
                })),
            )
            .child(comment);

        Some(place(bar))
    }

    /// The button that shows the headings.
    pub(super) fn outline_button(&self, doc: &Doc, cx: &mut Context<Self>) -> AnyElement {
        self.icon_button("outline-toggle", "icons/list.svg", "Outline", doc.outline)
            .on_click(cx.listener(|this, _, _, cx| {
                if let Some(doc) = this.doc_mut() {
                    doc.outline = !doc.outline;
                }

                cx.notify();
            }))
            .into_any_element()
    }
}
