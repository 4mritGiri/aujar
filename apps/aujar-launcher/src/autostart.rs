//! `aujar autostart enable|disable`: start Aujar when you log in.
//!
//! Only the UI is registered on Windows and macOS: it starts the daemon beside it. The plan
//! for each OS is built by pure functions (tested everywhere); applying it writes a file or
//! runs a program, never through a shell.
//!
//! | OS      | Mechanism                                                                  |
//! |---------|----------------------------------------------------------------------------|
//! | Linux   | the packaged systemd user units, `aujar.service` and `aujar-ui.service`     |
//! | macOS   | a LaunchAgent, `~/Library/LaunchAgents/dev.aujar.Aujar.plist`              |
//! | Windows | the `Aujar` value under `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` |

use std::{
    ffi::OsString,
    path::{Path, PathBuf},
    process::Command,
};

use anyhow::{Context, Result, bail};
use aujar_config::platform::{self, Os};

const LABEL: &str = "dev.aujar.Aujar";
const RUN_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_VALUE: &str = "Aujar";
const UNITS: [&str; 2] = ["aujar.service", "aujar-ui.service"];

/// What enabling or disabling consists of.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Plan {
    /// A file to create, with its contents.
    pub write: Option<(PathBuf, String)>,
    /// A file to delete (missing is fine).
    pub remove: Option<PathBuf>,
    /// Programs to run, with their arguments.
    pub commands: Vec<Vec<String>>,
    /// What to tell the user afterwards.
    pub message: String,
}

/// The UI program installed beside `cli_exe` (`aujar` / `aujar.exe`).
pub fn ui_beside(cli_exe: &Path) -> Option<PathBuf> {
    let dir = cli_exe.parent()?;
    let name = match cli_exe.extension() {
        Some(extension) if extension.eq_ignore_ascii_case("exe") => "aujar-ui.exe",
        _ => "aujar-ui",
    };

    Some(dir.join(name))
}

fn escape_xml(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// A LaunchAgent that opens the UI at login. No `KeepAlive`: a UI that finds another one
/// running exits on purpose, and launchd would start it again forever.
pub fn launch_agent_plist(ui: &Path) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
         <plist version=\"1.0\">\n\
         <dict>\n\
         \t<key>Label</key>\n\
         \t<string>{LABEL}</string>\n\
         \t<key>ProgramArguments</key>\n\
         \t<array>\n\
         \t\t<string>{}</string>\n\
         \t\t<string>--background</string>\n\
         \t</array>\n\
         \t<key>RunAtLoad</key>\n\
         \t<true/>\n\
         \t<key>ProcessType</key>\n\
         \t<string>Interactive</string>\n\
         </dict>\n\
         </plist>\n",
        // The plist is read by macOS even when a test on another OS builds it.
        escape_xml(&ui.to_string_lossy().replace('\\', "/")),
    )
}

fn plist_path(env: &dyn Fn(&str) -> Option<OsString>) -> Result<PathBuf> {
    let home = platform::home_dir_for(Os::MacOs, env).context("the home directory is unknown")?;

    Ok(home
        .join("Library/LaunchAgents")
        .join(format!("{LABEL}.plist")))
}

fn systemctl(action: &str) -> Vec<String> {
    ["systemctl", "--user", action, "--now"]
        .into_iter()
        .chain(UNITS)
        .map(str::to_owned)
        .collect()
}

/// What it takes to start the UI (`ui`) at login.
pub fn plan_enable(os: Os, ui: &Path, env: &dyn Fn(&str) -> Option<OsString>) -> Result<Plan> {
    Ok(match os {
        Os::Linux => Plan {
            commands: vec![systemctl("enable")],
            message: format!("Enabled: systemd user units {}", UNITS.join(" and ")),
            ..Plan::default()
        },
        Os::MacOs => {
            let path = plist_path(env)?;

            Plan {
                message: format!(
                    "Enabled: Aujar opens at login ({}). Open it now from Applications.",
                    path.display()
                ),
                write: Some((path, launch_agent_plist(ui))),
                ..Plan::default()
            }
        }
        Os::Windows => Plan {
            commands: vec![
                [
                    "reg",
                    "add",
                    RUN_KEY,
                    "/v",
                    RUN_VALUE,
                    "/t",
                    "REG_SZ",
                    "/d",
                    // At login the UI stays out of sight until the shortcut.
                    &format!("\"{}\" --background", ui.display()),
                    "/f",
                ]
                .map(str::to_owned)
                .to_vec(),
            ],
            message: format!("Enabled: Aujar opens at login ({RUN_KEY}\\{RUN_VALUE})"),
            ..Plan::default()
        },
    })
}

