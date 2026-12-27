//! The pictures on a board: read from beside the notes, drawn, and put on it. What the window
//! cannot turn or make see-through (pictures and words) is drawn once by itself, as a tile.

use super::{BoardUi, paint::Eye};
use crate::{notebook::Notebook, notebook::notes::NoteForm, snip::render_image, thumbs};
use aujar_vault::notes::{
    arrange::{from_data, to_data},
    board::{At, Board, Element, Shot, Tint},
    files,
};
use gpui::{Bounds, Context, RenderImage, SharedString, Window, point, px, size};
use image::RgbaImage;
use std::{
    cell::RefCell,
    collections::HashMap,
    io::Cursor,
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
};

/// The longest side a picture is kept with in memory, and the one of a tile.
const LARGEST: u32 = 2048;
const TILE: f64 = 2048.;
/// How long the longest side of a new picture is on the board.
const NEW: f64 = 480.;
/// Tiles kept.
const TILES: usize = 48;
/// Around a tile, for letters that go over their line.
const MARGIN: f64 = 8.;

/// A picture ready to be drawn.
struct Loaded {
    image: Arc<RenderImage>,
    size: At,
    /// Itself, as an address for a tile.
    data: Arc<str>,
}

#[derive(Default)]
struct Kept {
    /// By their names on the board; `None` while they are read, or when they cannot be.
    pictures: HashMap<String, Option<Loaded>>,
    tiles: HashMap<String, (Arc<RenderImage>, u64)>,
    /// What the web pages look like now, by their elements, and the same as a JPEG in base64.
    pages: HashMap<String, (Arc<RenderImage>, String)>,
    /// Counts what was drawn, to know which tile was not for the longest time.
    turn: u64,
    gone: Vec<Arc<RenderImage>>,
}

#[derive(Clone, Default)]
pub(super) struct Store(Rc<RefCell<Kept>>);

fn mime(extension: &str) -> &'static str {
    match extension {
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "bmp" => "image/bmp",
        "svg" => "image/svg+xml",
        _ => "image/png",
    }
}

fn extension_for(mime: &str) -> &'static str {
    match mime {
        "image/jpeg" | "image/jpg" => "jpg",
        "image/gif" => "gif",
        "image/webp" => "webp",
        "image/bmp" => "bmp",
        "image/svg+xml" => "svg",
        _ => "png",
    }
}

/// A picture's file as a `data:` address.
pub(super) fn embed(notes_file: &Path, path: &str) -> Option<String> {
    if path.starts_with("data:") {
        return Some(path.to_owned());
    }

    let file = files::find(notes_file, path)?;
    let bytes = std::fs::read(&file).ok()?;

    Some(to_data(mime(&thumbs::extension_of(&file)), &bytes))
}

/// Read a picture, with how large it is.
fn read(bytes: &[u8], svg: bool) -> Option<(RgbaImage, At)> {
    if svg {
        let picture = thumbs::svg_to_picture(std::str::from_utf8(bytes).ok()?, 2.)?;
        let size = (
            f64::from(picture.width()) / 2.,
            f64::from(picture.height()) / 2.,
        );

        return Some((picture, size));
    }

    let picture = image::ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?
        .decode()
        .ok()?;
    let size = (f64::from(picture.width()), f64::from(picture.height()));
    let picture = if picture.width().max(picture.height()) > LARGEST {
        picture.thumbnail(LARGEST, LARGEST)
    } else {
        picture
    };

    Some((picture.to_rgba8(), size))
}

fn ready(bytes: &[u8], svg: bool) -> Option<Loaded> {
    let (picture, size) = read(bytes, svg)?;
    let mut png = Vec::new();

    // A smaller one is enough for tiles, and quicker.
    image::DynamicImage::ImageRgba8(picture.clone())
        .thumbnail(1024, 1024)
        .write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png)
        .ok()?;

    Some(Loaded {
        image: render_image(&picture),
        size,
        data: to_data("image/png", &png).into(),
    })
}

