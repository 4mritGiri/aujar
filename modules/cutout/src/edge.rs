//! From a small, soft mask to a clean edge.

use crate::Size;

/// The mask is laid along edges within this part of the longer side.
const REACH: f32 = 0.012;
/// How much an edge in the picture must stand out to count.
const PLAIN: f32 = 1e-4;
/// Surer than this either way is certain.
const LOW: f32 = 0.08;
const HIGH: f32 = 0.92;

/// `values` in another size: the middle of all it covers when it gets smaller, else between four.
pub fn sized(values: &[f32], from: Size, to: Size) -> Vec<f32> {
    let across = line(values, from.wide, from.high, to.wide, false);

    line(&across, from.high, to.wide, to.high, true)
}

/// One way. `down` when a line's values are `other` apart, not beside each other.
fn line(values: &[f32], long: usize, other: usize, to: usize, down: bool) -> Vec<f32> {
    let by = long as f32 / to as f32;
    // Which values go into each new one, and how much of them.
    let parts: Vec<Vec<(usize, f32)>> = (0..to)
        .map(|at| {
            let middle = (at as f32 + 0.5).mul_add(by, -0.5);
            let reach = by.max(1.0);
            let first = (middle - reach).ceil().max(0.0) as usize;
            let last = ((middle + reach).floor().max(0.0) as usize).min(long - 1);
            let mut parts: Vec<(usize, f32)> = (first..=last)
                .map(|from| (from, 1.0 - (from as f32 - middle).abs() / reach))
                .filter(|(_, part)| *part > 0.0)
                .collect();
            let all: f32 = parts.iter().map(|(_, part)| part).sum();

            for (_, part) in &mut parts {
                *part /= all;
            }

            parts
        })
        .collect();
    let mut out = Vec::with_capacity(to * other);

    if down {
        for parts in &parts {
            let start = out.len();

            out.resize(start + other, 0.0);

            for (from, part) in parts {
                let row = &values[from * other..][..other];

                for (value, from) in out[start..].iter_mut().zip(row) {
                    *value += from * part;
                }
            }
        }
    } else {
        for row in values.chunks_exact(long) {
            out.extend(parts.iter().map(|parts| {
                parts
                    .iter()
                    .map(|(from, part)| row[*from] * part)
                    .sum::<f32>()
            }));
        }
    }

    out
}

/// The middle of the square around each value, `reach` to every side.
pub fn blurred(values: &[f32], size: Size, reach: usize) -> Vec<f32> {
    let Size { wide, high } = size;
    let mut across = vec![0.0; values.len()];

    for (row, out) in values.chunks_exact(wide).zip(across.chunks_exact_mut(wide)) {
        let mut sum: f64 = row[..reach.min(wide)]
            .iter()
            .map(|value| f64::from(*value))
            .sum();

        for at in 0..wide {
            if at + reach < wide {
                sum += f64::from(row[at + reach]);
            }

            if at > reach {
                sum -= f64::from(row[at - reach - 1]);
            }

            let many = (at + reach).min(wide - 1) - at.saturating_sub(reach) + 1;

            out[at] = (sum / many as f64) as f32;
        }
    }

    let mut sums = vec![0.0_f64; wide];
    let mut out = vec![0.0; values.len()];

    for row in across.chunks_exact(wide).take(reach) {
        for (sum, value) in sums.iter_mut().zip(row) {
            *sum += f64::from(*value);
        }
    }

    for at in 0..high {
        if at + reach < high {
            for (sum, value) in sums.iter_mut().zip(&across[(at + reach) * wide..]) {
                *sum += f64::from(*value);
            }
        }

        if at > reach {
            for (sum, value) in sums.iter_mut().zip(&across[(at - reach - 1) * wide..]) {
                *sum -= f64::from(*value);
            }
        }

        let many = (at + reach).min(high - 1) - at.saturating_sub(reach) + 1;

        for (value, sum) in out[at * wide..][..wide].iter_mut().zip(&sums) {
            *value = (*sum / many as f64) as f32;
        }
    }

    out
}

fn times(a: &[f32], b: &[f32]) -> Vec<f32> {
    a.iter().zip(b).map(|(a, b)| a * b).collect()
}

/// One color of a picture, from 0 to 1.
fn color(dots: &[u8], at: usize) -> Vec<f32> {
    dots.as_chunks::<4>()
        .0
        .iter()
        .map(|dot| f32::from(dot[at]) / 255.0)
        .collect()
}

/// `mask` along the edges of the picture (a guided filter), and certain where it is nearly so.
pub fn laid(mask: &[f32], dots: &[u8], size: Size) -> Vec<f32> {
    let reach = ((size.wide.max(size.high) as f32 * REACH) as usize).max(2);
    let gray: Vec<f32> = dots
        .as_chunks::<4>()
        .0
        .iter()
        .map(|dot| {
            let part = |at: usize, by: f32| f32::from(dot[at]) / 255.0 * by;

            part(0, 0.3) + part(1, 0.59) + part(2, 0.11)
        })
        .collect();
    let gray_middle = blurred(&gray, size, reach);
    let mask_middle = blurred(mask, size, reach);
    let both = blurred(&times(&gray, mask), size, reach);
    let square = blurred(&times(&gray, &gray), size, reach);
    let (slope, start): (Vec<f32>, Vec<f32>) = (0..mask.len())
        .map(|at| {
            let varies = gray_middle[at].mul_add(-gray_middle[at], square[at]);
            let together = gray_middle[at].mul_add(-mask_middle[at], both[at]);
            let slope = together / (varies + PLAIN);

            (slope, slope.mul_add(-gray_middle[at], mask_middle[at]))
        })
        .unzip();
    let slope = blurred(&slope, size, reach);
    let start = blurred(&start, size, reach);

    (0..mask.len())
        .map(|at| {
            let fine = slope[at].mul_add(gray[at], start[at]);

            // Far from an edge the network knows best.
            let near = 1.0 - ((mask_middle[at] - 0.5).abs() * 2.0).powi(4);
            let value = fine.mul_add(near, mask[at] * (1.0 - near));

            ((value - LOW) / (HIGH - LOW)).clamp(0.0, 1.0)
        })
        .collect()
}

/// Make `dots` as see-through as `mask` says, without the color that shone through before.
pub fn apply(dots: &mut [u8], mask: &[f32], size: Size) {
    let reach = (size.wide.max(size.high) / 100).max(3);
    let rest: Vec<f32> = mask.iter().map(|mask| 1.0 - mask).collect();
    let (much, little) = (blurred(mask, size, reach), blurred(&rest, size, reach));

    for at in 0..3 {
        let own = color(dots, at);
        let front = blurred(&times(&own, mask), size, reach);
        let back = blurred(&times(&own, &rest), size, reach);

        for (index, dot) in dots.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let mask = mask[index];

            if mask <= 0.0 || mask >= 1.0 {
                continue;
            }

            let front = front[index] / much[index].max(1e-4);
            let back = back[index] / little[index].max(1e-4);
            let seen = mask.mul_add(front, (1.0 - mask) * back);
            let value = mask.mul_add(own[index] - seen, front);

            dot[at] = (value.clamp(0.0, 1.0) * 255.0).round() as u8;
        }
    }

    for (dot, mask) in dots.as_chunks_mut::<4>().0.iter_mut().zip(mask) {
        dot[3] = (f32::from(dot[3]) * mask).round() as u8;
    }
}
