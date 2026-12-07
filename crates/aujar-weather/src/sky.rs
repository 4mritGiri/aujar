//! The sky: a coarse condition derived from a WMO weather code.

use serde::{Deserialize, Serialize};

/// What the sky looks like, for icons and the animated background.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Sky {
    /// Clear or mostly clear.
    Clear,
    /// Partly cloudy.
    PartlyCloudy,
    /// Overcast.
    Cloudy,
    /// Fog or rime fog.
    Fog,
    /// Drizzle.
    Drizzle,
    /// Rain, showers or freezing rain.
    Rain,
    /// Snow, snow grains or snow showers.
    Snow,
    /// Thunderstorm, with or without hail.
    Storm,
}

impl Sky {
    /// The sky for a WMO weather interpretation code (as Open-Meteo reports it). Unknown codes
    /// count as cloudy.
    pub const fn from_wmo(code: i64) -> Self {
        match code {
            0 | 1 => Self::Clear,
            2 => Self::PartlyCloudy,
            45 | 48 => Self::Fog,
            51..=57 => Self::Drizzle,
            61..=67 | 80..=82 => Self::Rain,
            71..=77 | 85 | 86 => Self::Snow,
            95..=99 => Self::Storm,
            _ => Self::Cloudy,
        }
    }

    /// Whether something falls from this sky (rain, drizzle, snow, storm).
    pub const fn has_precipitation(self) -> bool {
        matches!(self, Self::Drizzle | Self::Rain | Self::Snow | Self::Storm)
    }

    /// The short key used in result ids (`weather:<key>:<place>`), kept stable for older UIs.
    pub const fn icon_key(self, is_day: bool) -> &'static str {
        match self {
            Self::Clear if is_day => "clear",
            Self::Clear => "clear-night",
            Self::PartlyCloudy | Self::Cloudy => "cloudy",
            Self::Fog => "fog",
            Self::Drizzle | Self::Rain => "rain",
            Self::Snow => "snow",
            Self::Storm => "storm",
        }
    }
}

/// How hard it rains or snows (drizzle counts as light rain).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Intensity {
    /// Light rain, drizzle, light snow, light showers.
    Light,
    /// The usual: moderate rain or snow.
    #[default]
    Moderate,
    /// Heavy rain or snow, thunderstorms.
    Heavy,
    /// Violent showers, thunderstorms with hail.
    Violent,
}

impl Intensity {
    /// The intensity a WMO code describes (`Moderate` for codes without precipitation).
    pub const fn from_wmo(code: i64) -> Self {
        match code {
            51 | 56 | 61 | 66 | 71 | 77 | 80 | 85 => Self::Light,
            55 | 57 | 65 | 67 | 75 | 86 | 95 => Self::Heavy,
            82 | 96 | 99 => Self::Violent,
            _ => Self::Moderate,
        }
    }

    /// How much more falls than usual: 0.5 (light) to 2.4 (violent).
    pub const fn scale(self) -> f32 {
        match self {
            Self::Light => 0.5,
            Self::Moderate => 1.0,
            Self::Heavy => 1.7,
            Self::Violent => 2.4,
        }
    }
}

/// A WMO weather interpretation code in words.
pub const fn describe(code: i64) -> &'static str {
    match code {
        0 => "Clear sky",
        1 => "Mostly clear",
        2 => "Partly cloudy",
        3 => "Overcast",
        45 | 48 => "Fog",
        51 | 53 | 55 => "Drizzle",
        56 | 57 => "Freezing drizzle",
        61 => "Light rain",
        63 => "Rain",
        65 => "Heavy rain",
        66 | 67 => "Freezing rain",
        71 => "Light snow",
        73 => "Snow",
        75 => "Heavy snow",
        77 => "Snow grains",
        80..=82 => "Rain showers",
        85 | 86 => "Snow showers",
        95 => "Thunderstorm",
        96 | 99 => "Thunderstorm with hail",
        _ => "Unknown",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_map_to_skies() {
        assert_eq!(Sky::from_wmo(0), Sky::Clear);
        assert_eq!(Sky::from_wmo(2), Sky::PartlyCloudy);
        assert_eq!(Sky::from_wmo(3), Sky::Cloudy);
        assert_eq!(Sky::from_wmo(48), Sky::Fog);
        assert_eq!(Sky::from_wmo(81), Sky::Rain);
        assert_eq!(Sky::from_wmo(86), Sky::Snow);
        assert_eq!(Sky::from_wmo(99), Sky::Storm);
        assert_eq!(Sky::from_wmo(1234), Sky::Cloudy);
    }

    #[test]
    fn icon_keys_stay_compatible() {
        assert_eq!(Sky::Clear.icon_key(true), "clear");
        assert_eq!(Sky::Clear.icon_key(false), "clear-night");
        assert_eq!(Sky::PartlyCloudy.icon_key(true), "cloudy");
        assert_eq!(Sky::Drizzle.icon_key(true), "rain");
    }

    #[test]
    fn intensity_follows_the_code() {
        assert_eq!(Intensity::from_wmo(61), Intensity::Light);
        assert_eq!(Intensity::from_wmo(63), Intensity::Moderate);
        assert_eq!(Intensity::from_wmo(65), Intensity::Heavy);
        assert_eq!(Intensity::from_wmo(82), Intensity::Violent);
        assert_eq!(Intensity::from_wmo(75), Intensity::Heavy);
        assert!(Intensity::Light.scale() < Intensity::Violent.scale());
    }

    #[test]
    fn words_for_codes() {
        assert_eq!(describe(2), "Partly cloudy");
        assert_eq!(describe(-1), "Unknown");
        assert!(Sky::Snow.has_precipitation());
        assert!(!Sky::Fog.has_precipitation());
    }
}
