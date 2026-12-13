//! The preview of a file, folder, application or clipboard entry: a compact header (picture,
//! name, kind) with its actions, then what it holds, readable in place (a picture at the pane's
//! width, a PDF's pages, a text file's lines, a folder's names) and its details last. The pane
//! scrolls (wheel, PgUp/PgDn), and the full-width button gives it the whole window.

use super::file_view::{CopyText, Pages, has_text_to_copy};
use super::launcher_view::LauncherView;
use super::preview::Preview;
use crate::model::kind_meta;
use crate::theme::rounded_px;
use aujar_ipc::SearchHit;
use gpui::{AnyElement, Context, FontWeight, SharedString, div, img, prelude::*, px, rgb, rgba};
use std::path::PathBuf;

/// A monospace font every desktop has.
const MONO: &str = if cfg!(windows) {
    "Consolas"
} else if cfg!(target_os = "macos") {
    "Menlo"
} else {
    "DejaVu Sans Mono"
};

/// What a preview button does.
#[derive(Clone, Copy)]
enum Action {
    Open,
    Reveal,
    CopyText,
    MorePages,
}

impl LauncherView {
    pub(super) fn render_item_pane(
        &self,
        hit: &SearchHit,
        preview: &Preview,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let pal = self.palette;

        self.start_file_pages(cx);

        let header = div()
            .flex()
            .flex_row()
            .items_center()
            .gap_3()
            .child(self.leading(hit, 44.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w(px(0.))
                    .gap_0p5()
                    .child(
                        div()
                            .text_base()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(pal.text))
                            .line_clamp(2)
                            .child(preview.title.clone()),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(pal.text_dim))
                            .truncate()
                            .child(preview.summary()),
                    ),
            );

        let is_file = matches!(hit.kind.as_str(), "file" | "folder");
        let launchable = is_file || hit.kind == "application";
        let file_view = self
            .file_view
            .as_ref()
            .filter(|view| preview.file.as_ref() == Some(&view.path));
        let copyable = file_view.is_some_and(|view| has_text_to_copy(&view.path));

        let actions = launchable.then(|| {
            let copy_label = match file_view.map(|view| &view.copy) {
                Some(CopyText::Working) => "Reading text\u{2026}",
                _ => "Copy text",
            };

            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .gap_2()
                .child(self.pane_button(
                    "pane-open",
                    kind_meta(&hit.kind).1,
                    Some("icons/enter.svg"),
                    true,
                    Action::Open,
                    cx,
                ))
                .when(is_file, |this| {
                    this.child(self.pane_button(
                        "pane-reveal",
                        "Show in Folder",
                        Some("icons/folder.svg"),
                        false,
                        Action::Reveal,
                        cx,
                    ))
                })
                .when(copyable, |this| {
                    this.child(self.pane_button(
                        "pane-copy-text",
                        copy_label,
                        Some("icons/scan-text.svg"),
                        false,
                        Action::CopyText,
                        cx,
                    ))
                })
        });

        let copy_note = file_view.and_then(|view| match &view.copy {
            CopyText::Done(note) => Some((note.clone(), pal.positive)),
            CopyText::Failed(reason) => Some((reason.clone(), pal.negative)),
            CopyText::Idle | CopyText::Working => None,
        });

