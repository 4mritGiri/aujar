//! A flowchart written as Mermaid, as shapes and arrows on a board.

use super::{
    arrange::Face,
    board::{Binding, Board, Element, LINE},
};
use serde_json::json;
use std::collections::BTreeMap;

const SIZE: f64 = 16.;
/// Between the rows of a chart, and between those beside each other.
const ROWS: f64 = 90.;
const BESIDE: f64 = 50.;
/// The most things in one chart.
const MOST: usize = 400;

#[derive(Debug, Clone, Default)]
struct Node {
    words: String,
    kind: &'static str,
    round: bool,
}

#[derive(Debug, Clone)]
struct Join {
    from: usize,
    to: usize,
    words: String,
    style: &'static str,
    width: f64,
    head: bool,
    both: bool,
}

#[derive(Debug, Default)]
struct Chart {
    /// Left to right, or top down.
    across: bool,
    /// From the end to the start.
    back: bool,
    names: BTreeMap<String, usize>,
    nodes: Vec<Node>,
    joins: Vec<Join>,
}

/// The board `text` describes, or why it cannot be read.
pub fn read(text: &str) -> Result<Board, String> {
    let chart = Chart::read(text)?;

    Ok(chart.draw())
}

/// The ends of what is around the words of a thing, with what it is then.
const SHAPES: [(&str, &str, &str, bool); 10] = [
    ("([", "])", "rectangle", true),
    ("((", "))", "ellipse", false),
    ("[[", "]]", "rectangle", false),
    ("[(", ")]", "ellipse", false),
    ("[/", "/]", "rectangle", false),
    ("{{", "}}", "diamond", false),
    ("[", "]", "rectangle", false),
    ("(", ")", "rectangle", true),
    ("{", "}", "diamond", false),
    (">", "]", "rectangle", false),
];

fn clean(words: &str) -> String {
    let words = words.trim().trim_matches('"');

    ["<br/>", "<br />", "<br>", "\\n"]
        .iter()
        .fold(words.to_owned(), |words, mark| words.replace(mark, "\n"))
}

impl Chart {
    fn read(text: &str) -> Result<Self, String> {
        let mut lines = text
            .lines()
            .flat_map(|line| line.split(';'))
            .map(str::trim)
            .filter(|line| !line.is_empty() && !line.starts_with("%%") && !line.starts_with("```"));
        let head = lines.next().unwrap_or_default();
        let mut words = head.split_whitespace();

        if !matches!(words.next(), Some("graph" | "flowchart")) {
            return Err(
                "Only flowcharts can be drawn: start with \u{201c}flowchart TD\u{201d}".to_owned(),
            );
        }

        let way = words.next().unwrap_or("TD");
        let mut chart = Self {
            across: matches!(way, "LR" | "RL"),
            back: matches!(way, "BT" | "RL"),
            ..Self::default()
        };

        for line in lines {
            let first = line.split_whitespace().next().unwrap_or_default();

            // How it looks, and boxes around parts of it: the things in them are drawn.
            if matches!(
                first,
                "subgraph"
                    | "end"
                    | "style"
                    | "classDef"
                    | "class"
                    | "click"
                    | "linkStyle"
                    | "direction"
            ) {
                continue;
            }

            chart
                .line(line)
                .ok_or_else(|| format!("This line is not understood: {line}"))?;

            if chart.nodes.len() > MOST {
                return Err(format!("It has more than {MOST} things"));
            }
        }

        if chart.nodes.is_empty() {
            return Err("There is nothing in it yet".to_owned());
        }

        Ok(chart)
    }

    /// `A[Tea] --> B & C -->|yes| D`.
    fn line(&mut self, line: &str) -> Option<()> {
        let (mut from, mut rest) = self.some(line)?;

        while !rest.is_empty() {
            let (join, after) = join(rest)?;
            let (to, after) = self.some(after)?;

            for a in &from {
                for b in &to {
                    self.joins.push(Join {
                        from: *a,
                        to: *b,
                        ..join.clone()
                    });
                }
            }

            (from, rest) = (to, after);
        }

        Some(())
    }

