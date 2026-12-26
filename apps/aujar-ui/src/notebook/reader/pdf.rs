//! A PDF on the screen: its pages under each other, drawn while they are in sight, and the tools to
//! draw, write and put pictures on them.

use super::{
    super::{Confirm, Notebook, cards::Popup},
    Origin, Reader, Shown, ask_name, guarded, modified, replace,
    sheets::{Added, Sheet, Sheets, Source, Spot, moved},
    stem,
};
use crate::{snip::render_image, text_area::TextArea, theme::rounded_px};
use aujar_pdf::{edit::Mark, read::Book};
use aujar_vault::notes::files;
use gpui::{
    AnyElement, App, Bounds, Context, CursorStyle, Entity, Focusable, FontWeight, ImageSource,
    MouseButton, MouseDownEvent, MouseMoveEvent, PathBuilder, Pixels, Point, RenderImage,
    ScrollDelta, ScrollEvent, ScrollHandle, SharedString, Window, canvas, div, fill, img, point,
    prelude::*, px, rgb, rgba, size,
};
use image::RgbaImage;
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::Arc,
};

const INKS: [(&str, u32); 4] = [
    ("Black", 0x1e1e1e),
    ("Red", 0xe03131),
    ("Blue", 0x1971c2),
    ("Green", 0x2f9e44),
];
/// How wide lines are, as a part of the page's width, and how solid.
const PEN: (f32, f32) = (0.0035, 1.);
const MARKER: (f32, f32) = (0.026, 0.45);
const YELLOW: &str = "#ffe100";
/// Between pages, and around them.
const GAP: f32 = 16.;
/// The widest a page is by itself.
const WIDEST: f32 = 860.;
const ZOOM: std::ops::RangeInclusive<f32> = 0.25..=5.;
/// Dots a page is drawn wide at most.
const DOTS: f32 = 3200.;
/// Pages drawn at the same time.
const DRAWING: usize = 3;
/// The letters written on a page, in points, and how many dots each point has.
const LETTERS: f32 = 14.;
const SHARP: f32 = 4.;
/// The long side of a picture put on a page.
const PHOTO: u32 = 2400;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Tool {
    #[default]
    Hand,
    Pen,
    Marker,
    Words,
    Move,
    Rubber,
}

const TOOLS: [(Tool, &str, &str); 6] = [
    (Tool::Hand, "icons/hand.svg", "Move the pages"),
    (Tool::Pen, "icons/pen.svg", "Pen"),
    (Tool::Marker, "icons/highlighter.svg", "Highlighter"),
    (Tool::Words, "icons/type.svg", "Write"),
    (Tool::Move, "icons/move.svg", "Move what was added"),
    (Tool::Rubber, "icons/eraser.svg", "Eraser"),
];

/// What the mouse does while it is held down.
enum Hold {
    Pan {
        from: Point<Pixels>,
        offset: Point<Pixels>,
    },
    Line(usize),
    Rub(usize),
    Shift {
        sheet: usize,
        mark: usize,
        from: Spot,
        was: Mark,
    },
}

/// Words being written on a page.
struct Typing {
    sheet: usize,
    at: Spot,
    area: Entity<TextArea>,
}

/// What a page looks like without its marks: its file and place there, or its picture; and turns.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Of {
    Page(usize, usize),
    Picture(usize),
}

type Key = (Of, i64);

struct Drawn {
    /// None when it could not be drawn.
    image: Option<Arc<RenderImage>>,
    wide: u32,
}

/// Where a page is, from the top left of all of them.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Lies {
    left: f32,
    top: f32,
    wide: f32,
    high: f32,
}

pub(super) struct Pdf {
    pub(super) sheets: Sheets,
    pub(super) scroll: ScrollHandle,
    zoom: f32,
    editing: bool,
    tool: Tool,
    ink: u32,
    hold: Option<Hold>,
    typing: Option<Typing>,
    drawn: HashMap<Key, Drawn>,
    asked: HashSet<Key>,
}

fn key_of(sheet: &Sheet) -> Option<Key> {
    let of = match (sheet.page.from, sheet.page.picture) {
        (Some((file, at)), _) => Of::Page(file, at),
        (None, Some(picture)) => Of::Picture(picture),
        (None, None) => return None,
    };

    Some((of, sheet.page.turn))
}

fn turned(picture: RgbaImage, turn: i64) -> RgbaImage {
    match turn {
        1 => image::imageops::rotate90(&picture),
        2 => image::imageops::rotate180(&picture),
        3 => image::imageops::rotate270(&picture),
        _ => picture,
    }
}

/// Where the pages are in `room`, and how large all of them together.
fn lie(sheets: &[Sheet], room: (f32, f32), zoom: f32) -> (Vec<Lies>, (f32, f32)) {
    let widest = sheets.iter().map(|sheet| sheet.seen().0).fold(1., f32::max);
    let scale = (room.0 - 2. * GAP).clamp(80., WIDEST) / widest * zoom;
    let across = (widest * scale + 2. * GAP).max(room.0);
    let mut top = GAP;
    let all = sheets
        .iter()
        .map(|sheet| {
            let (wide, high) = sheet.seen();
            let (wide, high) = (wide * scale, high * scale);
            let lies = Lies {
                left: (across - wide) / 2.,
                top,
                wide,
                high,
            };

            top += high + GAP;
            lies
        })
        .collect();

    // Room for the tools under the last one.
    (all, (across, top + 60.))
}

/// The photo at `path` the right way up, no larger than it has to be.
fn photo(path: &Path) -> Result<RgbaImage, String> {
    use image::ImageDecoder as _;

    if path
        .extension()
        .is_some_and(|ending| crate::thumbs::is_svg(&ending.to_string_lossy()))
    {
        return std::fs::read_to_string(path)
            .ok()
            .and_then(|svg| crate::thumbs::svg_to_picture(&svg, 2.))
            .ok_or_else(|| "it is no picture".to_owned());
    }

    let wrong = |error: image::ImageError| error.to_string();
    let mut decoder = image::ImageReader::open(path)
        .and_then(|reader| reader.with_guessed_format())
        .map_err(|error| error.to_string())?
        .into_decoder()
        .map_err(wrong)?;
    let way = decoder.orientation().map_err(wrong)?;
    let mut picture = image::DynamicImage::from_decoder(decoder).map_err(wrong)?;

    picture.apply_orientation(way);

    if picture.width().max(picture.height()) > PHOTO {
        picture = picture.resize(PHOTO, PHOTO, image::imageops::FilterType::Triangle);
    }

    Ok(picture.to_rgba8())
}

