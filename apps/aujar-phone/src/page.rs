//! A document as the page shows it: each block as HTML, with the answers of its sums, its
//! formulas and its graphs.

use aujar_math::{
    Answer, Cell, Options, Row, Sheet, Value as Number,
    graph::{Graph, View, label, ticks},
    mathml,
};
use aujar_vault::notes::{
    blocks::{self, Block, Kind},
    board::Board,
    html,
};
use serde_json::{Value, json};
use std::fmt::Write as _;

/// Around an answer in a text until its HTML is made. No key writes them.
const OPEN: char = '\u{e000}';
const TROUBLE: char = '\u{e001}';
const CLOSE: char = '\u{e002}';
const SIGNS: [char; 3] = [OPEN, TROUBLE, CLOSE];

/// The code language of a graph.
const GRAPH: &str = "graph";
const COLORS: usize = 6;

/// What to put behind a sum, and where.
fn shown(line: &str, answer: &Answer) -> Option<(usize, String)> {
    let end = answer.written.as_ref().map(|written| written.end);
    let at = end.unwrap_or(answer.at);

    match &answer.value {
        Ok(_) if end.is_some() && answer.agrees => None,
        Ok(_) if end.is_some() => Some((at, format!("{OPEN} \u{2192} {}{CLOSE}", answer.shown))),
        Ok(_) => Some((at, format!("{OPEN} {}{CLOSE}", answer.shown))),
        Err(why) => Some((at, format!("{TROUBLE} ? {why}{CLOSE}"))),
    }
    .filter(|(at, _)| line.is_char_boundary(*at))
}

fn with_answers(line: &str, answers: &[Answer]) -> String {
    let mut out = line.to_owned();

    for (at, text) in answers
        .iter()
        .rev()
        .filter_map(|answer| shown(line, answer))
    {
        out.insert_str(at, &text);
    }

    out
}

fn signs_to_tags(html: &str) -> String {
    html.replace(OPEN, "<span class=\"sum\">")
        .replace(TROUBLE, "<span class=\"sum bad\">")
        .replace(CLOSE, "</span>")
}

fn unescape(text: &str) -> String {
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&amp;", "&")
}

/// The formulas in `html` as such. Only [`html`] writes the tags that are looked for.
fn with_formulas(html: &str) -> String {
    let mut out = html.to_owned();

    for (open, close, display) in [
        ("<code class=\"math\">", "</code>", false),
        ("<pre class=\"math\">", "</pre>", true),
    ] {
        let mut done = String::with_capacity(out.len());
        let mut rest = out.as_str();

        while let Some((before, after)) = rest.split_once(open) {
            let Some((inside, after)) = after.split_once(close) else {
                break;
            };

            done.push_str(before);

            match mathml::formula(&unescape(inside), display) {
                Some(formula) if display => {
                    let _ = write!(done, "<div class=\"formula\">{formula}</div>");
                }
                Some(formula) => done.push_str(&formula),
                None => {
                    let _ = write!(done, "{open}{inside}{close}");
                }
            }

            rest = after;
        }

        done.push_str(rest);
        out = done;
    }

    out
}

/// The rows of the sheet that a block has, and the block without signs of ours.
fn rows_of(block: &Block) -> Vec<Row> {
    match &block.kind {
        Kind::Table => vec![Row::Table(block.rows.clone(), !block.shape.no_header)],
        Kind::Heading(_) | Kind::Rule | Kind::Code(_) | Kind::Math | Kind::File { .. } => {
            vec![Row::Break]
        }
        _ => block
            .text
            .split('\n')
            .map(|line| {
                if line.trim().is_empty() {
                    Row::Break
                } else {
                    Row::Words(line.to_owned())
                }
            })
            .collect(),
    }
}

fn clean(blocks: &mut [Block]) {
    for block in blocks {
        block.text.retain(|c| !SIGNS.contains(&c));

        for cell in block.rows.iter_mut().flatten() {
            cell.retain(|c| !SIGNS.contains(&c));
        }
    }
}

fn worked(blocks: &[Block], options: Options) -> Sheet {
    let mut sheet = Sheet::default();

    sheet.update(blocks.iter().flat_map(rows_of).collect(), options);
    sheet
}

/// The answers in a text, for offering to write them: where in it (as JavaScript counts), what
/// stands there already, and the answer.
fn offers(text: &str, sheet: &Sheet, first: usize) -> Vec<Value> {
    let units = |at: usize| text.get(..at).map_or(0, |text| text.encode_utf16().count());
    let mut start = 0;
    let mut out = Vec::new();

    for (at, line) in text.split('\n').enumerate() {
        for answer in sheet
            .line(first + at)
            .into_iter()
            .flat_map(|line| &line.answers)
        {
            let (from, to) = answer
                .written
                .as_ref()
                .map_or((answer.at, answer.at), |written| {
                    (written.start, written.end)
                });

            if answer.value.is_ok() && !answer.agrees && !answer.lone {
                out.push(json!([
                    units(start + from),
                    units(start + to),
                    answer.shown
                ]));
            }
        }

        start += line.len() + 1;
    }

    out
}

