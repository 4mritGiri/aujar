//! Rain beading on the glass.
//!
//! Beads form from spray, grow, and stay stuck while surface tension (which grows with the
//! bead's size) beats their weight (which grows with its area). A bead past that size runs
//! down, sweeping up the beads in its way, leaving a wet trail and a few tiny beads behind,
//! and joins the water at the bottom. A jolt of the window adds to the weight, so a shake
//! sets beads running sideways too.

use super::rng::Rng;
use super::world::GRAVITY;

/// The most beads on the glass; past that, new spray makes existing beads grow.
const MAX_BEADS: usize = 140;
/// Surface tension per pixel of radius: a bead of [`RUN_RADIUS`] just holds under gravity.
const PIN: f32 = RUN_RADIUS * GRAVITY / (BEAD_SIZE * BEAD_SIZE);
/// A bead this wide (radius, pixels) runs down a still window.
const RUN_RADIUS: f32 = 3.4;
/// Radius per √mass.
const BEAD_SIZE: f32 = 1.1;
/// Velocity a running bead loses per second (it drags on the glass).
const DRAG: f32 = 3.5;
/// The fastest a bead runs, px/s.
const MAX_SPEED: f32 = 900.0;
/// How long a trail stays wet, seconds.
pub(crate) const TRAIL_SECS: f32 = 2.4;
/// A running bead leaves a tiny bead behind this often (pixels travelled).
const RESIDUE_EVERY: f32 = 28.0;
const RESIDUE: f32 = 0.35;

/// One bead.
#[derive(Debug, Clone)]
pub(crate) struct Bead {
    pub position: (f32, f32),
    velocity: (f32, f32),
    pub mass: f32,
    /// Where it ran, with the time each point was wet since.
    pub trail: Vec<(f32, f32, f32)>,
    travelled: f32,
}

impl Bead {
    fn new(position: (f32, f32), mass: f32) -> Self {
        Self {
            position,
            velocity: (0.0, 0.0),
            mass,
            trail: Vec::new(),
            travelled: 0.0,
        }
    }

    /// The radius on screen.
    pub(crate) fn radius(&self) -> f32 {
        BEAD_SIZE * self.mass.max(0.0).sqrt()
    }

    pub(crate) fn running(&self) -> bool {
        self.velocity.0.hypot(self.velocity.1) > 5.0
    }
}

/// The beads on the glass.
#[derive(Debug, Clone, Default)]
pub(crate) struct Glass {
    beads: Vec<Bead>,
    /// Spray not yet turned into a bead (beads per second accumulate here).
    pending: f32,
}

impl Glass {
    pub(crate) fn beads(&self) -> &[Bead] {
        &self.beads
    }

    #[cfg(test)]
    pub(crate) fn mass(&self) -> f32 {
        self.beads.iter().map(|bead| bead.mass).sum()
    }

    /// Spray lands on the glass at `rate` beads per second for `dt` seconds, anywhere above
    /// `floor` (the water line) in an area `width` wide.
    pub(crate) fn spray(&mut self, rate: f32, dt: f32, width: f32, floor: f32, rng: &mut Rng) {
        self.pending += (rate * dt).max(0.0);

        while self.pending >= 1.0 {
            self.pending -= 1.0;

            let mass = 0.25 + 1.4 * rng.unit().powi(2);

            if self.beads.len() >= MAX_BEADS {
                let i = (rng.unit() * self.beads.len() as f32) as usize;

                if let Some(bead) = self.beads.get_mut(i) {
                    bead.mass += mass;
                }
                continue;
            }

            if floor > 10.0 {
                let at = (rng.unit() * width, rng.unit() * (floor - 10.0));

                self.beads.push(Bead::new(at, mass));
            }
        }
    }

