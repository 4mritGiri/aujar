//! The pages of an open PDF and what was done to them, without the window: `aujar_pdf` makes the
//! file of them.

use aujar_pdf::{
    Picture,
    edit::{Making, Mark, Page, Plan},
    read::Book,
};
use gpui::RenderImage;
use image::RgbaImage;
use std::{collections::BTreeSet, sync::Arc};

/// A sheet of A4 in points.
pub(super) const PAPER: (f32, f32) = (595.28, 841.89);
const STEPS: usize = 200;

pub(super) type Spot = (f32, f32);

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Sheet {
    pub page: Page,
    /// Before its turns.
    pub size: (f32, f32),
}

impl Sheet {
    pub fn empty() -> Self {
        Self {
            page: Page::default(),
            size: PAPER,
        }
    }

    /// As it is seen.
    pub fn seen(&self) -> (f32, f32) {
        if self.page.turn % 2 == 0 {
            self.size
        } else {
            (self.size.1, self.size.0)
        }
    }
}

/// A file whose pages are used.
#[derive(Clone)]
pub(super) struct Source {
    pub book: Arc<Book>,
    pub bytes: Arc<Vec<u8>>,
    pub password: String,
}

/// A picture that was put on a page, or is one.
#[derive(Clone)]
pub(super) struct Added {
    pub picture: Arc<RgbaImage>,
    pub shown: Arc<RenderImage>,
}

impl Added {
    pub fn new(picture: RgbaImage) -> Self {
        Self {
            shown: crate::snip::render_image(&picture),
            picture: Arc::new(picture),
        }
    }
}

#[derive(Default)]
pub(super) struct Sheets {
    pub sources: Vec<Source>,
    pub added: Vec<Added>,
    pub sheets: Vec<Sheet>,
    pub saved: Vec<Sheet>,
    pub past: Vec<Vec<Sheet>>,
    pub later: Vec<Vec<Sheet>>,
}

/// How far `at` is from the line between `a` and `b`, on a page of `size`.
fn apart(at: Spot, a: Spot, b: Spot, size: (f32, f32)) -> f32 {
    let on = |(x, y): Spot| (x * size.0, y * size.1);
    let (at, a, b) = (on(at), on(a), on(b));
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let long = dx * dx + dy * dy;
    let along = if long > 0. {
        (((at.0 - a.0) * dx + (at.1 - a.1) * dy) / long).clamp(0., 1.)
    } else {
        0.
    };

    (at.0 - a.0 - along * dx).hypot(at.1 - a.1 - along * dy)
}

/// `mark`, moved by a part of the page.
pub(super) fn moved(mark: &Mark, by: Spot) -> Mark {
    let mut mark = mark.clone();

    match &mut mark {
        Mark::Line { points, .. } => {
            for (x, y) in points {
                *x += by.0;
                *y += by.1;
            }
        }
        Mark::Picture { at, .. } => {
            at.0 += by.0;
            at.1 += by.1;
        }
    }

    mark
}

impl Sheets {
    /// All pages of the file added as `source`.
    pub fn pages_of(source: usize, book: &Book) -> Vec<Sheet> {
        book.sizes()
            .into_iter()
            .enumerate()
            .map(|(at, size)| Sheet {
                page: Page {
                    from: Some((source, at)),
                    ..Page::default()
                },
                size,
            })
            .collect()
    }

    pub fn is_changed(&self) -> bool {
        self.sheets != self.saved
    }

    pub fn can_undo(&self) -> bool {
        !self.past.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.later.is_empty()
    }

    /// Before something is changed.
    pub fn step(&mut self) {
        self.past.push(self.sheets.clone());
        self.later.clear();

        if self.past.len() > STEPS {
            self.past.remove(0);
        }
    }

    /// The last step changed nothing: there is nothing to undo.
    pub fn settle(&mut self) {
        if self.past.last() == Some(&self.sheets) {
            self.past.pop();
        }
    }

    pub fn undo(&mut self, again: bool) {
        let (from, to) = if again {
            (&mut self.later, &mut self.past)
        } else {
            (&mut self.past, &mut self.later)
        };

        if let Some(sheets) = from.pop() {
            to.push(std::mem::replace(&mut self.sheets, sheets));
        }
    }

