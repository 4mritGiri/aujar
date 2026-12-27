//! Where writing is: a network says for each dot how likely it is part of a line, and those together are one.

use crate::{Page, Result, engine};
use rten::{Model, ValueOrView};
use rten_tensor::{NdTensor, prelude::*};

/// The longer side of what it looks at. With less, small print is lost.
const LONGER: f32 = 1280.0;
/// A small picture is not made larger than this.
const LARGER: f32 = 1.5;
/// The network wants whole steps of this.
const STEP: usize = 32;
const LIKELY: f32 = 0.2;
/// So likely is a line on the whole.
const SURE: f32 = 0.45;
/// It finds the middle of a line, which is larger by this part of area to edge.
const MORE: f32 = 1.4;
/// What each color has on the whole, and how far it goes from that: as the network has learned.
const MIDDLE: [f32; 3] = [0.485, 0.456, 0.406];
const WIDTH: [f32; 3] = [0.229, 0.224, 0.225];

/// Left, top, right and bottom of each line.
pub fn lines(model: &Model, page: Page) -> Result<Vec<[f32; 4]>> {
    let by = (LONGER / page.wide.max(page.high) as f32).min(LARGER);
    let size = |long: usize| ((long as f32 * by / STEP as f32).round() as usize).max(1) * STEP;
    let (wide, high) = (size(page.wide), size(page.high));
    let whole = [0.0, 0.0, page.wide as f32, page.high as f32];
    let dots = page.part(whole, (wide, high), |value, color| {
        (value / 255.0 - MIDDLE[color]) / WIDTH[color]
    });
    let input = NdTensor::from_data([1, 3, high, wide], dots);
    let found: NdTensor<f32, 4> = model
        .run_one(ValueOrView::from(input.view()), None)
        .map_err(engine)?
        .try_into()
        .map_err(engine)?;
    let found = found.to_vec();

    if found.len() != wide * high {
        return Err(engine("the finder gave something else"));
    }

    let (across, down) = (
        page.wide as f32 / wide as f32,
        page.high as f32 / high as f32,
    );

    Ok(together(&found, wide)
        .into_iter()
        .map(|[left, top, right, bottom]| {
            [
                (left * across).max(0.0),
                (top * down).max(0.0),
                (right * across).min(page.wide as f32),
                (bottom * down).min(page.high as f32),
            ]
        })
        .collect())
}

/// Dots that touch each other, as a box around them.
fn together(likely: &[f32], wide: usize) -> Vec<[f32; 4]> {
    let mut known: Vec<bool> = likely.iter().map(|value| *value < LIKELY).collect();
    let mut out = Vec::new();

    for from in 0..likely.len() {
        if known[from] {
            continue;
        }

        let mut all = vec![from];
        let mut next = 0;
        let mut sum = 0.0;
        let mut at = [wide, usize::MAX, 0, 0];

        known[from] = true;

        while let Some(&dot) = all.get(next) {
            let (x, y) = (dot % wide, dot / wide);

            next += 1;
            sum += likely[dot];
            at = [
                at[0].min(x),
                at[1].min(y),
                at[2].max(x + 1),
                at[3].max(y + 1),
            ];

            let beside = [
                (x > 0).then(|| dot - 1),
                (x + 1 < wide).then_some(dot + 1),
                dot.checked_sub(wide),
                Some(dot + wide).filter(|dot| *dot < likely.len()),
            ];

            for dot in beside.into_iter().flatten() {
                if !std::mem::replace(&mut known[dot], true) {
                    all.push(dot);
                }
            }
        }

        let [left, top, right, bottom] = at.map(|side| side as f32);
        let (long, high) = (right - left, bottom - top);

        if sum / all.len() as f32 >= SURE && long >= 3.0 && high >= 3.0 {
            let more = long * high * MORE / (2.0 * (long + high));

            out.push([left - more, top - more, right + more, bottom + more]);
        }
    }

    out
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dots_that_touch_are_one_line() {
        let wide = 40;
        let mut likely = vec![0.0; wide * 20];

        for x in 5..25 {
            for y in 4..8 {
                likely[y * wide + x] = 0.9;
            }

            // Not sure enough.
            likely[14 * wide + x] = 0.3;
            likely[15 * wide + x] = 0.3;
            likely[16 * wide + x] = 0.3;
        }

        let found = together(&likely, wide);

        assert_eq!(found.len(), 1);
        assert!(found[0][0] < 5.0 && found[0][1] < 4.0 && found[0][2] > 25.0 && found[0][3] > 8.0);
    }
}

// endregion: --- Tests
