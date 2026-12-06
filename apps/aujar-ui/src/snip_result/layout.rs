//! Where things are in the snip window: its size for a picture, and where the picture (and
//! its backdrop) sits between the bars, with the conversion between window and picture pixels.

use crate::markup::{Area, Point};
use gpui::{Bounds, Pixels, point, px, size};

/// Height of the top bar (window buttons, name, undo, zoom), including the progress line.
pub(super) const TITLE_H: f32 = 48.0;
/// Height of the action bar at the bottom.
pub(super) const BAR_H: f32 = 56.0;
/// Width of the tool rail on the left.
pub(super) const RAIL_W: f32 = 52.0;
/// Space around the picture.
pub(super) const STAGE_PAD: f32 = 24.0;
/// Width of the side panel on the right.
pub(super) const PANEL_W: f32 = 320.0;
/// The action bar must fit, however small the picture.
const MIN_W: f32 = 900.0;
/// The tool rail (tools and colours) must fit.
const MIN_STAGE_H: f32 = 450.0;
/// Largest share of the screen the window takes.
pub(super) const MAX_SCREEN_SHARE: f32 = 0.85;
/// Zoom steps, as a share of the picture's real size.
const ZOOMS: [f32; 14] = [
    0.1, 0.25, 0.33, 0.5, 0.67, 0.75, 1.0, 1.25, 1.5, 2.0, 3.0, 4.0, 6.0, 8.0,
];

/// The window size for a `picture` (device pixels) shown at `scale` on a `screen` (window
/// pixels), with or without the side `panel`: the picture at its real size plus the bars,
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
        (RAIL_W + w + 2.0 * STAGE_PAD + panel)
            .max(MIN_W + panel)
            .min(screen.0 * MAX_SCREEN_SHARE),
        ((h + 2.0 * STAGE_PAD).max(MIN_STAGE_H) + TITLE_H + BAR_H).min(screen.1 * MAX_SCREEN_SHARE),
    )
}

/// The stage (between the rail, the bars and the panel) in a window of `viewport` size.
pub(super) fn stage_bounds(viewport: (f32, f32), panel: bool) -> Bounds<Pixels> {
    let panel = if panel { PANEL_W } else { 0.0 };

    Bounds::new(
        point(px(RAIL_W), px(TITLE_H)),
        size(
            px((viewport.0 - RAIL_W - panel).max(1.0)),
            px((viewport.1 - TITLE_H - BAR_H).max(1.0)),
        ),
    )
}

/// The part of the stage the picture may use when fitted: (x, y, width, height).
pub(super) fn stage(viewport: (f32, f32), panel: bool) -> (f32, f32, f32, f32) {
    let bounds = stage_bounds(viewport, panel);

    (
        f32::from(bounds.origin.x) + STAGE_PAD,
        f32::from(bounds.origin.y) + STAGE_PAD,
        (f32::from(bounds.size.width) - 2.0 * STAGE_PAD).max(1.0),
        (f32::from(bounds.size.height) - 2.0 * STAGE_PAD).max(1.0),
    )
}

/// The next zoom step from `share` (of the picture's real size), in or out.
pub(super) fn next_zoom(share: f32, zoom_in: bool) -> f32 {
    if zoom_in {
        ZOOMS
            .into_iter()
            .find(|zoom| *zoom > share * 1.01)
            .unwrap_or(ZOOMS[ZOOMS.len() - 1])
    } else {
        ZOOMS
            .into_iter()
            .rev()
            .find(|zoom| *zoom < share * 0.99)
            .unwrap_or(ZOOMS[0])
    }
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
    /// Width of the backdrop around the picture, in window pixels (0 without one).
    pub(super) frame: f32,
    /// How far the picture is moved from the middle (only when larger than the stage).
    pub(super) pan: (f32, f32),
    /// The picture is larger than the stage, so it can be moved around.
    pub(super) pannable: bool,
}

