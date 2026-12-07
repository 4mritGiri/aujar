//! Open-Meteo (open-meteo.com, no account or key): request URLs and answer parsing.
//!
//! A place name goes to the geocoding endpoint, its coordinates to the forecast endpoint.
//! Hourly data starts at the current hour of the place (`forecast_hours`), so the first hour is
//! "Now" without reading any clock here.

use crate::card::{Day, Hour, Units, WeatherCard};
use crate::error::WeatherError;
use crate::sky::{Intensity, Sky, describe};
use serde_json::Value;

/// Most days Open-Meteo forecasts.
const MAX_DAYS: usize = 16;
/// Most hours this crate asks for.
const MAX_HOURS: usize = 48;
/// Most places a geocoding request asks for.
const MAX_CANDIDATES: usize = 20;

/// Where to ask and how much to ask for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ForecastConfig {
    geocode_url: String,
    forecast_url: String,
    days: usize,
    hours: usize,
    candidates: usize,
}

impl ForecastConfig {
    /// `geocode_url` and `forecast_url` must be `http(s)` URLs; `days` is 1..=16, `hours`
    /// 1..=48 and `candidates` (places a name search returns) 1..=20.
    pub fn new(
        geocode_url: impl Into<String>,
        forecast_url: impl Into<String>,
        days: usize,
        hours: usize,
        candidates: usize,
    ) -> Result<Self, WeatherError> {
        let geocode_url = endpoint("geocode_url", geocode_url.into())?;
        let forecast_url = endpoint("forecast_url", forecast_url.into())?;

        within("days", days, MAX_DAYS)?;
        within("hours", hours, MAX_HOURS)?;
        within("candidates", candidates, MAX_CANDIDATES)?;

        Ok(Self {
            geocode_url,
            forecast_url,
            days,
            hours,
            candidates,
        })
    }

    /// Places a name search returns.
    pub fn candidates(&self) -> usize {
        self.candidates
    }

    /// Days in the daily list.
    pub fn days(&self) -> usize {
        self.days
    }

    /// Hours in the hourly strip.
    pub fn hours(&self) -> usize {
        self.hours
    }
}

fn endpoint(field: &'static str, url: String) -> Result<String, WeatherError> {
    if url.starts_with("https://") || url.starts_with("http://") {
        Ok(url.trim_end_matches('?').to_owned())
    } else {
        Err(WeatherError::InvalidConfig {
            field,
            reason: format!("{url:?} is not an http(s) URL"),
        })
    }
}

fn within(field: &'static str, value: usize, max: usize) -> Result<(), WeatherError> {
    if (1..=max).contains(&value) {
        Ok(())
    } else {
        Err(WeatherError::InvalidConfig {
            field,
            reason: format!("{value} is not within 1..={max}"),
        })
    }
}

/// A place the geocoder found.
#[derive(Debug, Clone, PartialEq)]
pub struct Place {
    /// `Paris, Île-de-France, France`, without repeated names.
    pub label: String,
    /// Degrees north.
    pub latitude: f64,
    /// Degrees east.
    pub longitude: f64,
}

/// Percent-encode `text` for a query string.
fn url_encode(text: &str) -> String {
    text.bytes()
        .map(|byte| match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (byte as char).to_string()
            }
            _ => format!("%{byte:02X}"),
        })
        .collect()
}

/// The geocoding request for `name` (the part before any comma: the geocoder matches names,
/// not `city, country`).
pub fn geocode_url(config: &ForecastConfig, name: &str) -> String {
    format!(
        "{}?name={}&count={}&language=en&format=json",
        config.geocode_url,
        url_encode(search_name(name)),
        config.candidates
    )
}

/// `Paris` from `Paris, Texas, United States`.
fn search_name(text: &str) -> &str {
    text.split(',').next().unwrap_or(text).trim()
}

/// The first place in a geocoding answer, `None` when nothing was found.
pub fn parse_place(value: &Value) -> Option<Place> {
    parse_places(value).into_iter().next()
}

/// Every place in a geocoding answer, best first, without repeated labels.
pub fn parse_places(value: &Value) -> Vec<Place> {
    let mut places: Vec<Place> = value
        .get("results")
        .and_then(Value::as_array)
        .map(|results| results.iter().filter_map(place_from).collect())
        .unwrap_or_default();
    let mut seen = Vec::new();

    places.retain(|place| {
        let fresh = !seen.contains(&place.label);

        seen.push(place.label.clone());
        fresh
    });

    places
}

