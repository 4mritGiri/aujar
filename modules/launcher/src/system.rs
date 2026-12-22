//! System commands: lock, sleep, restart, shut down, log out, system settings.

use crate::{
    model::{LaunchSpec, Provider, ResultKind, SearchResult},
    ranking::score,
};

struct Action {
    id: &'static str,
    title: &'static str,
    subtitle: &'static str,
    keywords: &'static [&'static str],
    program: &'static str,
    args: Vec<String>,
}

fn action(
    id: &'static str,
    title: &'static str,
    subtitle: &'static str,
    keywords: &'static [&'static str],
    program: &'static str,
    args: &[&str],
) -> Action {
    Action {
        id,
        title,
        subtitle,
        keywords,
        program,
        args: args.iter().map(|arg| (*arg).to_owned()).collect(),
    }
}

pub struct SystemProvider {
    actions: Vec<Action>,
}

fn on_path(program: &str) -> bool {
    std::env::var_os("PATH")
        .map(|paths| std::env::split_paths(&paths).any(|dir| dir.join(program).is_file()))
        .unwrap_or(false)
}

impl SystemProvider {
    pub fn new() -> Self {
        let mut actions = platform_actions();

        if on_path("nmcli") {
            actions.push(action(
                "system:wifi-on",
                "Turn Wi-Fi On",
                "Enable the wireless radio",
                &["wifi on", "wi-fi on", "enable wifi", "turn on wifi"],
                "nmcli",
                &["radio", "wifi", "on"],
            ));
            actions.push(action(
                "system:wifi-off",
                "Turn Wi-Fi Off",
                "Disable the wireless radio",
                &["wifi off", "wi-fi off", "disable wifi", "turn off wifi"],
                "nmcli",
                &["radio", "wifi", "off"],
            ));
        }

        if on_path("bluetoothctl") {
            actions.push(action(
                "system:bluetooth-on",
                "Turn Bluetooth On",
                "Power on the Bluetooth adapter",
                &["bluetooth on", "enable bluetooth", "turn on bluetooth"],
                "bluetoothctl",
                &["power", "on"],
            ));
            actions.push(action(
                "system:bluetooth-off",
                "Turn Bluetooth Off",
                "Power off the Bluetooth adapter",
                &["bluetooth off", "disable bluetooth", "turn off bluetooth"],
                "bluetoothctl",
                &["power", "off"],
            ));
        }

        // PipeWire first, then PulseAudio.
        if on_path("wpctl") {
            actions.push(action(
                "system:mute",
                "Mute / Unmute Volume",
                "Toggle the default output",
                &["mute", "unmute", "toggle mute", "volume mute"],
                "wpctl",
                &["set-mute", "@DEFAULT_AUDIO_SINK@", "toggle"],
            ));
        } else if on_path("pactl") {
            actions.push(action(
                "system:mute",
                "Mute / Unmute Volume",
                "Toggle the default output",
                &["mute", "unmute", "toggle mute", "volume mute"],
                "pactl",
                &["set-sink-mute", "@DEFAULT_SINK@", "toggle"],
            ));
        }

        // GNOME appearance (a harmless no-op elsewhere: the schema is missing).
        if on_path("gsettings") {
            actions.push(action(
                "system:dark-mode",
                "Dark Mode",
                "Switch the desktop to the dark style",
                &["dark mode", "dark theme", "night mode"],
                "gsettings",
                &[
                    "set",
                    "org.gnome.desktop.interface",
                    "color-scheme",
                    "prefer-dark",
                ],
            ));
            actions.push(action(
                "system:light-mode",
                "Light Mode",
                "Switch the desktop to the light style",
                &["light mode", "light theme", "day mode"],
                "gsettings",
                &[
                    "set",
                    "org.gnome.desktop.interface",
                    "color-scheme",
                    "default",
                ],
            ));
        }

        for (program, title) in [
            ("gnome-control-center", "System Settings"),
            ("systemsettings", "System Settings"),
        ] {
            if on_path(program) {
                actions.push(Action {
                    id: "system:settings",
                    title,
                    subtitle: "Open the desktop settings",
                    keywords: &["settings", "preferences", "control center"],
                    program,
                    args: Vec::new(),
                });
                break;
            }
        }

        Self { actions }
    }
}

