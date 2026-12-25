//! What changed between two texts, line by line.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Line<'a> {
    Same(&'a str),
    Added(&'a str),
    Removed(&'a str),
}

/// Lines compared one by one; more than this and the changed part is shown as replaced.
const LINES: usize = 1_500;

/// Which of `old` are also in `new`, in order: their places in both. `None` when too much changed
/// to compare it.
pub(super) fn pairs<T: PartialEq>(old: &[T], new: &[T]) -> Option<Vec<(usize, usize)>> {
    let start = old.iter().zip(new).take_while(|(a, b)| a == b).count();
    let end = old[start..]
        .iter()
        .rev()
        .zip(new[start..].iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    let (a, b) = (&old[start..old.len() - end], &new[start..new.len() - end]);

    if a.len() > LINES || b.len() > LINES {
        return None;
    }

    // The longest common subsequence of what is left of `a` and `b` at each place.
    let width = b.len() + 1;
    let mut common = vec![0_u16; (a.len() + 1) * width];

    for i in (0..a.len()).rev() {
        for j in (0..b.len()).rev() {
            common[i * width + j] = if a[i] == b[j] {
                common[(i + 1) * width + j + 1] + 1
            } else {
                common[(i + 1) * width + j].max(common[i * width + j + 1])
            };
        }
    }

    let mut out: Vec<(usize, usize)> = (0..start).map(|at| (at, at)).collect();
    let (mut i, mut j) = (0, 0);

    while i < a.len() && j < b.len() {
        if a[i] == b[j] {
            out.push((start + i, start + j));
            i += 1;
            j += 1;
        } else if common[(i + 1) * width + j] >= common[i * width + j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }

    out.extend((0..end).map(|at| (old.len() - end + at, new.len() - end + at)));
    Some(out)
}

/// The lines of `old` and `new`, in reading order.
pub fn lines<'a>(old: &'a str, new: &'a str) -> Vec<Line<'a>> {
    let old: Vec<&str> = old.lines().collect();
    let new: Vec<&str> = new.lines().collect();
    let same = pairs(&old, &new).unwrap_or_default();
    let mut out = Vec::with_capacity(old.len().max(new.len()));
    let (mut i, mut j) = (0, 0);

    for (a, b) in same.into_iter().chain([(old.len(), new.len())]) {
        out.extend(old[i..a].iter().map(|line| Line::Removed(line)));
        out.extend(new[j..b].iter().map(|line| Line::Added(line)));
        out.extend(old.get(a).map(|line| Line::Same(line)));
        (i, j) = (a + 1, b + 1);
    }

    out
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::{Line::*, *};

    #[test]
    fn a_changed_line_is_removed_and_added() {
        assert_eq!(
            lines("a\nb\nc", "a\nx\nc\nd"),
            [Same("a"), Removed("b"), Added("x"), Same("c"), Added("d")]
        );
        assert_eq!(lines("", "a"), [Added("a")]);
        assert_eq!(lines("a\na", "a"), [Same("a"), Removed("a")]);
        assert!(lines("", "").is_empty());
    }

    #[test]
    fn a_long_rewrite_is_not_compared_line_by_line() {
        let old = "x\n".repeat(LINES + 1);

        assert_eq!(lines(&old, "y").len(), LINES + 2);
    }
}

// endregion: --- Tests
