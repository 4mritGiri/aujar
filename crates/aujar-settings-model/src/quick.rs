//! Quick settings: a few settings changed right where they matter, in the preview pane of a
//! search result (°C or °F on a weather result), without opening the settings panel.
//!
//! Each [`QuickSetting`] is a short list of choices bound to one setting. Which ones a result
//! offers depends on its kind ([`QuickSetting::for_kind`]); the UI draws them as a segmented
//! control and links to the full settings page ([`QuickSetting::page`]).

use crate::catalog::PageId;
use crate::error::ModelError;
use aujar_config::Settings;

/// A setting that can be changed from a result's preview pane.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum QuickSetting {
    /// Celsius and km/h, or Fahrenheit and mph (`weather.imperial`).
    WeatherUnits,
}

impl QuickSetting {
    /// Every quick setting.
    pub const ALL: [QuickSetting; 1] = [QuickSetting::WeatherUnits];

    /// The quick settings a result of `kind` (the daemon's `SearchHit::kind`) offers.
    pub fn for_kind(kind: &str) -> &'static [QuickSetting] {
        match kind {
            "weather" => &[QuickSetting::WeatherUnits],
            _ => &[],
        }
    }

    /// The label beside the control.
    pub const fn label(self) -> &'static str {
        match self {
            Self::WeatherUnits => "Units",
        }
    }

    /// The choices, in the order they are drawn.
    pub const fn choices(self) -> &'static [&'static str] {
        match self {
            Self::WeatherUnits => &["\u{b0}C", "\u{b0}F"],
        }
    }

    /// The tooltip of each choice, same order as [`QuickSetting::choices`].
    pub const fn hints(self) -> &'static [&'static str] {
        match self {
            Self::WeatherUnits => &["Celsius and km/h", "Fahrenheit and mph"],
        }
    }

    /// The settings page that has this setting and its neighbours.
    pub const fn page(self) -> PageId {
        match self {
            Self::WeatherUnits => PageId::Search,
        }
    }

    /// Whether the search results must be fetched again for the change to show (the daemon
    /// builds its providers from the setting).
    pub const fn refreshes_results(self) -> bool {
        match self {
            Self::WeatherUnits => true,
        }
    }

    /// The index of the choice `settings` holds.
    pub fn selected(self, settings: &Settings) -> usize {
        match self {
            Self::WeatherUnits => usize::from(settings.weather.imperial),
        }
    }

    /// Select `choice`. Returns whether the setting changed; an index past the choices is
    /// refused and leaves `settings` as it was.
    pub fn apply(self, settings: &mut Settings, choice: usize) -> Result<bool, ModelError> {
        if choice >= self.choices().len() {
            return Err(ModelError::UnknownChoice {
                setting: self.label(),
                choice,
            });
        }

        if self.selected(settings) == choice {
            return Ok(false);
        }

        match self {
            Self::WeatherUnits => settings.weather.imperial = choice == 1,
        }

        tracing::debug!(setting = ?self, choice, "quick setting");

        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weather_results_offer_units_and_others_nothing() {
        assert_eq!(
            QuickSetting::for_kind("weather"),
            &[QuickSetting::WeatherUnits]
        );
        assert!(QuickSetting::for_kind("file").is_empty());
    }

    #[test]
    fn units_switch_between_celsius_and_fahrenheit() -> Result<(), ModelError> {
        let mut settings = Settings::default();
        let units = QuickSetting::WeatherUnits;

        assert_eq!(units.choices()[units.selected(&settings)], "\u{b0}C");
        assert!(units.apply(&mut settings, 1)?);
        assert!(settings.weather.imperial);
        assert_eq!(units.choices()[units.selected(&settings)], "\u{b0}F");
        // Choosing the current one changes nothing.
        assert!(!units.apply(&mut settings, 1)?);

        Ok(())
    }

    #[test]
    fn an_unknown_choice_is_refused() {
        let mut settings = Settings::default();

        assert_eq!(
            QuickSetting::WeatherUnits.apply(&mut settings, 7),
            Err(ModelError::UnknownChoice {
                setting: "Units",
                choice: 7
            })
        );
        assert!(!settings.weather.imperial);
    }

    #[test]
    fn every_setting_has_a_hint_per_choice() {
        for setting in QuickSetting::ALL {
            assert_eq!(
                setting.choices().len(),
                setting.hints().len(),
                "{setting:?}"
            );
            assert!(setting.selected(&Settings::default()) < setting.choices().len());
        }
    }
}
