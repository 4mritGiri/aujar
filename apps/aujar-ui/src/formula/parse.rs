//! LaTeX, as far as formulas use it, read into a tree. Reading never fails: a command that is
//! not known shows as its name.

/// Deeper than any real formula; past it groups are left out.
const DEEPEST: u8 = 60;

/// What a symbol is to its neighbours, which decides the space between them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Class {
    Ord,
    Op,
    Bin,
    Rel,
    Open,
    Close,
    Punct,
    Inner,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Face {
    Main,
    Bold,
    /// Words in italics.
    Slanted,
    /// Letters as variables.
    Math,
    /// Blackboard letters and rarer signs.
    Ams,
    Script,
    Size1,
    Size2,
    Size3,
    Size4,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Over {
    Line,
    Brace,
    Arrow,
}

pub(super) type Row = Vec<Node>;

#[derive(Debug, Clone, PartialEq)]
pub(super) enum Node {
    Sign(char, Face, Class),
    /// A sign crossed out.
    Not(char),
    Words(String, Face),
    /// In em.
    Space(f32),
    Group(Row),
    Fraction {
        top: Row,
        under: Row,
        line: bool,
        /// `\dfrac` and `\tfrac` say which size.
        display: Option<bool>,
    },
    Root {
        index: Row,
        inner: Row,
    },
    Scripts {
        base: Row,
        under: Row,
        over: Row,
    },
    /// A big operator, or a named one.
    Big {
        sign: Option<char>,
        name: String,
        /// Its scripts go over and under it, `None` for only in a line of its own.
        limits: Option<bool>,
    },
    Fence {
        left: Option<char>,
        inner: Vec<Row>,
        /// Those of `\middle`, between the parts of `inner`.
        middle: Vec<char>,
        right: Option<char>,
    },
    /// `\big(` and the like: how many steps larger.
    Tall(char, u8, Class),
    Accent(char, Row),
    Beside {
        what: Over,
        over: bool,
        inner: Row,
    },
    /// Words over a long arrow.
    Arrow {
        sign: char,
        over: Row,
        under: Row,
    },
    /// One thing over another, both centered: `\overset`, `\underset`.
    Stack {
        base: Row,
        over: Row,
        under: Row,
    },
    Boxed(Row),
    Grid {
        rows: Vec<Vec<Row>>,
        columns: Columns,
        small: bool,
    },
    /// As large as in a line of its own, or not.
    Style(bool, Row),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Columns {
    /// `l`, `c`, `r` for each; the last goes on.
    Set(String),
    /// Right and left in turns, without room between the two.
    Pairs,
}

/// Greek and other signs that are letters.
const LETTERS: [(&str, char); 46] = [
    ("alpha", '\u{3b1}'),
    ("beta", '\u{3b2}'),
    ("gamma", '\u{3b3}'),
    ("delta", '\u{3b4}'),
    ("epsilon", '\u{3f5}'),
    ("varepsilon", '\u{3b5}'),
    ("zeta", '\u{3b6}'),
    ("eta", '\u{3b7}'),
    ("theta", '\u{3b8}'),
    ("vartheta", '\u{3d1}'),
    ("iota", '\u{3b9}'),
    ("kappa", '\u{3ba}'),
    ("lambda", '\u{3bb}'),
    ("mu", '\u{3bc}'),
    ("nu", '\u{3bd}'),
    ("xi", '\u{3be}'),
    ("omicron", '\u{3bf}'),
    ("pi", '\u{3c0}'),
    ("varpi", '\u{3d6}'),
    ("rho", '\u{3c1}'),
    ("varrho", '\u{3f1}'),
    ("sigma", '\u{3c3}'),
    ("varsigma", '\u{3c2}'),
    ("tau", '\u{3c4}'),
    ("upsilon", '\u{3c5}'),
    ("phi", '\u{3d5}'),
    ("varphi", '\u{3c6}'),
    ("chi", '\u{3c7}'),
    ("psi", '\u{3c8}'),
    ("omega", '\u{3c9}'),
    ("Gamma", '\u{393}'),
    ("Delta", '\u{394}'),
    ("Theta", '\u{398}'),
    ("Lambda", '\u{39b}'),
    ("Xi", '\u{39e}'),
    ("Pi", '\u{3a0}'),
    ("Sigma", '\u{3a3}'),
    ("Upsilon", '\u{3a5}'),
    ("Phi", '\u{3a6}'),
    ("Psi", '\u{3a8}'),
    ("Omega", '\u{3a9}'),
    ("ell", '\u{2113}'),
    ("hbar", '\u{210f}'),
    ("imath", '\u{131}'),
    ("jmath", '\u{237}'),
    ("wp", '\u{2118}'),
];

/// Signs, and what they are.
const SIGNS: [(&str, char, Class); 137] = [
    ("infty", '\u{221e}', Class::Ord),
    ("partial", '\u{2202}', Class::Ord),
    ("nabla", '\u{2207}', Class::Ord),
    ("forall", '\u{2200}', Class::Ord),
    ("exists", '\u{2203}', Class::Ord),
    ("emptyset", '\u{2205}', Class::Ord),
    ("varnothing", '\u{2205}', Class::Ord),
    ("neg", '\u{ac}', Class::Ord),
    ("lnot", '\u{ac}', Class::Ord),
    ("angle", '\u{2220}', Class::Ord),
    ("triangle", '\u{25b3}', Class::Ord),
    ("Re", '\u{211c}', Class::Ord),
    ("Im", '\u{2111}', Class::Ord),
    ("aleph", '\u{2135}', Class::Ord),
    ("prime", '\u{2032}', Class::Ord),
    ("degree", '\u{b0}', Class::Ord),
    ("dagger", '\u{2020}', Class::Bin),
    ("ddagger", '\u{2021}', Class::Bin),
    ("top", '\u{22a4}', Class::Ord),
    ("bot", '\u{22a5}', Class::Ord),
    ("clubsuit", '\u{2663}', Class::Ord),
    ("heartsuit", '\u{2661}', Class::Ord),
    ("flat", '\u{266d}', Class::Ord),
    ("natural", '\u{266e}', Class::Ord),
    ("sharp", '\u{266f}', Class::Ord),
    ("checkmark", '\u{2713}', Class::Ord),
    ("square", '\u{25a1}', Class::Ord),
    ("blacksquare", '\u{25a0}', Class::Ord),
    ("backslash", '\\', Class::Ord),
    ("vdots", '\u{22ee}', Class::Ord),
    ("ldots", '\u{2026}', Class::Inner),
    ("dots", '\u{2026}', Class::Inner),
    ("dotsc", '\u{2026}', Class::Inner),
    ("cdots", '\u{22ef}', Class::Inner),
    ("dotsb", '\u{22ef}', Class::Inner),
    ("ddots", '\u{22f1}', Class::Inner),
    ("times", '\u{d7}', Class::Bin),
    ("div", '\u{f7}', Class::Bin),
    ("cdot", '\u{22c5}', Class::Bin),
    ("pm", '\u{b1}', Class::Bin),
    ("mp", '\u{2213}', Class::Bin),
    ("ast", '\u{2217}', Class::Bin),
    ("star", '\u{22c6}', Class::Bin),
    ("circ", '\u{2218}', Class::Bin),
    ("bullet", '\u{2219}', Class::Bin),
    ("cup", '\u{222a}', Class::Bin),
    ("cap", '\u{2229}', Class::Bin),
    ("setminus", '\u{2216}', Class::Bin),
    ("wedge", '\u{2227}', Class::Bin),
    ("land", '\u{2227}', Class::Bin),
    ("vee", '\u{2228}', Class::Bin),
    ("lor", '\u{2228}', Class::Bin),
    ("oplus", '\u{2295}', Class::Bin),
    ("ominus", '\u{2296}', Class::Bin),
    ("otimes", '\u{2297}', Class::Bin),
    ("odot", '\u{2299}', Class::Bin),
    ("leq", '\u{2264}', Class::Rel),
    ("le", '\u{2264}', Class::Rel),
    ("geq", '\u{2265}', Class::Rel),
    ("ge", '\u{2265}', Class::Rel),
    ("leqslant", '\u{2a7d}', Class::Rel),
    ("geqslant", '\u{2a7e}', Class::Rel),
    ("lt", '<', Class::Rel),
    ("gt", '>', Class::Rel),
    ("ll", '\u{226a}', Class::Rel),
    ("gg", '\u{226b}', Class::Rel),
    ("lesssim", '\u{2272}', Class::Rel),
    ("gtrsim", '\u{2273}', Class::Rel),
    ("approx", '\u{2248}', Class::Rel),
    ("equiv", '\u{2261}', Class::Rel),
    ("sim", '\u{223c}', Class::Rel),
    ("simeq", '\u{2243}', Class::Rel),
    ("cong", '\u{2245}', Class::Rel),
    ("asymp", '\u{224d}', Class::Rel),
    ("doteq", '\u{2250}', Class::Rel),
    ("propto", '\u{221d}', Class::Rel),
    ("in", '\u{2208}', Class::Rel),
    ("ni", '\u{220b}', Class::Rel),
    ("subset", '\u{2282}', Class::Rel),
    ("supset", '\u{2283}', Class::Rel),
    ("subseteq", '\u{2286}', Class::Rel),
    ("supseteq", '\u{2287}', Class::Rel),
    ("prec", '\u{227a}', Class::Rel),
    ("succ", '\u{227b}', Class::Rel),
    ("perp", '\u{22a5}', Class::Rel),
    ("parallel", '\u{2225}', Class::Rel),
    ("mid", '\u{2223}', Class::Rel),
    ("vdash", '\u{22a2}', Class::Rel),
    ("dashv", '\u{22a3}', Class::Rel),
    ("models", '\u{22a8}', Class::Rel),
    ("vDash", '\u{22a8}', Class::Rel),
    ("bowtie", '\u{22c8}', Class::Rel),
    ("therefore", '\u{2234}', Class::Rel),
    ("because", '\u{2235}', Class::Rel),
    ("to", '\u{2192}', Class::Rel),
    ("rightarrow", '\u{2192}', Class::Rel),
    ("leftarrow", '\u{2190}', Class::Rel),
    ("gets", '\u{2190}', Class::Rel),
    ("leftrightarrow", '\u{2194}', Class::Rel),
    ("uparrow", '\u{2191}', Class::Rel),
    ("downarrow", '\u{2193}', Class::Rel),
    ("updownarrow", '\u{2195}', Class::Rel),
    ("nearrow", '\u{2197}', Class::Rel),
    ("searrow", '\u{2198}', Class::Rel),
    ("swarrow", '\u{2199}', Class::Rel),
    ("nwarrow", '\u{2196}', Class::Rel),
    ("Rightarrow", '\u{21d2}', Class::Rel),
    ("Leftarrow", '\u{21d0}', Class::Rel),
    ("Leftrightarrow", '\u{21d4}', Class::Rel),
    ("Uparrow", '\u{21d1}', Class::Rel),
    ("Downarrow", '\u{21d3}', Class::Rel),
    ("mapsto", '\u{21a6}', Class::Rel),
    ("hookrightarrow", '\u{21aa}', Class::Rel),
    ("hookleftarrow", '\u{21a9}', Class::Rel),
    ("rightharpoonup", '\u{21c0}', Class::Rel),
    ("rightharpoondown", '\u{21c1}', Class::Rel),
    ("leftharpoonup", '\u{21bc}', Class::Rel),
    ("leftharpoondown", '\u{21bd}', Class::Rel),
    ("rightleftharpoons", '\u{21cc}', Class::Rel),
    ("longrightarrow", '\u{27f6}', Class::Rel),
    ("longleftarrow", '\u{27f5}', Class::Rel),
    ("longleftrightarrow", '\u{27f7}', Class::Rel),
    ("Longrightarrow", '\u{27f9}', Class::Rel),
    ("implies", '\u{27f9}', Class::Rel),
    ("impliedby", '\u{27f8}', Class::Rel),
    ("iff", '\u{27fa}', Class::Rel),
    ("longmapsto", '\u{27fc}', Class::Rel),
    ("lbrace", '{', Class::Open),
    ("rbrace", '}', Class::Close),
    ("langle", '\u{27e8}', Class::Open),
    ("rangle", '\u{27e9}', Class::Close),
    ("lfloor", '\u{230a}', Class::Open),
    ("rfloor", '\u{230b}', Class::Close),
    ("lceil", '\u{2308}', Class::Open),
    ("rceil", '\u{2309}', Class::Close),
    ("colon", ':', Class::Punct),
    ("vert", '\u{2223}', Class::Ord),
];

/// Big operators, and whether their limits go over and under them.
const BIG: [(&str, char, bool); 20] = [
    ("sum", '\u{2211}', true),
    ("prod", '\u{220f}', true),
    ("coprod", '\u{2210}', true),
    ("bigcup", '\u{22c3}', true),
    ("bigcap", '\u{22c2}', true),
    ("bigvee", '\u{22c1}', true),
    ("bigwedge", '\u{22c0}', true),
    ("bigoplus", '\u{2a01}', true),
    ("bigotimes", '\u{2a02}', true),
    ("bigodot", '\u{2a00}', true),
    ("biguplus", '\u{2a04}', true),
    ("bigsqcup", '\u{2a06}', true),
    ("int", '\u{222b}', false),
    ("intop", '\u{222b}', true),
    ("smallint", '\u{222b}', false),
    ("iint", '\u{222c}', false),
    ("iiint", '\u{222d}', false),
    ("oint", '\u{222e}', false),
    ("dint", '\u{222b}', false),
    ("tint", '\u{222b}', false),
];

const NAMED: [&str; 34] = [
    "sin", "cos", "tan", "cot", "sec", "csc", "arcsin", "arccos", "arctan", "sinh", "cosh", "tanh",
    "coth", "exp", "log", "ln", "lg", "arg", "deg", "dim", "hom", "ker", "lim", "limsup", "liminf",
    "max", "min", "sup", "inf", "det", "gcd", "Pr", "argmax", "argmin",
];

const ACCENTS: [(&str, char); 14] = [
    ("hat", '\u{2c6}'),
    ("widehat", '\u{302}'),
    ("tilde", '\u{2dc}'),
    ("widetilde", '\u{303}'),
    ("bar", '\u{2c9}'),
    ("vec", '\u{20d7}'),
    ("dot", '\u{2d9}'),
    ("ddot", '\u{a8}'),
    ("check", '\u{2c7}'),
    ("breve", '\u{2d8}'),
    ("acute", '\u{2ca}'),
    ("grave", '\u{2cb}'),
    ("mathring", '\u{2da}'),
    ("mathaccent", '\u{2c6}'),
];

/// Signs written as themselves.
fn class_of(sign: char) -> Class {
    match sign {
        '+' | '\u{2212}' | '\u{2217}' | '\u{d7}' | '\u{f7}' | '\u{b1}' | '\u{22c5}' => Class::Bin,
        '=' | '<' | '>' | ':' => Class::Rel,
        '(' | '[' | '{' => Class::Open,
        ')' | ']' | '}' | '!' | '?' => Class::Close,
        ',' | ';' => Class::Punct,
        _ => SIGNS
            .iter()
            .find(|(_, known, _)| *known == sign && !sign.is_ascii())
            .map_or(Class::Ord, |(_, _, class)| *class),
    }
}

/// The face a sign is in unless it is told another one.
fn face_of(sign: char) -> Face {
    let math = sign.is_ascii_alphabetic() || matches!(sign, '\u{3b1}'..='\u{3f5}');

    match sign {
        _ if math => Face::Math,
        '\u{2234}' | '\u{2235}' | '\u{2272}' | '\u{2273}' | '\u{2a7d}' | '\u{2a7e}'
        | '\u{2713}' | '\u{25a0}' | '\u{25a1}' => Face::Ams,
        _ => Face::Main,
    }
}

struct Reader<'a> {
    rest: &'a str,
    depth: u8,
}

/// Where a row ends.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Until {
    End,
    Brace,
    Bracket,
    Right,
    /// `&`, `\\` or `\end`.
    Cell,
}

