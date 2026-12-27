//! Web pages on a board: the pages themselves, not cards that lead to them. One is moved and stretched like
//! anything else; after a double click the mouse and the keys are the page's, until Esc.

use super::{BoardUi, pictures::Store};
use crate::{
    live_page::{Browser, Held, Mouse, News, found},
    notebook::{Notebook, notes::NoteForm},
    theme::rounded_px,
};
use aujar_vault::notes::board::{At, Element};
use gpui::{
    AnyElement, ClipboardItem, Context, KeyDownEvent, Modifiers, MouseButton, Pixels, Point,
    SharedString, Window, div, prelude::*, px, rgb, rgba,
};
use std::{cell::RefCell, collections::HashMap, rc::Rc};

/// How large a new page is on the board.
pub(super) const PAGE: At = (880., 560.);
/// So many pages are open at once; the others wait to be asked for.
const MOST: usize = 4;
/// A page is not made smaller or larger than this, in dots.
const SIDES: std::ops::RangeInclusive<f64> = 200.0..=2400.0;

#[derive(Default)]
struct Page {
    size: (u32, u32),
    /// Where it is now: links lead on.
    address: String,
    shown: bool,
    failed: Option<String>,
}

#[derive(Default)]
struct Kept {
    browser: Option<Rc<Browser>>,
    pages: HashMap<String, Page>,
}

/// The pages of the open board. The browser ends with it.
#[derive(Clone, Default)]
pub(super) struct Pages(Rc<RefCell<Kept>>);

pub(super) fn is_page(element: &Element) -> bool {
    matches!(element.kind.as_str(), "embeddable" | "iframe")
        && element
            .link()
            .is_some_and(|link| link.starts_with("https://") || link.starts_with("http://"))
}

fn size_of(element: &Element) -> (u32, u32) {
    let side = |length: f64| length.abs().clamp(*SIDES.start(), *SIDES.end()).round() as u32;

    (side(element.width), side(element.height))
}

fn held(modifiers: Modifiers) -> Held {
    Held {
        alt: modifiers.alt,
        control: modifiers.control || modifiers.platform,
        shift: modifiers.shift,
    }
}

impl Pages {
    fn browser(&self) -> Option<Rc<Browser>> {
        self.0.borrow().browser.clone()
    }

    fn is_open(&self, id: &str) -> bool {
        self.0
            .borrow()
            .pages
            .get(id)
            .is_some_and(|page| page.failed.is_none())
    }
}

impl BoardUi {
    /// The page that has the mouse and the keys, and where in it a place on the board is.
    fn used(&self, at: At) -> Option<(&str, At, bool)> {
        let id = self.using.as_deref()?;
        let page = self.board.get(id)?;
        let (left, top, right, bottom) = page.bounds();
        let size = size_of(page);
        let inside = (left..right).contains(&at.0) && (top..bottom).contains(&at.1);
        let place = (
            (at.0 - left) / (right - left).max(1.) * f64::from(size.0),
            (at.1 - top) / (bottom - top).max(1.) * f64::from(size.1),
        );

        Some((id, place, inside))
    }

    /// Tell the page what the mouse did; `false` when it was not over it.
    pub(super) fn tell_page(
        &self,
        position: Point<Pixels>,
        mouse: Mouse,
        modifiers: Modifiers,
    ) -> bool {
        let Some((id, place, inside)) = self.used(self.at(position)) else {
            return false;
        };
        // What was begun on the page goes on outside of it.
        let goes_on = matches!(mouse, Mouse::Up | Mouse::Move { held: true });

        if !inside && !goes_on {
            return false;
        }

        if let Some(browser) = self.pages.browser() {
            browser.mouse(id, place, mouse, held(modifiers));
        }

        true
    }
}

impl Notebook {
    /// Open the pages on the board that are not yet, and let go of those that are gone.
    pub(super) fn load_pages(
        &self,
        form: &NoteForm,
        ui: &BoardUi,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let scale = window.scale_factor().clamp(1., 2.);
        let mut kept = ui.pages.0.borrow_mut();
        let there: Vec<&Element> = ui
            .board
            .elements
            .iter()
            .filter(|element| is_page(element))
            .collect();
        let browser = kept.browser.clone();

        kept.pages.retain(|id, _| {
            let stays = there.iter().any(|element| element.id == *id);

            if !stays {
                ui.store.drop_page(id);

                if let Some(browser) = &browser {
                    browser.close(id);
                }
            }

            stays
        });

        for element in there {
            let size = size_of(element);

            if let Some(page) = kept.pages.get_mut(&element.id) {
                // Not at every step while it is stretched.
                if page.size != size && ui.hold.is_none() {
                    page.size = size;

                    if let Some(browser) = &browser {
                        browser.resize(&element.id, size, scale);
                    }
                }

                continue;
            }

            let open = kept
                .pages
                .values()
                .filter(|page| page.failed.is_none())
                .count();
            let mut page = Page {
                size,
                address: element.link().unwrap_or_default().to_owned(),
                ..Page::default()
            };

            if open >= MOST {
                page.failed = Some("Double-click to open the page".to_owned());
                kept.pages.insert(element.id.clone(), page);
                continue;
            }

            let started = match &kept.browser {
                Some(browser) => Ok(Rc::clone(browser)),
                None => Self::start_browser(form, cx),
            };

            match started {
                Ok(browser) => {
                    browser.open(element.id.clone(), page.address.clone(), size, scale);
                    kept.browser = Some(browser);
                }
                Err(why) => page.failed = Some(why),
            }

            kept.pages.insert(element.id.clone(), page);
        }
    }

