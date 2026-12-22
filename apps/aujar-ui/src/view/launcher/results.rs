//! One row of the results list: its icon, text, shortcut hint and actions.

use super::clip_list::clip_index;
use super::drag::{DragGhost, DraggedFile, begin_external_drag};
use super::launcher_view::LauncherView;
use super::preview::action_label_for;
use crate::model::{
    definition_parts, icon_for_kind, is_card, is_dangerous, is_inert, kind_meta, price_direction,
    system_icon_names, tile_color,
};
use crate::support::files::thumb_prefix;
use crate::theme::rounded_px;
use crate::thumbs;
use aujar_config::{IconStyle, icon_theme};
use aujar_ipc::SearchHit;
use gpui::{
    AnyElement, Context, ExternalDragPayload, FileDragPaths, FontWeight, MouseButton,
    MouseDownEvent, ObjectFit, SharedString, div, img, prelude::*, px, rgb, rgba, svg,
};
use std::path::{Path, PathBuf};

impl LauncherView {
    /// A stroke icon from the embedded set, tinted `color`.
    pub fn glyph(&self, path: &'static str, size: f32, color: u32) -> impl IntoElement {
        svg()
            .path(path)
            .size(px(size))
            .flex_shrink_0()
            .text_color(rgb(color))
    }

    /// The cached small picture of a file result (a reduced photo, a PDF's first page, a video
    /// frame), once it has been made. See [`LauncherView::request_file_thumbs`].
    pub fn file_thumb(&self, hit: &SearchHit) -> Option<PathBuf> {
        if !self.settings.appearance.show_icons || hit.kind != "file" {
            return None;
        }

        let path = Path::new(hit.id.strip_prefix("files:open:")?);
        let extension = thumbs::extension_of(path);

        if !thumbs::is_picture(&extension) && !thumbs::wanted(&extension) {
            return None;
        }

        Some(thumb_prefix(path).with_extension("png")).filter(|png| png.is_file())
    }

    /// The picture file of a result's icon, when it has one to show: the application's own; with
    /// Settings › Appearance › Icons at System, the desktop theme's for folders, file types,
    /// servers, the terminal, ...; at Aujar, none of the theme's (Aujar's glyphs instead).
    fn icon_file(&self, hit: &SearchHit) -> Option<String> {
        let appearance = &self.settings.appearance;

        if !appearance.show_icons {
            return None;
        }

        let system = appearance.icons == IconStyle::System;
        // Folder and server icons come from the theme (the daemon's, the network page's).
        let themed = matches!(hit.kind.as_str(), "folder" | "file" | "network");

        if let Some(icon) = hit.icon.as_deref().filter(|_| system || !themed) {
            return Some(icon.to_owned());
        }

        if !system {
            return None;
        }

        if hit.kind == "file" {
            // A file's own picture (a photo, a PDF page) is better than its type's icon.
            if self.file_thumb(hit).is_some() {
                return None;
            }

            return icon_theme::file_icon(Path::new(hit.id.strip_prefix("files:open:")?));
        }

        match system_icon_names(&hit.kind, &hit.id) {
            [] => None,
            names => icon_theme::place_icon(names),
        }
    }

    /// A file's picture in a square tile, cropped to fill it.
    pub fn thumb_tile(&self, png: PathBuf, tile: f32) -> AnyElement {
        rounded_px(div(), (tile * 0.22).min(10.))
            .size(px(tile))
            .flex_shrink_0()
            .overflow_hidden()
            .border_1()
            .border_color(rgba(self.palette.border))
            .bg(rgba(self.palette.subtle))
            .child(img(png).size_full().object_fit(ObjectFit::Cover))
            .into_any_element()
    }

