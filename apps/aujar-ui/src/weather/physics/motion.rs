//! How the window moves on screen, turned into the push its contents feel.
//!
//! When the window speeds up to the right, everything inside is pressed to the left (and when
//! it stops, thrown to the right): the inertial force is the window's acceleration, reversed.
//! Positions arrive once per frame and in steps, so the velocity is smoothed first.

/// How quickly the smoothed velocity follows the measured one.
const SMOOTHING_SECS: f32 = 0.035;
/// The strongest push passed on, in px/s² (a hard fling).
pub(crate) const MAX_PUSH: f32 = 30_000.0;
/// A jump this large in one frame is a reopen or a monitor change, not motion.
const TELEPORT: f32 = 1500.0;
/// Slower than this (px/s) counts as still, and a push weaker than this (px/s²) as none, so
/// the smoothed motion settles to exactly zero instead of fading for ever.
const STILL_SPEED: f32 = 0.5;
const NO_PUSH: f32 = 1.0;

/// Window positions over time → the inertial push on its contents.
#[derive(Debug, Clone, Default)]
pub(crate) struct Motion {
    last: Option<(f32, f32)>,
    velocity: (f32, f32),
}

impl Motion {
    /// The window is at `origin` (screen pixels), `dt` seconds after the last sample. Returns
    /// the push on its contents in px/s² (x right, y down): the window's acceleration reversed.
    pub(crate) fn sample(&mut self, origin: (f32, f32), dt: f32) -> (f32, f32) {
        if !origin.0.is_finite() || !origin.1.is_finite() {
            return (0.0, 0.0);
        }

        let Some(last) = self.last.replace(origin) else {
            return (0.0, 0.0);
        };

        if !(dt > 1e-4 && dt.is_finite()) {
            return (0.0, 0.0);
        }

        let jump = (origin.0 - last.0, origin.1 - last.1);

        if jump.0.abs().max(jump.1.abs()) > TELEPORT {
            self.velocity = (0.0, 0.0);
            return (0.0, 0.0);
        }

        let blend = 1.0 - (-dt / SMOOTHING_SECS).exp();
        let settle = |v: f32| if v.abs() < STILL_SPEED { 0.0 } else { v };
        let velocity = (
            settle(self.velocity.0 + (jump.0 / dt - self.velocity.0) * blend),
            settle(self.velocity.1 + (jump.1 / dt - self.velocity.1) * blend),
        );
        let accel = (
            (velocity.0 - self.velocity.0) / dt,
            (velocity.1 - self.velocity.1) / dt,
        );

        self.velocity = velocity;

        let push = |a: f32| {
            if a.abs() < NO_PUSH {
                0.0
            } else {
                (-a).clamp(-MAX_PUSH, MAX_PUSH)
            }
        };

        (push(accel.0), push(accel.1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 60.0;

    #[test]
    fn a_still_window_pushes_nothing() {
        let mut motion = Motion::default();

        for _ in 0..10 {
            assert_eq!(motion.sample((100.0, 50.0), DT), (0.0, 0.0));
        }
    }

    #[test]
    fn speeding_up_to_the_right_pushes_the_contents_left() {
        let mut motion = Motion::default();
        let mut x = 0.0;
        let mut pushes = Vec::new();

        motion.sample((x, 0.0), DT);

        for _ in 0..6 {
            x += 20.0;
            pushes.push(motion.sample((x, 0.0), DT));
        }

        assert!(pushes[0].0 < -1000.0, "{pushes:?}");
        assert!(pushes.iter().all(|push| push.1 == 0.0));

        // At a steady speed the push fades away.
        for _ in 0..60 {
            x += 20.0;
            motion.sample((x, 0.0), DT);
        }

        assert!(motion.sample((x + 20.0, 0.0), DT).0.abs() < 50.0);

        // Once it stops, the push dies away to exactly zero.
        for _ in 0..120 {
            motion.sample((x, 0.0), DT);
        }

        assert_eq!(motion.sample((x, 0.0), DT), (0.0, 0.0));
    }

    #[test]
    fn jumps_and_bad_input_are_ignored() {
        let mut motion = Motion::default();

        motion.sample((0.0, 0.0), DT);

        assert_eq!(motion.sample((3000.0, 0.0), DT), (0.0, 0.0));
        assert_eq!(motion.sample((3010.0, 0.0), 0.0), (0.0, 0.0));
        assert_eq!(motion.sample((3020.0, 0.0), f32::NAN), (0.0, 0.0));
        assert_eq!(motion.sample((f32::NAN, 0.0), DT), (0.0, 0.0));

        let push = motion.sample((9000.0 - 5990.0, 0.0), 1e-3);

        assert!(push.0.abs() <= MAX_PUSH);
    }
}