/// Lock, sleep, restart, shut down and log out (plus whatever else only this platform offers).
#[cfg(not(any(windows, target_os = "macos")))]
fn platform_actions() -> Vec<Action> {
    let mut actions = vec![
        action(
            "system:lock",
            "Lock Screen",
            "Lock this session",
            &["lock", "lock screen"],
            "loginctl",
            &["lock-session"],
        ),
        action(
            "system:sleep",
            "Sleep",
            "Suspend to RAM",
            &["sleep", "suspend"],
            "systemctl",
            &["suspend"],
        ),
        action(
            "system:restart",
            "Restart",
            "Reboot the computer",
            &["restart", "reboot"],
            "systemctl",
            &["reboot"],
        ),
        action(
            "system:shutdown",
            "Shut Down",
            "Power off the computer",
            &["shut down", "shutdown", "power off", "poweroff"],
            "systemctl",
            &["poweroff"],
        ),
    ];

    // Ends the whole login session without a prompt, on any systemd desktop.
    let session = std::env::var("XDG_SESSION_ID")
        .ok()
        .filter(|id| !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric()));

    if let Some(session) = session {
        actions.push(Action {
            id: "system:logout",
            title: "Log Out",
            subtitle: "End this session",
            keywords: &["log out", "logout", "sign out"],
            program: "loginctl",
            args: vec!["terminate-session".into(), session],
        });
    }

    actions
}

/// Windows: the built-in tools, nothing to install.
#[cfg(windows)]
fn platform_actions() -> Vec<Action> {
    const PERSONALIZE: &str = r"HKCU:\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";

    // Dark or light for apps and for Windows itself (`0` is dark).
    let theme = |light: &str| -> Vec<String> {
        vec![
            "-NoProfile".into(),
            "-NonInteractive".into(),
            "-WindowStyle".into(),
            "Hidden".into(),
            "-Command".into(),
            format!(
                "$key = '{PERSONALIZE}'; \
                 Set-ItemProperty -Path $key -Name AppsUseLightTheme -Value {light}; \
                 Set-ItemProperty -Path $key -Name SystemUsesLightTheme -Value {light}"
            ),
        ]
    };

    vec![
        action(
            "system:lock",
            "Lock Screen",
            "Lock this computer",
            &["lock", "lock screen"],
            "rundll32.exe",
            &["user32.dll,LockWorkStation"],
        ),
        action(
            "system:sleep",
            "Sleep",
            "Put the computer to sleep",
            &["sleep", "suspend"],
            "powershell.exe",
            &[
                "-NoProfile",
                "-NonInteractive",
                "-WindowStyle",
                "Hidden",
                "-Command",
                "Add-Type -AssemblyName System.Windows.Forms; \
                 [System.Windows.Forms.Application]::SetSuspendState('Suspend', $false, $false)",
            ],
        ),
        action(
            "system:restart",
            "Restart",
            "Restart the computer",
            &["restart", "reboot"],
            "shutdown.exe",
            &["/r", "/t", "0"],
        ),
        action(
            "system:shutdown",
            "Shut Down",
            "Turn the computer off",
            &["shut down", "shutdown", "power off", "poweroff"],
            "shutdown.exe",
            &["/s", "/t", "0"],
        ),
        action(
            "system:logout",
            "Sign Out",
            "End this session",
            &["log out", "logout", "sign out"],
            "shutdown.exe",
            &["/l"],
        ),
        Action {
            id: "system:dark-mode",
            title: "Dark Mode",
            subtitle: "Switch Windows and apps to dark",
            keywords: &["dark mode", "dark theme", "night mode"],
            program: "powershell.exe",
            args: theme("0"),
        },
        Action {
            id: "system:light-mode",
            title: "Light Mode",
            subtitle: "Switch Windows and apps to light",
            keywords: &["light mode", "light theme", "day mode"],
            program: "powershell.exe",
            args: theme("1"),
        },
        action(
            "system:settings",
            "Settings",
            "Open Windows Settings",
            &["settings", "preferences", "control panel"],
            "explorer.exe",
            &["ms-settings:"],
        ),
    ]
}

