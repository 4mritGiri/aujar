//! Where things are in the snip window: its size for a picture, and where the picture (and
//! its frame) sits between the bars, with the conversion between window and picture pixels.

use crate::markup::{self, Area, Point};
use gpui::{Bounds, Pixels, point, px};

/// Height of the top bar (window buttons, tools, colours), including the progress line.
pub(super) const TITLE_H: f32 = 52.0;
/// Height of the action bar at the bottom.
pub(super) const BAR_H: f32 = 52.0;
/// Space around the picture.
pub(super) const STAGE_PAD: f32 = 16.0;
/// Width of the text panel on the right.
pub(super) const PANEL_W: f32 = 320.0;
/// The top bar's tools and colours must fit, however small the picture.
const MIN_W: f32 = 780.0;
const MIN_PICTURE_H: f32 = 140.0;
/// Largest share of the screen the window takes.
pub(super) const MAX_SCREEN_SHARE: f32 = 0.85;

/// The window size for a `picture` (device pixels) shown at `scale` on a `screen` (window
/// pixels), with or without the text `panel`: the picture at its real size plus the bars,
/// within limits.
pub(crate) fn window_size(
    picture: (u32, u32),
    scale: f32,
    screen: (f32, f32),
    panel: bool,
) -> (f32, f32) {
    let scale = scale.max(0.5);
    let (w, h) = (picture.0 as f32 / scale, picture.1 as f32 / scale);
    let panel = if panel { PANEL_W } else { 0.0 };

    (
        (w + 2.0 * STAGE_PAD + panel)
            .max(MIN_W + panel)
            .min(screen.0 * MAX_SCREEN_SHARE),
        (h.max(MIN_PICTURE_H) + 2.0 * STAGE_PAD + TITLE_H + BAR_H).min(screen.1 * MAX_SCREEN_SHARE),
    )
}

/// The part of a window of `viewport` size the picture may use.
pub(super) fn stage(viewport: (f32, f32), panel: bool) -> (f32, f32, f32, f32) {
    let panel = if panel { PANEL_W } else { 0.0 };

    (
        STAGE_PAD,
        TITLE_H + STAGE_PAD,
        (viewport.0 - panel - 2.0 * STAGE_PAD).max(1.0),
        (viewport.1 - TITLE_H - BAR_H - 2.0 * STAGE_PAD).max(1.0),
    )
}

/// Where the shown picture sits in the window.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Fit {
    /// Window position of the shown picture's top-left corner.
    pub(super) x: f32,
    pub(super) y: f32,
    /// Window pixels per picture pixel.
    pub(super) k: f32,
    /// The part of the full picture that is shown (the crop).
    pub(super) area: Area,
    /// Width of the frame around the picture, in window pixels (0 without one).
    pub(super) frame: f32,
}

impl Fit {
    /// Fit `area` of the picture, framed or not, into `stage` (x, y, width, height), as
    /// large as it fits (like `object-fit: contain`).
    pub(super) fn new(area: Area, stage: (f32, f32, f32, f32), framed: bool) -> Self {
        let (room_x, room_y, room_w, room_h) = stage;
        let (w, h) = (area.width.max(1) as f32, area.height.max(1) as f32);
        let pad = if framed {
            markup::frame_padding(area.width, area.height) as f32
        } else {
            0.0
        };
        let k = (room_w / (w + 2.0 * pad)).min(room_h / (h + 2.0 * pad));
        let frame = pad * k;

        Self {
            x: room_x + (room_w - (w + 2.0 * pad) * k) / 2.0 + frame,
            y: room_y + (room_h - (h + 2.0 * pad) * k) / 2.0 + frame,
            k,
            area,
            frame,
        }
    }

    /// The picture pixel under window position `at`, kept on the shown picture.
    pub(super) fn to_picture(self, at: (f32, f32)) -> Point {
        let x = self.area.left as f32 + (at.0 - self.x) / self.k;
        let y = self.area.top as f32 + (at.1 - self.y) / self.k;

        (
            x.clamp(self.area.left as f32, self.area.right() as f32),
            y.clamp(self.area.top as f32, self.area.bottom() as f32),
        )
    }