    /// One thing, or several with `&` between them, and what is after.
    fn some<'a>(&mut self, text: &'a str) -> Option<(Vec<usize>, &'a str)> {
        let (first, mut rest) = self.node(text)?;
        let mut all = vec![first];

        while let Some(after) = rest.strip_prefix('&') {
            let (next, after) = self.node(after)?;

            all.push(next);
            rest = after;
        }

        Some((all, rest))
    }

    fn node<'a>(&mut self, text: &'a str) -> Option<(usize, &'a str)> {
        let text = text.trim_start();
        let end = text
            .char_indices()
            .find(|(at, c)| {
                // `a-b` is a name, `a--b` is two.
                let joined = *c == '-'
                    && text[at + 1..].starts_with(|next: char| next.is_alphanumeric())
                    && *at > 0;

                !(c.is_alphanumeric() || *c == '_' || joined)
            })
            .map_or(text.len(), |(at, _)| at);
        let (name, rest) = text.split_at(end);

        if name.is_empty() {
            return None;
        }

        let known = self.names.get(name).copied();
        let at = known.unwrap_or_else(|| {
            self.nodes.push(Node {
                words: name.to_owned(),
                kind: "rectangle",
                round: false,
            });
            self.names.insert(name.to_owned(), self.nodes.len() - 1);
            self.nodes.len() - 1
        });
        let mut rest = rest;

        for (open, close, kind, round) in SHAPES {
            let Some(inner) = rest.strip_prefix(open) else {
                continue;
            };
            // Quoted words may have any sign in them.
            let from = match inner.strip_prefix('"') {
                Some(quoted) => quoted.find('"')? + 2,
                None => 0,
            };
            let Some(end) = inner[from..].find(close).map(|end| end + from) else {
                continue;
            };

            self.nodes[at] = Node {
                words: clean(&inner[..end]),
                kind,
                round,
            };
            rest = &inner[end + close.len()..];
            break;
        }

        // `:::name` is how it looks.
        if let Some(class) = rest.strip_prefix(":::") {
            rest = class.trim_start_matches(|c: char| c.is_alphanumeric() || c == '_');
        }

        Some((at, rest.trim_start()))
    }

    /// How far down each thing is: after everything that leads to it.
    fn ranks(&self) -> Vec<usize> {
        let mut ranks = vec![0; self.nodes.len()];

        // A chart may lead back to its start: that is no reason to go on for ever.
        for _ in 0..self.nodes.len() {
            let mut moved = false;

            for join in &self.joins {
                let next = ranks[join.from] + 1;

                if join.from < join.to && ranks[join.to] < next {
                    ranks[join.to] = next;
                    moved = true;
                }
            }

            if !moved {
                break;
            }
        }

        ranks
    }

    fn draw(&self) -> Board {
        let ranks = self.ranks();
        let sizes: Vec<(f64, f64)> = self.nodes.iter().map(room).collect();
        let deepest = ranks.iter().copied().max().unwrap_or(0);
        let mut rows: Vec<Vec<usize>> = vec![Vec::new(); deepest + 1];

        for (at, rank) in ranks.iter().enumerate() {
            rows[*rank].push(at);
        }

        // Along the chart, and beside each other.
        let along = |at: usize| {
            if self.across {
                sizes[at].0
            } else {
                sizes[at].1
            }
        };
        let beside = |at: usize| {
            if self.across {
                sizes[at].1
            } else {
                sizes[at].0
            }
        };
        let mut places = vec![(0., 0.); self.nodes.len()];
        let mut down = 0.;

        for row in &mut rows {
            // Below what leads there.
            let wish = |at: usize, places: &[(f64, f64)]| {
                let above: Vec<f64> = self
                    .joins
                    .iter()
                    .filter(|join| join.to == at && ranks[join.from] < ranks[at])
                    .map(|join| places[join.from].0)
                    .collect();

                if above.is_empty() {
                    0.
                } else {
                    above.iter().sum::<f64>() / above.len() as f64
                }
            };

            row.sort_by(|a, b| wish(*a, &places).total_cmp(&wish(*b, &places)));

            let wide: f64 = row.iter().map(|at| beside(*at) + BESIDE).sum::<f64>() - BESIDE;
            let wishes: f64 = row.iter().map(|at| wish(*at, &places)).sum();
            let mut x = wishes / row.len().max(1) as f64 - wide / 2.;
            let high = row.iter().map(|at| along(*at)).fold(0., f64::max);

            for at in row.iter().copied() {
                places[at] = (x + beside(at) / 2., down + high / 2.);
                x += beside(at) + BESIDE;
            }

            down += high + ROWS;
        }

        let mut board = Board::default();
        let mut ids = Vec::new();

        for (at, node) in self.nodes.iter().enumerate() {
            let (x, mut y) = places[at];

            if self.back {
                y = -y;
            }

            let (x, y) = if self.across { (y, x) } else { (x, y) };
            let (wide, high) = sizes[at];
            let id = board.add(Element {
                kind: node.kind.to_owned(),
                x: x - wide / 2.,
                y: y - high / 2.,
                width: wide,
                height: high,
                roughness: 1.,
                roundness: node.round.then(|| json!({ "type": 3 })),
                ..Element::default()
            });

            write(&mut board, &id, &node.words);
            ids.push(id);
        }

        for (at, join) in self.joins.iter().enumerate() {
            let head = |on: bool| on.then(|| "arrow".to_owned());
            let mut arrow = Element {
                kind: "arrow".to_owned(),
                roughness: 1.,
                stroke_style: join.style.to_owned(),
                stroke_width: join.width,
                start_binding: Some(Binding::to(&ids[join.from])),
                end_binding: Some(Binding::to(&ids[join.to])),
                start_arrowhead: head(join.both),
                end_arrowhead: head(join.head),
                ..Element::default()
            };
            let middle = |id: &str| board.get(id).map(Element::center).unwrap_or_default();

            let (from, to) = (middle(&ids[join.from]), middle(&ids[join.to]));
            // One more between the same two goes around the others.
            let beside = self.joins[..at]
                .iter()
                .filter(|other| {
                    (other.from, other.to) == (join.from, join.to)
                        || (other.to, other.from) == (join.from, join.to)
                })
                .count();

            if beside == 0 {
                arrow.set_path(&[from, to]);
            } else {
                let (dx, dy) = (to.0 - from.0, to.1 - from.1);
                let far = AROUND * beside as f64 / dx.hypot(dy).max(1.);

                arrow.roundness = Some(serde_json::json!({ "type": 2 }));
                arrow.set_path(&[
                    from,
                    (
                        f64::midpoint(from.0, to.0) - dy * far,
                        f64::midpoint(from.1, to.1) + dx * far,
                    ),
                    to,
                ]);
            }

            let id = board.add(arrow);

            if !join.words.is_empty() {
                write(&mut board, &id, &join.words);
            }
        }

        board.tie();
        board
    }
}

