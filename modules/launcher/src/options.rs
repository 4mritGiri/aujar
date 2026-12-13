//! [`LauncherOptions`]: which providers a launcher is built with.

/// Which providers a [`Launcher`](crate::Launcher) is built with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LauncherOptions {
    pub applications: bool,
    pub calculator: bool,
    pub units: bool,
    /// Downloads exchange rates, so it is opt-in.
    pub currency: bool,
    pub files: bool,
    pub system: bool,
    /// Runs arbitrary commands, so it is opt-in.
    pub shell: bool,
    /// `htop`: run a program on `PATH` in a terminal (no arguments; only indexed programs).
    pub commands: bool,
    /// `define word`. Sends the word to dictionaryapi.dev, only when you ask.
    pub dictionary: bool,
    /// `weather city`. Sends the place to Open-Meteo, only when you ask.
    pub weather: bool,
    /// Fahrenheit and mph instead of Celsius and km/h.
    pub imperial: bool,
    /// Places suggested when you type `weather` alone.
    pub weather_places: Vec<String>,
    /// The `aujar` executable, for Aujar's own utilities (`snip`, `awake 2h`); `None` leaves
    /// them out.
    pub aujar_exe: Option<String>,
    /// `stock aapl`. Sends the ticker to Yahoo Finance, only when you ask.
    pub stocks: bool,
    /// `nepse nabil`, `nepse gainers`. Sends the symbol to the Fintech Nepal NEPSE API, with
    /// your API key, only when you ask.
    pub nepse: bool,
    /// `nba`, `premier league`. Sends the league to ESPN, only when you ask.
    pub sports: bool,
    /// `< firefox`: switch to an open window (needs a backend for the session).
    pub windows: bool,
    /// `rdp office`: start a saved NexDesk connection. Reads only the names (and address and
    /// user) of NexDesk's `.rdp` files, never its password vault.
    pub nexdesk: bool,
    /// `wifi`, `bluetooth`, `display`...: open that page of GNOME Settings (only when
    /// `gnome-control-center` is installed).
    pub settings_panels: bool,
    /// `nepali date`, `bs 2082-08-27`: Bikram Sambat dates (nothing is sent anywhere).
    pub nepali_date: bool,
    pub file_roots: Vec<String>,
    pub file_depth: usize,
}

impl Default for LauncherOptions {
    fn default() -> Self {
        Self {
            applications: true,
            calculator: true,
            units: true,
            currency: false,
            files: true,
            system: true,
            shell: false,
            commands: true,
            dictionary: true,
            weather: true,
            imperial: false,
            weather_places: Vec::new(),
            aujar_exe: None,
            stocks: true,
            nepse: true,
            sports: true,
            windows: true,
            nexdesk: true,
            settings_panels: true,
            nepali_date: true,
            file_roots: vec!["~".to_owned()],
            file_depth: 4,
        }
    }
}
