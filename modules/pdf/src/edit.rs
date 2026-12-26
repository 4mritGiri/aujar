//! Changing PDFs and making new ones: pages in another order, turned or taken away, pages of
//! other files, pictures as pages, and drawing on pages. What is not touched stays as it is.

use crate::{Fault, Result};
use lopdf::{Dictionary, Document, LoadOptions, Object, ObjectId, Stream, dictionary};
use serde::Deserialize;
use std::{collections::HashSet, fmt::Write as _, io::Write as _};

/// A sheet of A4 in points.
const SHEET: (f32, f32) = (595.28, 841.89);
/// How deep a page may be in the tree of pages.
const DEEP: usize = 64;
/// A font in which nothing is seen. From Tesseract, Apache-2.0.
const NO_GLYPHS: &[u8] = include_bytes!("../assets/no-glyphs.ttf");

/// The new file, page after page.
#[derive(Debug, Default, Deserialize)]
pub struct Plan {
    #[serde(default)]
    pub title: String,
    pub pages: Vec<Page>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Page {
    /// The file it is from, and the page there, both from 0.
    pub from: Option<(usize, usize)>,
    /// Or a picture as large as the page.
    pub picture: Option<usize>,
    /// Quarters to the right, on top of how it was.
    pub turn: i64,
    pub marks: Vec<Mark>,
    /// The words of a picture, which are not seen but can be searched and copied.
    pub words: Vec<Said>,
}

/// A word, and its left, top, width and height.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Said(pub String, pub [f32; 4]);

/// Something on a page. Places are parts of its width and height as it is shown, from the top
/// left; so is the width of a line, of the page's width.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mark {
    Line {
        color: String,
        wide: f32,
        /// How solid it is. Less than 1 is a highlighter: the text stays black.
        solid: f32,
        points: Vec<(f32, f32)>,
    },
    Picture {
        picture: usize,
        /// Left, top, width, height.
        at: (f32, f32, f32, f32),
    },
}

struct Kept {
    id: ObjectId,
    wide: f32,
    high: f32,
}

/// A file in the making.
pub struct Making {
    file: Document,
    /// The pages of each file that was added.
    sources: Vec<Vec<ObjectId>>,
    pictures: Vec<Kept>,
    /// The font of the words that are not seen, once there are some.
    font: Option<ObjectId>,
}

impl Default for Making {
    fn default() -> Self {
        Self::new()
    }
}

fn damaged(_: lopdf::Error) -> Fault {
    Fault::Damaged
}

impl Making {
    pub fn new() -> Self {
        Self {
            file: Document::with_version("1.7"),
            sources: Vec::new(),
            pictures: Vec::new(),
            font: None,
        }
    }

    /// Take the pages of a file along. The first one also gives its other parts, such as its
    /// title and forms.
    pub fn add_file(&mut self, bytes: &[u8], password: &str) -> Result<usize> {
        let mut file = Document::load_mem_with_options(bytes, LoadOptions::with_password(password))
            .or_else(|_| Document::load_mem(bytes))
            .map_err(damaged)?;

        if file.is_encrypted() {
            file.decrypt(password).map_err(|_| Fault::Password)?;
        }

        let first = self.sources.is_empty() && self.pictures.is_empty();

        if !first {
            file.renumber_objects_with(self.file.max_id + 1);
        }

        // What a page has from the parts of the tree over it, it gets itself.
        let pages: Vec<ObjectId> = file.get_pages().into_values().collect();

        for id in &pages {
            for key in [&b"Resources"[..], b"MediaBox", b"CropBox", b"Rotate"] {
                if let Some(value) = inherited(&file, *id, key) {
                    file.get_dictionary_mut(*id)
                        .map_err(damaged)?
                        .set(key, value);
                }
            }
        }

        if first {
            self.file = file;
        } else {
            self.file.max_id = self.file.max_id.max(file.max_id);
            self.file.objects.extend(file.objects);
        }

        self.sources.push(pages);
        Ok(self.sources.len() - 1)
    }

    pub fn add_jpeg(&mut self, bytes: Vec<u8>) -> Result<usize> {
        let (wide, high, colors) = jpeg_size(&bytes).ok_or(Fault::Picture)?;
        let space = match colors {
            1 => "DeviceGray",
            3 => "DeviceRGB",
            _ => return Err(Fault::Picture),
        };
        let id = self.file.add_object(Stream::new(
            dictionary! {
                "Type" => "XObject",
                "Subtype" => "Image",
                "Width" => i64::from(wide),
                "Height" => i64::from(high),
                "ColorSpace" => space,
                "BitsPerComponent" => 8,
                "Filter" => "DCTDecode",
            },
            bytes,
        ));

        Ok(self.keep(id, f32::from(wide), f32::from(high)))
    }

