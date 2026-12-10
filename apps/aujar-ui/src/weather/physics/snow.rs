//! Snow gathered along the bottom: a granular pile.
//!
//! Unlike water, snow has friction: it holds still until the slope and the window's push
//! beat it, then slides as a body (granular shallow flow with Coulomb friction) and stops
//! again once the surface is no steeper than its angle of repose. So a heap slumps into a
//! cone, a push to one side shoves the snow that way, and a hard jolt throws powder off the
//! top, which falls back. Snow is never created or lost by sliding; thrown powder carries its
//! share with it.

use super::columns::{CELL, Columns};
use super::rng::Rng;
use super::world::GRAVITY;
use super::world::effective_gravity;

/// The steepest slope snow holds (rise over run; 1.0 is 45°).
const REPOSE: f32 = 1.0;
/// Velocity sliding snow loses per second besides friction (it is soft).
const DAMPING: f32 = 3.0;
/// The fastest snow slides, px/s.
const MAX_FLOW: f32 = 900.0;
/// The most sub-steps per frame.
const MAX_SUBSTEPS: u32 = 60;
/// A jolt stronger than this (in multiples of gravity) throws powder off the top.
const SHED_AT: f32 = 1.4;
/// Chance per column per second of throwing powder while the jolt lasts.
const SHED_RATE: f32 = 3.0;

/// Powder thrown off the pile: where it starts (`y` up from the bottom), how fast it flies and
/// how much snow it carries (depth over one column).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Powder {
    pub x: f32,
    pub height: f32,
    pub velocity: (f32, f32),
    pub amount: f32,
}

/// Sliding speed after `dt` seconds, from `speed`, under a driving acceleration `drive` (the
/// slope plus the window's push) against Coulomb `friction` (an acceleration): snow at rest
/// stays put until the drive beats friction; sliding snow is slowed by it and stops rather
/// than turning back.
fn slide_speed(speed: f32, drive: f32, friction: f32, dt: f32) -> f32 {
    if speed.abs() < 1.0 {
        return if drive.abs() > friction {
            (drive - friction * drive.signum()) * dt
        } else {
            0.0
        };
    }

    let next = speed + (drive - friction * speed.signum()) * dt;

    if next.signum() == speed.signum() {
        next.clamp(-MAX_FLOW, MAX_FLOW)
    } else {
        0.0
    }
}

/// The snow along the bottom.
#[derive(Debug, Clone)]
pub(crate) struct Pile {
    columns: Columns,
    /// How fast the snow slides across each boundary between columns (`len + 1`).
    flow: Vec<f32>,
}

impl Pile {
    pub(crate) fn new(width: f32) -> Self {
        let columns = Columns::new(width);
        let flow = vec![0.0; columns.depth.len() + 1];

        Self { columns, flow }
    }

    pub(crate) fn columns(&self) -> &Columns {
        &self.columns
    }

    pub(crate) fn resize(&mut self, width: f32) {
        if self.columns.resize(width) {
            self.flow = vec![0.0; self.columns.depth.len() + 1];
        }
    }

    /// Snow landing at `x`.
    pub(crate) fn land(&mut self, x: f32, amount: f32) {
        self.columns.add_at(x, amount);
    }

    /// Fine snow settling everywhere: `depth` on average, unevenly, so drifts form.
    pub(crate) fn dust(&mut self, depth: f32, rng: &mut Rng) {
        if !(depth.is_finite() && depth > 0.0) {
            return;
        }

        for column in &mut self.columns.depth {
            *column += depth * rng.range(0.2, 1.8);
        }
    }

    /// Let the snow slide for `dt` seconds under `push` (px/s², x right, y down). Returns the
    /// powder a hard jolt throws off; its snow has left the pile.
    pub(crate) fn step(&mut self, dt: f32, push: (f32, f32), rng: &mut Rng) -> Vec<Powder> {
        if !(dt > 0.0 && dt.is_finite()) {
            return Vec::new();
        }

        let gravity = effective_gravity(push.1);
        let sideways = push.0.clamp(-4.0 * gravity, 4.0 * gravity);
        let fastest = self.flow.iter().map(|flow| flow.abs()).fold(0.0, f32::max);
        let steps = ((dt * fastest / (0.35 * CELL)).ceil() as u32).clamp(1, MAX_SUBSTEPS);
        let h = dt / steps as f32;

        for _ in 0..steps {
            self.slide(h, gravity, sideways);
        }

        self.shed(dt, push, rng)
    }

