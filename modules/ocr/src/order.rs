//! In which order the lines of a page are read: from above to below, and one column of text after the other.

use crate::Place;

type Line = Place;

/// Columns of text have lines so many times as wide as high. Those of a table are shorter.
const TEXT: f32 = 7.0;
/// And at least so many of them.
const FEW: usize = 4;

fn middle(line: &Line) -> f32 {
    f32::midpoint(line.at[1], line.at[3])
}

fn high(line: &Line) -> f32 {
    line.at[3] - line.at[1]
}

/// They stand beside each other.
fn are_beside(one: &Line, two: &Line) -> bool {
    (middle(one) - middle(two)).abs() < 0.4 * high(one).min(high(two))
}

/// Parts with nothing between them, along one side. `low` is 0 from left to right and 1 from above to below.
fn parts(mut lines: Vec<Line>, low: usize, gap: f32) -> Vec<Vec<Line>> {
    let mut out: Vec<Vec<Line>> = Vec::new();
    let mut end = f32::MIN;

    lines.sort_unstable_by(|one, two| one.at[low].total_cmp(&two.at[low]));

    for line in lines {
        match out.last_mut().filter(|_| line.at[low] < end + gap) {
            Some(part) => part.push(line),
            None => out.push(vec![line]),
        }

        end = end.max(line.at[low + 2]);
    }

    out
}

fn is_text(lines: &[Line]) -> bool {
    let mut wide: Vec<f32> = lines
        .iter()
        .map(|line| (line.at[2] - line.at[0]) / high(line).max(1.0))
        .collect();

    wide.sort_unstable_by(f32::total_cmp);
    lines.len() >= FEW && wide[wide.len() / 2] > TEXT
}

pub fn sorted(lines: Vec<Line>) -> Vec<Line> {
    let mut sizes: Vec<f32> = lines.iter().map(high).collect();

    sizes.sort_unstable_by(f32::total_cmp);

    let Some(&size) = sizes.get(sizes.len() / 2) else {
        return lines;
    };
    let columns = parts(lines.clone(), 0, 0.3 * size);

    if columns.len() > 1 && columns.iter().all(|column| is_text(column)) {
        return columns.into_iter().flat_map(sorted).collect();
    }

    // A heading over two columns keeps them together: first what is above it, then the rest.
    let mut bands = parts(lines, 1, -0.45 * size);
    let mut out: Vec<Vec<Line>> = Vec::new();

    // Bands beside each other can be columns only together.
    for band in bands.drain(..) {
        let both = out.last().map(|last| [last.as_slice(), &band].concat());

        match both.filter(|both| parts(both.clone(), 0, 0.3 * size).len() > 1) {
            Some(both) => {
                if let Some(last) = out.last_mut() {
                    *last = both;
                }
            }
            None => out.push(band),
        }
    }

    if out.len() > 1 {
        return out.into_iter().flat_map(sorted).collect();
    }

    rows(out.concat())
}

/// From above to below, and what stands beside each other from the left.
fn rows(mut lines: Vec<Line>) -> Vec<Line> {
    let mut out: Vec<Vec<Line>> = Vec::new();

    lines.sort_unstable_by(|one, two| middle(one).total_cmp(&middle(two)));

    for line in lines {
        match out.last_mut().filter(|row| are_beside(&row[0], &line)) {
            Some(row) => row.push(line),
            None => out.push(vec![line]),
        }
    }

    for row in &mut out {
        row.sort_unstable_by(|one, two| one.at[0].total_cmp(&two.at[0]));
    }

    out.concat()
}

/// Whether each begins a line, or goes on with the one before.
pub fn starts(lines: &[Line]) -> Vec<bool> {
    (0..lines.len())
        .map(|at| {
            at.checked_sub(1).is_none_or(|before| {
                let (before, line) = (&lines[before], &lines[at]);

                !are_beside(before, line) || line.at[0] < before.at[0]
            })
        })
        .collect()
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    fn places(lines: Vec<[f32; 4]>) -> Vec<Place> {
        lines
            .into_iter()
            .map(|at| Place {
                at,
                bend: crate::FLAT,
            })
            .collect()
    }

    #[test]
    fn columns_of_text_are_read_one_after_the_other() {
        let mut lines = vec![[50.0, 10.0, 900.0, 40.0]];

        for row in 0..5_u8 {
            let top = 80.0 + 30.0 * f32::from(row);

            // A little higher on the right, as on a photo.
            lines.push([500.0, top - 4.0, 900.0, top + 16.0]);
            lines.push([50.0, top, 440.0, top + 20.0]);
        }

        let found = sorted(places(lines));

        assert!(found[0].at[3] == 40.0, "{found:?}");
        assert!(
            found[1..6].iter().all(|line| line.at[0] == 50.0),
            "{found:?}"
        );
        assert!(
            found[6..].iter().all(|line| line.at[0] == 500.0),
            "{found:?}"
        );
        assert!(starts(&found).iter().all(|start| *start));
    }

    #[test]
    fn a_table_is_read_row_by_row() {
        let lines = vec![
            [300.0, 12.0, 360.0, 32.0],
            [50.0, 10.0, 200.0, 30.0],
            [50.0, 50.0, 200.0, 70.0],
            [300.0, 49.0, 360.0, 69.0],
        ];
        let found = sorted(places(lines));

        assert_eq!(
            found
                .iter()
                .map(|line| line.at[0] as i32)
                .collect::<Vec<_>>(),
            [50, 300, 50, 300]
        );
        assert_eq!(starts(&found), [true, false, true, false]);
        assert!(sorted(Vec::new()).is_empty());
    }
}

// endregion: --- Tests
