//! The live weather: the sky behind the weather card and the weather falling over the
//! launcher, computed as plain marks (lines, discs, clouds, ground, bolts) that one canvas
//! paints. Everything is a pure function of:
//!
//! - the [`Scene`]: the sky, day or night, how hard it rains or snows ([`Intensity`]) and the
//!   size of the area;
//! - `t`, the position in the animation loop (0..1); every repeating motion runs a whole
//!   number of times per loop, so the loop restarts without a jump;
//! - `collected`, how much rain or snow has gathered since the weather was shown (0..1):
//!   water rises along the bottom and beads form on the glass; snow builds a drift.
//!
//! Realism comes from depth (near drops are longer, brighter and faster than far ones), wind
//! (rain slants, harder when it pours), splashes where drops land, flakes with soft halos,
//! puffy clouds made of overlapping circles and branching lightning.

use aujar_weather::{Intensity, Sky};
use std::f32::consts::{PI, TAU};

/// One loop of the scene, in seconds.
pub(crate) const LOOP_SECS: u64 = 24;
/// The loop position drawn when animations are off.
pub(crate) const STILL_T: f32 = 0.37;
/// Seconds for rain or snow to gather fully at moderate intensity (heavier is faster).
const COLLECT_SECS: f32 = 40.0;

/// Drops and snowflakes per 100 000 px² at moderate intensity.
const RAIN_DENSITY: f32 = 18.0;
const SNOW_DENSITY: f32 = 18.0;
const STARS: u32 = 40;
/// Part of a drop's cycle spent falling; the rest is its splash.
const FALL_SHARE: f32 = 0.82;
/// The deepest water and the highest drift, in pixels.
const MAX_WATER: f32 = 12.0;
const MAX_DRIFT: f32 = 20.0;
/// Most beads on the glass when it has rained for a while.
const MAX_BEADS: u32 = 26;

/// The two colours of the sky gradient, top and bottom, `0xRRGGBB`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Backdrop {
    pub top: u32,
    pub bottom: u32,
}

/// The gradient for `sky` by day or night. Every pair keeps white text readable.
pub(crate) const fn backdrop(sky: Sky, is_day: bool) -> Backdrop {
    let (top, bottom) = match (sky, is_day) {
        (Sky::Clear, true) => (0x1f6fc4, 0x5aa6e6),
        (Sky::Clear, false) => (0x0a0f2c, 0x232c63),
        (Sky::PartlyCloudy, true) => (0x3f78b5, 0x7fa9d2),
        (Sky::PartlyCloudy, false) => (0x121833, 0x343d62),
        (Sky::Cloudy, true) => (0x55687c, 0x8696a6),
        (Sky::Cloudy, false) => (0x1f252c, 0x414a55),
        (Sky::Fog, true) => (0x5d6771, 0x87909a),
        (Sky::Fog, false) => (0x2a2f34, 0x4b5258),
        (Sky::Drizzle | Sky::Rain, true) => (0x34475d, 0x5f7489),
        (Sky::Drizzle | Sky::Rain, false) => (0x131a24, 0x2f3c4d),
        (Sky::Snow, true) => (0x58779a, 0x8fa8c2),
        (Sky::Snow, false) => (0x252f40, 0x4f5f77),
        (Sky::Storm, _) => (0x171a26, 0x363b4f),
    };

    Backdrop { top, bottom }
}

/// What to draw: the weather, and the size of the area.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Scene {
    pub sky: Sky,
    pub is_day: bool,
    pub intensity: Intensity,
    /// Width and height in pixels.
    pub size: (f32, f32),
}

/// Which part of the scene to draw.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Layer {
    /// Glow, stars, clouds and fog (behind the weather card, when what falls is simulated over
    /// the whole launcher by `physics`).
    Sky,
    /// Everything (when the weather stays inside the card).
    Both,
}

impl Layer {
    fn sky(self) -> bool {
        matches!(self, Self::Sky | Self::Both)
    }

    fn weather(self) -> bool {
        matches!(self, Self::Both)
    }
}

