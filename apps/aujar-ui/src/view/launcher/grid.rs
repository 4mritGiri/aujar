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
    ops::Range,
    path::{Path, PathBuf},
    sync::atomic::Ordering,
};

/// Whether a file name is a picture the grid can show as its own thumbnail.
pub use crate::support::files::is_image_name;

/// Where each tile sits among the list's children, for grid `sections` (ranges of the
/// results, in order, none empty) drawn `cols` to a row. Every section after the first has
/// one child before its rows (its header, or the hairline between them); the first has one
/// only when the sections have `headers`.
pub fn grid_rows(sections: &[Range<usize>], cols: usize, headers: bool) -> Vec<usize> {
    let cols = cols.max(1);
    let mut rows = Vec::with_capacity(sections.last().map_or(0, |last| last.end));
    let mut child = 0;

    for (number, section) in sections.iter().enumerate() {
        if headers || number > 0 {
            child += 1;
        }

        rows.extend((0..section.len()).map(|index| child + index / cols));
        child += section.len().div_ceil(cols);
    }

    rows
}

/// Where Up (`down` false) or Down moves from tile `selected` in grid `sections` drawn `cols`
/// to a row: the tile above or below in the same column, crossing into the section above or
/// below; the last tile when that row is shorter. It stays put at the top and bottom.
pub fn grid_step(sections: &[Range<usize>], cols: usize, selected: usize, down: bool) -> usize {
    let cols = cols.max(1);
    let Some(at) = sections
        .iter()
        .position(|section| section.contains(&selected))
    else {
        return selected;
    };
    let section = &sections[at];
    let row = (selected - section.start) / cols;
    let col = (selected - section.start) % cols;
    let in_row = |section: &Range<usize>, row: usize| {
        (section.start + row * cols + col).min(section.end.saturating_sub(1))
    };

    if down {
        if section.start + (row + 1) * cols < section.end {
            in_row(section, row + 1)
        } else {
            sections
                .get(at + 1)
                .map_or(selected, |next| in_row(next, 0))
        }
    } else if row > 0 {
        in_row(section, row - 1)
    } else {
        at.checked_sub(1).map_or(selected, |above| {
            let above = &sections[above];

            in_row(above, above.len().saturating_sub(1) / cols)
        })
    }
}

/// Tiles per row for a card `width` pixels wide: about 96 pixels each, 4 to 8 of them.
pub fn grid_columns(width: u32) -> usize {
    (width.saturating_sub(GRID_PADDING) / TILE_WIDTH).clamp(4, 8) as usize
}

/// The width a tile is given, and the grid's padding left and right together.
const TILE_WIDTH: u32 = 96;
const GRID_PADDING: u32 = 24;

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

    /// Tiles per row at the card's width now.
    pub fn grid_cols(&self) -> usize {
        grid_columns(self.settings.appearance.width)
    }

    /// The grid's sections over the results, none empty, each with its header (`None`: no
    /// header; a hairline separates it from the section above). The Applications grid has
    /// no headers: your most used applications on top, then all of them.
    pub fn grid_sections(&self) -> Vec<(Option<String>, Range<usize>)> {
        let total = self.results.len();
        let suggested = self.suggested.min(total);

        let sections = if self.is_network_grid(&self.results) {
            self.network_sections()
                .into_iter()
                .map(|(title, range)| (Some(title.to_owned()), range))
                .collect()
        } else if self.is_files_grid(&self.results) {
            match self.folder.as_deref() {
                Some(folder) => vec![(Some(super::folders::folder_label(folder)), 0..total)],
                None => vec![
                    (Some("Suggestions".to_owned()), 0..suggested),
                    (Some("Recents".to_owned()), suggested..total),
                ],
            }
        } else {
            vec![(None, 0..suggested), (None, suggested..total)]
        };

        sections
            .into_iter()
            .filter(|(_, range)| !range.is_empty())
            .collect()
    }

    /// Where each tile sits among the list's children, at the card's width now.
    pub fn grid_layout_rows(&self) -> Vec<usize> {
        let sections = self.grid_sections();
        let headers = sections.first().is_some_and(|(title, _)| title.is_some());
        let ranges: Vec<Range<usize>> = sections.into_iter().map(|(_, range)| range).collect();

        grid_rows(&ranges, self.grid_cols(), headers)
    }

    /// Move the selection across (`+-1`) the tiles, without wrapping.
    pub fn move_grid_selection(&mut self, step: isize, cx: &mut Context<Self>) {
        let last = self.results.len() as isize - 1;

        if last >= 0 {
            self.select_tile((self.selected as isize + step).clamp(0, last) as usize, cx);
        }
    }

    /// Move the selection to the tile above or below (see [`grid_step`]).
    pub fn move_grid_row(&mut self, down: bool, cx: &mut Context<Self>) {
        let ranges: Vec<Range<usize>> = self
            .grid_sections()
            .into_iter()
            .map(|(_, range)| range)
            .collect();

        self.select_tile(
            grid_step(&ranges, self.grid_cols(), self.selected, down),
            cx,
        );
    }

    fn select_tile(&mut self, index: usize, cx: &mut Context<Self>) {
        self.selected = index;
        self.confirming = None;
        self.refresh_preview();
        self.scroll_to_selected();
        cx.notify();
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
            .gap(px(6.))
            .flex_1()
            .min_w(px(0.))
            .px_1()
            .pt(px(10.))
            .pb_2()
            .rounded_xl()
            .cursor_pointer()
            // A soft tint, no outline: the tile is picked out, not boxed in.
            .when(selected, |this| this.bg(rgba(pal.row_selected)))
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
                56.
            },
        )
    }

    /// The tiles of the results `range`, `cols` to a row.
    fn push_tile_rows(
        &self,
        rows: &mut Vec<AnyElement>,
        range: Range<usize>,
        cols: usize,
        first: bool,
        cx: &mut Context<Self>,
    ) {
        let start = range.start;

        for (row, chunk) in self.results[range].chunks(cols).enumerate() {
            let mut line = div()
                .flex()
                .flex_row()
                .gap_1()
                .px_3()
                .when(first && row == 0, |this| this.pt_2());

            for (offset, hit) in chunk.iter().enumerate() {
                line = line.child(self.render_tile(start + row * cols + offset, hit, cx));
            }

            // Keep the last row's tiles the same width as the others.
            for _ in chunk.len()..cols {
                line = line.child(div().flex_1().min_w(px(0.)));
            }

            rows.push(line.into_any_element());
        }
    }

    /// The grids: the applications (most used on top), the recent files in "Suggestions"
    /// and "Recents", a folder, or the network page. One child per header or hairline, then
    /// one per row of tiles (as [`grid_rows`] counts them).
    pub fn render_grid(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let pal = self.palette;
        let cols = self.grid_cols();
        let mut rows: Vec<AnyElement> = Vec::new();

        for (number, (title, range)) in self.grid_sections().into_iter().enumerate() {
            // Without a header above it, the first row needs a little room of its own.
            let first = number == 0 && title.is_none();

            match title {
                Some(title) => rows.push(
                    div()
                        .px_5()
                        .pt_3()
                        .pb_1()
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgb(pal.text_faint))
                        .child(title)
                        .into_any_element(),
                ),
                None if number > 0 => rows.push(
                    div()
                        .mx_5()
                        .my_2()
                        .h(px(1.))
                        .bg(rgba(pal.divider))
                        .into_any_element(),
                ),
                None => {}
            }

            self.push_tile_rows(&mut rows, range, cols, first, cx);
        }

        rows
    }
}