/// Read what a board calls `address`: a path beside the notes, or the picture itself.
fn load(notes_file: &Path, address: &str) -> Option<Loaded> {
    if address.starts_with("data:") {
        let (mime, bytes) = from_data(address)?;

        return ready(&bytes, mime == "image/svg+xml");
    }

    let file = files::find(notes_file, address)?;

    ready(
        &std::fs::read(&file).ok()?,
        thumbs::is_svg(&thumbs::extension_of(&file)),
    )
}

impl Store {
    /// How large a picture is, in dots.
    pub(super) fn size(&self, file: &str) -> Option<At> {
        self.0
            .borrow()
            .pictures
            .get(file)?
            .as_ref()
            .map(|loaded| loaded.size)
    }

    fn put(&self, file: String, loaded: Option<Loaded>) {
        self.0.borrow_mut().pictures.insert(file, loaded);
    }

    pub(super) fn put_page(&self, id: String, image: Arc<RenderImage>, data: String) {
        let mut kept = self.0.borrow_mut();

        if let Some((before, _)) = kept.pages.insert(id, (image, data)) {
            kept.gone.push(before);
        }
    }

    pub(super) fn drop_page(&self, id: &str) {
        let mut kept = self.0.borrow_mut();

        if let Some((before, _)) = kept.pages.remove(id) {
            kept.gone.push(before);
        }
    }

    pub(super) fn page_text(&self, id: &str) -> Option<String> {
        let kept = self.0.borrow();

        kept.pages
            .get(id)
            .map(|(_, data)| format!("data:image/jpeg;base64,{data}"))
    }

    /// Paint a web page as it is now.
    pub(super) fn paint_page(&self, element: &Element, eye: Eye, window: &mut Window) {
        let (left, top, right, bottom) = element.bounds();
        let area = Bounds::from_corners(eye.see((left, top)), eye.see((right, bottom)));
        let image = self
            .0
            .borrow()
            .pages
            .get(&element.id)
            .map(|(image, _)| image.clone());

        if let Some(image) = image {
            let _ = window.paint_image(area, area, gpui::Corners::all(px(6.)), image, 0, false);
        }

        window.paint_quad(gpui::quad(
            area,
            px(6.),
            gpui::rgba(0),
            px(1.),
            gpui::rgba(0x8888_8866),
            gpui::BorderStyle::Solid,
        ));
    }

    /// Paint a picture, or an empty frame until it is there.
    pub(super) fn paint(&self, element: &Element, eye: Eye, window: &mut Window) {
        let (left, top, right, bottom) = element.bounds();
        let area = Bounds::from_corners(eye.see((left, top)), eye.see((right, bottom)));
        let found = {
            let kept = self.0.borrow();

            element
                .file()
                .and_then(|file| kept.pictures.get(file)?.as_ref())
                .map(|loaded| (loaded.image.clone(), loaded.data.clone()))
        };
        let Some((image, data)) = found else {
            window.paint_quad(gpui::quad(
                area,
                px(4.),
                gpui::rgba(0x8888_8822),
                px(1.),
                gpui::rgba(0x8888_8866),
                gpui::BorderStyle::Dashed,
            ));
            return;
        };

        if element.angle != 0. || element.opacity < 100. {
            self.tile(element, None, &data, eye, window);
            return;
        }

        let (left, top, right, bottom) = element.uncropped();
        let whole = Bounds::from_corners(eye.see((left, top)), eye.see((right, bottom)));
        let radius = if element.roundness.is_some() {
            px((8. * eye.zoom) as f32)
        } else {
            px(0.)
        };
        let _ = window.paint_image(area, whole, gpui::Corners::all(radius), image, 0, false);
    }

    /// Paint words that are turned.
    pub(super) fn paint_turned(
        &self,
        element: &Element,
        ink: (u32, &SharedString),
        eye: Eye,
        window: &mut Window,
    ) {
        self.tile(element, Some(ink), "", eye, window);
    }