    fn start_browser(form: &NoteForm, cx: &mut Context<Self>) -> Result<Rc<Browser>, String> {
        if found().is_none() {
            return Err("Install Chrome, Chromium, Brave or Edge to see pages here".to_owned());
        }

        let (sender, news) = async_channel::unbounded();
        let browser = Browser::start(sender)?;
        let open = form.title.entity_id();

        cx.spawn(async move |this, cx| {
            while let Ok(news) = news.recv().await {
                let went_on = this.update(cx, |this, cx| {
                    let same = this.form.as_ref().map(|form| form.title.entity_id()) == Some(open);

                    if same {
                        this.page_news(news, cx);
                    }

                    same
                });

                if !matches!(went_on, Ok(true)) {
                    break;
                }
            }
        })
        .detach();

        Ok(Rc::new(browser))
    }

    fn page_news(&mut self, news: News, cx: &mut Context<Self>) {
        let Some(ui) = self.board() else {
            return;
        };

        match news {
            News::Shown {
                page,
                data,
                picture,
                frame,
            } => {
                if let Some(kept) = ui.pages.0.borrow_mut().pages.get_mut(&page) {
                    kept.shown = true;
                    ui.store.put_page(page.clone(), picture, data);
                }

                if let Some(browser) = ui.pages.browser() {
                    browser.seen(&page, frame);
                }
            }
            News::Moved { page, address } => {
                if let Some(page) = ui.pages.0.borrow_mut().pages.get_mut(&page)
                    && address.starts_with("http")
                {
                    page.address = address;
                }
            }
            News::Copied(text) => cx.write_to_clipboard(ClipboardItem::new_string(text)),
            News::Failed { page, why } => {
                if let Some(page) = ui.pages.0.borrow_mut().pages.get_mut(&page) {
                    page.failed = Some(why);
                }

                if let Some(ui) = self.board_mut()
                    && ui.using.as_deref() == Some(&page)
                {
                    ui.using = None;
                }
            }
        }

        cx.notify();
    }

    /// Give the mouse and the keys to a page. One that is not open is opened.
    pub(super) fn use_page(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(ui) = self.board_mut() else {
            return;
        };

        if ui.pages.is_open(id) {
            ui.using = Some(id.to_owned());
            ui.picked.clear();
            ui.hold = None;
        } else {
            let mut kept = ui.pages.0.borrow_mut();

            // One of the others makes room, when there is none.
            let open: Vec<String> = kept
                .pages
                .iter()
                .filter(|(_, page)| page.failed.is_none())
                .map(|(id, _)| id.clone())
                .collect();

            if open.len() >= MOST
                && let Some(other) = open.first()
            {
                if let Some(browser) = &kept.browser {
                    browser.close(other);
                }

                if let Some(page) = kept.pages.get_mut(other) {
                    page.failed = Some("Double-click to open the page".to_owned());
                }
            } else if open.is_empty() {
                // It may have ended.
                kept.browser = None;
            }

            kept.pages.remove(id);
        }

        cx.notify();
    }

