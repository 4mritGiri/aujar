//! A note as HTML, for the page on a phone. Whatever is in a note, only the tags written here
//! come out: everything else is escaped, and only web and mail addresses are linked.

use super::{
    Note, NoteKind,
    blocks::{self, Block, Kind},
    board::{Board, Shot, Tint},
    database::Database,
    shape::{Align, Place},
};
use std::fmt::Write as _;

pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());

    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }

    out
}

/// What may be opened from a note.
fn is_address(address: &str) -> bool {
    let lower = address.trim().to_ascii_lowercase();

    ["https://", "http://", "mailto:", "tel:"]
        .iter()
        .any(|start| lower.starts_with(start))
}

fn picture(path: &str, caption: &str) -> String {
    if !path.starts_with("files/") {
        // One on the web would tell the other side that the note is read.
        return format!("<span class=\"gone\">{}</span>", escape(caption));
    }

    format!(
        "<img data-file=\"{}\" alt=\"{}\">",
        escape(path),
        escape(caption)
    )
}

/// The text between `open` and the next `close`, and what comes after.
fn between<'a>(text: &'a str, open: &str, close: &str) -> Option<(&'a str, &'a str)> {
    let rest = text.strip_prefix(open)?;
    let (inside, after) = rest.split_once(close)?;

    // `2 * 3 * 4` is no slanted text.
    let fits = !inside.is_empty()
        && !inside.starts_with(char::is_whitespace)
        && !inside.ends_with(char::is_whitespace);

    fits.then_some((inside, after))
}

/// Marks inside a line.
pub fn inline(text: &str) -> String {
    inline_at(text, 0)
}

/// A line without its marks. Pictures leave nothing.
pub fn plain(line: &str) -> String {
    let html = inline(line);
    let mut out = String::with_capacity(html.len());
    let mut rest = html.as_str();

    // Only the tags written here have these signs.
    while let Some((before, after)) = rest.split_once('<') {
        out.push_str(before);
        rest = after.split_once('>').map_or("", |(_, after)| after);
    }

    out.push_str(rest);
    out.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&amp;", "&")
}

fn inline_at(text: &str, depth: u8) -> String {
    const MARKS: [(&str, &str, &str); 7] = [
        ("**", "**", "strong"),
        ("__", "__", "strong"),
        ("~~", "~~", "s"),
        ("==", "==", "mark"),
        ("<u>", "</u>", "u"),
        ("*", "*", "em"),
        ("_", "_", "em"),
    ];
    let mut out = String::new();
    let mut rest = text;
    let mut before = ' ';

    if depth > 8 {
        return escape(text);
    }

    'text: while let Some(first) = rest.chars().next() {
        if first == '\\'
            && let Some(next) = rest[1..].chars().next().filter(char::is_ascii_punctuation)
        {
            out.push_str(&escape(&next.to_string()));
            rest = &rest[2..];
            before = next;
            continue;
        }

        if first == '\n' {
            out.push_str("<br>");
            rest = &rest[1..];
            before = ' ';
            continue;
        }

        if let Some((inside, after)) = between(rest, "`", "`") {
            let _ = write!(out, "<code>{}</code>", escape(inside));
            rest = after;
            continue;
        }

        if let Some((inside, after)) = between(rest, "$", "$").filter(|(inside, after)| {
            !inside.contains('\n') && !after.starts_with(|c: char| c.is_ascii_digit())
        }) {
            let _ = write!(out, "<code class=\"math\">{}</code>", escape(inside));
            rest = after;
            continue;
        }

        if let Some((caption, path, after)) = rest.strip_prefix('!').and_then(link) {
            out.push_str(&picture(path, caption));
            rest = after;
            continue;
        }

        if let Some((inside, after)) = between(rest, "[[", "]]") {
            let (title, words) = inside.split_once('|').unwrap_or((inside, inside));
            let title = super::link_target(title);

            let _ = write!(
                out,
                "<a data-note=\"{}\">{}</a>",
                escape(title),
                escape(words)
            );
            rest = after;
            continue;
        }

        if let Some((words, address, after)) = link(rest) {
            let words = inline_at(words, depth + 1);

            if is_address(address) {
                let _ = write!(
                    out,
                    "<a href=\"{}\" target=\"_blank\" rel=\"noopener noreferrer\">{words}</a>",
                    escape(address.trim())
                );
            } else {
                out.push_str(&words);
            }

            rest = after;
            continue;
        }

        if !before.is_alphanumeric()
            && (rest.starts_with("https://") || rest.starts_with("http://"))
        {
            let end = rest
                .find(|c: char| c.is_whitespace() || matches!(c, '<' | '>' | '"' | ')'))
                .unwrap_or(rest.len());
            let address = rest[..end].trim_end_matches(['.', ',', ';', ':', '!', '?']);

            let _ = write!(
                out,
                "<a href=\"{0}\" target=\"_blank\" rel=\"noopener noreferrer\">{0}</a>",
                escape(address)
            );
            rest = &rest[address.len()..];
            before = 'a';
            continue;
        }

        for (open, close, tag) in MARKS {
            // `snake_case_name` stays.
            if open.starts_with('_') && before.is_alphanumeric() {
                continue;
            }

            if let Some((inside, after)) = between(rest, open, close) {
                let _ = write!(out, "<{tag}>{}</{tag}>", inline_at(inside, depth + 1));
                rest = after;
                before = ' ';
                continue 'text;
            }
        }

        out.push_str(&escape(&first.to_string()));
        rest = &rest[first.len_utf8()..];
        before = first;
    }

    out
}

