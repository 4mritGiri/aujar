//! E-books (`.epub`): read as chapters of safe HTML or as blocks of a note ([`pages`]), and made
//! of notes.
//!
//! Books come from anywhere. Of a chapter only the tags written down here come out, everything
//! else is escaped, and nothing in it is loaded from the web.

mod pages;

pub use pages::Part;

use super::{
    html::escape,
    packed::{self, Token, attribute, plain, tokens},
};
use std::{collections::HashMap, fmt::Write as _};

/// Letters of a chapter at most.
const MAX_TEXT: usize = 16 * 1024 * 1024;

/// The address of a link to another place in the book: `book:<chapter>#<place>`.
pub const INSIDE: &str = "book:";

pub struct Book {
    file: Vec<u8>,
    pub title: String,
    pub author: String,
    pub chapters: Vec<Chapter>,
}

pub struct Chapter {
    path: String,
    pub title: String,
}

impl Book {
    pub fn open(file: Vec<u8>) -> Result<Self, String> {
        let missing = || "it is no e-book".to_owned();
        let container = packed::text(&file, "META-INF/container.xml")?.ok_or_else(missing)?;
        let list = tokens(&container)
            .find_map(|token| match token {
                Token::Open("rootfile", about) => attribute(about, "full-path"),
                _ => None,
            })
            .ok_or_else(missing)?;
        let opf = packed::text(&file, &list)?.ok_or_else(missing)?;
        let mut files = HashMap::new();
        let mut order = Vec::new();
        let mut contents = None;
        let (mut title, mut author) = (String::new(), String::new());
        let mut inside = "";

        for token in tokens(&opf) {
            match token {
                Token::Open("item", about) => {
                    let (Some(id), Some(path)) = (attribute(about, "id"), attribute(about, "href"))
                    else {
                        continue;
                    };
                    let path = beside(&list, &path).0;
                    let is_nav = attribute(about, "properties")
                        .is_some_and(|all| all.split_whitespace().any(|one| one == "nav"));
                    let is_ncx = attribute(about, "media-type")
                        .is_some_and(|kind| kind == "application/x-dtbncx+xml");

                    // The older list only when there is no newer one.
                    if is_nav || is_ncx && contents.is_none() {
                        contents = Some(path.clone());
                    }

                    files.insert(id, path);
                }
                Token::Open("itemref", about) => order.extend(attribute(about, "idref")),
                Token::Open(name @ ("title" | "creator"), _) => inside = name,
                Token::Close("title" | "creator") => inside = "",
                Token::Text(text) if inside == "title" && title.is_empty() => {
                    title = one_line(text)
                }
                Token::Text(text) if inside == "creator" && author.is_empty() => {
                    author = one_line(text);
                }
                _ => {}
            }
        }

        let titles = contents
            .and_then(|path| Some((packed::text(&file, &path).ok()??, path)))
            .map(|(text, path)| read_titles(&text, &path))
            .unwrap_or_default();
        let chapters: Vec<Chapter> = order
            .iter()
            .filter_map(|id| files.get(id))
            .map(|path| Chapter {
                title: titles.get(path).cloned().unwrap_or_default(),
                path: path.clone(),
            })
            .collect();

        if chapters.is_empty() {
            return Err(missing());
        }

        Ok(Self {
            file,
            title,
            author,
            chapters,
        })
    }

    /// The chapter `at` as HTML. Links inside the book have `data-chapter` and maybe `data-place`,
    /// pictures `data-in-book`.
    pub fn chapter(&self, at: usize) -> Result<String, String> {
        let chapter = self.chapters.get(at).ok_or("there is no such chapter")?;
        let text = packed::text(&self.file, &chapter.path)?.ok_or("the chapter is missing")?;

        if text.len() > MAX_TEXT {
            return Err("the chapter is too large".to_owned());
        }

        Ok(cleaned(
            &text,
            |path| {
                Some(format!(
                    "data-in-book=\"{}\"",
                    escape(&beside(&chapter.path, path).0)
                ))
            },
            |link| {
                if is_web(link) {
                    return Some(format!("href=\"{}\"", escape(link)));
                }

                let (path, place) = beside(&chapter.path, link);
                let to = self.chapters.iter().position(|other| other.path == path)?;

                Some(format!(
                    "href=\"#\" data-chapter=\"{to}\" data-place=\"{}\"",
                    escape(&place)
                ))
            },
            false,
        ))
    }

    pub fn picture(&self, path: &str) -> Option<Vec<u8>> {
        packed::bytes(&self.file, path).ok()?
    }
}

fn one_line(text: &str) -> String {
    plain(text).split_whitespace().collect::<Vec<_>>().join(" ")
}

