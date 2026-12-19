//! A NEPSE news item's detail screen, inside the preview (no browser): a click on a headline
//! under a company card opens it, and the back arrow (or Esc, or Backspace in an empty search)
//! returns to the card as it was.
//!
//! It shows the headline, its date and kind, a book close notice's dividend figures, the text
//! when it says more than the headline, and the official document's pages, drawn as pictures
//! ([`crate::news_doc`]) ten at a time. Without `pdftoppm` (or on Windows and macOS) the
//! document opens in the default program instead.

use crate::news_doc;
use crate::pdf_pages::{PAGES_AT_ONCE, Rendered};
use crate::view::LauncherView;
use aujar_market::NewsItem;
use gpui::{
    AnyElement, Context, FontWeight, MouseButton, Pixels, Point, div, point, prelude::*, px, rgb,
    rgba,
};
use std::path::Path;

/// What can be shown of the document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Doc {
    /// The item has none.
    None,
    /// It has one, but pages cannot be drawn here.
    Unsupported,
    Loading,
    Ready(Rendered),
    Failed(String),
}

#[derive(Debug, Clone)]
pub(crate) struct NewsDetail {
    /// The result whose card it was opened from: the detail belongs to it alone.
    pub result: String,
    pub symbol: String,
    pub item: NewsItem,
    pub doc: Doc,
    /// Pages asked for so far.
    wanted: usize,
    /// More pages are being drawn (the ones already drawn stay in view).
    loading_more: bool,
    /// Where the card was scrolled to, for the way back.
    card_scroll: Point<Pixels>,
}

impl LauncherView {
    /// Open the selected card's headline number `index`.
    pub(crate) fn open_news(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(hit) = self.results.get(self.selected) else {
            return;
        };
        let Some(card) = hit.quote.as_deref() else {
            return;
        };
        let Some(item) = card.news.get(index).cloned() else {
            return;
        };

        let doc = match &item.document {
            None => Doc::None,
            Some(link) if !news_doc::allowed(link) => Doc::None,
            Some(_) if !news_doc::supported() => Doc::Unsupported,
            Some(_) => Doc::Loading,
        };

        self.news_detail = Some(NewsDetail {
            result: hit.id.clone(),
            symbol: card.symbol.clone(),
            item,
            doc,
            wanted: PAGES_AT_ONCE,
            loading_more: false,
            card_scroll: self.preview_scroll.offset(),
        });
        self.preview_scroll.set_offset(point(px(0.), px(0.)));
        self.quote_hover = None;
        self.load_news_pages(cx);
        cx.notify();
    }

    /// Back to the card. Returns whether a detail screen was open.
    pub(crate) fn close_news(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(detail) = self.news_detail.take() else {
            return false;
        };

        self.preview_scroll.set_offset(detail.card_scroll);
        cx.notify();

        true
    }

    /// The detail screen for the result `id`, if one is open for it.
    pub(crate) fn news_detail_for(&self, id: &str) -> Option<&NewsDetail> {
        self.news_detail
            .as_ref()
            .filter(|detail| detail.result == id)
    }

    /// Fetch the document and draw pages up to `wanted`, off the UI thread.
    fn load_news_pages(&mut self, cx: &mut Context<Self>) {
        let Some(detail) = self.news_detail.as_ref() else {
            return;
        };
        let Some(link) = detail.item.document.clone() else {
            return;
        };

        if matches!(detail.doc, Doc::None | Doc::Unsupported) {
            return;
        }

        let wanted = detail.wanted;

        cx.spawn(async move |this, cx| {
            let fetch = link.clone();
            let result = cx
                .background_executor()
                .spawn(async move { news_doc::pages(&fetch, wanted) })
                .await;

            let _ = this.update(cx, |this, cx| {
                // Still looking at the same item (not back, not another one).
                let Some(detail) = this
                    .news_detail
                    .as_mut()
                    .filter(|detail| detail.item.document.as_deref() == Some(link.as_str()))
                else {
                    return;
                };

                detail.loading_more = false;
                detail.doc = match result {
                    Ok(rendered) => Doc::Ready(rendered),
                    Err(reason) => Doc::Failed(reason),
                };
                cx.notify();
            });
        })
        .detach();
    }

    fn more_news_pages(&mut self, cx: &mut Context<Self>) {
        if let Some(detail) = self.news_detail.as_mut() {
            detail.wanted += PAGES_AT_ONCE;
            detail.loading_more = true;
        }

        self.load_news_pages(cx);
        cx.notify();
    }

