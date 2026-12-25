//! `aujar setup`: check everything Aujar needs on this computer, fix what it can, and say what
//! is left for the person.
//!
//! Nobody has to run it. The installers run `aujar setup --auto` (Linux packages for the people
//! logged in, then at every login through `/etc/xdg/autostart`), and the Aujar app runs it when
//! it starts on every platform. The launcher shows what still needs the person, if anything.
//! `aujar setup` by hand prints the same checks as a table.
//!
//! `--auto` makes the one-time changes (the GNOME extension, GNOME shortcuts, the screenshot
//! permission) once per Aujar version, so removing one of them afterwards is respected. The
//! cheap checks and "start at login" (unless `aujar autostart disable` was used) run every time.
//!
//! The report is saved as `setup.json` in the state folder, where the UI reads it.

use std::{path::PathBuf, process::Command, time::Duration};

use anyhow::Result;
use aujar_config::platform::{self, Os};
use aujar_ipc::{Request, Response, send};
use serde::{Deserialize, Serialize};

use crate::socket::resolve_socket;

/// How one check ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    /// Already fine.
    Ok,
    /// Was not fine; setup fixed it.
    Fixed,
    /// Only the person can do this (a system permission, moving the app).
    NeedsYou,
    /// Does not apply here, optional, or turned off on purpose.
    Skipped,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Step {
    pub name: String,
    pub state: State,
    pub detail: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Report {
    /// The Aujar version that made the one-time changes.
    pub version: String,
    pub steps: Vec<Step>,
}

impl Report {
    fn push(&mut self, name: &str, state: State, detail: impl Into<String>) {
        self.steps.push(Step {
            name: name.to_owned(),
            state,
            detail: detail.into(),
        });
    }

    /// What the launcher shows: the first thing only the person can do.
    pub fn notice(&self) -> Option<&str> {
        self.steps
            .iter()
            .find(|step| step.state == State::NeedsYou)
            .map(|step| step.detail.as_str())
    }
}

fn report_path() -> PathBuf {
    platform::state_dir().join("setup.json")
}

fn load_report() -> Option<Report> {
    serde_json::from_str(&std::fs::read_to_string(report_path()).ok()?).ok()
}

fn save_report(report: &Report) {
    let path = report_path();

    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }

    if let Ok(text) = serde_json::to_string_pretty(report) {
        let _ = std::fs::write(path, text);
    }
}

/// `aujar setup [--auto]`.
pub async fn run(auto: bool) -> Result<()> {
    let previous = load_report();
    let first_time = previous
        .as_ref()
        .is_none_or(|report| report.version != env!("CARGO_PKG_VERSION"));
    // By hand: everything, every time. Automatically: one-time changes once per version.
    let one_time = !auto || first_time;
    let mut report = Report {
        version: env!("CARGO_PKG_VERSION").to_owned(),
        steps: Vec::new(),
    };

    let os = Os::current();
    let mut start_at_login = true;

    if os == Os::MacOs {
        start_at_login = check_app_location(&mut report);
    }

    if start_at_login {
        check_autostart(&mut report, os);
    }

    let running = check_running(&mut report, os, auto).await;

    if os == Os::Linux && is_gnome() {
        if one_time {
            gnome_extension(&mut report);
            gnome_screenshots(&mut report);
            gnome_shortcuts(&mut report);
        } else if let Some(previous) = &previous {
            // Keep what the one-time steps found, so the report stays complete.
            report.steps.extend(
                previous
                    .steps
                    .iter()
                    .filter(|step| step.name.starts_with("GNOME"))
                    .cloned(),
            );
        }
    }

    // Nothing where browsers were never set up.
    if one_time && let Err(error) = crate::browser::refresh() {
        report.push("Browsers", State::NeedsYou, format!("{error:#}"));
    }

    if running {
        check_shortcuts(&mut report, os).await;
    }

    if os == Os::MacOs {
        check_screen_recording(&mut report);
    }

    check_ocr(&mut report, os);

    save_report(&report);
    print_report(&report);

    Ok(())
}

fn print_report(report: &Report) {
    for step in &report.steps {
        let mark = match step.state {
            State::Ok => "ok   ",
            State::Fixed => "fixed",
            State::NeedsYou => "TODO ",
            State::Skipped => "-    ",
        };

        println!("{mark}  {:<22} {}", step.name, step.detail);
    }

    match report.notice() {
        Some(notice) => println!("\nStill to do: {notice}"),
        None => println!("\nAujar is set up."),
    }
}

// region:    --- Checks