/// How far an arrow goes around another one.
const AROUND: f64 = 90.;

/// About how much room words need.
fn size_of(words: &str) -> (f64, f64) {
    let widest = words
        .lines()
        .map(|line| line.chars().count())
        .max()
        .unwrap_or(0);

    (
        widest as f64 * SIZE * 0.52,
        words.lines().count().max(1) as f64 * SIZE * LINE,
    )
}

fn room(node: &Node) -> (f64, f64) {
    let (wide, high) = size_of(&node.words);
    let (wide, high) = (wide + 40., high + 30.);

    match node.kind {
        "diamond" => ((wide * 1.7).max(110.), (high * 1.7).max(80.)),
        "ellipse" => ((wide * 1.3).max(90.), (high * 1.3).max(60.)),
        _ => (wide.max(100.), high.max(50.)),
    }
}

fn write(board: &mut Board, shape: &str, words: &str) {
    let (width, height) = size_of(words);
    let mut text = Element {
        kind: "text".to_owned(),
        width,
        height,
        text: words.to_owned(),
        font_size: SIZE,
        container_id: Some(shape.to_owned()),
        ..Element::default()
    };

    text.set_face(&Face::Hand);
    board.add(text);
}

/// The arrow `text` starts with, and what is after it.
fn join(text: &str) -> Option<(Join, &str)> {
    let both = text.starts_with('<');
    let text = text.strip_prefix('<').unwrap_or(text);
    let (style, width) = if text.starts_with("-.") {
        ("dotted", 2.)
    } else if text.starts_with("==") {
        ("solid", 4.)
    } else if text.starts_with("--") {
        ("solid", 2.)
    } else {
        return None;
    };
    let is_line = |c: char| matches!(c, '-' | '=' | '.');
    let after = text.trim_start_matches(is_line);
    let mut words = String::new();
    let mut rest = after;
    let mut head = after.starts_with(['>', 'x', 'o']) && !text.starts_with("-- ");

    // `-- words -->`.
    if !head && after.starts_with(' ') && (text.len() - after.len()) == 2 {
        let end = ["-->", "---", ".->", "-.-", "==>", "==="]
            .iter()
            .filter_map(|mark| after.find(mark))
            .min();

        if let Some(end) = end {
            words = clean(&after[..end]);
            rest = after[end..].trim_start_matches(is_line);
            head = rest.starts_with(['>', 'x', 'o']);
        }
    }

    if head {
        rest = &rest[1..];
    }

    let rest = rest.trim_start();
    // `-->|words|`.
    let rest = match rest.strip_prefix('|') {
        Some(inner) => {
            let (inner, after) = inner.split_once('|')?;

            words = clean(inner);
            after
        }
        None => rest,
    };

    Some((
        Join {
            from: 0,
            to: 0,
            words,
            style,
            width,
            head,
            both,
        },
        rest.trim_start(),
    ))
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_flowchart_becomes_shapes() {
        let board = read(
            "flowchart TD\n  A[Start] --> B{\"Rain (much)?\"}\n  B -->|yes| C((Stay))\n  \
             B -- no --> D(Go<br>out)\n  C & D -.-> E\n  %% a remark\n  style A fill:#fff",
        )
        .unwrap();
        let kinds = |kind: &str| {
            board
                .elements
                .iter()
                .filter(|element| element.kind == kind)
                .count()
        };

        assert_eq!(
            (kinds("rectangle"), kinds("diamond"), kinds("ellipse")),
            (3, 1, 1)
        );
        assert_eq!(kinds("arrow"), 5);

        let words = board.words();

        for part in ["Start", "Rain (much)?", "Stay", "Go\nout", "E", "yes", "no"] {
            assert!(words.contains(part), "{part} in {words}");
        }

        // Each row is under the one before.
        let y = |text: &str| {
            board
                .elements
                .iter()
                .find(|element| element.text == text)
                .unwrap()
                .center()
                .1
        };

        assert!(y("Start") < y("Rain (much)?") && y("Rain (much)?") < y("Stay"));
        assert!(y("Stay") < y("E"));
    }

    #[test]
    fn charts_lead_back_and_go_across() {
        let board = read("graph LR; a-b --> c; c --> a-b; c === d").unwrap();
        let at = |text: &str| {
            board
                .elements
                .iter()
                .find(|element| element.text == text)
                .unwrap()
                .center()
        };

        assert!(at("a-b").0 < at("c").0 && at("c").0 < at("d").0);
        assert!((at("a-b").1 - at("c").1).abs() < 1.);
        assert!(
            board
                .elements
                .iter()
                .any(|element| element.kind == "arrow" && element.end_arrowhead.is_none())
        );
    }

    #[test]
    fn what_is_no_flowchart_is_said() {
        assert!(
            read("sequenceDiagram\nA->>B: hi")
                .unwrap_err()
                .contains("flowchart")
        );
        assert!(read("graph TD\nA ~~ B").unwrap_err().contains("A ~~ B"));
        assert!(read("graph TD").is_err());
    }

    #[test]
    fn the_way_back_goes_around() {
        let board = read("flowchart TD\nA --> B\nB --> A").unwrap();
        let counts: Vec<usize> = board
            .elements
            .iter()
            .filter(|element| element.is_line())
            .map(|element| element.points.len())
            .collect();

        assert_eq!(counts, [2, 3]);
    }
}

// endregion: --- Tests