    /// Turn a page by a quarter, with what was put on it.
    pub fn turn(&mut self, at: usize) {
        if at >= self.sheets.len() {
            return;
        }

        self.step();

        let (wide, high) = self.sheets[at].seen();
        let mut marks = std::mem::take(&mut self.sheets[at].page.marks);

        for mark in &mut marks {
            match mark {
                Mark::Line {
                    points, wide: line, ..
                } => {
                    for point in points {
                        *point = (1. - point.1, point.0);
                    }

                    *line *= wide / high;
                }
                Mark::Picture { picture, at } => {
                    if let Some(added) = self.added.get(*picture) {
                        let turned = image::imageops::rotate90(added.picture.as_ref());

                        self.added.push(Added::new(turned));
                        *picture = self.added.len() - 1;
                    }

                    *at = (1. - at.1 - at.3, at.0, at.3, at.2);
                }
            }
        }

        let page = &mut self.sheets[at].page;

        page.marks = marks;
        page.turn = (page.turn + 1) % 4;
    }

    pub fn swap(&mut self, at: usize, with: usize) {
        if at.max(with) < self.sheets.len() {
            self.step();
            self.sheets.swap(at, with);
        }
    }

    pub fn put_after(&mut self, at: usize, sheets: Vec<Sheet>) {
        if sheets.is_empty() {
            return;
        }

        self.step();

        let at = (at + 1).min(self.sheets.len());

        self.sheets.splice(at..at, sheets);
    }

    /// The last page stays: a PDF has at least one.
    pub fn remove(&mut self, at: usize) -> bool {
        let can = self.sheets.len() > 1 && at < self.sheets.len();

        if can {
            self.step();
            self.sheets.remove(at);
        }

        can
    }

    /// What was put on the page at `spot`, the topmost first; `reach` is how far beside a line
    /// still hits it, in points.
    pub fn hit(&self, at: usize, spot: Spot, reach: f32) -> Option<usize> {
        let sheet = self.sheets.get(at)?;
        let size = sheet.seen();

        sheet.page.marks.iter().rposition(|mark| match mark {
            Mark::Line { points, wide, .. } => {
                let reach = reach + wide * size.0 / 2.;

                match points.as_slice() {
                    [only] => apart(spot, *only, *only, size) <= reach,
                    points => points
                        .windows(2)
                        .any(|two| apart(spot, two[0], two[1], size) <= reach),
                }
            }
            Mark::Picture {
                at: (x, y, wide, high),
                ..
            } => (*x..=x + wide).contains(&spot.0) && (*y..=y + high).contains(&spot.1),
        })
    }

    /// Add a picture; returns its number.
    pub fn add(&mut self, picture: RgbaImage) -> usize {
        self.added.push(Added::new(picture));
        self.added.len() - 1
    }

    /// The picture `number` as a page as large as a sheet of paper, as in `aujar_pdf::edit`.
    pub fn picture_page(&self, number: usize) -> Option<Sheet> {
        let (wide, high) = self.added.get(number)?.picture.dimensions();
        let (wide, high) = (wide as f32, high as f32);
        let most = if wide > high {
            (PAPER.1, PAPER.0)
        } else {
            PAPER
        };
        let scale = (most.0 / wide).min(most.1 / high);

        Some(Sheet {
            page: Page {
                picture: Some(number),
                ..Page::default()
            },
            size: (wide * scale, high * scale),
        })
    }

    /// The new file. It takes a while: ask for it here and do the work elsewhere.
    pub fn making(&self) -> impl FnOnce() -> Result<Vec<u8>, String> + Send + 'static {
        let mut pages: Vec<Page> = self.sheets.iter().map(|sheet| sheet.page.clone()).collect();
        // Only those that are still somewhere.
        let used: BTreeSet<usize> = pages
            .iter()
            .flat_map(|page| {
                page.picture
                    .into_iter()
                    .chain(page.marks.iter().filter_map(|mark| match mark {
                        Mark::Picture { picture, .. } => Some(*picture),
                        Mark::Line { .. } => None,
                    }))
            })
            .collect();
        let new = |old: usize| used.range(..old).count();

        for page in &mut pages {
            page.picture = page.picture.map(new);

            for mark in &mut page.marks {
                if let Mark::Picture { picture, .. } = mark {
                    *picture = new(*picture);
                }
            }
        }

        let added: Vec<Arc<RgbaImage>> = used
            .iter()
            .filter_map(|at| Some(self.added.get(*at)?.picture.clone()))
            .collect();
        let sources = self.sources.clone();

        move || {
            let mut making = Making::new();
            let wrong = |fault: aujar_pdf::Fault| fault.to_string();

            for source in &sources {
                making
                    .add_file(&source.bytes, &source.password)
                    .map_err(wrong)?;
            }

            for picture in added {
                add(&mut making, &picture).map_err(wrong)?;
            }

            making
                .finish(&Plan {
                    pages,
                    ..Plan::default()
                })
                .map_err(wrong)
        }
    }
}