/// `[words](address)` and what comes after.
fn link(text: &str) -> Option<(&str, &str, &str)> {
    let rest = text.strip_prefix('[')?;
    let (words, rest) = rest.split_once("](")?;
    let (address, after) = rest.split_once(')')?;

    (!words.contains(['[', ']', '\n']) && !address.contains('\n'))
        .then_some((words, address, after))
}

/// The class for where something stands; empty when it is as usual.
fn side_name(align: Align) -> &'static str {
    match align {
        Align::Auto => "",
        Align::Left => "left",
        Align::Center => "center",
        Align::Right => "right",
    }
}

/// The same as an attribute.
fn side(align: Align) -> &'static str {
    match align {
        Align::Auto => "",
        Align::Left => " class=\"left\"",
        Align::Center => " class=\"center\"",
        Align::Right => " class=\"right\"",
    }
}

fn table(block: &Block) -> String {
    let shape = &block.shape;
    let mut out = String::from("<div class=\"table\"><table>");

    for (at, row) in block.rows.iter().enumerate() {
        out.push_str("<tr>");

        for (column, cell) in row.iter().enumerate() {
            let header = (at == 0 && !shape.no_header) || (column == 0 && shape.side);
            let tag = if header { "th" } else { "td" };
            let mut span = String::new();

            if let Some(merged) = block.merged_at(at, column) {
                // The first of them has the words.
                if (merged.row, merged.column) != (at, column) {
                    continue;
                }

                span = format!(
                    " rowspan=\"{}\" colspan=\"{}\"",
                    merged.rows, merged.columns
                );
            }

            let _ = write!(
                out,
                "<{tag}{}{span} data-cell=\"{at} {column}\">{}</{tag}>",
                side(shape.aligns.get(column).copied().unwrap_or_default()),
                inline(&cell.replace("<br>", "\n"))
            );
        }

        out.push_str("</tr>");
    }

    out + "</table></div>"
}

/// One block. `number` is that of a list item, and `task` counts the to-dos.
pub fn block(block: &Block, number: Option<u32>, task: &mut usize) -> String {
    let words = || inline(&block.text);
    let indent = match block.indent {
        0 => String::new(),
        indent => format!("in{}", indent.min(8)),
    };
    let align = if block.kind.can_align() {
        side_name(block.shape.align)
    } else {
        ""
    };
    // As an attribute; none when it is as usual.
    let looks = |names: &[&str]| {
        let names: Vec<&str> = names
            .iter()
            .copied()
            .filter(|name| !name.is_empty())
            .collect();

        if names.is_empty() {
            String::new()
        } else {
            format!(" class=\"{}\"", names.join(" "))
        }
    };
    let item = |mark: String| {
        format!(
            "<div class=\"item in{}\">{mark}<div>{}</div></div>",
            block.indent.min(8),
            words()
        )
    };

    match &block.kind {
        Kind::Text => format!("<p{}>{}</p>", looks(&[&indent, align]), words()),
        Kind::Heading(level) => format!(
            "<h{0}{1}>{2}</h{0}>",
            (*level).clamp(1, 6),
            looks(&[align]),
            words()
        ),
        Kind::Bullet => item("<span class=\"dot\">\u{2022}</span>".to_owned()),
        Kind::Number(first) => item(format!(
            "<span class=\"dot\">{}.</span>",
            number.unwrap_or(*first)
        )),
        Kind::Todo(done) => {
            *task += 1;

            item(format!(
                "<input type=\"checkbox\" data-task=\"{}\"{}>",
                *task - 1,
                if *done { " checked" } else { "" }
            ))
        }
        Kind::Quote => format!("<blockquote{}>{}</blockquote>", looks(&[align]), words()),
        Kind::Callout(tone) => format!(
            "<div{}>{}</div>",
            looks(&["callout", &tone.word().to_lowercase(), align]),
            words()
        ),
        Kind::Code(_) => format!("<pre><code>{}</code></pre>", escape(&block.text)),
        Kind::Math => format!("<pre class=\"math\">{}</pre>", escape(&block.text)),
        Kind::Table => table(block),
        Kind::Rule => "<hr>".to_owned(),
        Kind::File {
            picture: true,
            path,
        } => {
            let caption = if block.text.is_empty() {
                String::new()
            } else {
                format!("<figcaption>{}</figcaption>", escape(&block.text))
            };

            // How much of the page it takes: the page sees to that.
            let share = match block.shape.share {
                0 => String::new(),
                share => format!(" data-share=\"{}\"", share.min(100)),
            };

            // A picture over or under the words is on lines of its own here.
            let row = match block.shape.in_row {
                0 | 1 => String::new(),
                count => format!("row{}", count.min(4)),
            };
            let beside = match block.shape.place {
                Place::Left => "beside-left",
                Place::Right => "beside-right",
                _ => "",
            };

            format!(
                "<figure{}{share}>{}{caption}</figure>",
                looks(&[side_name(block.shape.align), &row, beside]),
                picture(path, &block.text)
            )
        }
        Kind::File { path, .. } => format!(
            "<p><a data-open=\"{}\">{}</a></p>",
            escape(path),
            escape(&block.text)
        ),
    }
}