/// Comparable form of a place text: lowercase, single spaces after commas.
fn normalized(text: &str) -> String {
    text.split(',')
        .map(|part| part.trim().to_lowercase())
        .collect::<Vec<_>>()
        .join(", ")
}

/// The place `wanted` names: the one whose whole label matches (`Paris, Texas, United States`
/// picks Texas), else the first whose label starts with it, else the best match.
pub fn pick(places: Vec<Place>, wanted: &str) -> Option<Place> {
    let wanted = normalized(wanted);
    let exact = places
        .iter()
        .position(|place| normalized(&place.label) == wanted);
    let prefix = || {
        places
            .iter()
            .position(|place| normalized(&place.label).starts_with(&wanted))
    };
    let index = exact.or_else(prefix).unwrap_or(0);

    places.into_iter().nth(index)
}

fn place_from(first: &Value) -> Option<Place> {
    let name = first.get("name")?.as_str()?;
    let mut parts = vec![name];

    for key in ["admin1", "country"] {
        if let Some(extra) = first.get(key).and_then(Value::as_str) {
            if !parts.contains(&extra) {
                parts.push(extra);
            }
        }
    }

    Some(Place {
        label: parts.join(", "),
        latitude: first.get("latitude")?.as_f64()?,
        longitude: first.get("longitude")?.as_f64()?,
    })
}

/// The forecast request for `place`.
pub fn forecast_url(config: &ForecastConfig, place: &Place, units: Units) -> String {
    let units = match units {
        Units::Metric => "",
        Units::Imperial => "&temperature_unit=fahrenheit&wind_speed_unit=mph",
    };

    format!(
        "{}?latitude={:.4}&longitude={:.4}\
         &current=temperature_2m,apparent_temperature,relative_humidity_2m,weather_code,wind_speed_10m,is_day\
         &hourly=temperature_2m,weather_code,precipitation_probability,is_day\
         &daily=weather_code,temperature_2m_max,temperature_2m_min,precipitation_probability_max\
         &timezone=auto&forecast_days={}&forecast_hours={}{units}",
        config.forecast_url, place.latitude, place.longitude, config.days, config.hours
    )
}

fn rounded(value: Option<f64>) -> Option<i32> {
    value
        .filter(|value| value.is_finite())
        .map(|value| value.round() as i32)
}

fn percent(value: Option<f64>) -> Option<u8> {
    value
        .filter(|value| value.is_finite())
        .map(|value| value.round().clamp(0.0, 100.0) as u8)
}

/// The `index`th number of `series` in `object`.
fn nth(object: &Value, series: &str, index: usize) -> Option<f64> {
    object.get(series)?.as_array()?.get(index)?.as_f64()
}

/// Day of the week for a `YYYY-MM-DD` date (Sakamoto's method).
fn weekday(date: &str) -> Option<&'static str> {
    let mut parts = date.split('-');
    let year: i32 = parts.next()?.parse().ok()?;
    let month: usize = parts.next()?.parse().ok()?;
    let day: i32 = parts.next()?.get(..2)?.parse().ok()?;

    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }

    const OFFSETS: [i32; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let year = if month < 3 { year - 1 } else { year };
    let index =
        (year + year / 4 - year / 100 + year / 400 + OFFSETS[month - 1] + day).rem_euclid(7);

    Some(["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"][index as usize])
}

/// The hour of a `YYYY-MM-DDTHH:MM` time.
fn hour_of(time: &str) -> Option<u32> {
    time.split_once('T')?.1.get(..2)?.parse().ok()
}

fn parse_hours(value: &Value, units: Units) -> Vec<Hour> {
    let Some(hourly) = value.get("hourly") else {
        return Vec::new();
    };
    let Some(times) = hourly.get("time").and_then(Value::as_array) else {
        return Vec::new();
    };

    times
        .iter()
        .enumerate()
        .filter_map(|(index, time)| {
            let label = if index == 0 {
                "Now".to_owned()
            } else {
                units.hour_label(hour_of(time.as_str()?)?)
            };

            Some(Hour {
                label,
                sky: Sky::from_wmo(nth(hourly, "weather_code", index)? as i64),
                is_day: nth(hourly, "is_day", index).is_none_or(|value| value != 0.0),
                temperature: rounded(nth(hourly, "temperature_2m", index))?,
                precipitation_chance: percent(nth(hourly, "precipitation_probability", index)),
            })
        })
        .collect()
}