fn is_web(link: &str) -> bool {
    let lower = link.trim().to_ascii_lowercase();

    ["https://", "http://", "mailto:"]
        .iter()
        .any(|start| lower.starts_with(start))
}

/// The path of `link` as seen from the file `from`, and the place in it after `#`.
fn beside(from: &str, link: &str) -> (String, String) {
    let (path, place) = link.split_once('#').unwrap_or((link, ""));

    if path.is_empty() {
        return (from.to_owned(), place.to_owned());
    }

    let mut parts: Vec<&str> = if path.starts_with('/') {
        Vec::new()
    } else {
        from.rsplit_once('/')
            .map(|(folder, _)| folder.split('/').collect())
            .unwrap_or_default()
    };
    let path = unquoted(path);

    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            part => parts.push(part),
        }
    }

    (parts.join("/"), place.to_owned())
}

/// `a%20b` as `a b`.
fn unquoted(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;

    while let Some(byte) = bytes.get(at) {
        let code = (*byte == b'%')
            .then(|| std::str::from_utf8(bytes.get(at + 1..at + 3)?).ok())
            .flatten()
            .and_then(|hex| u8::from_str_radix(hex, 16).ok());

        out.push(code.unwrap_or(*byte));
        at += if code.is_some() { 3 } else { 1 };
    }

    String::from_utf8_lossy(&out).into_owned()
}

/// What the files are called in the book's list of chapters: the first name of each.
fn read_titles(xml: &str, path: &str) -> HashMap<String, String> {
    let mut out = HashMap::new();
    let mut words = String::new();
    let mut to: Option<String> = None;
    let mut takes = false;

    for token in tokens(xml) {
        match token {
            Token::Open("a", about) => {
                to = attribute(about, "href");
                words.clear();
                takes = true;
            }
            Token::Open("text", _) => {
                words.clear();
                takes = true;
            }
            Token::Text(text) if takes => words.push_str(text),
            Token::Close("text") => takes = false,
            // Here the name comes before the file.
            Token::Open("content", about) => {
                if let Some(link) = attribute(about, "src") {
                    out.entry(beside(path, &link).0)
                        .or_insert_with(|| one_line(&words));
                }
            }
            Token::Close("a") => {
                takes = false;

                if let Some(link) = to.take() {
                    out.entry(beside(path, &link).0)
                        .or_insert_with(|| one_line(&words));
                }
            }
            _ => {}
        }
    }

    out
}

/// Tags that come out as they are, without what is written in them.
const KEPT: [&str; 38] = [
    "p",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "ul",
    "ol",
    "li",
    "dl",
    "dt",
    "dd",
    "blockquote",
    "em",
    "i",
    "strong",
    "b",
    "u",
    "s",
    "del",
    "mark",
    "sub",
    "sup",
    "small",
    "code",
    "pre",
    "table",
    "thead",
    "tbody",
    "tr",
    "td",
    "th",
    "caption",
    "figure",
    "figcaption",
    "div",
    "a",
];
/// Tags that go with all that is in them.
const DROPPED: [&str; 7] = [
    "head", "script", "style", "title", "template", "iframe", "object",
];

/// `html` with nothing in it but [`KEPT`] tags, each closed again. `picture` and `link` say what
/// the tag of a picture and of a link has; without that it is left out. With `strict` it is XML.
fn cleaned(
    html: &str,
    picture: impl Fn(&str) -> Option<String>,
    link: impl Fn(&str) -> Option<String>,
    strict: bool,
) -> String {
    let mut out = String::with_capacity(html.len());
    let mut open: Vec<&str> = Vec::new();
    let mut dropped: Option<(&str, u32)> = None;
    let end = if strict { "/>" } else { ">" };

    for token in tokens(html) {
        if let Some((name, deep)) = &mut dropped {
            match token {
                Token::Open(other, _) if other == *name => *deep += 1,
                Token::Close(other) if other == *name => *deep -= 1,
                _ => {}
            }

            if *deep == 0 {
                dropped = None;
            }

            continue;
        }

        match token {
            Token::Text(text) => out.push_str(&escape(&plain(text))),
            Token::Open(name, about) => {
                let lower = name.to_ascii_lowercase();

                if DROPPED.contains(&lower.as_str()) {
                    dropped = Some((name, 1));
                } else if let Some(name) = KEPT.iter().find(|kept| **kept == lower) {
                    out.push('<');
                    out.push_str(name);

                    if let Some(id) = attribute(about, "id") {
                        let _ = write!(out, " data-id=\"{}\"", escape(&id));
                    }

                    if *name == "a" {
                        if let Some(set) = attribute(about, "href").and_then(|to| link(&to)) {
                            let _ = write!(out, " {set}");
                        }
                    }

                    out.push('>');
                    open.push(name);
                } else if lower == "br" || lower == "hr" {
                    let _ = write!(out, "<{lower}{end}");
                } else if lower == "img" || lower == "image" {
                    let path = attribute(about, "src").or_else(|| attribute(about, "href"));

                    if let Some(set) = path.and_then(|path| picture(&path)) {
                        let words = attribute(about, "alt").unwrap_or_default();
                        let _ = write!(out, "<img {set} alt=\"{}\"{end}", escape(&words));
                    }
                }
            }
            Token::Close(name) => {
                let lower = name.to_ascii_lowercase();

                // What was left open in it is closed too.
                if let Some(at) = open.iter().rposition(|known| *known == lower) {
                    for name in open.drain(at..).rev() {
                        let _ = write!(out, "</{name}>");
                    }
                }
            }
        }
    }

    for name in open.iter().rev() {
        let _ = write!(out, "</{name}>");
    }

    out
}

