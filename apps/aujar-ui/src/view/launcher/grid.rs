//! The tile grid used for the Applications and Files views.

use super::launcher_view::LauncherView;
use super::scope::Quick;
use crate::support::files::{thumb_prefix, tile_caption};
use crate::thumbs;
use aujar_ipc::SearchHit;
use gpui::{
    AnyElement, Context, FontWeight, MouseButton, MouseDownEvent, SharedString, div, img,
    prelude::*, px, rgb, rgba,
};
use std::{
    path::{Path, PathBuf},
    sync::atomic::Ordering,
};

/// Whether a file name is a picture the grid can show as its own thumbnail.
pub use crate::support::files::is_image_name;

/// Where each tile of the Files grid sits among the list's children: a "Suggestions" header and
/// its rows (when there are suggestions), then a "Recents" header and its rows.
pub fn files_grid_rows(suggested: usize, total: usize) -> Vec<usize> {
    sections_grid_rows(&[suggested, total.saturating_sub(suggested)])
}

/// Where each tile sits among the list's children when the grid has sections of `lengths`
/// tiles, each under its header (empty sections are left out).
pub fn sections_grid_rows(lengths: &[usize]) -> Vec<usize> {
    let mut rows = Vec::with_capacity(lengths.iter().sum());
    let mut child = 0;

    for &length in lengths.iter().filter(|length| **length > 0) {
        child += 1;
        rows.extend((0..length).map(|index| child + index / GRID_COLS));
        child += length.div_ceil(GRID_COLS);
    }

    rows
}

/// Applications per row in the Applications grid.
pub const GRID_COLS: usize = 5;

/// "View as List" in the "..." menu. The UI process outlives the launcher window, so the choice
/// lasts until the UI is restarted.
pub static APPS_AS_LIST: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn apps_as_list() -> bool {
    APPS_AS_LIST.load(Ordering::Relaxed)
}

impl LauncherView {
    /// Ask for the small pictures of the first file results (reduced photos, PDF pages, video
    /// frames, documents) that are not cached yet. They are made one at a time and the rows and
    /// tiles redraw as they appear.
    pub fn request_file_thumbs(&self, hits: &[SearchHit]) {
        if !self.settings.appearance.show_icons {
            return;
        }

        for hit in hits.iter().filter(|hit| hit.kind == "file").take(30) {
            let Some(path) = hit.id.strip_prefix("files:open:").map(Path::new) else {
                continue;
            };

            let extension = thumbs::extension_of(path);

            if (thumbs::is_picture(&extension) || thumbs::wanted(&extension))
                && thumbs::available(&extension)
                && !thumb_prefix(path).with_extension("png").is_file()
            {
                self.request_thumb(path);
            }
        }
    }

    /// Whether `hits` should be drawn as the Applications grid.
    pub fn is_grid_list(&self, hits: &[SearchHit]) -> bool {
        self.scoped_quick() == Some(Quick::Applications)
            && !hits.is_empty()
            && hits.iter().all(|hit| hit.kind == "application")
    }

    /// Whether `hits` should be drawn as the Files grid: the Files view with nothing typed and
    /// no file type chosen (the recent files). Typing or a chip turns it into the detailed list.
    pub fn is_files_grid(&self, hits: &[SearchHit]) -> bool {
        self.scope == Some(Quick::Files)
            && self.file_kind.is_none()
            && self.query.trim().is_empty()
            && !apps_as_list()
            && !hits.is_empty()
            && hits
                .iter()
                .all(|hit| matches!(hit.kind.as_str(), "file" | "folder"))
    }

    /// Results are drawn as a grid of tiles (Applications, the recent files, the network page),
    /// not as a list ("View as List" in the "..." menu turns the grids off).
    pub fn grid_active(&self) -> bool {
        !apps_as_list()
            && (self.is_grid_list(&self.results)
                || self.is_files_grid(&self.results)
                || self.is_network_grid(&self.results))
    }

    /// Move the selection across (`+-1`) or down (`+-GRID_COLS`) the tiles, without wrapping.
    pub fn move_grid_selection(&mut self, step: isize, cx: &mut Context<Self>) {
        let last = self.results.len() as isize - 1;

        if last >= 0 {
            self.selected = (self.selected as isize + step).clamp(0, last) as usize;
            self.confirming = None;
            self.refresh_preview();
            self.scroll_to_selected();
            cx.notify();
        }
    }