    /// A picture that can be see-through, such as words or a signature.
    pub fn add_picture(&mut self, picture: &crate::Picture) -> Result<usize> {
        let size = (picture.wide as i64, picture.high as i64);
        let image = |space: &str| {
            dictionary! {
                "Type" => "XObject",
                "Subtype" => "Image",
                "Width" => size.0,
                "Height" => size.1,
                "ColorSpace" => space,
                "BitsPerComponent" => 8,
                "Filter" => "FlateDecode",
            }
        };
        let solid: Vec<u8> = picture.dots.iter().skip(3).step_by(4).copied().collect();
        let colors: Vec<u8> = picture
            .dots
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|dot| [dot[0], dot[1], dot[2]])
            .collect();
        let mask = self
            .file
            .add_object(Stream::new(image("DeviceGray"), packed(&solid)?));
        let mut about = image("DeviceRGB");

        about.set("SMask", mask);

        let id = self.file.add_object(Stream::new(about, packed(&colors)?));

        Ok(self.keep(id, picture.wide as f32, picture.high as f32))
    }

    fn keep(&mut self, id: ObjectId, wide: f32, high: f32) -> usize {
        self.pictures.push(Kept { id, wide, high });
        self.pictures.len() - 1
    }

    /// Put it together.
    pub fn finish(mut self, plan: &Plan) -> Result<Vec<u8>> {
        if plan.pages.is_empty() {
            return Err(Fault::NoPage);
        }

        let tree = self.file.new_object_id();
        let mut pages = Vec::new();
        let mut used = HashSet::new();

        for page in &plan.pages {
            let id = match (page.from, page.picture) {
                (Some((source, at)), _) => {
                    let id = *self
                        .sources
                        .get(source)
                        .and_then(|pages| pages.get(at))
                        .ok_or(Fault::NoPage)?;

                    if used.insert(id) {
                        id
                    } else {
                        let copy = self.file.get_dictionary(id).map_err(damaged)?.clone();

                        self.file.add_object(copy)
                    }
                }
                (None, Some(picture)) => self.page_of(picture)?,
                // An empty sheet.
                (None, None) => self.sheet(SHEET.0, SHEET.1),
            };

            self.draw_on(id, page)?;
            self.file
                .get_dictionary_mut(id)
                .map_err(damaged)?
                .set("Parent", tree);
            pages.push(Object::Reference(id));
        }

        self.file.set_object(
            tree,
            dictionary! {
                "Type" => "Pages",
                "Count" => pages.len() as i64,
                "Kids" => pages,
            },
        );

        let left_out: Vec<ObjectId> = self
            .sources
            .iter()
            .flatten()
            .filter(|id| !used.contains(id))
            .copied()
            .collect();

        // Not only out of sight: what was on them is not in the file any more.
        for id in left_out {
            self.file.delete_object(id);
        }

        match self.file.catalog_mut() {
            Ok(catalog) => catalog.set("Pages", tree),
            Err(_) => {
                let catalog = self.file.add_object(dictionary! {
                    "Type" => "Catalog",
                    "Pages" => tree,
                });

                self.file.trailer.set("Root", catalog);
            }
        }

        if !plan.title.is_empty() {
            let about = dictionary! {
                "Title" => lopdf::text_string(&plan.title),
                "Producer" => lopdf::text_string("Aujar"),
            };
            let about = self.file.add_object(about);

            self.file.trailer.set("Info", about);
        }

        self.file.prune_objects();

        let mut out = Vec::new();

        self.file
            .save_to(&mut out)
            .map_err(|fault| Fault::Write(fault.to_string()))?;
        Ok(out)
    }

    fn sheet(&mut self, wide: f32, high: f32) -> ObjectId {
        self.file.add_object(dictionary! {
            "Type" => "Page",
            "MediaBox" => vec![0.into(), 0.into(), wide.into(), high.into()],
            "Resources" => Dictionary::new(),
        })
    }

    /// A page as large as a sheet of paper, in the shape of the picture.
    fn page_of(&mut self, picture: usize) -> Result<ObjectId> {
        let kept = self.pictures.get(picture).ok_or(Fault::Picture)?;
        let lies = kept.wide > kept.high;
        let most = if lies { (SHEET.1, SHEET.0) } else { SHEET };
        let scale = (most.0 / kept.wide).min(most.1 / kept.high);
        let id = self.sheet(kept.wide * scale, kept.high * scale);
        let whole = Page {
            marks: vec![Mark::Picture {
                picture,
                at: (0.0, 0.0, 1.0, 1.0),
            }],
            ..Page::default()
        };

        self.draw_on(id, &whole)?;
        Ok(id)
    }

    /// Its letters are the numbers of Unicode, half as wide as they are high.
    fn font(&mut self) -> Result<ObjectId> {
        if let Some(font) = self.font {
            return Ok(font);
        }

        let packed_stream = |bytes: &[u8]| -> Result<Stream> {
            Ok(Stream::new(
                dictionary! { "Filter" => "FlateDecode" },
                packed(bytes)?,
            ))
        };
        let mut file = packed_stream(NO_GLYPHS)?;

        file.dict.set("Length1", NO_GLYPHS.len() as i64);

        let file = self.file.add_object(file);
        // Every letter is the one empty glyph.
        let glyphs = self
            .file
            .add_object(packed_stream(&[0, 1].repeat(0x1_0000))?);
        let letters = self.file.add_object(packed_stream(
            b"/CIDInit /ProcSet findresource begin 12 dict begin begincmap /CIDSystemInfo \
              << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def /CMapName \
              /Adobe-Identity-UCS def /CMapType 2 def\n1 begincodespacerange\n<0000> <FFFF>\n\
              endcodespacerange\n1 beginbfrange\n<0000> <FFFF> <0000>\nendbfrange\nendcmap \
              CMapName currentdict /CMap defineresource pop end end",
        )?);
        let about = self.file.add_object(dictionary! {
            "Type" => "FontDescriptor",
            "FontName" => "GlyphLessFont",
            "Flags" => 5,
            "FontBBox" => vec![0.into(), 0.into(), 500.into(), 1000.into()],
            "ItalicAngle" => 0,
            "Ascent" => 1000,
            "Descent" => -1,
            "CapHeight" => 1000,
            "StemV" => 80,
            "FontFile2" => file,
        });
        let under = self.file.add_object(dictionary! {
            "Type" => "Font",
            "Subtype" => "CIDFontType2",
            "BaseFont" => "GlyphLessFont",
            "CIDSystemInfo" => dictionary! {
                "Registry" => Object::string_literal("Adobe"),
                "Ordering" => Object::string_literal("Identity"),
                "Supplement" => 0,
            },
            "FontDescriptor" => about,
            "CIDToGIDMap" => glyphs,
            "DW" => 500,
        });
        let font = self.file.add_object(dictionary! {
            "Type" => "Font",
            "Subtype" => "Type0",
            "BaseFont" => "GlyphLessFont",
            "Encoding" => "Identity-H",
            "DescendantFonts" => vec![Object::Reference(under)],
            "ToUnicode" => letters,
        });

        self.font = Some(font);
        Ok(font)
    }

    fn draw_on(&mut self, id: ObjectId, page: &Page) -> Result<()> {
        let about = self.file.get_dictionary(id).map_err(damaged)?;
        let turned = (about
            .get(b"Rotate")
            .and_then(Object::as_i64)
            .unwrap_or_default()
            / 90
            + page.turn)
            .rem_euclid(4);
        let area = area(&self.file, about);

        if page.turn != 0 {
            self.file
                .get_dictionary_mut(id)
                .map_err(damaged)?
                .set("Rotate", turned * 90);
        }

        if page.marks.is_empty() && page.words.is_empty() {
            return Ok(());
        }

        let place = Place { area, turned };
        // What the page did to the drawing is taken back first.
        let mut drawing = String::from("\nQ\n");
        let mut pictures = Vec::new();
        let mut looks = Vec::new();

        for mark in &page.marks {
            match mark {
                Mark::Line {
                    color,
                    wide,
                    solid,
                    points,
                } => {
                    let Some((first, rest)) = points.split_first() else {
                        continue;
                    };
                    let solid = solid.clamp(0.0, 1.0);
                    let look = looks
                        .iter()
                        .position(|known| *known == solid)
                        .unwrap_or_else(|| {
                            looks.push(solid);
                            looks.len() - 1
                        });
                    let [red, green, blue] = color_of(color).ok_or(Fault::Picture)?;
                    let (x, y) = place.of(*first);
                    let _ = write!(
                        drawing,
                        "q /AujarG{look} gs {red:.3} {green:.3} {blue:.3} RG {:.3} w 1 J 1 j \
                         {x:.2} {y:.2} m",
                        wide * place.shown().0
                    );

                    // A point alone is a dot.
                    for point in if rest.is_empty() { points } else { rest } {
                        let (x, y) = place.of(*point);
                        let _ = write!(drawing, " {x:.2} {y:.2} l");
                    }

                    drawing.push_str(" S Q\n");
                }
                Mark::Picture {
                    picture,
                    at: (x, y, wide, high),
                } => {
                    let kept = self.pictures.get(*picture).ok_or(Fault::Picture)?;
                    let start = place.of((*x, y + high));
                    let right = place.of((x + wide, y + high));
                    let up = place.of((*x, *y));
                    let _ = writeln!(
                        drawing,
                        "q {:.4} {:.4} {:.4} {:.4} {:.4} {:.4} cm /AujarP{picture} Do Q",
                        right.0 - start.0,
                        right.1 - start.1,
                        up.0 - start.0,
                        up.1 - start.1,
                        start.0,
                        start.1,
                    );
                    pictures.push((format!("AujarP{picture}"), kept.id));
                }
            }
        }

        let font = if page.words.is_empty() {
            None
        } else {
            write_words(&mut drawing, &page.words, &place);
            Some(self.font()?)
        };
        let before = self
            .file
            .add_object(Stream::new(Dictionary::new(), b"q\n".to_vec()));
        let after = Stream::new(
            dictionary! { "Filter" => "FlateDecode" },
            packed(drawing.as_bytes())?,
        );
        let after = self.file.add_object(after);
        let about = self.file.get_dictionary(id).map_err(damaged)?;
        let mut contents = vec![Object::Reference(before)];

        contents.extend(streams(&self.file, about.get(b"Contents").ok()));
        contents.push(Object::Reference(after));

        // Several pages may share theirs: this one gets its own.
        let part = |of: &Dictionary, key: &[u8]| {
            of.get(key)
                .and_then(|value| self.file.dereference(value))
                .and_then(|(_, value)| value.as_dict())
                .cloned()
                .unwrap_or_default()
        };
        let mut resources = part(about, b"Resources");
        let mut objects = part(&resources, b"XObject");
        let mut states = part(&resources, b"ExtGState");
        let mut fonts = part(&resources, b"Font");

        for (name, id) in pictures {
            objects.set(name, id);
        }

        for (at, solid) in looks.into_iter().enumerate() {
            let mut state = dictionary! { "Type" => "ExtGState", "CA" => solid, "ca" => solid };

            if solid < 1.0 {
                state.set("BM", "Multiply");
            }

            states.set(format!("AujarG{at}"), state);
        }

        if let Some(font) = font {
            fonts.set("AujarF", font);
            resources.set("Font", fonts);
        }

        resources.set("XObject", objects);
        resources.set("ExtGState", states);

        let about = self.file.get_dictionary_mut(id).map_err(damaged)?;

        about.set("Contents", contents);
        about.set("Resources", resources);
        Ok(())
    }
}