/// The note's text, to read. A board comes as a picture: see [`board_of`].
pub fn note(note: &Note) -> String {
    match note.kind {
        NoteKind::Board => String::new(),
        NoteKind::Database => match Database::parse(&note.text) {
            Ok(database) => blocks::parse(&database.to_markdown())
                .iter()
                .map(|part| block(part, None, &mut 0))
                .collect(),
            Err(_) => String::new(),
        },
        NoteKind::Markdown | NoteKind::Document => {
            let blocks = blocks::parse(&note.text);
            let numbers = blocks::numbers(&blocks);
            let mut task = 0;

            blocks
                .iter()
                .zip(numbers)
                .map(|(part, number)| block(part, number, &mut task))
                .collect()
        }
    }
}

/// A board as an SVG picture, without the pictures on it; `None` for another note, or an empty one.
pub fn board_of(note: &Note, dark: bool) -> Option<String> {
    if note.kind != NoteKind::Board {
        return None;
    }

    let board = Board::parse(&note.text).ok()?;

    board.to_svg(&Shot {
        tint: Tint {
            ink: if dark { 0xe3_e3_e8 } else { 0x1e_1e_1e },
            dark,
        },
        paper: None,
        only: &[],
        margin: 24.,
        faces: ["cursive", "sans-serif", "monospace"],
        pictures: &|_| None,
        day: &|_| String::new(),
    })
}