    /// A key for the page that is used; `false` when none is.
    pub(super) fn page_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) -> bool {
        let Some(ui) = self.board_mut() else {
            return false;
        };
        let Some(id) = ui.using.clone() else {
            return false;
        };
        let stroke = &event.keystroke;
        let held = held(stroke.modifiers);

        if stroke.key == "escape" {
            ui.using = None;
            cx.notify();
            return true;
        }

        let Some(browser) = ui.pages.browser() else {
            return false;
        };

        match stroke.key.as_str() {
            // The page has no clipboard: it is given ours.
            "v" if held.control => {
                if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                    browser.write(&id, &text);
                }
            }
            "c" if held.control => browser.copy(&id),
            key => browser.key(&id, key, stroke.key_char.as_deref(), held),
        }

        true
    }

    /// What stands on a page that cannot be seen, and the bar over the one that is used.
    pub(super) fn page_parts(&self, ui: &BoardUi, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let look = self.look;
        let kept = ui.pages.0.borrow();
        let mut parts = Vec::new();

        for element in ui.board.elements.iter().filter(|element| is_page(element)) {
            let (left, top, right, bottom) = element.bounds();
            let place = |at: f64, offset: f64| px(((at - offset) * ui.zoom) as f32);
            let (x, y) = (place(left, ui.offset.0), place(top, ui.offset.1));
            let (wide, high) = (place(right, left), place(bottom, top));
            let page = kept.pages.get(&element.id);
            let failed = page.and_then(|page| page.failed.clone());
            let address = page.map_or_else(
                || element.link().unwrap_or_default().to_owned(),
                |page| page.address.clone(),
            );

            if failed.is_some() || !page.is_some_and(|page| page.shown) {
                parts.push(
                    rounded_px(div(), 6.)
                        .absolute()
                        .left(x)
                        .top(y)
                        .w(wide)
                        .h(high)
                        .overflow_hidden()
                        .flex()
                        .flex_col()
                        .items_center()
                        .justify_center()
                        .gap(px(6.))
                        .bg(rgb(look.raise))
                        .border_1()
                        .border_color(rgba(look.line2))
                        .text_size(px(12.))
                        .child(self.icon("icons/globe.svg", 22., look.ink3))
                        .child(div().max_w_full().px_2().truncate().child(address.clone()))
                        .child(self.dim(failed.unwrap_or_else(|| "Opening…".to_owned())))
                        .into_any_element(),
                );
            }

            if ui.using.as_deref() == Some(&element.id) {
                parts.push(self.page_bar(&element.id, address, (x, y - px(40.), wide), cx));
            }
        }

        parts
    }

    fn page_bar(
        &self,
        id: &str,
        address: String,
        (x, y, wide): (Pixels, Pixels, Pixels),
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let button = |name: &'static str, icon: &'static str, tip: &'static str| {
            self.icon_button(name, icon, tip, false)
        };
        let (back, reload) = (id.to_owned(), id.to_owned());
        let out = address.clone();

        self.floating(9.)
            .left(x.max(px(8.)))
            .top(y.max(px(8.)))
            .w(wide.max(px(260.)))
            .flex()
            .items_center()
            .gap(px(2.))
            .p(px(3.))
            .child(
                button("page-back", "icons/arrow-left.svg", "Back").on_click(cx.listener(
                    move |this, _, _, _| {
                        if let Some(browser) = this.board().and_then(|ui| ui.pages.browser()) {
                            browser.back(&back);
                        }
                    },
                )),
            )
            .child(
                button("page-reload", "icons/refresh.svg", "Reload").on_click(cx.listener(
                    move |this, _, _, _| {
                        if let Some(browser) = this.board().and_then(|ui| ui.pages.browser()) {
                            browser.reload(&reload);
                        }
                    },
                )),
            )
            .child(
                div()
                    .id("page-address")
                    .flex_1()
                    .min_w_0()
                    .px_2()
                    .text_size(px(12.))
                    .truncate()
                    .child(SharedString::from(address)),
            )
            .child(
                button(
                    "page-out",
                    "icons/arrow-up-right.svg",
                    "Open in your browser",
                )
                .on_click(cx.listener(move |this, _, _, cx| this.open_address(&out, cx))),
            )
            .child(
                button("page-leave", "icons/x.svg", "Leave the page   Esc").on_click(cx.listener(
                    |this, _, _, cx| {
                        if let Some(ui) = this.board_mut() {
                            ui.using = None;
                        }

                        cx.notify();
                    },
                )),
            )
            .on_mouse_down(MouseButton::Middle, |_, _, cx| cx.stop_propagation())
            .into_any_element()
    }
}

impl Store {
    /// What a page looks like, for a picture of the board.
    pub(super) fn page_data(&self, file: &str) -> Option<String> {
        file.strip_prefix("page:").and_then(|id| self.page_text(id))
    }
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_on_a_stretched_page_are_its_own() {
        let mut ui = BoardUi::parse("").unwrap();
        let mut page = Element {
            kind: "embeddable".to_owned(),
            x: 100.,
            y: 50.,
            width: 100.,
            height: 100.,
            ..Element::default()
        };

        assert!(!is_page(&page));
        page.set_link(Some("file:///etc/passwd"));
        assert!(!is_page(&page));
        page.set_link(Some("https://example.org"));
        assert!(is_page(&page));
        // Smaller than a page can be: it is drawn larger, and shown smaller.
        assert_eq!(size_of(&page), (200, 200));

        let id = ui.board.add(page);

        assert_eq!(ui.used((150., 100.)), None);
        ui.using = Some(id.clone());
        assert_eq!(
            ui.used((150., 100.)),
            Some((id.as_str(), (100., 100.), true))
        );
        assert!(ui.used((99., 100.)).is_some_and(|(_, _, inside)| !inside));
    }
}

// endregion: --- Tests
