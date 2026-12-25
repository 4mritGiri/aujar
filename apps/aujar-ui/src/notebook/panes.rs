//! The parts of the window, and tabs that go into windows of their own. Each part is a whole
//! [`Notebook`] with tabs, a note and menus of its own. The one at the top left is the window's:
//! it has the sidebar and the window's buttons, knows how the others lie, and is their host.

use super::{
    Notebook,
    cards::Thing,
    layout::{SEAM, Side, Tree, near},
    tabs::Tab,
};
use crate::theme::rounded_px;
use gpui::{
    AnyElement, App, Bounds, Context, CursorStyle, DragMoveEvent, Entity, MouseButton,
    MouseMoveEvent, Pixels, Point, SharedString, Size, WeakEntity, Window, canvas, div, prelude::*,
    px, relative, rgba,
};
use std::{cell::Cell, rc::Rc};

/// A part is not made smaller than this by dividing one.
const LEAST: (f32, f32) = (250., 170.);
/// The bar with the tabs.
const BAR: f32 = 46.;

/// The parts of the window; `None` is the host's own.
pub(super) type Parts = Tree<Option<Entity<Notebook>>>;

/// A tab carried with the mouse.
#[derive(Clone)]
pub(super) struct CarriedTab {
    pub(super) from: WeakEntity<Notebook>,
    pub(super) at: usize,
}

/// Where a part was last drawn.
pub(super) type Place = Rc<Cell<Bounds<Pixels>>>;

impl Notebook {
    /// Whether it has only a part of the window.
    pub(super) fn is_part(&self) -> bool {
        self.host.is_some() || !self.parts.is_whole()
    }

    /// The room there is for it.
    pub(super) fn room(&self, window: &Window) -> Size<Pixels> {
        let size = self.place.get().size;

        if self.is_part() && size.width > px(0.) {
            size
        } else {
            window.viewport_size()
        }
    }

    /// Where it is in the window.
    pub(super) fn origin(&self) -> Point<Pixels> {
        if self.is_part() {
            self.place.get().origin
        } else {
            Point::default()
        }
    }

    /// The corners it has of the window's.
    pub(super) fn round(&self, radii: [f32; 4]) -> [f32; 4] {
        let [left, top, right, bottom] = self.edges;
        // Top left, top right, bottom right, bottom left.
        let own = [left && top, top && right, right && bottom, bottom && left];

        std::array::from_fn(|at| if own[at] { radii[at] } else { 0. })
    }

    /// Do something in the host, once this one is done. It also gets which part this is.
    fn in_host(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
        act: impl FnOnce(&mut Self, Option<Entity<Self>>, &mut Window, &mut Context<Self>) + 'static,
    ) {
        let own = cx.entity();
        let (host, part) = match &self.host {
            Some(host) => (host.clone(), Some(own)),
            None => (own.downgrade(), None),
        };

        window.defer(cx, move |window, cx| {
            let _ = host.update(cx, |host, cx| act(host, part, window, cx));
        });
    }

    /// Do something in all the other parts, once this one is done.
    pub(super) fn in_others(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
        act: fn(&mut Self, &mut Window, &mut Context<Self>),
    ) {
        self.in_host(window, cx, move |host, own, window, cx| {
            let own = own.map(|own| own.entity_id());

            for part in host.guests() {
                if Some(part.entity_id()) != own {
                    part.update(cx, |part, cx| act(part, window, cx));
                }
            }

            if own.is_some() {
                act(host, window, cx);
            }
        });
    }

    /// The parts beside the host's own.
    pub(super) fn guests(&self) -> Vec<Entity<Self>> {
        self.parts.all().into_iter().flatten().collect()
    }

    /// Tell every part where it lies.
    fn settle(&mut self, cx: &mut Context<Self>) {
        for part in self.parts.all() {
            let edges = self.parts.edges(&part).unwrap_or([true; 4]);

            match part {
                None => self.edges = edges,
                Some(part) => part.update(cx, |part, cx| {
                    part.edges = edges;
                    cx.notify();
                }),
            }
        }

        // There is seldom room for the sidebar in a part. It can be called back.
        if self.parts.is_whole() {
            if let Some(sidebar) = self.sidebar_before.take() {
                self.sidebar = sidebar;
            }
        } else if self.sidebar_before.is_none() {
            self.sidebar_before = Some(self.sidebar);
            self.sidebar = false;
        }

        cx.notify();
    }