/// What it takes to stop starting at login. Missing pieces are not an error.
pub fn plan_disable(os: Os, env: &dyn Fn(&str) -> Option<OsString>) -> Result<Plan> {
    Ok(match os {
        Os::Linux => Plan {
            // Stops the running daemon and UI too, as `enable --now` started them.
            commands: vec![systemctl("disable")],
            ..Plan::default()
        },
        Os::MacOs => Plan {
            remove: Some(plist_path(env)?),
            ..Plan::default()
        },
        Os::Windows => Plan {
            commands: vec![
                ["reg", "delete", RUN_KEY, "/v", RUN_VALUE, "/f"]
                    .map(str::to_owned)
                    .to_vec(),
            ],
            ..Plan::default()
        },
    }
    .with_message("Disabled: Aujar no longer opens at login"))
}

impl Plan {
    fn with_message(mut self, message: &str) -> Self {
        message.clone_into(&mut self.message);
        self
    }
}

fn apply(plan: &Plan, strict: bool) -> Result<()> {
    if let Some((path, contents)) = &plan.write {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("cannot create {}", parent.display()))?;
        }

        std::fs::write(path, contents)
            .with_context(|| format!("cannot write {}", path.display()))?;
    }

    if let Some(path) = &plan.remove {
        match std::fs::remove_file(path) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(error).context(format!("cannot remove {}", path.display())),
        }
    }

    for command in &plan.commands {
        let Some((program, args)) = command.split_first() else {
            continue;
        };
        let status = Command::new(program)
            .args(args)
            .status()
            .with_context(|| format!("cannot run `{program}`"))?;

        if strict && !status.success() {
            bail!("`{}` failed ({status})", command.join(" "));
        }
    }

    Ok(())
}

/// The file that records "do not open Aujar at login" for this account, so the automatic setup
/// (`aujar setup --auto`) never turns autostart back on after `aujar autostart disable`.
pub fn opt_out_marker() -> PathBuf {
    platform::state_dir().join("autostart-off")
}

/// Whether this account turned autostart off.
pub fn opted_out() -> bool {
    opt_out_marker().exists()
}

/// Whether Aujar already opens at login for this account.
pub fn is_registered() -> bool {
    let quiet = |program: &str, args: &[&str]| {
        Command::new(program)
            .args(args)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|status| status.success())
    };

    match Os::current() {
        Os::Linux => quiet(
            "systemctl",
            &[
                "--user",
                "is-enabled",
                "--quiet",
                "aujar.service",
                "aujar-ui.service",
            ],
        ),
        Os::MacOs => {
            let Some(ui) = std::env::current_exe().ok().as_deref().and_then(ui_beside) else {
                return false;
            };

            plist_path(&|name| std::env::var_os(name)).is_ok_and(|path| {
                std::fs::read_to_string(path).is_ok_and(|text| text == launch_agent_plist(&ui))
            })
        }
        Os::Windows => {
            let Some(ui) = std::env::current_exe().ok().as_deref().and_then(ui_beside) else {
                return false;
            };

            Command::new("reg")
                .args(["query", RUN_KEY, "/v", RUN_VALUE])
                .output()
                .is_ok_and(|output| {
                    output.status.success()
                        && String::from_utf8_lossy(&output.stdout)
                            .contains(&ui.display().to_string())
                })
        }
    }
}

/// `aujar autostart enable`.
pub fn enable() -> Result<String> {
    let _ = std::fs::remove_file(opt_out_marker());

    register()
}

/// Register the login item without touching the opt-out (what `aujar setup` uses).
pub fn register() -> Result<String> {
    let os = Os::current();
    let exe = std::env::current_exe().context("cannot find this program")?;
    let ui = ui_beside(&exe).context("cannot find the folder of this program")?;

    if os != Os::Linux && !ui.is_file() {
        bail!(
            "the Aujar UI is not beside this program ({}): run the aujar that came with it",
            ui.display()
        );
    }

    let plan = plan_enable(os, &ui, &|name| std::env::var_os(name))?;

    apply(&plan, true)?;

    Ok(plan.message)
}

