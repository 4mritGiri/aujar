//! Blocks that are not simply one under the other: columns as in a newspaper, and words beside a
//! picture. How high such a part is depends on how the words break, which is only known when it
//! is drawn; until the next frame it has the height it had before.

use super::{
    Grab, Notebook,
    document::{Doc, Open},
    handle::Side,
};
use aujar_vault::notes::{
    blocks::Kind,
    layout::{self, Part},
    shape::{Place, Shape},
};
use gpui::{
    AnyElement, App, AvailableSpace, Bounds, Context, Element, ElementId, GlobalElementId,
    InspectorElementId, LayoutId, MouseDownEvent, Pixels, Point, Style, Window, canvas, div, point,
    prelude::*, px, relative, rgba, size,
};
use std::{cell::RefCell, collections::HashMap, ops::Range, rc::Rc};

/// Between columns: room for the handle of the block at the right.
pub(super) const GAP: f32 = 34.;
/// Between a picture and the words beside it.
const BESIDE_GAP: f32 = 26.;
/// Under a page of less than this nothing stands beside something else.
pub(super) const LEAST: f32 = 460.;

/// How high the parts were the last time and, for a loose picture, how far down the page its
/// place in the text is. Each by its first block.
pub(super) type Heights = Rc<RefCell<HashMap<usize, Pixels>>>;

#[derive(Clone, Copy)]
pub(super) enum Plan {
    Columns(usize),
    /// The first part is the picture, which takes so much of the width.
    Beside {
        left: bool,
        share: f32,
    },
}

/// A block, and the room over it.
pub(super) type Laid = (AnyElement, f32);

pub(super) struct Flow {
    pub(super) plan: Plan,
    pub(super) blocks: Vec<Laid>,
    pub(super) at: usize,
    pub(super) heights: Heights,
}

fn keep(heights: &Heights, at: usize, height: Pixels, window: &Window) {
    let before = heights.borrow_mut().insert(at, height);

    if before.is_none_or(|before| (before - height).abs() > px(0.5)) {
        window.request_animation_frame();
    }
}

impl Flow {
    /// `block` made `width` wide, and how high it is then.
    fn measured(
        block: AnyElement,
        width: Pixels,
        window: &mut Window,
        cx: &mut App,
    ) -> (AnyElement, Pixels) {
        let mut block = div().w(width).child(block).into_any_element();
        let size = block.layout_as_root(
            size(AvailableSpace::Definite(width), AvailableSpace::MinContent),
            window,
            cx,
        );

        (block, size.height)
    }

    fn columns(
        blocks: Vec<Laid>,
        count: usize,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut App,
    ) -> (Vec<AnyElement>, Pixels) {
        let width = (bounds.size.width - px(GAP) * (count - 1) as f32) / count as f32;
        let measured: Vec<(AnyElement, Pixels, Pixels)> = blocks
            .into_iter()
            .map(|(block, space)| {
                let (block, height) = Self::measured(block, width, window, cx);

                (block, height, px(space))
            })
            .collect();
        let heights: Vec<f32> = measured
            .iter()
            .map(|(_, height, space)| f32::from(*height + *space))
            .collect();
        let ends = layout::balance(&heights, count);
        let (mut column, mut y, mut highest) = (0, px(0.), px(0.));
        let mut placed = Vec::with_capacity(measured.len());

        for (at, (mut block, height, space)) in measured.into_iter().enumerate() {
            while ends.get(column).is_some_and(|end| at >= *end) {
                column += 1;
                y = px(0.);
            }

            // Every column begins at the top.
            if y > px(0.) {
                y += space;
            }

            let x = (width + px(GAP)) * column as f32;

            block.prepaint_at(bounds.origin + point(x, y), window, cx);
            placed.push(block);
            y += height;
            highest = highest.max(y);
        }

        (placed, highest)
    }

