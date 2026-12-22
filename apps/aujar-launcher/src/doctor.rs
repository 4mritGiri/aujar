//! `aujar doctor` and `aujar platform`: what is installed, running and supported.

use crate::socket::resolve_socket;
use aujar_ipc::{Request, Response, send};

#[cfg(target_os = "linux")]
use crate::socket::DEFAULT_SOCKET_NAME;
#[cfg(target_os = "linux")]
use std::path::PathBuf;

pub async fn doctor(dev: bool) -> anyhow::Result<()> {
    let result = doctor_report().await;

    if dev {
        print_dev_info();
    }

    result
}

/// The extra section of `aujar doctor --dev`: where this program looks for things and which
/// settings change its behaviour. Everything here is local; nothing is sent anywhere.
fn print_dev_info() {
    println!();
    println!("--- development ---");

    if let Ok(exe) = std::env::current_exe() {
        let profile = if cfg!(debug_assertions) {
            "debug"
        } else {
            "release"
        };

        println!("binary:     {} ({profile} build)", exe.display());
    }

    println!("version:    {}", env!("CARGO_PKG_VERSION"));

    let socket = resolve_socket();
    let source = if std::env::var_os("AUJAR_SOCKET").is_some() {
        "AUJAR_SOCKET"
    } else if std::env::var_os("XDG_RUNTIME_DIR").is_some() {
        "XDG_RUNTIME_DIR"
    } else {
        "the built-in fallback"
    };

    println!(
        "socket:     {} (from {source}; exists: {})",
        socket.display(),
        socket.exists()
    );

    println!(
        "settings:   {}",
        aujar_config::platform::config_dir().display()
    );
    println!(
        "state:      {}",
        aujar_config::platform::state_dir().display()
    );

    match aujar_log::desktop_log_file_path("aujar-daemon") {
        Some(path) => println!(
            "log files:  {} (the UI writes aujar-ui.log next to it)",
            path.display()
        ),
        None => println!("log files:  none (set AUJAR_LOG_FILE=1 to also log to a file)"),
    }

    for name in [
        "AUJAR_SOCKET",
        "AUJAR_NO_HOTKEYS",
        "AUJAR_DEBUG",
        "AUJAR_IPC_TRACE",
        "AUJAR_LOG_FILE",
        "RUST_LOG",
        "XDG_CONFIG_HOME",
        "XDG_STATE_HOME",
    ] {
        if let Some(value) = std::env::var_os(name) {
            println!("env:        {name}={}", value.to_string_lossy());
        }
    }

    #[cfg(target_os = "linux")]
    {
        for unit in ["aujar.service", "aujar-ui.service"] {
            let state = std::process::Command::new("systemctl")
                .args(["--user", "is-active", unit])
                .output()
                .map(|output| String::from_utf8_lossy(&output.stdout).trim().to_owned())
                .unwrap_or_else(|_| "unknown (systemctl not found)".to_owned());

            println!("service:    {unit}: {state}");
        }

        if let Some(runtime) = std::env::var_os("XDG_RUNTIME_DIR") {
            let installed = PathBuf::from(runtime).join(DEFAULT_SOCKET_NAME);

            if installed != socket && installed.exists() {
                println!(
                    "note:       a daemon also listens on {}; this command talks to the socket above",
                    installed.display()
                );
            }
        }
    }
}

async fn doctor_report() -> anyhow::Result<()> {
    let socket = resolve_socket();

    println!("socket:     {}", socket.display());
    // Local: Text Extractor's Tesseract does not depend on the daemon running.
    println!("ocr:        {}", ocr_report().await);
    println!("snip:       {}", snip_report());

    let health = match send(&socket, Request::Health).await {
        Ok(Response::Health(health)) => health,
        Ok(other) => anyhow::bail!("unexpected response: {other:?}"),
        Err(error) => {
            println!("daemon:     NOT REACHABLE ({error:#})");
            println!("\nThe daemon is not running: {}.", aujar_ipc::START_DAEMON);

            return Ok(());
        }
    };

    println!("daemon:     running, v{}", health.version);
    println!("session:    {:?}", health.session);
    println!("protocol:   {}", protocol_report(&socket).await);

    let Ok(Response::Status(status)) = send(&socket, Request::Status).await else {
        println!("status:     the daemon is older than this client; restart it");

        return Ok(());
    };

    println!("UI clients: {}", status.subscribers);
    println!("hotkey:     {}", status.hotkeys);
    println!();

    if status.subscribers == 0 {
        println!(
            "! No UI is subscribed. A shortcut can only show a UI that is running: start `aujar-ui`."
        );
    }

    if status.hotkeys.contains("app id") {
        println!(
            "! The desktop could not identify Aujar (\"app id required\"). See docs/TROUBLESHOOTING.md."
        );
    }

    if !status.hotkeys.starts_with("bound") {
        let exe = std::env::current_exe()
            .map(|path| path.display().to_string())
            .unwrap_or_else(|_| "aujar".to_owned());

        println!("! The native (portal) shortcut is not active. On GNOME, run:");
        println!("    aujar shortcut install");
        println!("  On other desktops, bind this command in the keyboard settings:");
        println!("    {exe} launcher toggle");
    }

    Ok(())
}

