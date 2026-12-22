//! Weather: `weather paris`, `weather in tokyo`, `kathmandu weather`, `forecast oslo`.
//!
//! Data comes from Open-Meteo (open-meteo.com): no account or key. The place name is sent to
//! its geocoding endpoint and the resulting coordinates to its forecast endpoint, only after
//! you type one of the trigger phrases. Parsing and the card live in `aujar-weather`; this
//! module is its HTTP adapter and the launcher provider.

use crate::{
    model::{LaunchSpec, Provider, ResultKind, SearchResult},
    web::{self, Lookup, WebCache},
};
use aujar_weather::{ForecastConfig, JsonSource, Place, Units, WeatherCard};
use std::{sync::Mutex, time::Duration};

const GEOCODE: &str = "https://geocoding-api.open-meteo.com/v1/search";
const FORECAST: &str = "https://api.open-meteo.com/v1/forecast";
const TTL: Duration = Duration::from_secs(10 * 60);
/// Days in the daily list and hours in the hourly strip of the card.
const FORECAST_DAYS: usize = 5;
const FORECAST_HOURS: usize = 24;
/// Places a name search returns (one is shown as the weather, the rest as suggestions).
const GEOCODE_CANDIDATES: usize = 6;
/// Place names change rarely.
const PLACES_TTL: Duration = Duration::from_secs(24 * 60 * 60);
/// Most suggestions listed, and how many recent places are remembered.
const MAX_SUGGESTIONS: usize = 8;
const RECENT_PLACES: usize = 5;
/// `weather` (or one of these) alone: suggest places instead of looking one up.
const BARE_QUERIES: [&str; 7] = [
    "weather",
    "forecast",
    "weather in",
    "weather for",
    "weather at",
    "forecast for",
    "forecast in",
];

/// The HTTP adapter for `aujar_weather`'s source port.
struct Http;

impl JsonSource for Http {
    fn get_json(&self, url: &str) -> Result<serde_json::Value, String> {
        web::get_json(url)
    }
}

fn fetch(
    config: &ForecastConfig,
    place: &str,
    units: Units,
) -> Result<Option<WeatherCard>, String> {
    aujar_weather::lookup(&Http, config, place, units).map_err(|error| error.to_string())
}

fn fetch_places(config: &ForecastConfig, text: &str) -> Result<Vec<Place>, String> {
    aujar_weather::search_places(&Http, config, text).map_err(|error| error.to_string())
}

/// `weather` with no place yet.
fn is_bare(query: &str) -> bool {
    let lower = query.trim().to_lowercase();

    BARE_QUERIES.contains(&lower.as_str())
}

/// Whether two place texts name the same place (case and spacing ignored).
fn same_place(a: &str, b: &str) -> bool {
    let key = |text: &str| {
        text.split(',')
            .map(|part| part.trim().to_lowercase())
            .collect::<Vec<_>>()
            .join(",")
    };

    key(a) == key(b)
}

/// Whether `have` already stands for `label`: the same place, or a bare name (`Paris`, from
/// the settings) and a full label of that name (`Paris, Île-de-France, France`).
fn covers(have: &str, label: &str) -> bool {
    let name = |text: &str| text.split(',').next().unwrap_or(text).trim().to_lowercase();
    let bare = |text: &str| !text.contains(',');

    same_place(have, label) || ((bare(have) || bare(label)) && name(have) == name(label))
}

/// A place to try: Enter fills `weather <label>`. `Pokhara` over `Gandaki Province, Nepal`.
fn suggestion(label: &str, score: u32) -> SearchResult {
    let (name, rest) = label.split_once(", ").unwrap_or((label, ""));

    SearchResult::new(
        format!("suggest:place:weather {label}"),
        name.to_owned(),
        ResultKind::Suggestion,
        score,
    )
    .with_subtitle(if rest.is_empty() {
        "Show the weather".to_owned()
    } else {
        rest.to_owned()
    })
}