/// Each word as wide as it is on the picture under it.
fn write_words(drawing: &mut String, words: &[Said], place: &Place) {
    drawing.push_str("BT 3 Tr\n");

    for Said(text, [x, y, wide, high]) in words {
        let letters: Vec<u16> = text.encode_utf16().collect();
        let start = place.of((*x, y + high));
        let right = place.of((x + wide, y + high));
        let up = place.of((*x, *y));
        // As parts of a letter that is one high and half as wide.
        let across = letters.len() as f32 * 0.5;

        if letters.is_empty() || *wide <= 0.0 || *high <= 0.0 {
            continue;
        }

        let _ = write!(
            drawing,
            "/AujarF 1 Tf {:.4} {:.4} {:.4} {:.4} {:.3} {:.3} Tm <",
            (right.0 - start.0) / across,
            (right.1 - start.1) / across,
            up.0 - start.0,
            up.1 - start.1,
            start.0,
            start.1,
        );

        // With a space, so that words stay apart when they are copied.
        for letter in letters.iter().chain(&[0x20]) {
            let _ = write!(drawing, "{letter:04X}");
        }

        drawing.push_str("> Tj\n");
    }

    drawing.push_str("ET\n");
}

/// What `id` has for `key`, or the parts of the tree over it.
fn inherited(file: &Document, id: ObjectId, key: &[u8]) -> Option<Object> {
    let mut about = file.get_dictionary(id).ok()?;

    for _ in 0..DEEP {
        if let Ok(value) = about.get(key) {
            return Some(value.clone());
        }

        about = file
            .get_dictionary(about.get(b"Parent").ok()?.as_reference().ok()?)
            .ok()?;
    }

    None
}

