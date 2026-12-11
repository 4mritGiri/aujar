//! What size to make an image: a width, a height or both, and whether it may grow.

use crate::error::ResizeError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResizeOptions {
    pub width: Option<u32>,
    pub height: Option<u32>,
    /// Do not enlarge an image that already fits within the requested bounds.
    pub shrink_only: bool,
}

impl ResizeOptions {
    pub fn validate(self) -> Result<Self, ResizeError> {
        if self.width == Some(0) || self.height == Some(0) {
            return Err(ResizeError::ZeroDimension);
        }
        if self.width.is_none() && self.height.is_none() {
            return Err(ResizeError::MissingDimensions);
        }
        Ok(self)
    }
}