/// One thing to paint. White unless said otherwise; `alpha` is 0..1.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Mark {
    /// A straight stroke (a raindrop, a bead's trail, part of a bolt).
    Line {
        from: (f32, f32),
        to: (f32, f32),
        width: f32,
        alpha: f32,
    },
    /// A filled circle (a splash droplet, a flake, a star, a bead).
    Disc {
        center: (f32, f32),
        radius: f32,
        alpha: f32,
    },
    /// A flat rounded shape (a ripple, a fog bank, the sun's glow).
    Ellipse {
        center: (f32, f32),
        radii: (f32, f32),
        alpha: f32,
    },
    /// One cloud: overlapping circles filled as a single shape (`(x, y, r)` each).
    Cloud {
        puffs: Vec<(f32, f32, f32)>,
        alpha: f32,
    },
    /// Gathered water (tinted blue) or snow, filled from `edge` down to the bottom.
    Ground {
        edge: Vec<(f32, f32)>,
        snow: bool,
        alpha: f32,
    },
    /// A stroke through several points (a water surface, a bead's wet trail).
    Polyline {
        points: Vec<(f32, f32)>,
        width: f32,
        alpha: f32,
    },
    /// The whole area lit (lightning).
    Flash { alpha: f32 },
}

/// Whether `sky` has weather to draw over the launcher.
pub(crate) const fn has_weather(sky: Sky) -> bool {
    sky.has_precipitation()
}

/// How much has gathered after `seconds` of `intensity` (0..1).
pub(crate) fn collected(seconds: f32, intensity: Intensity) -> f32 {
    if !seconds.is_finite() || seconds <= 0.0 {
        return 0.0;
    }

    (seconds * intensity.scale() / COLLECT_SECS).min(1.0)
}

/// A repeatable pseudo-random number in 0..1 for item `index` and `property`.
fn noise(index: u32, property: u32) -> f32 {
    let mut x = index.wrapping_mul(0x9E37_79B1) ^ property.wrapping_mul(0x85EB_CA77);

    x ^= x >> 15;
    x = x.wrapping_mul(0x2C1B_3C6D);
    x ^= x >> 12;

    (x & 0xFFFF) as f32 / 65535.0
}

/// Whole cycles per loop, between `min` and `max`, for item `index`.
fn cycles(index: u32, property: u32, min: u32, max: u32) -> f32 {
    (min + (noise(index, property) * (max - min + 1) as f32) as u32).min(max) as f32
}

/// `value` wrapped into 0..1.
fn frac(value: f32) -> f32 {
    value - value.floor()
}

/// How many of something fit the scene at `density` per 100 000 px², scaled by intensity.
fn count(density: f32, scene: &Scene) -> u32 {
    let area = scene.size.0.max(0.0) * scene.size.1.max(0.0);

    (density * scene.intensity.scale() * area / 100_000.0).round() as u32
}

/// Sideways drift per pixel of fall: rain slants more when it pours.
fn wind(intensity: Intensity) -> f32 {
    match intensity {
        Intensity::Light => 0.06,
        Intensity::Moderate => 0.12,
        Intensity::Heavy => 0.2,
        Intensity::Violent => 0.28,
    }
}

/// Height of the gathered water or snow at `x`, measured up from the bottom.
fn ground_height(snow: bool, x: f32, t: f32, collected: f32) -> f32 {
    if snow {
        // A drift: soft bumps that stay where they are.
        let bumps = 0.55
            + 0.25 * (x * 0.021 + 1.3).sin()
            + 0.15 * (x * 0.057 + 0.4).sin()
            + 0.05 * (x * 0.13).sin();

        MAX_DRIFT * collected * bumps
    } else {
        // Water: level, with small waves running along it.
        let waves = (x * 0.05 + TAU * t * 6.0).sin() + 0.5 * (x * 0.13 - TAU * t * 9.0).sin();

        (MAX_WATER * collected + waves * collected.min(0.4)).max(0.0)
    }
}