/// `text` as a picture with nothing around it, [`SHARP`] dots a point.
fn words(text: &str, ink: u32) -> Option<RgbaImage> {
    let lines: Vec<&str> = text.trim_end().lines().collect();
    let longest = lines.iter().map(|line| line.chars().count()).max()?;
    let line = LETTERS * 1.45;
    // Wider than any letter: what is not used is cut off.
    let wide = (longest as f32 * LETTERS * 1.3 + 40.).min(2000.);
    let high = lines.len() as f32 * line + LETTERS;
    let rows: String = lines
        .iter()
        .enumerate()
        .map(|(at, words)| {
            format!(
                "<text x='10' y='{}' xml:space='preserve'>{}</text>",
                (at + 1) as f32 * line,
                aujar_vault::notes::html::escape(words)
            )
        })
        .collect();
    let svg = format!(
        "<svg xmlns='http://www.w3.org/2000/svg' width='{wide}' height='{high}' \
         font-family='sans-serif' font-size='{LETTERS}' fill='#{ink:06x}'>{rows}</svg>"
    );
    let picture = crate::thumbs::svg_to_picture(&svg, SHARP)?;
    let (mut left, mut top, mut right, mut bottom) = (u32::MAX, u32::MAX, 0, 0);

    for (x, y, dot) in picture.enumerate_pixels() {
        if dot.0[3] > 0 {
            left = left.min(x);
            top = top.min(y);
            right = right.max(x);
            bottom = bottom.max(y);
        }
    }

    (left <= right).then(|| {
        image::imageops::crop_imm(&picture, left, top, right - left + 1, bottom - top + 1)
            .to_image()
    })
}

fn color_of(text: &str, solid: f32) -> gpui::Rgba {
    let color = u32::from_str_radix(text.trim_start_matches('#'), 16).unwrap_or(0);

    rgba((color << 8) | (solid.clamp(0., 1.) * 255.) as u32)
}

fn paint_line(mark: &Mark, bounds: Bounds<Pixels>, window: &mut Window) {
    let Mark::Line {
        color,
        wide,
        solid,
        points,
    } = mark
    else {
        return;
    };
    let on = |(x, y): Spot| {
        point(
            bounds.left() + bounds.size.width * x,
            bounds.top() + bounds.size.height * y,
        )
    };
    let wide = (bounds.size.width * *wide).max(px(0.8));
    let color = color_of(color, *solid);
    let dot = |at: Spot, window: &mut Window| {
        let half = point(wide / 2., wide / 2.);

        window.paint_quad(
            fill(Bounds::new(on(at) - half, size(wide, wide)), color).corner_radii(wide / 2.),
        );
    };
    let Some((first, rest)) = points.split_first() else {
        return;
    };
    let mut line = PathBuilder::stroke(wide);

    line.move_to(on(*first));

    for at in rest {
        line.line_to(on(*at));
    }

    match line.build() {
        Ok(path) if !rest.is_empty() => window.paint_path(path, color),
        _ => dot(*first, window),
    }

    // Round ends, where one does not shine through the other.
    if *solid >= 1. {
        dot(*first, window);

        if let Some(last) = rest.last() {
            dot(*last, window);
        }
    }
}

impl Pdf {
    fn new(sheets: Sheets) -> Self {
        Self {
            sheets,
            scroll: ScrollHandle::new(),
            zoom: 1.,
            editing: false,
            tool: Tool::Hand,
            ink: INKS[0].1,
            hold: None,
            typing: None,
            drawn: HashMap::new(),
            asked: HashSet::new(),
        }
    }

    pub(super) fn is_typing(&self) -> bool {
        self.typing.is_some()
    }

    /// Words are written that are not on the page yet.
    pub(super) fn is_writing(&self, cx: &App) -> bool {
        self.typing
            .as_ref()
            .is_some_and(|typing| !typing.area.read(cx).text().trim().is_empty())
    }

    pub(super) fn is_typing_in(&self, area: &Entity<TextArea>) -> bool {
        self.typing
            .as_ref()
            .is_some_and(|typing| typing.area == *area)
    }

    /// All that is in the graphics memory.
    pub(super) fn pictures(self) -> impl Iterator<Item = Arc<RenderImage>> {
        self.drawn
            .into_values()
            .filter_map(|drawn| drawn.image)
            .chain(self.sheets.added.into_iter().map(|added| added.shown))
    }

    fn room(&self) -> (f32, f32) {
        let size = self.scroll.bounds().size;

        (size.width.into(), size.height.into())
    }

    fn lies(&self) -> (Vec<Lies>, (f32, f32)) {
        lie(&self.sheets.sheets, self.room(), self.zoom)
    }

    /// The pages that are seen, and those `more` of a screen above and below.
    fn near(&self, all: &[Lies], more: f32) -> std::ops::Range<usize> {
        let high = self.room().1;
        let top = -f32::from(self.scroll.offset().y);
        let (from, to) = (top - high * more, top + high * (1. + more));
        let first = all.partition_point(|lies| lies.top + lies.high < from);
        let last = all.partition_point(|lies| lies.top < to);

        first..last.max(first)
    }

    /// The page in the middle of what is seen.
    fn at(&self) -> usize {
        let (all, _) = self.lies();
        let middle = self.room().1 / 2. - f32::from(self.scroll.offset().y);

        all.partition_point(|lies| lies.top + lies.high < middle)
            .min(all.len().saturating_sub(1))
    }

    /// From a place in the window to one on the pages.
    fn inside(&self, at: Point<Pixels>) -> (f32, f32) {
        let at = at - self.scroll.bounds().origin - self.scroll.offset();

        (at.x.into(), at.y.into())
    }

    fn sheet_under(&self, at: Point<Pixels>) -> Option<usize> {
        let (x, y) = self.inside(at);

        self.lies().0.iter().position(|lies| {
            (lies.left..lies.left + lies.wide).contains(&x)
                && (lies.top..lies.top + lies.high).contains(&y)
        })
    }

    /// Where on a page it is, never beside it.
    fn spot(&self, sheet: usize, at: Point<Pixels>) -> Spot {
        let (x, y) = self.inside(at);
        let (all, _) = self.lies();

        all.get(sheet).map_or((0., 0.), |lies| {
            (
                ((x - lies.left) / lies.wide).clamp(0., 1.),
                ((y - lies.top) / lies.high).clamp(0., 1.),
            )
        })
    }

    /// What was added to the page at `at`; a mouse need not be on a line exactly.
    fn hit(&self, sheet: usize, at: Point<Pixels>) -> Option<usize> {
        let wide = self.lies().0.get(sheet)?.wide;
        let points = self.sheets.sheets.get(sheet)?.seen().0;

        self.sheets
            .hit(sheet, self.spot(sheet, at), 6. * points / wide)
    }

    fn marks(&mut self, sheet: usize) -> Option<&mut Vec<Mark>> {
        Some(&mut self.sheets.sheets.get_mut(sheet)?.page.marks)
    }

