//! A portable, filesystem-only Image Resizer engine.

// region:    --- Modules

mod error;
mod options;
mod resize;

pub use error::ResizeError;
pub use options::ResizeOptions;
pub use resize::{ResizeResult, resize, target_size};

// endregion: --- Modules
