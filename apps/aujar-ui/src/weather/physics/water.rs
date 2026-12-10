//! Water gathered along the bottom: a one-dimensional shallow-water simulation.
//!
//! Each column has a depth; between columns the water has a velocity. A higher neighbour
//! pushes water over (gravity), the window's motion pushes all of it one way (inertia), and
//! the flow carries water from column to column. Water is never created or lost by the
//! flow: it only sloshes, piles up against a wall when the window is flung, runs back and
//! settles level. Waves travel at the speed shallow water really has, `√(g·depth)`.

use super::columns::{CELL, Columns};
use super::world::effective_gravity;

/// Velocity lost per second (the water's own friction), so sloshing dies down in seconds.
const DAMPING: f32 = 0.9;
/// The fastest the water may flow, in px/s.
const MAX_FLOW: f32 = 2500.0;
/// The most sub-steps per frame (a frame is split so waves never skip a column).
const MAX_SUBSTEPS: u32 = 120;
/// How much a raindrop pushes the surface down where it lands, in pixels.
pub(crate) const IMPACT: f32 = 0.3;
/// Viscosity, px²/s: smooths ripples a few columns wide (the spiky look of water without it)
/// while long sloshes keep going.
const VISCOSITY: f32 = 400.0;

/// The water along the bottom.
#[derive(Debug, Clone)]
pub(crate) struct Water {
    columns: Columns,
    /// Velocity at each boundary between columns (`len + 1`; the walls stay at zero).
    flow: Vec<f32>,
}

impl Water {
    pub(crate) fn new(width: f32) -> Self {
        let columns = Columns::new(width);
        let flow = vec![0.0; columns.depth.len() + 1];

        Self { columns, flow }
    }

    pub(crate) fn columns(&self) -> &Columns {
        &self.columns
    }

    /// Fit `width` (see [`Columns::resize`]); new space fills from the water beside it.
    pub(crate) fn resize(&mut self, width: f32) {
        if self.columns.resize(width) {
            self.flow.resize(self.columns.depth.len() + 1, 0.0);
            self.flow.iter_mut().for_each(|flow| *flow = 0.0);
        }
    }

    /// Rain over the whole width: every column rises by `depth`.
    pub(crate) fn rain(&mut self, depth: f32) {
        if depth.is_finite() && depth > 0.0 {
            self.columns.depth.iter_mut().for_each(|d| *d += depth);
        }
    }

    /// Water poured in at `x` (a bead running off the glass).
    pub(crate) fn pour(&mut self, x: f32, depth: f32) {
        self.columns.add_at(x, depth);
    }

    /// A drop hitting the surface at `x`: water is pushed out of its column into the two beside
    /// it (a dent with a ring around it, which then spreads as waves). Volume is unchanged.
    pub(crate) fn impact(&mut self, x: f32, strength: f32) {
        let i = self.columns.index(x);
        let last = self.columns.depth.len() - 1;
        let pushed = strength.max(0.0).min(self.columns.depth[i] * 0.5);

        if pushed <= 0.0 || i == 0 || i == last {
            return;
        }

        self.columns.depth[i] -= pushed;
        self.columns.depth[i - 1] += pushed * 0.5;
        self.columns.depth[i + 1] += pushed * 0.5;
    }

    /// How fast water runs into the left and right walls (px/s, 0 when it runs away).
    pub(crate) fn surge(&self) -> (f32, f32) {
        let n = self.columns.depth.len();
        let left = (-self.flow[1]).max(0.0);
        let right = self.flow[n - 1].max(0.0);

        (left, right)
    }

    /// Move the water on by `dt` seconds under `push` (px/s², x right, y down).
    pub(crate) fn step(&mut self, dt: f32, push: (f32, f32)) {
        if !(dt > 0.0 && dt.is_finite()) {
            return;
        }

        let gravity = effective_gravity(push.1);
        let sideways = push.0.clamp(-2.5 * gravity, 2.5 * gravity);
        let deepest = self.columns.depth.iter().copied().fold(0.0, f32::max);
        let fastest = self.flow.iter().map(|flow| flow.abs()).fold(0.0, f32::max);
        let speed = (gravity * deepest).sqrt() + fastest;
        let steps = ((dt * speed / (0.35 * CELL)).ceil() as u32).clamp(1, MAX_SUBSTEPS);
        let h = dt / steps as f32;

        for _ in 0..steps {
            self.substep(h, gravity, sideways);
        }
    }