/// Every block with its HTML.
pub fn page(blocks: &mut [Block], options: Options, dark: bool) -> Vec<Value> {
    clean(blocks);

    let sheet = worked(blocks, options);
    let numbers = blocks::numbers(blocks);
    let mut first = 0;
    let mut task = 0;

    blocks
        .iter()
        .zip(numbers)
        .map(|(block, number)| {
            let mut seen = block.clone();
            let count = rows_of(block).len();
            let mut sums = Vec::new();

            if block.kind == Kind::Table {
                for ((row, column), cell) in sheet.line(first).into_iter().flat_map(|l| &l.cells) {
                    let Some(words) = seen.rows.get_mut(*row).and_then(|row| row.get_mut(*column))
                    else {
                        continue;
                    };

                    *words = match cell {
                        // Not finished: as it was typed.
                        Cell::Stands(Ok(value)) if value.is_empty() => continue,
                        Cell::Stands(Ok(value)) => format!("{OPEN}{value}{CLOSE}"),
                        Cell::Stands(Err(why)) => format!("{TROUBLE}? {why}{CLOSE}"),
                        Cell::Among(answers) => with_answers(words, answers),
                    };
                }
            } else if count > 1 || block.kind.has_text() {
                let lines: Vec<String> = block
                    .text
                    .split('\n')
                    .enumerate()
                    .map(|(at, line)| match sheet.line(first + at) {
                        Some(known) => with_answers(line, &known.answers),
                        None => line.to_owned(),
                    })
                    .collect();

                seen.text = lines.join("\n");
                sums = offers(&block.text, &sheet, first);
            }

            first += count;

            let html = match &block.kind {
                Kind::Code(language) if language == GRAPH => {
                    graph(&block.text, sheet.names(), None, (640., 400.), dark).0
                }
                _ => with_formulas(&signs_to_tags(&html::block(&seen, number, &mut task))),
            };

            json!({"block": block, "html": html, "sums": sums})
        })
        .collect()
}

/// The board as it is shown: with the answers of its sums, which are not in its texts.
pub fn board_with_sums(board: &Board) -> Board {
    let mut order: Vec<usize> = (0..board.elements.len())
        .filter(|at| !board.elements[*at].text.is_empty())
        .collect();

    order.sort_by(|a, b| {
        let place = |at: &usize| (board.elements[*at].y, board.elements[*at].x);
        let (a, b) = (place(a), place(b));

        a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1))
    });

    let mut rows = Vec::new();
    let mut spots = Vec::new();

    for at in order {
        for (line, text) in board.elements[at].text.split('\n').enumerate() {
            rows.push(if text.trim().is_empty() {
                Row::Break
            } else {
                Row::Words(text.to_owned())
            });
            spots.push(Some((at, line)));
        }

        // `sum` is about its own text.
        rows.push(Row::Break);
        spots.push(None);
    }

    let mut sheet = Sheet::default();
    let mut out = board.clone();

    sheet.update(rows, Options::default());

    for (line, spot) in sheet.lines().iter().zip(spots) {
        let Some((at, nth)) = spot.filter(|_| !line.answers.is_empty()) else {
            continue;
        };
        let element = &mut out.elements[at];
        let mut lines: Vec<String> = element.text.split('\n').map(str::to_owned).collect();

        if let Some(text) = lines.get_mut(nth) {
            *text = with_answers(text, &line.answers)
                .replace([OPEN, CLOSE], "")
                .replace(TROUBLE, "");
        }

        element.text = lines.join("\n");
    }

    out
}

/// The names that a graph after these blocks can use.
pub fn names(blocks: &mut [Block]) -> Vec<(String, Number)> {
    clean(blocks);
    worked(blocks, Options::default()).names().collect()
}