    fn zoom_to(&mut self, to: f32) {
        let (_, before) = self.lies();
        let room = self.room();
        let offset = self.scroll.offset();

        self.zoom = to.clamp(*ZOOM.start(), *ZOOM.end());

        // The middle stays in the middle.
        let (_, after) = self.lies();
        let keep = |offset: Pixels, room: f32, before: f32, after: f32| {
            let middle = (room / 2. - f32::from(offset)) / before.max(1.);

            px((room / 2. - middle * after).clamp((room - after).min(0.), 0.))
        };

        self.scroll.set_offset(point(
            keep(offset.x, room.0, before.0, after.0),
            keep(offset.y, room.1, before.1, after.1),
        ));
    }
}

impl Notebook {
    pub(super) fn pdf(&self) -> Option<&Pdf> {
        match &self.reader.as_ref()?.shown {
            Shown::Pdf(pdf) => Some(pdf),
            _ => None,
        }
    }

    fn pdf_mut(&mut self) -> Option<&mut Pdf> {
        match &mut self.reader.as_mut()?.shown {
            Shown::Pdf(pdf) => Some(pdf),
            _ => None,
        }
    }

    pub(super) fn show_pdf(&mut self, book: Book, password: String, cx: &mut Context<Self>) {
        if let Some(reader) = &mut self.reader {
            let sheets = Sheets::pages_of(0, &book);

            reader.shown = Shown::Pdf(Box::new(Pdf::new(Sheets {
                sources: vec![Source {
                    book: Arc::new(book),
                    bytes: reader.bytes.clone(),
                    password,
                }],
                saved: sheets.clone(),
                sheets,
                ..Sheets::default()
            })));
        }

        cx.notify();
    }

    /// An empty PDF to draw and write in, and to put pictures and other files into.
    pub(in crate::notebook) fn new_pdf(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.make_room(window, cx) {
            return;
        }

        let mut pdf = Pdf::new(Sheets {
            sheets: vec![Sheet::empty()],
            saved: vec![Sheet::empty()],
            ..Sheets::default()
        });

        pdf.editing = true;
        pdf.tool = Tool::Pen;
        self.reader = Some(Reader {
            id: super::NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            name: "New PDF.pdf".to_owned(),
            origin: Origin::New,
            bytes: Arc::default(),
            shown: Shown::Pdf(Box::new(pdf)),
            saving: false,
            back: self.note_scroll.offset(),
        });
        cx.notify();
    }

    // ---- Looking ---------------------------------------------------------------------------

    /// Before each frame: draw the pages in sight as sharp as they are seen, and let go of those
    /// that are far.
    pub(in crate::notebook) fn tend_reader(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for image in self.spent.drain(..) {
            let _ = window.drop_image(image);
        }

        self.tend_text(window, cx);

        let sharp = window.scale_factor();
        let Some(id) = self.reader.as_ref().map(|reader| reader.id) else {
            return;
        };
        let Some(pdf) = self.pdf_mut() else {
            return;
        };

        // How much room there is, is only known once it was drawn.
        if pdf.room().0 < 1. {
            cx.on_next_frame(window, |_, _, cx| cx.notify());
            return;
        }

        let (all, _) = pdf.lies();
        let stay: HashSet<Key> = pdf
            .near(&all, 2.)
            .filter_map(|at| key_of(&pdf.sheets.sheets[at]))
            .collect();
        let far: Vec<Key> = pdf
            .drawn
            .keys()
            .filter(|key| !stay.contains(key))
            .copied()
            .collect();
        let gone: Vec<Arc<RenderImage>> = far
            .iter()
            .filter_map(|key| pdf.drawn.remove(key)?.image)
            .collect();
        let mut wanted = Vec::new();

        // Those seen before those near.
        for at in pdf.near(&all, 0.).chain(pdf.near(&all, 0.7)) {
            let sheet = &pdf.sheets.sheets[at];
            let wide = (all[at].wide * sharp).round().min(DOTS) as u32;
            let Some(key) = key_of(sheet) else {
                continue;
            };
            let is_there = pdf
                .drawn
                .get(&key)
                .is_some_and(|drawn| drawn.image.is_none() || drawn.wide == wide);

            if is_there || pdf.asked.contains(&key) || pdf.asked.len() >= DRAWING {
                continue;
            }

            let own = if sheet.page.turn % 2 == 0 {
                wide as f32
            } else {
                wide as f32 * sheet.size.0 / sheet.size.1
            };

            match key.0 {
                Of::Page(file, page) => {
                    if let Some(source) = pdf.sheets.sources.get(file) {
                        pdf.asked.insert(key);
                        wanted.push((key, wide, own, Ok((source.book.clone(), page))));
                    }
                }
                Of::Picture(picture) => {
                    if let Some(added) = pdf.sheets.added.get(picture) {
                        pdf.asked.insert(key);
                        wanted.push((key, wide, own, Err(added.picture.clone())));
                    }
                }
            }
        }

        for image in gone {
            let _ = window.drop_image(image);
        }

        for (key, wide, own, what) in wanted {
            cx.spawn_in(window, async move |this, cx| {
                let image = cx
                    .background_executor()
                    .spawn(async move {
                        guarded(|| {
                            let picture = match what {
                                Ok((book, page)) => {
                                    let drawn =
                                        book.draw(page, own).map_err(|fault| fault.to_string())?;

                                    RgbaImage::from_raw(
                                        drawn.wide as u32,
                                        drawn.high as u32,
                                        drawn.dots,
                                    )
                                    .ok_or("no picture")?
                                }
                                Err(picture) => {
                                    let high =
                                        own * picture.height() as f32 / picture.width() as f32;

                                    image::imageops::thumbnail(
                                        picture.as_ref(),
                                        (own as u32).clamp(1, picture.width()),
                                        (high as u32).clamp(1, picture.height()),
                                    )
                                }
                            };

                            Ok(render_image(&turned(picture, key.1)))
                        })
                    })
                    .await
                    .ok();
                let _ = this.update_in(cx, |this, window, cx| {
                    let pdf = this
                        .reader
                        .as_ref()
                        .is_some_and(|reader| reader.id == id)
                        .then(|| this.pdf_mut())
                        .flatten();
                    let old = match pdf {
                        Some(pdf) => {
                            pdf.asked.remove(&key);
                            pdf.drawn
                                .insert(key, Drawn { image, wide })
                                .and_then(|old| old.image)
                        }
                        None => image,
                    };

                    if let Some(old) = old {
                        let _ = window.drop_image(old);
                    }

                    cx.notify();
                });
            })
            .detach();
        }
    }

    pub(super) fn zoom_pdf(&mut self, up: Option<bool>, cx: &mut Context<Self>) {
        if let Some(pdf) = self.pdf_mut() {
            pdf.zoom_to(match up {
                Some(true) => pdf.zoom * 1.25,
                Some(false) => pdf.zoom / 1.25,
                None => 1.,
            });
        }

        cx.notify();
    }

