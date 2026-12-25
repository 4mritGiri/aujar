//! A formula as MathML, which browsers lay out themselves. Whatever is in it, only the tags
//! written here come out.

use crate::tex::{Class, Columns, Face, Node, Over, Row, parse};
use std::fmt::Write as _;

/// Longer ones are not read.
const LONGEST: usize = 8_000;

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// `text` as a `<math>` element; `None` when it is too long or empty.
pub fn formula(text: &str, display: bool) -> Option<String> {
    let row = (text.len() <= LONGEST).then(|| parse(text))?;

    (!row.is_empty()).then(|| {
        format!(
            "<math{}>{}</math>",
            if display { " display=\"block\"" } else { "" },
            group(&row, display)
        )
    })
}

fn group(row: &Row, display: bool) -> String {
    match row.as_slice() {
        [only] => node(only, display),
        nodes => {
            let inside: String = nodes.iter().map(|part| node(part, display)).collect();

            format!("<mrow>{inside}</mrow>")
        }
    }
}

fn variant(face: Face) -> &'static str {
    match face {
        Face::Bold => " mathvariant=\"bold\"",
        Face::Slanted => " mathvariant=\"italic\"",
        _ => "",
    }
}

/// Letters of these faces have signs of their own, where browsers know no `mathvariant`.
fn faced(sign: char, face: Face) -> char {
    let small = |start: u32| char::from_u32(start + u32::from(sign) - u32::from('a'));
    let large = |start: u32| char::from_u32(start + u32::from(sign) - u32::from('A'));
    let found = match (face, sign) {
        (Face::Bold, 'a'..='z') => small(0x1d41a),
        (Face::Bold, 'A'..='Z') => large(0x1d400),
        (Face::Bold, '0'..='9') => char::from_u32(0x1d7ce + u32::from(sign) - u32::from('0')),
        (Face::Ams, 'C') => Some('\u{2102}'),
        (Face::Ams, 'H') => Some('\u{210d}'),
        (Face::Ams, 'N') => Some('\u{2115}'),
        (Face::Ams, 'P') => Some('\u{2119}'),
        (Face::Ams, 'Q') => Some('\u{211a}'),
        (Face::Ams, 'R') => Some('\u{211d}'),
        (Face::Ams, 'Z') => Some('\u{2124}'),
        (Face::Ams, 'A'..='Z') => large(0x1d538),
        (Face::Script, 'A'..='Z') => large(0x1d4d0),
        _ => None,
    };

    found.unwrap_or(sign)
}

fn sign(which: char, face: Face, class: Class) -> String {
    let shown = escape(&faced(which, face).to_string());

    if which.is_ascii_digit() || which == '.' {
        return format!("<mn>{shown}</mn>");
    }

    if class == Class::Ord && which.is_alphabetic() {
        // One upright letter would be slanted by itself.
        let upright = if face == Face::Main {
            " mathvariant=\"normal\""
        } else {
            ""
        };

        return format!("<mi{upright}>{shown}</mi>");
    }

    let form = match class {
        Class::Open | Class::Close | Class::Ord | Class::Punct => " stretchy=\"false\"",
        _ => "",
    };

    format!("<mo{form}>{shown}</mo>")
}

fn space(room: f32) -> String {
    format!("<mspace width=\"{room:.3}em\"/>")
}

fn fence(sign: Option<char>) -> String {
    sign.map_or_else(String::new, |sign| {
        format!("<mo stretchy=\"true\">{}</mo>", escape(&sign.to_string()))
    })
}

fn around(base: &str, under: &str, over: &str, (low, high, both): (&str, &str, &str)) -> String {
    match (under.is_empty(), over.is_empty()) {
        (true, true) => base.to_owned(),
        (false, true) => format!("<{low}>{base}{under}</{low}>"),
        (true, false) => format!("<{high}>{base}{over}</{high}>"),
        (false, false) => format!("<{both}>{base}{under}{over}</{both}>"),
    }
}

const BESIDE: (&str, &str, &str) = ("msub", "msup", "msubsup");
const STACKED: (&str, &str, &str) = ("munder", "mover", "munderover");

fn some(row: &Row, display: bool) -> String {
    if row.is_empty() {
        String::new()
    } else {
        group(row, display)
    }
}