    pub(super) fn to_window(self, at: Point) -> gpui::Point<Pixels> {
        point(
            px(self.x + (at.0 - self.area.left as f32) * self.k),
            px(self.y + (at.1 - self.area.top as f32) * self.k),
        )
    }

    pub(super) fn contains(self, at: (f32, f32)) -> bool {
        let (w, h) = self.size();

        at.0 >= self.x && at.1 >= self.y && at.0 <= self.x + w && at.1 <= self.y + h
    }

    /// The shown picture's size in window pixels.
    pub(super) fn size(self) -> (f32, f32) {
        (
            self.area.width as f32 * self.k,
            self.area.height as f32 * self.k,
        )
    }

    /// `area` (full picture pixels) in window pixels.
    pub(super) fn bounds(self, area: Area) -> Bounds<Pixels> {
        let from = (area.left as f32, area.top as f32);
        let to = (area.right() as f32, area.bottom() as f32);

        Bounds::from_corners(self.to_window(from), self.to_window(to))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_fits_the_picture_and_the_bars() {
        // A 1600x500 picture from a 200 % display is 800x250 window pixels, plus the bars.
        assert_eq!(
            window_size((1600, 500), 2.0, (1920.0, 1080.0), false),
            (
                800.0 + 2.0 * STAGE_PAD,
                250.0 + 2.0 * STAGE_PAD + TITLE_H + BAR_H
            )
        );
        // The text panel widens it.
        assert_eq!(
            window_size((1600, 500), 2.0, (1920.0, 1080.0), true).0,
            800.0 + 2.0 * STAGE_PAD + PANEL_W
        );
        // Small pictures still fit the top bar.
        assert_eq!(window_size((50, 20), 1.0, (1920.0, 1080.0), false).0, MIN_W);
        // Huge ones stay within the screen.
        let (w, h) = window_size((8000, 6000), 1.0, (1920.0, 1080.0), true);
        assert!(w <= 1920.0 * MAX_SCREEN_SHARE && h <= 1080.0 * MAX_SCREEN_SHARE);
    }

    #[test]
    fn window_points_map_to_picture_pixels_and_back() {
        let area = Area {
            left: 100,
            top: 50,
            width: 400,
            height: 200,
        };
        let fit = Fit::new(area, (10.0, 20.0, 800.0, 388.0), false);

        assert!((fit.k - 1.94).abs() < 0.01);
        assert_eq!(fit.y, 20.0);

        let corner = fit.to_window((100.0, 50.0));

        assert_eq!((f32::from(corner.x), f32::from(corner.y)), (fit.x, fit.y));

        let middle = (fit.x + 200.0 * fit.k, fit.y + 100.0 * fit.k);
        let (x, y) = fit.to_picture(middle);

        assert!((x - 300.0).abs() < 0.01 && (y - 150.0).abs() < 0.01);
        assert!(fit.contains(middle));
        assert!(!fit.contains((fit.x - 1.0, fit.y)));
        // Points off the picture land on its edge.
        assert_eq!(fit.to_picture((0.0, 0.0)), (100.0, 50.0));
    }

    #[test]
    fn a_frame_shrinks_the_picture_and_surrounds_it() {
        let area = Area {
            left: 0,
            top: 0,
            width: 400,
            height: 200,
        };
        let stage = (0.0, 0.0, 600.0, 400.0);
        let plain = Fit::new(area, stage, false);
        let framed = Fit::new(area, stage, true);
        let pad = markup::frame_padding(400, 200) as f32;

        assert!(framed.k < plain.k);
        assert!((framed.frame - pad * framed.k).abs() < 0.001);
        // The framed picture and its frame stay inside the stage.
        let (w, _) = framed.size();
        assert!(framed.x - framed.frame >= -0.001);
        assert!(framed.x + w + framed.frame <= 600.001);
    }
}