impl Fit {
    /// Put `area` of the picture, with `padding` picture pixels of backdrop around it, in
    /// `stage` (x, y, width, height): as large as it fits (like `object-fit: contain`), or at
    /// `zoom` window pixels per picture pixel, moved by `pan` when larger than the stage.
    pub(super) fn new(
        area: Area,
        stage: (f32, f32, f32, f32),
        padding: f32,
        zoom: Option<f32>,
        pan: (f32, f32),
    ) -> Self {
        let (room_x, room_y, room_w, room_h) = stage;
        let (w, h) = (
            area.width.max(1) as f32 + 2.0 * padding,
            area.height.max(1) as f32 + 2.0 * padding,
        );
        let k = zoom.unwrap_or_else(|| (room_w / w).min(room_h / h));
        let (span_w, span_h) = (w * k, h * k);
        // Larger than the stage (padding included), it may move until its edge reaches the
        // stage's edge.
        let slack = |span: f32, room: f32| ((span - room) / 2.0 - STAGE_PAD).max(0.0);
        let (slack_x, slack_y) = (slack(span_w, room_w), slack(span_h, room_h));
        let pan = (
            pan.0.clamp(-slack_x, slack_x),
            pan.1.clamp(-slack_y, slack_y),
        );
        let frame = padding * k;

        Self {
            x: room_x + (room_w - span_w) / 2.0 + pan.0 + frame,
            y: room_y + (room_h - span_h) / 2.0 + pan.1 + frame,
            k,
            area,
            frame,
            pan,
            pannable: slack_x > 0.0 || slack_y > 0.0,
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

    const STAGE: (f32, f32, f32, f32) = (10.0, 20.0, 800.0, 388.0);

    #[test]
    fn the_window_fits_the_picture_and_the_bars() {
        // A 1600x1000 picture from a 200 % display is 800x500 window pixels, plus the bars.
        assert_eq!(
            window_size((1600, 1000), 2.0, (1920.0, 1080.0), false),
            (
                RAIL_W + 800.0 + 2.0 * STAGE_PAD,
                500.0 + 2.0 * STAGE_PAD + TITLE_H + BAR_H
            )
        );
        // The side panel widens it.
        assert_eq!(
            window_size((1600, 1000), 2.0, (1920.0, 1080.0), true).0,
            RAIL_W + 800.0 + 2.0 * STAGE_PAD + PANEL_W
        );
        // Small pictures still fit the action bar and the tool rail.
        assert_eq!(
            window_size((50, 20), 1.0, (1920.0, 1080.0), false),
            (MIN_W, MIN_STAGE_H + TITLE_H + BAR_H)
        );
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
        let fit = Fit::new(area, STAGE, 0.0, None, (0.0, 0.0));

        assert!((fit.k - 1.94).abs() < 0.01);
        assert_eq!(fit.y, 20.0);
        assert!(!fit.pannable);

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
    fn a_backdrop_shrinks_the_picture_and_surrounds_it() {
        let area = Area {
            left: 0,
            top: 0,
            width: 400,
            height: 200,
        };
        let stage = (0.0, 0.0, 600.0, 400.0);
        let plain = Fit::new(area, stage, 0.0, None, (0.0, 0.0));
        let framed = Fit::new(area, stage, 40.0, None, (0.0, 0.0));

        assert!(framed.k < plain.k);
        assert!((framed.frame - 40.0 * framed.k).abs() < 0.001);
        // The picture and its backdrop stay inside the stage.
        let (w, _) = framed.size();
        assert!(framed.x - framed.frame >= -0.001);
        assert!(framed.x + w + framed.frame <= 600.001);
    }

    #[test]
    fn a_zoomed_picture_moves_only_as_far_as_its_edges() {
        let area = Area {
            left: 0,
            top: 0,
            width: 400,
            height: 200,
        };
        let fit = Fit::new(area, STAGE, 0.0, Some(4.0), (-10_000.0, 0.0));

        assert!(fit.pannable);
        assert_eq!(fit.k, 4.0);
        // Its right edge stops at the stage's right edge (plus the padding).
        let right = fit.x + fit.size().0;
        assert!((right - (STAGE.0 + STAGE.2 + STAGE_PAD)).abs() < 0.01);
        // Up and down it stays where it was put: in the middle.
        assert!(fit.pan.1.abs() < 0.001);
    }

    #[test]
    fn zoom_steps() {
        assert_eq!(next_zoom(1.0, true), 1.25);
        assert_eq!(next_zoom(1.0, false), 0.75);
        // From a fitted share between steps, to the next one.
        assert_eq!(next_zoom(0.6, true), 0.67);
        assert_eq!(next_zoom(0.6, false), 0.5);
        assert_eq!(next_zoom(8.0, true), 8.0);
    }
}