    fn beside(
        blocks: Vec<Laid>,
        (left, share): (bool, f32),
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut App,
    ) -> (Vec<AnyElement>, Pixels) {
        let whole = bounds.size.width;
        let wide = whole * share;
        let rest = whole - wide - px(BESIDE_GAP);
        let mut placed = Vec::with_capacity(blocks.len());
        let (mut low, mut y) = (px(0.), px(0.));

        for (index, (block, space)) in blocks.into_iter().enumerate() {
            if index == 0 {
                let (mut picture, height) = Self::measured(block, wide, window, cx);
                let x = if left { px(0.) } else { whole - wide };

                picture.prepaint_at(bounds.origin + point(x, px(0.)), window, cx);
                placed.push(picture);
                low = height;
                continue;
            }

            if y > px(0.) {
                y += px(space);
            }

            // What begins under the picture has all of the page.
            let under = y + px(12.) > low;

            if under {
                y = y.max(low + px(8.));
            }

            let (x, width) = match (under, left) {
                (true, _) => (px(0.), whole),
                (false, true) => (whole - rest, rest),
                (false, false) => (px(0.), rest),
            };
            let (mut block, height) = Self::measured(block, width, window, cx);

            block.prepaint_at(bounds.origin + point(x, y), window, cx);
            placed.push(block);
            y += height;
        }

        (placed, low.max(y))
    }
}

impl Element for Flow {
    type RequestLayoutState = ();
    type PrepaintState = Vec<AnyElement>;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let mut style = Style::default();
        let height = self.heights.borrow().get(&self.at).copied();

        style.size.width = relative(1.).into();
        style.size.height = height.unwrap_or(px(200.)).into();
        style.flex_shrink = 0.;

        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Vec<AnyElement> {
        let blocks = std::mem::take(&mut self.blocks);
        let (placed, height) = match self.plan {
            Plan::Columns(count) => Self::columns(blocks, count.max(1), bounds, window, cx),
            Plan::Beside { left, share } => Self::beside(blocks, (left, share), bounds, window, cx),
        };

        keep(&self.heights, self.at, height, window);
        placed
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        blocks: &mut Vec<AnyElement>,
        window: &mut Window,
        cx: &mut App,
    ) {
        for block in blocks {
            block.paint(window, cx);
        }
    }
}

/// What a row of the menu does.
type Act = Box<dyn Fn(&mut Notebook, &mut Context<Notebook>)>;

/// Where a loose picture is that the mouse moves.
#[derive(Debug, Clone, Copy)]
pub(super) struct Loose {
    pub(super) at: usize,
    pub(super) from: Point<Pixels>,
    pub(super) spot: (i16, i32),
    pub(super) page: f32,
}

/// The page itself, among what [`Doc::laid`] keeps.
pub(super) const PAGE: (usize, bool, usize) = (usize::MAX, true, 0);

impl Notebook {
    /// The place of a loose picture in the text: nothing to see but a sign at the right edge, as
    /// the picture itself can be under words and out of reach.
    pub(super) fn loose_place(&self, at: usize, doc: &Doc, cx: &mut Context<Self>) -> AnyElement {
        let laid = doc.laid.clone();
        let heights = doc.heights.clone();
        let look = self.look;
        // Several at one place have their signs beside each other.
        let before = doc.pieces[..at]
            .iter()
            .rev()
            .take_while(|piece| piece.shape.place.is_loose())
            .count();

        div()
            .relative()
            .flex_shrink_0()
            .w_full()
            .h(px(0.))
            .child(
                canvas(
                    move |bounds, window, _| {
                        let top = laid.borrow().get(&PAGE).map(|page| page.top());

                        if let Some(top) = top {
                            keep(&heights, at, bounds.top() - top, window);
                        }
                    },
                    |_, (), _, _| (),
                )
                .absolute()
                .inset_0(),
            )
            .when(!self.is_fixed(), |this| {
                this.child(
                    div()
                        .absolute()
                        .left_full()
                        .ml(px(4.))
                        .top(px(2. + 28. * before as f32))
                        .child(
                            self.icon_button(
                                gpui::SharedString::from(format!("loose-{at}")),
                                "icons/image.svg",
                                "A picture that stands here in the text. Click to pick it",
                                doc.picked == Some((at, at)),
                            )
                            .text_color(rgba(look.fill2))
                            .on_click(cx.listener(
                                move |this, _, window, cx| {
                                    this.pick(at, at, window, cx);
                                },
                            )),
                        ),
                )
            })
            .into_any_element()
    }