    fn substep(&mut self, dt: f32, gravity: f32, sideways: f32) {
        let depth = &self.columns.depth;
        let n = depth.len();
        let damping = (-DAMPING * dt).exp();

        // Viscosity: each boundary's velocity is pulled toward its neighbours'.
        let previous = self.flow.clone();
        let blend = (VISCOSITY * dt / (CELL * CELL)).min(0.45);

        for f in 1..n {
            self.flow[f] += blend * (previous[f - 1] - 2.0 * previous[f] + previous[f + 1]);
        }

        // Velocities: pushed by the difference in level, and by the window's motion.
        for f in 1..n {
            let (left, right) = (depth[f - 1], depth[f]);

            if left <= 0.0 && right <= 0.0 {
                self.flow[f] = 0.0;
                continue;
            }

            let accel = -gravity * (right - left) / CELL + sideways;

            self.flow[f] = ((self.flow[f] + accel * dt) * damping).clamp(-MAX_FLOW, MAX_FLOW);
        }

        self.columns.transport(&self.flow, dt);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 60.0;

    fn filled(width: f32, depth: f32) -> Water {
        let mut water = Water::new(width);

        water.rain(depth);
        water
    }

    fn spread(water: &Water) -> f32 {
        let depth = &water.columns().depth;

        depth.iter().copied().fold(0.0, f32::max) - depth.iter().copied().fold(f32::MAX, f32::min)
    }

    #[test]
    fn still_water_stays_level() {
        let mut water = filled(300.0, 10.0);

        for _ in 0..120 {
            water.step(DT, (0.0, 0.0));
        }

        assert!(spread(&water) < 1e-3);
    }

    #[test]
    fn sloshing_never_creates_or_loses_water() {
        let mut water = filled(300.0, 10.0);
        let before = water.columns().volume();

        for frame in 0..600 {
            let push = if frame % 90 < 20 {
                (20_000.0, -8000.0)
            } else {
                (-3000.0, 0.0)
            };

            water.step(DT, push);
            water.impact(frame as f32 * 7.0 % 300.0, IMPACT);
        }

        let after = water.columns().volume();

        assert!((after - before).abs() / before < 1e-3, "{before} → {after}");
        assert!(
            water
                .columns()
                .depth
                .iter()
                .all(|d| *d >= 0.0 && d.is_finite())
        );
    }

    #[test]
    fn a_push_piles_water_up_on_that_side_then_it_settles() {
        let mut water = filled(300.0, 10.0);

        // The window speeds up to the left: the contents are pushed right.
        for _ in 0..20 {
            water.step(DT, (8000.0, 0.0));
        }

        let depth = &water.columns().depth;

        assert!(depth[depth.len() - 1] > depth[0] + 5.0, "{depth:?}");
        assert!(water.surge().1 >= 0.0);

        for _ in 0..1200 {
            water.step(DT, (0.0, 0.0));
        }

        assert!(spread(&water) < 0.5, "{}", spread(&water));
    }

    #[test]
    fn rain_dents_smooth_out_instead_of_staying_spiky() {
        let mut water = filled(300.0, 6.0);

        for frame in 0..300 {
            water.impact(frame as f32 * 37.0 % 300.0, IMPACT);
            water.step(DT, (0.0, 0.0));
        }

        assert!(spread(&water) < 1.5, "{}", spread(&water));
    }

    #[test]
    fn widening_lets_water_flow_into_the_new_space() {
        let mut water = filled(120.0, 12.0);
        let before = water.columns().volume();

        water.resize(240.0);

        for _ in 0..600 {
            water.step(DT, (0.0, 0.0));
        }

        assert!((water.columns().volume() - before).abs() / before < 1e-3);
        assert!(water.columns().depth_at(230.0) > 4.0);
    }
}