/// The whole formula.
pub(super) fn parse(text: &str) -> Row {
    let mut reader = Reader {
        rest: text.trim(),
        depth: 0,
    };
    let mut rows = reader.grid();

    // `\\` without an environment around it: lines under each other.
    if rows.len() > 1 || rows.first().is_some_and(|row| row.len() > 1) {
        let pairs = rows.iter().any(|row| row.len() > 1);

        return vec![Node::Style(
            true,
            vec![Node::Grid {
                rows,
                columns: if pairs {
                    Columns::Pairs
                } else {
                    Columns::Set("c".to_owned())
                },
                small: false,
            }],
        )];
    }

    rows.pop().and_then(|mut row| row.pop()).unwrap_or_default()
}

impl<'a> Reader<'a> {
    fn peek(&self) -> Option<char> {
        self.rest.chars().next()
    }

    fn next(&mut self) -> Option<char> {
        let letter = self.peek()?;

        self.rest = &self.rest[letter.len_utf8()..];
        Some(letter)
    }

    fn skip_spaces(&mut self) {
        loop {
            self.rest = self.rest.trim_start();

            // A comment, to the end of its line.
            match self.rest.strip_prefix('%') {
                Some(rest) => self.rest = rest.split_once('\n').map_or("", |(_, rest)| rest),
                None => return,
            }
        }
    }