    /// Move the beads on by `dt` seconds under `push` (px/s², x right, y down). `floor(x)` is
    /// the y of the water line. Returns the water that ran off the glass as `(x, mass)`.
    pub(crate) fn step(
        &mut self,
        dt: f32,
        push: (f32, f32),
        width: f32,
        floor: impl Fn(f32) -> f32,
    ) -> Vec<(f32, f32)> {
        if !(dt > 0.0 && dt.is_finite()) {
            return Vec::new();
        }

        let force = (
            push.0.clamp(-3.5 * GRAVITY, 3.5 * GRAVITY),
            (GRAVITY + push.1).clamp(-2.0 * GRAVITY, 3.5 * GRAVITY),
        );
        let mut residue = Vec::new();

        for bead in &mut self.beads {
            for point in &mut bead.trail {
                point.2 += dt;
            }

            bead.trail.retain(|point| point.2 < TRAIL_SECS);

            let pull = force.0.hypot(force.1);
            let hold = PIN * bead.radius() / bead.mass.max(1e-3);

            if pull > hold {
                // Free to run: what is left of the force after surface tension.
                let free = 1.0 - hold / pull;

                bead.velocity.0 += force.0 * free * dt;
                bead.velocity.1 += force.1 * free * dt;
            } else {
                // Stuck: it stops quickly.
                let stop = (-30.0 * dt).exp();

                bead.velocity.0 *= stop;
                bead.velocity.1 *= stop;
            }

            let drag = (-DRAG * dt).exp();
            let speed = bead.velocity.0.hypot(bead.velocity.1) * drag;
            let limit = if speed > MAX_SPEED {
                MAX_SPEED / speed
            } else {
                1.0
            };

            bead.velocity.0 *= drag * limit;
            bead.velocity.1 *= drag * limit;

            let step = (bead.velocity.0 * dt, bead.velocity.1 * dt);

            bead.position.0 += step.0;
            bead.position.1 += step.1;
            bead.travelled += step.0.hypot(step.1);

            if bead.running() {
                let last = bead.trail.last().map(|point| (point.0, point.1));
                let moved = last.map_or(f32::MAX, |(x, y)| {
                    (bead.position.0 - x).hypot(bead.position.1 - y)
                });

                if moved > 3.0 {
                    bead.trail.push((bead.position.0, bead.position.1, 0.0));
                }
            }

            if bead.travelled > RESIDUE_EVERY && bead.mass > 3.0 {
                bead.travelled = 0.0;
                bead.mass -= RESIDUE;
                residue.push(Bead::new(bead.position, RESIDUE));
            }
        }

        if self.beads.len() + residue.len() <= MAX_BEADS {
            self.beads.extend(residue);
        } else if let Some(bead) = self.beads.first_mut() {
            // No room: the residue stays in the bead that would have left it.
            bead.mass += residue.iter().map(|bead| bead.mass).sum::<f32>();
        }

        self.merge();

        let mut drained = Vec::new();

        self.beads.retain(|bead| {
            let (x, y) = bead.position;
            let off = !(0.0..=width).contains(&x) || y + bead.radius() >= floor(x) || y < -50.0;

            if off {
                drained.push((x.clamp(0.0, width), bead.mass));
            }

            !off
        });

        drained
    }

    /// Beads that touch run together into one (mass and momentum kept; the bigger one keeps
    /// its trail and grows).
    fn merge(&mut self) {
        let mut i = 0;

        while i < self.beads.len() {
            let mut j = i + 1;

            while j < self.beads.len() {
                let (a, b) = (&self.beads[i], &self.beads[j]);
                let reach = (a.radius() + b.radius()) * 0.8;
                let dx = a.position.0 - b.position.0;
                let dy = a.position.1 - b.position.1;

                if dx * dx + dy * dy > reach * reach {
                    j += 1;
                    continue;
                }

                let b = self.beads.swap_remove(j);
                let a = &mut self.beads[i];
                let total = a.mass + b.mass;
                let (wa, wb) = (a.mass / total, b.mass / total);

                if b.mass > a.mass {
                    a.trail = b.trail;
                }

                a.position = (
                    a.position.0 * wa + b.position.0 * wb,
                    a.position.1 * wa + b.position.1 * wb,
                );
                a.velocity = (
                    a.velocity.0 * wa + b.velocity.0 * wb,
                    a.velocity.1 * wa + b.velocity.1 * wb,
                );
                a.mass = total;
            }

            i += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 60.0;
    const FLOOR: f32 = 400.0;

    fn glass(beads: &[((f32, f32), f32)]) -> Glass {
        Glass {
            beads: beads
                .iter()
                .map(|(at, mass)| Bead::new(*at, *mass))
                .collect(),
            pending: 0.0,
        }
    }

    fn run(glass: &mut Glass, frames: u32, push: (f32, f32)) -> Vec<(f32, f32)> {
        (0..frames)
            .flat_map(|_| glass.step(DT, push, 300.0, |_| FLOOR))
            .collect()
    }

    #[test]
    fn small_beads_cling_and_big_ones_run_into_the_water() {
        let mut glass = glass(&[((50.0, 100.0), 2.0), ((200.0, 100.0), 16.0)]);
        let drained = run(&mut glass, 180, (0.0, 0.0));

        assert_eq!(glass.beads().len(), 1);
        assert_eq!(glass.beads()[0].position, (50.0, 100.0));
        assert!(drained.iter().map(|(_, mass)| mass).sum::<f32>() > 10.0);
    }

    #[test]
    fn a_shake_sets_small_beads_running_sideways() {
        let mut glass = glass(&[((150.0, 100.0), 2.0)]);

        run(&mut glass, 10, (3.0 * GRAVITY, 0.0));

        let bead = &glass.beads()[0];

        assert!(bead.position.0 > 155.0, "{:?}", bead.position);
        assert!(!bead.trail.is_empty());
    }

    #[test]
    fn touching_beads_merge_and_keep_their_water() {
        let mut glass = glass(&[
            ((100.0, 100.0), 2.0),
            ((101.0, 100.0), 2.0),
            ((260.0, 50.0), 1.0),
        ]);

        run(&mut glass, 1, (0.0, 0.0));

        assert_eq!(glass.beads().len(), 2);
        assert!((glass.mass() - 5.0).abs() < 1e-4);
    }

    #[test]
    fn spray_makes_beads_and_then_makes_them_grow() {
        let mut glass = Glass::default();
        let mut rng = Rng::new(4);

        glass.spray(400.0, 1.0, 300.0, FLOOR, &mut rng);
        assert!(glass.beads().len() <= MAX_BEADS);

        let mass = glass.mass();

        glass.spray(100.0, 1.0, 300.0, FLOOR, &mut rng);
        assert!(glass.mass() > mass);
        assert!(glass.beads().len() <= MAX_BEADS);
    }
}