    /// Whether this part can be divided so.
    fn can_divide(&self, side: Side, window: &Window) -> bool {
        let room = self.room(window);

        if side.is_down() {
            f32::from(room.height) >= LEAST.1 * 2. + SEAM
        } else {
            f32::from(room.width) >= LEAST.0 * 2. + SEAM
        }
    }

    /// The same, and say so when it cannot.
    fn has_room(&mut self, side: Side, window: &Window, cx: &mut Context<Self>) -> bool {
        let can = self.can_divide(side, window);

        if !can {
            self.fail("There is no room for another part here");
            cx.notify();
        }

        can
    }

    /// Divide this part, with `tab` in the new one.
    fn show_beside(&self, tab: Tab, side: Side, window: &Window, cx: &mut Context<Self>) {
        self.in_host(window, cx, move |host, own, window, cx| {
            host.divide(&own, tab, side, window, cx);
        });
    }

    /// As the host: put a new part with `tab` on that side of `beside`.
    fn divide(
        &mut self,
        beside: &Option<Entity<Self>>,
        tab: Tab,
        side: Side,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (mut tabs, mut shown, mut side) = (vec![tab], 0, side);

        // The first part stays the host's: what was in it goes into the new one instead.
        if beside.is_none() && side.is_before() {
            self.keep_tab(cx);

            if self.may_leave(window, cx) {
                std::mem::swap(&mut tabs, &mut self.tabs);
                shown = std::mem::take(&mut self.tab);
                self.put_away();
                self.gallery = true;
                self.show_tab(0, window, cx);
            }

            side = if side.is_down() {
                Side::Down
            } else {
                Side::Right
            };
        }

        let host = cx.entity().downgrade();
        let (settings, theme, drag) = (self.settings.clone(), self.theme, self.drag.clone());
        let view = cx.new(|cx| {
            let mut view = Self::new(window, cx);

            view.host = Some(host);
            view.drag = drag;
            view.settings = settings;
            view.set_theme(theme, cx);
            view.start_with(tabs, shown, window, cx);
            view
        });

        if !self.parts.put(beside, Some(view.clone()), side) {
            // The part it was to go beside is closed.
            self.parts.put(&None, Some(view), side);
        }

        self.settle(cx);
    }

    /// Only these tabs, without the sidebar: another part, or a window of its own.
    fn start_with(
        &mut self,
        tabs: Vec<Tab>,
        shown: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.gallery = true;
        self.sidebar = false;
        self.tabs = tabs;
        self.tab = 0;
        self.show_tab(shown, window, cx);
    }

    /// Take a tab from elsewhere, before the one at `at`, and show it.
    pub(super) fn take_tab(
        &mut self,
        tab: Tab,
        at: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.keep_tab(cx);

        if !self.may_leave(window, cx) {
            return;
        }

        // What was typed in another part just now.
        let read = self.notes.refresh();

        self.report(read.map_err(|error| error.to_string()));
        self.put_away();

        let at = self.place_for(at, tab.pinned);

        self.tabs.insert(at, tab);
        self.show_tab(at, window, cx);
        cx.notify();
    }

    /// Put the tab at `at` into a new part on that side. The only one stays here too.
    pub(super) fn split_tab(
        &mut self,
        at: usize,
        side: Side,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.has_room(side, window, cx) {
            return;
        }

        self.keep_tab(cx);

        let Some(tab) = self.tabs.get(at).cloned() else {
            return;
        };

        if self.tabs.len() > 1 && !self.leave_tab(at, window, cx) {
            return;
        }

        self.show_beside(tab, side, window, cx);
    }

    /// Close a tab that goes elsewhere: `false` when something open in it is not saved.
    fn leave_tab(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let count = self.tabs.len();

        self.close_tab(at, window, cx) && self.tabs.len() < count
    }

    /// Open a folder or a note beside this part, or under it when it is narrow.
    pub(super) fn open_beside(
        &mut self,
        thing: &Thing,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let side = if self.can_divide(Side::Right, window) {
            Side::Right
        } else {
            Side::Down
        };

        if self.has_room(side, window, cx) {
            // What was typed last is to be seen there too.
            self.save_note(cx);
            self.show_beside(self.tab_of(thing), side, window, cx);
        }
    }

