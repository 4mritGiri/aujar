//! Puts a formula's signs in their places, by the rules TeX has for it (The TeXbook,
//! appendix G) and the sizes of its fonts.

use ab_glyph::{Font, FontRef, GlyphId, Outline};
use aujar_math::tex::{Class, Columns, Face, Node, Over, Row};
use std::sync::OnceLock;

/// Where fractions and big signs are centered, over the line.
const AXIS: f32 = 0.25;
const X_HEIGHT: f32 = 0.431;
/// How thick fraction lines are.
const LINE: f32 = 0.045;
/// Room beside the line of a fraction.
const BESIDE: f32 = 0.12;

/// A sign or a line, in em of the whole formula, down from its line of text.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Mark {
    Glyph {
        face: Face,
        glyph: GlyphId,
        x: f32,
        y: f32,
        size: f32,
        /// How much wider and taller than it is in the font.
        stretch: (f32, f32),
    },
    Rule {
        x: f32,
        y: f32,
        wide: f32,
        high: f32,
    },
    /// A closed shape.
    Shape(Vec<(f32, f32)>),
}

/// What was laid out, from its start on the line of text.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct Piece {
    pub(super) wide: f32,
    /// Over the line, and under it.
    pub(super) high: f32,
    pub(super) deep: f32,
    pub(super) marks: Vec<Mark>,
    /// How far a slanted letter leans out at its end, which is part of its width. What stands
    /// under the line starts before that.
    lean: f32,
    /// Whether it is one letter, whose scripts stand by the line and not by its edges.
    letter: bool,
}

/// How large, and how much room there is over and under the line.
#[derive(Debug, Clone, Copy)]
struct Style {
    /// 0 in a line of its own, 1 in a text, 2 and 3 for scripts.
    level: u8,
    /// Under a line or a root: what stands above is lower.
    cramped: bool,
}

impl Style {
    fn size(self) -> f32 {
        match self.level {
            0 | 1 => 1.,
            2 => 0.7,
            _ => 0.5,
        }
    }

    fn script(self, under: bool) -> Self {
        Self {
            level: if self.level < 2 { 2 } else { 3 },
            cramped: self.cramped || under,
        }
    }

    fn part(self, under: bool) -> Self {
        Self {
            level: (self.level + 1).min(3),
            cramped: self.cramped || under,
        }
    }

    fn cramp(self) -> Self {
        Self {
            cramped: true,
            ..self
        }
    }

    fn display(self) -> bool {
        self.level == 0
    }
}