    fn tile(
        &self,
        element: &Element,
        ink: Option<(u32, &SharedString)>,
        data: &str,
        eye: Eye,
        window: &mut Window,
    ) {
        let mut element = element.clone();

        if let Some((ink, _)) = ink {
            element.stroke_color = format!("#{ink:06x}");
        }

        element.container_id = None;

        let board = Board::of(vec![element]);
        let (Some(area), Some(element)) = (board.around(&[]), board.elements.first()) else {
            return;
        };
        let longest = (area.2 - area.0).max(area.3 - area.1) + 2. * MARGIN;
        let scale = (eye.zoom * f64::from(window.scale_factor())).min(TILE / longest);
        let key = format!(
            "{:?} {:?} {} {} {:.3} {} {:.0} {:.0} {:?} {:.0}",
            element.text,
            ink.map(|(color, family)| (color, family.clone())),
            element.file().unwrap_or_default(),
            element.font_size,
            element.angle,
            element.opacity,
            element.width,
            element.height,
            element.crop(),
            scale * 20.,
        );
        let made = self
            .0
            .borrow()
            .tiles
            .get(&key)
            .map(|(tile, _)| tile.clone());
        let tile = if let Some(tile) = made {
            tile
        } else {
            let family = ink.map_or("", |(_, family)| family.as_ref());
            let svg = board.to_svg(&Shot {
                tint: Tint::default(),
                paper: None,
                only: &[],
                margin: MARGIN,
                faces: [family; 3],
                pictures: &|_| Some(data.to_owned()),
                day: &|_| String::new(),
            });
            let Some(picture) = svg.and_then(|svg| thumbs::svg_to_picture(&svg, scale as f32))
            else {
                return;
            };

            render_image(&picture)
        };

        {
            let mut kept = self.0.borrow_mut();

            kept.turn += 1;

            let turn = kept.turn;

            kept.tiles.insert(key, (tile.clone(), turn));
        }

        let area = super::grown(area, MARGIN);
        let from = eye.see((area.0, area.1));
        let side = |length: f64| px((length * eye.zoom) as f32);
        let area = Bounds::new(
            point(from.x, from.y),
            size(side(area.2 - area.0), side(area.3 - area.1)),
        );
        let _ = window.paint_image(area, area, gpui::Corners::default(), tile, 0, false);
    }

    /// Let go of the tiles not drawn for the longest time.
    pub(super) fn tidy(&self, cx: &mut gpui::App) {
        let mut kept = self.0.borrow_mut();

        while kept.tiles.len() > TILES {
            let Some(oldest) = kept
                .tiles
                .iter()
                .min_by_key(|(_, (_, turn))| *turn)
                .map(|(key, _)| key.clone())
            else {
                break;
            };

            if let Some((tile, _)) = kept.tiles.remove(&oldest) {
                kept.gone.push(tile);
            }
        }

        let gone = std::mem::take(&mut kept.gone);

        drop(kept);

        if gone.is_empty() {
            return;
        }

        // Not while they may still be in the frame being drawn.
        cx.defer(move |cx| {
            for tile in gone {
                cx.drop_image(tile, None);
            }
        });
    }
}

impl Notebook {
    /// Read the pictures of the board that are not there yet.
    pub(super) fn load_pictures(&self, form: &NoteForm, ui: &BoardUi, cx: &mut Context<Self>) {
        let wanted: Vec<(String, String)> = ui
            .board
            .elements
            .iter()
            .filter_map(|element| {
                let file = element.file()?;

                Some((file.to_owned(), ui.board.file(file)?.to_owned()))
            })
            .filter(|(file, _)| !ui.store.0.borrow().pictures.contains_key(file))
            .collect();
        let open = form.title.entity_id();

        for (file, address) in wanted {
            ui.store.put(file.clone(), None);

            let notes_file = self.notes.path().to_owned();

            cx.spawn(async move |this, cx| {
                let loaded = cx
                    .background_executor()
                    .spawn(async move { load(&notes_file, &address) })
                    .await;
                let _ = this.update(cx, |this, cx| {
                    if this.form.as_ref().map(|form| form.title.entity_id()) == Some(open)
                        && let Some(ui) = this.board()
                    {
                        ui.store.put(file, loaded);
                        cx.notify();
                    }
                });
            })
            .detach();
        }
    }

