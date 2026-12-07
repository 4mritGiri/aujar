//! The port to the network, and the lookup that uses it.

use crate::card::{Units, WeatherCard};
use crate::error::WeatherError;
use crate::open_meteo::{self, ForecastConfig};

/// Fetches a URL and parses its body as JSON. The daemon provides the HTTP implementation;
/// tests provide canned answers.
pub trait JsonSource {
    /// The JSON answer for `url`, or why there is none (shown to the person as is).
    fn get_json(&self, url: &str) -> Result<serde_json::Value, String>;
}

/// Find `place` and fetch its weather. `Ok(None)` when no such place exists.
pub fn lookup(
    source: &impl JsonSource,
    config: &ForecastConfig,
    place: &str,
    units: Units,
) -> Result<Option<WeatherCard>, WeatherError> {
    let geocoded = source
        .get_json(&open_meteo::geocode_url(config, place))
        .map_err(WeatherError::Source)?;

    let Some(found) = open_meteo::pick(open_meteo::parse_places(&geocoded), place) else {
        tracing::debug!(place, "weather: no such place");
        return Ok(None);
    };

    let forecast = source
        .get_json(&open_meteo::forecast_url(config, &found, units))
        .map_err(WeatherError::Source)?;

    open_meteo::parse_forecast(&forecast, &found.label, units, config).map(Some)
}

/// Places whose name starts like `text`, best first (for suggestions while typing).
pub fn search_places(
    source: &impl JsonSource,
    config: &ForecastConfig,
    text: &str,
) -> Result<Vec<open_meteo::Place>, WeatherError> {
    let answer = source
        .get_json(&open_meteo::geocode_url(config, text))
        .map_err(WeatherError::Source)?;

    Ok(open_meteo::parse_places(&answer))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::open_meteo::tests::{FORECAST, GEOCODE, config};
    use std::cell::RefCell;

    /// Answers geocoding and forecast requests from canned text, and records the URLs.
    struct Canned {
        geocode: &'static str,
        forecast: Result<&'static str, &'static str>,
        asked: RefCell<Vec<String>>,
    }

    impl JsonSource for Canned {
        fn get_json(&self, url: &str) -> Result<serde_json::Value, String> {
            self.asked.borrow_mut().push(url.to_owned());

            let body = if url.contains("geo.test") {
                Ok(self.geocode)
            } else {
                self.forecast.map_err(str::to_owned)
            }?;

            serde_json::from_str(body).map_err(|error| error.to_string())
        }
    }

    fn canned(geocode: &'static str, forecast: Result<&'static str, &'static str>) -> Canned {
        Canned {
            geocode,
            forecast,
            asked: RefCell::new(Vec::new()),
        }
    }

    #[test]
    fn finds_the_place_then_its_forecast() -> Result<(), WeatherError> {
        let source = canned(GEOCODE, Ok(FORECAST));
        let card = lookup(&source, &config()?, "paris", Units::Metric)?;

        assert_eq!(
            card.map(|card| card.place),
            Some("Paris, Île-de-France, France".to_owned())
        );
        assert_eq!(source.asked.borrow().len(), 2);

        Ok(())
    }

    #[test]
    fn an_unknown_place_is_not_an_error() -> Result<(), WeatherError> {
        let source = canned(r#"{"results":[]}"#, Ok(FORECAST));

        assert_eq!(lookup(&source, &config()?, "zzz", Units::Metric)?, None);
        // No forecast is asked for a place that does not exist.
        assert_eq!(source.asked.borrow().len(), 1);

        Ok(())
    }

    #[test]
    fn searches_places_for_suggestions() -> Result<(), WeatherError> {
        let source = canned(GEOCODE, Ok(FORECAST));
        let places = search_places(&source, &config()?, "par")?;

        assert_eq!(places.len(), 1);
        assert_eq!(places[0].label, "Paris, Île-de-France, France");

        Ok(())
    }

    #[test]
    fn source_failures_are_reported() -> Result<(), WeatherError> {
        let source = canned(GEOCODE, Err("offline"));

        assert_eq!(
            lookup(&source, &config()?, "paris", Units::Metric),
            Err(WeatherError::Source("offline".to_owned()))
        );

        Ok(())
    }
}