/// Photos as JPEG, which is far smaller; what one can see through as it is.
fn add(making: &mut Making, picture: &RgbaImage) -> aujar_pdf::Result<usize> {
    if picture.pixels().all(|dot| dot.0[3] == 255) {
        let mut bytes = Vec::new();
        let encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, 90);
        let solid = image::DynamicImage::ImageRgba8(picture.clone()).to_rgb8();

        if solid.write_with_encoder(encoder).is_ok() {
            return making.add_jpeg(bytes);
        }
    }

    let (wide, high) = picture.dimensions();
    let picture = Picture::new(wide as usize, high as usize, picture.as_raw().clone())
        .ok_or(aujar_pdf::Fault::Picture)?;

    making.add_picture(&picture)
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    fn line(points: Vec<Spot>) -> Mark {
        Mark::Line {
            color: "#1e1e1e".to_owned(),
            wide: 0.01,
            solid: 1.,
            points,
        }
    }

    fn sheets(count: usize) -> Sheets {
        let sheets = vec![Sheet::empty(); count];

        Sheets {
            saved: sheets.clone(),
            sheets,
            ..Sheets::default()
        }
    }

    #[test]
    fn what_is_on_a_page_turns_with_it() {
        let mut pdf = sheets(1);
        let picture = pdf.add(RgbaImage::new(20, 10));

        pdf.sheets[0].page.marks = vec![
            line(vec![(0.1, 0.2), (0.5, 0.2)]),
            Mark::Picture {
                picture,
                at: (0.1, 0.2, 0.4, 0.1),
            },
        ];

        let before = pdf.sheets.clone();

        pdf.turn(0);
        assert_eq!(pdf.sheets[0].seen(), (PAPER.1, PAPER.0));

        let Mark::Picture { picture, at } = &pdf.sheets[0].page.marks[1] else {
            panic!("a picture");
        };

        assert_eq!(pdf.added[*picture].picture.dimensions(), (10, 20));
        assert!((at.0 - 0.7).abs() < 1e-5 && (at.3 - 0.4).abs() < 1e-5);

        for _ in 0..3 {
            pdf.turn(0);
        }

        let Mark::Line { points, wide, .. } = &pdf.sheets[0].page.marks[0] else {
            panic!("a line");
        };

        assert!((points[1].0 - 0.5).abs() < 1e-5 && (points[1].1 - 0.2).abs() < 1e-5);
        assert!((wide - 0.01).abs() < 1e-5);

        for _ in 0..4 {
            pdf.undo(false);
        }

        assert_eq!(pdf.sheets, before);
        assert!(pdf.can_redo() && !pdf.can_undo());
    }

    #[test]
    fn only_what_is_there_is_hit() {
        let mut pdf = sheets(1);

        pdf.sheets[0].page.marks = vec![
            line(vec![(0.1, 0.5), (0.9, 0.5)]),
            Mark::Picture {
                picture: 0,
                at: (0.4, 0.4, 0.2, 0.2),
            },
        ];

        assert_eq!(pdf.hit(0, (0.5, 0.5), 4.), Some(1));
        assert_eq!(pdf.hit(0, (0.2, 0.503), 4.), Some(0));
        assert_eq!(pdf.hit(0, (0.2, 0.6), 4.), None);
    }

    #[test]
    fn a_step_that_changed_nothing_is_none() {
        let mut pdf = sheets(2);

        pdf.step();
        pdf.settle();
        assert!(!pdf.can_undo());
        assert!(pdf.remove(1) && !pdf.remove(0));
        assert!(pdf.is_changed());
        pdf.undo(false);
        assert!(!pdf.is_changed());
    }

    #[test]
    fn a_file_is_made_and_read_again() {
        let mut pdf = sheets(1);

        // One that is not used any more, and a photo as a page.
        pdf.add(RgbaImage::new(5, 5));

        let photo = pdf.add(RgbaImage::from_pixel(
            40,
            30,
            image::Rgba([200, 20, 20, 255]),
        ));
        let page = pdf.picture_page(photo).unwrap();

        assert!(page.size.0 > page.size.1);
        pdf.put_after(0, vec![page]);
        pdf.sheets[0].page.marks.push(line(vec![(0.2, 0.2)]));

        let made = pdf.making()().unwrap();
        let book = Book::open(made, "").unwrap();
        let picture = book.draw(1, 100.).unwrap();
        let middle = (picture.high / 2 * picture.wide + picture.wide / 2) * 4;

        assert_eq!(book.sizes().len(), 2);
        assert!(picture.dots[middle] > 150 && picture.dots[middle + 1] < 80);
    }
}

// endregion: --- Tests