/// macOS: an app run from the disk image, Downloads (App Translocation) or a mounted volume
/// moves or disappears, so it must not be registered at login from there.
fn check_app_location(report: &mut Report) -> bool {
    let exe = std::env::current_exe().unwrap_or_default();
    let path = exe.to_string_lossy();

    if path.contains("/AppTranslocation/") || path.starts_with("/Volumes/") {
        report.push(
            "Location",
            State::NeedsYou,
            "Move Aujar to your Applications folder and open it from there",
        );

        return false;
    }

    report.push("Location", State::Ok, path.into_owned());

    true
}

fn check_autostart(report: &mut Report, os: Os) {
    const NAME: &str = "Start at login";

    if crate::autostart::opted_out() {
        report.push(
            NAME,
            State::Skipped,
            "turned off (`aujar autostart enable`)",
        );

        return;
    }

    if os == Os::Linux && !linux_systemd_units() {
        // No systemd user manager, or units not installed (some distros, a copied binary): the
        // XDG autostart entry starts Aujar at login on every desktop.
        report.push_result(NAME, linux_xdg_autostart());

        return;
    }

    if crate::autostart::is_registered() {
        report.push(NAME, State::Ok, "on");

        return;
    }

    match crate::autostart::register() {
        Ok(message) => report.push(NAME, State::Fixed, message),
        Err(error) => report.push(NAME, State::Skipped, format!("{error:#}")),
    }
}

impl Report {
    fn push_result(&mut self, name: &str, result: Result<(State, String)>) {
        match result {
            Ok((state, detail)) => self.push(name, state, detail),
            Err(error) => self.push(name, State::Skipped, format!("{error:#}")),
        }
    }
}

/// Whether a systemd user manager runs and knows Aujar's units.
fn linux_systemd_units() -> bool {
    let quiet = |args: &[&str]| {
        Command::new("systemctl")
            .arg("--user")
            .args(args)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|status| status.success())
    };

    quiet(&["show-environment"]) && quiet(&["cat", "aujar.service", "aujar-ui.service"])
}

/// `~/.config/autostart/aujar.desktop`, which runs `aujar setup --auto` at login.
fn linux_xdg_autostart() -> Result<(State, String)> {
    let path = platform::config_dir()
        .parent()
        .map(|config| config.join("autostart").join("aujar.desktop"))
        .ok_or_else(|| anyhow::anyhow!("no configuration folder"))?;
    let exe = std::env::current_exe()?;
    let contents = format!(
        "[Desktop Entry]\nType=Application\nName=Aujar\nComment=Start Aujar\n\
         Exec=\"{}\" setup --auto\nIcon=aujar\nNoDisplay=true\nX-GNOME-Autostart-enabled=true\n",
        exe.display()
    );

    if std::fs::read_to_string(&path).is_ok_and(|current| current == contents) {
        return Ok((State::Ok, path.display().to_string()));
    }

    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }

    std::fs::write(&path, contents)?;

    Ok((State::Fixed, path.display().to_string()))
}

/// Start the daemon and the UI if they are not running, and wait for the daemon to answer.
async fn check_running(report: &mut Report, os: Os, auto: bool) -> bool {
    const NAME: &str = "Daemon";
    let socket = resolve_socket();

    if ping(&socket).await {
        report.push(NAME, State::Ok, "running");

        return true;
    }

    // At login, an account that turned autostart off starts nothing.
    if auto && crate::autostart::opted_out() {
        report.push(NAME, State::Skipped, "not started (autostart is off)");

        return false;
    }

    start_daemon_and_ui(os);

    for _ in 0..20 {
        tokio::time::sleep(Duration::from_millis(250)).await;

        if ping(&socket).await {
            report.push(NAME, State::Fixed, "started");

            return true;
        }
    }

    let logs = platform::state_dir().join("logs");

    report.push(
        NAME,
        State::NeedsYou,
        format!(
            "The Aujar daemon does not start; its log is in {}",
            logs.display()
        ),
    );

    false
}

async fn ping(socket: &std::path::Path) -> bool {
    matches!(
        tokio::time::timeout(Duration::from_secs(1), send(socket, Request::Ping)).await,
        Ok(Ok(_))
    )
}

fn start_daemon_and_ui(os: Os) {
    if os == Os::Linux && linux_systemd_units() {
        let _ = Command::new("systemctl")
            .args(["--user", "start", "aujar.service", "aujar-ui.service"])
            .status();

        return;
    }

    let Ok(exe) = std::env::current_exe() else {
        return;
    };

    spawn_detached(Command::new(&exe).arg("daemon"));

    if let Some(ui) = crate::autostart::ui_beside(&exe).filter(|ui| ui.is_file()) {
        let mut command = Command::new(ui);

        // The UI runs `aujar setup --auto` itself when it starts; not again from here.
        command.arg("--background").env("AUJAR_FROM_SETUP", "1");
        spawn_detached(&mut command);
    }
}

