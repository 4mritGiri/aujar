//! A document as blocks: headings, lists, tables, pictures. It is stored as Markdown; this
//! reads that and writes it back. What it does not know stays as text.

use super::shape::{self, Align, Shape};
use serde::{Deserialize, Serialize};
use std::fmt::Write as _;

/// What a callout is for.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tone {
    #[default]
    Note,
    Tip,
    Warning,
    Danger,
}

impl Tone {
    pub const ALL: [Self; 4] = [Self::Note, Self::Tip, Self::Warning, Self::Danger];

    pub fn word(self) -> &'static str {
        match self {
            Self::Note => "NOTE",
            Self::Tip => "TIP",
            Self::Warning => "WARNING",
            Self::Danger => "CAUTION",
        }
    }

    fn of(word: &str) -> Self {
        match word.to_lowercase().as_str() {
            "tip" | "hint" | "success" | "check" | "done" | "example" => Self::Tip,
            "warning" | "attention" | "important" | "question" => Self::Warning,
            "caution" | "danger" | "error" | "bug" | "failure" => Self::Danger,
            _ => Self::Note,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    #[default]
    Text,
    /// 1 to 6.
    Heading(u8),
    Bullet,
    /// The number it was written with. Only the first of a list counts: see [`numbers`].
    Number(u32),
    Todo(bool),
    Quote,
    Callout(Tone),
    /// With the language, which may be empty.
    Code(String),
    Math,
    Table,
    Rule,
    /// A picture or another file; the block's text is its caption or name.
    File {
        picture: bool,
        path: String,
    },
}

impl Kind {
    pub fn is_list(&self) -> bool {
        matches!(self, Self::Bullet | Self::Number(_) | Self::Todo(_))
    }

    /// Whether Enter stays in the block.
    pub fn keeps_lines(&self) -> bool {
        matches!(self, Self::Code(_) | Self::Math)
    }

    /// Whether its lines can be in the middle or at the right.
    pub fn can_align(&self) -> bool {
        matches!(
            self,
            Self::Text | Self::Heading(_) | Self::Quote | Self::Callout(_)
        )
    }

    /// Whether its text is typed in place.
    pub fn has_text(&self) -> bool {
        !matches!(self, Self::Table | Self::Rule | Self::File { .. })
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Block {
    pub kind: Kind,
    /// How deep a list item is, or how far in anything else.
    pub indent: u8,
    /// The caption of a table or a picture, for them.
    pub text: String,
    /// A table's cells, the header first. Every row is as long as the header.
    pub rows: Vec<Vec<String>>,
    pub shape: Shape,
}

impl Block {
    pub fn new(kind: Kind, text: impl Into<String>) -> Self {
        Self {
            kind,
            text: text.into(),
            ..Self::default()
        }
    }

    /// An empty table.
    pub fn table(columns: usize, rows: usize) -> Self {
        Self {
            kind: Kind::Table,
            rows: vec![vec![String::new(); columns]; rows + 1],
            ..Self::default()
        }
    }

    /// The block typing `start` at the beginning of a line makes: `# `, `- `, `1. `, `[] `.
    pub fn typed(start: &str) -> Option<Self> {
        let block = match start {
            "[] " | "[ ] " => Self::new(Kind::Todo(false), ""),
            "[x] " => Self::new(Kind::Todo(true), ""),
            "> " | "\" " => Self::new(Kind::Quote, ""),
            "! " => Self::new(Kind::Callout(Tone::Note), ""),
            _ => {
                if let Some(language) = start
                    .strip_prefix("```")
                    .and_then(|rest| rest.strip_suffix([' ', '\n']))
                    .filter(|rest| !rest.contains(['`', ' ', '\n']))
                {
                    return Some(Self::new(Kind::Code(language.to_owned()), ""));
                }

                if !start.ends_with(' ') || start.len() > 8 {
                    return None;
                }

                if let Some(level) = heading(start) {
                    Self::new(Kind::Heading(level.0), "")
                } else {
                    Self::new(item(start)?.1, "")
                }
            }
        };

        Some(block)
    }
}

fn heading(line: &str) -> Option<(u8, &str)> {
    let level = line.bytes().take_while(|byte| *byte == b'#').count();
    let rest = line[level..].strip_prefix(' ')?;

    (1..=6)
        .contains(&level)
        .then(|| (level as u8, rest.trim_end().trim_end_matches(" #").trim()))
}

/// A list item: how far in it is, what it is, and its text.
fn item(line: &str) -> Option<(usize, Kind, &str)> {
    let body = line.trim_start_matches([' ', '\t']);
    let depth = line[..line.len() - body.len()]
        .chars()
        .map(|space| if space == '\t' { 4 } else { 1 })
        .sum();

    if let Some(rest) = ["- ", "* ", "+ "]
        .into_iter()
        .find_map(|mark| body.strip_prefix(mark))
    {
        for (mark, done) in [("[ ]", false), ("[x]", true), ("[X]", true)] {
            if let Some(text) = rest.strip_prefix(mark)
                && (text.is_empty() || text.starts_with(' '))
            {
                return Some((depth, Kind::Todo(done), text.trim_start()));
            }
        }

        return Some((depth, Kind::Bullet, rest));
    }

    if matches!(body, "-" | "*" | "+") {
        return Some((depth, Kind::Bullet, ""));
    }

    let digits = body.bytes().take_while(u8::is_ascii_digit).count();
    let rest = &body[digits..];
    let rest = rest.strip_prefix(". ").or(rest.strip_prefix(") "))?;

    // A longer one is a year, a phone number.
    (1..=3)
        .contains(&digits)
        .then(|| body[..digits].parse().ok())
        .flatten()
        .map(|number| (depth, Kind::Number(number), rest))
}

fn is_rule(line: &str) -> bool {
    let line = line.trim();

    line.len() >= 3
        && ["-", "*", "_"]
            .iter()
            .any(|mark| line.trim_matches(|c| mark.starts_with(c)).is_empty())
        && line.chars().all(|c| line.starts_with(c))
}

/// The marks that open a code block, and its language.
fn fence(line: &str) -> Option<(&str, &str)> {
    let line = line.trim_start();
    let mark = line.chars().next().filter(|mark| "`~".contains(*mark))?;
    let count = line.chars().take_while(|c| *c == mark).count();
    let language = line[count..].trim();

    (count >= 3 && !language.contains('`')).then_some((&line[..count], language))
}

fn cells(line: &str) -> Vec<String> {
    let line = line.trim();
    let line = line.strip_prefix('|').unwrap_or(line);
    let mut cells = vec![String::new()];
    let mut letters = line.chars().peekable();

    while let Some(letter) = letters.next() {
        match letter {
            '\\' if letters.peek() == Some(&'|') => {
                letters.next();

                if let Some(cell) = cells.last_mut() {
                    cell.push('|');
                }
            }
            '|' => cells.push(String::new()),
            _ => {
                if let Some(cell) = cells.last_mut() {
                    cell.push(letter);
                }
            }
        }
    }

    // What is after the last `|`.
    if cells.len() > 1 && cells.last().is_some_and(|cell| cell.trim().is_empty()) {
        cells.pop();
    }

    cells
        .into_iter()
        .map(|cell| cell.trim().replace("<br>", "\n"))
        .collect()
}

fn is_under_header(line: &str) -> bool {
    line.contains('-')
        && line.contains('|')
        && line.chars().all(|c| matches!(c, '|' | '-' | ':' | ' '))
}

/// `![caption](path)` or `[name](files/path)` alone on a line.
fn file(line: &str) -> Option<Block> {
    let line = line.trim();
    let picture = line.starts_with('!');
    let inner = line.strip_prefix('!').unwrap_or(line).strip_prefix('[')?;
    let (name, rest) = inner.split_once("](")?;
    let path = rest.strip_suffix(')')?;

    if name.contains(']') || path.contains([')', '(']) || path.is_empty() {
        return None;
    }

    (picture || path.starts_with("files/")).then(|| {
        Block::new(
            Kind::File {
                picture,
                path: path.to_owned(),
            },
            name,
        )
    })
}

/// The lines of a quote without their `>`.
fn quote(lines: &[&str]) -> Block {
    let lines: Vec<&str> = lines
        .iter()
        .map(|line| {
            let line = line.trim_start().trim_start_matches('>');

            line.strip_prefix(' ').unwrap_or(line)
        })
        .collect();
    let callout = lines
        .first()
        .and_then(|first| first.strip_prefix("[!"))
        .and_then(|first| first.split_once(']'));

    let Some((word, title)) = callout else {
        return Block::new(Kind::Quote, lines.join("\n"));
    };
    let title = title.trim_start_matches(['-', '+']).trim();
    let mut text: Vec<&str> = Vec::new();

    if !title.is_empty() {
        text.push(title);
    }

    text.extend(&lines[1..]);
    Block::new(Kind::Callout(Tone::of(word)), text.join("\n"))
}

pub fn parse(text: &str) -> Vec<Block> {
    let text = text.replace("\r\n", "\n");
    let lines: Vec<&str> = text.lines().collect();
    let mut blocks: Vec<Block> = Vec::new();
    // How far in each open list level is.
    let mut levels: Vec<usize> = Vec::new();
    let mut at = 0;
    let mut paragraph = false;
    // Comments of ours, each with the block that comes after it.
    let mut notes: Vec<(usize, &str)> = Vec::new();

    while let Some(line) = lines.get(at).copied() {
        at += 1;

        if shape::is_note(line) {
            paragraph = false;
            notes.push((blocks.len(), line));
            continue;
        }

        if line.trim().is_empty() {
            paragraph = false;
            continue;
        }

        let rest = &lines[at..];
        let was_paragraph = std::mem::take(&mut paragraph);

        if let Some((mark, language)) = fence(line) {
            let end = rest.iter().position(|line| {
                let line = line.trim();

                line.len() >= mark.len() && line.chars().all(|c| mark.starts_with(c))
            });
            let count = end.unwrap_or(rest.len());

            blocks.push(Block::new(
                Kind::Code(language.to_owned()),
                rest[..count].join("\n"),
            ));
            at += count + 1;
        } else if let Some(first) = line.trim().strip_prefix("$$") {
            if let Some(inner) = first.strip_suffix("$$").filter(|inner| !inner.is_empty()) {
                blocks.push(Block::new(Kind::Math, inner.trim()));
                levels.clear();
                continue;
            }

            let count = rest
                .iter()
                .position(|line| line.trim().ends_with("$$"))
                .unwrap_or(rest.len());
            let mut inner: Vec<&str> = std::iter::once(first)
                .chain(rest[..count].iter().copied())
                .collect();

            inner.extend(
                rest.get(count)
                    .map(|line| line.trim().trim_end_matches("$$")),
            );
            blocks.push(Block::new(Kind::Math, inner.join("\n").trim()));
            at += count + 1;
        } else if is_rule(line) {
            blocks.push(Block::new(Kind::Rule, ""));
        } else if let Some((level, words)) = heading(line) {
            blocks.push(Block::new(Kind::Heading(level), words));
        } else if line.contains('|') && rest.first().is_some_and(|next| is_under_header(next)) {
            let header = cells(line);
            let count = rest[1..]
                .iter()
                .take_while(|line| line.contains('|') && !line.trim().is_empty())
                .count();
            let width = header.len();
            let mut table = Block::new(Kind::Table, "");

            table.shape.aligns = cells(rest[0])
                .iter()
                .map(|rule| Align::of_rule(rule))
                .collect();
            table.rows.push(header);
            table.rows.extend(rest[1..=count].iter().map(|line| {
                let mut row = cells(line);

                // More cells than the header has: the last one keeps their words.
                if row.len() > width {
                    let more = row.split_off(width).join(" ");

                    if let Some(last) = row.last_mut() {
                        last.push(' ');
                        last.push_str(more.trim());
                        last.truncate(last.trim_end().len());
                    }
                }

                row.resize(width, String::new());
                row
            }));
            // Leaves nothing in the shape that does not fit.
            table.align_columns(0..0, Align::Auto);
            blocks.push(table);
            at += count + 1;
        } else if line.trim_start().starts_with('>') {
            let count = rest
                .iter()
                .take_while(|line| line.trim_start().starts_with('>'))
                .count();

            blocks.push(quote(&lines[at - 1..at + count]));
            at += count;
        } else if let Some((depth, kind, words)) = item(line) {
            while levels.last().is_some_and(|level| *level > depth) {
                levels.pop();
            }

            if levels.last().is_none_or(|level| *level < depth) {
                levels.push(depth);
            }

            blocks.push(Block {
                kind,
                indent: (levels.len() - 1).min(8) as u8,
                text: words.to_owned(),
                ..Block::default()
            });
            paragraph = true;
            continue;
        } else if let Some(file) = file(line) {
            blocks.push(file);
        } else {
            // Goes on with the paragraph, or with the list item when it is inside of it.
            let goes_on = was_paragraph && (levels.is_empty() || line.starts_with([' ', '\t']));

            match blocks.last_mut().filter(|_| goes_on) {
                Some(block) => {
                    let line = if block.kind.is_list() {
                        line.trim_start()
                    } else {
                        line
                    };

                    block.text.push('\n');
                    block.text.push_str(line);
                }
                None => {
                    blocks.push(Block::new(Kind::Text, line));
                    levels.clear();
                }
            }

            paragraph = true;
            continue;
        }

        levels.clear();
    }

    for (at, note) in notes {
        if let Some(block) = blocks.get_mut(at) {
            shape::apply(note, block);
        }
    }

    blocks
}

/// The number shown before each numbered item: they count on from the first of their list.
pub fn numbers(blocks: &[Block]) -> Vec<Option<u32>> {
    let mut open: Vec<Option<u32>> = Vec::new();

    blocks
        .iter()
        .map(|block| {
            if !block.kind.is_list() {
                open.clear();
                return None;
            }

            let depth = usize::from(block.indent);

            open.resize(depth + 1, None);

            let Kind::Number(first) = block.kind else {
                open[depth] = None;
                return None;
            };
            let number = open[depth].map_or(first, |last| last + 1);

            open[depth] = Some(number);
            Some(number)
        })
        .collect()
}

fn write_block(out: &mut String, block: &Block, number: Option<u32>) {
    let text = &block.text;

    match &block.kind {
        Kind::Text => out.push_str(text.trim_end()),
        Kind::Heading(level) => {
            let _ = write!(
                out,
                "{} {}",
                "#".repeat(usize::from(*level)),
                text.replace('\n', " ")
            );
        }
        Kind::Bullet | Kind::Number(_) | Kind::Todo(_) => {
            let pad = " ".repeat(usize::from(block.indent) * 4);
            let mark = match (&block.kind, number) {
                (Kind::Todo(true), _) => "- [x] ".to_owned(),
                (Kind::Todo(false), _) => "- [ ] ".to_owned(),
                (_, Some(number)) => format!("{number}. "),
                _ => "- ".to_owned(),
            };
            let lines = text
                .lines()
                .map(str::trim)
                .filter(|line| !line.is_empty())
                .collect::<Vec<_>>()
                .join(&format!("\n{pad}  "));

            let _ = write!(out, "{pad}{mark}{lines}");
        }
        Kind::Quote | Kind::Callout(_) => {
            if let Kind::Callout(tone) = block.kind {
                let _ = writeln!(out, "> [!{}]", tone.word());
            }

            let lines: Vec<String> = text
                .split('\n')
                .map(|line| format!("> {line}").trim_end().to_owned())
                .collect();

            out.push_str(&lines.join("\n"));
        }
        Kind::Code(language) => {
            // Longer than any fence in the code itself.
            let inside = text
                .lines()
                .map(|line| line.trim_start().bytes().take_while(|b| *b == b'`').count())
                .max()
                .unwrap_or(0);
            let fence = "`".repeat(inside.max(2) + 1);

            let _ = write!(out, "{fence}{language}\n{text}\n{fence}");
        }
        Kind::Math => {
            let _ = write!(out, "$$\n{text}\n$$");
        }
        Kind::Rule => out.push_str("---"),
        Kind::File { picture, path } => {
            let mark = if *picture { "!" } else { "" };
            let name = text.replace(['[', ']', '\n'], " ");

            let _ = write!(out, "{mark}[{}]({path})", name.trim());
        }
        Kind::Table => {
            for (index, row) in block.rows.iter().enumerate() {
                if index > 0 {
                    out.push('\n');
                }

                out.push('|');

                for cell in row {
                    let cell = cell.trim().replace('|', "\\|").replace('\n', "<br>");

                    let _ = write!(out, " {cell} |");
                }

                if index == 0 {
                    out.push_str("\n|");

                    for column in 0..row.len() {
                        let align = block.shape.aligns.get(column).copied().unwrap_or_default();

                        let _ = write!(out, " {} |", align.rule());
                    }
                }
            }
        }
    }
}

/// The blocks as Markdown. Empty paragraphs are not kept.
pub fn write(blocks: &[Block]) -> String {
    let mut out = String::new();
    let mut before: Option<&Block> = None;

    for (block, number) in blocks.iter().zip(numbers(blocks)) {
        if block.kind == Kind::Text && block.text.trim().is_empty() {
            continue;
        }

        if let Some(before) = before {
            let together = before.kind.is_list() && block.kind.is_list();

            out.push_str(if together { "\n" } else { "\n\n" });
        }

        if let Some(note) = shape::note(block) {
            out.push_str(&note);
            out.push('\n');
        }

        write_block(&mut out, block, number);
        before = Some(block);
    }

    out
}

/// LaTeX as readable text: `\frac{a}{b}`, `x^2`, `\alpha`. Not a typesetter; what it does not
/// know stays as written.
pub fn math(text: &str) -> String {
    const WORDS: [(&str, &str); 74] = [
        ("alpha", "\u{3b1}"),
        ("beta", "\u{3b2}"),
        ("gamma", "\u{3b3}"),
        ("delta", "\u{3b4}"),
        ("epsilon", "\u{3b5}"),
        ("varepsilon", "\u{3b5}"),
        ("zeta", "\u{3b6}"),
        ("eta", "\u{3b7}"),
        ("theta", "\u{3b8}"),
        ("iota", "\u{3b9}"),
        ("kappa", "\u{3ba}"),
        ("lambda", "\u{3bb}"),
        ("mu", "\u{3bc}"),
        ("nu", "\u{3bd}"),
        ("xi", "\u{3be}"),
        ("pi", "\u{3c0}"),
        ("rho", "\u{3c1}"),
        ("sigma", "\u{3c3}"),
        ("tau", "\u{3c4}"),
        ("phi", "\u{3c6}"),
        ("varphi", "\u{3c6}"),
        ("chi", "\u{3c7}"),
        ("psi", "\u{3c8}"),
        ("omega", "\u{3c9}"),
        ("Gamma", "\u{393}"),
        ("Delta", "\u{394}"),
        ("Theta", "\u{398}"),
        ("Lambda", "\u{39b}"),
        ("Pi", "\u{3a0}"),
        ("Sigma", "\u{3a3}"),
        ("Phi", "\u{3a6}"),
        ("Psi", "\u{3a8}"),
        ("Omega", "\u{3a9}"),
        ("sum", "\u{2211}"),
        ("prod", "\u{220f}"),
        ("int", "\u{222b}"),
        ("infty", "\u{221e}"),
        ("partial", "\u{2202}"),
        ("nabla", "\u{2207}"),
        ("times", "\u{d7}"),
        ("div", "\u{f7}"),
        ("cdot", "\u{b7}"),
        ("pm", "\u{b1}"),
        ("mp", "\u{2213}"),
        ("leq", "\u{2264}"),
        ("le", "\u{2264}"),
        ("geq", "\u{2265}"),
        ("ge", "\u{2265}"),
        ("neq", "\u{2260}"),
        ("ne", "\u{2260}"),
        ("approx", "\u{2248}"),
        ("equiv", "\u{2261}"),
        ("sim", "\u{223c}"),
        ("propto", "\u{221d}"),
        ("to", "\u{2192}"),
        ("rightarrow", "\u{2192}"),
        ("leftarrow", "\u{2190}"),
        ("Rightarrow", "\u{21d2}"),
        ("Leftrightarrow", "\u{21d4}"),
        ("in", "\u{2208}"),
        ("notin", "\u{2209}"),
        ("subset", "\u{2282}"),
        ("subseteq", "\u{2286}"),
        ("cup", "\u{222a}"),
        ("cap", "\u{2229}"),
        ("forall", "\u{2200}"),
        ("exists", "\u{2203}"),
        ("emptyset", "\u{2205}"),
        ("ldots", "\u{2026}"),
        ("dots", "\u{2026}"),
        ("circ", "\u{2218}"),
        ("quad", "  "),
        ("left", ""),
        ("right", ""),
    ];

    /// The `{group}` or the single letter at the start, and what is after it.
    fn group(text: &str) -> (&str, &str) {
        let text = text.trim_start();

        if let Some(inner) = text.strip_prefix('{') {
            let mut depth = 1;

            for (at, letter) in inner.char_indices() {
                depth += match letter {
                    '{' => 1,
                    '}' => -1,
                    _ => 0,
                };

                if depth == 0 {
                    return (&inner[..at], &inner[at + 1..]);
                }
            }

            return (inner, "");
        }

        if let Some(word) = text.strip_prefix('\\') {
            let end = word
                .find(|c: char| !c.is_alphabetic())
                .unwrap_or(word.len());

            return text.split_at(end + 1);
        }

        text.split_at(text.chars().next().map_or(0, char::len_utf8))
    }

    fn script(text: &str, up: bool) -> String {
        let (from, to) = if up {
            (
                "0123456789+-=()nixykabcdT",
                "\u{2070}\u{b9}\u{b2}\u{b3}\u{2074}\u{2075}\u{2076}\u{2077}\u{2078}\u{2079}\u{207a}\u{207b}\u{207c}\u{207d}\u{207e}\u{207f}\u{2071}\u{2e3}\u{2b8}\u{1d4f}\u{1d43}\u{1d47}\u{1d9c}\u{1d48}\u{1d40}",
            )
        } else {
            (
                "0123456789+-=()nixjkaetmp",
                "\u{2080}\u{2081}\u{2082}\u{2083}\u{2084}\u{2085}\u{2086}\u{2087}\u{2088}\u{2089}\u{208a}\u{208b}\u{208c}\u{208d}\u{208e}\u{2099}\u{1d62}\u{2093}\u{2c7c}\u{2096}\u{2090}\u{2091}\u{209c}\u{2098}\u{209a}",
            )
        };
        let small: Option<String> = text
            .chars()
            .map(|letter| {
                let at = from.chars().position(|c| c == letter)?;

                to.chars().nth(at)
            })
            .collect();

        small.unwrap_or_else(|| {
            let mark = if up { '^' } else { '_' };

            if text.chars().count() > 1 {
                format!("{mark}({text})")
            } else {
                format!("{mark}{text}")
            }
        })
    }

    fn read(text: &str, depth: u8) -> String {
        let mut out = String::new();
        let mut rest = text;

        // Deeper than any real formula.
        if depth > 24 {
            return text.to_owned();
        }

        while let Some(letter) = rest.chars().next() {
            let after = &rest[letter.len_utf8()..];

            match letter {
                '^' | '_' => {
                    let (inner, left) = group(after);

                    if inner.is_empty() {
                        out.push(letter);
                        rest = after;
                        continue;
                    }

                    out.push_str(&script(&read(inner, depth + 1), letter == '^'));
                    rest = left;
                }
                '{' => {
                    let (inner, left) = group(rest);

                    out.push_str(&read(inner, depth + 1));
                    rest = left;
                }
                '\\' => {
                    let end = after
                        .find(|c: char| !c.is_ascii_alphabetic())
                        .unwrap_or(after.len());
                    let (word, left) = after.split_at(end);

                    rest = left;

                    match word {
                        "" => {
                            // `\\` breaks the line, `\,` is a space, `\{` a brace.
                            let sign = left.chars().next().unwrap_or(' ');

                            out.push(match sign {
                                '\\' => '\n',
                                ',' | ';' | ':' | '!' => ' ',
                                sign => sign,
                            });
                            rest = left.get(sign.len_utf8()..).unwrap_or("");
                        }
                        "frac" | "dfrac" | "tfrac" => {
                            let (top, left) = group(left);
                            let (under, left) = group(left);
                            let part = |text: &str| {
                                let text = read(text, depth + 1);

                                if text.chars().count() > 1 && text.contains([' ', '+', '-']) {
                                    format!("({text})")
                                } else {
                                    text
                                }
                            };

                            let _ = write!(out, "{}\u{2044}{}", part(top), part(under));
                            rest = left;
                        }
                        "sqrt" => {
                            let (inner, left) = group(left);
                            let inner = read(inner, depth + 1);

                            if inner.chars().count() > 1 {
                                let _ = write!(out, "\u{221a}({inner})");
                            } else {
                                let _ = write!(out, "\u{221a}{inner}");
                            }

                            rest = left;
                        }
                        "text" | "mathrm" | "mathbf" | "mathit" | "operatorname" => {
                            let (inner, left) = group(left);

                            out.push_str(inner);
                            rest = left;
                        }
                        "dot" | "ddot" | "hat" | "widehat" | "bar" | "overline" | "tilde"
                        | "widetilde" | "vec" => {
                            let (inner, left) = group(left);
                            let inner = read(inner, depth + 1);

                            out.push_str(&inner);

                            // The mark goes over one letter; over more it would sit on the last.
                            if inner.chars().count() == 1 {
                                out.push(match word {
                                    "dot" => '\u{307}',
                                    "ddot" => '\u{308}',
                                    "hat" | "widehat" => '\u{302}',
                                    "bar" | "overline" => '\u{304}',
                                    "vec" => '\u{20d7}',
                                    _ => '\u{303}',
                                });
                            }

                            rest = left;
                        }
                        word => match WORDS.iter().find(|(name, _)| *name == word) {
                            Some((_, sign)) => out.push_str(sign),
                            // `\sin` and the like read as their name.
                            None => out.push_str(word),
                        },
                    }
                }
                _ => {
                    out.push(letter);
                    rest = after;
                }
            }
        }

        out
    }

    read(text, 0)
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: &str = "# Trip\n\nLeave on **Friday**\nby bus.\n\n- Boots\n    - Socks\n    - [x] Tent\n\
        1. One\n2. Two\n\n> Wise words\n>\n> twice\n\n> [!WARNING]\n> Mind the step\n\n\
        ```rust\nfn main() {}\n\n// ok\n```\n\n$$\nx^2\n$$\n\n| Day | Plan |\n| --- | --- |\n\
        | 1 | a \\| b<br>c |\n| 2 |  |\n\n---\n\n![View](files/a.png)\n\n[Ticket.pdf](files/b.pdf)";

    #[test]
    fn a_page_is_written_as_it_was_read() {
        let blocks = parse(PAGE);

        assert_eq!(write(&blocks), PAGE);
        assert_eq!(blocks.len(), 15);
        assert_eq!(blocks[1].text, "Leave on **Friday**\nby bus.");
        assert_eq!((blocks[4].indent, &blocks[4].kind), (1, &Kind::Todo(true)));
        assert_eq!(blocks[12 - 1].rows[1][1], "a | b\nc");
    }

    #[test]
    fn other_ways_to_write_the_same_are_read() {
        let kinds = |text| -> Vec<Kind> { parse(text).into_iter().map(|b| b.kind).collect() };

        assert_eq!(kinds("* a\n+ b"), [Kind::Bullet, Kind::Bullet]);
        assert_eq!(kinds("text\n***"), [Kind::Text, Kind::Rule]);
        assert_eq!(kinds("2026. A year"), [Kind::Text]);
        assert_eq!(kinds("#tag"), [Kind::Text]);
        assert_eq!(kinds("$$a+b$$"), [Kind::Math]);
        assert_eq!(parse("- a\n  more\n\nafter").len(), 2);
        assert_eq!(parse("- a\n\t- b\n\t\t- c\n- d")[2].indent, 2);
        assert_eq!(parse("~~~\nnever closed").len(), 1);
        assert_eq!(parse("a | b\n--|--\n1 | 2 | 3")[0].rows[1], ["1", "2 3"]);
        assert!(parse("").is_empty());
        assert!(parse("\n \n").is_empty());
        // Any order of marks is read without a panic, and nothing typed is lost.
        for odd in [
            "|",
            "|\n|-|",
            "$$",
            "```",
            ">",
            "- [ ]",
            "\u{928}\u{947}| x\n-|-",
            "![",
            "1. ",
        ] {
            let _ = write(&parse(odd));
        }
    }

    #[test]
    fn code_with_a_fence_in_it_survives() {
        let block = Block::new(Kind::Code("md".into()), "```\ninner\n```");

        assert_eq!(parse(&write(std::slice::from_ref(&block))), [block]);
    }

    #[test]
    fn lists_count_on_from_their_first_number() {
        let blocks = parse("3. a\n    1. x\n    1. y\n9. b\n\ntext\n\n1. c");

        assert_eq!(
            numbers(&blocks),
            [Some(3), Some(1), Some(2), Some(4), None, Some(1)]
        );
    }

    #[test]
    fn marks_typed_at_the_start_make_blocks() {
        let kind = |start| Block::typed(start).map(|block| block.kind);

        assert_eq!(kind("## "), Some(Kind::Heading(2)));
        assert_eq!(kind("- "), Some(Kind::Bullet));
        assert_eq!(kind("[] "), Some(Kind::Todo(false)));
        assert_eq!(kind("1. "), Some(Kind::Number(1)));
        assert_eq!(kind("```rust "), Some(Kind::Code("rust".into())));
        assert_eq!(kind("a "), None);
        assert_eq!(kind("#"), None);
    }

    #[test]
    fn formulas_read_as_text() {
        assert_eq!(
            math(r"\frac{a}{b+1} = \sqrt{x^2 + y^{10}}"),
            "a\u{2044}(b+1) = \u{221a}(x\u{b2} + y\u{b9}\u{2070})"
        );
        assert_eq!(
            math(r"\alpha_i \leq \unknown{z}"),
            "\u{3b1}\u{1d62} \u{2264} unknownz"
        );
        assert_eq!(math(r"\frac{a"), "a\u{2044}");
        assert_eq!(
            math(r"\dot V + \bar{x} + \overline{ab}"),
            "V\u{307} + x\u{304} + ab"
        );
        assert_eq!(math("^"), "^");
    }
}

// endregion: --- Tests
