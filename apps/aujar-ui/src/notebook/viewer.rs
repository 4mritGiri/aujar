//! A picture over all of the window: the ones around it, zoom, copy, save, turn, and the
//! picture editor of the snipping tool for the rest.

use super::Notebook;
use crate::theme::rounded_px;
use aujar_vault::notes::{Note, NoteKind, blocks, files};
use gpui::{
    AnyElement, App, ClipboardItem, Context, Image, ImageFormat, KeyDownEvent, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, ScrollDelta, ScrollEvent,
    SharedString, Window, div, img, point, prelude::*, px, rgb, rgba,
};
use image::RgbaImage;
use std::path::{Path, PathBuf};

const STEPS: [f32; 12] = [0.1, 0.25, 0.33, 0.5, 0.67, 0.75, 1., 1.5, 2., 3., 5., 8.];
/// Room around a picture that fits.
const AROUND: (f32, f32) = (60., 104.);

/// A picture in a note.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Shot {
    /// As the note calls it.
    pub(super) path: String,
    pub(super) caption: String,
    pub(super) note: String,
}

/// The sizes of pictures by their files.
pub(super) type Shapes = std::cell::RefCell<std::collections::HashMap<PathBuf, Option<(f32, f32)>>>;

/// A picture as a note calls it, and its reduced copy.
pub(super) type Small = std::cell::RefCell<std::collections::HashMap<String, PathBuf>>;

pub(super) struct Viewer {
    shots: Vec<Shot>,
    at: usize,
    /// How large the file's picture is; `None` when it cannot be read.
    size: Option<(f32, f32)>,
    /// Pixels of the window for each of the picture; `None` fits it in.
    zoom: Option<f32>,
    pan: Point<Pixels>,
    /// Where the mouse went down on it, and how far it was moved then.
    drag: Option<(Point<Pixels>, Point<Pixels>)>,
}

fn is_drawing(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ending| crate::thumbs::is_svg(&ending.to_string_lossy()))
}

fn size_of(path: &Path) -> Option<(f32, f32)> {
    let (wide, high) = if is_drawing(path) {
        crate::thumbs::svg_size(path)?
    } else {
        // By what is in it: many a `.png` is a WebP.
        image::ImageReader::open(path)
            .ok()?
            .with_guessed_format()
            .ok()?
            .into_dimensions()
            .ok()?
    };

    (wide > 0 && high > 0).then_some((wide as f32, high as f32))
}

/// The zoom at which `size` fits into `room`: never larger than it is.
fn fitted((wide, high): (f32, f32), room: (f32, f32)) -> f32 {
    (room.0 / wide).min(room.1 / high).clamp(0.01, 1.)
}

/// The next step up or down from `zoom`.
fn stepped(zoom: f32, closer: bool) -> f32 {
    let mut steps = STEPS.into_iter();

    if closer {
        steps.find(|step| *step > zoom * 1.01)
    } else {
        steps.rfind(|step| *step < zoom * 0.99)
    }
    .unwrap_or(zoom)
}

/// The pictures in `text`, in order.
pub(super) fn shots(note: &str, text: &str) -> Vec<Shot> {
    blocks::parse(text)
        .into_iter()
        .filter_map(|block| match block.kind {
            blocks::Kind::File {
                picture: true,
                path,
            } => Some(Shot {
                path,
                caption: block.text,
                note: note.to_owned(),
            }),
            _ => None,
        })
        .collect()
}

/// The same picture on the note's shelf.
fn swap_gathered(note: &mut Note, old: &str, new: &str) {
    for clip in note.gathered.iter_mut().filter(|clip| clip.file == old) {
        new.clone_into(&mut clip.file);
    }
}