/// The city in `weather in paris`, `paris weather`, `forecast paris`; `None` if not a weather query.
fn parse_query(query: &str) -> Option<String> {
    let lower = query.trim().to_lowercase();

    let mut place = None;

    for prefix in [
        "weather in ",
        "weather for ",
        "weather at ",
        "weather ",
        "forecast for ",
        "forecast in ",
        "forecast ",
    ] {
        if let Some(rest) = lower.strip_prefix(prefix) {
            place = Some(rest);
            break;
        }
    }

    if place.is_none() {
        for suffix in [" weather", " forecast"] {
            if let Some(rest) = lower.strip_suffix(suffix) {
                place = Some(rest);
                break;
            }
        }
    }

    let place = place?.trim().trim_matches(|c: char| matches!(c, '?' | '"'));
    let count = place.chars().count();

    let plausible = (2..=100).contains(&count)
        && place
            .chars()
            .all(|c| c.is_alphabetic() || matches!(c, ' ' | ',' | '-' | '.' | '\''))
        && place.chars().any(char::is_alphabetic);

    plausible.then(|| place.to_owned())
}

fn result_for(card: WeatherCard) -> SearchResult {
    // The icon key travels in the id so older UIs can pick a glyph without the card.
    let id = format!("weather:{}:{}", card.sky.icon_key(card.is_day), card.place);

    SearchResult::new(id, card.title(), ResultKind::Weather, 1850)
        .with_subtitle(card.subtitle())
        .with_detail(card.detail_lines().join("\n"))
        .with_weather(card)
}

pub struct WeatherProvider {
    units: Units,
    /// `None` only if the constants above were ever made invalid (logged once).
    config: Option<ForecastConfig>,
    cache: WebCache<Option<WeatherCard>>,
    /// Places matching what was typed, for suggestions.
    places: WebCache<Vec<Place>>,
    /// Places from the settings, suggested for `weather` alone.
    favorites: Vec<String>,
    /// Places looked up lately, newest first (suggested before the favorites).
    recent: Mutex<Vec<String>>,
}

impl WeatherProvider {
    pub fn new(imperial: bool, favorites: Vec<String>) -> Self {
        let config = ForecastConfig::new(
            GEOCODE,
            FORECAST,
            FORECAST_DAYS,
            FORECAST_HOURS,
            GEOCODE_CANDIDATES,
        )
        .inspect_err(|error| tracing::error!(%error, "weather provider misconfigured"))
        .ok();

        Self {
            units: Units::from_imperial(imperial),
            config,
            cache: WebCache::new(),
            places: WebCache::new(),
            favorites,
            recent: Mutex::new(Vec::new()),
        }
    }

    fn recent(&self) -> std::sync::MutexGuard<'_, Vec<String>> {
        self.recent
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Remember a place that was shown, newest first.
    fn remember(&self, label: &str) {
        let mut recent = self.recent();

        recent.retain(|place| !same_place(place, label));
        recent.insert(0, label.to_owned());
        recent.truncate(RECENT_PLACES);
    }

    /// For `weather` alone: recent places, then the favorites.
    fn starter_suggestions(&self) -> Vec<SearchResult> {
        let mut labels: Vec<String> = Vec::new();

        for label in self.recent().iter().chain(&self.favorites) {
            if !labels.iter().any(|have| covers(have, label)) {
                labels.push(label.clone());
            }
        }

        labels
            .iter()
            .take(MAX_SUGGESTIONS)
            .enumerate()
            .map(|(rank, label)| suggestion(label, 1850 - rank as u32))
            .collect()
    }

    /// Other places matching `typed` than the one shown (`shown`), while a name is typed.
    fn typed_suggestions(
        &self,
        config: &ForecastConfig,
        typed: &str,
        shown: Option<&str>,
    ) -> Vec<SearchResult> {
        // A full label (picked from a suggestion) needs no more choices.
        if typed.contains(',') {
            return Vec::new();
        }

        let config = config.clone();
        let owned = typed.to_owned();

        match self
            .places
            .get(typed, PLACES_TTL, move || fetch_places(&config, &owned))
        {
            Lookup::Ready(places) => places
                .iter()
                .filter(|place| shown.is_none_or(|shown| !same_place(shown, &place.label)))
                .take(MAX_SUGGESTIONS - 1)
                .enumerate()
                .map(|(rank, place)| suggestion(&place.label, 1700 - rank as u32))
                .collect(),
            // The weather lookup's own "loading" row makes the launcher ask again.
            _ => Vec::new(),
        }
    }
}

