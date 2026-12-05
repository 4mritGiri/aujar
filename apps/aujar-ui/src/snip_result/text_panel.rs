//! The text panel: the text in the picture, laid out as it looks (indentation kept, for code
//! and SQL), with the box of each recognised line shown over the picture, Copy All Text and
//! Clean Indentation. Recognition runs on this computer.

use super::view::{BORDER, Style, button, icon};
use super::{SnipResult, Tone};
use crate::markup::Area;
use crate::snip::copy_with_tool;
use aujar_text_extractor::layout::{Reading, clean_indentation};
use gpui::{Context, CursorStyle, FontWeight, IntoElement, Window, div, prelude::*, px, rgb, rgba};

/// A monospace font every desktop has.
const MONO: &str = if cfg!(windows) {
    "Consolas"
} else if cfg!(target_os = "macos") {
    "Menlo"
} else {
    "DejaVu Sans Mono"
};

pub(super) struct TextPanel {
    /// `None` while reading.
    reading: Option<Result<Reading, String>>,
    /// Where the read picture was in the full picture (the crop's corner then).
    offset: (u32, u32),
    /// The text with even indentation, when chosen.
    cleaned: Option<String>,
    /// Show the line boxes over the picture.
    pub(super) overlay: bool,
}

impl TextPanel {
    /// The text as shown (and copied).
    fn text(&self) -> Option<&str> {
        match (&self.cleaned, &self.reading) {
            (Some(cleaned), _) => Some(cleaned),
            (None, Some(Ok(reading))) => Some(&reading.text),
            _ => None,
        }
    }

    /// The recognised lines' boxes, in full picture pixels, for the overlay.
    pub(super) fn line_areas(&self) -> Vec<Area> {
        let Some(Ok(reading)) = &self.reading else {
            return Vec::new();
        };

        reading
            .lines
            .iter()
            .map(|line| Area {
                left: line.left + self.offset.0,
                top: line.top + self.offset.1,
                width: line.width,
                height: line.height,
            })
            .collect()
    }
}

impl SnipResult {
    /// Open the panel and read the picture, or close it.
    pub(super) fn toggle_text_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.text_panel.take().is_some() {
            self.resize_for_panel(window, cx);
            cx.notify();
            return;
        }

        self.finish_text(window, cx);

        let picture = self.shown.clone();
        let crop = self.edits().shown_area(&self.picture);
        let settings = aujar_config::Settings::load_or_default().text_extractor;
        let engine = settings.engine.parse().unwrap_or_default();
        let languages = settings.languages;

        self.text_panel = Some(TextPanel {
            reading: None,
            offset: (crop.left, crop.top),
            cleaned: None,
            overlay: true,
        });
        self.resize_for_panel(window, cx);
        cx.notify();

        cx.spawn_in(window, async move |this, cx| {
            let reading = cx
                .background_executor()
                .spawn(async move {
                    aujar_text_extractor::read_layout(&picture, &languages, engine)
                        .map_err(|error| format!("{error:#}"))
                })
                .await;

            let _ = this.update(cx, |this, cx| {
                if let Some(panel) = &mut this.text_panel {
                    panel.reading = Some(reading);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn copy_all_text(&mut self, cx: &mut Context<Self>) {
        let Some(text) = self.text_panel.as_ref().and_then(TextPanel::text) else {
            return;
        };
        let copied = copy_with_tool(text.as_bytes(), "text/plain;charset=utf-8");

        // The picture is no longer what is on the clipboard.
        self.copies += 1;
        self.set_status(
            match copied {
                Ok(()) => (Tone::Ok, "Text copied".to_owned()),
                Err(error) => (Tone::Error, error),
            },
            cx,
        );
    }

    fn toggle_clean(&mut self, cx: &mut Context<Self>) {
        if let Some(panel) = &mut self.text_panel {
            panel.cleaned = match (&panel.cleaned, &panel.reading) {
                (None, Some(Ok(reading))) => Some(clean_indentation(&reading.text)),
                _ => None,
            };
            cx.notify();
        }
    }

    pub(super) fn text_panel_view(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let panel = self.text_panel.as_ref()?;
        let (body, detail) = match &panel.reading {
            None => ("Reading text\u{2026}".to_owned(), "100% offline".to_owned()),
            Some(Err(error)) => (error.clone(), "100% offline".to_owned()),
            Some(Ok(reading)) => (
                match panel.text() {
                    Some("") | None => "No text found.".to_owned(),
                    Some(text) => text.to_owned(),
                },
                format!(
                    "100% offline \u{b7} {} ({})",
                    reading.engine,
                    reading.languages.join("+")
                ),
            ),
        };
        let has_text = panel.text().is_some_and(|text| !text.is_empty());
        let overlay = panel.overlay;
        let cleaned = panel.cleaned.is_some();

        Some(
            div()
                .w(px(super::layout::PANEL_W))
                .h_full()
                .flex()
                .flex_col()
                .gap_3()
                .p_4()
                .border_l_1()
                .border_color(rgba(BORDER))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(div().size(px(8.)).rounded_full().bg(rgb(0x22c55e)))
                        .child(
                            div()
                                .flex_1()
                                .text_sm()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(0xf4f4f5))
                                .child("Live Text & Code OCR"),
                        )
                        .child(
                            button("panel-close", "icons/x.svg", "", Style::Plain).on_click(
                                cx.listener(|this, _, window, cx| {
                                    this.toggle_text_panel(window, cx)
                                }),
                            ),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .text_xs()
                        .text_color(rgb(0xa1a1aa))
                        .child(div().flex_1().min_w_0().truncate().child(detail))
                        .child(
                            div()
                                .id("panel-overlay")
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap_1p5()
                                .cursor(CursorStyle::PointingHand)
                                .child(
                                    div()
                                        .size(px(14.))
                                        .rounded(px(3.))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .when(overlay, |d| d.bg(rgb(0x2563eb)))
                                        .when(!overlay, |d| {
                                            d.border_1().border_color(rgba(0xffffff4d))
                                        })
                                        .when(overlay, |d| {
                                            d.child(icon("icons/check.svg", 10.0, rgb(0xffffff)))
                                        }),
                                )
                                .child("Show Overlay")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    if let Some(panel) = &mut this.text_panel {
                                        panel.overlay = !panel.overlay;
                                        cx.notify();
                                    }
                                })),
                        ),
                )
                .child(
                    div()
                        .id("panel-text")
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scroll()
                        .p_3()
                        .rounded_lg()
                        .bg(rgb(0x0b0b10))
                        .border_1()
                        .border_color(rgba(BORDER))
                        .font_family(MONO)
                        .text_xs()
                        .line_height(px(18.))
                        .text_color(rgb(if has_text { 0x86efac } else { 0xa1a1aa }))
                        .child(body),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .gap_2()
                        .child(
                            button(
                                "panel-copy",
                                "icons/copy.svg",
                                "Copy All Text",
                                Style::Primary,
                            )
                            .flex_1()
                            .justify_center()
                            .on_click(cx.listener(|this, _, _, cx| this.copy_all_text(cx))),
                        )
                        .child(
                            button(
                                "panel-clean",
                                "icons/code.svg",
                                if cleaned {
                                    "Original Layout"
                                } else {
                                    "Clean Indentation"
                                },
                                Style::Muted,
                            )
                            .flex_1()
                            .justify_center()
                            .on_click(cx.listener(|this, _, _, cx| this.toggle_clean(cx))),
                        ),
                ),
        )
    }
}