    /// The icon tile of a result: the application's own icon or the file's picture when there is
    /// one, otherwise a colored rounded square with a glyph for its kind.
    pub fn leading(&self, hit: &SearchHit, tile: f32) -> AnyElement {
        if let Some(icon) = self.icon_file(hit) {
            return img(PathBuf::from(icon))
                .size(px(tile))
                .flex_shrink_0()
                .into_any_element();
        }

        if let Some(png) = self.file_thumb(hit) {
            return self.thumb_tile(png, tile);
        }

        // An emoji or symbol: the character itself, large.
        if let Some(character) =
            crate::support::emoji::character(&hit.id).filter(|_| hit.kind == "emoji")
        {
            return div()
                .flex()
                .items_center()
                .justify_center()
                .size(px(tile))
                .flex_shrink_0()
                .text_size(px(tile * 0.75))
                .line_height(px(tile))
                .child(character.to_owned())
                .into_any_element();
        }

        // An application without an icon file: its initial on a stable color.
        if hit.kind == "application" {
            const PALETTE: [u32; 6] = [0x5e5ce6, 0x30a46c, 0xe5732d, 0xd6409f, 0x2f8fd8, 0x8e6bd8];

            let initial = hit
                .title
                .chars()
                .find(|c| c.is_alphanumeric())
                .map(|c| c.to_uppercase().to_string())
                .unwrap_or_else(|| "?".to_owned());
            let sum: usize = hit.title.bytes().map(usize::from).sum();

            return div()
                .flex()
                .items_center()
                .justify_center()
                .size(px(tile))
                .flex_shrink_0()
                .rounded_lg()
                .bg(rgb(PALETTE[sum % PALETTE.len()]))
                .text_color(rgb(0xffffff))
                .text_lg()
                .child(initial)
                .into_any_element();
        }

        let color = tile_color(&hit.kind, &hit.id, self.settings.appearance.accent.rgb());

        div()
            .flex()
            .items_center()
            .justify_center()
            .size(px(tile))
            .flex_shrink_0()
            .rounded_lg()
            .bg(rgb(color))
            .child(self.glyph(icon_for_kind(&hit.kind, &hit.id), tile * 0.55, 0xffffff))
            .into_any_element()
    }

    pub fn keycap(&self, label: &str) -> impl IntoElement {
        div()
            .flex()
            .items_center()
            .justify_center()
            .h(px(18.))
            .min_w(px(18.))
            .px_1p5()
            .rounded(px(5.))
            .border_1()
            .border_color(rgba(self.palette.keycap_border))
            .bg(rgba(self.palette.subtle))
            .text_xs()
            .text_color(rgb(self.palette.text_dim))
            .child(label.to_owned())
    }

