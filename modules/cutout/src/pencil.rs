//! A photo as a pencil drawing.

use crate::{Result, Size, edge::blurred};

/// How soft the pencil is: the part of the longer side that a shadow goes into the light over.
const SOFT: usize = 70;
/// How dark the lines get.
const PRESS: f32 = 2.6;
/// How much of the photo's own shadows stays.
const SHADE: f32 = 0.22;

/// Make `dots` a drawing on white paper: dark where the picture is darker than what is around it.
pub fn drawn(dots: &mut [u8], size: Size) -> Result<()> {
    size.check(dots)?;

    let gray: Vec<f32> = dots
        .as_chunks::<4>()
        .0
        .iter()
        .map(|dot| {
            let alpha = f32::from(dot[3]) / 255.0;
            let light =
                (f32::from(dot[0]) * 0.3 + f32::from(dot[1]) * 0.59 + f32::from(dot[2]) * 0.11)
                    / 255.0;

            light.mul_add(alpha, 1.0 - alpha)
        })
        .collect();
    let reach = (size.wide.max(size.high) / SOFT / 3).max(1);
    // Three times is as good as a bell.
    let around = (0..3).fold(gray.clone(), |values, _| blurred(&values, size, reach));

    for (at, dot) in dots.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let line = ((gray[at] + 0.02) / (around[at] + 0.02))
            .min(1.0)
            .powf(PRESS);
        let shade = 1.0 - (1.0 - around[at]).powi(2) * SHADE;
        let value = (line * shade * 255.0).round() as u8;

        dot.copy_from_slice(&[value, value, value, 255]);
    }

    Ok(())
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Fault;

    #[test]
    fn edges_are_drawn_and_even_places_stay_light() {
        let size = Size { wide: 90, high: 60 };
        let mut dots: Vec<u8> = (0..size.all())
            .flat_map(|at| {
                if at % size.wide < 45 {
                    [90, 60, 50, 255]
                } else {
                    [230, 220, 210, 255]
                }
            })
            .collect();

        drawn(&mut dots, size).unwrap();

        let at = |x: usize| dots[(30 * size.wide + x) * 4];

        assert!(at(44) < 170, "{}", at(44));
        assert!(at(10) > 200 && at(80) > 240);
        assert!(matches!(drawn(&mut [1, 2, 3], size), Err(Fault::Picture)));
    }
}

// endregion: --- Tests