    /// Put the tab at `at` into the next part, after the last one into the first.
    pub(super) fn pass_on(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some((tab, last)) = self.let_go_of(at, window, cx) else {
            return;
        };

        self.in_host(window, cx, move |host, own, window, cx| {
            let parts = host.parts.all();
            let at = parts.iter().position(|part| *part == own).unwrap_or(0);

            match &parts[(at + 1) % parts.len()] {
                None => host.take_tab(tab, usize::MAX, window, cx),
                Some(next) => {
                    next.update(cx, |next, cx| next.take_tab(tab, usize::MAX, window, cx));
                }
            }
        });

        if last {
            self.close_empty(window, cx);
        }
    }

    /// Give away the tab at `at`, and whether it was the only one: then it is still here.
    fn let_go_of(
        &mut self,
        at: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<(Tab, bool)> {
        self.end_carry();
        self.keep_tab(cx);

        let tab = self.tabs.get(at).cloned()?;
        let last = self.tabs.len() < 2;

        (last || self.leave_tab(at, window, cx)).then_some((tab, last))
    }

    /// Its only tab went to another part, and so it goes too. The last part stays.
    fn close_empty(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.close_part(window, cx) {
            self.in_host(window, cx, |host, _, window, cx| {
                host.take_heir(window, cx);
            });
        }
    }

    /// Put the tab at `at` into a window of its own. The only one stays here too.
    pub(super) fn pop_out(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.keep_tab(cx);

        let Some(tab) = self.tabs.get(at).cloned() else {
            return;
        };

        if self.tabs.len() > 1 && !self.leave_tab(at, window, cx) {
            return;
        }

        let bounds = super::shell_place::Kept::default().bounds(cx);

        super::open_with(
            cx,
            bounds,
            move |view, window, cx| view.start_with(vec![tab], 0, window, cx),
            |_, _| (),
        );
    }

    /// Close the part it is: what is beside it gets the room. `false` for the host.
    pub(super) fn close_part(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.host.is_none() {
            return false;
        }

        if self.may_leave(window, cx) {
            self.drop_part(window, cx);
        }

        true
    }

    /// The same without asking.
    pub(super) fn drop_part(&self, window: &Window, cx: &mut Context<Self>) {
        self.in_host(window, cx, |host, own, window, cx| {
            let heir = host.parts.heir(&own).flatten();

            host.parts.take_out(&own);
            host.settle(cx);

            let focus = heir.map_or_else(
                || host.focus_handle.clone(),
                |heir| heir.read(cx).focus_handle.clone(),
            );

            window.focus(&focus, cx);
        });
    }

    /// The last tab of the host was closed: it goes on with those of the part that gets its room.
    pub(super) fn take_heir(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(view) = self.parts.heir(&None).flatten() else {
            return false;
        };

        if self.host.is_some() {
            return false;
        }

        if !self.may_leave(window, cx) {
            return true;
        }

        let taken = view.update(cx, |view, cx| {
            view.keep_tab(cx);
            view.may_leave(window, cx)
                .then(|| (std::mem::take(&mut view.tabs), view.tab))
        });

        if let Some((tabs, tab)) = taken {
            let read = self.notes.refresh();

            self.report(read.map_err(|error| error.to_string()));
            self.put_away();
            self.parts.take_out(&None);
            self.parts.swap_in(&Some(view), &None);
            self.gallery = true;
            self.tabs = tabs;
            self.tab = 0;
            self.show_tab(tab, window, cx);
            self.settle(cx);
        }

        cx.notify();
        true
    }

    /// Whether the other parts can be closed with the window.
    pub(super) fn others_may_leave(&self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        self.guests()
            .into_iter()
            .all(|part| part.update(cx, |part, cx| part.may_leave(window, cx)))
    }

    // ---- Dropping --------------------------------------------------------------------------

    /// A tab was dropped before the one at `at`.
    pub(super) fn drop_tab(
        &mut self,
        carried: &CarriedTab,
        at: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.end_carry();

        if carried.from == cx.entity().downgrade() {
            // In the middle of its own part it stays where it is.
            if at != usize::MAX {
                self.move_tab(carried.at, at, cx);
            }

            return;
        }

        if let Some(tab) = Self::fetch(carried, window, cx) {
            self.take_tab(tab, at, window, cx);
        }
    }

    /// A tab was dropped at a side of this part.
    fn drop_beside(
        &mut self,
        carried: &CarriedTab,
        side: Side,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.end_carry();

        if carried.from == cx.entity().downgrade() {
            self.split_tab(carried.at, side, window, cx);
        } else if self.has_room(side, window, cx)
            && let Some(tab) = Self::fetch(carried, window, cx)
        {
            self.show_beside(tab, side, window, cx);
        }
    }

    /// The tab, let go of where it was: what was typed there is saved first.
    fn fetch(carried: &CarriedTab, window: &mut Window, cx: &mut Context<Self>) -> Option<Tab> {
        let from = carried.from.clone();
        let (tab, last) = from
            .update(cx, |from, cx| from.let_go_of(carried.at, window, cx))
            .ok()??;

        if last {
            // Once it is where it goes: that may be the part that takes this one's room.
            window.defer(cx, move |window, cx| {
                let _ = from.update(cx, |from, cx| from.close_empty(window, cx));
            });
        }

        Some(tab)
    }

    /// A folder or a note was dropped into the tabs.
    pub(super) fn drop_thing(
        &mut self,
        thing: &Thing,
        at: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let tab = self.tab_of(thing);

        self.take_tab(tab, at, window, cx);
    }

    fn end_carry(&mut self) {
        self.carried = None;
        self.aimed = None;
        self.drag.set(false);
    }

    /// The mouse let go of a tab: outside of the window it gets one of its own.
    fn let_tab_go(&mut self, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.carried.take() else {
            return;
        };
        let this = cx.entity().downgrade();

        // What it was dropped on may come after this, and has to know where it was held.
        window.on_next_frame(move |_, cx| {
            let _ = this.update(cx, |this, cx| {
                if this.carried.is_none() {
                    this.end_carry();
                    cx.notify();
                }
            });
        });

        let size = window.viewport_size();
        let outside = at.x < px(0.) || at.y < px(0.) || at.x > size.width || at.y > size.height;

        if outside {
            self.pop_out(tab, window, cx);
        }

        cx.notify();
    }

    /// Under the tabs, a carried one makes another part at each side, or goes to those here.
    pub(super) fn drop_zone(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.drag.get() || !cx.has_active_drag() {
            return None;
        }

        let look = self.look;
        // In the middle its own tab would go nowhere.
        let shown = self
            .aimed
            .filter(|side| side.is_some() || self.carried.is_none());
        let light = shown.map(|side| {
            let place = rounded_px(div(), 10.)
                .absolute()
                .bg(rgba((look.accent << 8) | 0x30))
                .border_1()
                .border_color(rgba((look.accent << 8) | 0x90));
            let (half, whole) = (relative(0.5), relative(1.));

            match side {
                None => place.inset_0(),
                Some(Side::Left) => place.left_0().top_0().w(half).h(whole),
                Some(Side::Right) => place.right_0().top_0().w(half).h(whole),
                Some(Side::Up) => place.left_0().top_0().w(whole).h(half),
                Some(Side::Down) => place.left_0().bottom_0().w(whole).h(half),
            }
        });

        Some(
            div()
                .id("drop-zone")
                .absolute()
                .left(px(6.))
                .right(px(6.))
                .top(px(BAR + 6.))
                .bottom(px(6.))
                .occlude()
                .on_drag_move(
                    cx.listener(|this, event: &DragMoveEvent<CarriedTab>, _, cx| {
                        let (area, at) = (event.bounds, event.event.position);
                        let aimed = area.contains(&at).then(|| {
                            near(
                                (at.x - area.left()) / area.size.width,
                                (at.y - area.top()) / area.size.height,
                            )
                        });

                        if this.aimed != aimed {
                            this.aimed = aimed;
                            cx.notify();
                        }
                    }),
                )
                .on_drop(cx.listener(|this, carried: &CarriedTab, window, cx| {
                    match this.aimed.flatten() {
                        Some(side) => this.drop_beside(carried, side, window, cx),
                        None => this.drop_tab(carried, usize::MAX, window, cx),
                    }

                    cx.notify();
                }))
                .children(light)
                .into_any_element(),
        )
    }

    // ---- Drawing ---------------------------------------------------------------------------

    /// Keeps where this part is, and draws again when that is another place.
    pub(super) fn keep_place(&self) -> AnyElement {
        let place = self.place.clone();

        canvas(
            move |bounds, window, _| {
                if place.replace(bounds) != bounds {
                    window.on_next_frame(|window, _| window.refresh());
                }
            },
            |_, (), _, _| (),
        )
        .absolute()
        .inset_0()
        .into_any_element()
    }

    /// `own` with the other parts around it.
    pub(super) fn with_parts(&self, own: AnyElement, cx: &mut Context<Self>) -> AnyElement {
        let mut own = Some(own);
        let parts = self.draw_parts(&self.parts, &mut Vec::new(), &mut own, cx);

        div()
            .size_full()
            // Also over the other parts, and outside of the window.
            .capture_any_mouse_up(cx.listener(|this, event: &gpui::MouseUpEvent, window, cx| {
                this.sizing = None;

                if this.carried.is_some() {
                    let at = event.position;
                    let this = cx.entity();

                    // What it was dropped on comes first.
                    window.defer(cx, move |window, cx| {
                        this.update(cx, |this, cx| this.let_tab_go(at, window, cx));
                    });
                }
            }))
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, event: &gpui::MouseUpEvent, window, cx| {
                    this.sizing = None;
                    this.let_tab_go(event.position, window, cx);
                }),
            )
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, window, cx| {
                let Some(seam) = this.sizing.take() else {
                    return;
                };

                if event.pressed_button != Some(MouseButton::Left) {
                    return;
                }

                let size = window.viewport_size();

                this.parts.slide(
                    &seam,
                    (f32::from(event.position.x), f32::from(event.position.y)),
                    (f32::from(size.width), f32::from(size.height)),
                );
                this.sizing = Some(seam);
                cx.notify();
            }))
            .child(parts)
            .into_any_element()
    }

    /// `seam` is the way to `tree`; `own` is what the host shows.
    fn draw_parts(
        &self,
        tree: &Parts,
        seam: &mut Vec<bool>,
        own: &mut Option<AnyElement>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let two = match tree {
            Tree::One(None) => {
                return own.take().unwrap_or_else(|| div().into_any_element());
            }
            Tree::One(Some(part)) => return part.clone().into_any_element(),
            Tree::Two(two) => two,
        };
        let (look, down) = (self.look, two.down);
        let way = seam.clone();
        let name: String = seam
            .iter()
            .map(|second| if *second { '2' } else { '1' })
            .collect();

        seam.push(false);

        let first = self.draw_parts(&two.first, seam, own, cx);

        seam.pop();
        seam.push(true);

        let second = self.draw_parts(&two.second, seam, own, cx);

        seam.pop();

        div()
            .size_full()
            .flex()
            .when(down, gpui::Styled::flex_col)
            .child(
                div()
                    .flex_none()
                    .map(|this| {
                        if down {
                            this.w_full().h(relative(two.part))
                        } else {
                            this.h_full().w(relative(two.part))
                        }
                    })
                    .child(first),
            )
            .child(
                div()
                    .id(SharedString::from(format!("seam-{name}")))
                    .flex_none()
                    .map(|this| {
                        if down {
                            this.w_full().h(px(SEAM)).cursor(CursorStyle::ResizeRow)
                        } else {
                            this.h_full().w(px(SEAM)).cursor(CursorStyle::ResizeColumn)
                        }
                    })
                    .bg(gpui::rgb(look.canvas))
                    .hover(move |style| style.bg(gpui::rgb(look.accent)))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, event: &gpui::MouseDownEvent, _, cx| {
                            cx.stop_propagation();

                            if event.click_count == 2 {
                                this.parts.even(&way);
                            } else {
                                this.sizing = Some(way.clone());
                            }

                            cx.notify();
                        }),
                    ),
            )
            .child(div().flex_1().min_w_0().min_h_0().child(second))
            .into_any_element()
    }
}

/// Take a carried tab from where it was, when a drag of it starts.
pub(super) fn carry(tab: &CarriedTab, cx: &mut App) {
    let at = tab.at;
    let _ = tab.from.update(cx, |from, cx| {
        from.carried = Some(at);
        from.taken = None;
        from.drag.set(true);
        cx.notify();
    });
}