// region:    --- Making one

/// The files of an e-book with one chapter for each `(title, HTML)`, to be packed in this order
/// and without compression. The pictures in it are named `files/...`, as in notes; `pictures` are
/// those that are there. `id` is one no other book has.
pub fn files_of(
    title: &str,
    id: &str,
    chapters: &[(String, String)],
    pictures: Vec<(String, Vec<u8>)>,
) -> Vec<(String, Vec<u8>)> {
    let head = "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n";
    let xhtml = |title: &str, body: &str| {
        format!(
            "{head}<html xmlns=\"http://www.w3.org/1999/xhtml\" \
             xmlns:epub=\"http://www.idpf.org/2007/ops\"><head><title>{}</title></head>\
             <body>{body}</body></html>\n",
            escape(title)
        )
    };
    let (mut items, mut order, mut names) = (String::new(), String::new(), String::new());
    let mut parts = Vec::new();

    for (at, (name, html)) in chapters.iter().enumerate() {
        let has = |path: &str| pictures.iter().any(|(known, _)| known == path);
        let body = cleaned(
            // Notes name their pictures apart, so that no page loads them by itself.
            &html.replace("<img data-file=", "<img src="),
            |path| has(path).then(|| format!("src=\"{}\"", escape(path))),
            |link| is_web(link).then(|| format!("href=\"{}\"", escape(link))),
            true,
        )
        .replace(" data-id=", " id=");
        let heading = format!("<h1>{}</h1>", escape(name));

        let _ = write!(
            items,
            "<item id=\"c{at}\" href=\"c{at}.xhtml\" media-type=\"application/xhtml+xml\"/>"
        );
        let _ = write!(order, "<itemref idref=\"c{at}\"/>");
        let _ = write!(
            names,
            "<li><a href=\"c{at}.xhtml\">{}</a></li>",
            escape(name)
        );
        parts.push((format!("c{at}.xhtml"), xhtml(name, &(heading + &body))));
    }

    for (at, (path, _)) in pictures.iter().enumerate() {
        let kind = match path.rsplit('.').next().unwrap_or_default() {
            "png" => "png",
            "gif" => "gif",
            "webp" => "webp",
            "svg" => "svg+xml",
            _ => "jpeg",
        };
        let _ = write!(
            items,
            "<item id=\"p{at}\" href=\"{}\" media-type=\"image/{kind}\"/>",
            escape(path)
        );
    }

    let opf = format!(
        "{head}<package xmlns=\"http://www.idpf.org/2007/opf\" version=\"3.0\" \
         unique-identifier=\"id\"><metadata xmlns:dc=\"http://purl.org/dc/elements/1.1/\">\
         <dc:identifier id=\"id\">{}</dc:identifier><dc:title>{}</dc:title>\
         <dc:language>und</dc:language>\
         <meta property=\"dcterms:modified\">2000-01-01T00:00:00Z</meta></metadata><manifest>\
         <item id=\"nav\" href=\"nav.xhtml\" media-type=\"application/xhtml+xml\" \
         properties=\"nav\"/>{items}</manifest><spine>{order}</spine></package>\n",
        escape(id),
        escape(title)
    );
    let nav = xhtml(
        title,
        &format!("<nav epub:type=\"toc\"><ol>{names}</ol></nav>"),
    );
    let container = format!(
        "{head}<container version=\"1.0\" \
         xmlns=\"urn:oasis:names:tc:opendocument:xmlns:container\"><rootfiles><rootfile \
         full-path=\"book.opf\" media-type=\"application/oebps-package+xml\"/></rootfiles>\
         </container>\n"
    );
    let mut files = vec![
        // Readers look for this one first.
        ("mimetype".to_owned(), b"application/epub+zip".to_vec()),
        ("META-INF/container.xml".to_owned(), container.into_bytes()),
        ("book.opf".to_owned(), opf.into_bytes()),
        ("nav.xhtml".to_owned(), nav.into_bytes()),
    ];

    files.extend(
        parts
            .into_iter()
            .map(|(path, text)| (path, text.into_bytes())),
    );
    files.extend(pictures);
    files
}