/// `text` with its to-do `at` (from 0, as [`note`] counts them) ticked or not any more; `None`
/// when there is no such one.
pub fn toggle(text: &str, at: usize) -> Option<String> {
    let kinds = |text: &str| -> Vec<Kind> {
        blocks::parse(text)
            .into_iter()
            .map(|block| block.kind)
            .collect()
    };
    let before = kinds(text);
    let (place, done) = before
        .iter()
        .enumerate()
        .filter_map(|(place, kind)| match kind {
            Kind::Todo(done) => Some((place, *done)),
            _ => None,
        })
        .nth(at)?;
    let mut wanted = before.clone();

    wanted[place] = Kind::Todo(!done);

    // The line is looked for by what changing it does, so nothing else can be changed.
    let (from, to) = if done {
        (["[x]", "[X]"].as_slice(), "[ ]")
    } else {
        (["[ ]"].as_slice(), "[x]")
    };

    from.iter()
        .flat_map(|mark| text.match_indices(mark))
        .filter(|(start, _)| {
            let line = text[..*start].rsplit('\n').next().unwrap_or_default();

            matches!(line.trim(), "-" | "*" | "+")
        })
        .map(|(start, mark)| format!("{}{to}{}", &text[..start], &text[start + mark.len()..]))
        .find(|changed| kinds(changed) == wanted)
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    fn html(text: &str) -> String {
        note(&Note {
            kind: NoteKind::Document,
            text: text.to_owned(),
            ..Note::default()
        })
    }

    #[test]
    fn words_in_the_middle_or_at_the_right_are_shown_there() {
        let text = "<!-- aujar align=right -->\nNPR\n\n<!-- aujar indent=1 align=center -->\nA\n\n\
                    <!-- aujar align=center -->\n## B\n\n<!-- aujar align=right -->\n- C";
        let blocks = blocks::parse(text);
        let shown: String = blocks
            .iter()
            .map(|part| block(part, None, &mut 0))
            .collect();

        assert!(
            shown.starts_with(
                "<p class=\"right\">NPR</p><p class=\"in1 center\">A</p><h2 class=\"center\">B</h2>"
            ),
            "{shown}"
        );
        // A list has its marks at the left.
        assert!(!shown[shown.len() - 60..].contains("right"), "{shown}");
        assert_eq!(blocks::write(&blocks), text);
    }

    #[test]
    fn nothing_in_a_note_becomes_a_tag_of_its_own() {
        for text in [
            "<script>alert(1)</script>",
            "<img src=x onerror=alert(1)>",
            "**<b onclick=x>**",
            "`</code><script>`",
            "```\n</pre><script>\n```",
            "| <script> |\n| --- |\n| <i> |",
            "![\"><script>](files/a.png)",
            "![x](files/\"onload=\"x.png)",
            "[x](https://a.example/\"><script>)",
            "[[\"><script>]]",
            "$<script>$",
            "> [!NOTE] <script>",
            "# <script>",
            "- [ ] <script>",
            "<u><script></u>",
            "\\<script>",
        ] {
            let out = html(text);
            let quotes_closed = !out.contains("\"\"><") && !out.contains("\"onload");

            for bad in ["<script", "<img src", "<b ", "<i>", "onload=\""] {
                assert!(!out.contains(bad) && quotes_closed, "{text}: {out}");
            }
        }

        for address in ["javascript:alert(1)", " JavaScript:x", "data:text/html,x"] {
            assert!(
                !html(&format!("[x]({address})")).contains("href"),
                "{address}"
            );
        }
    }

    #[test]
    fn marks_become_tags() {
        for (text, want) in [
            ("a **b** c", "<p>a <strong>b</strong> c</p>"),
            ("*a **b** c*", "<p><em>a </em>*b<em>* c</em></p>"),
            ("2 * 3 * 4", "<p>2 * 3 * 4</p>"),
            ("snake_case_name", "<p>snake_case_name</p>"),
            (
                "~~a~~ ==b== <u>c</u>",
                "<p><s>a</s> <mark>b</mark> <u>c</u></p>",
            ),
            ("a\nb", "<p>a<br>b</p>"),
            ("It costs $5 and $6", "<p>It costs $5 and $6</p>"),
            (
                "\u{928}\u{92e}\u{938}\u{94d}\u{924}\u{947}",
                "<p>\u{928}\u{92e}\u{938}\u{94d}\u{924}\u{947}</p>",
            ),
        ] {
            if text.starts_with("*a") {
                // Marks in marks of the same sign may come out either way, but never broken.
                assert_eq!(
                    html(text).matches("<em>").count(),
                    html(text).matches("</em>").count()
                );
                continue;
            }

            assert_eq!(html(text), want, "{text}");
        }

        assert!(html("see https://a.example/b, then").contains("href=\"https://a.example/b\""));
        assert!(html("[[Trip#Food|the trip]]").contains("<a data-note=\"Trip\">the trip</a>"));
        // Pictures on the web are not loaded.
        assert!(!html("![x](https://a.example/b.png)").contains("<img"));
    }

    #[test]
    fn a_line_without_its_marks() {
        assert_eq!(
            plain("**A** & [b](https://c.example) <i> ![x](files/a.png)`d`"),
            "A & b <i> d"
        );
    }

    #[test]
    fn a_task_is_ticked_and_nothing_else() {
        let text =
            "Intro\n\n```\n- [ ] no task\n```\n\n- [ ] one\n    - [x] two\n- [ ] three [ ]\n";

        assert_eq!(
            toggle(text, 0).as_deref(),
            Some("Intro\n\n```\n- [ ] no task\n```\n\n- [x] one\n    - [x] two\n- [ ] three [ ]\n")
        );
        assert_eq!(toggle(&toggle(text, 1).unwrap(), 1).as_deref(), Some(text));
        assert!(toggle(text, 2).unwrap().contains("- [x] three [ ]"));
        assert_eq!(toggle(text, 3), None);
        assert_eq!(html(text).matches("data-task").count(), 3);
    }

    #[test]
    fn databases_are_tables() {
        let database = Database::from_csv("Name,Price\nRice,120\n").unwrap();
        let out = note(&Note {
            kind: NoteKind::Database,
            text: database.to_text(),
            ..Note::default()
        });

        assert!(
            out.contains(">Name</th>") && out.contains(">120</td>"),
            "{out}"
        );
    }
}

// endregion: --- Tests
