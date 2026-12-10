//! Weather with real physics, over the launcher while a rainy or snowy result is shown.
//!
//! Unlike the looping sky ([`crate::weather_scene`]), this is a simulation stepped every frame:
//!
//! - rain and snow fall under gravity against air drag, so each reaches its own terminal
//!   speed (near drops fast, far ones slower, flakes slowest) and is carried by a gusting
//!   wind (rain slants by wind ÷ fall speed); flakes also ride swirling air;
//! - drops splash: a ripple, and droplets thrown up that fall back under gravity;
//! - water gathers along the bottom for as long as the launcher stays open (no time limit,
//!   until the area is nearly full) and flows as shallow water ([`water`]): drops dent it,
//!   and moving the window sloshes it against the sides, where it sprays;
//! - snow gathers into a pile that holds its angle of repose ([`snow`]), slumps when the
//!   window is pushed and throws powder off the top on a hard jolt;
//! - rain beads on the glass and runs down once a bead is heavy enough ([`glass`]);
//! - storms strike lightning.
//!
//! The window's motion reaches everything as an inertial push ([`Motion`]). Everything is
//! plain data: stepping and drawing need no GPU, so the physics is unit-tested.

mod columns;
mod glass;
mod motion;
mod rng;
mod snow;
mod water;

pub(crate) use motion::Motion;

use crate::weather_scene::{self, LOOP_SECS, Mark, Scene};
use aujar_weather::{Intensity, Sky};
use glass::{Glass, TRAIL_SECS};
use rng::Rng;
use snow::{Pile, Powder};
use water::{IMPACT, Water};

/// Gravity for what gathers (water, snow, beads), in px/s². Larger than "real" pixels would
/// give, so water in a box a few hundred pixels wide sloshes at the pace a real tub does.
pub(crate) const GRAVITY: f32 = 5200.0;
/// How fast drops and flakes speed up before air drag balances it, px/s².
const FALL_ACCEL: f32 = 2600.0;
/// Drops and flakes per 100 000 px² at moderate intensity.
const RAIN_DENSITY: f32 = 18.0;
const SNOW_DENSITY: f32 = 18.0;
/// How fast water and snow rise at moderate intensity, px/s.
const WATER_RATE: f32 = 0.22;
const SNOW_RATE: f32 = 0.3;
/// Water and snow stop rising when this share of the height is full.
const FULL: f32 = 0.9;
/// The longest step taken at once (a slow frame must not tunnel anything).
const MAX_DT: f32 = 0.05;
/// A drop is drawn as the path it covered in this long (motion blur).
const STREAK_SECS: f32 = 0.018;
/// How long a flake resting on a row takes to melt; splash droplets and ripples last.
const MELT_SECS: f32 = 2.2;
const SPLASH_SECS: f32 = 0.7;
const RIPPLE_SECS: f32 = 0.3;
/// Snow one landing flake adds (depth over a column).
const FLAKE_SNOW: f32 = 0.25;
/// Water one unit of bead mass adds when it runs off the glass.
const BEAD_WATER: f32 = 0.02;
/// Water flowing into a wall faster than this sprays.
const SPRAY_SPEED: f32 = 280.0;