    /// One application of the grid: its icon above its name.
    fn render_tile(&self, index: usize, hit: &SearchHit, cx: &mut Context<Self>) -> AnyElement {
        let pal = self.palette;
        let selected = index == self.selected;
        let is_file = matches!(hit.kind.as_str(), "file" | "folder" | "network");

        div()
            .id(SharedString::from(format!("tile-{index}")))
            .flex()
            .flex_col()
            .items_center()
            .gap_1()
            .flex_1()
            .min_w(px(0.))
            .px_1()
            .py_2()
            .rounded_xl()
            .border_1()
            .border_color(gpui::transparent_black())
            .cursor_pointer()
            .when(selected, |this| {
                this.bg(rgba(pal.row_selected))
                    .border_color(rgba(pal.row_selected_edge))
            })
            .when(!selected, |this| {
                this.hover(|style| style.bg(rgba(pal.hover)))
            })
            .child(self.tile_icon(hit))
            .child(
                div()
                    .w_full()
                    .text_xs()
                    .text_center()
                    // File names get two lines; an application's name fits on one.
                    .when(is_file, |this| this.line_clamp(2))
                    .when(!is_file, |this| this.truncate())
                    .text_color(rgb(pal.text))
                    .child(hit.title.clone()),
            )
            // Under a file or folder, as in a file manager: "8 items", "57 KB".
            .when_some(tile_caption(hit).filter(|_| is_file), |this, caption| {
                this.child(
                    div()
                        .w_full()
                        .text_center()
                        .truncate()
                        .text_size(px(11.))
                        .text_color(rgb(if selected {
                            pal.text_dim
                        } else {
                            pal.text_faint
                        }))
                        .child(caption.to_owned()),
                )
            })
            // One click selects, a double-click opens (a folder opens right here).
            .on_click(
                cx.listener(move |this, event: &gpui::ClickEvent, window, cx| {
                    if event.click_count() >= 2 {
                        this.selected = index;
                        this.launch_selected(false, window, cx);
                    } else {
                        this.select_row(index, cx);
                    }
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, event: &MouseDownEvent, _window, cx| {
                    let at = (f32::from(event.position.x), f32::from(event.position.y));

                    this.open_menu(index, Some(at), cx);
                    cx.stop_propagation();
                }),
            )
            .into_any_element()
    }

    /// The picture of a tile: a file's small picture once made (a picture file shows itself
    /// meanwhile), anything else its icon.
    fn tile_icon(&self, hit: &SearchHit) -> AnyElement {
        if let Some(png) = self.file_thumb(hit) {
            return img(png)
                .size(px(52.))
                .rounded_md()
                .flex_shrink_0()
                .into_any_element();
        }

        if self.settings.appearance.show_icons && hit.kind == "file" && is_image_name(&hit.title) {
            if let Some(path) = hit.id.strip_prefix("files:open:") {
                return img(PathBuf::from(path))
                    .size(px(52.))
                    .rounded_md()
                    .flex_shrink_0()
                    .into_any_element();
            }
        }

        self.leading(
            hit,
            if matches!(hit.kind.as_str(), "file" | "folder" | "network") {
                52.
            } else {
                48.
            },
        )
    }

    /// A titled block of tiles, `GRID_COLS` to a row: the results `range` of the list.
    fn push_grid_section(
        &self,
        rows: &mut Vec<AnyElement>,
        title: &str,
        range: std::ops::Range<usize>,
        cx: &mut Context<Self>,
    ) {
        let pal = self.palette;
        let start = range.start;

        rows.push(
            div()
                .px_5()
                .pt_3()
                .pb_1()
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(rgb(pal.text_faint))
                .child(title.to_owned())
                .into_any_element(),
        );

        for (row, chunk) in self.results[range].chunks(GRID_COLS).enumerate() {
            let mut line = div().flex().flex_row().gap_1().px_3();

            for (offset, hit) in chunk.iter().enumerate() {
                line = line.child(self.render_tile(start + row * GRID_COLS + offset, hit, cx));
            }

            // Keep the last row's tiles the same width as the others.
            for _ in chunk.len()..GRID_COLS {
                line = line.child(div().flex_1().min_w(px(0.)));
            }

            rows.push(line.into_any_element());
        }
    }

    /// The grids: all the applications, or the recent files in "Suggestions" and "Recents".
    pub fn render_grid(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut rows: Vec<AnyElement> = Vec::new();

        if self.is_network_grid(&self.results) {
            for (title, range) in self.network_sections() {
                self.push_grid_section(&mut rows, title, range, cx);
            }
        } else if let Some(folder) = self
            .folder
            .as_deref()
            .filter(|_| self.is_files_grid(&self.results))
        {
            let name = super::folders::folder_label(folder);

            self.push_grid_section(&mut rows, &name, 0..self.results.len(), cx);
        } else if self.is_files_grid(&self.results) {
            let suggested = self.suggested.min(self.results.len());

            if suggested > 0 {
                self.push_grid_section(&mut rows, "Suggestions", 0..suggested, cx);
            }

            if self.results.len() > suggested {
                self.push_grid_section(&mut rows, "Recents", suggested..self.results.len(), cx);
            }
        } else {
            self.push_grid_section(&mut rows, "Applications", 0..self.results.len(), cx);
        }

        rows
    }
}