    /// To the top of the page before or after.
    pub(super) fn step_page(&mut self, back: bool, cx: &mut Context<Self>) {
        if let Some(pdf) = self.pdf_mut() {
            let at = pdf.at();
            let to = if back { at.saturating_sub(1) } else { at + 1 };
            let (all, (_, high)) = pdf.lies();

            if let Some(lies) = all.get(to) {
                let most = (high - pdf.room().1).max(0.);
                let mut offset = pdf.scroll.offset();

                offset.y = px(-(lies.top - GAP).min(most));
                pdf.scroll.set_offset(offset);
            }
        }

        cx.notify();
    }

    // ---- Changing --------------------------------------------------------------------------

    fn change_pdf(&mut self, change: impl FnOnce(&mut Sheets), cx: &mut Context<Self>) {
        if let Some(pdf) = self.pdf_mut() {
            change(&mut pdf.sheets);
        }

        cx.notify();
    }

    pub(super) fn step_pdf(&mut self, again: bool, cx: &mut Context<Self>) {
        self.change_pdf(|sheets| sheets.undo(again), cx);
    }

    fn take_tool(&mut self, tool: Tool, window: &mut Window, cx: &mut Context<Self>) {
        self.put_words(window, cx);

        if let Some(pdf) = self.pdf_mut() {
            pdf.tool = tool;
        }

        cx.notify();
    }

    fn toggle_editing(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.put_words(window, cx);

        let Some(pdf) = self.pdf_mut() else {
            return;
        };

        pdf.editing = !pdf.editing;
        pdf.tool = Tool::Hand;

        let was_locked = pdf.editing
            && pdf
                .sheets
                .sources
                .first()
                .is_some_and(|source| !source.password.is_empty());

        if was_locked {
            self.say("What you save will have no password");
        }

        cx.notify();
    }

    /// Out of what is written on a page, or of the tools: `false` when there was neither.
    pub(super) fn leave_tools(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(pdf) = self.pdf_mut() else {
            return false;
        };

        if pdf.typing.take().is_some() {
            window.focus(&self.focus_handle, cx);
        } else if pdf.editing && pdf.tool != Tool::Hand {
            pdf.tool = Tool::Hand;
        } else if pdf.editing && pdf.sheets.is_changed() {
            pdf.editing = false;
        } else {
            return false;
        }

        cx.notify();
        true
    }

    /// The mouse went down on the pages.
    fn sheet_down(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        window.focus(&self.focus_handle, cx);
        // Words that were being written stay.
        self.put_words(window, cx);

        let at = event.position;
        let Some(pdf) = self.pdf_mut() else {
            return;
        };
        let tool = if pdf.editing { pdf.tool } else { Tool::Hand };
        let sheet = pdf.sheet_under(at).filter(|_| tool != Tool::Hand);
        let Some(sheet) = sheet else {
            pdf.hold = Some(Hold::Pan {
                from: at,
                offset: pdf.scroll.offset(),
            });
            cx.notify();
            return;
        };
        let spot = pdf.spot(sheet, at);

        match tool {
            Tool::Hand => {}
            Tool::Pen | Tool::Marker => {
                let (color, (wide, solid)) = if tool == Tool::Pen {
                    (format!("#{:06x}", pdf.ink), PEN)
                } else {
                    (YELLOW.to_owned(), MARKER)
                };

                pdf.sheets.step();

                if let Some(marks) = pdf.marks(sheet) {
                    marks.push(Mark::Line {
                        color,
                        wide,
                        solid,
                        points: vec![spot],
                    });
                }

                pdf.hold = Some(Hold::Line(sheet));
            }
            Tool::Rubber => {
                pdf.sheets.step();
                pdf.hold = Some(Hold::Rub(sheet));
                self.rub(sheet, at);
            }
            Tool::Move => {
                let mark = pdf.hit(sheet, at);
                let was = mark.and_then(|mark| pdf.marks(sheet)?.get(mark).cloned());

                if let (Some(mark), Some(was)) = (mark, was) {
                    pdf.sheets.step();
                    pdf.hold = Some(Hold::Shift {
                        sheet,
                        mark,
                        from: spot,
                        was,
                    });
                }
            }
            Tool::Words => self.write_on_sheet(sheet, spot, window, cx),
        }

        cx.notify();
    }

    fn rub(&mut self, sheet: usize, at: Point<Pixels>) {
        if let Some(pdf) = self.pdf_mut()
            && let Some(mark) = pdf.hit(sheet, at)
            && let Some(marks) = pdf.marks(sheet)
        {
            marks.remove(mark);
        }
    }

    /// The mouse moved over the window; `true` when it is for the pages.
    pub(in crate::notebook) fn sheet_moved(
        &mut self,
        event: &MouseMoveEvent,
        cx: &mut Context<Self>,
    ) -> bool {
        let at = event.position;
        let Some(pdf) = self.pdf_mut().filter(|pdf| pdf.hold.is_some()) else {
            return false;
        };

        if event.pressed_button != Some(MouseButton::Left) {
            self.sheet_up(cx);
            return true;
        }

        match &pdf.hold {
            Some(Hold::Pan { from, offset }) => {
                let (_, (wide, high)) = pdf.lies();
                let room = pdf.room();
                let to = *offset + (at - *from);

                pdf.scroll.set_offset(point(
                    to.x.clamp(px((room.0 - wide).min(0.)), px(0.)),
                    to.y.clamp(px((room.1 - high).min(0.)), px(0.)),
                ));
            }
            Some(Hold::Line(sheet)) => {
                let sheet = *sheet;
                let spot = pdf.spot(sheet, at);

                if let Some(Mark::Line { points, .. }) =
                    pdf.marks(sheet).and_then(|marks| marks.last_mut())
                    && points.last() != Some(&spot)
                {
                    points.push(spot);
                }
            }
            Some(Hold::Rub(sheet)) => {
                let sheet = *sheet;

                self.rub(sheet, at);
            }
            Some(Hold::Shift {
                sheet,
                mark,
                from,
                was,
            }) => {
                let (sheet, mark) = (*sheet, *mark);
                let spot = pdf.spot(sheet, at);
                let new = moved(was, (spot.0 - from.0, spot.1 - from.1));

                if let Some(old) = pdf.marks(sheet).and_then(|marks| marks.get_mut(mark)) {
                    *old = new;
                }
            }
            None => {}
        }

        cx.notify();
        true
    }

    pub(in crate::notebook) fn sheet_up(&mut self, cx: &mut Context<Self>) {
        if let Some(pdf) = self.pdf_mut()
            && let Some(hold) = pdf.hold.take()
        {
            if !matches!(hold, Hold::Pan { .. }) {
                pdf.sheets.settle();
            }

            cx.notify();
        }
    }

    // ---- Words and pictures ----------------------------------------------------------------

    fn write_on_sheet(
        &mut self,
        sheet: usize,
        at: Spot,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let style = self.look.text_style(14., FontWeight::NORMAL, cx);
        let area = cx.new(|cx| {
            TextArea::new("", style, cx)
                .editable(true)
                .placeholder("Write on the page")
        });

        cx.subscribe_in(&area, window, Self::on_field).detach();
        window.focus(&area.focus_handle(cx), cx);

        if let Some(pdf) = self.pdf_mut() {
            pdf.typing = Some(Typing { sheet, at, area });
        }
    }

