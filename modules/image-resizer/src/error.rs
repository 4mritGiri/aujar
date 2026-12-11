//! Why resizing failed.

use std::path::PathBuf;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ResizeError {
    #[error("provide --width, --height, or both")]
    MissingDimensions,
    #[error("image dimensions must be greater than zero")]
    ZeroDimension,
    #[error("cannot determine an output image format from `{0}`")]
    UnknownOutputFormat(PathBuf),
    #[error("failed to read image `{path}`: {source}")]
    Read {
        path: PathBuf,
        #[source]
        source: image::ImageError,
    },
    #[error("failed to write image `{path}`: {source}")]
    Write {
        path: PathBuf,
        #[source]
        source: image::ImageError,
    },
}
