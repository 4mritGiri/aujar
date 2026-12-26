//! Showing the pages of a PDF.

use crate::{Fault, Picture, Result};
use hayro::{
    PixmapSettings, RenderCache, RenderSettings,
    hayro_interpret::InterpreterSettings,
    hayro_syntax::{DecryptionError, LoadPdfError, Pdf},
    render,
    vello_cpu::color::palette::css::WHITE,
};

/// The longest side of a drawn page, in dots.
const LARGEST: f32 = 6000.0;

pub struct Book(Pdf);

impl Book {
    pub fn open(bytes: Vec<u8>, password: &str) -> Result<Self> {
        match Pdf::new_with_password(bytes, password) {
            Ok(pdf) if pdf.pages().is_empty() => Err(Fault::Damaged),
            Ok(pdf) => Ok(Self(pdf)),
            Err(LoadPdfError::Decryption(DecryptionError::PasswordProtected)) => {
                Err(Fault::Password)
            }
            Err(_) => Err(Fault::Damaged),
        }
    }

    /// How wide and high each page is, as it is shown.
    pub fn sizes(&self) -> Vec<(f32, f32)> {
        self.0
            .pages()
            .iter()
            .map(|page| page.render_dimensions())
            .collect()
    }

    /// The page `at`, `wide` dots wide, on white.
    pub fn draw(&self, at: usize, wide: f32) -> Result<Picture> {
        let page = self.0.pages().get(at).ok_or(Fault::NoPage)?;
        let (width, height) = page.render_dimensions();
        let most = LARGEST / width.max(height);
        let scale = (wide / width).min(most);

        if !(scale.is_finite() && scale > 0.0) {
            return Err(Fault::Damaged);
        }

        let map = render(
            page,
            &RenderCache::new(),
            &InterpreterSettings::default(),
            &RenderSettings::default(),
            &PixmapSettings {
                x_scale: scale,
                y_scale: scale,
                bg_color: WHITE,
            },
        );

        // White is under everything, so no dot is see-through.
        Picture::new(
            usize::from(map.width()),
            usize::from(map.height()),
            map.data_as_u8_slice().to_vec(),
        )
        .ok_or(Fault::Damaged)
    }
}