fn streams(file: &Document, contents: Option<&Object>) -> Vec<Object> {
    match contents {
        Some(Object::Array(many)) => many.clone(),
        Some(Object::Reference(id)) => match file.get_object(*id) {
            Ok(Object::Array(many)) => many.clone(),
            Ok(_) => vec![Object::Reference(*id)],
            Err(_) => Vec::new(),
        },
        _ => Vec::new(),
    }
}

/// The part of the page that is shown: left, bottom, right, top.
fn area(file: &Document, page: &Dictionary) -> [f32; 4] {
    let read = |key: &[u8]| -> Option<[f32; 4]> {
        let (_, value) = file.dereference(page.get(key).ok()?).ok()?;
        let sides: Vec<f32> = value
            .as_array()
            .ok()?
            .iter()
            .filter_map(|side| file.dereference(side).ok()?.1.as_float().ok())
            .collect();
        let [a, b, c, d] = <[f32; 4]>::try_from(sides).ok()?;
        let sides = [a.min(c), b.min(d), a.max(c), b.max(d)];

        (sides[2] > sides[0] && sides[3] > sides[1]).then_some(sides)
    };
    let sheet = read(b"MediaBox").unwrap_or([0.0, 0.0, 612.0, 792.0]);
    let Some(cut) = read(b"CropBox") else {
        return sheet;
    };
    let both = [
        cut[0].max(sheet[0]),
        cut[1].max(sheet[1]),
        cut[2].min(sheet[2]),
        cut[3].min(sheet[3]),
    ];

    if both[2] > both[0] && both[3] > both[1] {
        both
    } else {
        sheet
    }
}