    /// Put what was written on the page, as it looks here: every letter is in the picture, so the
    /// file needs no font.
    pub(super) fn put_words(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(pdf) = self.pdf_mut() else {
            return;
        };
        let Some(Typing {
            sheet,
            at: (x, y),
            area,
        }) = pdf.typing.take()
        else {
            return;
        };
        let text = area.read(cx).text().trim_end().to_owned();

        if !text.is_empty() && sheet < pdf.sheets.sheets.len() {
            if let Some(picture) = words(&text, pdf.ink) {
                let (wide, high) = pdf.sheets.sheets[sheet].seen();
                let own = (
                    picture.width() as f32 / SHARP / wide,
                    picture.height() as f32 / SHARP / high,
                );
                // Smaller when it would go over the edge.
                let share = ((1. - x).max(0.05) / own.0).min(1.);
                let y = (y - LETTERS / 2. / high).max(0.);

                pdf.sheets.step();

                let picture = pdf.sheets.add(picture);

                if let Some(marks) = pdf.marks(sheet) {
                    marks.push(Mark::Picture {
                        picture,
                        at: (x, y, own.0 * share, own.1 * share),
                    });
                }

                // To put it exactly where it belongs.
                pdf.tool = Tool::Move;
            } else {
                self.fail("These letters cannot be drawn");
            }
        }

        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    /// Choose a picture: a signature on the page seen, or (`after`) a page of its own.
    fn add_sheet_picture(&mut self, after: Option<usize>, window: &Window, cx: &mut Context<Self>) {
        self.pick_file("Add", window, cx, move |this, path, window, cx| {
            let Some(id) = this.reader.as_ref().map(|reader| reader.id) else {
                return;
            };

            cx.spawn_in(window, async move |this, cx| {
                let read = cx
                    .background_executor()
                    .spawn(async move { guarded(|| photo(&path)) })
                    .await;
                let _ = this.update_in(cx, |this, _, cx| {
                    if this.reader.as_ref().is_none_or(|reader| reader.id != id) {
                        return;
                    }

                    match read {
                        Ok(picture) => this.place_picture(picture, after),
                        Err(error) => this.fail(format!("The picture was not added: {error}")),
                    }

                    cx.notify();
                });
            })
            .detach();
        });
    }

    fn place_picture(&mut self, picture: RgbaImage, after: Option<usize>) {
        let Some(pdf) = self.pdf_mut() else {
            return;
        };
        let shape = picture.height() as f32 / picture.width() as f32;

        if let Some(at) = after {
            let number = pdf.sheets.add(picture);

            if let Some(page) = pdf.sheets.picture_page(number) {
                pdf.sheets.put_after(at, vec![page]);
            }

            return;
        }

        let at = pdf.at();
        let Some((wide, high)) = pdf.sheets.sheets.get(at).map(Sheet::seen) else {
            return;
        };
        let own = 0.4_f32.min(0.8 * high / (wide * shape));

        pdf.sheets.step();

        let picture = pdf.sheets.add(picture);

        if let Some(marks) = pdf.marks(at) {
            marks.push(Mark::Picture {
                picture,
                at: (0.3, 0.4, own, own * wide * shape / high),
            });
        }

        pdf.tool = Tool::Move;
    }

    /// Choose another PDF, for its pages after the one at `at`.
    fn add_pdf(&mut self, at: usize, window: &Window, cx: &mut Context<Self>) {
        self.pick_file("Add", window, cx, move |this, path, window, cx| {
            let Some(id) = this.reader.as_ref().map(|reader| reader.id) else {
                return;
            };

            cx.spawn_in(window, async move |this, cx| {
                let read = cx
                    .background_executor()
                    .spawn(async move {
                        guarded(|| {
                            let bytes = super::read_file(&path)?;
                            let book =
                                Book::open(bytes.clone(), "").map_err(|fault| match fault {
                                    aujar_pdf::Fault::Password => {
                                        "it has a password. Open it alone and save a copy first"
                                            .to_owned()
                                    }
                                    fault => fault.to_string(),
                                })?;

                            Ok((book, bytes))
                        })
                    })
                    .await;
                let _ = this.update_in(cx, |this, _, cx| {
                    if this.reader.as_ref().is_none_or(|reader| reader.id != id) {
                        return;
                    }

                    match (read, this.pdf_mut()) {
                        (Ok((book, bytes)), Some(pdf)) => {
                            let pages = Sheets::pages_of(pdf.sheets.sources.len(), &book);

                            pdf.sheets.sources.push(Source {
                                book: Arc::new(book),
                                bytes: Arc::new(bytes),
                                password: String::new(),
                            });
                            pdf.sheets.put_after(at, pages);
                        }
                        (Err(error), _) => {
                            this.fail(format!("Its pages were not added: {error}"));
                        }
                        _ => {}
                    }

                    cx.notify();
                });
            })
            .detach();
        });
    }

    // ---- Saving ----------------------------------------------------------------------------

    /// Save the changes where the file is from, or (`copy`) as a new one.
    pub(super) fn save_pdf(&mut self, copy: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.put_words(window, cx);

        let Some(reader) = &self.reader else {
            return;
        };
        let Shown::Pdf(pdf) = &reader.shown else {
            return;
        };

        if reader.saving {
            return;
        }

        if copy || reader.origin == Origin::New {
            self.save_pdf_as(window, cx);
        } else if !pdf.sheets.is_changed() {
            self.say("Nothing was changed");
            cx.notify();
        } else if let Origin::File(path, _) = &reader.origin {
            let path = path.clone();

            self.ask(Confirm::ReplaceFile(path), window, cx);
        } else {
            // The history of the note keeps the old one.
            self.write_pdf(None, window, cx);
        }
    }

    fn save_pdf_as(&mut self, window: &Window, cx: &mut Context<Self>) {
        let Some(reader) = &self.reader else {
            return;
        };
        let (directory, name) = ask_name(reader);
        let chosen = cx.prompt_for_new_path(&directory, Some(&name));

        cx.spawn_in(window, async move |this, cx| {
            let chosen = chosen.await;
            let _ = this.update_in(cx, |this, window, cx| {
                match chosen {
                    Ok(Ok(Some(path))) => this.write_pdf(Some(path), window, cx),
                    Ok(Ok(None)) => {}
                    _ => this.fail("No file dialog on this desktop"),
                }

                cx.notify();
            });
        })
        .detach();
    }

    /// Make the file and write it: to `path`, else where it is from.
    pub(in crate::notebook) fn write_pdf(
        &mut self,
        path: Option<PathBuf>,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let notes_file = self.notes.path().to_owned();
        let Some(reader) = &mut self.reader else {
            return;
        };
        let Shown::Pdf(pdf) = &reader.shown else {
            return;
        };
        let make = pdf.sheets.making();
        let sheets = pdf.sheets.sheets.clone();
        let (id, origin, name) = (reader.id, reader.origin.clone(), reader.name.clone());

        reader.saving = true;
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            let from = origin.clone();
            let to = path.clone();
            let written = cx
                .background_executor()
                .spawn(async move {
                    guarded(|| {
                        let bytes = make()?;
                        let wrong = |error: std::io::Error| error.to_string();
                        let kept = match (&to, &from) {
                            (Some(path), _) => {
                                if path.exists() {
                                    replace(path, &bytes).map_err(wrong)?;
                                } else {
                                    std::fs::write(path, &bytes).map_err(wrong)?;
                                }

                                None
                            }
                            (None, Origin::File(path, known)) => {
                                if modified(path) != *known {
                                    return Err("another program changed the file meanwhile. \
                                                Save a copy instead"
                                        .to_owned());
                                }

                                replace(path, &bytes).map_err(wrong)?;
                                None
                            }
                            (None, _) => {
                                Some(files::keep(&notes_file, &name, &bytes).map_err(wrong)?)
                            }
                        };

                        Ok((kept, bytes))
                    })
                })
                .await;
            let _ = this.update_in(cx, |this, _, cx| {
                match written {
                    Ok((kept, bytes)) => {
                        this.pdf_written(id, &origin, (path, kept), (bytes, sheets));
                    }
                    Err(error) => {
                        if let Some(reader) = this.reader.as_mut().filter(|reader| reader.id == id)
                        {
                            reader.saving = false;
                        }

                        this.fail(format!("Not saved: {error}"));
                    }
                }

                cx.notify();
            });
        })
        .detach();
    }

    fn pdf_written(
        &mut self,
        id: u64,
        origin: &Origin,
        (path, kept): (Option<PathBuf>, Option<String>),
        (bytes, sheets): (Vec<u8>, Vec<Sheet>),
    ) {
        let mut said = "Saved".to_owned();
        let mut now = None;

        if let Some(path) = path {
            said = format!("Saved {}", path.display());
            now = Some(Origin::File(path.clone(), modified(&path)));
        } else if let (Some(new), Origin::Note { note, path }) = (kept, origin) {
            // The note leads to the new file; an earlier version of it still has the old one.
            let swapped =
                self.notes
                    .rewrite(note, crate::support::time::now_secs(), true, |note| {
                        note.text = note.text.replace(path.as_str(), &new);
                    });

            match swapped {
                Ok(true) => {
                    said = "Saved. The note's history has it as it was".to_owned();
                    now = Some(Origin::Note {
                        note: note.clone(),
                        path: new,
                    });
                }
                Ok(false) => {
                    self.not_saved(id, "the note is not there any more. Save a copy instead");
                    return;
                }
                Err(error) => {
                    self.not_saved(id, &error.to_string());
                    return;
                }
            }
        } else if let Origin::File(path, _) = origin {
            now = Some(Origin::File(path.clone(), modified(path)));
        }

        if let Some(reader) = self.reader.as_mut().filter(|reader| reader.id == id) {
            reader.saving = false;
            reader.bytes = Arc::new(bytes);

            if let Some(now) = now {
                if let Origin::File(path, _) = &now
                    && let Some(name) = path.file_name()
                {
                    reader.name = name.to_string_lossy().into_owned();
                }

                reader.origin = now;
            }

            if let Shown::Pdf(pdf) = &mut reader.shown {
                pdf.sheets.saved = sheets;
            }
        }

        self.say(said);
    }

    fn not_saved(&mut self, id: u64, why: &str) {
        if let Some(reader) = self.reader.as_mut().filter(|reader| reader.id == id) {
            reader.saving = false;
        }

        self.fail(format!("Not saved: {why}"));
    }

    /// The page seen as a picture, with what was put on it.
    fn save_page_picture(&mut self, cx: &mut Context<Self>) {
        let Some(reader) = &self.reader else {
            return;
        };
        let Shown::Pdf(pdf) = &reader.shown else {
            return;
        };
        let at = pdf.at();
        let make = pdf.sheets.making();
        let name = format!("{} {}.png", stem(&reader.name), at + 1);

        self.save_as(
            name,
            move || {
                guarded(|| {
                    let wrong = |fault: aujar_pdf::Fault| fault.to_string();
                    let page = Book::open(make()?, "")
                        .and_then(|book| book.draw(at, 1800.))
                        .map_err(wrong)?;
                    let picture =
                        RgbaImage::from_raw(page.wide as u32, page.high as u32, page.dots)
                            .ok_or("no picture")?;
                    let mut bytes = std::io::Cursor::new(Vec::new());

                    picture
                        .write_to(&mut bytes, image::ImageFormat::Png)
                        .map_err(|error| error.to_string())?;
                    Ok(bytes.into_inner())
                })
            },
            cx,
        );
    }

    // ---- Drawing ---------------------------------------------------------------------------

    pub(super) fn pdf_buttons(&self, pdf: &Pdf, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let saving = self.is_reader_saving();
        let mut buttons = vec![
            self.icon_button("pdf-edit", "icons/pen.svg", "Edit", pdf.editing)
                .on_click(cx.listener(|this, _, window, cx| this.toggle_editing(window, cx)))
                .into_any_element(),
        ];

        if pdf.sheets.is_changed() || saving {
            buttons.push(
                self.button(
                    "pdf-save",
                    if saving { "Saving\u{2026}" } else { "Save" },
                    true,
                )
                .on_click(cx.listener(|this, _, window, cx| {
                    this.save_pdf(false, window, cx);
                }))
                .into_any_element(),
            );
        }

        buttons
    }

    pub(super) fn pdf_rows(&self, pdf: &Pdf, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut rows = vec![
            self.note_row(
                ("Save a copy\u{2026}", "icons/download.svg", "Ctrl+Shift+S"),
                |this, window, cx| this.save_pdf(true, window, cx),
                cx,
            ),
            self.note_row(
                ("This page as a picture\u{2026}", "icons/image.svg", ""),
                |this, _, cx| this.save_page_picture(cx),
                cx,
            ),
        ];

        if pdf.sheets.is_changed() {
            rows.push(self.note_row(
                ("Take back all changes", "icons/undo.svg", ""),
                |this, _, cx| {
                    this.change_pdf(
                        |sheets| {
                            sheets.step();
                            sheets.sheets = sheets.saved.clone();
                        },
                        cx,
                    );
                    this.say("As it was. Ctrl+Z brings the changes back");
                },
                cx,
            ));
        }

        rows
    }

    /// What can be done with the page at `at`.
    fn sheet_rows(&self, pdf: &Pdf, at: usize, cx: &mut Context<Self>) -> Vec<AnyElement> {
        type Act = fn(&mut Notebook, usize, &mut Window, &mut Context<Notebook>);

        let count = pdf.sheets.sheets.len();
        let mut acts: Vec<(&'static str, &'static str, Act)> =
            vec![("Turn", "icons/rotate.svg", |this, at, _, cx| {
                this.change_pdf(|sheets| sheets.turn(at), cx)
            })];

        if at > 0 {
            acts.push(("Move up", "icons/chevron-up.svg", |this, at, _, cx| {
                this.change_pdf(|sheets| sheets.swap(at, at - 1), cx);
            }));
        }

        if at + 1 < count {
            acts.push(("Move down", "icons/chevron-down.svg", |this, at, _, cx| {
                this.change_pdf(|sheets| sheets.swap(at, at + 1), cx);
            }));
        }

        acts.push((
            "Copy this page",
            "icons/duplicate.svg",
            |this, at, _, cx| {
                this.change_pdf(
                    |sheets| {
                        let copy = sheets.sheets[at].clone();

                        sheets.put_after(at, vec![copy]);
                    },
                    cx,
                );
            },
        ));
        acts.push((
            "Empty page after it",
            "icons/plus.svg",
            |this, at, _, cx| {
                this.change_pdf(|sheets| sheets.put_after(at, vec![Sheet::empty()]), cx);
            },
        ));
        acts.push((
            "Picture as a page after it\u{2026}",
            "icons/image.svg",
            |this, at, window, cx| this.add_sheet_picture(Some(at), window, cx),
        ));
        acts.push((
            "Pages of another PDF after it\u{2026}",
            "icons/pdf.svg",
            |this, at, window, cx| this.add_pdf(at, window, cx),
        ));

        if count > 1 {
            acts.push(("Delete this page", "icons/trash.svg", |this, at, _, cx| {
                this.change_pdf(
                    |sheets| {
                        sheets.remove(at);
                    },
                    cx,
                );
                this.say("The page is out. Ctrl+Z brings it back");
            }));
        }

        acts.into_iter()
            .map(|(label, icon, act)| {
                self.menu_row(label, Some(icon), label)
                    .when(label.starts_with("Delete"), |this| {
                        this.text_color(rgb(self.look.bad))
                    })
                    .on_click(cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.pop = None;

                        if this.pdf().is_some_and(|pdf| at < pdf.sheets.sheets.len()) {
                            act(this, at, window, cx);
                        }

                        cx.notify();
                    }))
                    .into_any_element()
            })
            .collect()
    }

    /// The page at `at` with what was put on it.
    fn sheet_box(&self, pdf: &Pdf, at: usize, lies: Lies, cx: &mut Context<Self>) -> AnyElement {
        let look = self.look;
        let sheet = &pdf.sheets.sheets[at];
        let drawn = key_of(sheet).and_then(|key| pdf.drawn.get(&key));
        let shown = drawn
            .and_then(|drawn| drawn.image.clone())
            .map(|image| img(ImageSource::Render(image)).absolute().size_full());
        let broken = drawn.is_some_and(|drawn| drawn.image.is_none());
        let mut marks: Vec<AnyElement> = Vec::new();
        let mut lines: Vec<Mark> = Vec::new();
        let draw = |lines: Vec<Mark>| {
            canvas(
                |_, _, _| (),
                move |bounds, (), window, _| {
                    for line in &lines {
                        paint_line(line, bounds, window);
                    }
                },
            )
            .absolute()
            .size_full()
            .into_any_element()
        };

        // In the order they were put there.
        for mark in &sheet.page.marks {
            match mark {
                Mark::Line { .. } => lines.push(mark.clone()),
                Mark::Picture {
                    picture,
                    at: (x, y, wide, high),
                } => {
                    if !lines.is_empty() {
                        marks.push(draw(std::mem::take(&mut lines)));
                    }

                    if let Some(Added { shown, .. }) = pdf.sheets.added.get(*picture) {
                        marks.push(
                            img(ImageSource::Render(shown.clone()))
                                .absolute()
                                .left(px(x * lies.wide))
                                .top(px(y * lies.high))
                                .w(px(wide * lies.wide))
                                .h(px(high * lies.high))
                                .object_fit(gpui::ObjectFit::Fill)
                                .into_any_element(),
                        );
                    }
                }
            }
        }

        if !lines.is_empty() {
            marks.push(draw(lines));
        }

        let open = self.pop == Some(Popup::Sheet(at));
        let more = pdf.editing.then(|| {
            div()
                .absolute()
                .top(px(8.))
                .right(px(8.))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(
                    self.ringed(
                        SharedString::from(format!("sheet-more-{at}")),
                        "icons/more.svg",
                        "Turn, move, add, delete\u{2026}",
                        open,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.pop = Some(Popup::Sheet(at));
                        cx.notify();
                    })),
                )
                .when(open, |this| {
                    this.child(self.popup("sheet-menu", 250., self.sheet_rows(pdf, at, cx), cx))
                })
        });
        let typing = pdf
            .typing
            .as_ref()
            .filter(|typing| typing.sheet == at)
            .map(|typing| self.typing_box(typing, pdf.ink, lies, cx));

        div()
            .absolute()
            .left(px(lies.left))
            .top(px(lies.top))
            .w(px(lies.wide))
            .h(px(lies.high))
            .bg(rgb(0x00ff_ffff))
            .shadow(look.shadow())
            .children(shown)
            .when(broken, |this| {
                this.child(
                    div()
                        .absolute()
                        .inset_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(px(13.))
                        .text_color(rgb(0x767b87))
                        .child("This page cannot be shown"),
                )
            })
            .children(marks)
            .children(more)
            .children(typing)
            .into_any_element()
    }

    fn typing_box(
        &self,
        typing: &Typing,
        ink: u32,
        lies: Lies,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        const WIDE: f32 = 270.;

        let left = (typing.at.0 * lies.wide).min((lies.wide - WIDE - 4.).max(0.));

        self.raised(10.)
            .id("sheet-typing")
            .absolute()
            .left(px(left))
            .top(px(typing.at.1 * lies.high))
            .w(px(WIDE))
            .p_2()
            .flex()
            .flex_col()
            .gap_2()
            .occlude()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(
                        div()
                            .mt(px(9.))
                            .size(px(9.))
                            .flex_shrink_0()
                            .rounded_full()
                            .bg(rgb(ink)),
                    )
                    .child(self.boxed(typing.area.clone())),
            )
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap_2()
                    .child(
                        self.button("words-no", "Cancel", false)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.leave_tools(window, cx);
                            })),
                    )
                    .child(
                        self.button("words-yes", "Put It There", true)
                            .tooltip(self.look.tip("Ctrl+Enter"))
                            .on_click(
                                cx.listener(|this, _, window, cx| this.put_words(window, cx)),
                            ),
                    ),
            )
            .into_any_element()
    }

    /// Below the pages: where one is and how large, or the tools.
    fn pdf_tools(&self, pdf: &Pdf, cx: &mut Context<Self>) -> AnyElement {
        let look = self.look;
        let mut tools = Vec::new();

        if !pdf.editing {
            tools.push(
                self.icon_button("pdf-out", "icons/zoom-out.svg", "Smaller   Ctrl+-", false)
                    .on_click(cx.listener(|this, _, _, cx| this.zoom_pdf(Some(false), cx)))
                    .into_any_element(),
            );
            tools.push(
                rounded_px(div(), 7.)
                    .id("pdf-fit")
                    .px_2()
                    .py(px(4.))
                    .cursor_pointer()
                    .text_size(px(12.5))
                    .text_color(rgb(look.ink2))
                    .hover(move |style| style.bg(rgba(look.fill2)))
                    .tooltip(look.tip("As wide as it fits   Ctrl+0"))
                    .child(format!("{} of {}", pdf.at() + 1, pdf.sheets.sheets.len()))
                    .on_click(cx.listener(|this, _, _, cx| this.zoom_pdf(None, cx)))
                    .into_any_element(),
            );
            tools.push(
                self.icon_button("pdf-in", "icons/zoom-in.svg", "Larger   Ctrl++", false)
                    .on_click(cx.listener(|this, _, _, cx| this.zoom_pdf(Some(true), cx)))
                    .into_any_element(),
            );
            return self.tools_pill(tools);
        }

        for (tool, icon, tip) in TOOLS {
            tools.push(
                self.icon_button(tip, icon, tip, pdf.tool == tool)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.take_tool(tool, window, cx);
                    }))
                    .into_any_element(),
            );
        }

        tools.push(self.separator().into_any_element());

        for (name, ink) in INKS {
            tools.push(
                self.icon_button(name, "icons/round.svg", name, pdf.ink == ink)
                    .child(
                        div()
                            .absolute()
                            .size(px(14.))
                            .rounded_full()
                            .border_1()
                            .border_color(rgba(look.line2))
                            .bg(rgb(ink)),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(pdf) = this.pdf_mut() {
                            pdf.ink = ink;
                        }

                        cx.notify();
                    }))
                    .into_any_element(),
            );
        }

        tools.push(self.separator().into_any_element());
        tools.push(
            self.icon_button(
                "pdf-picture",
                "icons/image.svg",
                "Add a picture or a signature",
                false,
            )
            .on_click(cx.listener(|this, _, window, cx| this.add_sheet_picture(None, window, cx)))
            .into_any_element(),
        );

        for (again, icon, tip, can) in [
            (
                false,
                "icons/undo.svg",
                "Undo   Ctrl+Z",
                pdf.sheets.can_undo(),
            ),
            (
                true,
                "icons/redo.svg",
                "Redo   Ctrl+Y",
                pdf.sheets.can_redo(),
            ),
        ] {
            tools.push(
                self.icon_button(tip, icon, tip, false)
                    .when(!can, |this| this.opacity(0.35))
                    .on_click(cx.listener(move |this, _, _, cx| this.step_pdf(again, cx)))
                    .into_any_element(),
            );
        }

        self.tools_pill(tools)
    }

    pub(super) fn pdf_body(
        &self,
        pdf: &Pdf,
        _window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let look = self.look;
        let (all, (wide, high)) = pdf.lies();
        let pages: Vec<AnyElement> = if pdf.room().0 < 1. {
            Vec::new()
        } else {
            pdf.near(&all, 0.7)
                .map(|at| self.sheet_box(pdf, at, all[at], cx))
                .collect()
        };
        let holds = matches!(pdf.hold, Some(Hold::Pan { .. }));
        let tool = if pdf.editing { pdf.tool } else { Tool::Hand };

        div()
            .flex_1()
            .min_h_0()
            .relative()
            .bg(if look.dark {
                rgb(0x15181e)
            } else {
                rgb(0xe9ebf0)
            })
            .child(
                div()
                    .id("pdf-pages")
                    .track_scroll(&pdf.scroll)
                    .size_full()
                    .overflow_scroll()
                    .child(
                        div()
                            .id("pdf-all")
                            .relative()
                            .w(px(wide))
                            .h(px(high))
                            .cursor(match tool {
                                Tool::Hand if holds => CursorStyle::ClosedHand,
                                Tool::Hand => CursorStyle::OpenHand,
                                Tool::Words => CursorStyle::IBeam,
                                Tool::Move => CursorStyle::Arrow,
                                _ => CursorStyle::Crosshair,
                            })
                            .on_mouse_down(MouseButton::Left, cx.listener(Self::sheet_down))
                            // With Ctrl it zooms.
                            .on_scroll(cx.listener(|this, event: &ScrollEvent, _, cx| {
                                if event.modifiers.control || event.modifiers.platform {
                                    let by = match event.delta {
                                        ScrollDelta::Pixels(delta) => f32::from(delta.y) / 120.,
                                        ScrollDelta::Lines(delta) => delta.y / 3.,
                                    };

                                    cx.stop_propagation();

                                    if let Some(pdf) = this.pdf_mut() {
                                        pdf.zoom_to(pdf.zoom * 1.25_f32.powf(by.clamp(-2., 2.)));
                                    }
                                }

                                cx.notify();
                            }))
                            .children(pages),
                    ),
            )
            .child(self.pdf_tools(pdf, cx))
            .into_any_element()
    }
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pages_lie_under_each_other() {
        let mut sheets = vec![Sheet::empty(); 3];

        sheets[1].page.turn = 1;

        let (all, (wide, high)) = lie(&sheets, (600., 500.), 1.);

        // The widest one fits, the others are as much smaller as they are on paper.
        assert!((all[1].wide - 568.).abs() < 0.1 && all[0].wide < all[1].wide);
        assert!((all[0].left * 2. + all[0].wide - 600.).abs() < 0.1);
        assert!((all[2].top - (all[1].top + all[1].high + GAP)).abs() < 0.1);
        assert!((wide, high) > (599., all[2].top));

        // Closer than the window is wide, it can be scrolled there too.
        assert!((lie(&sheets, (600., 500.), 3.).1).0 > 1700.);
    }

    #[test]
    fn words_are_cut_to_their_size() {
        let one = words("Sita", 0xe03131).unwrap();
        let two = words("Sita\n\u{928}\u{92e}\u{938}\u{94d}\u{924}\u{947}", 0xe03131).unwrap();

        assert!(one.width() < 60 * SHARP as u32 && one.height() < 20 * SHARP as u32);
        assert!(two.height() > one.height() + 10 * SHARP as u32);
        assert!(
            one.pixels()
                .any(|dot| dot.0[3] > 200 && dot.0[0] > 200 && dot.0[1] < 90)
        );
        assert!(words(" \n ", 0).is_none());
    }

    #[test]
    fn colors_are_read() {
        assert_eq!(color_of("#ff0000", 1.), rgba(0xff00_00ff));
        assert_eq!(color_of("wrong", 1.), rgba(0x0000_00ff));
    }
}

// endregion: --- Tests
