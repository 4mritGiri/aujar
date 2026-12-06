//! Errors of the weather crate.

use thiserror::Error;

/// Everything that can go wrong between a place name and a [`crate::WeatherCard`].
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum WeatherError {
    /// A [`crate::ForecastConfig`] value is out of range.
    #[error("invalid {field}: {reason}")]
    InvalidConfig {
        /// The offending field.
        field: &'static str,
        /// Why it was refused.
        reason: String,
    },
    /// The [`crate::JsonSource`] could not fetch an answer.
    #[error("{0}")]
    Source(String),
    /// The service answered with something that is not a forecast.
    #[error("the weather service sent an unexpected answer ({0})")]
    Unexpected(&'static str),
}