// endregion: --- Making one

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    fn clean(html: &str) -> String {
        cleaned(
            html,
            |path| Some(format!("data-in-book=\"{}\"", escape(path))),
            |link| is_web(link).then(|| format!("href=\"{}\"", escape(link))),
            false,
        )
    }

    #[test]
    fn only_known_tags_come_out() {
        assert_eq!(
            clean(
                "<head><title>x</title></head><body onload='a()'><p class='c' onclick=\"b()\">One &amp; <i>two</i>"
            ),
            "<p>One &amp; <i>two</i></p>"
        );
        assert_eq!(
            clean("<script>if (a &lt; b) alert(1)</script>after"),
            "after"
        );
        assert_eq!(clean("a<style>p{}</style>b"), "ab");
        assert_eq!(clean("&lt;script&gt;"), "&lt;script&gt;");
        assert_eq!(clean("<a href='javascript:alert(1)'>x</a>"), "<a>x</a>");
        assert_eq!(
            clean("<img src='a\" onerror=\"b.png' onerror='x()'/>"),
            "<img data-in-book=\"a&quot; onerror=&quot;b.png\" alt=\"\">"
        );
        assert_eq!(
            clean("<svg><image xlink:href='c.jpg'/></svg>"),
            "<img data-in-book=\"c.jpg\" alt=\"\">"
        );
    }

    #[test]
    fn tags_are_closed() {
        assert_eq!(clean("<p><b>a</p>b</i>"), "<p><b>a</b></p>b");
        assert_eq!(clean("<ul><li>a<li>b"), "<ul><li>a<li>b</li></li></ul>");
        assert_eq!(clean("<p>a<br/>b"), "<p>a<br>b</p>");
    }

    #[test]
    fn links_lead_beside_the_file() {
        let to = |from, link| beside(from, link).0;

        assert_eq!(to("text/one.xhtml", "../pic/a%20b.png"), "pic/a b.png");
        assert_eq!(to("one.xhtml", "../../../etc"), "etc");
        assert_eq!(to("text/one.xhtml", "/two.xhtml"), "two.xhtml");
        assert_eq!(
            beside("text/one.xhtml", "#here"),
            ("text/one.xhtml".to_owned(), "here".to_owned())
        );
        assert_eq!(unquoted("100%"), "100%");
    }

    #[test]
    fn chapters_have_their_names() {
        let old = read_titles(
            "<navPoint><navLabel><text>First &amp; best</text></navLabel><content src='a.html#x'/></navPoint>",
            "toc.ncx",
        );
        let new = read_titles(
            "<nav><a href='../b.xhtml'><span>Two</span></a><a href='../b.xhtml#later'>Later</a></nav>",
            "nav/nav.xhtml",
        );

        assert_eq!(old["a.html"], "First & best");
        assert_eq!(new["b.xhtml"], "Two");
    }

    #[test]
    fn what_is_made_is_xml() {
        let files = files_of(
            "A & B",
            "x",
            &[(
                "One".to_owned(),
                "<p>a<br>b <img data-file=\"files/a.png\" alt=\"\"><img data-file=\"files/gone.png\" alt=\"\"></p><input type=\"checkbox\">".to_owned(),
            )],
            vec![("files/a.png".to_owned(), vec![1])],
        );
        let text = |name: &str| {
            let (_, bytes) = files.iter().find(|(known, _)| known == name).unwrap();

            String::from_utf8(bytes.clone()).unwrap()
        };

        assert_eq!(files[0].0, "mimetype");
        assert!(
            text("c0.xhtml")
                .contains("<h1>One</h1><p>a<br/>b <img src=\"files/a.png\" alt=\"\"/></p></body>")
        );
        assert!(text("book.opf").contains("<dc:title>A &amp; B</dc:title>"));
        assert!(text("book.opf").contains("media-type=\"image/png\""));
        assert!(text("nav.xhtml").contains("<a href=\"c0.xhtml\">One</a>"));
    }

    #[test]
    fn what_is_no_book_is_said() {
        assert!(Book::open(b"hello".to_vec()).is_err());
        assert!(Book::open(Vec::new()).is_err());
    }
}

// endregion: --- Tests