    pub(crate) fn render_news_detail(
        &self,
        detail: &NewsDetail,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let pal = self.palette;
        let item = &detail.item;
        let meta = item.meta_text();

        let back = div()
            .id("news-back")
            .flex()
            .flex_row()
            .items_center()
            .gap_1()
            .px_1p5()
            .py_0p5()
            .rounded_md()
            .cursor_pointer()
            .text_sm()
            .text_color(rgb(pal.text_dim))
            .hover(|style| style.bg(rgba(pal.hover)))
            .tooltip(self.hover_tip("Back (Esc)"))
            .child(
                gpui::svg()
                    .path("icons/chevron-left.svg")
                    .size(px(14.))
                    .text_color(rgb(pal.text_dim)),
            )
            .child("Back")
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _event, _window, cx| {
                    cx.stop_propagation();
                    this.close_news(cx);
                }),
            );

        let top = div()
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .child(back)
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(pal.text_faint))
                    .child(format!("{} \u{b7} News", detail.symbol)),
            );

        let dividend = item.dividend.clone().map(|figures| {
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .gap_2()
                .px_3()
                .py_2()
                .rounded_md()
                .bg(rgba(pal.accent_soft))
                .text_sm()
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(pal.accent_fg))
                        .child("Dividend"),
                )
                .child(div().text_color(rgb(pal.text)).child(figures))
        });

        let body = item.body.clone().map(|text| {
            div()
                .flex()
                .flex_col()
                .gap_1()
                .text_sm()
                .text_color(rgb(pal.text))
                .children(
                    text.lines()
                        .map(|line| div().child(line.to_owned()))
                        .collect::<Vec<_>>(),
                )
        });

        div()
            .id("preview")
            .flex()
            .flex_col()
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.preview_scroll)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_shrink_0()
                    .gap_3()
                    .w_full()
                    .p_4()
                    .text_color(rgb(pal.text))
                    .child(top)
                    .child(
                        div()
                            .text_lg()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(item.headline.clone()),
                    )
                    .when(!meta.is_empty(), |this| {
                        this.child(div().text_xs().text_color(rgb(pal.text_faint)).child(meta))
                    })
                    .children(dividend)
                    .children(body)
                    .child(self.news_document(detail, cx)),
            )
            .into_any_element()
    }

    /// The document part: its pages, or why not and a way to open it elsewhere.
    fn news_document(&self, detail: &NewsDetail, cx: &mut Context<Self>) -> AnyElement {
        let pal = self.palette;
        let Some(link) = detail.item.document.clone() else {
            return div().into_any_element();
        };
        let note = |text: String| div().text_xs().text_color(rgb(pal.text_dim)).child(text);
        let open = self.news_button("news-open", "Open the document elsewhere", cx, {
            let link = link.clone();

            move |_, _| crate::support::files::open_path(Path::new(&link))
        });

        let content = match &detail.doc {
            Doc::None => return div().into_any_element(),
            Doc::Unsupported => div()
                .flex()
                .flex_col()
                .gap_2()
                .child(note(
                    "Install poppler-utils to read the document here.".to_owned(),
                ))
                .child(open),
            Doc::Loading => div().child(note("Loading the document\u{2026}".to_owned())),
            Doc::Failed(reason) => div()
                .flex()
                .flex_col()
                .gap_2()
                .child(note(reason.clone()))
                .child(open),
            Doc::Ready(rendered) => {
                let total = rendered.total;
                let shown = rendered.pages.len();
                let more = total.is_some_and(|total| total > shown);

                div()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .children(rendered.pages.iter().enumerate().map(|(index, page)| {
                        let caption = match total {
                            Some(total) => format!("Page {} of {total}", index + 1),
                            None => format!("Page {}", index + 1),
                        };

                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                div()
                                    .w_full()
                                    .rounded_md()
                                    .overflow_hidden()
                                    .border_1()
                                    .border_color(rgba(pal.border))
                                    .bg(rgb(0xffffff))
                                    .child(crate::theme::picture_full_width(page.clone())),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(rgb(pal.text_faint))
                                    .child(caption),
                            )
                    }))
                    .when(more && detail.loading_more, |this| {
                        this.child(note("Drawing more pages\u{2026}".to_owned()))
                    })
                    .when(more && !detail.loading_more, |this| {
                        this.child(self.news_button(
                            "news-more",
                            "Show more pages",
                            cx,
                            |this, cx| {
                                this.more_news_pages(cx);
                            },
                        ))
                    })
                    .child(open)
            }
        };

        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .pt_1()
                    .text_xs()
                    .text_color(rgb(pal.text_faint))
                    .child("DOCUMENT"),
            )
            .child(content)
            .into_any_element()
    }

    fn news_button(
        &self,
        id: &'static str,
        label: &'static str,
        cx: &mut Context<Self>,
        action: impl Fn(&mut Self, &mut Context<Self>) + 'static,
    ) -> AnyElement {
        let pal = self.palette;

        div()
            .id(id)
            .self_start()
            .px_2()
            .py_1()
            .rounded_md()
            .cursor_pointer()
            .border_1()
            .border_color(rgba(pal.border))
            .text_xs()
            .text_color(rgb(pal.text_dim))
            .hover(|style| style.bg(rgba(pal.hover)))
            .child(label)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _event, _window, cx| {
                    cx.stop_propagation();
                    action(this, cx);
                }),
            )
            .into_any_element()
    }
}
