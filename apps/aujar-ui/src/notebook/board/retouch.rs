//! What can be done to a picture on a board: its background goes, or it becomes a pencil drawing. The file it came
//! from stays as it is, so Ctrl+Z brings it back.

use crate::{notebook::Notebook, thumbs};
use aujar_cutout::{Cutter, QUICK, Size, pencil};
use aujar_vault::notes::{arrange::from_data, files};
use gpui::Context;
use image::RgbaImage;
use std::{
    io::Cursor,
    path::{Path, PathBuf},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Retouch {
    CutOut,
    Pencil,
}

/// A better network, when there is one: any of the U²-Net family, IS-Net too.
fn own_model() -> PathBuf {
    aujar_config::platform::state_dir().join("models/cutout.onnx")
}

fn cutter() -> Result<Cutter, String> {
    let own = std::fs::read(own_model())
        .ok()
        .and_then(|model| Cutter::new(model).ok());

    match own {
        Some(own) => Ok(own),
        None => Cutter::new(QUICK.to_vec()).map_err(|error| error.to_string()),
    }
}

/// The picture a board calls `address`, in all its dots.
fn whole(notes_file: &Path, address: &str) -> Option<RgbaImage> {
    let (bytes, svg) = if let Some((mime, bytes)) = from_data(address) {
        (bytes, mime == "image/svg+xml")
    } else {
        let file = files::find(notes_file, address)?;

        (
            std::fs::read(&file).ok()?,
            thumbs::is_svg(&thumbs::extension_of(&file)),
        )
    };

    if svg {
        return thumbs::svg_to_picture(std::str::from_utf8(&bytes).ok()?, 2.);
    }

    image::ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?
        .decode()
        .ok()
        .map(|picture| picture.to_rgba8())
}

fn retouched(notes_file: &Path, address: &str, how: Retouch) -> Result<Vec<u8>, String> {
    let mut picture = whole(notes_file, address).ok_or("The picture cannot be read")?;
    let size = Size {
        wide: picture.width() as usize,
        high: picture.height() as usize,
    };

    match how {
        Retouch::CutOut => cutter()?.cut(&mut picture, size),
        Retouch::Pencil => pencil::drawn(&mut picture, size),
    }
    .map_err(|error| format!("Not done: {error}"))?;

    let mut png = Vec::new();

    picture
        .write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png)
        .map_err(|error| error.to_string())?;
    Ok(png)
}

impl Notebook {
    /// Change the picked pictures. It takes a moment, and the board can be used meanwhile.
    pub(super) fn retouch(&mut self, how: Retouch, cx: &mut Context<Self>) {
        let Some(open) = self.form.as_ref().map(|form| form.title.entity_id()) else {
            return;
        };
        let Some(ui) = self.board() else {
            return;
        };
        let wanted: Vec<(String, String, String)> = ui
            .picked
            .iter()
            .filter_map(|id| {
                let file = ui.board.get(id)?.file()?;

                Some((id.clone(), file.to_owned(), ui.board.file(file)?.to_owned()))
            })
            .collect();

        self.say(match how {
            Retouch::CutOut => "Removing the background…",
            Retouch::Pencil => "Drawing it…",
        });

        for (id, file, address) in wanted {
            let notes_file = self.notes.path().to_owned();

            cx.spawn(async move |this, cx| {
                let done = cx
                    .background_executor()
                    .spawn(async move {
                        let png = retouched(&notes_file, &address, how)?;

                        files::keep(&notes_file, "picture.png", &png)
                            .map_err(|error| format!("The picture was not kept: {error}"))
                    })
                    .await;
                let _ = this.update(cx, |this, cx| {
                    // Another note was opened, or the picture went, while it was done.
                    if this.form.as_ref().map(|form| form.title.entity_id()) != Some(open) {
                        return;
                    }

                    match done {
                        Ok(path) => {
                            let still = |ui: &super::BoardUi| {
                                ui.board.get(&id).and_then(|element| element.file())
                                    == Some(file.as_str())
                            };

                            if let Some(ui) = this.board_mut().filter(|ui| still(ui)) {
                                ui.remember();

                                let new = ui.board.add_file(&path, "image/png");

                                if let Some(picture) = ui.board.get_mut(&id) {
                                    picture.rest.insert("fileId".to_owned(), new.into());
                                }

                                this.say(match how {
                                    Retouch::CutOut => "Background removed",
                                    Retouch::Pencil => "Drawn with a pencil",
                                });
                                this.note_changed(cx);
                            }
                        }
                        Err(error) => this.fail(error),
                    }

                    cx.notify();
                });
            })
            .detach();
        }
    }
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;
    use aujar_vault::notes::arrange::to_data;

    #[test]
    fn a_picture_keeps_its_size_and_loses_its_background() {
        let picture = RgbaImage::from_fn(80, 60, |x, y| {
            let inside = (20..60).contains(&x) && (15..45).contains(&y);

            image::Rgba(if inside { [200, 30, 40, 255] } else { [255; 4] })
        });
        let mut png = Vec::new();

        picture
            .write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();

        let address = to_data("image/png", &png);
        let done = retouched(Path::new("/nowhere/notes.json"), &address, Retouch::CutOut).unwrap();
        let done = image::load_from_memory(&done).unwrap().to_rgba8();

        assert_eq!(done.dimensions(), (80, 60));
        assert_eq!(done.get_pixel(1, 1)[3], 0);
        assert_eq!(done.get_pixel(40, 30).0, [200, 30, 40, 255]);
        assert!(
            retouched(
                Path::new("/nowhere/notes.json"),
                "gone.png",
                Retouch::Pencil
            )
            .is_err()
        );
    }
}

// endregion: --- Tests