    /// Take hold of a loose picture, to put it elsewhere.
    pub(super) fn grab_loose(
        &mut self,
        at: usize,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((spot, page)) = self.doc().and_then(|doc| {
            let page = doc.laid.borrow().get(&PAGE)?.size.width;

            Some((doc.pieces.get(at)?.shape.spot, f32::from(page)))
        }) else {
            return;
        };

        self.pick(at, at, window, cx);
        self.grab = Some(Grab::Loose(Loose {
            at,
            from: event.position,
            spot,
            page,
        }));
    }

    pub(super) fn move_loose(&mut self, held: Loose, to: Point<Pixels>) {
        let across = f32::from(to.x - held.from.x) / held.page.max(1.) * 1000.;
        let down = f32::from(to.y - held.from.y);

        if let Some(piece) = self.doc_mut().and_then(|doc| doc.pieces.get_mut(held.at)) {
            // Some of it always stays on the page.
            piece.shape.spot = (
                (f32::from(held.spot.0) + across).round().clamp(-200., 950.) as i16,
                held.spot.1.saturating_add(down.round() as i32),
            );
        }
    }

    // ---- What the menu does ----------------------------------------------------------------

    /// The blocks the menu is for.
    fn arranged(&self, at: usize) -> Range<usize> {
        self.doc()
            .and_then(Doc::range)
            .filter(|(first, last)| (*first..=*last).contains(&at))
            .map_or(at..at + 1, |(first, last)| first..last + 1)
    }

    /// The pictures to put in rows: those picked, or the one with all next to it.
    fn row_of(&self, at: usize) -> Range<usize> {
        let range = self.arranged(at);

        match self.doc() {
            Some(doc) if range.len() == 1 => {
                layout::neighbours(doc.pieces.iter().map(|piece| &piece.kind), at)
            }
            _ => range,
        }
    }

    /// The blocks to put in columns: those picked. For one alone, the columns it is in, or all
    /// that is under the same heading.
    fn columns_of(&self, at: usize) -> Range<usize> {
        let range = self.arranged(at);
        let Some(doc) = self.doc().filter(|_| range.len() == 1) else {
            return range;
        };
        let Some(piece) = doc.pieces.get(at) else {
            return range;
        };
        let same: &dyn Fn(usize) -> bool = if piece.shape.columns > 1 {
            &|at| doc.pieces[at].shape.columns == piece.shape.columns
        } else {
            &|at| !matches!(doc.pieces[at].kind, Kind::Heading(1 | 2))
        };
        // From a heading on, what is under it.
        let at = if matches!(piece.kind, Kind::Heading(1 | 2)) && at + 1 < doc.pieces.len() {
            at + 1
        } else {
            at
        };
        let start = (0..at).rev().take_while(|at| same(*at)).count();
        let end = (at + 1..doc.pieces.len())
            .take_while(|at| same(*at))
            .count();

        at - start..at + 1 + end
    }

    fn arrange(
        &mut self,
        range: Range<usize>,
        change: impl Fn(&Kind, &mut Shape),
        cx: &mut Context<Self>,
    ) {
        if let Some(doc) = self.doc_mut() {
            for piece in doc.pieces.iter_mut().take(range.end).skip(range.start) {
                change(&piece.kind, &mut piece.shape);
            }
        }

        self.doc_changed(None, cx);
        cx.notify();
    }

