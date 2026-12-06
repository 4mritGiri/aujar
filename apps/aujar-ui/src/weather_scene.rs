//! The animated sky behind the weather card: a gradient for the current sky and time of day,
//! and particles (rain, snow, stars, drifting clouds, fog, lightning) placed by pure functions
//! of the loop position `t` (0..1), so the drawing code only turns them into rectangles.
//!
//! Every motion runs a whole number of times per loop, so the loop restarts without a jump.

use aujar_weather::Sky;
use std::f32::consts::TAU;

/// One loop of the scene, in seconds. Clouds cross once per loop; rain falls many times.
pub(crate) const LOOP_SECS: u64 = 24;
/// The loop position drawn when animations are off.
pub(crate) const STILL_T: f32 = 0.37;

const RAIN_DROPS: u32 = 34;
const STORM_DROPS: u32 = 44;
const DRIZZLE_DROPS: u32 = 18;
const SNOWFLAKES: u32 = 36;
const STARS: u32 = 40;
const FOG_BANDS: u32 = 4;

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

/// How a particle is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Shape {
    /// A thin rounded line (a raindrop).
    Streak,
    /// A round dot (snowflake, star).
    Dot,
    /// A soft rounded shape (cloud, glow, fog band).
    Blob,
    /// The whole scene lit up (lightning).
    Flash,
}

/// One white particle, in pixels from the scene's top-left corner.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Particle {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    /// Opacity of the white, 0..1.
    pub alpha: f32,
    pub shape: Shape,
}

/// A repeatable pseudo-random number in 0..1 for particle `index` and property `salt`.
fn noise(index: u32, salt: u32) -> f32 {
    let mut x = index.wrapping_mul(0x9E37_79B1) ^ salt.wrapping_mul(0x85EB_CA77);

    x ^= x >> 15;
    x = x.wrapping_mul(0x2C1B_3C6D);
    x ^= x >> 12;

    (x & 0xFFFF) as f32 / 65535.0
}

/// Whole cycles per loop, between `min` and `max` inclusive, for particle `index`.
fn cycles(index: u32, salt: u32, min: u32, max: u32) -> f32 {
    (min + (noise(index, salt) * (max - min + 1) as f32) as u32).min(max) as f32
}

/// `value` wrapped into 0..1.
fn frac(value: f32) -> f32 {
    value - value.floor()
}

fn rain(count: u32, length: (f32, f32), t: f32, (w, h): (f32, f32)) -> Vec<Particle> {
    (0..count)
        .map(|i| {
            let len = length.0 + noise(i, 4) * (length.1 - length.0);
            let fall = frac(noise(i, 3) + t * cycles(i, 2, 16, 28));

            Particle {
                x: noise(i, 1) * w,
                y: fall * (h + len * 2.0) - len * 2.0,
                w: 1.4,
                h: len,
                alpha: 0.22 + noise(i, 5) * 0.28,
                shape: Shape::Streak,
            }
        })
        .collect()
}

fn snow(t: f32, (w, h): (f32, f32)) -> Vec<Particle> {
    (0..SNOWFLAKES)
        .map(|i| {
            let size = 2.5 + noise(i, 4) * 2.5;
            let fall = frac(noise(i, 3) + t * cycles(i, 2, 2, 4));
            let sway = (TAU * (t * cycles(i, 6, 3, 6) + noise(i, 7))).sin() * 9.0;

            Particle {
                x: noise(i, 1) * w + sway,
                y: fall * (h + 20.0) - 10.0,
                w: size,
                h: size,
                alpha: 0.5 + noise(i, 5) * 0.4,
                shape: Shape::Dot,
            }
        })
        .collect()
}

fn stars(t: f32, (w, h): (f32, f32)) -> Vec<Particle> {
    (0..STARS)
        .map(|i| {
            let size = 1.0 + noise(i, 4) * 1.4;
            let twinkle = 0.5 + 0.5 * (TAU * (t * cycles(i, 2, 3, 9) + noise(i, 3))).sin();

            Particle {
                x: noise(i, 1) * w,
                y: noise(i, 6) * h * 0.7,
                w: size,
                h: size,
                alpha: 0.2 + twinkle * 0.6,
                shape: Shape::Dot,
            }
        })
        .collect()
}

fn clouds(count: u32, alpha: f32, t: f32, (w, h): (f32, f32)) -> Vec<Particle> {
    (0..count)
        .map(|i| {
            let cw = 140.0 + noise(i, 4) * 120.0;
            // One crossing per loop, each cloud starting elsewhere.
            let drift = frac(noise(i, 3) + t);

            Particle {
                x: drift * (w + cw) - cw,
                y: noise(i, 6) * h * 0.35 - 20.0,
                w: cw,
                h: cw * 0.5,
                alpha: alpha + noise(i, 5) * 0.025,
                shape: Shape::Blob,
            }
        })
        .collect()
}

