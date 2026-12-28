//! How a document looks: its blocks, its outline, and the toolbar over selected words. `grid`
//! draws tables, `picture` pictures, and `handle` what is left of each block.

use super::{
    Notebook,
    document::{Doc, Open, Piece},
    flow::{Flow, Plan},
    gathered::Dragged,
    notes::NoteForm,
};
use crate::theme::rounded_px;
use aujar_vault::notes::{
    Place, Width,
    blocks::{self, Block, Kind, Tone},
    layout::{self, Part},
    shape::Place as Stand,
};
use gpui::{
    AnyElement, ClipboardItem, Context, ExternalPaths, Focusable, FontWeight, MouseButton,
    MouseMoveEvent, SharedString, Window, anchored, deferred, div, point, prelude::*, px, relative,
    rgb, rgba,
};

/// The page's width, and the room left of it for the handles.
const PAGE: f32 = 780.;
const WIDE: f32 = 1040.;
const GUTTER: f32 = 58.;
/// In a small window, which has no room for them: their menu opens with the right button.
const SMALL_GUTTER: f32 = 20.;
/// Between the pictures of a grid.
const TILE_GAP: f32 = 6.;
const INDENT: f32 = 26.;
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
const TURNS: [(&str, &str, Kind); 13] = [
    ("Text", "icons/type.svg", Kind::Text),
    ("Heading 1", "icons/heading.svg", Kind::Heading(1)),
    ("Heading 2", "icons/heading.svg", Kind::Heading(2)),
    ("Heading 3", "icons/heading.svg", Kind::Heading(3)),
    ("Heading 4", "icons/heading.svg", Kind::Heading(4)),
    ("Heading 5", "icons/heading.svg", Kind::Heading(5)),
    ("Bulleted list", "icons/list.svg", Kind::Bullet),
    ("Numbered list", "icons/numbers.svg", Kind::Number(1)),
    ("To-do list", "icons/checklist.svg", Kind::Todo(false)),
    ("Quote", "icons/quote.svg", Kind::Quote),
    ("Callout", "icons/info.svg", Kind::Callout(Tone::Note)),
    ("Code", "icons/code.svg", Kind::Code(String::new())),
    ("Equation", "icons/sigma.svg", Kind::Math),
];

/// The same with a graph, whose kind no constant can hold.
pub(super) fn turns() -> impl Iterator<Item = (&'static str, &'static str, Kind)> {
    TURNS
        .into_iter()
        .chain([("Graph", "icons/trend.svg", super::plot::kind())])
}

/// A block carried with the mouse.
pub(super) struct Carried(pub(super) usize);

/// What the blocks of a page have in common while they are drawn.
struct Leaf<'a> {
    doc: &'a Doc,
    numbers: Vec<Option<u32>>,
    range: Option<(usize, usize)>,
    /// The only paragraph that is bright, when there is one.
    bright: Option<usize>,
    marked: Option<usize>,
    gutter: f32,
    handles: bool,
}

/// The room a block is in.
#[derive(Clone, Copy, PartialEq)]
enum Room {
    /// All of the page's width, or a column at its left.
    Page,
    /// Right of something else.
    Inside,
    /// A cell of a grid.
    Tile,
    /// As wide as the picture in it is to be.
    Picture,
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