/// The top edge of the gathered water or snow, left to right.
fn ground_edge(snow: bool, t: f32, collected: f32, (w, h): (f32, f32)) -> Vec<(f32, f32)> {
    let steps = (w / 6.0).ceil().max(2.0) as u32;

    (0..=steps)
        .map(|step| {
            let x = w * step as f32 / steps as f32;

            (x, h - ground_height(snow, x, t, collected))
        })
        .collect()
}

/// Where item `index` lands: on a row of the list (most), or the ground at the bottom.
fn landing(index: u32, h: f32, ground: f32) -> f32 {
    if noise(index, 8) < 0.7 {
        h * (0.25 + 0.6 * noise(index, 11))
    } else {
        h - ground
    }
}

/// Rain in two depths, slanted by the wind, splashing where it lands.
fn rain(scene: &Scene, drizzle: bool, t: f32, collected: f32, out: &mut Vec<Mark>) {
    let (w, h) = scene.size;
    let slant = wind(scene.intensity);
    let drops = count(RAIN_DENSITY, scene) / if drizzle { 2 } else { 1 };

    for i in 0..drops {
        let near = noise(i, 12) > 0.45;
        let (min_len, max_len) = match (drizzle, near) {
            (true, _) => (5.0, 8.0),
            (false, true) => (14.0, 24.0),
            (false, false) => (7.0, 12.0),
        };
        let len = min_len + noise(i, 4) * (max_len - min_len);
        let speed = if near {
            cycles(i, 2, 22, 32)
        } else {
            cycles(i, 2, 14, 20)
        };
        let u = frac(noise(i, 3) + t * speed);
        // Start far enough left that the slant carries drops across the whole width.
        let start_x = noise(i, 1) * (w + h * slant) - h * slant;
        let land = landing(
            i,
            h,
            ground_height(false, start_x + h * 0.6 * slant, t, collected),
        );
        let alpha = if near { 0.32 } else { 0.16 } + noise(i, 5) * 0.14;

        if u < FALL_SHARE {
            let y = (u / FALL_SHARE) * (land + len) - len;
            let x = start_x + (y + len) * slant;

            out.push(Mark::Line {
                from: (x, y),
                to: (x + len * slant, y + len),
                width: if near { 1.4 } else { 0.8 },
                alpha,
            });
            continue;
        }

        // The splash: a ripple spreading on the surface and droplets bouncing out.
        let s = (u - FALL_SHARE) / (1.0 - FALL_SHARE);
        let fade = 1.0 - s;
        let x = start_x + (land + len) * slant;

        out.push(Mark::Ellipse {
            center: (x, land),
            radii: (2.0 + 8.0 * s, 1.0 + 1.2 * s),
            alpha: (alpha * 1.3 * fade).min(1.0),
        });

        if !near || drizzle {
            continue;
        }

        for j in 0..3 {
            let seed = i * 7 + j;
            let side = j as f32 - 1.0 + slant * 2.0;
            let reach = side * (5.0 + noise(seed, 9) * 6.0);
            let lift = 5.0 + noise(seed, 10) * 8.0;

            out.push(Mark::Disc {
                center: (x + reach * s, land - 4.0 * lift * s * (1.0 - s)),
                radius: 0.9,
                alpha: ((alpha + 0.25) * fade).min(1.0),
            });
        }
    }
}