    /// Copy these pictures beside the notes and put them on the board, around `at`.
    pub(super) fn add_pictures(
        &mut self,
        paths: Vec<PathBuf>,
        at: Option<At>,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let read = move || {
            paths
                .into_iter()
                .map(|path| {
                    let extension = thumbs::extension_of(&path);

                    if thumbs::is_picture(&extension) || thumbs::is_svg(&extension) {
                        std::fs::read(&path)
                            .map(|bytes| (bytes, extension))
                            .map_err(|error| error.to_string())
                    } else {
                        Err(format!("{} is no picture", path.display()))
                    }
                })
                .collect()
        };

        self.put_pictures(read, at, window, cx);
    }

    pub(super) fn put_pictures(
        &mut self,
        read: impl FnOnce() -> Vec<Result<(Vec<u8>, String), String>> + Send + 'static,
        at: Option<At>,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let Some(open) = self.form.as_ref().map(|form| form.title.entity_id()) else {
            return;
        };
        let notes_file = self.notes.path().to_owned();
        let work = move || -> Vec<Result<(String, &'static str, Loaded), String>> {
            read()
                .into_iter()
                .map(|read| {
                    let (bytes, extension) = read?;
                    let loaded = ready(&bytes, thumbs::is_svg(&extension))
                        .ok_or("The picture cannot be read")?;
                    let name = format!("picture.{extension}");
                    let path = files::keep(&notes_file, &name, &bytes)
                        .map_err(|error| format!("The picture was not kept: {error}"))?;

                    Ok((path, mime(&extension), loaded))
                })
                .collect()
        };

        cx.spawn_in(window, async move |this, cx| {
            let done = cx.background_executor().spawn(async move { work() }).await;
            let _ = this.update(cx, |this, cx| {
                // Another note was opened while they were copied.
                if this.form.as_ref().map(|form| form.title.entity_id()) != Some(open) {
                    return;
                }

                let mut put = Vec::new();

                for done in done {
                    match done {
                        Ok(picture) => put.push(picture),
                        Err(error) => this.fail(error),
                    }
                }

                if let Some(ui) = this.board_mut().filter(|_| !put.is_empty()) {
                    ui.put_pictures(put, at);
                    this.note_changed(cx);
                }

                cx.notify();
            });
        })
        .detach();
    }

    /// Keep the pictures that came in a pasted or opened board beside the notes, so that the
    /// note itself stays small.
    pub(super) fn keep_pictures(&mut self, board: &mut Board) {
        let inside: Vec<(String, String)> = board
            .files
            .keys()
            .filter_map(|id| Some((id.clone(), board.file(id)?.to_owned())))
            .filter(|(_, address)| address.starts_with("data:"))
            .collect();

        for (id, address) in inside {
            let Some((mime, bytes)) = from_data(&address) else {
                continue;
            };
            let name = format!("picture.{}", extension_for(mime));

            match files::keep(self.notes.path(), &name, &bytes) {
                Ok(path) => {
                    let new = board.add_file(&path, mime);

                    for element in &mut board.elements {
                        if element.file() == Some(id.as_str()) {
                            element.rest.insert("fileId".to_owned(), new.clone().into());
                        }
                    }
                }
                Err(error) => self.fail(format!("The picture was not kept: {error}")),
            }
        }
    }
}

impl BoardUi {
    fn put_pictures(&mut self, pictures: Vec<(String, &'static str, Loaded)>, at: Option<At>) {
        let (mut x, mut y) = at.unwrap_or_else(|| self.middle());

        self.remember();
        self.picked.clear();

        for (path, mime, loaded) in pictures {
            let scale = (NEW / loaded.size.0.max(loaded.size.1)).min(1.);
            let (wide, high) = (loaded.size.0 * scale, loaded.size.1 * scale);
            let file = self.board.add_file(&path, mime);
            let mut picture = Element {
                kind: "image".to_owned(),
                x: x - wide / 2.,
                y: y - high / 2.,
                width: wide,
                height: high,
                stroke_color: "transparent".to_owned(),
                ..Element::default()
            };

            picture
                .rest
                .insert("fileId".to_owned(), file.clone().into());
            picture.rest.insert("status".to_owned(), "saved".into());
            self.store.put(file, Some(loaded));

            let id = self.board.add(picture);

            self.board.settle(std::slice::from_ref(&id));
            self.picked.push(id);
            x += 24.;
            y += 24.;
        }

        self.tool = super::Tool::Select;
    }
}