    fn slide(&mut self, dt: f32, gravity: f32, sideways: f32) {
        let depth = &self.columns.depth;
        let friction = REPOSE * gravity;
        let damping = (-DAMPING * dt).exp();

        for f in 1..depth.len() {
            let (left, right) = (depth[f - 1], depth[f]);

            if left <= 0.0 && right <= 0.0 {
                self.flow[f] = 0.0;
                continue;
            }

            self.flow[f] = slide_speed(
                self.flow[f],
                -gravity * (right - left) / CELL + sideways,
                friction,
                dt,
            ) * damping;
        }

        self.columns.transport(&self.flow, dt);
    }

    fn shed(&mut self, dt: f32, push: (f32, f32), rng: &mut Rng) -> Vec<Powder> {
        let jolt = push.0.hypot(push.1) / GRAVITY;

        if jolt < SHED_AT {
            return Vec::new();
        }

        let mut thrown = Vec::new();

        for (i, depth) in self.columns.depth.iter_mut().enumerate() {
            if *depth < 1.0 || !rng.chance(SHED_RATE * dt * (jolt - SHED_AT + 0.3)) {
                continue;
            }

            let amount = (*depth * 0.1).min(1.5);

            *depth -= amount;
            thrown.push(Powder {
                x: (i as f32 + rng.unit()) * CELL,
                height: *depth,
                // Flung along the push, and up off the surface.
                velocity: (
                    push.0 * 0.025 + rng.range(-40.0, 40.0),
                    push.1.min(0.0) * 0.02 - rng.range(60.0, 200.0),
                ),
                amount,
            });
        }

        thrown
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 60.0;

    fn steepest(pile: &Pile) -> f32 {
        pile.columns()
            .depth
            .windows(2)
            .map(|pair| (pair[0] - pair[1]).abs() / CELL)
            .fold(0.0, f32::max)
    }

    #[test]
    fn friction_holds_until_the_push_beats_it() {
        assert_eq!(slide_speed(0.0, 0.9, 1.0, 0.1), 0.0);
        assert!(slide_speed(0.0, 3.0, 1.0, 0.1) > 0.0);
        assert!(slide_speed(0.0, -3.0, 1.0, 0.1) < 0.0);
        // Sliding snow slows on flat ground and stops; it never turns back.
        assert_eq!(slide_speed(5.0, 0.0, 100.0, 0.1), 0.0);
        assert!(slide_speed(50.0, 0.0, 100.0, 0.1) > 0.0);
    }

    #[test]
    fn a_tower_of_snow_slumps_to_its_angle_of_repose() {
        let mut pile = Pile::new(300.0);
        let mut rng = Rng::new(1);

        pile.land(150.0, 400.0);

        let before = pile.columns().volume();

        for _ in 0..600 {
            assert!(pile.step(DT, (0.0, 0.0), &mut rng).is_empty());
        }

        assert!(steepest(&pile) < REPOSE * 1.2, "{}", steepest(&pile));
        assert!((pile.columns().volume() - before).abs() / before < 1e-4);
    }

    #[test]
    fn gentle_slopes_hold() {
        let mut pile = Pile::new(120.0);
        let mut rng = Rng::new(2);

        for (i, depth) in pile.columns.depth.iter_mut().enumerate() {
            *depth = 10.0 + i as f32 * CELL * 0.5;
        }

        let before = pile.columns().clone();

        for _ in 0..60 {
            pile.step(DT, (0.0, 0.0), &mut rng);
        }

        assert_eq!(pile.columns(), &before);
    }

    #[test]
    fn a_push_makes_it_slide_and_a_jolt_throws_powder() {
        let mut pile = Pile::new(300.0);
        let mut rng = Rng::new(3);

        pile.dust(20.0, &mut rng);

        let before = pile.columns().volume();
        let mut thrown = 0.0;

        for _ in 0..30 {
            for powder in pile.step(DT, (2.0 * GRAVITY, 0.0), &mut rng) {
                assert!(powder.velocity.1 < 0.0 && powder.velocity.0 > 0.0);
                thrown += powder.amount * CELL;
            }
        }

        let depth = &pile.columns().depth;

        assert!(thrown > 0.0);
        assert!(depth[depth.len() - 1] > depth[0] + 10.0, "{depth:?}");
        assert!((pile.columns().volume() + thrown - before).abs() / before < 1e-3);
    }
}