        let quick = self.render_quick_settings(&hit.kind, false, cx);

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
                    .child(header)
                    .children(actions)
                    .children(
                        copy_note.map(|(note, color)| {
                            div().text_xs().text_color(rgb(color)).child(note)
                        }),
                    )
                    .children(quick)
                    .children(self.render_item_contents(preview, cx))
                    .children(self.render_item_details(preview)),
            )
            .into_any_element()
    }

    /// What the item holds: the PDF's pages, the picture, the text or the folder's names.
    fn render_item_contents(&self, preview: &Preview, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let pal = self.palette;
        let pages = self
            .file_view
            .as_ref()
            .filter(|view| preview.file.as_ref() == Some(&view.path))
            .map(|view| (&view.pages, view.loading_more));
        let mut out: Vec<AnyElement> = Vec::new();

        let caption = |text: String| {
            div()
                .w_full()
                .text_center()
                .text_xs()
                .text_color(rgb(pal.text_faint))
                .child(text)
                .into_any_element()
        };

        match pages {
            Some((Pages::Ready(rendered), loading_more)) => {
                let count = rendered.pages.len();

                for (index, page) in rendered.pages.iter().enumerate() {
                    out.push(self.paper(page.clone()));
                    out.push(caption(match rendered.total {
                        Some(total) => format!("Page {} of {total}", index + 1),
                        None => format!("Page {}", index + 1),
                    }));
                }

                if loading_more {
                    out.push(caption("Drawing more pages\u{2026}".to_owned()));
                } else if rendered.total.is_some_and(|total| total > count) {
                    out.push(
                        div()
                            .flex()
                            .justify_center()
                            .child(self.pane_button(
                                "pane-more-pages",
                                "Show more pages",
                                None,
                                false,
                                Action::MorePages,
                                cx,
                            ))
                            .into_any_element(),
                    );
                }

                return out;
            }
            // The first page's thumbnail while the sharp pages are drawn.
            Some((Pages::Loading, _)) => {
                if let Some(thumb) = preview.image.clone() {
                    out.push(self.paper(thumb));
                }

                out.push(caption("Drawing pages\u{2026}".to_owned()));

                return out;
            }
            Some((Pages::Failed(reason), _)) => {
                if let Some(thumb) = preview.image.clone() {
                    out.push(self.paper(thumb));
                }

                out.push(caption(reason.clone()));

                return out;
            }
            Some((Pages::None, _)) | None => {}
        }

        if let Some(path) = preview.image.clone() {
            // The whole picture at the pane's width; a tall one scrolls.
            out.push(
                rounded_px(div(), 10.)
                    .w_full()
                    .overflow_hidden()
                    .border_1()
                    .border_color(rgba(pal.border))
                    .bg(rgba(pal.subtle))
                    .child(img(path).w_full())
                    .into_any_element(),
            );
        } else if let Some(text) = preview.text.as_deref() {
            out.push(
                rounded_px(div(), 10.)
                    .flex()
                    .flex_col()
                    .w_full()
                    .p_3()
                    .border_1()
                    .border_color(rgba(pal.border))
                    .bg(rgba(pal.subtle))
                    .font_family(MONO)
                    .text_xs()
                    .text_color(rgb(pal.text))
                    .children(text.lines().map(|line| {
                        // An empty line keeps its height.
                        div()
                            .min_h(px(14.))
                            .child(SharedString::from(line.to_owned()))
                    }))
                    .into_any_element(),
            );
        }

        if !preview.entries.is_empty() {
            out.push(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(self.section_label("Contents"))
                    .children(preview.entries.iter().map(|name| {
                        div()
                            .text_sm()
                            .text_color(rgb(pal.text_dim))
                            .truncate()
                            .child(name.clone())
                    }))
                    .into_any_element(),
            );
        }

        out
    }

    /// A page of a document: white, edged, at the pane's width.
    fn paper(&self, page: PathBuf) -> AnyElement {
        div()
            .w_full()
            .rounded_md()
            .overflow_hidden()
            .border_1()
            .border_color(rgba(self.palette.border))
            .bg(rgb(0xffffff))
            .child(img(page).w_full())
            .into_any_element()
    }

    /// "Details": name on the left, value on the right.
    fn render_item_details(&self, preview: &Preview) -> Option<AnyElement> {
        let pal = self.palette;

        (!preview.rows.is_empty()).then(|| {
            div()
                .flex()
                .flex_col()
                .gap_1p5()
                .pt_3()
                .border_t_1()
                .border_color(rgba(pal.divider))
                .child(self.section_label("Details"))
                .children(preview.rows.iter().map(|(name, value)| {
                    div()
                        .flex()
                        .flex_row()
                        .gap_3()
                        .text_sm()
                        .child(
                            div()
                                .w(px(80.))
                                .flex_shrink_0()
                                .text_color(rgb(pal.text_faint))
                                .child((*name).to_owned()),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.))
                                .text_color(rgb(pal.text))
                                .truncate()
                                .child(value.clone()),
                        )
                }))
                .into_any_element()
        })
    }

    fn section_label(&self, text: &'static str) -> impl IntoElement {
        div()
            .text_xs()
            .font_weight(FontWeight::MEDIUM)
            .text_color(rgb(self.palette.text_faint))
            .child(text)
    }

    /// A compact button of the pane: the accent for the main action, quiet for the others.
    fn pane_button(
        &self,
        id: &'static str,
        label: &'static str,
        icon: Option<&'static str>,
        primary: bool,
        action: Action,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let pal = self.palette;
        let fg = if primary { pal.on_accent } else { pal.text };

        rounded_px(div(), 8.)
            .id(id)
            .flex()
            .flex_row()
            .items_center()
            .gap_1p5()
            .h(px(30.))
            .px_3()
            .cursor_pointer()
            .text_sm()
            .text_color(rgb(fg))
            .when(primary, |this| this.bg(rgb(pal.accent)))
            .when(!primary, |this| {
                this.bg(rgba(pal.subtle))
                    .border_1()
                    .border_color(rgba(pal.border))
                    .hover(|style| style.bg(rgba(pal.hover)))
            })
            .children(icon.map(|icon| self.glyph(icon, 14., fg)))
            .child(label)
            .on_click(cx.listener(move |this, _event, window, cx| match action {
                Action::Open => this.launch_selected(false, window, cx),
                Action::Reveal => this.launch_selected(true, window, cx),
                Action::CopyText => this.copy_file_text(cx),
                Action::MorePages => this.more_file_pages(cx),
            }))
            .into_any_element()
    }
}