    /// How the blocks picked, or the one at `at`, stand beside others.
    pub(super) fn arrange_rows(&self, at: usize, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(doc) = self.doc() else {
            return Vec::new();
        };
        let Some(piece) = doc.pieces.get(at) else {
            return Vec::new();
        };
        let look = self.look;
        let shape = &piece.shape;
        let one = self.arranged(at).len() == 1;
        let picture = layout::is_picture(&piece.kind);
        let row = self.row_of(at);
        let pictures = doc.pieces[row.clone()]
            .iter()
            .filter(|piece| layout::is_picture(&piece.kind))
            .count();
        let line = |label: &'static str,
                    icon: &'static str,
                    on: bool,
                    act: Act,
                    cx: &mut Context<Self>| {
            self.menu_row(label, Some(icon), label)
                .when(on, |this| this.bg(rgba(look.selected)))
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    // It stays open, to see what it did.
                    act(this, cx);
                }))
                .into_any_element()
        };
        let mut rows = Vec::new();

        if picture && one {
            for (label, icon, place) in [
                ("On its own lines", "icons/image.svg", Place::Line),
                ("Left of the text", "icons/picture-left.svg", Place::Left),
                ("Right of the text", "icons/picture-right.svg", Place::Right),
                ("In front of the text", "icons/to-front.svg", Place::Front),
                ("Behind the text", "icons/to-back.svg", Place::Behind),
            ] {
                let on = shape.place == place && shape.in_row < 2;

                rows.push(line(
                    label,
                    icon,
                    on,
                    Box::new(move |this, cx| {
                        this.arrange(
                            at..at + 1,
                            |_, shape| {
                                // Loose, it begins about where it was.
                                if place.is_loose() && !shape.place.is_loose() {
                                    shape.spot = (300, 0);
                                }

                                shape.place = place;
                                shape.in_row = 0;
                            },
                            cx,
                        );
                    }),
                    cx,
                ));
            }
        }

        if pictures > 1 {
            if !rows.is_empty() {
                rows.push(self.menu_line());
            }

            for (label, icon, count) in [
                ("Pictures one by one", "icons/square.svg", 0),
                ("Two in a row", "icons/grid.svg", 2),
                ("Three in a row", "icons/grid.svg", 3),
                ("Four in a row", "icons/grid.svg", 4),
            ] {
                let row = row.clone();

                rows.push(line(
                    label,
                    icon,
                    count > 1 && shape.in_row == count,
                    Box::new(move |this, cx| {
                        this.arrange(
                            row.clone(),
                            |kind, shape| layout::set_row((kind, shape), count),
                            cx,
                        );
                    }),
                    cx,
                ));
            }
        }

        if !rows.is_empty() {
            rows.push(self.menu_line());
        }

        for (label, icon, count) in [
            ("One column", "icons/align-left.svg", 0),
            ("Two columns", "icons/columns.svg", 2),
            ("Three columns", "icons/columns.svg", 3),
        ] {
            rows.push(line(
                label,
                icon,
                shape.columns == count,
                Box::new(move |this, cx| {
                    let range = this.columns_of(at);

                    this.arrange(range, |_, shape| shape.columns = count, cx);
                }),
                cx,
            ));
        }

        rows
    }

    /// The row of a block's menu that opens the choices.
    pub(super) fn arrange_beside(
        &self,
        at: usize,
        side: Option<Side>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.beside_row(
            ("Arrange", "icons/columns.svg", Side::Arrange),
            side,
            |this, cx| {
                div()
                    .w(px(210.))
                    .flex()
                    .flex_col()
                    .children(this.arrange_rows(at, cx))
                    .into_any_element()
            },
            cx,
        )
    }

    /// Open the choices alone, from the toolbar over a picture.
    pub(super) fn open_arrange(&mut self, at: usize, place: Point<Pixels>, cx: &mut Context<Self>) {
        if let Some(doc) = self.doc_mut() {
            doc.side = None;
            doc.open = Some(Open::Arrange);
            doc.clicked = Some(super::context::Clicked {
                at,
                cell: None,
                place,
            });
        }

        cx.notify();
    }

    /// The parts of the page, of the blocks that are seen.
    pub(super) fn parts(&self, doc: &Doc, hidden: &[bool]) -> Vec<Part> {
        let page = doc.laid.borrow().get(&PAGE).map(|page| page.size.width);
        let narrow =
            self.is_small() || self.sticky.is_some() || page.is_some_and(|width| width < px(LEAST));

        layout::parts(
            doc.pieces
                .iter()
                .enumerate()
                .filter(|(at, _)| !hidden[*at])
                .map(|(at, piece)| (at, &piece.kind, &piece.shape)),
            narrow,
        )
    }
}
