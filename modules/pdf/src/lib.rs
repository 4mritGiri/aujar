//! PDF files: shown ([`read`]), changed and put together ([`edit`]), and made of photos of paper
//! ([`scan`]), a text with tables made of the words read on one ([`words`]), its
//! sums checked ([`totals`]), and QR codes read ([`code`]). On a
//! phone and on the web it runs as its own wasm file, which is loaded only when it is needed ([`web`]).

mod amounts;
pub mod code;
pub mod edit;
mod level;
pub mod missed;
pub mod read;
pub mod ruled;
pub mod scan;
mod tables;
pub mod totals;
#[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
pub mod web;
pub mod words;

/// Dots, four bytes each: red, green, blue and how solid.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
    pub wide: usize,
    pub high: usize,
    pub dots: Vec<u8>,
}

impl Picture {
    /// `None` when there are not as many dots as there should be.
    pub fn new(wide: usize, high: usize, dots: Vec<u8>) -> Option<Self> {
        let fits = wide > 0
            && high > 0
            && wide.checked_mul(high).and_then(|all| all.checked_mul(4)) == Some(dots.len());

        fits.then_some(Self { wide, high, dots })
    }

    /// Larger by so much. Small print is read better so.
    #[must_use]
    pub fn enlarged(&self, by: f32) -> Self {
        let (wide, high) = (
            (self.wide as f32 * by) as usize,
            (self.high as f32 * by) as usize,
        );
        // Between which two dots, and how near to the second one, in parts of 256.
        let between = |to: usize, most: usize| -> Vec<(usize, usize, u32)> {
            (0..to)
                .map(|at| {
                    let from = ((at as f32 + 0.5) / by - 0.5).max(0.0);
                    let first = (from as usize).min(most - 1);

                    (
                        first,
                        (first + 1).min(most - 1),
                        (from.fract() * 256.0) as u32,
                    )
                })
                .collect()
        };
        let across = between(wide, self.wide);
        let mut dots = Vec::with_capacity(wide * high * 4);

        for (above, under, down) in between(high, self.high) {
            let row = |y: usize| &self.dots[y * self.wide * 4..][..self.wide * 4];
            let (above, under) = (row(above), row(under));

            for &(left, right, along) in &across {
                for color in 0..4 {
                    let mix = |row: &[u8]| {
                        u32::from(row[left * 4 + color]) * (256 - along)
                            + u32::from(row[right * 4 + color]) * along
                    };

                    dots.push(((mix(above) * (256 - down) + mix(under) * down) >> 16) as u8);
                }
            }
        }

        Self { wide, high, dots }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum Fault {
    #[error("a password is needed")]
    Password,
    #[error("it is damaged, or not a PDF")]
    Damaged,
    #[error("there is no such page")]
    NoPage,
    #[error("the picture cannot be used")]
    Picture,
    #[error("it cannot be written: {0}")]
    Write(String),
}

pub type Result<T> = std::result::Result<T, Fault>;