    pub fn render_row(&self, index: usize, hit: &SearchHit, cx: &mut Context<Self>) -> AnyElement {
        let pal = self.palette;
        let selected = index == self.selected;
        let dangerous = is_dangerous(&hit.id);
        let confirming = self.confirming.as_deref() == Some(hit.id.as_str());
        let inert = is_inert(&hit.kind);
        let card = is_card(&hit.kind);

        // The selected row keeps its normal text on a soft tint (see `Palette::row_selected`).
        let title_color = if selected && dangerous {
            rgb(pal.danger)
        } else if inert && !selected {
            rgb(pal.text_dim)
        } else {
            rgb(pal.text)
        };
        let sub_color = rgb(pal.text_dim);

        let base = div()
            .id(SharedString::from(format!("row-{index}")))
            .flex()
            .flex_row()
            .items_center()
            .gap_3()
            .mx_2()
            .px_3()
            .rounded_xl()
            // An invisible hairline: keeps every row the height it always had.
            .border_1()
            .border_color(gpui::transparent_black())
            .cursor_pointer()
            .on_click(
                cx.listener(move |this, event: &gpui::ClickEvent, window, cx| {
                    let modifiers = event.modifiers();

                    // Clipboard rows: Ctrl+click marks one, Shift+click a range (to delete
                    // together); a plain click with rows marked marks or unmarks it too.
                    if this.clip_filter().is_some()
                        && (modifiers.control || modifiers.shift || !this.clip_marks.is_empty())
                    {
                        this.mark_clip(index, modifiers.shift, cx);
                        return;
                    }

                    // Like Finder and Spotlight: one click selects (and previews), a double-click
                    // opens; a folder opens right here.
                    if event.click_count() >= 2 {
                        this.selected = index;
                        this.launch_selected(false, window, cx);
                    } else {
                        this.select_row(index, cx);
                    }
                }),
            )
            // Right-click: the actions menu at the pointer.
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, event: &MouseDownEvent, _window, cx| {
                    let at = (f32::from(event.position.x), f32::from(event.position.y));

                    this.open_menu(index, Some(at), cx);
                    cx.stop_propagation();
                }),
            );

        // Files and folders can be dragged out of the window into other applications.
        let base = match hit.id.strip_prefix("files:open:") {
            Some(path) if hit.kind == "file" || hit.kind == "folder" => {
                let dragged = DraggedFile {
                    path: PathBuf::from(path),
                    is_dir: hit.kind == "folder",
                    title: hit.title.clone(),
                };
                let accent = pal.accent;

                base.on_drag(dragged, move |dragged, _offset, _window, cx| {
                    let title = dragged.title.clone();

                    cx.new(|_| DragGhost { title, accent })
                })
                .external_drag_payload::<DraggedFile>(|dragged, _window, _cx| {
                    begin_external_drag();

                    Some(ExternalDragPayload::Files(FileDragPaths::new([(
                        dragged.path.clone(),
                        dragged.is_dir,
                    )])))
                })
            }
            _ => base,
        };

        // The selected row is a soft tint with no outline, like Spotlight's and the grid's tiles.
        let base = if selected {
            base.bg(rgba(if dangerous {
                pal.row_selected_danger
            } else {
                pal.row_selected
            }))
        } else {
            base.hover(|style| style.bg(rgba(pal.hover)))
        };

        let (kind_label, _) = kind_meta(&hit.kind);
        let action_label = action_label_for(hit);

        let trailing = div()
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .flex_shrink_0()
            .text_xs()
            .text_color(if selected {
                rgb(pal.text_dim)
            } else {
                rgb(pal.text_faint)
            })
            .child(if selected {
                if confirming {
                    "Enter again"
                } else {
                    action_label
                }
            } else if hit.kind == "clip" {
                // Every row of the clipboard view is a clip: no need to say so.
                ""
            } else {
                kind_label
            })
            // Enter, as a small keycap: what the key does is written beside it.
            .when(selected && !inert, |this| {
                this.child(
                    rounded_px(div(), 6.)
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(22.))
                        .bg(rgba(pal.subtle))
                        .border_1()
                        .border_color(rgba(pal.keycap_border))
                        .child(self.glyph("icons/enter.svg", 12., pal.text_dim)),
                )
            });

        if hit.kind == "calculation" {
            // The answer is the star, like Spotlight's calculator.
            return base
                .py_3()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .child(
                            div()
                                .text_xs()
                                .text_color(sub_color)
                                .child(hit.subtitle.clone().unwrap_or_else(|| "Answer".to_owned())),
                        )
                        .child(
                            div()
                                .text_3xl()
                                .text_color(title_color)
                                .child(hit.title.clone()),
                        ),
                )
                .child(trailing)
                .into_any_element();
        }

        if card {
            // Weather, quotes, scores and definitions: a larger row with the key facts.
            let first_definition = (hit.kind == "definition")
                .then(|| {
                    hit.detail
                        .as_deref()
                        .map(|detail| definition_parts(detail).0)
                })
                .flatten()
                .filter(|text| !text.is_empty());

            let subtitle_color = match (
                hit.kind.as_str(),
                hit.subtitle.as_deref().and_then(price_direction),
            ) {
                ("stock", Some(up)) if !selected => {
                    rgb(if up { pal.positive } else { pal.negative })
                }
                _ => sub_color,
            };

            return base
                .py_3()
                .child(self.leading(hit, 44.))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .overflow_hidden()
                        .gap_0p5()
                        .child(
                            div()
                                .text_xl()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(title_color)
                                .truncate()
                                .child(hit.title.clone()),
                        )
                        .when_some(hit.subtitle.clone(), |this, subtitle| {
                            this.child(
                                div()
                                    .text_sm()
                                    .text_color(subtitle_color)
                                    .truncate()
                                    .child(subtitle),
                            )
                        })
                        .when_some(first_definition, |this, text| {
                            this.child(
                                div()
                                    .text_sm()
                                    .text_color(sub_color)
                                    .line_clamp(2)
                                    .child(text),
                            )
                        }),
                )
                .child(trailing)
                .into_any_element();
        }

        let subtitle = if confirming {
            Some("Press Enter again to confirm".to_owned())
        } else {
            hit.subtitle.clone()
        };

        // Clipboard rows get Pin, Copy and Remove buttons on the selected row and on the row
        // under the pointer. A pinned row keeps its lit pin in view, so the state shows.
        let row_group = SharedString::from(format!("clip-row-{index}"));
        let clip_buttons = (hit.kind == "clip").then(|| {
            let pinned = clip_index(hit)
                .and_then(|index| self.clips.get(index))
                .is_some_and(|clip| clip.pinned);
            let pin_hit = hit.clone();
            let remove_hit = hit.clone();

            div()
                .flex()
                .flex_row()
                .items_center()
                .gap_1()
                .flex_shrink_0()
                .child(
                    self.clip_button(
                        index,
                        "pin",
                        "icons/pin.svg",
                        if pinned { "Unpin" } else { "Pin to top" },
                        if pinned { pal.accent } else { pal.text_dim },
                        pal.hover,
                        selected || pinned,
                        &row_group,
                    )
                    .when(pinned, |this| this.bg(rgba(pal.accent_soft)))
                    .on_click(cx.listener(move |this, _event, _window, cx| {
                        cx.stop_propagation();
                        this.toggle_pin(&pin_hit, cx);
                    })),
                )
                .child(
                    self.clip_button(
                        index,
                        "copy",
                        "icons/copy.svg",
                        "Copy",
                        pal.text_dim,
                        pal.hover,
                        selected,
                        &row_group,
                    )
                    .on_click(cx.listener(move |this, _event, window, cx| {
                        cx.stop_propagation();
                        this.selected = index;
                        this.launch_selected(false, window, cx);
                    })),
                )
                .child(
                    // Red, and a red wash on hover: it deletes (after asking).
                    self.clip_button(
                        index,
                        "remove",
                        "icons/trash.svg",
                        "Remove from history",
                        pal.danger,
                        (pal.danger << 8) | 0x2e,
                        selected,
                        &row_group,
                    )
                    .on_click(cx.listener(move |this, _event, _window, cx| {
                        cx.stop_propagation();
                        this.ask_remove_clip(&remove_hit, cx);
                    })),
                )
        });

        // With rows marked, every clipboard row shows whether it is one of them.
        let marked = hit.kind == "clip" && self.is_clip_marked(index);
        let checkbox = (hit.kind == "clip" && !self.clip_marks.is_empty()).then(|| {
            div()
                .flex()
                .items_center()
                .justify_center()
                .size(px(18.))
                .flex_shrink_0()
                .rounded_full()
                .border_1()
                .when(marked, |this| {
                    this.bg(rgb(pal.accent))
                        .border_color(rgb(pal.accent))
                        .child(self.glyph("icons/check.svg", 11., pal.on_accent))
                })
                .when(!marked, |this| this.border_color(rgba(pal.keycap_border)))
        });

        base.py_2()
            .when(hit.kind == "clip", |this| this.group(row_group.clone()))
            .when(marked && !selected, |this| this.bg(rgba(pal.accent_soft)))
            .children(checkbox)
            .child(self.leading(hit, 32.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .overflow_hidden()
                    .child(
                        div()
                            .text_base()
                            .text_color(title_color)
                            .truncate()
                            .child(hit.title.clone()),
                    )
                    .when_some(subtitle, |this, subtitle| {
                        this.child(
                            div()
                                .text_xs()
                                .text_color(sub_color)
                                .truncate()
                                .child(subtitle),
                        )
                    }),
            )
            // A clipboard row's buttons replace "Copy ↵" (the footer still says it).
            .when(clip_buttons.is_none(), |this| this.child(trailing))
            .when_some(clip_buttons, |this, buttons| this.child(buttons))
            .into_any_element()
    }

    /// One small round button of a clipboard row: shown on the selected row, on the row under
    /// the pointer, or always when `visible`.
    #[allow(clippy::too_many_arguments)]
    fn clip_button(
        &self,
        index: usize,
        name: &str,
        icon: &'static str,
        tip: &'static str,
        color: u32,
        hover: u32,
        visible: bool,
        row_group: &SharedString,
    ) -> gpui::Stateful<gpui::Div> {
        rounded_px(div(), 14.)
            .id(SharedString::from(format!("clip-{name}-{index}")))
            .when(!visible, |this| {
                this.opacity(0.)
                    .group_hover(row_group.clone(), |style| style.opacity(1.))
            })
            .tooltip(self.hover_tip(tip))
            .flex()
            .items_center()
            .justify_center()
            .size(px(28.))
            .flex_shrink_0()
            .cursor_pointer()
            .hover(move |style| style.bg(rgba(hover)))
            .child(self.glyph(icon, 14., color))
    }
}