fn node(part: &Node, display: bool) -> String {
    match part {
        Node::Sign(which, face, class) => sign(*which, *face, *class),
        // With a stroke through it, as one sign.
        Node::Not(which) => format!("<mo>{}\u{338}</mo>", escape(&which.to_string())),
        Node::Words(words, face) => {
            let words = words.replace(' ', "\u{a0}");

            format!("<mtext{}>{}</mtext>", variant(*face), escape(&words))
        }
        Node::Space(room) => space(*room),
        Node::Group(row) => group(row, display),
        Node::Style(display, row) => format!(
            "<mstyle displaystyle=\"{display}\">{}</mstyle>",
            group(row, *display)
        ),
        Node::Fraction {
            top,
            under,
            line,
            display: size,
        } => {
            let inside = format!(
                "<mfrac{}>{}{}</mfrac>",
                if *line { "" } else { " linethickness=\"0\"" },
                group(top, false),
                group(under, false)
            );

            match size {
                Some(size) => format!("<mstyle displaystyle=\"{size}\">{inside}</mstyle>"),
                None => inside,
            }
        }
        Node::Root { index, inner } if index.is_empty() => {
            format!("<msqrt>{}</msqrt>", group(inner, display))
        }
        Node::Root { index, inner } => format!(
            "<mroot>{}{}</mroot>",
            group(inner, display),
            group(index, false)
        ),
        Node::Scripts { base, under, over } => {
            let stacked = matches!(
                base.as_slice(),
                [Node::Big { limits, .. }] if limits.unwrap_or(display)
            ) || matches!(
                base.as_slice(),
                [Node::Beside {
                    what: Over::Brace,
                    ..
                }]
            );

            around(
                &group(base, display),
                &some(under, false),
                &some(over, false),
                if stacked { STACKED } else { BESIDE },
            )
        }
        Node::Big { sign, name, .. } => match sign {
            Some(sign) => format!(
                "<mo largeop=\"true\" movablelimits=\"false\">{}</mo>",
                escape(&sign.to_string())
            ),
            None => format!("<mo>{}</mo>", escape(name)),
        },
        Node::Fence {
            left,
            inner,
            middle,
            right,
        } => {
            let mut out = format!("<mrow>{}", fence(*left));

            for (at, part) in inner.iter().enumerate() {
                if at > 0 {
                    out.push_str(&fence(middle.get(at - 1).copied()));
                }

                out.push_str(&some(part, display));
            }

            out + &fence(*right) + "</mrow>"
        }
        Node::Tall(which, steps, _) => {
            let size = [1.2, 1.8, 2.4, 3.][usize::from(*steps).clamp(1, 4) - 1];

            format!(
                "<mo stretchy=\"true\" minsize=\"{size}em\" maxsize=\"{size}em\">{}</mo>",
                escape(&which.to_string())
            )
        }
        Node::Accent(which, inner) => format!(
            "<mover accent=\"true\">{}<mo stretchy=\"false\">{}</mo></mover>",
            group(inner, display),
            escape(&which.to_string())
        ),
        Node::Beside { what, over, inner } => {
            let sign = match (what, over) {
                (Over::Line, true) => '\u{203e}',
                (Over::Line, false) => '_',
                (Over::Brace, true) => '\u{23de}',
                (Over::Brace, false) => '\u{23df}',
                (Over::Arrow, _) => '\u{2192}',
            };
            let tag = if *over { "mover" } else { "munder" };

            format!(
                "<{tag}>{}<mo stretchy=\"true\">{sign}</mo></{tag}>",
                group(inner, display)
            )
        }
        Node::Arrow { sign, over, under } => around(
            &format!(
                "<mo stretchy=\"true\" minsize=\"2em\">{}</mo>",
                escape(&sign.to_string())
            ),
            &some(under, false),
            &some(over, false),
            STACKED,
        ),
        Node::Stack { base, over, under } => around(
            &group(base, display),
            &some(under, false),
            &some(over, false),
            STACKED,
        ),
        Node::Boxed(inner) => format!("<mrow class=\"boxed\">{}</mrow>", group(inner, display)),
        Node::Grid { rows, columns, .. } => {
            let mut out = String::from("<mtable>");

            for row in rows {
                out.push_str("<mtr>");

                for (at, cell) in row.iter().enumerate() {
                    let side = match columns {
                        Columns::Pairs if at % 2 == 0 => "right",
                        Columns::Pairs => "left",
                        Columns::Set(set) => match set.chars().nth(at).or(set.chars().last()) {
                            Some('l') => "left",
                            Some('r') => "right",
                            _ => "center",
                        },
                    };

                    let _ = write!(
                        out,
                        "<mtd class=\"{side}\">{}</mtd>",
                        some(cell, matches!(columns, Columns::Pairs))
                    );
                }

                out.push_str("</mtr>");
            }

            out + "</mtable>"
        }
    }
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formulas_become_mathml() {
        let of = |text: &str| formula(text, false).unwrap();

        assert_eq!(of("x^2"), "<math><msup><mi>x</mi><mn>2</mn></msup></math>");
        assert!(of(r"\frac{a}{b}").contains("<mfrac><mi>a</mi><mi>b</mi></mfrac>"));
        assert!(of(r"\sqrt[3]{x}").contains("<mroot><mi>x</mi><mn>3</mn></mroot>"));
        assert!(of(r"\left(\frac12\right)").contains("<mo stretchy=\"true\">(</mo>"));
        assert!(of(r"\begin{pmatrix}1&2\\3&4\end{pmatrix}").contains("<mtable>"));
        assert!(
            formula(r"\sum_{i=1}^n i", true)
                .unwrap()
                .contains("<munderover>")
        );
        assert_eq!(formula("", true), None);
    }

    #[test]
    fn nothing_of_the_text_is_a_tag() {
        for text in [
            "<script>alert(1)</script>",
            r"\text{<img src=x onerror=alert(1)>}",
            r"\operatorname{<b>}",
            "a<b>c",
        ] {
            let html = formula(text, false).unwrap();

            assert!(
                !html.contains("<script") && !html.contains("<img") && !html.contains("<b>"),
                "{html}"
            );
        }
    }
}

// endregion: --- Tests