/// The gravity what gathers feels when the window also pushes `push_y` (px/s², down).
pub(crate) fn effective_gravity(push_y: f32) -> f32 {
    let push = if push_y.is_finite() { push_y } else { 0.0 };

    (GRAVITY + push).clamp(0.15 * GRAVITY, 3.5 * GRAVITY)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fall {
    Rain,
    Drizzle,
    Snow,
}

impl Fall {
    fn of(sky: Sky) -> Option<Self> {
        match sky {
            Sky::Drizzle => Some(Self::Drizzle),
            Sky::Rain | Sky::Storm => Some(Self::Rain),
            Sky::Snow => Some(Self::Snow),
            Sky::Clear | Sky::PartlyCloudy | Sky::Cloudy | Sky::Fog => None,
        }
    }
}

#[derive(Debug, Clone)]
struct Drop {
    position: (f32, f32),
    velocity: (f32, f32),
    near: bool,
    alpha: f32,
    /// The row it lands on, or `None` for the water.
    row: Option<f32>,
}

#[derive(Debug, Clone)]
struct Flake {
    position: (f32, f32),
    velocity: (f32, f32),
    radius: f32,
    near: bool,
    phase: f32,
    row: Option<f32>,
    /// Seconds since it settled on a row (melting), if it has.
    rest: Option<f32>,
    /// Snow it carries back to the pile (thrown powder), beyond its own.
    carries: f32,
}

#[derive(Debug, Clone)]
struct Droplet {
    position: (f32, f32),
    velocity: (f32, f32),
    age: f32,
    /// Where it ends (the row or surface it was thrown from).
    floor: f32,
}

#[derive(Debug, Clone)]
struct Ripple {
    x: f32,
    /// On a row at this y, or `None` on the water (it rides the surface).
    y: Option<f32>,
    age: f32,
    near: bool,
}

/// The weather over the launcher, stepped frame by frame.
#[derive(Debug, Clone)]
pub(crate) struct World {
    sky: Sky,
    is_day: bool,
    fall: Fall,
    intensity: Intensity,
    size: (f32, f32),
    time: f32,
    rng: Rng,
    seeded: bool,
    drops: Vec<Drop>,
    flakes: Vec<Flake>,
    droplets: Vec<Droplet>,
    ripples: Vec<Ripple>,
    water: Water,
    pile: Pile,
    glass: Glass,
}

/// How many of something fit `size` at `density` per 100 000 px², scaled by `intensity`.
fn count(density: f32, intensity: Intensity, (w, h): (f32, f32)) -> usize {
    (density * intensity.scale() * w.max(0.0) * h.max(0.0) / 100_000.0).round() as usize
}

/// Wind speed (px/s, positive to the right) at `time`: steady for the weather, with gusts.
fn wind(fall: Fall, intensity: Intensity, time: f32) -> f32 {
    let base = match (fall, intensity) {
        (Fall::Snow, Intensity::Light) => 25.0,
        (Fall::Snow, Intensity::Moderate) => 40.0,
        (Fall::Snow, Intensity::Heavy) => 70.0,
        (Fall::Snow, Intensity::Violent) => 110.0,
        (_, Intensity::Light) => 60.0,
        (_, Intensity::Moderate) => 120.0,
        (_, Intensity::Heavy) => 220.0,
        (_, Intensity::Violent) => 320.0,
    };
    let base = if fall == Fall::Drizzle {
        base * 0.6
    } else {
        base
    };
    let gust = 0.75
        + 0.25 * (0.31 * time).sin()
        + 0.18 * (0.87 * time + 1.3).sin()
        + 0.08 * (2.3 * time + 0.4).sin();

    base * gust
}

/// The speed a drop falls at once air drag balances gravity, px/s.
fn terminal(fall: Fall, near: bool) -> f32 {
    match (fall, near) {
        (Fall::Rain, true) => 1100.0,
        (Fall::Rain, false) => 650.0,
        (Fall::Drizzle, true) => 420.0,
        (Fall::Drizzle, false) => 300.0,
        (Fall::Snow, true) => 90.0,
        (Fall::Snow, false) => 52.0,
    }
}

/// Velocity after `dt` seconds of drag toward `air` under `accel`, for a drag rate `k`
/// (exact for constant air and acceleration, so it is stable at any step).
fn drag(velocity: (f32, f32), air: (f32, f32), accel: (f32, f32), k: f32, dt: f32) -> (f32, f32) {
    let settle = (-k * dt).exp();
    let target = (air.0 + accel.0 / k, air.1 + accel.1 / k);

    (
        target.0 + (velocity.0 - target.0) * settle,
        target.1 + (velocity.1 - target.1) * settle,
    )
}

impl World {
    /// The weather for `sky`, or `None` when nothing falls.
    pub(crate) fn new(sky: Sky, is_day: bool, intensity: Intensity, seed: u64) -> Option<Self> {
        let fall = Fall::of(sky)?;

        Some(Self {
            sky,
            is_day,
            fall,
            intensity,
            size: (0.0, 0.0),
            time: 0.0,
            rng: Rng::new(seed),
            seeded: false,
            drops: Vec::new(),
            flakes: Vec::new(),
            droplets: Vec::new(),
            ripples: Vec::new(),
            water: Water::new(0.0),
            pile: Pile::new(0.0),
            glass: Glass::default(),
        })
    }

    /// Average depth of the gathered water, px.
    pub(crate) fn water_level(&self) -> f32 {
        self.water.columns().mean()
    }

    /// Average depth of the gathered snow, px.
    pub(crate) fn snow_level(&self) -> f32 {
        self.pile.columns().mean()
    }

    /// Move everything on by `dt` seconds in an area of `size`, with the window pushing its
    /// contents by `push` (px/s², x right, y down; see [`Motion`]).
    pub(crate) fn step(&mut self, dt: f32, size: (f32, f32), push: (f32, f32)) {
        let dt = if dt.is_finite() {
            dt.clamp(0.0, MAX_DT)
        } else {
            0.0
        };
        let push = (
            if push.0.is_finite() { push.0 } else { 0.0 },
            if push.1.is_finite() { push.1 } else { 0.0 },
        );

        if !(size.0 > 1.0 && size.1 > 1.0 && size.0.is_finite() && size.1.is_finite()) {
            return;
        }

        if size != self.size {
            self.size = size;
            self.water.resize(size.0);
            self.pile.resize(size.0);
        }

        if !self.seeded {
            self.seeded = true;
            self.seed();
        }

        if dt <= 0.0 {
            return;
        }

        self.time += dt;

        match self.fall {
            Fall::Rain | Fall::Drizzle => self.step_rain(dt, push),
            Fall::Snow => self.step_snow(dt, push),
        }

        self.step_splashes(dt, push);
    }

    /// The first frame: the air already full of rain or snow, nothing gathered yet.
    fn seed(&mut self) {
        match self.fall {
            Fall::Rain | Fall::Drizzle => {
                let target = self.drop_target();

                self.drops = (0..target).map(|_| self.new_drop(false)).collect();
            }
            Fall::Snow => {
                let target = self.flake_target();

                self.flakes = (0..target).map(|_| self.new_flake(false)).collect();
            }
        }
    }

    fn drop_target(&self) -> usize {
        let density = if self.fall == Fall::Drizzle {
            RAIN_DENSITY / 2.0
        } else {
            RAIN_DENSITY
        };

        count(density, self.intensity, self.size)
    }

    fn flake_target(&self) -> usize {
        count(SNOW_DENSITY, self.intensity, self.size)
    }

    fn wind(&self) -> f32 {
        wind(self.fall, self.intensity, self.time)
    }

    /// A drop at the top (or, when `anywhere`, at any height), upwind so that the slant carries
    /// drops across the whole width.
    fn new_drop(&mut self, at_top: bool) -> Drop {
        let (w, h) = self.size;
        let near = self.rng.chance(0.55);
        let fall_speed = terminal(self.fall, near);
        let wind = self.wind();
        let drift = h * wind / fall_speed;
        let x = self.rng.unit() * (w + drift.abs()) - drift.max(0.0);
        let y = if at_top {
            -self.rng.range(10.0, 40.0 + h * 0.15)
        } else {
            self.rng.unit() * h
        };
        let row = self
            .rng
            .chance(0.55)
            .then(|| h * self.rng.range(0.25, 0.85));
        let alpha = if near { 0.32 } else { 0.16 } + self.rng.unit() * 0.14;

        Drop {
            position: (x, y),
            velocity: (wind, fall_speed),
            near,
            alpha,
            row,
        }
    }

    fn new_flake(&mut self, at_top: bool) -> Flake {
        let (w, h) = self.size;
        let near = self.rng.chance(0.45);
        let radius = if near {
            self.rng.range(1.8, 3.4)
        } else {
            self.rng.range(0.8, 1.7)
        };
        let y = if at_top {
            -self.rng.range(5.0, 30.0 + h * 0.1)
        } else {
            self.rng.unit() * h
        };
        let row = (near && self.rng.chance(0.4)).then(|| h * self.rng.range(0.25, 0.85));

        Flake {
            position: (self.rng.unit() * w, y),
            velocity: (self.wind(), terminal(Fall::Snow, near)),
            radius,
            near,
            phase: self.rng.unit() * std::f32::consts::TAU,
            row,
            rest: None,
            carries: 0.0,
        }
    }

    /// The y of the water's surface at `x`.
    fn water_line(&self, x: f32) -> f32 {
        self.size.1 - self.water.columns().depth_at(x)
    }

    fn step_rain(&mut self, dt: f32, push: (f32, f32)) {
        let (w, h) = self.size;
        let wind = self.wind();
        let mut landed = Vec::new();

        for (i, drop) in self.drops.iter_mut().enumerate() {
            let k = FALL_ACCEL / terminal(self.fall, drop.near);

            drop.velocity = drag(
                drop.velocity,
                (wind, 0.0),
                (push.0, FALL_ACCEL + push.1),
                k,
                dt,
            );
            drop.position.0 += drop.velocity.0 * dt;
            drop.position.1 += drop.velocity.1 * dt;

            let (x, y) = drop.position;
            let surface = h - self.water.columns().depth_at(x);
            let land = drop.row.map_or(surface, |row| row.min(surface));

            if y >= land {
                landed.push((i, x, land, land >= surface - 0.5));
            } else if x < -h || x > w + h || y < -2.0 * h {
                landed.push((i, f32::NAN, 0.0, false));
            }
        }

        for (i, x, land, on_water) in landed {
            if x.is_finite() && (0.0..=w).contains(&x) {
                let (near, velocity) = (self.drops[i].near, self.drops[i].velocity);

                self.splash(x, land, on_water, near, velocity);
            }

            self.drops[i] = self.new_drop(true);
        }

        let target = self.drop_target();

        while self.drops.len() < target {
            let drop = self.new_drop(true);

            self.drops.push(drop);
        }

        self.drops.truncate(target);

        // Rain over the whole area, not only the drops drawn: the water rises steadily.
        let rate = WATER_RATE
            * self.intensity.scale()
            * if self.fall == Fall::Drizzle { 0.4 } else { 1.0 };

        if self.water_level() < h * FULL {
            self.water.rain(rate * dt);
        }

        self.water.step(dt, push);
        self.spray_off_walls(dt);

        let beads = 5.0 * self.intensity.scale();
        let floor_y = h - self.water_level();
        let water = &self.water;

        self.glass.spray(beads, dt, w, floor_y, &mut self.rng);

        for (x, mass) in self
            .glass
            .step(dt, push, w, |x| h - water.columns().depth_at(x))
        {
            self.water.pour(x, mass * BEAD_WATER);
        }
    }

    /// Water slamming into a side wall throws spray up it.
    fn spray_off_walls(&mut self, dt: f32) {
        let (left, right) = self.water.surge();

        for (speed, x, away) in [(left, 1.0, 1.0), (right, self.size.0 - 1.0, -1.0)] {
            if speed < SPRAY_SPEED || !self.rng.chance(dt * speed / 25.0) {
                continue;
            }

            let surface = self.water_line(x);

            for _ in 0..3 {
                self.droplets.push(Droplet {
                    position: (x, surface),
                    velocity: (
                        away * self.rng.range(30.0, 160.0),
                        -speed * self.rng.range(0.4, 0.9),
                    ),
                    age: 0.0,
                    floor: surface,
                });
            }
        }
    }

    fn splash(&mut self, x: f32, y: f32, on_water: bool, near: bool, velocity: (f32, f32)) {
        self.ripples.push(Ripple {
            x,
            y: (!on_water).then_some(y),
            age: 0.0,
            near,
        });

        if on_water {
            self.water
                .impact(x, if near { IMPACT } else { IMPACT * 0.4 });
        }

        if !near || self.fall != Fall::Rain {
            return;
        }

        // A crown: droplets thrown up and out, carrying a little of the drop's sideways speed.
        for _ in 0..3 {
            self.droplets.push(Droplet {
                position: (x, y),
                velocity: (
                    self.rng.range(-90.0, 90.0) + velocity.0 * 0.15,
                    -self.rng.range(110.0, 260.0),
                ),
                age: 0.0,
                floor: y,
            });
        }
    }

    fn step_snow(&mut self, dt: f32, push: (f32, f32)) {
        let (w, h) = self.size;
        let wind = self.wind();
        let time = self.time;
        let mut done = Vec::new();

        for (i, flake) in self.flakes.iter_mut().enumerate() {
            if let Some(rest) = flake.rest.as_mut() {
                *rest += dt;

                if *rest > MELT_SECS {
                    done.push(i);
                }
                continue;
            }

            let (x, y) = flake.position;
            // Swirling air: the wind, with eddies that drift over time.
            let air = (
                wind + 28.0 * (y * 0.021 + time * 1.1 + flake.phase).sin()
                    + 12.0 * (x * 0.013 - time * 0.7).sin(),
                14.0 * (x * 0.017 + time * 1.7 + flake.phase * 2.0).sin(),
            );
            let fall_speed = if flake.carries > 0.0 {
                70.0
            } else {
                terminal(Fall::Snow, flake.near)
            };

            flake.velocity = drag(
                flake.velocity,
                air,
                (push.0, FALL_ACCEL + push.1),
                FALL_ACCEL / fall_speed,
                dt,
            );
            flake.position.0 += flake.velocity.0 * dt;
            flake.position.1 += flake.velocity.1 * dt;

            // Snow blows around the sides instead of piling up off screen.
            if flake.position.0 < -20.0 {
                flake.position.0 += w + 40.0;
            } else if flake.position.0 > w + 20.0 {
                flake.position.0 -= w + 40.0;
            }

            let (x, y) = flake.position;
            let ground = h - self.pile.columns().depth_at(x);

            match flake.row {
                Some(row) if y >= row && row < ground && flake.carries == 0.0 => {
                    flake.position.1 = row - flake.radius;
                    flake.rest = Some(0.0);
                }
                _ if y >= ground => {
                    let own = if flake.near {
                        FLAKE_SNOW
                    } else {
                        FLAKE_SNOW * 0.5
                    };

                    self.pile.land(x, own + flake.carries);
                    done.push(i);
                }
                _ => {}
            }
        }

        // Landed flakes start again at the top; thrown powder is gone once it has landed.
        let target = self.flake_target();

        for &i in done.iter().rev() {
            if self.flakes[i].carries > 0.0 || self.flakes.len() > target {
                self.flakes.swap_remove(i);
            } else {
                self.flakes[i] = self.new_flake(true);
            }
        }

        while self.flakes.len() < target {
            let flake = self.new_flake(true);

            self.flakes.push(flake);
        }

        if self.snow_level() < h * FULL {
            self.pile
                .dust(SNOW_RATE * self.intensity.scale() * dt, &mut self.rng);
        }

        for powder in self.pile.step(dt, push, &mut self.rng) {
            self.throw_powder(powder);
        }
    }

    fn throw_powder(&mut self, powder: Powder) {
        let radius = self.rng.range(1.2, 2.4);

        self.flakes.push(Flake {
            position: (powder.x, self.size.1 - powder.height - radius),
            velocity: powder.velocity,
            radius,
            near: true,
            phase: self.rng.unit() * std::f32::consts::TAU,
            row: None,
            rest: None,
            carries: powder.amount,
        });
    }

    fn step_splashes(&mut self, dt: f32, push: (f32, f32)) {
        let (w, h) = self.size;
        let water = &self.water;

        self.droplets.retain_mut(|droplet| {
            droplet.velocity.0 += push.0 * dt;
            droplet.velocity.1 += (FALL_ACCEL + push.1) * dt;
            droplet.position.0 += droplet.velocity.0 * dt;
            droplet.position.1 += droplet.velocity.1 * dt;
            droplet.age += dt;

            let (x, y) = droplet.position;
            let floor = droplet.floor.min(h - water.columns().depth_at(x));

            droplet.age < SPLASH_SECS
                && !(droplet.velocity.1 > 0.0 && y > floor)
                && (-10.0..=w + 10.0).contains(&x)
        });

        self.ripples.retain_mut(|ripple| {
            ripple.age += dt;
            ripple.age < RIPPLE_SECS
        });
    }

    /// What to paint now.
    pub(crate) fn marks(&self) -> Vec<Mark> {
        let (w, h) = self.size;
        let mut out = Vec::new();

        if !self.seeded {
            return out;
        }

        self.glass_marks(&mut out);

        let streak = if self.fall == Fall::Drizzle {
            STREAK_SECS * 0.6
        } else {
            STREAK_SECS
        };

        for drop in &self.drops {
            let (x, y) = drop.position;

            out.push(Mark::Line {
                from: (x - drop.velocity.0 * streak, y - drop.velocity.1 * streak),
                to: (x, y),
                width: if drop.near { 1.4 } else { 0.8 },
                alpha: drop.alpha,
            });
        }

        for droplet in &self.droplets {
            out.push(Mark::Disc {
                center: droplet.position,
                radius: 0.9,
                alpha: 0.55 * (1.0 - droplet.age / SPLASH_SECS).max(0.0),
            });
        }

        for ripple in &self.ripples {
            let spread = (ripple.age / RIPPLE_SECS).min(1.0);
            let y = ripple.y.unwrap_or_else(|| self.water_line(ripple.x));

            out.push(Mark::Ellipse {
                center: (ripple.x, y),
                radii: (2.0 + 8.0 * spread, 1.0 + 1.2 * spread),
                alpha: if ripple.near { 0.5 } else { 0.3 } * (1.0 - spread),
            });
        }

        let level = self.water_level();

        if level > 0.05 {
            let edge: Vec<(f32, f32)> = self
                .water
                .columns()
                .surface(w)
                .into_iter()
                .map(|(x, depth)| (x, h - depth))
                .collect();

            out.push(Mark::Ground {
                edge: edge.clone(),
                snow: false,
                alpha: 0.55,
            });
            // The surface catches the light: a thin bright line along it.
            out.push(Mark::Polyline {
                points: edge,
                width: 1.2,
                alpha: 0.5 * (level / 4.0).min(1.0).sqrt(),
            });
        }

        for flake in &self.flakes {
            let (alpha, flutter) = match flake.rest {
                Some(rest) => (1.0 - (rest / MELT_SECS).min(1.0), 0.0),
                None => (1.0, 2.5 * (self.time * 5.0 + flake.phase).sin()),
            };
            let alpha = alpha * if flake.near { 0.85 } else { 0.5 };
            let center = (flake.position.0 + flutter, flake.position.1);

            if flake.near {
                out.push(Mark::Disc {
                    center,
                    radius: flake.radius * 2.2,
                    alpha: alpha * 0.18,
                });
            }

            out.push(Mark::Disc {
                center,
                radius: flake.radius,
                alpha,
            });
        }

        if self.snow_level() > 0.05 {
            let edge = self
                .pile
                .columns()
                .surface(w)
                .into_iter()
                .map(|(x, depth)| (x, h - depth))
                .collect();

            out.push(Mark::Ground {
                edge,
                snow: true,
                alpha: 0.85,
            });
        }

        if self.sky == Sky::Storm {
            let scene = Scene {
                sky: self.sky,
                is_day: self.is_day,
                intensity: self.intensity,
                size: self.size,
            };
            let t = (self.time / LOOP_SECS as f32).fract();

            weather_scene::lightning(&scene, t, &mut out);
        }

        out
    }

    /// Beads (with a highlight where they catch the light) and the wet trails of running ones.
    fn glass_marks(&self, out: &mut Vec<Mark>) {
        for bead in self.glass.beads() {
            if let Some(newest) = bead.trail.last() {
                let points: Vec<(f32, f32)> = bead
                    .trail
                    .iter()
                    .map(|point| (point.0, point.1))
                    .chain(std::iter::once(bead.position))
                    .collect();
                let age = bead.trail.first().map_or(newest.2, |oldest| oldest.2);

                out.push(Mark::Polyline {
                    points,
                    width: bead.radius() * 0.6,
                    alpha: 0.1 * (1.0 - age / TRAIL_SECS).max(0.2),
                });
            }

            let radius = bead.radius();
            let (x, y) = bead.position;

            out.push(Mark::Disc {
                center: (x, y),
                radius,
                alpha: if bead.running() { 0.24 } else { 0.18 },
            });
            out.push(Mark::Disc {
                center: (x - radius * 0.35, y - radius * 0.35),
                radius: radius * 0.35,
                alpha: 0.45,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: (f32, f32) = (720.0, 480.0);
    const DT: f32 = 1.0 / 30.0;

    fn world(sky: Sky, intensity: Intensity) -> World {
        World::new(sky, true, intensity, 42).unwrap_or_else(|| panic!("{sky:?} has weather"))
    }

    fn run(world: &mut World, seconds: f32, push: (f32, f32)) {
        for _ in 0..(seconds / DT) as u32 {
            world.step(DT, SIZE, push);
        }
    }

    fn all_finite(world: &World) -> bool {
        world.marks().iter().all(|mark| match mark {
            Mark::Line { from, to, .. } => {
                [from.0, from.1, to.0, to.1].iter().all(|v| v.is_finite())
            }
            Mark::Disc { center, radius, .. } => {
                center.0.is_finite() && center.1.is_finite() && radius.is_finite()
            }
            Mark::Polyline { points, .. } | Mark::Ground { edge: points, .. } => {
                points.iter().all(|(x, y)| x.is_finite() && y.is_finite())
            }
            _ => true,
        })
    }

    #[test]
    fn only_falling_weather_is_simulated() {
        assert!(World::new(Sky::Clear, true, Intensity::Moderate, 1).is_none());
        assert!(World::new(Sky::Fog, false, Intensity::Heavy, 1).is_none());
        assert!(World::new(Sky::Storm, false, Intensity::Heavy, 1).is_some());
    }

    #[test]
    fn rain_reaches_terminal_speed_and_slants_with_the_wind() {
        let fall = terminal(Fall::Rain, true);
        let mut velocity = (0.0, 0.0);

        for _ in 0..120 {
            velocity = drag(
                velocity,
                (100.0, 0.0),
                (0.0, FALL_ACCEL),
                FALL_ACCEL / fall,
                DT,
            );
        }

        assert!((velocity.1 - fall).abs() < 1.0, "{velocity:?}");
        assert!((velocity.0 - 100.0).abs() < 1.0);
        assert!(
            wind(Fall::Rain, Intensity::Violent, 3.0) > wind(Fall::Rain, Intensity::Light, 3.0)
        );
    }

    #[test]
    fn water_keeps_rising_for_as_long_as_it_rains() {
        let mut rain = world(Sky::Rain, Intensity::Moderate);

        run(&mut rain, 60.0, (0.0, 0.0));

        let after_a_minute = rain.water_level();

        run(&mut rain, 120.0, (0.0, 0.0));

        // No fixed limit: three minutes of rain is well past the old 12 px.
        assert!(
            rain.water_level() > after_a_minute * 2.5,
            "{after_a_minute} → {}",
            rain.water_level()
        );
        assert!(rain.water_level() > 12.0 * 3.0);
        assert!(all_finite(&rain));
    }

    #[test]
    fn heavier_rain_rises_faster_and_snow_piles_up() {
        let mut light = world(Sky::Rain, Intensity::Light);
        let mut heavy = world(Sky::Rain, Intensity::Heavy);
        let mut snow = world(Sky::Snow, Intensity::Moderate);

        for world in [&mut light, &mut heavy, &mut snow] {
            run(world, 30.0, (0.0, 0.0));
        }

        assert!(heavy.water_level() > light.water_level() * 2.0);
        assert!(snow.snow_level() > 5.0);
        assert_eq!(snow.water_level(), 0.0);
    }

    #[test]
    fn it_stops_when_the_area_is_nearly_full() {
        let mut rain = world(Sky::Rain, Intensity::Violent);

        rain.step(DT, SIZE, (0.0, 0.0));
        rain.water.rain(SIZE.1 * FULL);
        run(&mut rain, 5.0, (0.0, 0.0));

        assert!(rain.water_level() < SIZE.1 * FULL + 1.0);
    }

    #[test]
    fn shaking_the_window_sloshes_the_water_and_the_snow() {
        for sky in [Sky::Rain, Sky::Snow] {
            let mut weather = world(sky, Intensity::Heavy);

            run(&mut weather, 40.0, (0.0, 0.0));

            // Flung to the left: the contents are pushed right.
            run(&mut weather, 0.3, (12_000.0, 0.0));

            let columns = match sky {
                Sky::Snow => weather.pile.columns().clone(),
                _ => weather.water.columns().clone(),
            };
            let n = columns.depth.len();
            let left: f32 = columns.depth[..n / 4].iter().sum();
            let right: f32 = columns.depth[n - n / 4..].iter().sum();

            assert!(right > left * 1.3, "{sky:?}: {left} vs {right}");

            // Violent shaking never breaks anything.
            for frame in 0..120 {
                let push = if frame % 10 < 5 {
                    (30_000.0, -30_000.0)
                } else {
                    (-30_000.0, 30_000.0)
                };

                weather.step(DT, SIZE, push);
            }

            assert!(all_finite(&weather), "{sky:?}");
        }
    }

    #[test]
    fn the_same_seed_gives_the_same_weather() {
        let mut a = world(Sky::Storm, Intensity::Heavy);
        let mut b = world(Sky::Storm, Intensity::Heavy);

        run(&mut a, 3.0, (500.0, 0.0));
        run(&mut b, 3.0, (500.0, 0.0));

        assert_eq!(a.marks(), b.marks());
    }

    #[test]
    fn resizing_keeps_the_water() {
        let mut rain = world(Sky::Rain, Intensity::Heavy);

        run(&mut rain, 20.0, (0.0, 0.0));

        let volume = rain.water.columns().volume();

        rain.step(DT, (400.0, 300.0), (0.0, 0.0));
        assert!(rain.water.columns().volume() >= volume * 0.99);
        assert!(all_finite(&rain));

        rain.step(DT, (0.0, 0.0), (0.0, 0.0));
        rain.step(f32::NAN, SIZE, (f32::NAN, f32::INFINITY));
        assert!(all_finite(&rain));
    }

    #[test]
    fn alphas_stay_in_range() {
        for sky in [Sky::Rain, Sky::Drizzle, Sky::Snow, Sky::Storm] {
            let mut weather = world(sky, Intensity::Violent);

            for frame in 0..90 {
                weather.step(
                    DT,
                    SIZE,
                    if frame < 40 {
                        (20_000.0, 0.0)
                    } else {
                        (0.0, 0.0)
                    },
                );

                for mark in weather.marks() {
                    let alpha = match mark {
                        Mark::Line { alpha, .. }
                        | Mark::Disc { alpha, .. }
                        | Mark::Ellipse { alpha, .. }
                        | Mark::Cloud { alpha, .. }
                        | Mark::Ground { alpha, .. }
                        | Mark::Polyline { alpha, .. }
                        | Mark::Flash { alpha } => alpha,
                    };

                    assert!((0.0..=1.0).contains(&alpha), "{sky:?} {alpha}");
                }
            }
        }
    }
}