/// Beads of rain on the glass: more the longer it rains; some slide down leaving a trail.
fn beads(scene: &Scene, t: f32, collected: f32, out: &mut Vec<Mark>) {
    let (w, h) = scene.size;
    let shown = (MAX_BEADS as f32 * collected * scene.intensity.scale().min(1.5)).round() as u32;

    for i in 0..shown {
        let radius = 1.4 + noise(i, 21) * 2.2;
        let x = noise(i, 22) * w;
        let top = noise(i, 23) * h * 0.85;
        // A third of them slide: down quickly, then form again at the top.
        let (y, trail) = if noise(i, 24) < 0.33 {
            let u = frac(noise(i, 25) + t * cycles(i, 26, 1, 3));
            let slide = (u * 1.6 - 0.6).clamp(0.0, 1.0);
            let distance = slide * slide * h * 0.4;

            (top + distance, distance)
        } else {
            (top, 0.0)
        };

        if trail > 1.0 {
            out.push(Mark::Line {
                from: (x, top),
                to: (x, y),
                width: radius * 0.6,
                alpha: 0.08,
            });
        }

        out.push(Mark::Disc {
            center: (x, y),
            radius,
            alpha: 0.18,
        });
        // A highlight up and to the left: the bead catches the light.
        out.push(Mark::Disc {
            center: (x - radius * 0.35, y - radius * 0.35),
            radius: radius * 0.35,
            alpha: 0.45,
        });
    }
}

/// Snow in two depths: far flakes small and slow, near ones larger with a soft halo. Flakes
/// land on the rows (and melt) or on the drift.
fn snow(scene: &Scene, t: f32, collected: f32, out: &mut Vec<Mark>) {
    let (w, h) = scene.size;

    for i in 0..count(SNOW_DENSITY, scene) {
        let near = noise(i, 12) > 0.55;
        let radius = if near {
            1.8 + noise(i, 4) * 1.6
        } else {
            0.8 + noise(i, 4) * 0.9
        };
        let speed = if near {
            cycles(i, 2, 3, 5)
        } else {
            cycles(i, 2, 2, 3)
        };
        let swing = cycles(i, 6, 3, 6);
        let reach = if near { 10.0 } else { 5.0 };
        let sway = |time: f32| (TAU * (time * swing + noise(i, 7))).sin() * reach;
        let u = frac(noise(i, 3) + t * speed);
        let base_x = noise(i, 1) * w;
        let land = landing(i, h, ground_height(true, base_x, t, collected));
        let alpha = if near { 0.85 } else { 0.5 } * (0.7 + noise(i, 5) * 0.3);

        let (x, y, alpha) = if u < FALL_SHARE {
            (
                base_x + sway(t),
                (u / FALL_SHARE) * (land + 8.0) - 8.0,
                alpha,
            )
        } else {
            // Resting where it landed (with the sway it had then), melting away.
            let rest = (u - FALL_SHARE) / (1.0 - FALL_SHARE);
            let landed_at = t - (u - FALL_SHARE) / speed;

            (
                base_x + sway(landed_at),
                land - radius,
                alpha * (1.0 - rest),
            )
        };

        if near {
            out.push(Mark::Disc {
                center: (x, y),
                radius: radius * 2.2,
                alpha: alpha * 0.18,
            });
        }

        out.push(Mark::Disc {
            center: (x, y),
            radius,
            alpha,
        });
    }
}

/// Branching lightning: two strikes per loop, each with its own jagged bolt and a flash.
pub(crate) fn lightning(scene: &Scene, t: f32, out: &mut Vec<Mark>) {
    let (w, h) = scene.size;
    let phase = frac(t * 2.0);
    let strike = (t * 2.0).floor() as u32;
    let brightness = match phase {
        p if p < 0.012 => 1.0 - p / 0.012,
        p if (0.03..0.04).contains(&p) => 0.6,
        _ => return,
    };

    out.push(Mark::Flash {
        alpha: 0.35 * brightness,
    });

    let mut x = w * (0.2 + 0.6 * noise(strike, 30));
    let mut y = 0.0;
    let end = h * (0.45 + 0.3 * noise(strike, 31));
    let mut step = 0;

    while y < end {
        let next_x = x + (noise(strike * 31 + step, 32) - 0.5) * 34.0;
        let next_y = y + 14.0 + noise(strike * 31 + step, 33) * 18.0;

        // A wide faint glow, then the bright core.
        for (width, alpha) in [(6.0, 0.15), (1.8, 0.9)] {
            out.push(Mark::Line {
                from: (x, y),
                to: (next_x, next_y),
                width,
                alpha: alpha * brightness,
            });
        }

        if step == 3 {
            out.push(Mark::Line {
                from: (next_x, next_y),
                to: (next_x + 28.0, next_y + 26.0),
                width: 1.2,
                alpha: 0.6 * brightness,
            });
        }

        (x, y) = (next_x, next_y);
        step += 1;
    }
}