/// Whether the desktop lets Aujar take the snip overlay's screenshot without asking.
fn snip_report() -> String {
    match aujar_text_extractor::permission::status() {
        Ok(Some(true)) => "screenshots allowed without asking".to_owned(),
        Ok(Some(false)) if cfg!(target_os = "macos") => "Screen Recording not allowed yet: \
             switch on Aujar under System Settings > Privacy & Security > Screen Recording \
             (macOS asks the first time you snip)"
            .to_owned(),
        Ok(Some(false)) => "screenshots refused; run `aujar snip allow` to allow them".to_owned(),
        Ok(None) => "screenshots not allowed yet (GNOME); run `aujar snip allow` once".to_owned(),
        Err(error) => format!("could not read the permission ({error:#}); fine outside GNOME"),
    }
}

/// One line on Text Extractor's Tesseract: version and languages, or how to install it.
async fn ocr_report() -> String {
    let tesseract = match tokio::task::spawn_blocking(aujar_text_extractor::ocr::status).await {
        Ok(Ok(status)) => format!("{} ({})", status.version, status.languages.join(", ")),
        Ok(Err(error)) => format!("{error:#}"),
        Err(error) => format!("could not check Tesseract: {error}"),
    };

    // What the `auto` setting reads here (English and Nepali, or English alone).
    let auto = tokio::task::spawn_blocking(|| {
        aujar_text_extractor::languages::effective(&[], aujar_text_extractor::Engine::Auto)
    })
    .await
    .map(|languages| languages.join("+"))
    .unwrap_or_default();

    // Windows and macOS read most languages without Tesseract.
    match aujar_text_extractor::native::native_name() {
        Some(native) => format!("{native} built in; Tesseract: {tesseract}; auto reads {auto}"),
        None => format!("{tesseract}; auto reads {auto}"),
    }
}

/// One line on IPC protocol compatibility between this program and the daemon.
async fn protocol_report(socket: &std::path::Path) -> String {
    use aujar_ipc::{PROTOCOL_VERSION, VersionResponse};

    match send(socket, Request::Version).await {
        Ok(Response::Version(daemon)) => describe_protocol(&daemon, PROTOCOL_VERSION),
        // Older daemons do not know `Version` and only speak v1.
        Ok(Response::Error(_)) => describe_protocol(
            &VersionResponse {
                protocol: 1,
                min_protocol: 1,
                daemon: "older release".to_owned(),
            },
            PROTOCOL_VERSION,
        ),
        Ok(other) => format!("unexpected answer {other:?}"),
        Err(error) => format!("{error:#}"),
    }
}

fn describe_protocol(daemon: &aujar_ipc::VersionResponse, ours: u16) -> String {
    let range = if daemon.min_protocol == daemon.protocol {
        format!("v{}", daemon.protocol)
    } else {
        format!("v{} to v{}", daemon.min_protocol, daemon.protocol)
    };

    if daemon.accepts(ours) {
        format!("v{ours} (daemon speaks {range}), compatible")
    } else {
        format!(
            "MISMATCH: this program speaks v{ours}, the daemon {range}. Install the same Aujar \
             release for both, then restart the daemon: {}",
            aujar_ipc::RESTART_DAEMON
        )
    }
}

pub fn print_platform_report() {
    let platform = aujar_platform::current_platform();
    let session = aujar_platform::detect_session();

    println!("Platform: {} ({session:?})", platform.as_str());
    println!("Feature                         Support");

    for support in aujar_platform::feature_support(platform) {
        println!(
            "{:<31} {}",
            support.feature.as_str(),
            support.level.as_str()
        );
    }
}