pub(super) fn font(face: Face) -> Option<&'static FontRef<'static>> {
    type Fonts = [Option<FontRef<'static>>; 10];
    static FONTS: OnceLock<Fonts> = OnceLock::new();

    macro_rules! read {
        ($name:literal) => {
            FontRef::try_from_slice(include_bytes!(concat!(
                "../../assets/fonts/katex/KaTeX_",
                $name,
                ".ttf"
            )))
            .ok()
        };
    }

    FONTS
        .get_or_init(|| {
            [
                read!("Main-Regular"),
                read!("Main-Bold"),
                read!("Main-Italic"),
                read!("Math-Italic"),
                read!("AMS-Regular"),
                read!("Caligraphic-Regular"),
                read!("Size1-Regular"),
                read!("Size2-Regular"),
                read!("Size3-Regular"),
                read!("Size4-Regular"),
            ]
        })
        .get(face as usize)?
        .as_ref()
}

/// A glyph's outline, and how many of its units are an em.
pub(super) fn outline(face: Face, glyph: GlyphId) -> Option<(Outline, f32)> {
    let font = font(face)?;

    Some((font.outline(glyph)?, font.units_per_em()?))
}

/// The marks of `piece`, moved.
fn put(into: &mut Vec<Mark>, piece: Piece, by: (f32, f32)) {
    into.extend(piece.marks.into_iter().map(|mark| match mark {
        Mark::Glyph {
            face,
            glyph,
            x,
            y,
            size,
            stretch,
        } => Mark::Glyph {
            face,
            glyph,
            x: x + by.0,
            y: y + by.1,
            size,
            stretch,
        },
        Mark::Rule { x, y, wide, high } => Mark::Rule {
            x: x + by.0,
            y: y + by.1,
            wide,
            high,
        },
        Mark::Shape(points) => {
            Mark::Shape(points.iter().map(|(x, y)| (x + by.0, y + by.1)).collect())
        }
    }));
}

/// One glyph. `None` when the face does not have it.
fn glyph(sign: char, face: Face, size: f32, stretch: (f32, f32)) -> Option<Piece> {
    let font = font(face)?;
    let glyph = font.glyph_id(sign);

    if glyph.0 == 0 {
        return None;
    }

    let em = font.units_per_em()?;
    let unit = size / em;
    let wide = font.h_advance_unscaled(glyph) * unit * stretch.0;
    let Some(outline) = font.outline(glyph) else {
        // A space.
        return Some(Piece {
            wide,
            ..Piece::default()
        });
    };
    // Up is positive in a font, and the outline's box may come either way around.
    let (low, top) = (
        outline.bounds.min.y.min(outline.bounds.max.y),
        outline.bounds.min.y.max(outline.bounds.max.y),
    );

    let lean = if matches!(face, Face::Math | Face::Slanted | Face::Script) {
        (outline.bounds.max.x * unit - wide).max(0.)
    } else {
        0.
    };

    Some(Piece {
        wide: wide + lean,
        high: top * unit * stretch.1,
        deep: -low * unit * stretch.1,
        lean,
        letter: true,
        marks: vec![Mark::Glyph {
            face,
            glyph,
            x: 0.,
            y: 0.,
            size,
            stretch,
        }],
    })
}

/// A sign in the face it is asked in, or in another that has it.
fn sign(sign: char, face: Face, size: f32) -> Option<Piece> {
    [face, Face::Main, Face::Math, Face::Ams, Face::Size1]
        .into_iter()
        .find_map(|face| glyph(sign, face, size, (1., 1.)))
}

fn rule(x: f32, y: f32, wide: f32, high: f32) -> Mark {
    Mark::Rule { x, y, wide, high }
}

/// `piece` with its middle on the axis.
fn centered(mut piece: Piece, size: f32) -> Piece {
    let down = (piece.high - piece.deep) / 2. - AXIS * size;
    let marks = std::mem::take(&mut piece.marks);

    put(
        &mut piece.marks,
        Piece {
            marks,
            ..Piece::default()
        },
        (0., down),
    );
    piece.high -= down;
    piece.deep += down;
    piece
}

/// A bracket at least `tall` from its top to its bottom, centered on the axis.
fn bracket(which: char, tall: f32, size: f32) -> Option<Piece> {
    // Lines are as long as they need to be.
    if matches!(which, '\u{2223}' | '\u{2225}') {
        let tall = tall.max(size);
        let (thick, gap) = (0.05 * size, 0.16 * size);
        let double = which == '\u{2225}';
        let top = -(AXIS * size + tall / 2.);
        let mut marks = vec![rule(0.11 * size, top, thick, tall)];

        if double {
            marks.push(rule(0.11 * size + gap, top, thick, tall));
        }

        return Some(Piece {
            wide: 0.27 * size + if double { gap } else { 0. },
            high: -top,
            deep: top + tall,
            marks,
            ..Piece::default()
        });
    }

    let mut last = None;

    for face in [
        Face::Main,
        Face::Size1,
        Face::Size2,
        Face::Size3,
        Face::Size4,
    ] {
        let Some(piece) = glyph(which, face, size, (1., 1.)) else {
            continue;
        };
        let has = piece.high + piece.deep;

        // The next size only when this one is clearly too short.
        if has >= tall * 0.92 {
            return Some(centered(piece, size));
        }

        last = Some((face, has));
    }

    let (face, has) = last?;

    Some(centered(
        glyph(which, face, size, (1., tall / has.max(0.01)))?,
        size,
    ))
}

/// The space TeX puts between two neighbours, in eighteenths of an em.
fn between(left: Class, right: Class, tight: bool) -> f32 {
    use Class::{Bin, Close, Inner, Op, Open, Ord, Punct, Rel};

    // Those in brackets there are left out in scripts.
    let (room, always) = match (left, right) {
        (Ord | Close | Inner, Op) | (Op, Ord | Op) => (3., true),
        (Ord | Close | Inner, Bin) | (Bin, Ord | Op | Open | Inner) => (4., false),
        (Ord | Op | Close | Inner, Rel) | (Rel, Ord | Op | Open | Inner) => (5., false),
        (Ord | Op | Close, Inner) | (Punct, _) | (Inner, Ord | Open | Punct | Inner) => (3., false),
        _ => (0., false),
    };

    if tight && !always { 0. } else { room / 18. }
}

fn class(node: &Node) -> Option<Class> {
    Some(match node {
        Node::Space(_) => return None,
        Node::Sign(_, _, class) | Node::Tall(_, _, class) => *class,
        Node::Not(_) | Node::Arrow { .. } => Class::Rel,
        Node::Big { .. } => Class::Op,
        Node::Fraction { .. } | Node::Fence { .. } => Class::Inner,
        Node::Scripts { base, .. } | Node::Stack { base, .. } => {
            base.first().and_then(class).unwrap_or(Class::Ord)
        }
        Node::Group(row) if row.len() == 1 => class(&row[0]).unwrap_or(Class::Ord),
        _ => Class::Ord,
    })
}

/// The whole formula; `None` when a sign is in none of the fonts.
pub(super) fn whole(row: &Row, display: bool) -> Option<Piece> {
    lay(
        row,
        Style {
            level: u8::from(!display),
            cramped: false,
        },
    )
}

/// Side by side.
fn lay(row: &Row, style: Style) -> Option<Piece> {
    let mut out = Piece::default();
    let mut before: Option<Class> = None;
    let size = style.size();

    for (at, node) in row.iter().enumerate() {
        let mut kind = class(node);

        // A minus at the start, or after another sign, belongs to what follows it.
        if kind == Some(Class::Bin) {
            let after = row[at + 1..].iter().find_map(class);
            let alone = matches!(
                before,
                None | Some(Class::Bin | Class::Op | Class::Rel | Class::Open | Class::Punct)
            ) || matches!(after, None | Some(Class::Rel | Class::Close | Class::Punct));

            if alone {
                kind = Some(Class::Ord);
            }
        }

        if let (Some(left), Some(right)) = (before, kind) {
            out.wide += between(left, right, style.level > 1) * size;
        }

        let piece = place(node, style)?;

        out.high = out.high.max(piece.high);
        out.deep = out.deep.max(piece.deep);
        out.lean = piece.lean;
        out.letter = row.len() == 1 && piece.letter;

        let wide = piece.wide;

        put(&mut out.marks, piece, (out.wide, 0.));
        out.wide += wide;
        before = kind.or(before);
    }

    Some(out)
}

fn place(node: &Node, style: Style) -> Option<Piece> {
    let size = style.size();

    match node {
        Node::Sign(which @ ('\u{2223}' | '\u{2225}'), _, _) => bracket(*which, size, size),
        Node::Sign(which, face, _) => sign(*which, *face, size),
        Node::Not(which) => {
            let mut piece = sign(*which, Face::Main, size)?;
            let slash = sign('/', Face::Main, size)?;
            let x = (piece.wide - slash.wide) / 2.;

            piece.high = piece.high.max(slash.high);
            piece.deep = piece.deep.max(slash.deep);
            put(&mut piece.marks, slash, (x, 0.));
            Some(piece)
        }
        Node::Words(words, face) => {
            let mut out = Piece::default();

            for letter in words.chars() {
                let piece = if letter.is_whitespace() {
                    Piece {
                        wide: 0.3 * size,
                        ..Piece::default()
                    }
                } else {
                    let letter = match letter {
                        '\'' => '\u{2019}',
                        letter => letter,
                    };

                    sign(letter, *face, size)?
                };
                let wide = piece.wide;

                out.high = out.high.max(piece.high);
                out.deep = out.deep.max(piece.deep);
                put(&mut out.marks, piece, (out.wide, 0.));
                out.wide += wide;
            }

            Some(out)
        }
        Node::Space(room) => Some(Piece {
            wide: room * size,
            ..Piece::default()
        }),
        Node::Group(row) => lay(row, style),
        Node::Style(display, row) => lay(
            row,
            Style {
                level: u8::from(!*display),
                ..style
            },
        ),
        Node::Fraction {
            top,
            under,
            line,
            display,
        } => fraction(top, under, *line, *display, style),
        Node::Root { index, inner } => root(index, inner, style),
        Node::Scripts { base, under, over } => scripts(base, under, over, style),
        Node::Big { .. } => big(node, style),
        Node::Fence {
            left,
            inner,
            middle,
            right,
        } => fence((*left, *right), inner, middle, style),
        Node::Tall(which, steps, _) => {
            let tall = [1.2, 1.8, 2.4, 3.][usize::from(*steps).clamp(1, 4) - 1];

            bracket(*which, tall * size, size)
        }
        Node::Accent(which, inner) => accent(*which, inner, style),
        Node::Beside { what, over, inner } => beside(*what, *over, inner, style),
        Node::Arrow { sign, over, under } => arrow(*sign, over, under, style),
        Node::Stack { base, over, under } => {
            let base = lay(base, style)?;

            stacked(base, over, under, style)
        }
        Node::Boxed(inner) => {
            let inner = lay(inner, style)?;
            let (room, thick) = (0.3 * size, LINE * size);
            let (wide, high, deep) = (inner.wide + room * 2., inner.high + room, inner.deep + room);
            let mut marks = vec![
                rule(0., -high, wide, thick),
                rule(0., deep - thick, wide, thick),
                rule(0., -high, thick, high + deep),
                rule(wide - thick, -high, thick, high + deep),
            ];

            put(&mut marks, inner, (room, 0.));
            Some(Piece {
                wide,
                high,
                deep,
                marks,
                ..Piece::default()
            })
        }
        Node::Grid {
            rows,
            columns,
            small,
        } => grid(rows, columns, *small, style),
    }
}

fn fraction(
    top: &Row,
    under: &Row,
    line: bool,
    display: Option<bool>,
    style: Style,
) -> Option<Piece> {
    let style = Style {
        level: match display {
            Some(true) => 0,
            Some(false) => 1,
            None => style.level,
        },
        ..style
    };
    let size = style.size();
    let (top, under) = (lay(top, style.part(false))?, lay(under, style.part(true))?);
    let thick = LINE * size;
    let axis = AXIS * size;
    let (mut up, mut down) = if style.display() {
        (0.677 * size, 0.686 * size)
    } else {
        (if line { 0.394 } else { 0.444 } * size, 0.345 * size)
    };
    let room = if line {
        thick * if style.display() { 3. } else { 1.2 }
    } else {
        thick * if style.display() { 3.5 } else { 1.5 }
    };

    if line {
        up += (room - (up - top.deep - axis - thick / 2.)).max(0.);
        down += (room - (axis - thick / 2. - (under.high - down))).max(0.);
    } else {
        let short = (room * 2. - (up - top.deep - (under.high - down))).max(0.) / 2.;

        up += short;
        down += short;
    }

    let edge = BESIDE * size;
    let inner = top.wide.max(under.wide);
    let mut out = Piece {
        wide: inner + edge * 2.,
        high: up + top.high,
        deep: down + under.deep,
        ..Piece::default()
    };
    let (top_x, under_x) = (
        edge + (inner - top.wide) / 2.,
        edge + (inner - under.wide) / 2.,
    );

    if line {
        out.marks.push(rule(
            edge * 0.6,
            -axis - thick / 2.,
            inner + edge * 0.8,
            thick,
        ));
    }

    put(&mut out.marks, top, (top_x, -up));
    put(&mut out.marks, under, (under_x, down));
    Some(out)
}

fn root(index: &Row, inner: &Row, style: Style) -> Option<Piece> {
    let size = style.size();
    let inner = lay(inner, style.cramp())?;
    let thick = LINE * size;
    let room = thick + if style.display() { X_HEIGHT } else { thick } * size / 4.;
    let needs = inner.high.max(X_HEIGHT * size) + inner.deep + room + thick;
    let faces = [
        Face::Main,
        Face::Size1,
        Face::Size2,
        Face::Size3,
        Face::Size4,
    ];
    let mut surd = None;

    for face in faces {
        let piece = glyph('\u{221a}', face, size, (1., 1.))?;
        let has = piece.high + piece.deep;
        let enough = has >= needs * 0.97;

        surd = Some((face, piece, has));

        if enough {
            break;
        }
    }

    let (face, mut surd, has) = surd?;

    if has < needs * 0.97 {
        surd = glyph('\u{221a}', face, size, (1., needs / has.max(0.01)))?;
    }

    // What it is too tall by goes half over and half under what is inside.
    let tall = surd.high + surd.deep;
    let spare = (tall - needs).max(0.) / 2.;
    let top = inner.high.max(X_HEIGHT * size) + room + thick + spare;
    let down = surd.high - top;
    let mut out = Piece {
        high: top + thick,
        deep: (tall - top).max(inner.deep),
        ..Piece::default()
    };
    let mut x = 0.;

    if !index.is_empty() {
        let index = lay(
            index,
            Style {
                level: 3,
                cramped: true,
            },
        )?;
        let up = 0.6 * (tall - out.deep) - 0.4 * out.deep + index.deep;
        let up = up.max(0.2 * size);

        // The hook of the root starts under it.
        x = (index.wide - 0.36 * size).max(0.);
        out.high = out.high.max(up + index.high);
        put(&mut out.marks, index, (x.min(0.05 * size), -up));
    }

    let start = x + surd.wide;

    put(&mut out.marks, surd, (x, down));
    out.marks.push(rule(
        start - 0.01 * size,
        -top,
        inner.wide + 0.06 * size,
        thick,
    ));
    out.wide = start + inner.wide + 0.06 * size;
    put(&mut out.marks, inner, (start, 0.));
    Some(out)
}

/// Over and under `base`, centered.
fn stacked(base: Piece, over: &Row, under: &Row, style: Style) -> Option<Piece> {
    let size = style.size();
    let lean = base.lean / 2.;
    let over = (!over.is_empty())
        .then(|| lay(over, style.script(false)))
        .map_or(Some(None), |piece| piece.map(Some))?;
    let under = (!under.is_empty())
        .then(|| lay(under, style.script(true)))
        .map_or(Some(None), |piece| piece.map(Some))?;
    let wide = [Some(&base), over.as_ref(), under.as_ref()]
        .into_iter()
        .flatten()
        .fold(0_f32, |wide, piece| wide.max(piece.wide));
    let mut out = Piece {
        wide,
        high: base.high,
        deep: base.deep,
        ..Piece::default()
    };

    if let Some(over) = over {
        let up = base.high + (0.111_f32 * size).max(0.2 * size - over.deep) + over.deep;

        out.high = up + over.high + 0.05 * size;

        let x = (wide - over.wide) / 2. + lean;

        put(&mut out.marks, over, (x, -up));
    }

    if let Some(under) = under {
        let down = base.deep + (0.167_f32 * size).max(0.6 * size - under.high) + under.high;

        out.deep = down + under.deep + 0.05 * size;

        let x = (wide - under.wide) / 2. - lean;

        put(&mut out.marks, under, (x, down));
    }

    let x = (wide - base.wide) / 2.;

    put(&mut out.marks, base, (x, 0.));
    Some(out)
}

fn big(node: &Node, style: Style) -> Option<Piece> {
    let Node::Big { sign, name, .. } = node else {
        return None;
    };
    let size = style.size();

    match sign {
        Some(sign) => {
            let face = if style.display() {
                Face::Size2
            } else {
                Face::Size1
            };
            let mut piece = centered(glyph(*sign, face, size, (1., 1.))?, size);

            // An integral leans: what is above it stands further out.
            if matches!(sign, '\u{222b}'..='\u{222e}') {
                piece.lean = if style.display() { 0.44 } else { 0.19 } * size;
                piece.wide += piece.lean;
            }

            piece.letter = false;
            Some(piece)
        }
        None => place(&Node::Words(name.clone(), Face::Main), style),
    }
}

fn scripts(base: &Row, under: &Row, over: &Row, style: Style) -> Option<Piece> {
    let size = style.size();

    match base.first() {
        Some(
            node @ Node::Big {
                limits: Some(true), ..
            },
        ) => return stacked(big(node, style)?, over, under, style),
        Some(node @ Node::Big { limits: None, .. }) if style.display() => {
            return stacked(big(node, style)?, over, under, style);
        }
        // `\underbrace{...}_{words}`.
        Some(Node::Beside {
            what: Over::Brace, ..
        }) => return stacked(lay(base, style)?, over, under, style),
        _ => {}
    }

    let base = lay(base, style)?;
    let small = style.script(false).size();
    let room = 0.05 * size.max(0.5);
    let mut out = Piece {
        wide: base.wide,
        high: base.high,
        deep: base.deep,
        ..Piece::default()
    };
    // An integral's lower limit tucks in under its slant, as that of a letter.
    let (over_x, under_x) = (base.wide, base.wide - base.lean);
    let (edge_up, edge_down) = if base.letter {
        (0., 0.)
    } else {
        (base.high - 0.386 * small, base.deep + 0.05 * small)
    };
    let least_up = if style.cramped {
        0.289
    } else if style.display() {
        0.413
    } else {
        0.363
    } * size;
    let over = if over.is_empty() {
        None
    } else {
        Some(lay(over, style.script(false))?)
    };
    let under = if under.is_empty() {
        None
    } else {
        Some(lay(under, style.script(true))?)
    };
    let mut up = over.as_ref().map_or(0., |over| {
        edge_up.max(least_up).max(over.deep + X_HEIGHT * size / 4.)
    });
    let mut down = under.as_ref().map_or(0., |under| {
        let least = if over.is_some() { 0.247 } else { 0.15 } * size;

        edge_down
            .max(least)
            .max(under.high - X_HEIGHT * size * 4. / 5.)
    });

    if let (Some(over), Some(under)) = (&over, &under) {
        let least = LINE * size * 4.;
        let gap = (up - over.deep) - (under.high - down);

        if gap < least {
            down += least - gap;

            let low = X_HEIGHT * size * 4. / 5. - (up - over.deep);

            if low > 0. {
                up += low;
                down -= low;
            }
        }
    }

    put(&mut out.marks, base, (0., 0.));

    if let Some(over) = over {
        out.high = out.high.max(up + over.high);
        out.wide = out.wide.max(over_x + over.wide + room);
        put(&mut out.marks, over, (over_x, -up));
    }

    if let Some(under) = under {
        out.deep = out.deep.max(down + under.deep);
        out.wide = out.wide.max(under_x + under.wide + room);
        put(&mut out.marks, under, (under_x, down));
    }

    Some(out)
}

fn fence(
    (left, right): (Option<char>, Option<char>),
    inner: &[Row],
    middle: &[char],
    style: Style,
) -> Option<Piece> {
    let size = style.size();
    let inner: Vec<Piece> = inner
        .iter()
        .map(|row| lay(row, style))
        .collect::<Option<_>>()?;
    let axis = AXIS * size;
    let far = inner.iter().fold(0_f32, |far, piece| {
        far.max(piece.high - axis).max(piece.deep + axis)
    });
    let tall = (far * 2. * 0.901).max(far * 2. - 0.5 * size).max(size);
    let edge = |sign: Option<char>| match sign {
        Some(sign) => bracket(sign, tall, size),
        None => Some(Piece {
            wide: 0.12 * size,
            ..Piece::default()
        }),
    };
    let mut parts = vec![edge(left)?];

    for (at, piece) in inner.into_iter().enumerate() {
        if at > 0 {
            parts.push(edge(middle.get(at - 1).copied())?);
        }

        parts.push(piece);
    }

    parts.push(edge(right)?);

    let mut out = Piece::default();

    for part in parts {
        let wide = part.wide;

        out.high = out.high.max(part.high);
        out.deep = out.deep.max(part.deep);
        put(&mut out.marks, part, (out.wide, 0.));
        out.wide += wide;
    }

    Some(out)
}

fn accent(which: char, inner: &Row, style: Style) -> Option<Piece> {
    let size = style.size();
    let inner = lay(inner, style.cramp())?;
    let high = inner.high.max(X_HEIGHT * size);
    // Over the upper part of a slanted letter.
    let middle = (inner.wide - inner.lean) / 2. + if is_slanted(&inner) { 0.06 * size } else { 0. };
    let (mark, up) = match which {
        // As wide as what is under it.
        '\u{302}' | '\u{303}' => {
            let plain = if which == '\u{302}' {
                '\u{2c6}'
            } else {
                '\u{2dc}'
            };
            let mut found = sign(plain, Face::Main, size)?;

            for face in [Face::Size1, Face::Size2, Face::Size3, Face::Size4] {
                let next = glyph(plain, face, size, (1., 1.))?;

                if next.wide > inner.wide * 1.1 {
                    break;
                }

                found = next;
            }

            let up = high - X_HEIGHT * size;

            (found, up)
        }
        '\u{20d7}' => {
            // The arrow of a line of text, small.
            let mark = sign('\u{2192}', Face::Main, size * 0.55)?;
            let up = high + 0.08 * size - (mark.high - 0.2 * size).max(0.) * 0.3;

            (mark, up)
        }
        which => {
            let mark = sign(which, Face::Main, size)?;

            (mark, high - X_HEIGHT * size)
        }
    };
    let mut out = Piece {
        wide: inner.wide,
        high: high.max(up + mark.high),
        deep: inner.deep,
        lean: inner.lean,
        letter: inner.letter,
        ..Piece::default()
    };
    let x = middle - mark.wide / 2.;

    put(&mut out.marks, inner, (0., 0.));
    put(&mut out.marks, mark, (x, -up));
    Some(out)
}

fn is_slanted(piece: &Piece) -> bool {
    matches!(
        piece.marks.as_slice(),
        [Mark::Glyph {
            face: Face::Math,
            ..
        }]
    )
}

/// A brace from 0 to `wide`, its point up at 0 and its ends down at `high`.
fn brace(wide: f32, high: f32, thick: f32) -> Vec<(f32, f32)> {
    let round = (wide / 4.).min(high * 0.9);
    let middle = wide / 2.;
    let line = high * 0.5;
    let curve = |from: (f32, f32), by: (f32, f32), to: (f32, f32)| {
        (0..=8).map(move |step| {
            let t = step as f32 / 8.;
            let u = 1. - t;

            (
                u * u * from.0 + 2. * u * t * by.0 + t * t * to.0,
                u * u * from.1 + 2. * u * t * by.1 + t * t * to.1,
            )
        })
    };
    let half: Vec<(f32, f32)> = curve((0., high), (0., line), (round, line))
        .chain(curve((middle - round, line), (middle, line), (middle, 0.)))
        .collect();
    let back: Vec<(f32, f32)> = curve(
        (middle, thick * 0.9),
        (middle, line + thick),
        (middle - round, line + thick),
    )
    .chain(curve(
        (round, line + thick),
        (thick, line + thick),
        (thick * 0.3, high),
    ))
    .collect();
    let mirror = |points: &[(f32, f32)]| -> Vec<(f32, f32)> {
        points.iter().rev().map(|(x, y)| (wide - x, *y)).collect()
    };
    let mut points = half.clone();

    points.extend(mirror(&half));
    points.extend(mirror(&back));
    points.extend(back);
    points
}

fn beside(what: Over, over: bool, inner: &Row, style: Style) -> Option<Piece> {
    let size = style.size();
    let mut out = lay(inner, if over { style.cramp() } else { style })?;
    let thick = LINE * size;

    out.lean = 0.;
    out.letter = false;

    match (what, over) {
        (Over::Line, true) => {
            let y = -(out.high + thick * 3.);

            out.marks.push(rule(0., y, out.wide, thick));
            out.high += thick * 4.;
        }
        (Over::Line, false) => {
            out.marks
                .push(rule(0., out.deep + thick * 2., out.wide, thick));
            out.deep += thick * 4.;
        }
        (Over::Brace, over) => {
            let (high, room) = (0.32 * size, 0.1 * size);
            let points = brace(out.wide.max(0.6 * size), high, 0.07 * size);
            let points = points
                .into_iter()
                .map(|(x, y)| {
                    if over {
                        (x, y - out.high - room - high)
                    } else {
                        (x, out.deep + room + high - y)
                    }
                })
                .collect();

            out.marks.push(Mark::Shape(points));

            if over {
                out.high += room + high;
            } else {
                out.deep += room + high;
            }
        }
        (Over::Arrow, _) => {
            let y = -(out.high + 0.17 * size);
            let (wide, head) = (out.wide.max(0.5 * size), 0.1 * size);

            out.marks.push(rule(0., y - thick / 2., wide - head, thick));
            out.marks.push(Mark::Shape(arrow_head(wide, y, head)));
            out.high += 0.3 * size;
        }
    }

    Some(out)
}

fn arrow_head(end: f32, y: f32, half: f32) -> Vec<(f32, f32)> {
    vec![
        (end, y),
        (end - half * 2., y - half * 1.1),
        (end - half * 1.4, y),
        (end - half * 2., y + half * 1.1),
    ]
}

fn arrow(sign: char, over: &Row, under: &Row, style: Style) -> Option<Piece> {
    let size = style.size();
    let mut room = 0_f32;

    for words in [over, under] {
        room = room.max(lay(words, style.script(false))?.wide);
    }

    let (wide, thick) = ((room + 0.7 * size).max(1.4 * size), LINE * size);
    let (axis, head) = (-AXIS * size, 0.11 * size);
    let left = sign == '\u{2190}';
    let point = arrow_head(wide, axis, head)
        .into_iter()
        .map(|(x, y)| (if left { wide - x } else { x }, y))
        .collect();
    let base = Piece {
        wide,
        high: -axis + head,
        deep: 0.,
        marks: vec![
            rule(
                if left { head } else { 0. },
                axis - thick / 2.,
                wide - head,
                thick,
            ),
            Mark::Shape(point),
        ],
        ..Piece::default()
    };

    stacked(base, over, under, style)
}

fn grid(rows: &[Vec<Row>], columns: &Columns, small: bool, style: Style) -> Option<Piece> {
    let style = if small { style.script(false) } else { style };
    // Cells of a matrix are as large as text; those of aligned lines as in lines of their own.
    let inside = match columns {
        Columns::Set(_) if style.level == 0 && rows.iter().any(|row| row.len() > 1) => {
            Style { level: 1, ..style }
        }
        _ => style,
    };
    let size = style.size();
    let cells: Vec<Vec<Piece>> = rows
        .iter()
        .map(|row| row.iter().map(|cell| lay(cell, inside)).collect())
        .collect::<Option<_>>()?;
    let count = cells.iter().map(Vec::len).max().unwrap_or(0);
    let wide: Vec<f32> = (0..count)
        .map(|at| {
            cells
                .iter()
                .filter_map(|row| row.get(at))
                .fold(0_f32, |wide, cell| wide.max(cell.wide))
        })
        .collect();
    let gap = |before: usize| match columns {
        // Right and left meet at the `=`; the next pair is further.
        Columns::Pairs if before % 2 == 0 => between(Class::Ord, Class::Rel, false) * size,
        Columns::Pairs => 2. * size,
        Columns::Set(_) => (if small { 0.5 } else { 1. }) * size,
    };
    let starts: Vec<f32> = (0..count)
        .scan(0., |x, at| {
            let start = *x;

            *x += wide[at] + gap(at);
            Some(start)
        })
        .collect();
    // The least of a row: a line of text with some room.
    let (least_high, least_deep) = (0.84 * size, 0.36 * size);
    let mut lines = Vec::with_capacity(cells.len());
    let mut y = 0.;

    for (at, row) in cells.iter().enumerate() {
        let high = row
            .iter()
            .fold(least_high, |high, cell| high.max(cell.high));
        let deep = row
            .iter()
            .fold(least_deep, |deep, cell| deep.max(cell.deep));

        if at > 0 {
            y += if matches!(columns, Columns::Pairs) {
                0.3
            } else {
                0.08
            } * size;
        }

        y += high;
        lines.push(y);
        y += deep;
    }

    let up = y / 2. + AXIS * size;
    let mut out = Piece {
        wide: match (starts.last(), wide.last()) {
            (Some(start), Some(wide)) => start + wide,
            _ => 0.,
        },
        high: up,
        deep: y - up,
        ..Piece::default()
    };

    for (row, line) in cells.into_iter().zip(lines) {
        for (at, cell) in row.into_iter().enumerate() {
            let free = wide[at] - cell.wide;
            let side = match columns {
                Columns::Pairs if at % 2 == 0 => 'r',
                Columns::Pairs => 'l',
                Columns::Set(set) => set.chars().nth(at).or(set.chars().last()).unwrap_or('c'),
            };
            let x = starts[at]
                + match side {
                    'l' => 0.,
                    'r' => free,
                    _ => free / 2.,
                };

            put(&mut out.marks, cell, (x, line - up));
        }
    }

    Some(out)
}