fn stars(scene: &Scene, t: f32, out: &mut Vec<Mark>) {
    let (w, h) = scene.size;

    for i in 0..STARS {
        let twinkle = 0.5 + 0.5 * (TAU * (t * cycles(i, 2, 3, 9) + noise(i, 3))).sin();

        out.push(Mark::Disc {
            center: (noise(i, 1) * w, noise(i, 6) * h * 0.7),
            radius: 0.5 + noise(i, 4) * 0.7,
            alpha: 0.2 + twinkle * 0.6,
        });
    }
}

/// Puffy clouds in two depths: far ones small, faint and slow, near ones larger and faster
/// (parallax), quicker when a storm drives them. Each cloud is a row of circles, biggest in
/// the middle, that billow (every puff swells and shrinks on its own beat) and bob gently;
/// drawn twice (a soft wide pass, then the body). Every motion repeats a whole number of times
/// per loop, so the loop restarts without a jump.
fn clouds(scene: &Scene, count: u32, alpha: f32, t: f32, out: &mut Vec<Mark>) {
    let (w, h) = scene.size;
    let storm = u32::from(scene.sky == Sky::Storm);

    for i in 0..count {
        let near = i % 2 == 1;
        let depth = if near { 1.0 } else { 0.7 };
        let width = (120.0 + noise(i, 4) * 130.0) * depth;
        let laps = if near { 2 + storm } else { 1 + storm } as f32;
        let x = frac(noise(i, 3) + t * laps) * (w + width * 1.4) - width * 1.2;
        let bob = 3.0 * (TAU * (t * cycles(i, 9, 2, 4) + noise(i, 10))).sin();
        let base = noise(i, 6) * h * 0.3 + 10.0 + bob;
        let parts = 4 + (noise(i, 7) * 3.0) as u32;
        let puffs: Vec<(f32, f32, f32)> = (0..parts)
            .map(|p| {
                let seed = i * 11 + p;
                let along = (p as f32 + 0.5) / parts as f32;
                let billow =
                    1.0 + 0.09 * (TAU * (t * cycles(seed, 12, 3, 7) + noise(seed, 13))).sin();
                let r = width
                    * (0.14 + 0.12 * (along * PI).sin())
                    * (0.85 + 0.3 * noise(seed, 8))
                    * billow;

                (x + along * width, base - r * 0.35, r)
            })
            .collect();
        let soft = puffs
            .iter()
            .map(|(px, py, r)| (*px, *py, r * 1.18))
            .collect();
        let alpha = alpha * if near { 1.0 } else { 0.75 };

        out.push(Mark::Cloud {
            puffs: soft,
            alpha: alpha * 0.4,
        });
        out.push(Mark::Cloud { puffs, alpha });
    }
}

fn fog(scene: &Scene, t: f32, out: &mut Vec<Mark>) {
    let (w, h) = scene.size;

    for i in 0..4u32 {
        let half = w * 0.35;
        let direction = if i % 2 == 0 { 1.0 } else { -1.0 };
        let x = frac(noise(i, 3) + t * direction) * (w + half * 2.0) - half;

        out.push(Mark::Ellipse {
            center: (x, h * (0.18 + 0.2 * i as f32)),
            radii: (half, 20.0 + noise(i, 4) * 12.0),
            alpha: 0.08 + noise(i, 5) * 0.06,
        });
    }
}

/// A warm glow in the top-right corner that breathes slowly.
fn glow(scene: &Scene, t: f32, out: &mut Vec<Mark>) {
    let (w, _) = scene.size;
    let breathe = 0.5 + 0.5 * (TAU * t * 4.0).sin();

    for (radius, alpha) in [(150.0, 0.05), (100.0, 0.07), (60.0, 0.08)] {
        out.push(Mark::Ellipse {
            center: (w - 20.0, 10.0),
            radii: (radius, radius),
            alpha: alpha + breathe * 0.03,
        });
    }
}