/// From a page as it is shown to where that is in the file.
struct Place {
    area: [f32; 4],
    turned: i64,
}

impl Place {
    fn of(&self, (x, y): (f32, f32)) -> (f32, f32) {
        let [left, bottom, right, top] = self.area;
        let (wide, high) = (right - left, top - bottom);

        match self.turned {
            1 => (left + y * wide, bottom + x * high),
            2 => (right - x * wide, bottom + y * high),
            3 => (right - y * wide, top - x * high),
            _ => (left + x * wide, top - y * high),
        }
    }

    fn shown(&self) -> (f32, f32) {
        let [left, bottom, right, top] = self.area;

        if self.turned % 2 == 0 {
            (right - left, top - bottom)
        } else {
            (top - bottom, right - left)
        }
    }
}

/// `#rrggbb`.
fn color_of(text: &str) -> Option<[f32; 3]> {
    let number =
        u32::from_str_radix(text.strip_prefix('#').filter(|hex| hex.len() == 6)?, 16).ok()?;

    Some([16, 8, 0].map(|by| ((number >> by) & 0xff) as f32 / 255.0))
}

fn packed(bytes: &[u8]) -> Result<Vec<u8>> {
    let mut out = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());

    out.write_all(bytes)
        .and_then(|()| out.finish())
        .map_err(|fault| Fault::Write(fault.to_string()))
}

/// Its width, its height and how many colors it has.
fn jpeg_size(bytes: &[u8]) -> Option<(u16, u16, u8)> {
    let mut rest = bytes.strip_prefix(&[0xff, 0xd8])?;

    loop {
        let [0xff, kind, high, low, ..] = *rest else {
            return None;
        };

        if kind == 0xff {
            rest = &rest[1..];
            continue;
        }

        let part = rest.get(2..2 + usize::from(u16::from_be_bytes([high, low])))?;

        // Start of frame, but not the tables that are numbered among them.
        if matches!(kind, 0xc0..=0xcf) && !matches!(kind, 0xc4 | 0xc8 | 0xcc) {
            let number = |at: usize| Some(u16::from_be_bytes([*part.get(at)?, *part.get(at + 1)?]));

            return Some((number(5)?, number(3)?, *part.get(7)?))
                .filter(|(wide, high, _)| *wide > 0 && *high > 0);
        }

        rest = &rest[2 + part.len()..];
    }
}

// region:    --- Tests

#[cfg(test)]
#[path = "edit_tests.rs"]
mod tests;

// endregion: --- Tests