/// Start a program that outlives this one: its own process group, no console window, its
/// exit collected so it never lingers as a zombie.
fn spawn_detached(command: &mut Command) {
    command
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());

    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;

        command.process_group(0);
    }

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;

        const DETACHED_PROCESS: u32 = 0x0000_0008;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;

        command.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
    }

    if let Ok(mut child) = command.spawn() {
        std::thread::spawn(move || {
            let _ = child.wait();
        });
    }
}

/// Whether the global shortcuts are bound, from the daemon.
async fn check_shortcuts(report: &mut Report, os: Os) {
    const NAME: &str = "Shortcuts";
    let socket = resolve_socket();

    // The daemon binds them right after it starts (macOS waits for Accessibility).
    let mut hotkeys = String::new();

    for _ in 0..8 {
        if let Ok(Ok(Response::Status(status))) =
            tokio::time::timeout(Duration::from_secs(1), send(&socket, Request::Status)).await
        {
            hotkeys = status.hotkeys;

            if hotkeys.starts_with("bound") || hotkeys.contains("unavailable") {
                break;
            }
        }

        tokio::time::sleep(Duration::from_millis(250)).await;
    }

    if hotkeys.starts_with("bound") {
        report.push(NAME, State::Ok, hotkeys);
    } else if hotkeys.starts_with("disabled") {
        // AUJAR_NO_HOTKEYS or the administrator's policy: on purpose.
        report.push(NAME, State::Skipped, hotkeys);
    } else if os == Os::MacOs && hotkeys.contains("Accessibility") {
        report.push(
            NAME,
            State::NeedsYou,
            "Allow Aujar under System Settings > Privacy & Security > Accessibility for its \
             shortcuts (Option+Space)",
        );
    } else if os == Os::Linux && is_gnome() && gnome_launcher_shortcut() {
        // GNOME without the shortcut portal: Aujar's GNOME custom shortcut does the job.
        report.push(NAME, State::Ok, "GNOME custom shortcuts");
    } else if os == Os::Linux {
        let exe = std::env::current_exe()
            .map(|path| path.display().to_string())
            .unwrap_or_else(|_| "aujar".to_owned());

        report.push(
            NAME,
            State::NeedsYou,
            format!(
                "This desktop gave Aujar no global shortcut: bind `{exe} launcher toggle` to \
                 Ctrl+Alt+Space in its keyboard settings"
            ),
        );
    } else {
        report.push(NAME, State::Skipped, hotkeys);
    }
}

/// GNOME without the GlobalShortcuts portal: install the launcher's custom shortcut too.
fn gnome_launcher_shortcut() -> bool {
    if crate::shortcut::has_entry(crate::shortcut::ENTRY_PATH).unwrap_or(false) {
        return true;
    }

    crate::shortcut::install(crate::shortcut::DEFAULT_KEYS).is_ok()
}

fn check_screen_recording(report: &mut Report) {
    match aujar_text_extractor::permission::status() {
        Ok(Some(true)) => report.push("Screen Recording", State::Ok, "allowed"),
        _ => report.push(
            "Screen Recording",
            State::Skipped,
            "macOS asks the first time you use Snip or the colour picker",
        ),
    }
}

fn check_ocr(report: &mut Report, os: Os) {
    let status = aujar_text_extractor::ocr::status();
    let nepali = status
        .as_ref()
        .is_ok_and(|status| status.languages.iter().any(|code| code == "nep"));

    match (os, &status, nepali) {
        (_, Ok(status), true) => report.push(
            "Text recognition",
            State::Ok,
            format!("English and Nepali ({})", status.version),
        ),
        (Os::Linux, Ok(_), false) => report.push(
            "Text recognition",
            State::Skipped,
            "English only; for Nepali install tesseract-ocr-nep (Fedora: tesseract-langpack-nep, \
             Arch: tesseract-data-nep)",
        ),
        (Os::Linux, Err(_), _) => report.push(
            "Text recognition",
            State::Skipped,
            "optional: install tesseract-ocr and tesseract-ocr-nep to copy English and Nepali \
             text from the screen",
        ),
        (Os::MacOs, _, false) => report.push(
            "Text recognition",
            State::Ok,
            "English built in; for Nepali: brew install tesseract tesseract-lang",
        ),
        // Windows (Nepali needs Tesseract's data, so without it this is English only).
        _ => report.push(
            "Text recognition",
            State::Ok,
            "English built in; for Nepali install Tesseract (UB Mannheim) with Nepali ticked",
        ),
    }
}

