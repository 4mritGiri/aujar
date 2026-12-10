//! Depth along the bottom of the area, in columns of [`CELL`] pixels: the shared shape of
//! gathered water and of a snow pile.

/// Width of one column, in pixels.
pub(crate) const CELL: f32 = 6.0;

/// How many columns cover `width` (at least two, so there is always a left and a right).
pub(crate) fn cells(width: f32) -> usize {
    if width.is_finite() && width > 0.0 {
        ((width / CELL).ceil() as usize).max(2)
    } else {
        2
    }
}

/// A row of depths (pixels, measured up from the bottom), one per column.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Columns {
    pub depth: Vec<f32>,
}

impl Columns {
    pub(crate) fn new(width: f32) -> Self {
        Self {
            depth: vec![0.0; cells(width)],
        }
    }

    /// Fit `width`, keeping the left side where it is. New columns start empty (what was
    /// gathered then spreads into them); columns cut off on the right push what they held into
    /// the last one left, so nothing is lost. Returns whether the size changed.
    pub(crate) fn resize(&mut self, width: f32) -> bool {
        let wanted = cells(width);

        if wanted == self.depth.len() {
            return false;
        }

        if wanted < self.depth.len() {
            let spilled: f32 = self.depth.drain(wanted..).sum();

            if let Some(last) = self.depth.last_mut() {
                *last += spilled;
            }
        } else {
            self.depth.resize(wanted, 0.0);
        }

        true
    }

    /// Total amount, in px² (depth × width).
    #[cfg(test)]
    pub(crate) fn volume(&self) -> f32 {
        self.depth.iter().sum::<f32>() * CELL
    }

    /// Average depth over the whole width.
    pub(crate) fn mean(&self) -> f32 {
        self.depth.iter().sum::<f32>() / self.depth.len().max(1) as f32
    }

    /// The column under `x` (clamped to the area).
    pub(crate) fn index(&self, x: f32) -> usize {
        let last = self.depth.len().saturating_sub(1);

        if x.is_finite() {
            ((x / CELL).floor().max(0.0) as usize).min(last)
        } else {
            0
        }
    }

    /// The depth at `x`, smooth between column centres.
    pub(crate) fn depth_at(&self, x: f32) -> f32 {
        let last = self.depth.len().saturating_sub(1);
        let position = (x / CELL - 0.5).clamp(0.0, last as f32);

        if !position.is_finite() {
            return 0.0;
        }

        let left = position.floor() as usize;
        let right = (left + 1).min(last);
        let along = position - left as f32;

        self.depth[left] * (1.0 - along) + self.depth[right] * along
    }

    /// Add `amount` of depth around `x`: half to its column, a quarter to each neighbour.
    pub(crate) fn add_at(&mut self, x: f32, amount: f32) {
        if !(amount.is_finite() && amount > 0.0) {
            return;
        }

        let i = self.index(x);
        let last = self.depth.len() - 1;
        let left = i.saturating_sub(1);
        let right = (i + 1).min(last);

        self.depth[i] += amount * 0.5;
        self.depth[left] += amount * 0.25;
        self.depth[right] += amount * 0.25;
    }

    /// Carry material between columns for `dt` seconds at `flow` (velocity at each boundary,
    /// `len + 1` values; the two walls are ignored). Each boundary takes from the column the
    /// material comes from (upwind), and no column gives away more than it holds, so the total
    /// never changes and no depth goes negative.
    pub(crate) fn transport(&mut self, flow: &[f32], dt: f32) {
        let depth = &mut self.depth;
        let n = depth.len();

        if flow.len() != n + 1 {
            return;
        }

        let mut flux: Vec<f32> = (0..=n)
            .map(|f| {
                if f == 0 || f == n {
                    return 0.0;
                }

                flow[f]
                    * if flow[f] > 0.0 {
                        depth[f - 1]
                    } else {
                        depth[f]
                    }
            })
            .collect();
        let scale: Vec<f32> = (0..n)
            .map(|i| {
                let out = (flux[i + 1].max(0.0) + (-flux[i]).max(0.0)) * dt / CELL;

                if out > depth[i] && out > 0.0 {
                    depth[i] / out
                } else {
                    1.0
                }
            })
            .collect();

        for f in 1..n {
            flux[f] *= if flux[f] > 0.0 {
                scale[f - 1]
            } else {
                scale[f]
            };
        }

        for i in 0..n {
            depth[i] = (depth[i] - dt * (flux[i + 1] - flux[i]) / CELL).max(0.0);
        }
    }

    /// The surface as `(x, depth)` from the left edge to `width`: the column centres plus
    /// both ends.
    pub(crate) fn surface(&self, width: f32) -> Vec<(f32, f32)> {
        let mut points = Vec::with_capacity(self.depth.len() + 2);

        points.push((0.0, self.depth.first().copied().unwrap_or(0.0)));

        for (i, depth) in self.depth.iter().enumerate() {
            let x = (i as f32 + 0.5) * CELL;

            if x < width {
                points.push((x, *depth));
            }
        }

        points.push((width, self.depth_at(width)));
        points
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resizing_keeps_every_drop() {
        let mut columns = Columns::new(120.0);

        columns.depth.iter_mut().for_each(|depth| *depth = 3.0);

        let before = columns.volume();

        assert!(columns.resize(60.0));
        assert!((columns.volume() - before).abs() < 1e-3);
        assert!(columns.resize(240.0));
        assert!((columns.volume() - before).abs() < 1e-3);
        assert!(!columns.resize(240.0));
        assert_eq!(cells(f32::NAN), 2);
    }

    #[test]
    fn depth_is_smooth_and_adding_conserves() {
        let mut columns = Columns::new(60.0);

        columns.add_at(30.0, 4.0);
        assert!((columns.volume() - 4.0 * CELL).abs() < 1e-4);
        assert!(columns.depth_at(33.0) > columns.depth_at(50.0));
        assert_eq!(columns.depth_at(f32::NAN), 0.0);

        // Adding at the very edge still keeps the whole amount.
        columns.add_at(-50.0, 2.0);
        assert!((columns.volume() - 6.0 * CELL).abs() < 1e-4);

        let surface = columns.surface(60.0);

        assert_eq!(surface.first().map(|p| p.0), Some(0.0));
        assert_eq!(surface.last().map(|p| p.0), Some(60.0));
    }
}