impl Provider for WeatherProvider {
    fn id(&self) -> &'static str {
        "weather"
    }

    fn search(&self, query: &str) -> Vec<SearchResult> {
        if is_bare(query) {
            return self.starter_suggestions();
        }

        let Some(place) = parse_query(query) else {
            return Vec::new();
        };

        let what = format!("the weather in {}", title_case(&place));
        let Some(config) = self.config.clone() else {
            return vec![web::failure_result(
                &place,
                &what,
                "weather is not configured",
            )];
        };
        let units = self.units;
        let owned = place.clone();
        let fetch_config = config.clone();
        let mut shown = None;

        let mut results = match self
            .cache
            .get(&place, TTL, move || fetch(&fetch_config, &owned, units))
        {
            Lookup::Loading => vec![web::loading_result(&place, &what)],
            Lookup::Failed(reason) => vec![web::failure_result(&place, &what, &reason)],
            Lookup::Ready(None) => vec![
                SearchResult::new(
                    format!("notice:{place}"),
                    format!("No place called \u{201c}{}\u{201d}", title_case(&place)),
                    ResultKind::Notice,
                    1850,
                )
                .with_subtitle("Check the spelling, or pick one of the places below"),
            ],
            Lookup::Ready(Some(card)) => {
                self.remember(&card.place);
                shown = Some(card.place.clone());
                vec![result_for(card)]
            }
        };

        // Other places with that name, while it is being typed (`weather par` → Paris,
        // Parma, Paris (Texas), ...).
        results.extend(self.typed_suggestions(&config, &place, shown.as_deref()));
        results
    }

    /// Enter opens a web forecast for the place.
    fn resolve(&self, id: &str) -> Option<Result<LaunchSpec, String>> {
        let rest = id.strip_prefix("weather:")?;
        let (_, place) = rest.split_once(':')?;

        if place.is_empty() || place.chars().count() > 120 || place.chars().any(char::is_control) {
            return Some(Err("not a place".to_owned()));
        }

        Some(Ok(LaunchSpec {
            title: place.to_owned(),
            program: aujar_config::platform::opener().to_owned(),
            args: vec![format!(
                "https://duckduckgo.com/?q=weather+{}",
                web::url_encode(place).replace("%20", "+")
            )],
        }))
    }
}