/// `aujar autostart disable`.
pub fn disable() -> Result<String> {
    let marker = opt_out_marker();

    if let Some(parent) = marker.parent() {
        let _ = std::fs::create_dir_all(parent);
    }

    std::fs::write(
        &marker,
        "Aujar does not open at login: `aujar autostart enable`\n",
    )
    .with_context(|| format!("cannot write {}", marker.display()))?;

    let plan = plan_disable(Os::current(), &|name| std::env::var_os(name))?;

    apply(&plan, false)?;

    Ok(plan.message)
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    fn env(pairs: &'static [(&'static str, &'static str)]) -> impl Fn(&str) -> Option<OsString> {
        move |name| {
            pairs
                .iter()
                .find(|(key, _)| *key == name)
                .map(|(_, value)| OsString::from(value))
        }
    }

    #[test]
    fn the_ui_is_found_beside_the_command() {
        assert_eq!(
            ui_beside(Path::new("/Applications/Aujar.app/Contents/MacOS/aujar")),
            Some(PathBuf::from(
                "/Applications/Aujar.app/Contents/MacOS/aujar-ui"
            ))
        );
        assert_eq!(
            ui_beside(Path::new("C:/Programs/Aujar/aujar.exe")),
            Some(PathBuf::from("C:/Programs/Aujar/aujar-ui.exe"))
        );
    }

    #[test]
    fn macos_gets_a_launch_agent_that_does_not_respawn() {
        let plan = plan_enable(
            Os::MacOs,
            Path::new("/Applications/Aujar.app/Contents/MacOS/aujar-ui"),
            &env(&[("HOME", "/Users/me")]),
        )
        .unwrap();
        let (path, plist) = plan.write.unwrap();

        assert_eq!(
            path,
            Path::new("/Users/me/Library/LaunchAgents/dev.aujar.Aujar.plist")
        );
        assert!(plist.contains("<string>dev.aujar.Aujar</string>"));
        assert!(plist.contains("<string>/Applications/Aujar.app/Contents/MacOS/aujar-ui</string>"));
        assert!(plist.contains("<string>--background</string>"));
        assert!(plist.contains("<key>RunAtLoad</key>\n\t<true/>"));
        // A second UI exits on purpose (already running): launchd must not restart it.
        assert!(!plist.contains("KeepAlive"));
        assert!(plan.commands.is_empty());
    }

    #[test]
    fn plist_values_are_xml_escaped() {
        let plist = launch_agent_plist(Path::new("/Apps/R&D <x>/aujar-ui"));

        assert!(
            plist.contains("/Apps/R&amp;D &lt;x&gt;/aujar-ui"),
            "{plist}"
        );
    }

    #[test]
    fn windows_uses_the_run_key_with_a_quoted_path() {
        let plan = plan_enable(
            Os::Windows,
            Path::new(r"C:\Users\me\AppData\Local\Programs\Aujar\aujar-ui.exe"),
            &env(&[]),
        )
        .unwrap();
        let command = &plan.commands[0];

        assert_eq!(command[..3], ["reg", "add", RUN_KEY]);
        assert!(command.contains(
            &r#""C:\Users\me\AppData\Local\Programs\Aujar\aujar-ui.exe" --background"#.to_owned()
        ));
        assert_eq!(command.last().unwrap(), "/f");
        assert!(plan.write.is_none());
    }

    #[test]
    fn linux_enables_both_packaged_units() {
        let plan = plan_enable(Os::Linux, Path::new("/usr/bin/aujar-ui"), &env(&[])).unwrap();

        assert_eq!(
            plan.commands[0].join(" "),
            "systemctl --user enable --now aujar.service aujar-ui.service"
        );
    }

    #[test]
    fn disabling_undoes_each_platforms_enabling() {
        let linux = plan_disable(Os::Linux, &env(&[])).unwrap();
        let mac = plan_disable(Os::MacOs, &env(&[("HOME", "/Users/me")])).unwrap();
        let windows = plan_disable(Os::Windows, &env(&[])).unwrap();

        assert_eq!(
            linux.commands[0].join(" "),
            "systemctl --user disable --now aujar.service aujar-ui.service"
        );
        assert_eq!(
            mac.remove,
            Some(PathBuf::from(
                "/Users/me/Library/LaunchAgents/dev.aujar.Aujar.plist"
            ))
        );
        assert_eq!(windows.commands[0][..2], ["reg", "delete"]);
        assert!(windows.message.starts_with("Disabled"));
    }

    #[test]
    fn a_missing_home_directory_is_reported_not_guessed() {
        assert!(plan_enable(Os::MacOs, Path::new("/x"), &env(&[])).is_err());
    }

    #[test]
    fn applying_writes_then_removes_the_file() {
        let dir = std::env::temp_dir().join(format!("aujar-autostart-{}", std::process::id()));
        let path = dir.join("LaunchAgents").join("a.plist");

        apply(
            &Plan {
                write: Some((path.clone(), "hello".into())),
                ..Plan::default()
            },
            true,
        )
        .unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "hello");

        let remove = Plan {
            remove: Some(path.clone()),
            ..Plan::default()
        };

        apply(&remove, true).unwrap();
        assert!(!path.exists());
        // Removing twice is fine.
        apply(&remove, true).unwrap();

        let _ = std::fs::remove_dir_all(dir);
    }
}

// endregion: --- Tests