    fn file_block(
        &self,
        at: usize,
        (piece, doc): (&Piece, &Doc),
        (picture, path): (bool, &str),
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let look = self.look;
        let here = self.picture_file(path);

        if picture && let Some(file) = here {
            return self.picture_block(at, (piece, doc), (file, path), cx);
        }

        let web = super::web_picture::is_web(path);
        let fetches = web && picture && !self.is_fixed();
        let link = path.to_owned();
        let title = piece.area.read(cx).text().to_owned();
        let open = cx.listener(move |this, _: &gpui::ClickEvent, window, cx| {
            if fetches {
                this.fetch_pictures(vec![link.clone()], cx);
            } else if web {
                this.open_address(&link, cx);
            } else {
                this.open_attachment(&link, (&title, None), window, cx);
            }
        });

        let name = piece.area.read(cx).text();
        let name = if name.trim().is_empty() {
            path.rsplit('/').next().unwrap_or(path).to_owned()
        } else {
            name.to_owned()
        };
        let about = match (&here, web) {
            _ if self.fetching.contains(path) => "Loading…".to_owned(),
            // Loading it by itself would tell its server that the note was opened.
            (_, true) if fetches => "On the web. Click to load it and keep it here".to_owned(),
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
            Kind::Text if super::plot::offers(piece.area.read(cx).text()) => div()
                .w_full()
                .flex()
                .child(area().flex_1().min_w_0())
                .child(self.plot_offer(at, cx))
                .into_any_element(),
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
            Kind::Code(language) if language == super::plot::CODE => {
                self.graph_block(at, piece, cx)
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
                .relative()
                .child(self.math_or_field(piece, window, cx))
                .when(super::plot::offers(piece.area.read(cx).text()), |this| {
                    this.child(
                        div()
                            .absolute()
                            .right(px(6.))
                            .top(px(6.))
                            .child(self.plot_offer(at, cx)),
                    )
                })
                .into_any_element(),
            Kind::Table => self.table_block(at, (piece, group), doc, window, cx),
            Kind::Rule => div()
                .w_full()
                .py(px(11.))
                .child(div().w_full().h(px(1.)).bg(rgba(look.line2)))
                .into_any_element(),
            Kind::File { picture, path } => self.file_block(at, (piece, doc), (*picture, path), cx),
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
        self.menu_row_if(id, icon, label, true)
    }

    /// One, dim while it can do nothing.
    pub(super) fn menu_row_if(
        &self,
        id: impl Into<SharedString>,
        icon: Option<&'static str>,
        label: impl Into<SharedString>,
        can: bool,
    ) -> gpui::Stateful<gpui::Div> {
        let color = self.look.ink2;

        self.menu_row_of(id, icon.map(|icon| (icon, color)), label, can)
    }

    /// One whose sign has a color of its own.
    pub(super) fn menu_row_colored(
        &self,
        id: impl Into<SharedString>,
        icon: (&'static str, u32),
        label: impl Into<SharedString>,
    ) -> gpui::Stateful<gpui::Div> {
        self.menu_row_of(id, Some(icon), label, true)
    }

    fn menu_row_of(
        &self,
        id: impl Into<SharedString>,
        icon: Option<(&'static str, u32)>,
        label: impl Into<SharedString>,
        can: bool,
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
            .text_size(px(13.))
            .font_weight(FontWeight::NORMAL)
            .text_color(rgb(if can { look.ink } else { look.ink3 }))
            .when(can, |this| {
                this.cursor_pointer()
                    .hover(move |style| style.bg(rgba(look.selected)))
            })
            .children(icon.map(|(icon, color)| self.icon(icon, 14., color)))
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
        let menu = deferred(
            anchored()
                .snap_to_window_with_margin(px(8.))
                .child(self.menu_box(id, width, rows, cx).mt(px(4.))),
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

    /// A menu at `place` in the window.
    pub(super) fn popup_at(
        &self,
        id: &'static str,
        width: f32,
        rows: impl IntoIterator<Item = AnyElement>,
        place: gpui::Point<gpui::Pixels>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        deferred(
            anchored()
                .position(place)
                .snap_to_window_with_margin(px(8.))
                .child(self.menu_box(id, width, rows, cx)),
        )
        .with_priority(1)
        .into_any_element()
    }

    fn menu_box(
        &self,
        id: &'static str,
        width: f32,
        rows: impl IntoIterator<Item = AnyElement>,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        // The long ones get the room there is.
        let most = if matches!(id, "note-menu" | "context-menu") {
            self.menu_tall
        } else {
            self.menu_tall.min(420.)
        };

        self.raised(10.)
            .id(id)
            .occlude()
            .w(px(width))
            .max_h(px(most))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .p(px(5.))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_down_out(cx.listener(|this, event: &gpui::MouseDownEvent, _, cx| {
                // In the menu beside it is not outside.
                if !this.beside.get().contains(&event.position)
                    && !this.further.get().contains(&event.position)
                {
                    this.close_popups();
                    cx.notify();
                }
            }))
            .children(rows)
    }

    /// Close the small menus of what is open: `false` when there were none.
    pub(super) fn close_popups(&mut self) -> bool {
        self.pop.take().is_some()
            || self.doc_mut().is_some_and(|doc| {
                doc.side = None;
                doc.open.take().is_some()
            })
            || self.db_mut().is_some_and(super::database::Db::close_menu)
    }

    pub(super) fn menu_line(&self) -> AnyElement {
        div()
            .h(px(1.))
            .flex_shrink_0()
            .my(px(4.))
            .bg(rgba(self.look.line))
            .into_any_element()
    }

    /// What a block can be turned into, with a tick at what it is.
    pub(super) fn turn_rows(&self, now: &Kind, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let look = self.look;

        turns()
            .map(|(label, icon, kind)| {
                let on = match (&kind, now) {
                    (Kind::Heading(level), Kind::Heading(other)) => level == other,
                    (Kind::Code(language), Kind::Code(other)) => {
                        (language == super::plot::CODE) == (other == super::plot::CODE)
                    }
                    (kind, now) => std::mem::discriminant(kind) == std::mem::discriminant(now),
                };
                let letters = super::handle::sign(&kind).err();
                let row = match letters {
                    // `H2` in the place of an icon.
                    Some(letters) => self.menu_row(label, None, "").child(
                        div()
                            .absolute()
                            .left(px(7.))
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(
                                div()
                                    .w(px(16.))
                                    .text_size(px(11.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(look.ink2))
                                    .child(letters),
                            )
                            .child(label),
                    ),
                    None => self.menu_row(label, Some(icon), label),
                };

                row.relative()
                    .when(on, |this| {
                        this.child(self.icon("icons/check.svg", 14., look.ink))
                    })
                    .on_click(cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();

                        if let Some(doc) = this.doc_mut() {
                            doc.side = None;
                            doc.open = None;
                        }

                        this.turn(&kind, window, cx);
                        cx.notify();
                    }))
                    .into_any_element()
            })
            .collect()
    }

    /// The document's blocks, with their handles.
    pub(super) fn page(&self, doc: &Doc, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let sticky = self.sticky.is_some();
        let small = self.is_small();
        let gutter = if sticky {
            super::sticky::GUTTER
        } else if small {
            SMALL_GUTTER
        } else {
            GUTTER
        };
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
        let hidden = doc.hidden();
        let leaf = Leaf {
            doc,
            numbers,
            range,
            bright,
            marked,
            gutter,
            handles: !fixed && !sticky && !small,
        };
        let mut before: Option<&Kind> = None;
        let mut rows = Vec::with_capacity(doc.pieces.len());
        let (mut under, mut over) = (Vec::new(), Vec::new());
        let space = |before: Option<&Kind>, at: usize| match (&doc.pieces[at].kind, before) {
            (_, None) => 0.,
            (Kind::Heading(1), _) => 24.,
            (Kind::Heading(2), _) => 20.,
            (Kind::Heading(_), _) => 14.,
            (kind, Some(before)) if kind.is_list() && before.is_list() => 2.,
            _ => 8.,
        };
        // The blocks of a part, each with the room over it.
        let flow = |all: &[usize], cx: &mut Context<Self>| -> Vec<super::flow::Laid> {
            all.iter()
                .enumerate()
                .map(|(index, at)| {
                    let before = index
                        .checked_sub(1)
                        .map(|index| &doc.pieces[all[index]].kind);
                    let row = self.page_row(*at, &leaf, Room::Inside, window, cx);

                    (row, space(before, *at))
                })
                .collect()
        };

        for part in self.parts(doc, &hidden) {
            let (row, first, last) = match part {
                Part::One(at) if self.is_loose(doc, at) => {
                    rows.push(self.loose_place(at, doc, cx));

                    let picture = self.loose(at, doc, cx);

                    if doc.pieces[at].shape.place == Stand::Behind {
                        under.extend(picture);
                    } else {
                        over.extend(picture);
                    }

                    continue;
                }
                Part::One(at) => (self.page_row(at, &leaf, Room::Page, window, cx), at, at),
                Part::Grid(count, all) => {
                    let tiles: Vec<AnyElement> = all
                        .iter()
                        .map(|at| self.page_row(*at, &leaf, Room::Tile, window, cx))
                        .collect();
                    let mut tiles = tiles.into_iter();
                    let count = usize::from(count);
                    let mut lines = Vec::new();

                    while tiles.len() > 0 {
                        let line: Vec<AnyElement> = tiles.by_ref().take(count).collect();
                        let gone = count - line.len();

                        lines.push(
                            div()
                                .w_full()
                                .flex()
                                .gap(px(TILE_GAP))
                                .children(
                                    line.into_iter()
                                        .map(|tile| div().flex_1().min_w_0().child(tile)),
                                )
                                // The last line keeps their size.
                                .children((0..gone).map(|_| div().flex_1().min_w_0())),
                        );
                    }

                    let grid = div()
                        .w_full()
                        .flex()
                        .flex_col()
                        .gap(px(TILE_GAP))
                        .children(lines)
                        .into_any_element();

                    (grid, all[0], all[all.len() - 1])
                }
                Part::Columns(count, all) => {
                    let flow = Flow {
                        plan: Plan::Columns(usize::from(count)),
                        blocks: flow(&all, cx),
                        at: all[0],
                        heights: doc.heights.clone(),
                    };

                    (flow.into_any_element(), all[0], all[all.len() - 1])
                }
                Part::Beside(at, all) => {
                    let shape = &doc.pieces[at].shape;
                    let share = match shape.share {
                        0 => layout::BESIDE_SHARE,
                        // Some room stays for the words.
                        share => share.min(75),
                    };
                    let mut blocks =
                        vec![(self.page_row(at, &leaf, Room::Picture, window, cx), 0.)];

                    blocks.extend(flow(&all, cx));

                    let flow = Flow {
                        plan: Plan::Beside {
                            left: shape.place == Stand::Left,
                            share: f32::from(share) / 100.,
                        },
                        blocks,
                        at,
                        heights: doc.heights.clone(),
                    };

                    (flow.into_any_element(), at, all[all.len() - 1])
                }
            };

            rows.push(
                div()
                    .flex_shrink_0()
                    .w_full()
                    .pt(px(space(before, first)))
                    .child(row)
                    .into_any_element(),
            );
            before = Some(&doc.pieces[last].kind);
        }

        div()
            .relative()
            .flex_shrink_0()
            .w_full()
            .flex()
            .flex_col()
            .child(Self::lay(doc, super::flow::PAGE))
            .children(under)
            .children(rows)
            .children(over)
            .into_any_element()
    }

    /// Whether the block at `at` is a picture over or under the words, on this page.
    fn is_loose(&self, doc: &Doc, at: usize) -> bool {
        let piece = &doc.pieces[at];

        piece.shape.place.is_loose()
            && self.sticky.is_none()
            && !self.is_small()
            && matches!(&piece.kind, Kind::File { picture: true, path } if self.picture_file(path).is_some())
    }

    /// The picture over or under the words, when it is known where its place in the text is.
    fn loose(&self, at: usize, doc: &Doc, cx: &mut Context<Self>) -> Option<AnyElement> {
        let piece = doc.pieces.get(at)?;
        let Kind::File { path, .. } = &piece.kind else {
            return None;
        };
        let file = self.picture_file(path)?;
        let shape = &piece.shape;
        let top = *doc.heights.borrow().get(&at)?;
        let share = match shape.share {
            0 => layout::LOOSE_SHARE,
            share => share,
        };

        Some(
            div()
                .id(("loose", at))
                .absolute()
                .left(relative(f32::from(shape.spot.0) / 1000.))
                .top(top + px(shape.spot.1 as f32))
                .w(relative(f32::from(share) / 100.))
                // Words under it are not for the mouse.
                .when(shape.place == Stand::Front, |this| {
                    this.block_mouse_except_scroll()
                })
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |this, event, window, cx| {
                        this.open_context(at, None, event, window, cx);
                    }),
                )
                .child(self.picture_filling(at, (piece, doc), (file, path), cx))
                .into_any_element(),
        )
    }

    /// One block with its handle, and what the mouse does to it.
    fn page_row(
        &self,
        at: usize,
        leaf: &Leaf,
        room: Room,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let look = self.look;
        let doc = leaf.doc;
        let piece = &doc.pieces[at];
        let number = leaf.numbers.get(at).copied().flatten();
        let (range, bright, marked) = (leaf.range, leaf.bright, leaf.marked);
        // Between columns there is less room for the handle than at the page's edge.
        let gutter = match room {
            Room::Page => leaf.gutter,
            Room::Inside => leaf.gutter.min(super::flow::GAP - 4.),
            Room::Tile | Room::Picture => 0.,
        };
        // A list item knows itself how far in it is.
        let further = if piece.kind.is_list() {
            0.
        } else {
            f32::from(piece.indent) * INDENT
        };
        let group = SharedString::from(format!("block-{at}"));
        let picked = range.is_some_and(|(first, last)| (first..=last).contains(&at));
        let picture = matches!(piece.kind, Kind::File { picture: true, .. });
        let file = match &piece.kind {
            Kind::File {
                picture: true,
                path,
            } => self.picture_file(path).map(|file| (file, path.as_str())),
            _ => None,
        };
        let inner = match (room, file) {
            (Room::Tile, Some(file)) => self.picture_tile(at, (piece, doc), file, cx),
            (Room::Picture, Some(file)) => self.picture_filling(at, (piece, doc), file, cx),
            _ => self.block(at, (piece, number), (doc, &group), window, cx),
        };
        let handle = leaf.handles.then(|| {
            let handle = self.handle(at, (piece, &group), doc, window, cx);

            // Over a picture that has nothing left of it.
            if gutter == 0. {
                div()
                    .absolute()
                    .left(px(56.))
                    .top(px(6.))
                    .size_0()
                    .child(handle)
                    .into_any_element()
            } else {
                handle
            }
        });

        div()
            .id(("block", at))
            .group(group.clone())
            .relative()
            .flex_shrink_0()
            // Over the gutter too, so that the handle stays while the mouse goes there.
            .ml(px(-gutter))
            .pl(px(gutter + further))
            .capture_any_mouse_down(cx.listener(
                move |this, event: &gpui::MouseDownEvent, _, cx| {
                    // The menu of a right click is for what is picked.
                    if let Some(doc) = this
                        .doc_mut()
                        .filter(|_| event.button != MouseButton::Right)
                    {
                        doc.from = Some(at);
                        doc.again = doc.picked == Some((at, at));

                        // With Shift more of them are picked.
                        if !event.modifiers.shift
                            && doc.open.is_none()
                            && doc.cells.take().is_some()
                        {
                            cx.notify();
                        }

                        if doc.open.is_none() && doc.picked.take().is_some() {
                            cx.notify();
                        }
                    }
                },
            ))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, event, window, cx| {
                    this.open_context(at, None, event, window, cx);
                }),
            )
            .on_mouse_move(
                cx.listener(move |this, event: &MouseMoveEvent, window, cx| {
                    let dragging = event.pressed_button == Some(MouseButton::Left)
                        && !cx.has_active_drag()
                        && this.grab.is_none();
                    let from = this.doc().and_then(|doc| doc.from).filter(|_| dragging);

                    if let Some(from) = from
                        && (from != at || this.doc().is_some_and(|doc| doc.picked.is_some()))
                    {
                        this.pick(from, at, window, cx);
                    }
                }),
            )
            .drag_over::<Carried>(move |style, _, _, _| style.bg(rgba(look.selected)))
            .on_drop(cx.listener(move |this, carried: &Carried, _, cx| {
                this.drag_block(carried.0, at, cx);
            }))
            .drag_over::<Dragged>(move |style, _, _, _| style.bg(rgba(look.selected)))
            .on_drop(cx.listener(move |this, dragged: &Dragged, window, cx| {
                this.put_clip(&dragged.0, Some(at), window, cx);
            }))
            .child(
                rounded_px(div(), 6.)
                    .relative()
                    .w_full()
                    // A picture alone has a frame instead.
                    .when(picked && !(picture && range == Some((at, at))), |this| {
                        this.bg(rgba(look.selected))
                    })
                    .when(bright.is_some_and(|bright| bright != at), |this| {
                        this.opacity(0.32)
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
                    .child(inner)
                    .children(handle),
            )
            .into_any_element()
    }

    /// The headings left of the page, to go to them. Closed, only a sign to open it.
    fn outline(&self, form: &NoteForm, doc: &Doc, cx: &mut Context<Self>) -> Option<AnyElement> {
        let look = self.look;
        let headings: Vec<(usize, u8)> = doc
            .pieces
            .iter()
            .enumerate()
            .filter_map(|(at, piece)| match piece.kind {
                Kind::Heading(level) => Some((at, level)),
                _ => None,
            })
            .collect();

        if headings.is_empty() {
            return None;
        }

        let toggle = |icon: &'static str, tip: &'static str, cx: &mut Context<Self>| {
            self.icon_button("outline-toggle", icon, tip, false)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.outlined = !this.outlined;
                    cx.notify();
                }))
        };

        if !self.outlined {
            return Some(
                div()
                    .absolute()
                    .left(px(8.))
                    .top(px(12.))
                    .child(toggle("icons/outline.svg", "Outline", cx))
                    .into_any_element(),
            );
        }

        // Where the page is now: the last heading over its upper part.
        let page = self.note_scroll.bounds();
        let line = page.top() + page.size.height * 0.2;
        let here = headings
            .iter()
            .rev()
            .find(|(at, _)| {
                doc.pieces[*at]
                    .area
                    .read(cx)
                    .bounds()
                    .is_some_and(|bounds| bounds.top() <= line)
            })
            .map(|(at, _)| *at);
        let highest = headings.iter().map(|(_, level)| *level).min().unwrap_or(1);
        let rows: Vec<AnyElement> = headings
            .into_iter()
            .map(|(at, level)| {
                let title = crate::text_area::without_marks(doc.pieces[at].area.read(cx).text());
                let on = here == Some(at);

                self.menu_row(format!("outline-{at}"), None, title)
                    .pl(px(8. + f32::from((level - highest).min(4)) * 12.))
                    .text_size(px(12.5))
                    .text_color(rgb(if on { look.ink } else { look.ink2 }))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        if let Some(doc) = this.doc_mut() {
                            doc.reveal(at);
                        }

                        let top = this
                            .doc()
                            .and_then(|doc| doc.pieces.get(at))
                            .and_then(|piece| piece.area.read(cx).bounds());

                        if !this.is_fixed() {
                            this.enter(at, true, None, window, cx);
                        }

                        if let Some(bounds) = top {
                            this.scroll_note_to(bounds.top(), 0.08);
                        }

                        cx.notify();
                    }))
                    .into_any_element()
            })
            .collect();
        let title = form.title.read(cx).text().trim().to_owned();

        Some(
            div()
                .w(px(230.))
                .h_full()
                .flex_shrink_0()
                .flex()
                .flex_col()
                .pl(px(8.))
                .pt(px(12.))
                .child(toggle("icons/chevrons-left.svg", "Close the outline", cx))
                .child(
                    div()
                        .id("outline")
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scroll()
                        .flex()
                        .flex_col()
                        .gap(px(1.))
                        .pt(px(8.))
                        .pb_4()
                        .when(!title.is_empty(), |this| {
                            this.child(
                                self.menu_row("outline-title", None, title)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.note_scroll.set_offset(point(px(0.), px(0.)));
                                        cx.notify();
                                    })),
                            )
                        })
                        .children(rows),
                )
                .into_any_element(),
        )
    }

    /// Everything under the bar of an open document.
    pub(super) fn page_body(
        &self,
        form: &NoteForm,
        doc: &Doc,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let small = self.is_small();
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
            .px(px(if small { SMALL_GUTTER } else { GUTTER }))
            .pt(px(if small { 18. } else { 34. }))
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
            .relative()
            .flex()
            .children(
                self.outline(form, doc, cx)
                    .filter(|_| self.outlined && !small),
            )
            .child(
                div()
                    .id("page-body")
                    .track_scroll(&self.note_scroll)
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .overflow_y_scroll()
                    // The toolbars over a table or a picture go by where that was drawn last.
                    .on_scroll(cx.listener(|_, _: &gpui::ScrollEvent, window, cx| {
                        cx.on_next_frame(window, |_, _, cx| cx.notify());
                    }))
                    .on_drop(cx.listener(|this, dropped: &ExternalPaths, window, cx| {
                        this.add_files(dropped.paths().to_vec(), window, cx);
                    }))
                    .on_drop(cx.listener(|this, dragged: &Dragged, window, cx| {
                        this.put_clip(&dragged.0, Some(this.last_block()), window, cx);
                    }))
                    .child(div().min_h_full().flex().justify_center().child(article))
                    .when(self.typewriter, |this| {
                        this.child(div().h(self.note_scroll.bounds().size.height * 0.5))
                    }),
            )
            // Over the page, which goes under it.
            .children(
                self.outline(form, doc, cx)
                    .filter(|_| !self.outlined && !small),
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

        let look = self.look;
        let under = self
            .chip("words-under", false, div().underline().child("U"))
            .tooltip(look.tip("Underline   Ctrl+U\nMarkdown: <u>text</u>"))
            .on_click(cx.listener(|this, _, window, cx| {
                this.format(window, cx, |area, cx| {
                    area.toggle_mark_around("<u>", "</u>", cx);
                });
            }));
        let mark = |id: &'static str,
                    label: gpui::Div,
                    tip: &'static str,
                    mark: &'static str,
                    cx: &mut Context<Self>| {
            self.chip(id, false, label)
                .tooltip(look.tip(tip))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.format(window, cx, |area, cx| area.toggle_mark(mark, cx));
                }))
        };
        let open = doc.open == Some(Open::Turn(at));
        let turn = (kind.has_text() && doc.spot(area.entity_id())?.1.is_none()).then(|| {
            let sign = match super::handle::sign(kind) {
                Ok(icon) => self.icon(icon, 15., look.ink2).into_any_element(),
                Err(letters) => letters.into_any_element(),
            };

            div()
                .child(
                    self.chip(
                        "words-turn",
                        open,
                        div()
                            .flex()
                            .items_center()
                            .gap(px(3.))
                            .child(sign)
                            .child(self.icon("icons/chevron-down.svg", 12., look.ink3)),
                    )
                    .when(!open, |this| this.tooltip(look.tip("Turn into")))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(doc) = this.doc_mut() {
                            doc.open = (!open).then_some(Open::Turn(at));
                        }

                        cx.notify();
                    })),
                )
                .when(open, |this| {
                    this.child(self.popup("turn", 200., self.turn_rows(kind, cx), cx))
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

        let turns = turn.is_some();
        let sides = kind.can_align().then(|| {
            use aujar_vault::notes::shape::Align;

            let now = doc.pieces[at].shape.align;

            div()
                .flex()
                .items_center()
                .gap(px(1.))
                .child(self.separator())
                .children(
                    [
                        (
                            "words-left",
                            "icons/align-left.svg",
                            "Left   Ctrl+Shift+L",
                            Align::Left,
                        ),
                        (
                            "words-center",
                            "icons/align-center.svg",
                            "Center   Ctrl+Shift+E",
                            Align::Center,
                        ),
                        (
                            "words-right",
                            "icons/align-right.svg",
                            "Right   Ctrl+Shift+R",
                            Align::Right,
                        ),
                    ]
                    .map(|(id, icon, tip, align)| {
                        let on = now == align || now == Align::Auto && align == Align::Left;

                        self.icon_button(id, icon, tip, on).on_click(cx.listener(
                            move |this, _, _, cx| {
                                this.align_blocks(at..at + 1, align, cx);
                            },
                        ))
                    }),
                )
        });
        let bar = shell
            .children(turn)
            .when(turns, |this| this.child(self.separator()))
            .child(mark(
                "words-bold",
                div().font_weight(FontWeight::BOLD).child("B"),
                "Bold   Ctrl+B\nMarkdown: **text**",
                "**",
                cx,
            ))
            .child(mark(
                "words-strike",
                div().line_through().child("S"),
                "Strikethrough   Ctrl+Shift+X\nMarkdown: ~~text~~",
                "~~",
                cx,
            ))
            .child(mark(
                "words-italic",
                div().italic().child("I"),
                "Italic   Ctrl+I\nMarkdown: *text*",
                "*",
                cx,
            ))
            .child(under)
            .child(
                self.icon_button(
                    "words-link",
                    "icons/link.svg",
                    "Link\nTo the address on the clipboard, else to the note of that name",
                    false,
                )
                .on_click(cx.listener(|this, _, window, cx| this.link_words(window, cx))),
            )
            .child(
                self.icon_button(
                    "words-code",
                    "icons/code.svg",
                    "Code   Ctrl+E\nMarkdown: `text`",
                    false,
                )
                .on_click(cx.listener(|this, _, window, cx| {
                    this.format(window, cx, |area, cx| area.toggle_mark("`", cx));
                })),
            )
            .child(mark(
                "words-math",
                div().italic().child("fx"),
                "Formula\nMarkdown: $x^2$",
                "$",
                cx,
            ))
            .child(self.separator())
            .child(mark(
                "words-marker",
                div()
                    .px(px(3.))
                    .rounded(px(3.))
                    .bg(rgba(0xffd60a66))
                    .child("A"),
                "Highlight\nMarkdown: ==text==",
                "==",
                cx,
            ))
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
            .children(sides)
            .child(self.separator())
            .when(turns, |this| {
                this.child(
                    self.icon_button("words-block", "icons/grid.svg", "This block\u{2026}", false)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.pick(at, at, window, cx);

                            if let Some(doc) = this.doc_mut() {
                                doc.open = Some(Open::Block(at));
                            }

                            cx.notify();
                        })),
                )
            })
            .child(comment);

        Some(place(bar))
    }
}
