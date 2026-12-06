//! The value scale behind a slider: maps a position along the track to a stepped value in a
//! range, and back.

use crate::error::ModelError;
use std::ops::RangeInclusive;

/// A stepped integer range a slider moves through.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SliderScale {
    min: u32,
    max: u32,
    step: u32,
}

impl SliderScale {
    /// `range` must not be empty and `step` must be at least 1.
    pub fn new(range: RangeInclusive<u32>, step: u32) -> Result<Self, ModelError> {
        let (min, max) = range.into_inner();

        if min >= max {
            return Err(ModelError::invalid(
                "range",
                format!("{min}..={max} is empty"),
            ));
        }

        if step == 0 {
            return Err(ModelError::invalid("step", "must be at least 1"));
        }

        Ok(Self { min, max, step })
    }

    /// The smallest value.
    pub fn min(&self) -> u32 {
        self.min
    }

    /// The largest value.
    pub fn max(&self) -> u32 {
        self.max
    }

    /// The value at `fraction` of the track (0 is the left end, 1 the right; anything outside
    /// is clamped), snapped to the step. The ends are always reachable.
    pub fn value_at(&self, fraction: f32) -> u32 {
        let fraction = if fraction.is_finite() {
            fraction.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let span = (self.max - self.min) as f32;
        let raw = self.min as f32 + fraction * span;
        let steps = ((raw - self.min as f32) / self.step as f32).round() as u32;

        self.min
            .saturating_add(steps.saturating_mul(self.step))
            .min(self.max)
    }

    /// Where `value` sits along the track, from 0 to 1 (values outside the range are clamped).
    pub fn fraction_of(&self, value: u32) -> f32 {
        let value = value.clamp(self.min, self.max);

        (value - self.min) as f32 / (self.max - self.min) as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_bad_scales() {
        assert!(SliderScale::new(5..=5, 1).is_err());
        assert!(SliderScale::new(0..=10, 0).is_err());
    }

    #[test]
    fn maps_the_track_to_stepped_values() -> Result<(), ModelError> {
        let scale = SliderScale::new(480..=1000, 20)?;

        assert_eq!(scale.value_at(0.0), 480);
        assert_eq!(scale.value_at(1.0), 1000);
        assert_eq!(scale.value_at(0.5), 740);
        assert_eq!(scale.value_at(-3.0), 480);
        assert_eq!(scale.value_at(f32::NAN), 480);
        assert_eq!(scale.value_at(7.0), 1000);

        Ok(())
    }

    #[test]
    fn fraction_round_trips() -> Result<(), ModelError> {
        let scale = SliderScale::new(60..=100, 1)?;

        for value in [60, 75, 94, 100] {
            assert_eq!(scale.value_at(scale.fraction_of(value)), value);
        }

        assert_eq!(scale.fraction_of(10), 0.0);

        Ok(())
    }
}
