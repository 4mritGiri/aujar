//! Errors of the settings model.

use thiserror::Error;

/// Everything that can go wrong in the settings model.
#[derive(Debug, Clone, PartialEq, Error)]
pub enum ModelError {
    /// A layout or navigator value is out of range.
    #[error("invalid {field}: {reason}")]
    InvalidConfig {
        /// The offending field, e.g. `panel_height`.
        field: &'static str,
        /// Why it was refused.
        reason: String,
    },
    /// The settings filter text is longer than the navigator accepts.
    #[error("the settings filter is limited to {max} characters")]
    QueryTooLong {
        /// The configured limit, in characters.
        max: usize,
    },
    /// A quick setting was given a choice it does not have.
    #[error("{setting} has no choice {choice}")]
    UnknownChoice {
        /// The quick setting's label.
        setting: &'static str,
        /// The refused index.
        choice: usize,
    },
}

impl ModelError {
    /// Shorthand for [`ModelError::InvalidConfig`].
    pub(crate) fn invalid(field: &'static str, reason: impl Into<String>) -> Self {
        Self::InvalidConfig {
            field,
            reason: reason.into(),
        }
    }
}