fn parse_days(value: &Value, limit: usize) -> Result<Vec<Day>, WeatherError> {
    let daily = value
        .get("daily")
        .ok_or(WeatherError::Unexpected("no daily forecast"))?;
    let dates = daily
        .get("time")
        .and_then(Value::as_array)
        .ok_or(WeatherError::Unexpected("no forecast dates"))?;

    Ok(dates
        .iter()
        .enumerate()
        .filter_map(|(index, date)| {
            let code = nth(daily, "weather_code", index)? as i64;
            let label = if index == 0 {
                "Today"
            } else {
                weekday(date.as_str()?)?
            };

            Some(Day {
                label: label.to_owned(),
                sky: Sky::from_wmo(code),
                condition: describe(code).to_owned(),
                high: rounded(nth(daily, "temperature_2m_max", index))?,
                low: rounded(nth(daily, "temperature_2m_min", index))?,
                precipitation_chance: percent(nth(daily, "precipitation_probability_max", index)),
            })
        })
        .take(limit)
        .collect())
}

/// Turn a forecast answer into a card for `place` (its label).
pub fn parse_forecast(
    value: &Value,
    place: &str,
    units: Units,
    config: &ForecastConfig,
) -> Result<WeatherCard, WeatherError> {
    let current = value
        .get("current")
        .ok_or(WeatherError::Unexpected("no current weather"))?;
    let number = |key: &str| current.get(key).and_then(Value::as_f64);
    let code = current
        .get("weather_code")
        .and_then(Value::as_i64)
        .ok_or(WeatherError::Unexpected("no weather code"))?;
    let temperature =
        rounded(number("temperature_2m")).ok_or(WeatherError::Unexpected("no temperature"))?;
    let days = parse_days(value, config.days)?;
    let mut hours = parse_hours(value, units);

    hours.truncate(config.hours);

    Ok(WeatherCard {
        place: place.to_owned(),
        units,
        is_day: number("is_day").is_none_or(|value| value != 0.0),
        sky: Sky::from_wmo(code),
        condition: describe(code).to_owned(),
        intensity: Intensity::from_wmo(code),
        temperature,
        feels_like: rounded(number("apparent_temperature")),
        humidity: percent(number("relative_humidity_2m")),
        wind: rounded(number("wind_speed_10m")),
        precipitation_chance: hours.first().and_then(|hour| hour.precipitation_chance),
        high: days.first().map(|day| day.high),
        low: days.first().map(|day| day.low),
        hours,
        days,
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) const GEOCODE: &str = r#"{"results":[{"name":"Paris","latitude":48.85341,"longitude":2.3488,"country":"France","admin1":"Île-de-France"}]}"#;

    pub(crate) const FORECAST: &str = r#"{
        "current": {"temperature_2m": 18.4, "apparent_temperature": 17.1, "relative_humidity_2m": 62,
                    "weather_code": 2, "wind_speed_10m": 11.5, "is_day": 1},
        "hourly": {"time": ["2026-10-11T14:00","2026-10-11T15:00","2026-10-11T16:00"],
                   "temperature_2m": [18.4, 19.0, 17.6],
                   "weather_code": [2, 61, 3],
                   "precipitation_probability": [20, 65, null],
                   "is_day": [1, 1, 0]},
        "daily": {"time": ["2026-10-11","2026-10-12","2026-10-13"],
                  "weather_code": [2, 61, 3],
                  "temperature_2m_max": [20.1, 17.0, 16.2],
                  "temperature_2m_min": [11.0, 10.4, 9.8],
                  "precipitation_probability_max": [20, 80, 5]}
    }"#;

    pub(crate) fn config() -> Result<ForecastConfig, WeatherError> {
        ForecastConfig::new(
            "https://geo.test/v1/search",
            "https://fc.test/v1/forecast",
            5,
            24,
            5,
        )
    }

    fn json(text: &str) -> Result<Value, WeatherError> {
        serde_json::from_str(text).map_err(|_| WeatherError::Unexpected("test json"))
    }

    #[test]
    fn config_is_validated() {
        assert!(ForecastConfig::new("ftp://x", "https://y", 5, 24, 5).is_err());
        assert!(ForecastConfig::new("https://x", "https://y", 0, 24, 5).is_err());
        assert!(ForecastConfig::new("https://x", "https://y", 5, 49, 5).is_err());
        assert!(ForecastConfig::new("https://x", "https://y", 5, 24, 0).is_err());
        assert!(config().is_ok());
    }

    #[test]
    fn urls_carry_the_place_and_units() -> Result<(), WeatherError> {
        let config = config()?;
        let place = Place {
            label: "X".into(),
            latitude: 1.0,
            longitude: 2.0,
        };

        assert!(geocode_url(&config, "são paulo").contains("name=s%C3%A3o%20paulo"));
        assert!(geocode_url(&config, "Paris, Texas").contains("name=Paris&count=5"));
        assert!(forecast_url(&config, &place, Units::Imperial).contains("fahrenheit"));
        assert!(forecast_url(&config, &place, Units::Metric).contains("forecast_hours=24"));

        Ok(())
    }

    #[test]
    fn labels_places_without_repeating_names() -> Result<(), WeatherError> {
        let place = parse_place(&json(GEOCODE)?).ok_or(WeatherError::Unexpected("place"))?;

        assert_eq!(place.label, "Paris, Île-de-France, France");
        assert_eq!(parse_place(&serde_json::json!({})), None);

        Ok(())
    }

    #[test]
    fn picks_the_place_the_label_names() -> Result<(), WeatherError> {
        let answer = json(
            r#"{"results":[
                {"name":"Paris","latitude":48.85,"longitude":2.35,"country":"France","admin1":"Île-de-France"},
                {"name":"Paris","latitude":33.66,"longitude":-95.55,"country":"United States","admin1":"Texas"},
                {"name":"Paris","latitude":33.66,"longitude":-95.55,"country":"United States","admin1":"Texas"}
            ]}"#,
        )?;
        let places = parse_places(&answer);

        assert_eq!(places.len(), 2);
        assert_eq!(
            pick(places.clone(), "paris,  texas, united states").map(|place| place.latitude),
            Some(33.66)
        );
        assert_eq!(
            pick(places.clone(), "paris").map(|place| place.latitude),
            Some(48.85)
        );
        assert_eq!(pick(Vec::new(), "x"), None);

        Ok(())
    }

    #[test]
    fn parses_now_hours_and_days() -> Result<(), WeatherError> {
        let card = parse_forecast(&json(FORECAST)?, "Paris", Units::Metric, &config()?)?;

        assert_eq!(card.title(), "18\u{b0}C  Partly cloudy");
        assert_eq!(card.sky, Sky::PartlyCloudy);
        assert_eq!(card.intensity, Intensity::Moderate);
        assert_eq!((card.high, card.low), (Some(20), Some(11)));
        assert_eq!(card.precipitation_chance, Some(20));

        let labels: Vec<&str> = card.hours.iter().map(|hour| hour.label.as_str()).collect();

        assert_eq!(labels, ["Now", "15", "16"]);
        assert_eq!(card.hours[1].sky, Sky::Rain);
        assert!(!card.hours[2].is_day);
        assert_eq!(card.hours[2].precipitation_chance, None);

        // 2026-10-12 is a Monday.
        assert_eq!(card.days[1].label, "Mon");
        assert_eq!(card.days[1].precipitation_chance, Some(80));
        assert!(
            card.detail_lines()
                .contains(&"Mon|Light rain|17\u{b0}C|10\u{b0}C".to_owned())
        );

        Ok(())
    }

    #[test]
    fn limits_follow_the_config() -> Result<(), WeatherError> {
        let short = ForecastConfig::new("https://g", "https://f", 2, 2, 1)?;
        let card = parse_forecast(&json(FORECAST)?, "Paris", Units::Imperial, &short)?;

        assert_eq!(card.days.len(), 2);
        assert_eq!(card.hours.len(), 2);
        assert_eq!(card.hours[1].label, "3PM");

        Ok(())
    }

    #[test]
    fn refuses_answers_that_are_not_forecasts() -> Result<(), WeatherError> {
        let config = config()?;

        assert!(parse_forecast(&serde_json::json!({}), "X", Units::Metric, &config).is_err());
        assert!(
            parse_forecast(
                &serde_json::json!({"current": {"weather_code": 1}}),
                "X",
                Units::Metric,
                &config
            )
            .is_err()
        );

        Ok(())
    }

    #[test]
    fn finds_weekdays() {
        assert_eq!(weekday("2026-10-11"), Some("Sun"));
        assert_eq!(weekday("2024-02-29"), Some("Thu"));
        assert_eq!(weekday("nonsense"), None);
    }
}
