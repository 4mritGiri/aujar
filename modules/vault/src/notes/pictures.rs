//! Pictures inside pasted text. A page shows a picture as a block of its own, so one that stands
//! in a sentence, in a link or in an HTML tag is taken out and put under its words.

use super::{
    blocks::{Block, Kind},
    layout, shape,
};

/// A picture found in a text.
#[derive(Debug, Default, PartialEq, Eq)]
struct Found {
    words: String,
    path: String,
    link: String,
}

/// `blocks`, with every picture in their texts as a block. Code and tables stay as they are.
pub fn spread(blocks: Vec<Block>) -> Vec<Block> {
    let mut all: Vec<Block> = Vec::with_capacity(blocks.len());
    // Where the last run of pictures that came as links begins.
    let mut run: Option<usize> = None;

    for mut block in blocks {
        let text = match &block.kind {
            // Its title is not part of the address.
            Kind::File {
                picture: true,
                path,
            } if path.contains(' ') && !path.starts_with("files/") => {
                format!("![{}]({path})", block.text)
            }
            kind if kind.has_text() && !kind.keeps_lines() => block.text.clone(),
            _ => {
                gather(&mut all, run.take());
                all.push(block);
                continue;
            }
        };
        let links = shown_links(&text).filter(|_| block.kind == Kind::Text);

        if links.is_none() {
            gather(&mut all, run.take());
        } else if run.is_none() {
            run = Some(all.len());
        }

        let (words, bare, found) = match links {
            Some(found) => (String::new(), String::new(), found),
            None => scan(&text),
        };

        if found.is_empty() {
            all.push(block);
            continue;
        }

        if !is_blank(&bare) {
            block.text = words;
            all.push(block);
        }

        all.extend(found.into_iter().map(|found| {
            let mut picture = Block::new(
                Kind::File {
                    picture: true,
                    path: found.path,
                },
                found.words,
            );

            if shape::is_address(&found.link) {
                picture.shape.link = found.link;
            }

            picture
        }));
    }

    gather(&mut all, run);
    all
}

/// Put the pictures from `run` on in a grid: they were together where they were copied.
fn gather(all: &mut [Block], run: Option<usize>) {
    if let Some(run) = run {
        layout::gather(&mut all[run..]);
    }
}

/// The text with the words of each picture in its place, the same without them, and the pictures.
fn scan(text: &str) -> (String, String, Vec<Found>) {
    let (mut words, mut bare, mut all) = (String::new(), String::new(), Vec::new());
    let mut rest = text;

    while let Some(letter) = rest.chars().next() {
        let hit = match letter {
            '[' => linked(rest),
            '!' => marked(rest),
            '<' => tag(rest),
            _ => None,
        };

        if let Some((found, after)) = hit {
            words.push_str(&found.words);
            all.push(found);
            rest = after;
            continue;
        }

        // What is in code, or has a `\` before it, is meant as it is.
        let long = match letter {
            '`' => rest[1..].find('`').map_or(1, |end| end + 2),
            '\\' => 1 + rest[1..].chars().next().map_or(0, char::len_utf8),
            _ => letter.len_utf8(),
        };

        words.push_str(&rest[..long]);
        bare.push_str(&rest[..long]);
        rest = &rest[long..];
    }

    (words, bare, all)
}

/// `![words](address "title")` at the start of `text`, and what is after it.
fn marked(text: &str) -> Option<(Found, &str)> {
    let inner = text.strip_prefix("![")?;
    let mut deep = 0;
    let end = inner.char_indices().find_map(|(at, letter)| {
        match letter {
            '[' => deep += 1,
            ']' if deep == 0 => return Some(at),
            ']' => deep -= 1,
            _ => {}
        }

        None
    })?;
    let (path, after) = address(&inner[end + 1..])?;

    Some((
        Found {
            words: inner[..end].replace('\n', " "),
            path,
            link: String::new(),
        },
        after,
    ))
}

/// The pictures a text of nothing but links to pictures is meant to show: ChatGPT copies the
/// pictures of its answers as `[words](address)`.
fn shown_links(text: &str) -> Option<Vec<Found>> {
    let mut rest = text.trim();
    let mut all = Vec::new();

    while !rest.is_empty() {
        // The same as a picture but for its `!`.
        let whole = format!("!{rest}");
        let (found, after) = marked(&whole)?;

        if !leads_to_picture(&found.path) {
            return None;
        }

        rest = rest[rest.len() - after.len()..].trim_start();
        all.push(found);
    }

    (!all.is_empty()).then_some(all)
}

