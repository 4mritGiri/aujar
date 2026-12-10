//! Paints the weather scene's marks with one canvas: strokes for drops and bolts, round quads
//! for droplets, flakes and beads, filled paths for clouds and for gathered water and snow.
//! One canvas per frame is far cheaper than an element per drop, and allows slanted rain.

use crate::weather_scene::{self, Layer, Mark, Scene};
use gpui::{
    AnyElement, Bounds, FillOptions, FillRule, PathBuilder, PathStyle, Pixels, Window, canvas,
    fill, linear_color_stop, linear_gradient, point, prelude::*, px, rgba, size,
};

/// Water is tinted blue; everything else is white.
const WATER: u32 = 0xa9d0f5;
const WHITE: u32 = 0xffffff;

/// `0xRRGGBB` at `alpha` (0..1) as `0xRRGGBBAA`.
fn tint(color: u32, alpha: f32) -> u32 {
    (color << 8) | (alpha.clamp(0.0, 1.0) * 255.0).round() as u32
}

/// A circle added to `path` as two half arcs (same direction for every circle, so a
/// non-zero fill joins overlapping circles into one shape).
fn circle(
    path: &mut PathBuilder,
    at: impl Fn(f32, f32) -> gpui::Point<Pixels>,
    x: f32,
    y: f32,
    r: f32,
) {
    let radii = point(px(r), px(r));

    path.move_to(at(x + r, y));
    path.arc_to(radii, px(0.), false, true, at(x - r, y));
    path.arc_to(radii, px(0.), false, true, at(x + r, y));
    path.close();
}

/// Paint `marks` inside `bounds`, every alpha scaled by `strength`.
pub(crate) fn paint(marks: &[Mark], bounds: Bounds<Pixels>, strength: f32, window: &mut Window) {
    let (left, top) = (f32::from(bounds.origin.x), f32::from(bounds.origin.y));
    let (width, height) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
    let at = |x: f32, y: f32| point(px(left + x), px(top + y));
    let white = |alpha: f32| rgba(tint(WHITE, alpha * strength));

    for mark in marks {
        match mark {
            Mark::Line {
                from,
                to,
                width,
                alpha,
            } => {
                let mut line = PathBuilder::stroke(px(*width));

                line.move_to(at(from.0, from.1));
                line.line_to(at(to.0, to.1));

                if let Ok(path) = line.build() {
                    window.paint_path(path, white(*alpha));
                }
            }
            Mark::Polyline {
                points,
                width,
                alpha,
            } => {
                let mut stroke = PathBuilder::stroke(px(*width));
                let mut points = points.iter();

                let Some(first) = points.next() else {
                    continue;
                };

                stroke.move_to(at(first.0, first.1));

                for (x, y) in points {
                    stroke.line_to(at(*x, *y));
                }

                if let Ok(path) = stroke.build() {
                    window.paint_path(path, white(*alpha));
                }
            }
            Mark::Disc {
                center,
                radius,
                alpha,
            } => window.paint_quad(
                fill(
                    Bounds::new(
                        at(center.0 - radius, center.1 - radius),
                        size(px(radius * 2.0), px(radius * 2.0)),
                    ),
                    white(*alpha),
                )
                .corner_radii(px(*radius)),
            ),
            Mark::Ellipse {
                center,
                radii,
                alpha,
            } => window.paint_quad(
                fill(
                    Bounds::new(
                        at(center.0 - radii.0, center.1 - radii.1),
                        size(px(radii.0 * 2.0), px(radii.1 * 2.0)),
                    ),
                    white(*alpha),
                )
                .corner_radii(px(radii.0.min(radii.1))),
            ),
            Mark::Cloud { puffs, alpha } => {
                let mut cloud = PathBuilder::fill().with_style(PathStyle::Fill(FillOptions {
                    fill_rule: FillRule::NonZero,
                }));

                for (x, y, r) in puffs {
                    circle(&mut cloud, at, *x, *y, *r);
                }

                if let Ok(path) = cloud.build() {
                    window.paint_path(path, white(*alpha));
                }
            }
            Mark::Ground { edge, snow, alpha } => {
                let (Some(first), Some(last)) = (edge.first(), edge.last()) else {
                    continue;
                };
                let mut ground = PathBuilder::fill();

                ground.move_to(at(first.0, height));

                for (x, y) in edge {
                    ground.line_to(at(*x, *y));
                }

                ground.line_to(at(last.0, height));
                ground.close();

                let color = if *snow { WHITE } else { WATER };
                // Brighter at the surface, fading into the bottom edge.
                let surface = edge.iter().map(|(_, y)| *y).fold(height, f32::min);
                let depth = ((height - surface) / height.max(1.0)).clamp(0.0, 1.0);

                if let Ok(path) = ground.build() {
                    window.paint_path(
                        path,
                        linear_gradient(
                            180.,
                            linear_color_stop(rgba(tint(color, alpha * strength)), 1.0 - depth),
                            linear_color_stop(rgba(tint(color, alpha * strength * 0.6)), 1.0),
                        ),
                    );
                }
            }
            Mark::Flash { alpha } => window.paint_quad(fill(
                Bounds::new(at(0.0, 0.0), size(px(width), px(height))),
                white(*alpha),
            )),
        }
    }
}

/// The scene at loop position `t`, with `collected` (0..1) gathered, as a canvas that fills
/// its parent. `strength` scales every alpha (fainter over the results list).
pub(crate) fn scene_canvas(
    scene: Scene,
    t: f32,
    collected: f32,
    layer: Layer,
    strength: f32,
) -> AnyElement {
    canvas(
        |_bounds, _window, _cx| {},
        move |bounds, (), window, _cx| {
            // Laid out at the canvas's real size, whatever the caller guessed.
            let scene = Scene {
                size: (f32::from(bounds.size.width), f32::from(bounds.size.height)),
                ..scene
            };
            let marks = weather_scene::marks(&scene, t, collected, layer);

            paint(&marks, bounds, strength, window);
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
    .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tint_keeps_the_alpha_in_range() {
        assert_eq!(tint(WHITE, 0.0), 0xffffff00);
        assert_eq!(tint(WHITE, 1.0), 0xffffffff);
        assert_eq!(tint(WATER, 7.0), 0xa9d0f5ff);
    }
}
