//! Starting and stopping the daemon.

use anyhow::{Context, Result};
use aujar_core::{Capability, Health, Platform};
use aujar_ipc::Event;
use aujar_platform::detect_session;
use aujar_runtime::{ModuleContext, ModuleRegistry};
use std::sync::atomic::AtomicUsize;
use std::{
    os::unix::fs::{MetadataExt, PermissionsExt},
    path::Path,
    sync::Arc,
    time::Duration,
};
use tokio::net::UnixListener;
use tokio::sync::broadcast;

use super::{
    awake,
    hotkeys::start_hotkeys,
    launcher_state::{LauncherState, current_options},
    modules::CoreModule,
    mouse_borders,
    policy::load_denied_capabilities,
    server::run_server,
    shared::Shared,
    socket::{prepare_socket, remove_socket},
};

/// Events buffered per slow subscriber before it starts missing events.
const EVENT_BUFFER: usize = 64;

/// Daemon behaviour switches.
#[derive(Debug, Clone, Copy)]
pub struct Options {
    /// Register native global shortcuts through the desktop portal.
    pub hotkeys: bool,
}

impl Default for Options {
    fn default() -> Self {
        // `AUJAR_NO_HOTKEYS=1` keeps a development daemon from registering the global shortcut,
        // so it does not fight an installed daemon for it (see docs/DEVELOPMENT.md).
        let disabled = std::env::var_os("AUJAR_NO_HOTKEYS")
            .is_some_and(|value| !value.is_empty() && value != "0");

        Self { hotkeys: !disabled }
    }
}

pub async fn run(socket_path: impl AsRef<Path>) -> Result<()> {
    run_with(socket_path, Options::default()).await
}

/// Send `tracing` output to stderr (journald when run by systemd), and optionally to a file.
/// `RUST_LOG`, `AUJAR_DEBUG`, `AUJAR_IPC_TRACE` and `AUJAR_LOG_FILE` change what is logged
/// (see the `aujar-log` crate). Harmless if a subscriber is already installed (tests).
fn init_logging() {
    aujar_log::init("aujar-daemon");
}

pub async fn run_with(socket_path: impl AsRef<Path>, options: Options) -> Result<()> {
    run_with_awake(
        socket_path,
        options,
        Arc::new(aujar_awake::AwakeModule::new()),
    )
    .await
}

/// Like [`run_with`], with the Awake module given. Tests give one that holds no real lock and
/// keeps its state in a scratch directory.
pub async fn run_with_awake(
    socket_path: impl AsRef<Path>,
    options: Options,
    awake: Arc<aujar_awake::AwakeModule>,
) -> Result<()> {
    init_logging();

    let socket_path = socket_path.as_ref();

    // Fail before touching the socket if the policy is invalid.
    let denied = load_denied_capabilities()?;

    prepare_socket(socket_path).await?;

    let listener = UnixListener::bind(socket_path).context("failed to bind Aujar IPC socket")?;

    // Only the owning user may talk to the daemon.
    std::fs::set_permissions(socket_path, std::fs::Permissions::from_mode(0o600))
        .context("failed to restrict Aujar socket permissions")?;

    // Only this user (and root) may use the daemon.
    let owner_uid = std::fs::metadata("/proc/self")
        .context("failed to determine daemon uid")?
        .uid();

    let session = detect_session();

    let health = Health {
        name: "Aujar".into(),
        version: env!("CARGO_PKG_VERSION").into(),
        session,
        platform: Platform::current(),
    };

    let mouse_borders = mouse_borders::module(&denied);
    let nexdesk = aujar_nexdesk::NexDeskModule::new();
    let adb = aujar_adb::AdbModule::new();
    let registry = initialize_runtime(mouse_borders.clone(), nexdesk.clone(), adb.clone()).await?;

    tracing::info!(
        socket = %socket_path.display(),
        modules = registry.len(),
        "Aujar daemon listening"
    );

    let shared = Arc::new(Shared {
        health,
        registry: Arc::clone(&registry),
        launcher: std::sync::Mutex::new(LauncherState::new()),
        mouse_borders,
        nexdesk,
        adb,
        awake,
        owner_uid,
        denied,
        events: broadcast::channel(EVENT_BUFFER).0,
        subscribers: AtomicUsize::new(0),
        hotkey_status: std::sync::Mutex::new(if options.hotkeys {
            "waiting for the desktop portal".to_owned()
        } else {
            "disabled by daemon option".to_owned()
        }),
    });

    awake::start(
        &shared.awake,
        !shared.denied.contains(&Capability::InhibitSleep),
    )
    .await;

    if options.hotkeys {
        start_hotkeys(Arc::clone(&shared));
    }

    // NEPSE price alerts: a thread that checks saved alerts and shows notifications.
    aujar_launcher::spawn_nepse_alert_watcher(|| current_options().nepse);

    run_server(listener, Arc::clone(&shared)).await?;

    // Tell subscribers we are going away, and give their tasks a moment to write it.
    let _ = shared.events.send(Event::Shutdown);
    tokio::time::sleep(Duration::from_millis(100)).await;

    // Let go of the "do not sleep" lock; the mode itself is kept for the next start.
    shared.awake.stop().await;

    registry
        .stop_all()
        .await
        .context("failed to stop Aujar modules")?;

    remove_socket(socket_path).await?;

    tracing::info!("Aujar daemon stopped");

    Ok(())
}

async fn initialize_runtime(
    mouse_borders: aujar_mouse_borders::service::MouseBordersModule,
    nexdesk: aujar_nexdesk::NexDeskModule,
    adb: aujar_adb::AdbModule,
) -> Result<Arc<ModuleRegistry>> {
    let mut registry = ModuleRegistry::new();

    registry
        .register(CoreModule)
        .context("failed to register Aujar core module")?;
    registry
        .register(mouse_borders)
        .context("failed to register the Mouse Borders module")?;
    registry
        .register(nexdesk)
        .context("failed to register the NexDesk module")?;
    registry
        .register(adb)
        .context("failed to register the Android (adb) module")?;
    registry
        .register(aujar_text_extractor::TextExtractorModule)
        .context("failed to register the Text Extractor module")?;

    let context = ModuleContext::new(env!("CARGO_PKG_VERSION"));

    registry
        .start_all(context)
        .await
        .context("failed to start Aujar modules")?;

    Ok(Arc::new(registry))
}
