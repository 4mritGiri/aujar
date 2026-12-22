//! Starting the daemon on Windows and macOS, where no service manager does it.
//!
//! On Linux the systemd user units start `aujar daemon` and `aujar-ui` separately. On Windows
//! and macOS the UI is the one program the user starts (Start Menu, the Aujar app, the login
//! item), so it starts the `aujar` installed next to it when no daemon answers. The daemon
//! outlives the UI, as it does on Linux, and a second one exits on its own (already running).

use std::path::{Path, PathBuf};

/// The `aujar` command installed beside `ui_exe` (`aujar-ui`, `aujar-ui.exe`, or the
/// executable inside `Aujar.app/Contents/MacOS`).
#[cfg_attr(target_os = "linux", allow(dead_code))]
pub fn sibling_cli(ui_exe: &Path) -> Option<PathBuf> {
    let dir = ui_exe.parent()?;
    let name = match ui_exe.extension() {
        Some(extension) if extension.eq_ignore_ascii_case("exe") => "aujar.exe",
        _ => "aujar",
    };

    Some(dir.join(name))
}

/// Start the daemon unless one already answers on `socket`.
#[cfg(not(target_os = "linux"))]
pub fn start_daemon_if_missing(socket: &Path) {
    if daemon_answers(socket) {
        return;
    }

    let program = match std::env::current_exe()
        .ok()
        .as_deref()
        .and_then(sibling_cli)
    {
        Some(program) if program.is_file() => program,
        other => {
            tracing::warn!(
                "no daemon is running and the aujar command is not beside the UI ({}): \
                 start `aujar daemon` yourself",
                other
                    .map(|path| path.display().to_string())
                    .unwrap_or_default()
            );

            return;
        }
    };

    let mut command = std::process::Command::new(&program);

    command
        .arg("daemon")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());

    // Its own process group, without a console: closing a terminal that started the UI, or
    // Ctrl+C in it, must not stop the daemon, and Windows must not open a console window.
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

    match command.spawn() {
        Ok(mut child) => {
            tracing::info!("started the daemon: {} daemon", program.display());

            // Collect its exit status (a daemon that finds another one running exits at once),
            // so it never lingers as a zombie on macOS.
            std::thread::spawn(move || {
                let _ = child.wait();
            });
        }
        Err(error) => tracing::warn!("cannot start {}: {error}", program.display()),
    }
}

/// Ask the UI that is already running to show its launcher (through the daemon, as the
/// launcher shortcut does).
#[cfg(not(target_os = "linux"))]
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
#[cfg(not(target_os = "linux"))]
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
}

// endregion: --- Tests