/// The marks of `layer` at loop position `t`, with `collected` (0..1) gathered so far.
pub(crate) fn marks(scene: &Scene, t: f32, collected: f32, layer: Layer) -> Vec<Mark> {
    let t = frac(t);
    let collected = collected.clamp(0.0, 1.0);
    let mut out = Vec::new();

    if layer.sky() {
        match (scene.sky, scene.is_day) {
            (Sky::Clear, true) => glow(scene, t, &mut out),
            (Sky::Clear, false) => stars(scene, t, &mut out),
            (Sky::PartlyCloudy, true) => {
                glow(scene, t, &mut out);
                clouds(scene, 3, 0.14, t, &mut out);
            }
            (Sky::PartlyCloudy, false) => {
                stars(scene, t, &mut out);
                clouds(scene, 3, 0.1, t, &mut out);
            }
            (Sky::Cloudy, _) => clouds(scene, 5, 0.13, t, &mut out),
            (Sky::Fog, _) => fog(scene, t, &mut out),
            (Sky::Drizzle | Sky::Rain | Sky::Snow, _) => clouds(scene, 4, 0.1, t, &mut out),
            (Sky::Storm, _) => clouds(scene, 5, 0.08, t, &mut out),
        }
    }

    if layer.weather() {
        let snowing = scene.sky == Sky::Snow;

        match scene.sky {
            Sky::Drizzle | Sky::Rain | Sky::Storm => {
                beads(scene, t, collected, &mut out);
                rain(scene, scene.sky == Sky::Drizzle, t, collected, &mut out);
            }
            Sky::Snow => snow(scene, t, collected, &mut out),
            Sky::Clear | Sky::PartlyCloudy | Sky::Cloudy | Sky::Fog => return out,
        }

        if collected > 0.0 {
            let edge = ground_edge(snowing, t, collected, scene.size);

            // Water catches the light along its surface: a thin shimmering line.
            if !snowing {
                for pair in edge.windows(2) {
                    out.push(Mark::Line {
                        from: pair[0],
                        to: pair[1],
                        width: 1.2,
                        alpha: 0.5 * collected.sqrt(),
                    });
                }
            }

            out.push(Mark::Ground {
                edge,
                snow: snowing,
                alpha: if snowing { 0.85 } else { 0.55 },
            });
        }

        if scene.sky == Sky::Storm {
            lightning(scene, t, &mut out);
        }
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: (f32, f32) = (860.0, 560.0);

    fn scene(sky: Sky, intensity: Intensity) -> Scene {
        Scene {
            sky,
            is_day: true,
            intensity,
            size: SIZE,
        }
    }

    fn lines(marks: &[Mark]) -> usize {
        marks
            .iter()
            .filter(|mark| matches!(mark, Mark::Line { .. }))
            .count()
    }

    fn alpha_of(mark: &Mark) -> f32 {
        match mark {
            Mark::Line { alpha, .. }
            | Mark::Disc { alpha, .. }
            | Mark::Ellipse { alpha, .. }
            | Mark::Cloud { alpha, .. }
            | Mark::Ground { alpha, .. }
            | Mark::Polyline { alpha, .. }
            | Mark::Flash { alpha } => *alpha,
        }
    }

    #[test]
    fn noise_is_repeatable_and_in_range() {
        for i in 0..500 {
            let value = noise(i, 7);

            assert!((0.0..=1.0).contains(&value));
            assert_eq!(value, noise(i, 7));
        }
    }

    #[test]
    fn heavier_rain_means_more_drops_and_more_wind() {
        let light = marks(&scene(Sky::Rain, Intensity::Light), 0.5, 0.0, Layer::Both);
        let heavy = marks(&scene(Sky::Rain, Intensity::Heavy), 0.5, 0.0, Layer::Both);

        assert!(lines(&heavy) > lines(&light) * 2);
        assert!(wind(Intensity::Violent) > wind(Intensity::Light));
    }

    #[test]
    fn the_loop_restarts_without_a_jump() {
        for sky in [Sky::Rain, Sky::Snow, Sky::Cloudy, Sky::Fog] {
            let start = marks(&scene(sky, Intensity::Moderate), 0.0, 0.5, Layer::Both);
            let end = marks(&scene(sky, Intensity::Moderate), 1.0, 0.5, Layer::Both);

            assert_eq!(start, end, "{sky:?}");
        }
    }

    #[test]
    fn nothing_gathers_at_first_then_water_and_snow_rise() {
        let fresh = marks(
            &scene(Sky::Rain, Intensity::Moderate),
            0.3,
            0.0,
            Layer::Both,
        );

        assert!(!fresh.iter().any(|mark| matches!(mark, Mark::Ground { .. })));

        let highest = |sky| {
            marks(&scene(sky, Intensity::Moderate), 0.3, 1.0, Layer::Both)
                .into_iter()
                .find_map(|mark| match mark {
                    Mark::Ground { edge, .. } => edge.iter().map(|(_, y)| *y).reduce(f32::min),
                    _ => None,
                })
                .unwrap_or(SIZE.1)
        };

        assert!(highest(Sky::Rain) < SIZE.1 - MAX_WATER * 0.5);
        assert!(highest(Sky::Snow) < SIZE.1 - MAX_DRIFT * 0.5);
    }

    #[test]
    fn beads_form_on_the_glass_as_it_rains() {
        let discs = |collected| {
            marks(
                &scene(Sky::Rain, Intensity::Moderate),
                0.5,
                collected,
                Layer::Both,
            )
            .iter()
            .filter(|mark| matches!(mark, Mark::Disc { .. }))
            .count()
        };

        assert!(discs(1.0) > discs(0.0) + 20);
    }

    #[test]
    fn gathering_takes_time_and_goes_faster_when_heavy() {
        assert_eq!(collected(0.0, Intensity::Moderate), 0.0);
        assert_eq!(collected(f32::NAN, Intensity::Moderate), 0.0);
        assert!(collected(10.0, Intensity::Heavy) > collected(10.0, Intensity::Light));
        assert_eq!(collected(1e6, Intensity::Light), 1.0);
    }

    #[test]
    fn lightning_strikes_briefly_with_a_bolt() {
        let storm = scene(Sky::Storm, Intensity::Heavy);
        let mut lit = 0;

        for step in 0..1000 {
            let mut out = Vec::new();

            lightning(&storm, step as f32 / 1000.0, &mut out);

            if out.iter().any(|mark| matches!(mark, Mark::Flash { .. })) {
                lit += 1;
                assert!(lines(&out) > 2);
            }
        }

        assert!(lit > 0 && lit < 60, "{lit}");
    }

    #[test]
    fn layers_split_the_sky_from_the_weather() {
        let rain = scene(Sky::Rain, Intensity::Moderate);
        let sky = marks(&rain, 0.5, 0.5, Layer::Sky);

        assert!(sky.iter().all(|mark| matches!(mark, Mark::Cloud { .. })));
        assert!(marks(&rain, 0.5, 0.5, Layer::Both).len() > sky.len());
        assert!(has_weather(Sky::Storm) && !has_weather(Sky::Fog));
    }

    #[test]
    fn alphas_stay_in_range() {
        for sky in [Sky::Rain, Sky::Snow, Sky::Storm, Sky::Clear] {
            for t in [0.0, 0.2, 0.5, 0.9] {
                for mark in marks(&scene(sky, Intensity::Violent), t, 1.0, Layer::Both) {
                    let alpha = alpha_of(&mark);

                    assert!((0.0..=1.0).contains(&alpha), "{sky:?} {alpha}");
                }
            }
        }
    }

    #[test]
    fn backdrops_differ_by_day_and_night() {
        assert_ne!(backdrop(Sky::Clear, true), backdrop(Sky::Clear, false));
    }
}