    /// The name after a `\`, or the one sign.
    fn command(&mut self) -> &'a str {
        let rest = self.rest;
        let letters = rest
            .find(|c: char| !c.is_ascii_alphabetic())
            .unwrap_or(rest.len());
        let end = match letters {
            0 => rest.chars().next().map_or(0, char::len_utf8),
            letters => letters,
        };

        self.rest = &rest[end..];
        &rest[..end]
    }

    /// The name of the command that comes next, without taking it.
    fn upcoming(&self) -> Option<&'a str> {
        let mut ahead = Reader {
            rest: self.rest.strip_prefix('\\')?,
            depth: 0,
        };

        Some(ahead.command())
    }

    fn row(&mut self, until: Until) -> Row {
        let mut row = Row::new();

        self.depth += 1;

        while let Some(sign) = {
            self.skip_spaces();
            self.peek()
        } {
            let ends = match until {
                Until::End => false,
                Until::Brace => sign == '}',
                Until::Bracket => sign == ']',
                Until::Right => matches!(self.upcoming(), Some("right" | "middle")),
                Until::Cell => {
                    sign == '&' || matches!(self.upcoming(), Some("\\" | "end" | "cr" | "newline"))
                }
            };

            if ends {
                break;
            }

            // Everything after it is as large.
            if let Some(name @ ("displaystyle" | "textstyle" | "scriptstyle")) = self.upcoming() {
                self.rest = &self.rest[name.len() + 1..];

                let rest = self.row(until);

                row.push(Node::Style(name == "displaystyle", rest));
                break;
            }

            // `{a \over b}` is written the other way around.
            if let Some(name @ ("over" | "choose" | "atop")) = self.upcoming() {
                self.rest = &self.rest[name.len() + 1..];

                let under = self.row(until);
                let whole = Node::Fraction {
                    top: std::mem::take(&mut row),
                    under,
                    line: name == "over",
                    display: None,
                };

                row.push(if name == "choose" {
                    fenced('(', vec![whole], ')')
                } else {
                    whole
                });
                break;
            }

            if self.depth > DEEPEST {
                self.next();
                continue;
            }

            if let Some(node) = self.scripted() {
                row.push(node);
            }
        }

        self.depth -= 1;
        row
    }

    /// The next thing with what is above and below it.
    fn scripted(&mut self) -> Option<Node> {
        let mut base = if matches!(self.peek(), Some('^' | '_' | '\'')) {
            None
        } else {
            Some(self.atom()?)
        };
        let (mut under, mut over) = (Row::new(), Row::new());

        loop {
            self.skip_spaces();

            match self.peek() {
                Some('^') => {
                    self.next();
                    over.extend(self.argument());
                }
                Some('_') => {
                    self.next();
                    under.extend(self.argument());
                }
                Some('\'') => {
                    self.next();
                    over.push(Node::Sign('\u{2032}', Face::Main, Class::Ord));
                }
                Some('\\') => {
                    let set = match self.upcoming() {
                        Some("limits") => true,
                        Some("nolimits") => false,
                        _ => break,
                    };

                    self.next();
                    self.command();

                    if let Some(Node::Big { limits, .. }) = &mut base {
                        *limits = Some(set);
                    }
                }
                _ => break,
            }
        }

        if under.is_empty() && over.is_empty() {
            return base;
        }

        Some(Node::Scripts {
            base: base.into_iter().collect(),
            under,
            over,
        })
    }

    /// `{...}`, or the one thing that comes next.
    fn argument(&mut self) -> Row {
        self.skip_spaces();

        if self.peek() == Some('{') {
            self.next();

            let row = self.row(Until::Brace);

            self.next();
            return row;
        }

        // The end of what is around it is not an argument.
        if matches!(self.peek(), None | Some('}' | '&'))
            || matches!(self.upcoming(), Some("right" | "end" | "\\"))
            || self.depth > DEEPEST
        {
            return Row::new();
        }

        self.atom().into_iter().collect()
    }

    /// `[...]`, when it is there.
    fn option(&mut self) -> Option<Row> {
        self.skip_spaces();

        if self.peek() != Some('[') {
            return None;
        }

        self.next();

        let row = self.row(Until::Bracket);

        self.next();
        Some(row)
    }

    /// `{...}` as it is written.
    fn words(&mut self) -> String {
        self.skip_spaces();

        let Some(inner) = self.rest.strip_prefix('{') else {
            return self.next().map_or_else(String::new, String::from);
        };
        let mut depth = 1;
        let mut out = String::new();
        let mut escaped = false;

        for (at, letter) in inner.char_indices() {
            match letter {
                _ if escaped => {
                    escaped = false;
                    out.push(letter);
                }
                '\\' => escaped = true,
                '{' => depth += 1,
                '}' => {
                    depth -= 1;

                    if depth == 0 {
                        self.rest = &inner[at + 1..];
                        return out;
                    }
                }
                '$' => {}
                '~' => out.push(' '),
                letter => out.push(letter),
            }
        }

        self.rest = "";
        out
    }

    /// The sign after `\left` and the like; `None` for `.`.
    fn fence(&mut self) -> Option<char> {
        self.skip_spaces();

        match self.next()? {
            '.' => None,
            '|' => Some('\u{2223}'),
            '<' => Some('\u{27e8}'),
            '>' => Some('\u{27e9}'),
            '\\' => match self.command() {
                "|" | "Vert" | "lVert" | "rVert" => Some('\u{2225}'),
                "vert" | "lvert" | "rvert" => Some('\u{2223}'),
                "{" => Some('{'),
                "}" => Some('}'),
                "lbrack" => Some('['),
                "rbrack" => Some(']'),
                name => SIGNS
                    .iter()
                    .find(|(known, _, _)| *known == name)
                    .map(|(_, sign, _)| *sign),
            },
            sign => Some(sign),
        }
    }

    /// Cells and rows, up to the `\end` or the end of all.
    fn grid(&mut self) -> Vec<Vec<Row>> {
        let mut rows = vec![Vec::new()];

        loop {
            let cell = self.row(Until::Cell);

            if let Some(row) = rows.last_mut() {
                row.push(cell);
            }

            match self.peek() {
                Some('&') => {
                    self.next();
                }
                Some('\\') if self.upcoming() != Some("end") => {
                    self.next();
                    self.command();
                    self.skip_spaces();

                    // `\\[4pt]`: more room, which is not kept.
                    if let Some(rest) = self.rest.strip_prefix('[')
                        && let Some((room, rest)) = rest.split_once(']')
                        && room.ends_with(|c: char| c.is_ascii_alphabetic())
                        && room.starts_with(|c: char| c.is_ascii_digit() || "-.".contains(c))
                    {
                        self.rest = rest;
                    }

                    rows.push(Vec::new());
                }
                _ => break,
            }
        }

        // One after the last `\\`.
        if rows.len() > 1 && rows.last().is_some_and(|row| row.iter().all(Vec::is_empty)) {
            rows.pop();
        }

        rows
    }

    fn environment(&mut self) -> Node {
        let name = self.words();
        let name = name.trim_end_matches('*');
        let mut columns = match name {
            "aligned" | "align" | "split" | "alignedat" | "eqnarray" => Columns::Pairs,
            "cases" | "rcases" => Columns::Set("l".to_owned()),
            _ => Columns::Set("c".to_owned()),
        };

        if name == "array" || name == "alignedat" {
            let set: String = self
                .words()
                .chars()
                .filter(|c| matches!(c, 'l' | 'c' | 'r'))
                .collect();

            if name == "array" && !set.is_empty() {
                columns = Columns::Set(set);
            }
        }

        let depth = self.depth;

        self.depth = depth.saturating_add(1);

        let mut rows = if self.depth > DEEPEST {
            Vec::new()
        } else {
            self.grid()
        };

        self.depth = depth;

        if self.upcoming() == Some("end") {
            self.next();
            self.command();
            self.words();
        }

        let single = rows.len() == 1 && rows[0].len() == 1;
        let large = matches!(
            name,
            "aligned" | "align" | "split" | "alignedat" | "gathered" | "gather" | "equation"
        );

        if single && large {
            return Node::Style(
                true,
                rows.pop().and_then(|mut row| row.pop()).unwrap_or_default(),
            );
        }

        let grid = Node::Grid {
            rows,
            columns,
            small: name == "smallmatrix",
        };
        let grid = if large {
            Node::Style(true, vec![grid])
        } else {
            grid
        };

        match name {
            "pmatrix" => fenced('(', vec![grid], ')'),
            "bmatrix" => fenced('[', vec![grid], ']'),
            "Bmatrix" => fenced('{', vec![grid], '}'),
            "vmatrix" => fenced('\u{2223}', vec![grid], '\u{2223}'),
            "Vmatrix" => fenced('\u{2225}', vec![grid], '\u{2225}'),
            "cases" => Node::Fence {
                left: Some('{'),
                inner: vec![vec![grid]],
                middle: Vec::new(),
                right: None,
            },
            "rcases" => Node::Fence {
                left: None,
                inner: vec![vec![grid]],
                middle: Vec::new(),
                right: Some('}'),
            },
            _ => grid,
        }
    }

    fn atom(&mut self) -> Option<Node> {
        self.skip_spaces();

        let first = self.next()?;

        if self.depth > DEEPEST {
            return None;
        }

        self.depth += 1;

        let node = self.atom_from(first);

        self.depth -= 1;
        node
    }

    fn atom_from(&mut self, first: char) -> Option<Node> {
        match first {
            '{' => {
                let row = self.row(Until::Brace);

                self.next();
                Some(Node::Group(row))
            }
            '\\' => self.called(),
            '~' => Some(Node::Space(0.333)),
            '}' | '&' | '$' => None,
            sign => {
                let sign = match sign {
                    '-' => '\u{2212}',
                    '*' => '\u{2217}',
                    '|' => '\u{2223}',
                    '\u{b7}' => '\u{22c5}',
                    '\u{b5}' => '\u{3bc}',
                    sign => sign,
                };

                Some(Node::Sign(sign, face_of(sign), class_of(sign)))
            }
        }
    }

    /// What a command stands for.
    fn called(&mut self) -> Option<Node> {
        let name = self.command();

        Some(match name {
            "" => return None,
            "," | "thinspace" => Node::Space(1. / 6.),
            ":" | ">" | "medspace" => Node::Space(4. / 18.),
            ";" | "thickspace" => Node::Space(5. / 18.),
            "!" | "negthinspace" => Node::Space(-1. / 6.),
            " " | "\n" | "space" | "nobreakspace" => Node::Space(0.333),
            "enspace" => Node::Space(0.5),
            "quad" => Node::Space(1.),
            "qquad" => Node::Space(2.),
            "{" => Node::Sign('{', Face::Main, Class::Open),
            "}" => Node::Sign('}', Face::Main, Class::Close),
            "|" | "Vert" => Node::Sign('\u{2225}', Face::Main, Class::Ord),
            "lvert" => Node::Sign('\u{2223}', Face::Main, Class::Open),
            "rvert" => Node::Sign('\u{2223}', Face::Main, Class::Close),
            "lVert" => Node::Sign('\u{2225}', Face::Main, Class::Open),
            "rVert" => Node::Sign('\u{2225}', Face::Main, Class::Close),
            "$" | "%" | "#" | "&" | "_" => Node::Sign(name.chars().next()?, Face::Main, Class::Ord),
            "ne" | "neq" => Node::Not('='),
            "notin" => Node::Not('\u{2208}'),
            "nexists" => Node::Not('\u{2203}'),
            "not" => {
                self.skip_spaces();

                match self.atom()? {
                    Node::Sign(sign, _, _) => Node::Not(sign),
                    node => node,
                }
            }
            "frac" | "dfrac" | "tfrac" | "cfrac" | "binom" | "dbinom" | "tbinom" => {
                let (top, under) = (self.argument(), self.argument());
                let line = name.ends_with("frac");
                let whole = Node::Fraction {
                    top,
                    under,
                    line,
                    display: match name.as_bytes()[0] {
                        b'd' | b'c' => Some(true),
                        b't' => Some(false),
                        _ => None,
                    },
                };

                if line {
                    whole
                } else {
                    fenced('(', vec![whole], ')')
                }
            }
            "sqrt" => Node::Root {
                index: self.option().unwrap_or_default(),
                inner: self.argument(),
            },
            "text" | "textrm" | "mbox" | "textnormal" | "textup" | "hbox" => {
                Node::Words(self.words(), Face::Main)
            }
            "textbf" => Node::Words(self.words(), Face::Bold),
            "textit" | "emph" => Node::Words(self.words(), Face::Slanted),
            "ce" => {
                let words = chemistry(&self.words());
                let mut inner = Reader {
                    rest: &words,
                    depth: self.depth,
                };

                Node::Group(refaced(inner.row(Until::End), Face::Main))
            }
            "mathrm" | "mathsf" | "mathtt" | "rm" => {
                Node::Group(refaced(self.argument(), Face::Main))
            }
            "mathbf" | "boldsymbol" | "bm" | "bf" | "pmb" => {
                Node::Group(refaced(self.argument(), Face::Bold))
            }
            "mathit" => Node::Group(refaced(self.argument(), Face::Slanted)),
            "mathbb" | "Bbb" => Node::Group(refaced(self.argument(), Face::Ams)),
            "mathcal" | "mathscr" | "mathfrak" | "cal" => {
                Node::Group(refaced(self.argument(), Face::Script))
            }
            "mathnormal" => Node::Group(self.argument()),
            "operatorname" => {
                let limits = self.rest.starts_with('*');

                self.rest = self.rest.trim_start_matches('*');
                Node::Big {
                    sign: None,
                    name: self.words(),
                    limits: (!limits).then_some(false),
                }
            }
            "R" | "N" | "Z" | "Q" | "C" => Node::Sign(name.chars().next()?, Face::Ams, Class::Ord),
            "left" => {
                let left = self.fence();
                let mut inner = vec![self.row(Until::Right)];
                let mut middle = Vec::new();

                while self.upcoming() == Some("middle") {
                    self.next();
                    self.command();
                    middle.push(self.fence().unwrap_or('\u{2223}'));
                    inner.push(self.row(Until::Right));
                }

                let right = if self.upcoming() == Some("right") {
                    self.next();
                    self.command();
                    self.fence()
                } else {
                    None
                };

                Node::Fence {
                    left,
                    inner,
                    middle,
                    right,
                }
            }
            // Without its other half.
            "right" | "middle" => {
                self.fence();
                return None;
            }
            "begin" => self.environment(),
            "end" => {
                self.words();
                return None;
            }
            "overline" | "underline" | "overbrace" | "underbrace" | "overrightarrow" => {
                Node::Beside {
                    what: if name.ends_with("line") {
                        Over::Line
                    } else if name.ends_with("brace") {
                        Over::Brace
                    } else {
                        Over::Arrow
                    },
                    over: name.starts_with("over"),
                    inner: self.argument(),
                }
            }
            "xrightarrow" | "xleftarrow" | "xrightleftharpoons" => {
                let under = self.option().unwrap_or_default();

                Node::Arrow {
                    sign: if name == "xleftarrow" {
                        '\u{2190}'
                    } else {
                        '\u{2192}'
                    },
                    under,
                    over: self.argument(),
                }
            }
            "overset" | "stackrel" => {
                let over = self.argument();

                Node::Stack {
                    base: self.argument(),
                    over,
                    under: Row::new(),
                }
            }
            "underset" => {
                let under = self.argument();

                Node::Stack {
                    base: self.argument(),
                    over: Row::new(),
                    under,
                }
            }
            "boxed" | "fbox" => Node::Boxed(self.argument()),
            "tag" => {
                let words = self.words();

                Node::Group(vec![
                    Node::Space(2.),
                    Node::Words(format!("({words})"), Face::Main),
                ])
            }
            "label" | "hspace" | "vspace" | "color" => {
                self.words();
                return None;
            }
            "textcolor" | "colorbox" => {
                self.words();
                Node::Group(self.argument())
            }
            "phantom" | "nonumber" | "notag" | "hline" | "limits" | "nolimits" | "/" | "small"
            | "large" | "Large" | "normalsize" | "allowbreak" => {
                if name == "phantom" {
                    self.argument();
                }

                return None;
            }
            "bmod" => Node::Sign('m', Face::Main, Class::Bin).then_words("mod"),
            "pmod" => {
                let mut inner = vec![
                    Node::Words("mod".to_owned(), Face::Main),
                    Node::Space(0.333),
                ];

                inner.extend(self.argument());
                Node::Group(vec![Node::Space(1.), fenced('(', inner, ')')])
            }
            name if tall(name).is_some() => {
                let (steps, class) = tall(name)?;

                Node::Tall(self.fence()?, steps, class)
            }
            name => {
                if let Some((_, sign)) = LETTERS.iter().find(|(known, _)| *known == name) {
                    // Capital Greek stands upright.
                    let upright = matches!(sign, '\u{393}'..='\u{3a9}' | '\u{2100}'..='\u{214f}' | '\u{131}' | '\u{237}');

                    Node::Sign(
                        *sign,
                        if upright { Face::Main } else { Face::Math },
                        Class::Ord,
                    )
                } else if let Some((_, sign, class)) =
                    SIGNS.iter().find(|(known, _, _)| *known == name)
                {
                    let face = match sign {
                        '\u{2220}' => Face::Main,
                        sign => face_of(*sign),
                    };

                    Node::Sign(*sign, face, *class)
                } else if let Some((_, sign, limits)) =
                    BIG.iter().find(|(known, _, _)| *known == name)
                {
                    Node::Big {
                        sign: Some(*sign),
                        name: String::new(),
                        limits: (!limits).then_some(false),
                    }
                } else if let Some((_, sign)) = ACCENTS.iter().find(|(known, _)| *known == name) {
                    Node::Accent(*sign, self.argument())
                } else if NAMED.contains(&name) {
                    let limits = matches!(
                        name,
                        "lim"
                            | "limsup"
                            | "liminf"
                            | "max"
                            | "min"
                            | "sup"
                            | "inf"
                            | "det"
                            | "gcd"
                            | "Pr"
                            | "argmax"
                            | "argmin"
                    );

                    Node::Big {
                        sign: None,
                        name: match name {
                            "limsup" => "lim sup".to_owned(),
                            "liminf" => "lim inf".to_owned(),
                            "argmax" => "arg max".to_owned(),
                            "argmin" => "arg min".to_owned(),
                            name => name.to_owned(),
                        },
                        limits: (!limits).then_some(false),
                    }
                } else {
                    Node::Words(name.to_owned(), Face::Main)
                }
            }
        })
    }
}

