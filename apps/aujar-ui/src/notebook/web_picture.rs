//! Pictures on the web that a pasted text names. Each is fetched once and kept beside the notes:
//! reading the note later tells nobody, and works without internet.

use super::Notebook;
use aujar_vault::notes::{
    blocks::{Block, Kind},
    files,
};
use base64::prelude::{BASE64_STANDARD, Engine as _};
use gpui::Context;
use image::ImageFormat;
use std::{
    collections::VecDeque,
    process::{Command, Stdio},
    sync::{Arc, Mutex, PoisonError},
};

/// The largest picture fetched.
const LARGEST: usize = 25 * 1024 * 1024;
/// How many are fetched at the same time.
const AT_ONCE: usize = 4;

pub(super) fn is_web(path: &str) -> bool {
    path.starts_with("https://") || path.starts_with("http://")
}

/// The bytes of a picture, and the ending for its file. What notes do not show becomes a PNG.
fn checked(bytes: Vec<u8>) -> Option<(Vec<u8>, &'static str)> {
    let ending = match image::guess_format(&bytes) {
        Ok(ImageFormat::Png) => "png",
        Ok(ImageFormat::Jpeg) => "jpg",
        Ok(ImageFormat::Gif) => "gif",
        Ok(ImageFormat::WebP) => "webp",
        Ok(_) => {
            let mut png = Vec::new();

            image::load_from_memory(&bytes)
                .ok()?
                .into_rgba8()
                .write_to(&mut std::io::Cursor::new(&mut png), ImageFormat::Png)
                .ok()?;

            return Some((png, "png"));
        }
        Err(_) => {
            resvg::usvg::Tree::from_data(&bytes, &resvg::usvg::Options::default()).ok()?;
            "svg"
        }
    };

    Some((bytes, ending))
}

/// The picture written out in an address: `data:image/png;base64,…`.
fn written_out(path: &str) -> Option<(Vec<u8>, &'static str)> {
    let (about, data) = path.strip_prefix("data:image/")?.split_once(',')?;

    about.ends_with(";base64").then_some(())?;
    checked(BASE64_STANDARD.decode(data).ok()?)
}

/// Where the picture itself is: GitHub's address of a file is a page about it.
fn direct(address: &str) -> String {
    if address.starts_with("https://github.com/") {
        address.replacen("/blob/", "/raw/", 1)
    } else {
        address.to_owned()
    }
}

fn fetch(address: &str) -> Result<(Vec<u8>, &'static str), String> {
    let output = Command::new("curl")
        .args([
            "-sS",
            "--location",
            "--globoff",
            "--fail",
            "--max-time",
            "30",
            "--max-redirs",
            "5",
            "--max-filesize",
            &LARGEST.to_string(),
            "--proto",
            "=http,https",
            "--proto-redir",
            "=http,https",
            "--user-agent",
            "Mozilla/5.0 (X11; Linux x86_64) aujar/0.1",
            "--",
            &direct(address),
        ])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .map_err(|_| "`curl` is not installed".to_owned())?;

    if !output.status.success() {
        return Err(match output.status.code() {
            Some(6 | 7) => "its website was not reached",
            Some(22) => "its website does not give it out",
            Some(28) => "its website did not answer in time",
            Some(63) => "it is larger than 25 MB",
            _ => "it could not be fetched",
        }
        .to_owned());
    }

    checked(output.stdout).ok_or_else(|| "what its website sent is not a picture".to_owned())
}

impl Notebook {
    /// Keep the pictures that are written out in pasted blocks. Returns the addresses of those on the web.
    pub(super) fn keep_written_out(&self, blocks: &mut [Block]) -> Vec<String> {
        let mut web = Vec::new();

        for block in blocks {
            let Kind::File {
                picture: true,
                path,
            } = &mut block.kind
            else {
                continue;
            };

            if is_web(path) {
                web.push(path.clone());
            } else if let Some((bytes, ending)) = written_out(path)
                && let Ok(kept) =
                    files::keep(self.notes.path(), &format!("picture.{ending}"), &bytes)
            {
                *path = kept;
            }
        }

        web
    }

    /// Fetch these pictures of the open note and show them.
    pub(super) fn fetch_pictures(&mut self, addresses: Vec<String>, cx: &mut Context<Self>) {
        let Some(open) = self.form.as_ref().map(|form| form.title.entity_id()) else {
            return;
        };
        let new: VecDeque<String> = addresses
            .into_iter()
            .filter(|address| self.fetching.insert(address.clone()))
            .collect();
        let tasks = new.len().min(AT_ONCE);
        let queue = Arc::new(Mutex::new(new));

        for _ in 0..tasks {
            let queue = queue.clone();
            let notes_file = self.notes.path().to_owned();

            cx.spawn(async move |this, cx| {
                loop {
                    let next = queue
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .pop_front();
                    let Some(address) = next else {
                        break;
                    };
                    let (from, notes_file) = (address.clone(), notes_file.clone());
                    let kept = cx
                        .background_executor()
                        .spawn(async move {
                            let (bytes, ending) = fetch(&from)?;

                            files::keep(&notes_file, &format!("picture.{ending}"), &bytes)
                                .map_err(|error| error.to_string())
                        })
                        .await;
                    let shown = this.update(cx, |this, cx| {
                        this.fetching.remove(&address);

                        // In another note by now: a click on the picture fetches it later.
                        let here = this.form.as_ref().map(|form| form.title.entity_id());

                        match kept {
                            Ok(path) if here == Some(open) => {
                                this.swap_picture(&address, &path, cx);
                            }
                            Ok(_) => {}
                            Err(why) => this.fail(format!("A picture was not loaded: {why}")),
                        }

                        cx.notify();
                    });

                    if shown.is_err() {
                        break;
                    }
                }
            })
            .detach();
        }

        cx.notify();
    }
}

// region: --- Tests

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn only_pictures_are_kept() {
        let mut bmp = Vec::new();

        image::RgbaImage::new(2, 2)
            .write_to(&mut std::io::Cursor::new(&mut bmp), ImageFormat::Bmp)
            .unwrap();
        assert_eq!(checked(bmp).unwrap().1, "png");
        assert_eq!(
            checked(
                b"<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"9\" height=\"9\"/>".to_vec()
            )
            .unwrap()
            .1,
            "svg"
        );
        assert!(checked(b"<!doctype html><p>Sign in</p>".to_vec()).is_none());
        assert!(checked(Vec::new()).is_none());
    }

    #[test]
    fn a_picture_can_be_written_out_in_its_address() {
        let gif = "data:image/gif;base64,R0lGODlhAQABAIAAAAAAAP///yH5BAEAAAAALAAAAAABAAEAAAIBRAA7";

        assert_eq!(written_out(gif).unwrap().1, "gif");
        assert!(written_out("data:text/html;base64,PGI+").is_none());
        assert!(written_out("https://example.org/a.png").is_none());
    }

    #[test]
    fn a_page_of_github_is_not_the_picture() {
        assert_eq!(
            direct("https://github.com/a/b/blob/main/c.png"),
            "https://github.com/a/b/raw/main/c.png"
        );
        assert_eq!(
            direct("https://a.org/blob/c.png"),
            "https://a.org/blob/c.png"
        );
    }
}

// endregion: --- Tests