/// `picture` as the bytes of a file that ends like `path`; PNG for those that are not written.
fn encoded(picture: &RgbaImage, path: &str) -> Result<(Vec<u8>, &'static str), String> {
    let jpeg = [".jpg", ".jpeg"]
        .iter()
        .any(|ending| path.to_lowercase().ends_with(ending))
        && picture.pixels().all(|pixel| pixel.0[3] == 255);
    let mut bytes = std::io::Cursor::new(Vec::new());
    let written = if jpeg {
        let encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, 92);

        image::DynamicImage::ImageRgba8(picture.clone())
            .to_rgb8()
            .write_with_encoder(encoder)
    } else {
        picture.write_to(&mut bytes, image::ImageFormat::Png)
    };

    written.map_err(|error| error.to_string())?;
    Ok((bytes.into_inner(), if jpeg { "a.jpg" } else { "a.png" }))
}

impl Notebook {
    /// Show `path` with the pictures around it.
    pub(super) fn view_picture(
        &mut self,
        shots: Vec<Shot>,
        path: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Those on the web or missing have no file to show.
        let shots: Vec<Shot> = shots
            .into_iter()
            .filter(|shot| self.file_of(&shot.path).is_some())
            .collect();
        let Some(at) = shots.iter().position(|shot| shot.path == path) else {
            return;
        };

        self.viewer = Some(Viewer {
            shots,
            at,
            size: None,
            zoom: None,
            pan: Point::default(),
            drag: None,
        });
        self.show_shot(at, cx);
        window.focus(&self.focus_handle, cx);
    }

    /// The pictures of the open note.
    pub(super) fn view_in_note(&mut self, path: &str, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(form) = &self.form {
            let note = form.note(cx);
            let shots = shots(form.id().unwrap_or_default(), &note.text);

            self.view_picture(shots, path, window, cx);
        } else if let Some(doc) = self.doc() {
            let shots = shots("", &doc.text(cx));

            self.view_picture(shots, path, window, cx);
        }
    }

    /// How large the picture in `file` is.
    pub(super) fn shape_of(&self, file: &Path) -> Option<(f32, f32)> {
        *self
            .shapes
            .borrow_mut()
            .entry(file.to_owned())
            .or_insert_with(|| size_of(file))
    }

