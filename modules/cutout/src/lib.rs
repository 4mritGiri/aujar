//! Takes the background out of a picture. A drawing or a logo on one plain color is cut along that color; in
//! anything else a neural network finds what the picture is of. Its answer is small and soft, so the edge is then
//! laid along the picture's own edges, and the old background's color is taken out of hair and rims. Everything
//! happens on the device ([`models/README.md`](../models/README.md)).

mod edge;
pub mod pencil;
mod plain;

use rten::{Dimension, Model, ModelOptions, ValueOrView};
use rten_tensor::{NdTensor, prelude::*};

/// The network that comes with Aujar.
pub const QUICK: &[u8] = include_bytes!("../models/quick.onnx");

/// Nothing larger is taken: it would need gigabytes.
const MOST: usize = 50_000_000;
/// With less than this part of the picture left, nothing was found in it.
const LEAST: f32 = 0.002;

#[derive(Debug, thiserror::Error)]
pub enum Fault {
    #[error("the picture cannot be used")]
    Picture,
    #[error("nothing stands out from the background")]
    Nothing,
    #[error("the background could not be found: {0}")]
    Engine(String),
}

pub type Result<T> = std::result::Result<T, Fault>;

fn engine(fault: impl std::fmt::Display) -> Fault {
    Fault::Engine(fault.to_string())
}

/// How wide and high a picture is, in dots.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Size {
    pub wide: usize,
    pub high: usize,
}

impl Size {
    fn all(self) -> usize {
        self.wide * self.high
    }

    fn check(self, dots: &[u8]) -> Result<()> {
        let all = self
            .wide
            .checked_mul(self.high)
            .filter(|all| (1..=MOST).contains(all));

        (all.and_then(|all| all.checked_mul(4)) == Some(dots.len()))
            .then_some(())
            .ok_or(Fault::Picture)
    }
}

pub struct Cutter {
    model: Model,
    /// The side of the square it looks at.
    side: usize,
}

impl Cutter {
    /// With a network of the U²-Net family, as an ONNX file: a small one, or IS-Net.
    pub fn new(model: Vec<u8>) -> Result<Self> {
        let mut options = ModelOptions::with_all_ops();

        options.prepack_weights(true);

        let model = options.load(model).map_err(engine)?;
        let side = model
            .input_shape(0)
            .and_then(|shape| match shape.last() {
                Some(Dimension::Fixed(side)) => Some(*side),
                _ => None,
            })
            .unwrap_or(320);

        Ok(Self { model, side })
    }

    /// Make the background of `dots` see-through (red, green, blue and alpha, a byte each).
    pub fn cut(&self, dots: &mut [u8], size: Size) -> Result<()> {
        size.check(dots)?;

        if let Some(left) = plain::cut(dots, size) {
            return (left >= LEAST).then_some(()).ok_or(Fault::Nothing);
        }

        let mask = edge::laid(&self.find(dots, size)?, dots, size);

        if mask.iter().sum::<f32>() < LEAST * size.all() as f32 {
            return Err(Fault::Nothing);
        }

        edge::apply(dots, &mask, size);
        Ok(())
    }

