//! A picture in a document: its frame with handles to make it larger or smaller, and the
//! toolbar over it. `viewer` shows it over all of the window.

use super::{
    Grab, Notebook,
    document::{Doc, Piece},
};
use aujar_vault::notes::{
    blocks::Kind,
    shape::{self, Align, Place, Shape},
};
use gpui::{
    AnyElement, Context, CursorStyle, MouseButton, MouseDownEvent, ObjectFit, SharedString,
    StyledImage, Window, anchored, deferred, div, img, point, prelude::*, px, relative, rgb, rgba,
};
use std::path::PathBuf;

/// Pictures without a size of their own are at most this high.
const HIGHEST: f32 = 520.;
/// The handles at the corners.
const HANDLE: f32 = 11.;
/// How wide one of a grid is for its height.
const TILE: f32 = 4. / 3.;

impl Notebook {
    pub(super) fn picture_block(
        &self,
        at: usize,
        (piece, doc): (&Piece, &Doc),
        (file, path): (PathBuf, &str),
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let shape = &piece.shape;
        // As it was laid out the last time.
        let page = doc
            .laid
            .borrow()
            .get(&(at, true, 0))
            .map(|page| f32::from(page.size.width));
        let size = self.shape_of(&file);
        let image = match size {
            Some(_) => img(file).size_full(),
            None if shape.share > 0 => img(file).w_full(),
            None => img(file).max_w_full().max_h(px(HIGHEST)),
        }
        .rounded(px(10.));
        let frame = self
            .picture_frame(at, (piece, doc), (image.into_any_element(), path), cx)
            .map(|this| match size {
                // As wide as there is room, and as high as that makes it.
                Some((wide, high)) => {
                    let own = wide.min(HIGHEST * wide / high);
                    let mut this = if shape.share > 0 {
                        this.w(relative(f32::from(shape.share) / 100.))
                    } else if page.is_some_and(|page| own <= page) {
                        // With a share of the page's width, room would be kept for a height that
                        // goes with all of it.
                        this.w(px(own))
                    } else {
                        this.w_full().max_w(px(own))
                    };

                    this.style().aspect_ratio = Some(wide / high);
                    this
                }
                None if shape.share > 0 => this.w(relative(f32::from(shape.share) / 100.)),
                None => this,
            });

        div()
            .relative()
            .w_full()
            .flex()
            .flex_col()
            .map(|this| match shape.align {
                Align::Left => this.items_start(),
                Align::Right => this.items_end(),
                _ => this.items_center(),
            })
            .gap(px(6.))
            .child(Self::lay(doc, (at, true, 0)))
            .child(frame)
            .child(div().w_full().max_w(px(480.)).child(piece.area.clone()))
            .into_any_element()
    }

    /// One of a grid: all are of one size, and what does not fit is cut off. Its caption is
    /// shown over it by the mouse.
    pub(super) fn picture_tile(
        &self,
        at: usize,
        (piece, doc): (&Piece, &Doc),
        (file, path): (PathBuf, &str),
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let caption = piece.area.read(cx).text().trim().to_owned();
        let image = img(file)
            // Goes by the frame's size, not by its own.
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .object_fit(ObjectFit::Cover)
            .rounded(px(10.))
            .into_any_element();
        let mut frame = self
            .picture_frame(at, (piece, doc), (image, path), cx)
            .w_full()
            .when(!caption.is_empty(), |this| {
                this.tooltip(self.look.tip(caption))
            });

        frame.style().aspect_ratio = Some(TILE);
        div().w_full().child(frame).into_any_element()
    }