/// A graph as SVG, and what part of the sheet it shows.
pub fn graph(
    text: &str,
    names: impl IntoIterator<Item = (String, Number)>,
    view: Option<View>,
    (wide, high): (f64, f64),
    dark: bool,
) -> (String, View) {
    let graph = Graph::read(text, names);
    let view = view.unwrap_or_else(|| graph.view(high / wide));
    let x = |at: f64| (at - view.x.0) / (view.x.1 - view.x.0) * wide;
    let y = |at: f64| high - (at - view.y.0) / (view.y.1 - view.y.0) * high;
    let mut out = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" class=\"graph\" viewBox=\"0 0 {wide} {high}\">"
    );
    let line = if dark { "#ffffff" } else { "#000000" };

    for (across, range) in [(true, view.x), (false, view.y)] {
        let spots = ticks(range, if across { 8 } else { 6 });
        let step = spots.windows(2).next().map_or(1., |two| two[1] - two[0]);

        for spot in spots {
            let axis = spot == 0.;
            let ends = if across {
                (x(spot), 0., x(spot), high)
            } else {
                (0., y(spot), wide, y(spot))
            };
            let _ = write!(
                out,
                "<line x1=\"{:.1}\" y1=\"{:.1}\" x2=\"{:.1}\" y2=\"{:.1}\" stroke=\"{line}\" \
                 stroke-opacity=\"{}\"/>",
                ends.0,
                ends.1,
                ends.2,
                ends.3,
                if axis { 0.55 } else { 0.12 }
            );

            if !axis {
                let (left, top) = if across {
                    (x(spot) + 3., y(0.).clamp(14., high - 5.) - 3.)
                } else {
                    (x(0.).clamp(0., wide - 44.) + 4., y(spot) - 3.)
                };
                let _ = write!(
                    out,
                    "<text x=\"{left:.1}\" y=\"{top:.1}\" font-size=\"14\" fill=\"{line}\" \
                     fill-opacity=\"0.6\">{}</text>",
                    html::escape(&label(spot, step))
                );
            }
        }
    }

    for (at, curve) in graph.draw(view, 480).into_iter().enumerate() {
        for chain in &curve.lines {
            let _ = write!(
                out,
                "<polyline class=\"c{}\" fill=\"none\" points=\"",
                at % COLORS
            );

            for (px, py) in chain {
                // Far outside nothing is seen, and huge numbers draw wrong.
                let _ = write!(
                    out,
                    "{:.1},{:.1} ",
                    x(*px).clamp(-1e4, 1e4),
                    y(*py).clamp(-1e4, 1e4)
                );
            }

            out.push_str("\"/>");
        }

        for (px, py) in &curve.points {
            let _ = write!(
                out,
                "<circle class=\"c{}\" cx=\"{:.1}\" cy=\"{:.1}\" r=\"5\"/>",
                at % COLORS,
                x(*px),
                y(*py)
            );
        }
    }

    out.push_str("</svg>");
    (out, view)
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    fn html(text: &str) -> Vec<String> {
        let mut blocks = blocks::parse(text);

        page(&mut blocks, Options::default(), false)
            .iter()
            .map(|block| block["html"].as_str().unwrap().to_owned())
            .collect()
    }

    #[test]
    fn sums_have_answers() {
        let all = html("rent = 25000\n\n- rent * 12 =\n\n5 / 0 =");

        assert!(
            all[1].contains("<span class=\"sum\"> 300,000</span>"),
            "{}",
            all[1]
        );
        assert!(all[2].contains("<span class=\"sum bad\"> ?"), "{}", all[2]);

        let table = html("| Qty | Price | All |\n| --- | --- | --- |\n| 2 | 5 | =Qty * Price |");

        assert!(
            table[0].contains("<span class=\"sum\">10</span>"),
            "{}",
            table[0]
        );
    }

    #[test]
    fn what_was_printed_gets_no_answers() {
        // As `printed` in `scan.js` writes it.
        for text in [
            "g(2) = 2.2 - 4 = 0",
            "3 + 4 =",
            "a = 5\na * 2 =",
            "| a | b |\n| --- | --- |\n| 2 | =1+1 |",
        ] {
            let mut blocks = blocks::parse(&text.replace('=', "\u{2060}="));
            let html = page(&mut blocks, Options::default(), false)
                .iter()
                .map(|part| part["html"].to_string())
                .collect::<String>();

            assert!(!html.contains("sum"), "{html}");
        }
    }

    #[test]
    fn answers_are_offered_where_they_go() {
        // One sign in JavaScript is two units here and there.
        let mut blocks = vec![Block::new(
            Kind::Text,
            "\u{1f600} \u{915} 2 + 3 =\n4 * 2 = 9",
        )];
        let page = page(&mut blocks, Options::default(), false);

        assert_eq!(page[0]["sums"], json!([[12, 12, "5"], [21, 22, "8"]]));
    }

    #[test]
    fn formulas_and_graphs_are_drawn_and_nothing_else_is_a_tag() {
        let all = html(
            "so $x^2$ <img src=x>\n\n$$\n\\frac{a}{<script>}\n$$\n\n```graph\ny = x^2\n(1, 2)\n```\
             \n\n\u{e000}<b>\u{e002}",
        );

        assert!(all[0].contains("<msup>") && !all[0].contains("<img"));
        assert!(all[1].contains("<mfrac>") && !all[1].contains("<script"));
        assert!(all[2].starts_with("<svg") && all[2].contains("<polyline class=\"c0\""));
        assert!(all[2].contains("<circle class=\"c1\""));
        assert!(!all[3].contains("sum") && !all[3].contains("<b>"));
    }
}

// endregion: --- Tests