// endregion: --- Checks

// region:    --- GNOME

fn is_gnome() -> bool {
    std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|desktop| {
        desktop
            .split(':')
            .any(|name| name.eq_ignore_ascii_case("GNOME"))
    })
}

fn gnome_extension(report: &mut Report) {
    const NAME: &str = "GNOME extension";

    match crate::gnome_extension::ensure() {
        Ok(crate::gnome_extension::Ensured::Current) => report.push(NAME, State::Ok, "enabled"),
        Ok(crate::gnome_extension::Ensured::Written) => report.push(
            NAME,
            State::Fixed,
            "installed; GNOME loads it at your next login",
        ),
        Err(error) => report.push(NAME, State::Skipped, format!("{error:#}")),
    }
}

/// The snip overlay's screenshot needs GNOME's permission, which its dialog cannot ask the
/// background daemon for. Installing Aujar is the yes; a "no" given before is kept.
fn gnome_screenshots(report: &mut Report) {
    const NAME: &str = "GNOME screenshots";

    match aujar_text_extractor::permission::status() {
        Ok(Some(true)) => report.push(NAME, State::Ok, "allowed"),
        Ok(Some(false)) => report.push(
            NAME,
            State::Skipped,
            "refused earlier; `aujar snip allow` allows them",
        ),
        Ok(None) => match aujar_text_extractor::permission::set(true) {
            Ok(()) => report.push(
                NAME,
                State::Fixed,
                "allowed (`aujar snip allow --revoke` undoes it)",
            ),
            Err(error) => report.push(NAME, State::Skipped, format!("{error:#}")),
        },
        Err(error) => report.push(NAME, State::Skipped, format!("{error:#}")),
    }
}

/// GNOME custom shortcuts for the clipboard history, the colour picker and a new note (the daemon
/// binds the launcher, Snip and Text Extractor through the portal). A shortcut already there, or
/// removed after a previous setup, is left alone.
fn gnome_shortcuts(report: &mut Report) {
    let settings = aujar_config::Settings::load_or_default();
    let wanted = [
        (
            "GNOME clipboard key",
            crate::shortcut::CLIPBOARD_ENTRY_PATH,
            settings.plugins.clipboard,
            settings.clipboard.shortcut.clone(),
            crate::shortcut::install_clipboard as fn(&str) -> Result<()>,
        ),
        (
            "GNOME colour picker key",
            crate::shortcut::COLOR_ENTRY_PATH,
            settings.color_picker.enabled,
            settings.color_picker.shortcut.clone(),
            crate::shortcut::install_color_picker,
        ),
        (
            "GNOME new note key",
            crate::shortcut::NOTE_ENTRY_PATH,
            settings.plugins.notes,
            settings.notes.shortcut.clone(),
            crate::shortcut::install_new_note,
        ),
    ];

    for (name, path, enabled, keys, install) in wanted {
        if !enabled {
            report.push(name, State::Skipped, "turned off in Settings");
            continue;
        }

        match crate::shortcut::has_entry(path) {
            Ok(true) => report.push(name, State::Ok, keys),
            Ok(false) => match install(&keys) {
                Ok(()) => report.push(name, State::Fixed, keys),
                Err(error) => report.push(name, State::Skipped, format!("{error:#}")),
            },
            Err(error) => report.push(name, State::Skipped, format!("{error:#}")),
        }
    }
}

// endregion: --- GNOME

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    fn step(name: &str, state: State, detail: &str) -> Step {
        Step {
            name: name.to_owned(),
            state,
            detail: detail.to_owned(),
        }
    }

    #[test]
    fn the_notice_is_the_first_thing_left_for_the_person() {
        let report = Report {
            version: "0.2.1".into(),
            steps: vec![
                step("Daemon", State::Fixed, "started"),
                step("Shortcuts", State::NeedsYou, "Allow Accessibility"),
                step("Location", State::NeedsYou, "Move Aujar"),
            ],
        };

        assert_eq!(report.notice(), Some("Allow Accessibility"));
        assert_eq!(Report::default().notice(), None);
    }

    #[test]
    fn the_report_is_saved_as_json_the_ui_can_read() {
        let report = Report {
            version: "0.2.1".into(),
            steps: vec![step("Shortcuts", State::NeedsYou, "Allow Accessibility")],
        };
        let json = serde_json::to_value(&report).unwrap();

        // The UI reads exactly these fields.
        assert_eq!(json["steps"][0]["state"], "needs_you");
        assert_eq!(json["steps"][0]["detail"], "Allow Accessibility");
        assert_eq!(serde_json::from_value::<Report>(json).unwrap(), report);
    }
}

// endregion: --- Tests