/// macOS: `pmset` and System Events (the system may ask once to let Aujar control it).
#[cfg(target_os = "macos")]
fn platform_actions() -> Vec<Action> {
    let events = |command: &str| -> Vec<String> {
        vec![
            "-e".into(),
            format!("tell application \"System Events\" to {command}"),
        ]
    };

    vec![
        action(
            "system:lock",
            "Lock Screen",
            "Turn the display off and lock",
            &["lock", "lock screen"],
            "pmset",
            &["displaysleepnow"],
        ),
        action(
            "system:sleep",
            "Sleep",
            "Put the Mac to sleep",
            &["sleep", "suspend"],
            "pmset",
            &["sleepnow"],
        ),
        Action {
            id: "system:restart",
            title: "Restart",
            subtitle: "Restart the Mac",
            keywords: &["restart", "reboot"],
            program: "osascript",
            args: events("restart"),
        },
        Action {
            id: "system:shutdown",
            title: "Shut Down",
            subtitle: "Turn the Mac off",
            keywords: &["shut down", "shutdown", "power off", "poweroff"],
            program: "osascript",
            args: events("shut down"),
        },
        Action {
            id: "system:logout",
            title: "Log Out",
            subtitle: "End this session",
            keywords: &["log out", "logout", "sign out"],
            program: "osascript",
            args: events("log out"),
        },
        Action {
            id: "system:dark-mode",
            title: "Dark Mode",
            subtitle: "Switch macOS to dark",
            keywords: &["dark mode", "dark theme", "night mode"],
            program: "osascript",
            args: events("tell appearance preferences to set dark mode to true"),
        },
        Action {
            id: "system:light-mode",
            title: "Light Mode",
            subtitle: "Switch macOS to light",
            keywords: &["light mode", "light theme", "day mode"],
            program: "osascript",
            args: events("tell appearance preferences to set dark mode to false"),
        },
        Action {
            id: "system:mute",
            title: "Mute / Unmute Volume",
            subtitle: "Toggle the sound output",
            keywords: &["mute", "unmute", "toggle mute", "volume mute"],
            program: "osascript",
            args: vec![
                "-e".into(),
                "set volume output muted not (output muted of (get volume settings))".into(),
            ],
        },
        action(
            "system:settings",
            "System Settings",
            "Open System Settings",
            &["settings", "preferences", "control center"],
            "open",
            &["-b", "com.apple.systempreferences"],
        ),
    ]
}

impl Default for SystemProvider {
    fn default() -> Self {
        Self::new()
    }
}

impl Provider for SystemProvider {
    fn id(&self) -> &'static str {
        "system"
    }

    fn search(&self, query: &str) -> Vec<SearchResult> {
        if query.trim().chars().count() < 2 {
            return Vec::new();
        }

        // `kind:action` lists every action and `kind:action lock` only the matching ones (the
        // launcher's Actions button, with and without text typed).
        let lowered = query.trim().to_lowercase();

        if let Some(text) = lowered
            .strip_prefix("kind:action")
            .filter(|rest| rest.is_empty() || rest.starts_with(' '))
            .map(str::trim)
        {
            return self
                .actions
                .iter()
                .filter_map(|action| {
                    let points = if text.is_empty() {
                        Some(500)
                    } else {
                        std::iter::once(action.title)
                            .chain(action.keywords.iter().copied())
                            .filter_map(|candidate| score(text, candidate))
                            .max()
                    };

                    points.map(|points| SearchResult {
                        id: action.id.to_owned(),
                        title: action.title.to_owned(),
                        subtitle: Some(action.subtitle.to_owned()),
                        kind: ResultKind::System,
                        score: points,
                        icon: None,
                        detail: None,
                        weather: None,
                        quote: None,
                    })
                })
                .collect();
        }

        self.actions
            .iter()
            .filter_map(|action| {
                let best = std::iter::once(action.title)
                    .chain(action.keywords.iter().copied())
                    .filter_map(|text| score(query, text))
                    .max()?;

                // Below applications: a stray "sl" must not outrank the app you want.
                Some(SearchResult {
                    id: action.id.to_owned(),
                    title: action.title.to_owned(),
                    subtitle: Some(action.subtitle.to_owned()),
                    kind: ResultKind::System,
                    score: best.saturating_sub(250),
                    icon: None,
                    detail: None,
                    weather: None,
                    quote: None,
                })
            })
            .collect()
    }

    fn resolve(&self, id: &str) -> Option<Result<LaunchSpec, String>> {
        let action = self.actions.iter().find(|action| action.id == id)?;

        Some(Ok(LaunchSpec {
            title: action.title.to_owned(),
            program: action.program.to_owned(),
            args: action.args.clone(),
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_by_keyword() {
        let results = SystemProvider::new().search("reboot");

        assert!(results.iter().any(|result| result.id == "system:restart"));
    }

    #[test]
    fn kind_action_lists_every_action() {
        let provider = SystemProvider::new();
        let listed = provider.search("kind:action");

        // Four core power/session actions are always present. Additional actions depend on
        // desktop tools (NetworkManager, PipeWire, GNOME, etc.) available on this host.
        assert_eq!(listed.len(), provider.actions.len());
        assert!(listed.len() >= 4);
        assert!(listed.iter().any(|result| result.id == "system:lock"));
        assert!(
            listed
                .iter()
                .all(|result| provider.resolve(&result.id).is_some())
        );

        let locks = provider.search("kind:action lock");

        assert!(locks.iter().any(|result| result.id == "system:lock"));
        assert!(locks.len() < listed.len());
        assert!(provider.search("kind:action zzzzqq").is_empty());
    }

    #[test]
    fn ignores_one_character_queries() {
        assert!(SystemProvider::new().search("s").is_empty());
    }

    #[test]
    fn resolves_known_ids_only() {
        let provider = SystemProvider::new();

        assert!(provider.resolve("system:lock").is_some());
        assert!(provider.resolve("system:rm-rf").is_none());
    }
}
