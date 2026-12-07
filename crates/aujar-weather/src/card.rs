//! The weather card the launcher shows, and how its values are labelled.

use crate::sky::{Intensity, Sky};
use serde::{Deserialize, Serialize};

/// Metric (°C, km/h) or imperial (°F, mph).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Units {
    /// Celsius and km/h.
    #[default]
    Metric,
    /// Fahrenheit and mph.
    Imperial,
}

impl Units {
    /// `imperial` as stored in the settings (`weather.imperial`).
    pub const fn from_imperial(imperial: bool) -> Self {
        if imperial {
            Self::Imperial
        } else {
            Self::Metric
        }
    }

    /// `°C` or `°F`.
    pub const fn temperature_unit(self) -> &'static str {
        match self {
            Self::Metric => "\u{b0}C",
            Self::Imperial => "\u{b0}F",
        }
    }

    /// `km/h` or `mph`.
    pub const fn wind_unit(self) -> &'static str {
        match self {
            Self::Metric => "km/h",
            Self::Imperial => "mph",
        }
    }

    /// `12°C`.
    pub fn temperature(self, value: i32) -> String {
        format!("{value}{}", self.temperature_unit())
    }

    /// `12°`, for tight places where the unit is shown elsewhere.
    pub fn degrees(value: i32) -> String {
        format!("{value}\u{b0}")
    }

    /// `8 km/h`.
    pub fn wind(self, value: i32) -> String {
        format!("{value} {}", self.wind_unit())
    }

    /// An hour of the day as a column label: `14` (metric) or `2PM` (imperial).
    pub fn hour_label(self, hour: u32) -> String {
        match self {
            Self::Metric => format!("{hour:02}"),
            Self::Imperial => {
                let (twelve, suffix) = match hour % 24 {
                    0 => (12, "AM"),
                    h @ 1..=11 => (h, "AM"),
                    12 => (12, "PM"),
                    h => (h - 12, "PM"),
                };

                format!("{twelve}{suffix}")
            }
        }
    }
}

/// One hour of the hourly strip.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hour {
    /// `Now`, `14` or `2PM`.
    pub label: String,
    /// The sky that hour.
    pub sky: Sky,
    /// Daylight that hour (sun or moon icon).
    pub is_day: bool,
    /// Rounded temperature.
    pub temperature: i32,
    /// Chance of precipitation, percent.
    pub precipitation_chance: Option<u8>,
}

/// One day of the daily list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Day {
    /// `Today`, `Mon`, ...
    pub label: String,
    /// The day's sky.
    pub sky: Sky,
    /// The day's condition in words.
    pub condition: String,
    /// Rounded high.
    pub high: i32,
    /// Rounded low.
    pub low: i32,
    /// Highest chance of precipitation that day, percent.
    pub precipitation_chance: Option<u8>,
}

/// Everything the launcher shows for one place.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WeatherCard {
    /// `Kathmandu, Bagmati Province, Nepal`.
    pub place: String,
    /// Units every value is in.
    pub units: Units,
    /// Daylight now at the place.
    pub is_day: bool,
    /// The sky now.
    pub sky: Sky,
    /// The condition now in words (`Clear sky`).
    pub condition: String,
    /// How hard it rains or snows now. Older daemons omit it.
    #[serde(default)]
    pub intensity: Intensity,
    /// Rounded temperature now.
    pub temperature: i32,
    /// Rounded apparent temperature now.
    pub feels_like: Option<i32>,
    /// Relative humidity now, percent.
    pub humidity: Option<u8>,
    /// Rounded wind speed now.
    pub wind: Option<i32>,
    /// Chance of precipitation this hour, percent.
    pub precipitation_chance: Option<u8>,
    /// Today's rounded high.
    pub high: Option<i32>,
    /// Today's rounded low.
    pub low: Option<i32>,
    /// The next hours, starting with `Now`.
    pub hours: Vec<Hour>,
    /// The next days, starting with `Today`.
    pub days: Vec<Day>,
}

impl WeatherCard {
    /// The result title: `12°C  Clear sky`.
    pub fn title(&self) -> String {
        format!(
            "{}  {}",
            self.units.temperature(self.temperature),
            self.condition
        )
    }

    /// The result subtitle: the place, today's high and low, and the apparent temperature.
    pub fn subtitle(&self) -> String {
        let mut facts = Vec::new();

        if let (Some(high), Some(low)) = (self.high, self.low) {
            facts.push(format!(
                "H {}  L {}",
                self.units.temperature(high),
                self.units.temperature(low)
            ));
        }

        if let Some(feels) = self.feels_like {
            facts.push(format!("feels {}", self.units.temperature(feels)));
        }

        if facts.is_empty() {
            self.place.clone()
        } else {
            format!("{} \u{b7} {}", self.place, facts.join(" \u{b7} "))
        }
    }

    /// The card as plain lines for clients that cannot draw it: the condition, humidity and
    /// wind, a blank line, then `Day|Condition|High|Low` per day.
    pub fn detail_lines(&self) -> Vec<String> {
        let mut lines = vec![self.condition.clone()];

        if let Some(humidity) = self.humidity {
            lines.push(format!("Humidity {humidity}%"));
        }

        if let Some(wind) = self.wind {
            lines.push(format!("Wind {}", self.units.wind(wind)));
        }

        lines.push(String::new());

        for day in &self.days {
            lines.push(format!(
                "{}|{}|{}|{}",
                day.label,
                day.condition,
                self.units.temperature(day.high),
                self.units.temperature(day.low)
            ));
        }

        lines
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_follow_the_units() {
        assert_eq!(Units::Metric.temperature(12), "12\u{b0}C");
        assert_eq!(Units::Imperial.wind(7), "7 mph");
        assert_eq!(Units::degrees(-3), "-3\u{b0}");
        assert_eq!(Units::from_imperial(true), Units::Imperial);
    }

    #[test]
    fn hours_read_naturally() {
        assert_eq!(Units::Metric.hour_label(7), "07");
        assert_eq!(Units::Imperial.hour_label(0), "12AM");
        assert_eq!(Units::Imperial.hour_label(12), "12PM");
        assert_eq!(Units::Imperial.hour_label(15), "3PM");
    }
}
