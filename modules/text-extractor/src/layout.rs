//! Text laid out as it looks: recognised words joined back into lines in reading order, each
//! line indented by how far right it starts and blank lines kept where the picture has a gap.
//! Code and SQL keep their shape, which Tesseract's plain text output (it drops leading
//! spaces) loses. Also the box of each line, to show what was recognised.

use crate::ocr::Word;
use crate::text::repair_spacing;

/// A recognised line's box, in the picture's pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LineBox {
    pub left: u32,
    pub top: u32,
    pub width: u32,
    pub height: u32,
}

/// Text read from a picture, with its layout.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reading {
    /// The lines, indented as in the picture.
    pub text: String,
    /// One box per recognised line.
    pub lines: Vec<LineBox>,
    /// The languages the engine used.
    pub languages: Vec<String>,
    /// `Tesseract`, `Windows OCR` or `Apple Vision`.
    pub engine: &'static str,
}

/// A gap between lines this many line heights tall is a blank line.
const BLANK_LINE_GAP: f32 = 1.8;

/// Join `words` into indented lines, and the box of each line.
pub fn lay_out(words: &[Word]) -> (String, Vec<LineBox>) {
    let lines = group_lines(words);

    if lines.is_empty() {
        return (String::new(), Vec::new());
    }

    let char_width = char_width(words);
    let left_edge = lines.iter().map(|line| line.left).min().unwrap_or(0);
    let mut heights: Vec<u32> = lines.iter().map(|line| line.height).collect();

    heights.sort_unstable();

    let line_height = heights[heights.len() / 2].max(1) as f32;
    let mut text = String::new();
    let mut previous_bottom: Option<u32> = None;

    for line in &lines {
        if let Some(bottom) = previous_bottom {
            text.push('\n');

            let gap = line.top.saturating_sub(bottom) as f32;

            if gap >= BLANK_LINE_GAP * line_height {
                text.push('\n');
            }
        }

        let indent = ((line.left - left_edge) as f32 / char_width).round() as usize;

        text.push_str(&" ".repeat(indent));
        text.push_str(&repair_spacing(&line.text));
        previous_bottom = Some(line.top + line.height);
    }

    let boxes = lines
        .iter()
        .map(|line| LineBox {
            left: line.left,
            top: line.top,
            width: line.width,
            height: line.height,
        })
        .collect();

    (text, boxes)
}

/// Remove the indentation every line shares, make the rest even steps (the smallest indent
/// used), trim line ends and keep at most one blank line in a row.
pub fn clean_indentation(text: &str) -> String {
    let lines: Vec<&str> = text.lines().map(str::trim_end).collect();
    let indents: Vec<usize> = lines
        .iter()
        .filter(|line| !line.is_empty())
        .map(|line| line.len() - line.trim_start().len())
        .collect();
    let common = indents.iter().copied().min().unwrap_or(0);
    let step = indents
        .iter()
        .map(|indent| indent - common)
        .filter(|indent| *indent > 0)
        .min()
        .unwrap_or(1);
    // Even steps of two or four spaces, whatever the recognised step was.
    let unit = if step >= 3 { 4 } else { 2 };
    let mut out = String::new();
    let mut blank = false;

    for line in lines {
        if line.is_empty() {
            blank = !out.is_empty();
            continue;
        }

        if !out.is_empty() {
            out.push_str(if blank { "\n\n" } else { "\n" });
        }

        let indent = line.len() - line.trim_start().len() - common;
        let level = (indent as f32 / step as f32).round() as usize;

        out.push_str(&" ".repeat(level * unit));
        out.push_str(line.trim_start());
        blank = false;
    }

    out
}

struct Line {
    left: u32,
    top: u32,
    width: u32,
    height: u32,
    text: String,
}

/// Words on the same recognised line, as lines from top to bottom.
fn group_lines(words: &[Word]) -> Vec<Line> {
    let mut keys: Vec<(u32, u32, u32)> = Vec::new();
    let mut groups: Vec<Vec<&Word>> = Vec::new();

    for word in words.iter().filter(|word| !word.text.trim().is_empty()) {
        match keys.iter().position(|key| *key == word.line) {
            Some(index) => groups[index].push(word),
            None => {
                keys.push(word.line);
                groups.push(vec![word]);
            }
        }
    }

    let mut lines: Vec<Line> = groups
        .into_iter()
        .map(|mut group| {
            group.sort_by_key(|word| word.left);

            let left = group.iter().map(|w| w.left).min().unwrap_or(0);
            let top = group.iter().map(|w| w.top).min().unwrap_or(0);
            let right = group.iter().map(|w| w.left + w.width).max().unwrap_or(left);
            let bottom = group.iter().map(|w| w.top + w.height).max().unwrap_or(top);
            let text = group
                .iter()
                .map(|word| word.text.trim())
                .collect::<Vec<_>>()
                .join(" ");

            Line {
                left,
                top,
                width: right - left,
                height: bottom - top,
                text,
            }
        })
        .collect();

    // Sparse recognition returns lines in no particular order.
    lines.sort_by_key(|line| (line.top + line.height / 2, line.left));
    lines
}

/// Average width of one character, from the words' boxes.
fn char_width(words: &[Word]) -> f32 {
    let (width, chars) = words.iter().fold((0u64, 0u64), |(width, chars), word| {
        (
            width + u64::from(word.width),
            chars + word.text.trim().chars().count() as u64,
        )
    });

    if chars == 0 {
        8.0
    } else {
        (width as f32 / chars as f32).max(1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A word in a monospace picture: 10 px per character, 20 px per line.
    fn word(text: &str, column: u32, row: u32) -> Word {
        Word {
            left: 5 + column * 10,
            top: 7 + row * 20,
            width: text.chars().count() as u32 * 10,
            height: 14,
            line: (1, 1, row),
            text: text.to_owned(),
        }
    }

    #[test]
    fn indentation_and_gaps_are_kept() {
        let words = [
            word("SELECT", 0, 0),
            word("sub.*,", 2, 1),
            word("CASE", 4, 2),
            word("FROM", 0, 4),
            word("(", 5, 4),
        ];
        let (text, boxes) = lay_out(&words);

        assert_eq!(text, "SELECT\n  sub.*,\n    CASE\n\nFROM (");
        assert_eq!(boxes.len(), 4);
        assert_eq!(
            boxes[3],
            LineBox {
                left: 5,
                top: 87,
                width: 60,
                height: 14
            }
        );
    }

    #[test]
    fn lines_come_out_top_to_bottom_whatever_order_they_were_found_in() {
        let words = [word("second", 0, 1), word("first", 0, 0)];

        assert_eq!(lay_out(&words).0, "first\nsecond");
        assert_eq!(lay_out(&[]).0, "");
    }

    #[test]
    fn clean_indentation_evens_out_steps() {
        let messy = "   SELECT  \n      a,\n         b\n\n\n   FROM t";

        assert_eq!(
            clean_indentation(messy),
            "SELECT\n    a,\n        b\n\nFROM t"
        );
        assert_eq!(clean_indentation("x\n y\n  z"), "x\n  y\n    z");
        assert_eq!(clean_indentation(""), "");
    }
}
