//! What changed between two texts, line by line.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Line<'a> {
    Same(&'a str),
    Added(&'a str),
    Removed(&'a str),
}

/// Lines compared one by one; more than this and the changed part is shown as replaced.
const LINES: usize = 1_500;

/// The lines of `old` and `new`, in reading order.
pub fn lines<'a>(old: &'a str, new: &'a str) -> Vec<Line<'a>> {
    let old: Vec<&str> = old.lines().collect();
    let new: Vec<&str> = new.lines().collect();
    let start = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
    let end = old[start..]
        .iter()
        .rev()
        .zip(new[start..].iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    let (a, b) = (&old[start..old.len() - end], &new[start..new.len() - end]);
    let mut out: Vec<Line> = old[..start].iter().map(|line| Line::Same(line)).collect();

    if a.len() > LINES || b.len() > LINES {
        out.extend(a.iter().map(|line| Line::Removed(line)));
        out.extend(b.iter().map(|line| Line::Added(line)));
    } else {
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

        let (mut i, mut j) = (0, 0);

        while i < a.len() || j < b.len() {
            if i < a.len() && j < b.len() && a[i] == b[j] {
                out.push(Line::Same(a[i]));
                i += 1;
                j += 1;
            } else if j == b.len()
                || (i < a.len() && common[(i + 1) * width + j] >= common[i * width + j + 1])
            {
                out.push(Line::Removed(a[i]));
                i += 1;
            } else {
                out.push(Line::Added(b[j]));
                j += 1;
            }
        }
    }

    out.extend(old[old.len() - end..].iter().map(|line| Line::Same(line)));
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