    /// The reduced copy of the picture a note calls `path`. It is made when it is first asked
    /// for: photos at full size would fill the memory on a page of cards.
    pub(super) fn small_of(&self, path: &str, cx: &mut Context<Self>) -> Option<PathBuf> {
        if let Some(small) = self.small.borrow().get(path) {
            return Some(small.clone());
        }

        let file = self.file_of(path)?;
        let small = crate::support::files::thumb_prefix(&file).with_extension("png");

        if small.is_file() {
            self.small
                .borrow_mut()
                .insert(path.to_owned(), small.clone());
            return Some(small);
        }

        // Not one that is being made, or could not be.
        if crate::thumbs::begin(&file) {
            cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .spawn(async move {
                        let made = crate::thumbs::make(&file);

                        crate::thumbs::finish(&file, made);
                    })
                    .await;

                let _ = this.update(cx, |_, cx| cx.notify());
            })
            .detach();
        }

        None
    }

    fn file_of(&self, path: &str) -> Option<PathBuf> {
        self.picture_file(path).filter(|file| file.is_file())
    }

    fn shot(&self) -> Option<(&Viewer, &Shot, PathBuf)> {
        let viewer = self.viewer.as_ref()?;
        let shot = viewer.shots.get(viewer.at)?;

        Some((viewer, shot, self.file_of(&shot.path)?))
    }

    fn show_shot(&mut self, at: usize, cx: &mut Context<Self>) {
        let size = self
            .viewer
            .as_ref()
            .and_then(|viewer| viewer.shots.get(at))
            .and_then(|shot| self.file_of(&shot.path))
            .and_then(|file| size_of(&file));

        if let Some(viewer) = &mut self.viewer {
            viewer.at = at;
            viewer.size = size;
            viewer.zoom = None;
            viewer.pan = Point::default();
            viewer.drag = None;
        }

        cx.notify();
    }

    fn step_shot(&mut self, back: bool, cx: &mut Context<Self>) {
        if let Some(viewer) = &self.viewer {
            let count = viewer.shots.len();
            let at = (viewer.at + if back { count - 1 } else { 1 }) % count;

            self.show_shot(at, cx);
        }
    }

    fn zoom_of(&self, viewer: &Viewer, window: &Window) -> f32 {
        let room = self.room(window);
        let size = viewer.size.unwrap_or((1., 1.));

        viewer.zoom.unwrap_or_else(|| {
            fitted(
                size,
                (
                    f32::from(room.width) - AROUND.0 * 2.,
                    f32::from(room.height) - AROUND.1 * 2.,
                ),
            )
        })
    }

    /// Whether `at`, from the corner of this part of the window, is on the picture.
    fn is_on_shot(&self, at: Point<Pixels>, window: &Window) -> bool {
        let Some(viewer) = &self.viewer else {
            return false;
        };
        let Some((wide, high)) = viewer.size else {
            return false;
        };
        let zoom = self.zoom_of(viewer, window);
        let room = self.room(window);
        let off = at - viewer.pan - point(room.width / 2., room.height / 2.);

        off.x.abs() <= px(wide * zoom / 2.) && off.y.abs() <= px(high * zoom / 2.)
    }

    /// Zoom, with what is at `around` staying there; `None` for the middle.
    fn zoom_shot(
        &mut self,
        to: Option<f32>,
        around: Option<Point<Pixels>>,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let Some(viewer) = &self.viewer else {
            return;
        };
        let before = self.zoom_of(viewer, window);
        let room = self.room(window);
        let middle = point(room.width / 2., room.height / 2.);

        if let Some(viewer) = &mut self.viewer {
            viewer.pan = match to {
                Some(to) => {
                    let off = around.unwrap_or(middle) - middle;

                    off - (off - viewer.pan) * (to / before)
                }
                None => Point::default(),
            };
            viewer.zoom = to;
        }

        cx.notify();
    }

    /// Keys while a picture is shown; the rest of the window gets none.
    pub(super) fn viewer_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(viewer) = &self.viewer else {
            return false;
        };
        let zoom = self.zoom_of(viewer, window);
        let modifiers = &event.keystroke.modifiers;
        let command = modifiers.control || modifiers.platform;

        match event.keystroke.key.as_str() {
            "escape" | "space" => self.viewer = None,
            "left" | "up" | "pageup" => self.step_shot(true, cx),
            "right" | "down" | "pagedown" => self.step_shot(false, cx),
            "+" | "=" => self.zoom_shot(Some(stepped(zoom, true)), None, window, cx),
            "-" => self.zoom_shot(Some(stepped(zoom, false)), None, window, cx),
            "0" => self.zoom_shot(None, None, window, cx),
            "1" => self.zoom_shot(Some(1.), None, window, cx),
            "c" if command => self.copy_shot(cx),
            "s" if command => self.save_shot(cx),
            "r" => self.turn_shot(modifiers.shift, cx),
            "e" => self.edit_shot(window, cx),
            _ => {}
        }

        cx.notify();
        true
    }

    fn copy_shot(&mut self, cx: &mut Context<Self>) {
        if let Some((_, _, file)) = self.shot() {
            self.copy_file(&file, cx);
        }
    }

    /// Copy a picture of the open note.
    pub(super) fn copy_in_note(&mut self, path: &str, cx: &mut Context<Self>) {
        if let Some(file) = self.file_of(path) {
            self.copy_file(&file, cx);
        }
    }

    fn copy_file(&mut self, file: &Path, cx: &mut Context<Self>) {
        let format = match file
            .extension()
            .map(|ending| ending.to_string_lossy().to_lowercase())
            .as_deref()
        {
            Some("png") => Some(ImageFormat::Png),
            Some("jpg" | "jpeg") => Some(ImageFormat::Jpeg),
            Some("webp") => Some(ImageFormat::Webp),
            Some("gif") => Some(ImageFormat::Gif),
            Some("bmp") => Some(ImageFormat::Bmp),
            _ => None,
        };
        // Few programs take a drawing: they get a picture of it.
        let picture = match format {
            Some(format) => std::fs::read(file).ok().map(|bytes| (format, bytes)),
            None => std::fs::read_to_string(file)
                .ok()
                .and_then(|svg| crate::thumbs::svg_to_png(&svg, 2.))
                .map(|bytes| (ImageFormat::Png, bytes)),
        };

        match picture {
            Some((format, bytes)) => {
                cx.write_to_clipboard(ClipboardItem::new_image(&Image::from_bytes(format, bytes)));
                self.say("Picture copied");
            }
            None => self.fail("The picture could not be read"),
        }

        cx.notify();
    }

    fn save_shot(&mut self, cx: &mut Context<Self>) {
        let Some((_, shot, file)) = self.shot() else {
            return;
        };
        let ending = file
            .extension()
            .map(|ending| ending.to_string_lossy().into_owned())
            .unwrap_or_default();
        let name = super::notes::file_name(&shot.caption, "picture", &ending);

        self.save_as(
            name,
            move || std::fs::read(&file).map_err(|error| error.to_string()),
            cx,
        );
    }

    /// Why the picture shown stays as it is.
    fn shot_is_fixed(&self) -> Option<&'static str> {
        let (_, shot, file) = self.shot()?;
        let locked = self
            .notes
            .get(&shot.note)
            .is_some_and(|note| self.notes.is_locked(note));

        if locked {
            Some("The note is locked")
        } else if is_drawing(&file) {
            Some("A drawing (SVG) cannot be edited here")
        } else {
            None
        }
    }

    /// Turn it by a quarter.
    fn turn_shot(&mut self, back: bool, cx: &mut Context<Self>) {
        if let Some(why) = self.shot_is_fixed() {
            self.fail(why);
            return;
        }

        let Some((_, shot, file)) = self.shot() else {
            return;
        };
        let shot = shot.clone();

        match image::open(&file) {
            Ok(picture) => {
                let turned = if back {
                    picture.rotate270()
                } else {
                    picture.rotate90()
                };
                let kept = self.keep_picture(&shot, &turned.to_rgba8(), cx);

                self.report(kept);
            }
            Err(error) => self.fail(format!("The picture could not be read: {error}")),
        }

        cx.notify();
    }

    /// Open the editor on it; Save there puts the new picture into the note.
    fn edit_shot(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        if let Some(why) = self.shot_is_fixed() {
            self.fail(why);
            return;
        }

        if let Some((_, shot, file)) = self.shot() {
            self.edit_file(shot.clone(), &file, cx);
        }
    }

    /// Open the editor on a picture of the open note.
    pub(super) fn edit_in_note(
        &mut self,
        path: &str,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // The new one is put into the saved note.
        self.save_note(cx);

        let Some(file) = self.file_of(path) else {
            return;
        };
        let note = self.form.as_ref().and_then(|form| form.id());
        let shot = Shot {
            path: path.to_owned(),
            caption: String::new(),
            note: note.unwrap_or_default().to_owned(),
        };

        if is_drawing(&file) {
            self.fail("A drawing (SVG) cannot be edited here");
            cx.notify();
        } else {
            self.edit_file(shot, &file, cx);
        }
    }

    fn edit_file(&mut self, shot: Shot, file: &Path, cx: &mut Context<Self>) {
        match image::open(file) {
            Ok(picture) => {
                let this = cx.entity().downgrade();

                crate::snip_result::edit(
                    cx,
                    picture.to_rgba8(),
                    Box::new(move |picture, cx: &mut App| {
                        this.update(cx, |this, cx| {
                            let kept = this.keep_picture(&shot, &picture, cx);

                            if kept.is_ok() {
                                this.say(
                                    "The picture is changed. The note's history has the old one",
                                );
                            }

                            cx.notify();
                            kept
                        })
                        .unwrap_or_else(|_| {
                            Err("The notes were closed. Copy or pin the picture instead".to_owned())
                        })
                    }),
                );
            }
            Err(error) => self.fail(format!("The picture could not be read: {error}")),
        }
    }

    /// Put `picture` in the place of `shot`, as a file of its own: earlier versions of the note
    /// still have the old one.
    fn keep_picture(
        &mut self,
        shot: &Shot,
        picture: &RgbaImage,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let (bytes, name) = encoded(picture, &shot.path)?;
        let new =
            files::keep(self.notes.path(), name, &bytes).map_err(|error| error.to_string())?;
        let open = self
            .form
            .as_ref()
            .is_some_and(|form| form.id().unwrap_or_default() == shot.note);

        // What is typed there first, then the picture as a step of its own that is kept.
        self.save_note(cx);

        if !shot.note.is_empty() {
            let swapped = self
                .notes
                .rewrite(&shot.note, crate::support::time::now_secs(), true, |note| {
                    if note.kind != NoteKind::Database {
                        note.text = note.text.replace(&shot.path, &new);
                    }

                    swap_gathered(note, &shot.path, &new);
                })
                .map_err(|error| error.to_string())?;

            if !swapped {
                return Err("The note is not there any more".to_owned());
            }
        }

        if open {
            self.saw_note();

            if let Some(form) = self.form.as_mut() {
                swap_gathered(&mut form.note, &shot.path, &new);
            }

            self.swap_picture(&shot.path, &new, cx);
        }

        if self.shelf.is_some() {
            self.fill_shelf();
        }

        if let Some(viewer) = &mut self.viewer {
            for other in &mut viewer.shots {
                if other.path == shot.path {
                    other.path.clone_from(&new);
                }
            }

            let at = viewer.at;

            self.show_shot(at, cx);
        }

        Ok(())
    }

    // ---- Drawing ---------------------------------------------------------------------------

    pub(super) fn picture_viewer(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let (viewer, shot, file) = self.shot()?;
        let zoom = self.zoom_of(viewer, window);
        let count = viewer.shots.len();
        let fixed = self.shot_is_fixed().is_some();
        let room = self.room(window);
        let ink = 0xe9ebf0;
        let tool = |id: &'static str, icon: &'static str, tip: &'static str| {
            rounded_px(div(), 8.)
                .id(id)
                .size(px(32.))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(|style| style.bg(rgba(0xffffff1f)))
                .tooltip(self.look.tip(tip))
                .child(self.icon(icon, 16., ink))
        };
        let line = || div().w(px(1.)).h(px(18.)).mx(px(5.)).bg(rgba(0xffffff24));
        let shown = match viewer.size {
            Some((wide, high)) => {
                let (wide, high) = (px(wide * zoom), px(high * zoom));

                div()
                    .absolute()
                    .left((room.width - wide) / 2. + viewer.pan.x)
                    .top((room.height - high) / 2. + viewer.pan.y)
                    .w(wide)
                    .h(high)
                    .child(img(file).size_full())
                    .into_any_element()
            }
            None => div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .text_color(rgb(ink))
                .child("This picture cannot be shown")
                .into_any_element(),
        };
        let bar = rounded_px(div(), 12.)
            .id("viewer-bar")
            .occlude()
            .flex()
            .items_center()
            .p(px(5.))
            .bg(rgb(0x1d1f24))
            .border_1()
            .border_color(rgba(0xffffff1f))
            .text_size(px(12.5))
            .text_color(rgb(ink))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .when(count > 1, |this| {
                this.child(
                    tool("shot-back", "icons/chevron-left.svg", "Before   Left")
                        .on_click(cx.listener(|this, _, _, cx| this.step_shot(true, cx))),
                )
                .child(
                    div()
                        .min_w(px(34.))
                        .text_center()
                        .child(format!("{}/{count}", viewer.at + 1)),
                )
                .child(
                    tool("shot-next", "icons/chevron-right.svg", "Next   Right")
                        .on_click(cx.listener(|this, _, _, cx| this.step_shot(false, cx))),
                )
                .child(line())
            })
            .child(
                tool("shot-out", "icons/zoom-out.svg", "Zoom out   -").on_click(cx.listener(
                    move |this, _, window, cx| {
                        this.zoom_shot(Some(stepped(zoom, false)), None, window, cx);
                    },
                )),
            )
            .child(
                rounded_px(div(), 6.)
                    .id("shot-fit")
                    .min_w(px(48.))
                    .py(px(4.))
                    .text_center()
                    .cursor_pointer()
                    .hover(|style| style.bg(rgba(0xffffff1f)))
                    .tooltip(self.look.tip("Fit into the window   0"))
                    .child(format!("{:.0}%", zoom * 100.))
                    .on_click(
                        cx.listener(|this, _, window, cx| this.zoom_shot(None, None, window, cx)),
                    ),
            )
            .child(
                tool("shot-in", "icons/zoom-in.svg", "Zoom in   +").on_click(cx.listener(
                    move |this, _, window, cx| {
                        this.zoom_shot(Some(stepped(zoom, true)), None, window, cx);
                    },
                )),
            )
            .child(
                tool("shot-real", "icons/actual-size.svg", "Its own size   1").on_click(
                    cx.listener(|this, _, window, cx| this.zoom_shot(Some(1.), None, window, cx)),
                ),
            )
            .child(line())
            .when(!fixed, |this| {
                this.child(
                    tool("shot-turn", "icons/rotate.svg", "Turn   R")
                        .on_click(cx.listener(|this, _, _, cx| this.turn_shot(false, cx))),
                )
                .child(
                    tool(
                        "shot-edit",
                        "icons/pen.svg",
                        "Crop, draw, write, hide\u{2026}   E",
                    )
                    .on_click(cx.listener(|this, _, window, cx| this.edit_shot(window, cx))),
                )
                .child(line())
            })
            .child(
                tool("shot-copy", "icons/copy.svg", "Copy   Ctrl+C")
                    .on_click(cx.listener(|this, _, _, cx| this.copy_shot(cx))),
            )
            .child(
                tool(
                    "shot-save",
                    "icons/download.svg",
                    "Save as\u{2026}   Ctrl+S",
                )
                .on_click(cx.listener(|this, _, _, cx| this.save_shot(cx))),
            );
        let caption = (!shot.caption.trim().is_empty()).then(|| {
            div()
                .max_w(px(620.))
                .truncate()
                .px_3()
                .py(px(3.))
                .rounded(px(8.))
                .bg(rgba(0x000000a0))
                .text_size(px(12.5))
                .text_color(rgb(0xc9ccd4))
                .child(SharedString::from(shot.caption.trim().to_owned()))
        });

        Some(
            div()
                .id("viewer")
                .absolute()
                .inset_0()
                .occlude()
                .overflow_hidden()
                .bg(rgba(0x0b0c0fd6))
                .cursor(if viewer.zoom.is_some() {
                    gpui::CursorStyle::OpenHand
                } else {
                    gpui::CursorStyle::Arrow
                })
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, event: &MouseDownEvent, window, cx| {
                        cx.stop_propagation();

                        if event.click_count == 2 {
                            let zoomed = this.viewer.as_ref().is_some_and(|v| v.zoom.is_some());

                            this.zoom_shot(
                                (!zoomed).then_some(1.),
                                Some(event.position - this.origin()),
                                window,
                                cx,
                            );
                        } else if let Some(viewer) = &mut this.viewer {
                            viewer.drag = Some((event.position, viewer.pan));
                        }
                    }),
                )
                .on_mouse_up(
                    MouseButton::Left,
                    cx.listener(|this, event: &MouseUpEvent, window, cx| {
                        let from = this
                            .viewer
                            .as_mut()
                            .and_then(|viewer| viewer.drag.take())
                            .map(|(from, _)| from);
                        let still = from.is_some_and(|from| {
                            let way = event.position - from;

                            way.x.abs() < px(4.) && way.y.abs() < px(4.)
                        });

                        // A click beside the picture closes it.
                        if still && !this.is_on_shot(event.position - this.origin(), window) {
                            this.viewer = None;
                            cx.notify();
                        }
                    }),
                )
                .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                    let Some(viewer) = &mut this.viewer else {
                        return;
                    };

                    if event.pressed_button != Some(MouseButton::Left) {
                        viewer.drag = None;
                    } else if let Some((from, pan)) = viewer.drag {
                        viewer.pan = pan + (event.position - from);
                        cx.notify();
                    }
                }))
                .on_scroll(cx.listener(|this, event: &ScrollEvent, window, cx| {
                    let up = match event.delta {
                        ScrollDelta::Pixels(delta) => f32::from(delta.y) / 120.,
                        ScrollDelta::Lines(delta) => delta.y / 3.,
                    };

                    cx.stop_propagation();

                    if let Some(viewer) = &this.viewer
                        && up != 0.
                    {
                        let zoom = this.zoom_of(viewer, window);
                        let to = (zoom * 1.25_f32.powf(up.clamp(-2., 2.))).clamp(0.05, 16.);

                        this.zoom_shot(Some(to), Some(event.position - this.origin()), window, cx);
                    }
                }))
                .child(shown)
                .child(
                    div()
                        .absolute()
                        .left_0()
                        .right_0()
                        .bottom(px(18.))
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap_2()
                        .children(caption)
                        .child(bar),
                )
                .child(
                    div().absolute().top(px(16.)).right(px(18.)).child(
                        tool("viewer-close", "icons/x.svg", "Close   Esc")
                            .rounded_full()
                            .bg(rgb(0x1d1f24))
                            .border_1()
                            .border_color(rgba(0xffffff1f))
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.viewer = None;
                                cx.notify();
                            })),
                    ),
                )
                .into_any_element(),
        )
    }
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_fits_and_is_never_blown_up() {
        assert_eq!(fitted((2000., 1000.), (1000., 1000.)), 0.5);
        assert_eq!(fitted((100., 100.), (1000., 1000.)), 1.);
        assert_eq!(stepped(0.93, true), 1.);
        assert_eq!(stepped(1., false), 0.75);
        assert_eq!(stepped(8., true), 8.);
        assert_eq!(stepped(0.1, false), 0.1);
    }

    #[test]
    fn a_picture_is_measured_by_what_is_in_it() {
        let file = std::env::temp_dir().join(format!("aujar-webp-{}.png", std::process::id()));
        let mut bytes = std::io::Cursor::new(Vec::new());

        RgbaImage::new(30, 20)
            .write_to(&mut bytes, image::ImageFormat::WebP)
            .unwrap();
        std::fs::write(&file, bytes.into_inner()).unwrap();

        let size = size_of(&file);

        std::fs::remove_file(&file).unwrap();
        assert_eq!(size, Some((30., 20.)));
    }

    #[test]
    fn the_pictures_of_a_note_are_found_in_order() {
        let found = shots(
            "n",
            "![A](files/a.png)\n\ntext\n\n[b.pdf](files/b.pdf)\n\n![](files/c.jpg)",
        );
        let paths: Vec<&str> = found.iter().map(|shot| shot.path.as_str()).collect();

        assert_eq!(paths, ["files/a.png", "files/c.jpg"]);
        assert_eq!(found[0].caption, "A");
    }

    #[test]
    fn an_edited_picture_keeps_its_kind_when_it_can() {
        let solid = RgbaImage::from_pixel(4, 4, image::Rgba([9, 9, 9, 255]));
        let clear = RgbaImage::from_pixel(4, 4, image::Rgba([9, 9, 9, 100]));

        assert_eq!(encoded(&solid, "files/a.JPG").unwrap().1, "a.jpg");
        // JPEG has no clear pixels, and GIF or WebP are not written.
        assert_eq!(encoded(&clear, "files/a.jpg").unwrap().1, "a.png");
        assert_eq!(encoded(&solid, "files/a.webp").unwrap().1, "a.png");
        assert!(image::load_from_memory(&encoded(&solid, "a.jpg").unwrap().0).is_ok());
    }
}

// endregion: --- Tests