fn fog(t: f32, (w, h): (f32, f32)) -> Vec<Particle> {
    (0..FOG_BANDS)
        .map(|i| {
            let bw = w * 1.4;
            let drift = frac(noise(i, 3) + t * if i % 2 == 0 { 1.0 } else { -1.0 });

            Particle {
                x: drift * (w + bw) - bw,
                y: h * (0.15 + 0.2 * i as f32),
                w: bw,
                h: 34.0 + noise(i, 4) * 20.0,
                alpha: 0.10 + noise(i, 5) * 0.08,
                shape: Shape::Blob,
            }
        })
        .collect()
}

/// A warm glow in the top-right corner that breathes slowly.
fn glow(t: f32, (w, _): (f32, f32)) -> Particle {
    let breathe = 0.5 + 0.5 * (TAU * t * 4.0).sin();

    Particle {
        x: w - 130.0,
        y: -90.0,
        w: 240.0,
        h: 240.0,
        alpha: 0.10 + breathe * 0.07,
        shape: Shape::Blob,
    }
}

/// Lightning: two short flashes per loop, each fading fast.
fn flash(t: f32, (w, h): (f32, f32)) -> Option<Particle> {
    let phase = frac(t * 2.0);
    let alpha = match phase {
        p if p < 0.012 => 0.35 * (1.0 - p / 0.012),
        p if (0.03..0.04).contains(&p) => 0.2,
        _ => return None,
    };

    Some(Particle {
        x: 0.0,
        y: 0.0,
        w,
        h,
        alpha,
        shape: Shape::Flash,
    })
}

/// Everything to draw over the gradient at loop position `t` in a scene `size` big.
pub(crate) fn particles(sky: Sky, is_day: bool, t: f32, size: (f32, f32)) -> Vec<Particle> {
    let t = frac(t);
    let mut out = Vec::new();

    match (sky, is_day) {
        (Sky::Clear, true) => out.push(glow(t, size)),
        (Sky::Clear, false) => out.extend(stars(t, size)),
        (Sky::PartlyCloudy, true) => {
            out.push(glow(t, size));
            out.extend(clouds(3, 0.065, t, size));
        }
        (Sky::PartlyCloudy, false) => {
            out.extend(stars(t, size));
            out.extend(clouds(3, 0.05, t, size));
        }
        (Sky::Cloudy, _) => out.extend(clouds(5, 0.06, t, size)),
        (Sky::Fog, _) => out.extend(fog(t, size)),
        (Sky::Drizzle, _) => {
            out.extend(clouds(3, 0.05, t, size));
            out.extend(rain(DRIZZLE_DROPS, (6.0, 9.0), t, size));
        }
        (Sky::Rain, _) => {
            out.extend(clouds(4, 0.05, t, size));
            out.extend(rain(RAIN_DROPS, (10.0, 18.0), t, size));
        }
        (Sky::Snow, _) => {
            out.extend(clouds(3, 0.045, t, size));
            out.extend(snow(t, size));
        }
        (Sky::Storm, _) => {
            out.extend(clouds(4, 0.045, t, size));
            out.extend(rain(STORM_DROPS, (12.0, 20.0), t, size));
            out.extend(flash(t, size));
        }
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: (f32, f32) = (360.0, 500.0);

    #[test]
    fn noise_is_repeatable_and_in_range() {
        for i in 0..500 {
            let value = noise(i, 7);

            assert!((0.0..=1.0).contains(&value));
            assert_eq!(value, noise(i, 7));
        }
    }

    #[test]
    fn the_loop_restarts_without_a_jump() {
        for sky in [Sky::Rain, Sky::Snow, Sky::Clear, Sky::Cloudy, Sky::Fog] {
            for is_day in [true, false] {
                let start = particles(sky, is_day, 0.0, SIZE);
                let end = particles(sky, is_day, 1.0, SIZE);

                assert_eq!(start.len(), end.len(), "{sky:?}");

                for (a, b) in start.iter().zip(&end) {
                    assert!((a.x - b.x).abs() < 0.5, "{sky:?} x");
                    assert!((a.y - b.y).abs() < 0.5, "{sky:?} y");
                }
            }
        }
    }

    #[test]
    fn particles_stay_near_the_scene() {
        for t in [0.0, 0.25, 0.5, 0.75, 0.99] {
            for particle in particles(Sky::Storm, true, t, SIZE) {
                assert!(particle.y >= -60.0 && particle.y <= SIZE.1 + 10.0);
                assert!((0.0..=1.0).contains(&particle.alpha));
            }
        }
    }

    #[test]
    fn each_sky_has_its_own_look() {
        let count = |sky, is_day| particles(sky, is_day, 0.5, SIZE).len();

        assert_eq!(count(Sky::Clear, true), 1);
        assert_eq!(count(Sky::Clear, false), STARS as usize);
        assert!(count(Sky::Rain, true) > count(Sky::Drizzle, true));
        assert_ne!(backdrop(Sky::Clear, true), backdrop(Sky::Clear, false));
    }

    #[test]
    fn lightning_flashes_briefly() {
        let lit = (0..1000)
            .filter(|step| flash(*step as f32 / 1000.0, SIZE).is_some())
            .count();

        assert!(lit > 0 && lit < 60, "{lit}");
    }
}