/// Whether `address` is that of a picture itself, as far as can be told without asking there.
fn leads_to_picture(address: &str) -> bool {
    let Some(place) = address
        .strip_prefix("https://")
        .or_else(|| address.strip_prefix("http://"))
    else {
        return false;
    };
    let place = place.split(['?', '#']).next().unwrap_or_default();

    // These have no ending.
    if place.starts_with("images.openai.com/") || place == "www.google.com/s2/favicons" {
        return true;
    }

    // Wikipedia's `/wiki/File:Lake.jpg` is a page about it.
    let ending = place
        .split_once('/')
        .filter(|(_, path)| !path.starts_with("wiki/"))
        .and_then(|(_, path)| path.rsplit_once('.'))
        .map(|(_, ending)| ending.to_lowercase());

    ending.is_some_and(|ending| {
        ["png", "jpg", "jpeg", "gif", "webp", "svg", "bmp", "avif"].contains(&ending.as_str())
    })
}

/// An address without the `\` that Markdown allows before its signs.
fn plain(address: &str) -> String {
    let mut letters = address.chars().peekable();
    let mut plain = String::with_capacity(address.len());

    while let Some(letter) = letters.next() {
        if letter != '\\' || !letters.peek().is_some_and(char::is_ascii_punctuation) {
            plain.push(letter);
        }
    }

    plain
}

/// `[![words](address)](link)`.
fn linked(text: &str) -> Option<(Found, &str)> {
    let (mut found, after) = marked(text.strip_prefix('[')?)?;
    let (link, after) = address(after.strip_prefix(']')?)?;

    found.link = link;
    Some((found, after))
}

/// `(address "title")`: the address may have pairs of `()` in it.
fn address(text: &str) -> Option<(String, &str)> {
    let inner = text.strip_prefix('(')?.trim_start();
    let (path, rest) = if let Some(inner) = inner.strip_prefix('<') {
        inner.split_once('>')?
    } else {
        let mut deep = 0;
        let end = inner.char_indices().find_map(|(at, letter)| {
            match letter {
                '(' => deep += 1,
                ')' if deep == 0 => return Some(at),
                ')' => deep -= 1,
                _ if letter.is_whitespace() => return Some(at),
                _ => {}
            }

            None
        })?;

        inner.split_at(end)
    };
    let rest = rest.trim_start();
    let after = match rest.chars().next()? {
        ')' => &rest[1..],
        mark @ ('"' | '\'') => {
            let (_, after) = rest[1..].split_once(mark)?;

            after.trim_start().strip_prefix(')')?
        }
        _ => return None,
    };

    (!path.is_empty()).then(|| (plain(path), after))
}

/// `<img src="address" alt="words">`.
fn tag(text: &str) -> Option<(Found, &str)> {
    let (inner, after) = text.strip_prefix('<')?.split_once('>')?;
    let name = inner.get(..3)?;

    if !name.eq_ignore_ascii_case("img") || !inner[3..].starts_with(char::is_whitespace) {
        return None;
    }

    let path = attribute(&inner[3..], "src")?;

    Some((
        Found {
            words: attribute(&inner[3..], "alt").unwrap_or_default(),
            path,
            link: String::new(),
        },
        after,
    ))
}

fn attribute(mut text: &str, name: &str) -> Option<String> {
    while let Some((key, rest)) = text.split_once('=') {
        let rest = rest.trim_start();
        let (value, after) = match rest.chars().next()? {
            mark @ ('"' | '\'') => rest[1..].split_once(mark)?,
            _ => rest.split_at(rest.find(char::is_whitespace).unwrap_or(rest.len())),
        };
        let key = key.split_whitespace().next_back().unwrap_or_default();

        if key.eq_ignore_ascii_case(name) {
            return (!value.is_empty()).then(|| value.replace("&amp;", "&"));
        }

        text = after;
    }

    None
}

/// Whether nothing to read is in `text`: only spaces, and the tags that stand around pictures.
fn is_blank(text: &str) -> bool {
    let mut rest = text.trim_start();

    while let Some((inner, after)) = rest.strip_prefix('<').and_then(|rest| rest.split_once('>')) {
        let name = inner
            .trim_matches('/')
            .split([' ', '\n', '/'])
            .next()
            .unwrap_or_default()
            .to_lowercase();

        if ![
            "a", "br", "center", "div", "figure", "p", "picture", "source",
        ]
        .contains(&name.as_str())
        {
            return false;
        }

        rest = after.trim_start();
    }

    rest.is_empty()
}

