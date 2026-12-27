//! A background of one color: drawings, logos and signatures. No network is needed, and the edge is exact.

use crate::Size;

/// How far from the ground's color a dot on the rim may be, and what part of the rim has to be near it.
const RIM: f32 = 0.045;
const PART: f32 = 0.97;
/// Nearer than this to the ground is ground.
const NEAR: f32 = 0.03;
/// A shadow only makes the ground darker, by no more than this, and changes its color by no more than that.
const DARK: f32 = 0.35;
const TINT: f32 = 0.035;
/// So dark would the thing be that throws a shadow.
const BLACK: f32 = 0.85;
/// The color of what an edge belongs to is found within so many dots.
const BESIDE: usize = 2;

fn dot(dots: &[u8], at: usize) -> &[u8] {
    &dots[at * 4..at * 4 + 4]
}

fn far(dot: &[u8], ground: [f32; 3]) -> f32 {
    (0..3)
        .map(|at| (f32::from(dot[at]) / 255.0 - ground[at]).abs())
        .fold(0.0, f32::max)
}

/// Whether a dot is the ground with a shadow on it.
fn is_shadow(dot: &[u8], ground: [f32; 3]) -> bool {
    let less = [0, 1, 2].map(|at| ground[at] - f32::from(dot[at]) / 255.0);
    let (low, high) = less.iter().fold((f32::MAX, f32::MIN), |(low, high), less| {
        (low.min(*less), high.max(*less))
    });

    low > 0.0 && high < DARK && high - low < TINT
}

/// Take a plain background out of `dots`; `None` when it has another one. Returns how much is left.
pub fn cut(dots: &mut [u8], Size { wide, high }: Size) -> Option<f32> {
    let rim: Vec<usize> = (0..wide)
        .flat_map(|x| [x, (high - 1) * wide + x])
        .chain((0..high).flat_map(|y| [y * wide, y * wide + wide - 1]))
        .collect();

    // Cut out already.
    if rim.iter().any(|at| dot(dots, *at)[3] < 250) {
        return None;
    }

    let ground = [0, 1, 2].map(|color| {
        let mut values: Vec<u8> = rim.iter().map(|at| dot(dots, *at)[color]).collect();
        let middle = values.len() / 2;

        f32::from(*values.select_nth_unstable(middle).1) / 255.0
    });
    let near = rim
        .iter()
        .filter(|at| far(dot(dots, **at), ground) < RIM)
        .count();

    if (near as f32) < PART * rim.len() as f32 {
        return None;
    }

    // Only what hangs together with the rim: the same color inside of a drawing stays.
    let distance: Vec<f32> = dots
        .as_chunks::<4>()
        .0
        .iter()
        .map(|dot| far(dot, ground))
        .collect();
    let mut left = (wide * high) as f32;
    let mut seen = vec![false; wide * high];
    let mut next = rim;
    let mut alphas: Vec<(usize, f32)> = Vec::new();

    while let Some(at) = next.pop() {
        if std::mem::replace(&mut seen[at], true) {
            continue;
        }

        let from = distance[at];
        let (x, y) = (at % wide, at / wide);
        let shadow = is_shadow(dot(dots, at), ground);
        let much = if from < NEAR {
            0.0
        } else {
            // As far from the ground as what is beside it: all of that. Half as far: half of it.
            let (top, bottom) = (y.saturating_sub(BESIDE), (y + BESIDE).min(high - 1));
            let (first, last) = (x.saturating_sub(BESIDE), (x + BESIDE).min(wide - 1));
            let most = (top..=bottom)
                .flat_map(|y| &distance[y * wide + first..=y * wide + last])
                .fold(if shadow { BLACK } else { from }, |most, value| {
                    most.max(*value)
                });

            (from / most).min(1.0)
        };

        alphas.push((at, much));

        // Over the edge, not through it.
        if from >= NEAR && !shadow && much > 0.6 {
            continue;
        }

        if x > 0 {
            next.push(at - 1);
        }

        if x + 1 < wide {
            next.push(at + 1);
        }

        if y > 0 {
            next.push(at - wide);
        }

        if y + 1 < high {
            next.push(at + wide);
        }
    }

    for (at, much) in alphas {
        // Without the ground that shone through.
        for color in 0..3 {
            let value = f32::from(dots[at * 4 + color]) / 255.0;
            let own = (value - ground[color]) / much.max(0.01) + ground[color];

            dots[at * 4 + color] = (own.clamp(0.0, 1.0) * 255.0).round() as u8;
        }

        dots[at * 4 + 3] = (much * 255.0).round() as u8;
        left -= 1.0 - much;
    }

    Some(left / (wide * high) as f32)
}