    /// One that fills the room it is given: beside the words, over them or under them.
    pub(super) fn picture_filling(
        &self,
        at: usize,
        (piece, doc): (&Piece, &Doc),
        (file, path): (PathBuf, &str),
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let loose = piece.shape.place.is_loose();
        let shape = self.shape_of(&file);
        let image = match shape {
            Some(_) => img(file).size_full(),
            None => img(file).w_full(),
        }
        .rounded(px(10.));
        let mut frame = self
            .picture_frame(at, (piece, doc), (image.into_any_element(), path), cx)
            .w_full();

        frame.style().aspect_ratio = shape.map(|(wide, high)| wide / high);

        div()
            .relative()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(6.))
            .child(frame)
            .when(!loose, |this| {
                this.child(div().w_full().child(piece.area.clone()))
            })
            .into_any_element()
    }

    /// The frame of a picture without its size and the picture itself: what a click on it does,
    /// its link, and the handles when it is picked.
    fn picture_frame(
        &self,
        at: usize,
        (piece, doc): (&Piece, &Doc),
        (image, path): (AnyElement, &str),
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        let look = self.look;
        let fixed = self.is_fixed();
        let picked = !fixed && doc.picked == Some((at, at)) && doc.open.is_none();
        let shape = &piece.shape;
        let loose = shape.place.is_loose();
        let link = path.to_owned();
        let handles = (picked && shape.in_row < 2).then(|| {
            [(false, false), (true, false), (false, true), (true, true)].map(|(right, low)| {
                div()
                    .id(SharedString::from(format!("size-{right}-{low}")))
                    .absolute()
                    .size(px(HANDLE))
                    .rounded_full()
                    .bg(rgb(0x00ff_ffff))
                    .border_2()
                    .border_color(rgb(look.accent))
                    .map(|this| {
                        let out = px(-HANDLE / 2.);
                        let this = if right {
                            this.right(out)
                        } else {
                            this.left(out)
                        };

                        if low { this.bottom(out) } else { this.top(out) }
                    })
                    .cursor(if right == low {
                        CursorStyle::ResizeUpLeftDownRight
                    } else {
                        CursorStyle::ResizeUpRightDownLeft
                    })
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                            cx.stop_propagation();
                            this.grab_picture(at, right, event, cx);
                        }),
                    )
            })
        });
        let address = shape::is_address(&shape.link).then(|| {
            let to = shape.link.clone();

            div()
                .id(SharedString::from(format!("picture-link-{at}")))
                .absolute()
                .top(px(8.))
                .right(px(8.))
                .size(px(26.))
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .cursor_pointer()
                .bg(rgba(0x000000a0))
                .tooltip(look.tip(shape.link.clone()))
                .child(self.icon("icons/arrow-up-right.svg", 14., 0x00ff_ffff))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.open_address(&to, cx);
                }))
        });

        div()
            .id(SharedString::from(format!("picture-{at}")))
            .relative()
            .cursor_pointer()
            .child(image)
            .child(Self::lay(doc, (at, false, 0)))
            .when(loose && !fixed, |this| {
                this.cursor(CursorStyle::OpenHand).on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                        this.grab_loose(at, event, window, cx);
                    }),
                )
            })
            .when(picked, |this| {
                this.child(
                    div()
                        .absolute()
                        .inset(px(-2.))
                        .rounded(px(11.))
                        .border_2()
                        .border_color(rgb(look.accent)),
                )
            })
            .children(handles.into_iter().flatten())
            .children(address)
            .on_click(
                cx.listener(move |this, event: &gpui::ClickEvent, window, cx| {
                    // A loose one is moved by what else would be a click on it.
                    let again = !loose && this.doc().is_some_and(|doc| doc.again);

                    // Once to change it, and once more to see it.
                    if fixed {
                        this.view_in_note(&link, window, cx);
                    } else if again || event.click_count() > 1 {
                        this.pick(at, at, window, cx);
                        this.view_in_note(&link, window, cx);
                    } else {
                        this.pick(at, at, window, cx);
                    }
                }),
            )
    }

    fn grab_picture(
        &mut self,
        at: usize,
        right: bool,
        event: &MouseDownEvent,
        cx: &mut Context<Self>,
    ) {
        let Some(doc) = self.doc() else {
            return;
        };
        let place = doc
            .pieces
            .get(at)
            .map_or(Place::Line, |piece| piece.shape.place);
        let laid = doc.laid.borrow();
        // One with words around it has a share of all the page, not of its own room.
        let page = laid
            .get(&(at, true, 0))
            .filter(|_| place.is_line())
            .or_else(|| laid.get(&super::flow::PAGE));
        let (Some(own), Some(page)) = (laid.get(&(at, false, 0)), page) else {
            return;
        };
        let middle = place.is_line()
            && doc
                .pieces
                .get(at)
                .is_some_and(|piece| matches!(piece.shape.align, Align::Auto | Align::Center));
        // In the middle it grows at both sides.
        let speed = if middle { 2. } else { 1. } * if right { 1. } else { -1. };
        let grab = Grab::Picture {
            at,
            from: event.position.x,
            width: f32::from(own.size.width),
            page: f32::from(page.size.width),
            speed,
        };

        drop(laid);
        self.grab = Some(grab);
        cx.notify();
    }

    /// The picture at `at` is `width` wide now, on a page of `page`.
    pub(super) fn size_picture(&mut self, at: usize, width: f32, page: f32) {
        if let Some(piece) = self.doc_mut().and_then(|doc| doc.pieces.get_mut(at)) {
            piece.shape.share = (width / page.max(1.) * 100.)
                .round()
                .clamp(f32::from(shape::LEAST_SHARE), 100.) as u8;
        }
    }

    /// The picture picked, when it is one and the only one.
    fn picked_picture(&self) -> Option<(usize, String, Shape)> {
        let doc = self.doc()?;
        let (at, to) = doc.picked?;
        let piece = doc.pieces.get(at).filter(|_| at == to)?;

        match &piece.kind {
            Kind::File {
                picture: true,
                path,
            } => Some((at, path.clone(), piece.shape.clone())),
            _ => None,
        }
    }

    fn shape_picture(&mut self, change: impl FnOnce(&mut Shape), cx: &mut Context<Self>) {
        let Some((at, _, _)) = self.picked_picture() else {
            return;
        };

        if let Some(piece) = self.doc_mut().and_then(|doc| doc.pieces.get_mut(at)) {
            change(&mut piece.shape);
        }

        self.doc_changed(None, cx);
        cx.notify();
    }

    /// Let the picture lead to the address on the clipboard, or nowhere again.
    fn link_picture(&mut self, cx: &mut Context<Self>) {
        let linked = self
            .picked_picture()
            .is_some_and(|(_, _, shape)| !shape.link.is_empty());

        if linked {
            self.shape_picture(|shape| shape.link.clear(), cx);
            self.say("The link is removed");
            return;
        }

        let address = cx
            .read_from_clipboard()
            .and_then(|item| item.text())
            .map(|text| text.trim().to_owned())
            .filter(|text| shape::is_address(text));

        match address {
            Some(address) => {
                self.shape_picture(|shape| shape.link = address, cx);
                self.say("Linked. The arrow on the picture opens it");
            }
            None => self.fail("Copy a web address first, then link the picture to it"),
        }

        cx.notify();
    }

    fn caption_picture(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let area = self
            .picked_picture()
            .and_then(|(at, _, _)| Some(self.doc()?.pieces.get(at)?.area.clone()));

        if let Some(area) = area {
            self.focus_area(&area, window, cx);
        }
    }

    /// The toolbar over the picture picked.
    pub(super) fn picture_bar(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let look = self.look;
        let doc = self.doc().filter(|doc| doc.open.is_none())?;

        // Not over the picture shown large.
        if self.is_fixed() || self.viewer.is_some() {
            return None;
        }

        let (at, path, shape) = self.picked_picture()?;
        let bounds = *doc.laid.borrow().get(&(at, false, 0))?;
        let page = self.note_scroll.bounds();

        // Seen, if only in part: the toolbar stays in sight then.
        if bounds.bottom() < page.top() + px(40.) || bounds.top() > page.bottom() {
            return None;
        }

        let top = (bounds.top() - px(46.)).max(page.top() + px(6.));
        let seen = path.clone();
        let copied = path.clone();
        let align =
            |label: &'static str, icon: &'static str, align: Align, cx: &mut Context<Self>| {
                let on =
                    shape.align == align || (shape.align == Align::Auto && align == Align::Center);

                self.icon_button(label, icon, label, on)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.shape_picture(|shape| shape.align = align, cx);
                    }))
            };
        let shares = [25, 50, 75, 100].map(|share| {
            self.chip(
                format!("picture-{share}"),
                shape.share == share,
                format!("{share}%"),
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                this.shape_picture(
                    |shape| {
                        // The same again: its own size.
                        shape.share = if shape.share == share { 0 } else { share };
                    },
                    cx,
                );
            }))
        });
        // One of a grid is as large as the others, and one among the words stands where it is put.
        let (sized, sided) = (shape.in_row < 2, shape.place.is_line() && shape.in_row < 2);
        let bar = self
            .raised(10.)
            .id("picture-bar")
            .occlude()
            .flex()
            .items_center()
            .gap(px(1.))
            .p(px(4.))
            .text_color(rgb(look.ink))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                self.icon_button("picture-crop", "icons/crop.svg", "Crop, draw on it", false)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.edit_in_note(&path, window, cx);
                    })),
            )
            .when(sized && !shape.place.is_loose(), |this| {
                this.child(
                    self.icon_button("picture-caption", "icons/caption.svg", "Caption", false)
                        .on_click(
                            cx.listener(|this, _, window, cx| this.caption_picture(window, cx)),
                        ),
                )
            })
            .child(self.separator())
            .child(
                self.icon_button(
                    "picture-arrange",
                    "icons/columns.svg",
                    "Arrange: in a grid, beside the text, over it",
                    !sided,
                )
                .on_click(cx.listener(
                    move |this, event: &gpui::ClickEvent, _, cx| {
                        cx.stop_propagation();
                        this.open_arrange(at, event.position(), cx);
                    },
                )),
            )
            .when(sided, |this| {
                this.child(align("Left", "icons/align-left.svg", Align::Left, cx))
                    .child(align("Center", "icons/align-center.svg", Align::Center, cx))
                    .child(align("Right", "icons/align-right.svg", Align::Right, cx))
            })
            .child(self.separator())
            .when(sized, |this| this.children(shares))
            .child(self.separator())
            .child(
                self.icon_button("picture-copy", "icons/copy.svg", "Copy the picture", false)
                    .on_click(cx.listener(move |this, _, _, cx| this.copy_in_note(&copied, cx))),
            )
            .child(
                self.icon_button(
                    "picture-link",
                    "icons/link.svg",
                    if shape.link.is_empty() {
                        "Link to the address on the clipboard"
                    } else {
                        "Remove the link"
                    },
                    !shape.link.is_empty(),
                )
                .on_click(cx.listener(|this, _, _, cx| this.link_picture(cx))),
            )
            .child(
                self.icon_button(
                    "picture-view",
                    "icons/maximize.svg",
                    "See it large   Click it again",
                    false,
                )
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.view_in_note(&seen, window, cx);
                })),
            );

        // Over the middle of the picture; about as wide as it is.
        Some(
            deferred(
                anchored()
                    .position(point(
                        (bounds.center().x - px(235.)).max(page.left() + px(4.)),
                        top,
                    ))
                    .snap_to_window_with_margin(px(8.))
                    .child(bar),
            )
            .into_any_element(),
        )
    }
}