    /// How surely each dot is part of what the picture is of, from 0 to 1.
    fn find(&self, dots: &[u8], size: Size) -> Result<Vec<f32>> {
        let side = self.side;
        // IS-Net has learned from other numbers than the small ones.
        let (middle, width) = if side >= 1024 {
            ([0.5; 3], [1.0; 3])
        } else {
            ([0.485, 0.456, 0.406], [0.229, 0.224, 0.225])
        };
        let mut planes = Vec::with_capacity(3 * side * side);

        for color in 0..3 {
            let plane: Vec<f32> = dots
                .as_chunks::<4>()
                .0
                .iter()
                // What is see-through already is no part of it.
                .map(|dot| {
                    let alpha = f32::from(dot[3]) / 255.0;

                    (f32::from(dot[color]) / 255.0).mul_add(alpha, 1.0 - alpha)
                })
                .collect();
            let plane = edge::sized(
                &plane,
                size,
                Size {
                    wide: side,
                    high: side,
                },
            );

            planes.extend(
                plane
                    .into_iter()
                    .map(|value| (value - middle[color]) / width[color]),
            );
        }

        let input = NdTensor::from_data([1, 3, side, side], planes);
        let first = *self
            .model
            .output_ids()
            .first()
            .ok_or_else(|| engine("no answer"))?;
        let input_id = *self
            .model
            .input_ids()
            .first()
            .ok_or_else(|| engine("no question"))?;
        let found = self
            .model
            .run(
                vec![(input_id, ValueOrView::from(input.view()))],
                &[first],
                None,
            )
            .map_err(engine)?
            .pop()
            .ok_or_else(|| engine("no answer"))?;
        let found: NdTensor<f32, 4> = found.try_into().map_err(engine)?;
        let mut found = found.to_vec();

        if found.len() != side * side {
            return Err(engine("it is of another size"));
        }

        let (low, high) = found
            .iter()
            .fold((f32::MAX, f32::MIN), |(low, high), value| {
                (low.min(*value), high.max(*value))
            });

        // Unsure everywhere: there is nothing it is of.
        if high < 0.2 {
            return Err(Fault::Nothing);
        }

        for value in &mut found {
            *value = (*value - low) / (high - low).max(1e-6);
        }

        Ok(edge::sized(
            &found,
            Size {
                wide: side,
                high: side,
            },
            size,
        ))
    }
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: Size = Size { wide: 96, high: 96 };

    fn picture(dot: impl Fn(usize, usize) -> [u8; 3]) -> Vec<u8> {
        (0..SIZE.all())
            .flat_map(|at| {
                let [r, g, b] = dot(at % SIZE.wide, at / SIZE.wide);

                [r, g, b, 255]
            })
            .collect()
    }

    fn cutter() -> Cutter {
        Cutter::new(QUICK.to_vec()).unwrap()
    }

    fn at(dots: &[u8], x: usize, y: usize) -> &[u8] {
        &dots[(y * SIZE.wide + x) * 4..][..4]
    }

    #[test]
    fn a_drawing_on_plain_paper_is_cut_along_it() {
        // A blue ring with paper in the middle, and a soft shadow to the right of it.
        let mut dots = picture(|x, y| {
            let far = (x as f32 - 48.0).hypot(y as f32 - 48.0);

            if (18.0..30.0).contains(&far) {
                [40, 80, 220]
            } else if (30.0..36.0).contains(&far) && x > 48 {
                [204; 3]
            } else {
                [255; 3]
            }
        });

        cutter().cut(&mut dots, SIZE).unwrap();
        assert_eq!(at(&dots, 2, 2)[3], 0);
        assert_eq!(at(&dots, 48 + 24, 48), [40, 80, 220, 255]);
        // What is inside of the drawing belongs to it.
        assert_eq!(at(&dots, 48, 48), [255; 4]);

        let shadow = at(&dots, 48 + 33, 48);

        assert!(
            shadow[3] > 30 && shadow[3] < 100 && shadow[0] < 60,
            "{shadow:?}"
        );
    }

    #[test]
    fn a_thing_before_a_busy_background_is_found() {
        let mut dots = picture(|x, y| {
            if (x as f32 - 48.0).hypot(y as f32 - 50.0) < 26.0 {
                [225, 60, 40]
            } else {
                let grain = ((x * 7 + y * 13) % 23) as u8;

                [70 + grain + y as u8 / 2, 120 + grain, 80 + x as u8 / 2]
            }
        });

        cutter().cut(&mut dots, SIZE).unwrap();
        assert!(at(&dots, 3, 3)[3] < 20);
        assert!(at(&dots, 48, 50)[3] > 235);
    }

    #[test]
    fn what_is_no_picture_is_refused() {
        assert!(matches!(
            cutter().cut(&mut [0; 7], SIZE),
            Err(Fault::Picture)
        ));

        let mut empty = picture(|_, _| [250; 3]);

        assert!(matches!(
            cutter().cut(&mut empty, SIZE),
            Err(Fault::Nothing)
        ));
        assert!(Cutter::new(vec![1, 2, 3]).is_err());
    }
}

// endregion: --- Tests