impl Node {
    /// Words with the space around them that this has.
    fn then_words(self, words: &str) -> Self {
        Self::Group(vec![
            Self::Space(4. / 18.),
            Self::Words(words.to_owned(), Face::Main),
            Self::Space(4. / 18.),
        ])
    }
}

/// `H2O -> H+` as LaTeX: the digits after a letter stand below it, a charge above.
fn chemistry(text: &str) -> String {
    let mut out = String::new();
    let mut before = ' ';
    let text = text
        .replace("<=>", "\\rightleftharpoons ")
        .replace("->", "\\rightarrow ");
    let letters: Vec<char> = text.chars().collect();

    for (at, letter) in letters.iter().copied().enumerate() {
        let ends = letters.get(at + 1).is_none_or(|next| *next == ' ');

        match letter {
            '0'..='9' if before.is_alphabetic() || before == ')' || before == ']' => {
                out.push('_');
                out.push(letter);
                continue;
            }
            '+' | '-' if ends && (before.is_alphanumeric() || before == ')') => {
                out.push('^');
                out.push(letter);
            }
            letter => out.push(letter),
        }

        before = letter;
    }

    out
}

/// `\big`, `\Bigl` and the others.
fn tall(name: &str) -> Option<(u8, Class)> {
    let (size, class) = match name.as_bytes().last()? {
        b'l' => (&name[..name.len() - 1], Class::Open),
        b'r' => (&name[..name.len() - 1], Class::Close),
        b'm' => (&name[..name.len() - 1], Class::Rel),
        _ => (name, Class::Ord),
    };
    let steps = match size {
        "big" => 1,
        "Big" => 2,
        "bigg" => 3,
        "Bigg" => 4,
        _ => return None,
    };

    Some((steps, class))
}

fn fenced(left: char, inner: Row, right: char) -> Node {
    Node::Fence {
        left: Some(left),
        inner: vec![inner],
        middle: Vec::new(),
        right: Some(right),
    }
}

/// The letters and digits of `row` in another face.
fn refaced(row: Row, face: Face) -> Row {
    let has = |sign: char| match face {
        Face::Ams | Face::Script => sign.is_ascii_uppercase(),
        Face::Bold => sign.is_ascii_alphanumeric() || matches!(sign, '\u{391}'..='\u{3a9}'),
        _ => sign.is_ascii_alphanumeric(),
    };

    row.into_iter()
        .map(|node| match node {
            Node::Sign(sign, _, class) if has(sign) => Node::Sign(sign, face, class),
            Node::Group(row) => Node::Group(refaced(row, face)),
            Node::Scripts { base, under, over } => Node::Scripts {
                base: refaced(base, face),
                under: refaced(under, face),
                over: refaced(over, face),
            },
            node => node,
        })
        .collect()
}