// region: --- Tests

#[cfg(test)]
mod tests {
    use super::{super::blocks, *};

    /// Pictures as `words|address|link`, everything else as its text.
    fn spread_text(text: &str) -> Vec<String> {
        spread(blocks::parse(text))
            .into_iter()
            .map(|block| match &block.kind {
                Kind::File { path, .. } => format!("{}|{path}|{}", block.text, block.shape.link),
                _ => block.text,
            })
            .collect()
    }

    #[test]
    fn a_picture_anywhere_in_a_text_is_a_block() {
        assert_eq!(
            spread_text(
                "# Notes\n\n![A](https://a.b/x.png)\n\nSee ![the lake](https://a.b/l.jpg) here"
            ),
            [
                "Notes",
                "A|https://a.b/x.png|",
                "See the lake here",
                "the lake|https://a.b/l.jpg|"
            ]
        );
        // Badges, a title, brackets in an address.
        assert_eq!(
            spread_text(
                "[![CI](https://a.b/ci.svg)](https://a.b/ci) ![B](https://a.b/b.png \"Title\")\n\n\
                 ![C](https://a.b/c_(1).png)\n\n![D](https://a.b/d.png 'Title')"
            ),
            [
                "CI|https://a.b/ci.svg|https://a.b/ci",
                "B|https://a.b/b.png|",
                "C|https://a.b/c_(1).png|",
                "D|https://a.b/d.png|"
            ]
        );
    }

    #[test]
    fn a_link_to_a_picture_that_stands_alone_shows_it() {
        // As ChatGPT copies its answers.
        assert_eq!(
            spread_text(
                "Core\n\n[Mind Palace | Dribbble](https://images.openai.com/static-rsc-4/jvC-I_8?purpose=inline)\n\n\
                 [image](https://www.google.com/s2/favicons?domain=https://www.samsung.com\\&sz=32)\n\n\
                 [A](https://a.b/a.JPG) [B](https://a.b/b.png?w=9)"
            ),
            [
                "Core",
                "Mind Palace | Dribbble|https://images.openai.com/static-rsc-4/jvC-I_8?purpose=inline|",
                "image|https://www.google.com/s2/favicons?domain=https://www.samsung.com&sz=32|",
                "A|https://a.b/a.JPG|",
                "B|https://a.b/b.png?w=9|"
            ]
        );

        // Several in a row are together again.
        let four = "[A](https://a.b/a.png)\n\n".repeat(4);
        let rows: Vec<u8> = spread(blocks::parse(&format!(
            "{four}Words\n\n[B](https://a.b/b.png)"
        )))
        .iter()
        .map(|block| block.shape.in_row)
        .collect();

        assert_eq!(rows, [2, 2, 2, 2, 0, 0]);

        for text in [
            "See [A](https://a.b/a.png) there",
            "[speaknotes.io](https://speaknotes.io/blog/notes?utm_source=chatgpt.com)",
            "[Lake](https://en.wikipedia.org/wiki/File:Lake.jpg)",
            "[A](https://a.b/a.png) [page](https://a.b)",
            "- [A](https://a.b/a.png)",
        ] {
            assert_eq!(spread_text(text), [text.trim_start_matches("- ")], "{text}");
        }
    }

    #[test]
    fn html_pictures_are_found() {
        assert_eq!(
            spread_text(
                "<p align=\"center\">\n  <img width=200 alt='Logo' src=\"https://a.b/l.png?a=1&amp;b=2\" />\n</p>"
            ),
            ["Logo|https://a.b/l.png?a=1&b=2|"]
        );
    }

    #[test]
    fn what_is_no_picture_stays() {
        for text in [
            "Write `![a](b.png)` for a picture",
            "\\![a](b.png)",
            "a ![ b ](",
            "![open](https://a.b",
            "1 < 2 <imgx src=a> नेपाली <",
            "[a link](https://a.b)",
        ] {
            assert_eq!(spread_text(text), [text], "{text}");
        }

        let code = "```\n![a](https://a.b/c.png)\n```";

        assert_eq!(spread_text(code), ["![a](https://a.b/c.png)"]);
    }
}

// endregion: --- Tests