fn title_case(text: &str) -> String {
    text.split(' ')
        .map(|word| {
            let mut chars = word.chars();

            chars
                .next()
                .map(|first| first.to_uppercase().collect::<String>() + chars.as_str())
                .unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    const FORECAST_SAMPLE: &str = r#"{
        "current": {"temperature_2m": 18.4, "apparent_temperature": 17.1, "relative_humidity_2m": 62,
                    "weather_code": 2, "wind_speed_10m": 11.5, "is_day": 1},
        "hourly": {"time": ["2026-10-11T14:00","2026-10-11T15:00"],
                   "temperature_2m": [18.4, 19.0], "weather_code": [2, 61],
                   "precipitation_probability": [20, 65], "is_day": [1, 1]},
        "daily": {"time": ["2026-10-11","2026-10-12","2026-10-13"],
                  "weather_code": [2, 61, 3],
                  "temperature_2m_max": [20.1, 17.0, 16.2],
                  "temperature_2m_min": [11.0, 10.4, 9.8],
                  "precipitation_probability_max": [20, 80, 5]}
    }"#;

    fn card(units: Units) -> WeatherCard {
        let config = ForecastConfig::new(
            GEOCODE,
            FORECAST,
            FORECAST_DAYS,
            FORECAST_HOURS,
            GEOCODE_CANDIDATES,
        )
        .unwrap();

        aujar_weather::open_meteo::parse_forecast(
            &serde_json::from_str(FORECAST_SAMPLE).unwrap(),
            "Paris",
            units,
            &config,
        )
        .unwrap()
    }

    #[test]
    fn recognises_weather_queries() {
        assert_eq!(parse_query("weather paris").as_deref(), Some("paris"));
        assert_eq!(
            parse_query("Weather in New York").as_deref(),
            Some("new york")
        );
        assert_eq!(
            parse_query("kathmandu weather").as_deref(),
            Some("kathmandu")
        );
        assert_eq!(parse_query("forecast oslo").as_deref(), Some("oslo"));
        assert_eq!(
            parse_query("weather in São Paulo").as_deref(),
            Some("são paulo")
        );
    }

    #[test]
    fn ignores_everything_else() {
        assert_eq!(parse_query("weather"), None);
        assert_eq!(parse_query("weather 12345"), None);
        assert_eq!(parse_query("firefox"), None);
        assert_eq!(parse_query("weather $(rm -rf)"), None);
    }

    #[test]
    fn builds_a_result_with_the_card_and_plain_lines() {
        let result = result_for(card(Units::Metric));

        assert_eq!(result.title, "18\u{b0}C  Partly cloudy");
        assert!(result.subtitle.as_deref().unwrap().contains("H 20\u{b0}C"));
        assert!(
            result
                .detail
                .as_deref()
                .unwrap()
                .contains("Mon|Light rain|17\u{b0}C|10\u{b0}C")
        );
        assert!(result.id.starts_with("weather:cloudy:"));
        assert_eq!(result.weather.unwrap().hours[0].label, "Now");
    }

    #[test]
    fn imperial_units_are_labelled() {
        let result = result_for(card(Units::Imperial));

        assert!(result.title.contains("\u{b0}F"));
        assert!(result.detail.unwrap().contains("mph"));
    }

    #[test]
    fn weather_alone_suggests_recent_then_favorite_places() {
        let provider = WeatherProvider::new(false, vec!["Pokhara".into(), "Paris".into()]);

        provider.remember("Paris, Île-de-France, France");

        let results = provider.search("weather");
        let titles: Vec<&str> = results.iter().map(|hit| hit.title.as_str()).collect();

        assert_eq!(titles, ["Paris", "Pokhara"]);
        assert_eq!(results[0].kind, ResultKind::Suggestion);
        assert_eq!(
            results[0].id,
            "suggest:place:weather Paris, Île-de-France, France"
        );
        assert_eq!(
            results[0].subtitle.as_deref(),
            Some("Île-de-France, France")
        );
        assert!(provider.search("forecast in").len() == 2);
    }

    #[test]
    fn typed_names_list_the_other_places() {
        let provider = WeatherProvider::new(false, Vec::new());
        let paris = |admin: &str, country: &str| Place {
            label: format!("Paris, {admin}, {country}"),
            latitude: 0.0,
            longitude: 0.0,
        };

        provider.cache.insert("paris", Some(card(Units::Metric)));
        provider.places.insert(
            "paris",
            vec![
                paris("Île-de-France", "France"),
                paris("Texas", "United States"),
            ],
        );

        let results = provider.search("weather paris");

        assert_eq!(results.len(), 3);
        assert_eq!(results[0].kind, ResultKind::Weather);
        assert!(
            results[1..]
                .iter()
                .all(|hit| hit.kind == ResultKind::Suggestion)
        );
        // A picked label asks for no more suggestions.
        assert!(
            provider
                .typed_suggestions(provider.config.as_ref().unwrap(), "paris, texas", None)
                .is_empty()
        );
    }

    #[test]
    fn recent_places_are_unique_and_bounded() {
        let provider = WeatherProvider::new(false, Vec::new());

        for index in 0..10 {
            provider.remember(&format!("Place {index}"));
        }

        provider.remember("place 9");

        assert_eq!(provider.recent().len(), RECENT_PLACES);
        assert_eq!(provider.recent()[0], "place 9");
    }

    #[test]
    fn serves_cache_and_resolves_safely() {
        let provider = WeatherProvider::new(false, Vec::new());

        provider.cache.insert("paris", Some(card(Units::Metric)));

        let results = provider.search("weather paris");

        assert_eq!(results.len(), 1);
        assert_eq!(results[0].kind, ResultKind::Weather);

        let spec = provider.resolve(&results[0].id).unwrap().unwrap();

        assert_eq!(spec.program, aujar_config::platform::opener());
        assert_eq!(spec.args, ["https://duckduckgo.com/?q=weather+Paris"]);
        assert!(provider.resolve("weather:clear:").unwrap().is_err());
    }
}
