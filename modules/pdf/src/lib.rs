//! PDF files: shown ([`read`]), changed and put together ([`edit`]), and made of photos of paper
//! ([`scan`]), a text made of the words read on one ([`words`]), and QR codes read ([`code`]). On a
//! phone and on the web it runs as its own wasm file, which is loaded only when it is needed ([`web`]).

pub mod code;
pub mod edit;
mod level;
pub mod read;
pub mod scan;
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
