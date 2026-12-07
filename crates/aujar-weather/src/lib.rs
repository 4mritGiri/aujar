//! Aujar's weather card: what the launcher shows for `weather kathmandu`.
//!
//! - [`WeatherCard`]: the typed card (now, the next hours, the next days) sent from the daemon
//!   to the UI with a search result;
//! - [`Sky`]: the coarse condition behind icons and the animated background, from a WMO code;
//! - [`Units`]: metric or imperial, and how values are labelled;
//! - [`open_meteo`]: building requests for, and parsing answers from, Open-Meteo;
//! - [`lookup`]: place name → card, through a [`JsonSource`] the caller provides (the port; the
//!   daemon's launcher module is the HTTP adapter).
//!
//! Nothing here opens a connection, reads the clock or touches the disk.

mod card;
mod error;
pub mod open_meteo;
mod sky;
mod source;

pub use card::{Day, Hour, Units, WeatherCard};
pub use error::WeatherError;
pub use open_meteo::ForecastConfig;
pub use open_meteo::Place;
pub use sky::{Intensity, Sky};
pub use source::{JsonSource, lookup, search_places};
