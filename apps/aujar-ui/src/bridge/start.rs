//! What the UI does for itself when it starts: start the daemon if none answers, and run the
//! automatic setup (`aujar setup --auto`), so opening Aujar is all anyone has to do.
//!
//! On Linux the systemd user units normally start `aujar daemon` and `aujar-ui` separately; the
//! UI asks systemd for the daemon when its unit is there, and starts the `aujar` beside it
//! otherwise (no systemd, a copied binary). On Windows and macOS the UI is the one program the
//! user starts (Start Menu, the Aujar app, the login item). The daemon outlives the UI, and a
//! second one exits on its own (already running).

use std::path::{Path, PathBuf};

use super::message::UiMessage;

/// The `aujar` command installed beside `ui_exe` (`aujar-ui`, `aujar-ui.exe`, or the
/// executable inside `Aujar.app/Contents/MacOS`).
pub fn sibling_cli(ui_exe: &Path) -> Option<PathBuf> {
    let dir = ui_exe.parent()?;
    let name = match ui_exe.extension() {
        Some(extension) if extension.eq_ignore_ascii_case("exe") => "aujar.exe",
        _ => "aujar",
    };

    Some(dir.join(name))
}

/// The `aujar` beside this program, if it is there.
pub fn cli() -> Option<PathBuf> {
    std::env::current_exe()
        .ok()
        .as_deref()
        .and_then(sibling_cli)
        .filter(|program| program.is_file())
}

/// Its own process group, without a console: closing a terminal that started the UI, or Ctrl+C
/// in it, must not stop the program, and Windows must not open a console window.
pub fn detach(command: &mut std::process::Command) {
    command
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;

        const DETACHED_PROCESS: u32 = 0x0000_0008;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;

        command.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
    }

    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;

        command.process_group(0);
    }
}

/// Start the daemon unless one already answers on `socket`.
pub fn start_daemon_if_missing(socket: &Path) {
    if daemon_answers(socket) {
        return;
    }

    // Linux: through systemd when the unit is installed, so it is supervised and logged there.
    #[cfg(target_os = "linux")]
    if std::process::Command::new("systemctl")
        .args(["--user", "start", "aujar.service"])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
    {
        tracing::info!("started the daemon: systemctl --user start aujar.service");

        return;
    }

    let Some(program) = cli() else {
        tracing::warn!(
            "no daemon is running and the aujar command is not beside the UI: start `aujar \
             daemon` yourself"
        );

        return;
    };

    let mut command = std::process::Command::new(&program);

    command.arg("daemon");
    detach(&mut command);

    match command.spawn() {
        Ok(mut child) => {
            tracing::info!("started the daemon: {} daemon", program.display());

            // Collect its exit status (a daemon that finds another one running exits at once),
            // so it never lingers as a zombie.
            std::thread::spawn(move || {
                let _ = child.wait();
            });
        }
        Err(error) => tracing::warn!("cannot start {}: {error}", program.display()),
    }
}

/// Run `aujar setup --auto` in the background and tell the UI what is left for the person
/// (`None`: nothing). Started by `aujar setup` itself, the UI does not run it again.
pub fn run_setup(tx: async_channel::Sender<UiMessage>) {
    if std::env::var_os("AUJAR_FROM_SETUP").is_some() {
        return;
    }

    let Some(program) = cli() else {
        return;
    };

    std::thread::spawn(move || {
        let mut command = std::process::Command::new(&program);

        command
            .args(["setup", "--auto"])
            .env("AUJAR_FROM_SETUP", "1");
        detach(&mut command);

        match command.status() {
            Ok(_) => {
                let notice = setup_notice(&aujar_config::platform::state_dir().join("setup.json"));

                let _ = tx.send_blocking(UiMessage::SetupNotice(notice));
            }
            Err(error) => tracing::warn!("cannot run {} setup: {error}", program.display()),
        }
    });
}

/// The first thing the setup report (`aujar setup`) leaves for the person.
pub fn setup_notice(report: &Path) -> Option<String> {
    let report: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(report).ok()?).ok()?;

    report["steps"]
        .as_array()?
        .iter()
        .find(|step| step["state"] == "needs_you")
        .and_then(|step| step["detail"].as_str())
        .map(str::to_owned)
}

/// Ask the UI that is already running to show its launcher (through the daemon, as the
/// launcher shortcut does).
pub fn show_running_launcher(socket: &Path) {
    let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    else {
        return;
    };

    runtime.block_on(async {
        let request = aujar_ipc::Request::Launcher(aujar_ipc::LauncherCommand::Show);

        let _ = tokio::time::timeout(
            std::time::Duration::from_secs(2),
            aujar_ipc::send(socket, request),
        )
        .await;
    });
}

/// Whether a daemon answers a ping on `socket` within a second.
fn daemon_answers(socket: &Path) -> bool {
    let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    else {
        return false;
    };

    runtime.block_on(async {
        matches!(
            tokio::time::timeout(
                std::time::Duration::from_secs(1),
                aujar_ipc::send(socket, aujar_ipc::Request::Ping),
            )
            .await,
            Ok(Ok(_))
        )
    })
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_daemon_command_is_found_beside_the_ui() {
        assert_eq!(
            sibling_cli(Path::new("/Applications/Aujar.app/Contents/MacOS/aujar-ui")),
            Some(PathBuf::from(
                "/Applications/Aujar.app/Contents/MacOS/aujar"
            ))
        );
        assert_eq!(
            sibling_cli(Path::new(
                "C:/Users/me/AppData/Local/Programs/Aujar/aujar-ui.exe"
            )),
            Some(PathBuf::from(
                "C:/Users/me/AppData/Local/Programs/Aujar/aujar.exe"
            ))
        );
        assert_eq!(
            sibling_cli(Path::new("/opt/aujar/AUJAR-UI.EXE")),
            Some(PathBuf::from("/opt/aujar/aujar.exe"))
        );
    }

    #[test]
    fn the_setup_notice_is_the_first_step_left_for_the_person() {
        let dir = std::env::temp_dir().join(format!("aujar-setup-notice-{}", std::process::id()));
        let report = dir.join("setup.json");

        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            &report,
            r#"{"version":"0.2.1","steps":[
                {"name":"Daemon","state":"fixed","detail":"started"},
                {"name":"Shortcuts","state":"needs_you","detail":"Allow Accessibility"},
                {"name":"Location","state":"needs_you","detail":"Move Aujar"}]}"#,
        )
        .unwrap();
        assert_eq!(
            setup_notice(&report).as_deref(),
            Some("Allow Accessibility")
        );

        std::fs::write(&report, r#"{"version":"0.2.1","steps":[]}"#).unwrap();
        assert_eq!(setup_notice(&report), None);
        assert_eq!(setup_notice(&dir.join("missing.json")), None);

        let _ = std::fs::remove_dir_all(dir);
    }
}

// endregion: --- Tests
