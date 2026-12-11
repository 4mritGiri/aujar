//! `aujar-mwb run`: the agent itself, its log, and stopping cleanly.

use crate::policy::denied_capabilities;
use anyhow::{Result, bail};
use aujar_mouse_borders::{
    api::MouseBordersRequest,
    control::{self, Endpoint},
    service::{Profile, Supervisor},
};
use std::sync::Arc;
use tokio::sync::watch;

fn init_logging(background: bool) {
    if background {
        // No console: keep a log next to the other state files (replaced at each start).
        let path = aujar_config::platform::state_dir().join("aujar-mwb.log");

        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }

        if let Ok(file) = std::fs::File::create(path) {
            let filter = tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info".into());

            let _ = tracing_subscriber::fmt()
                .with_env_filter(filter)
                .with_ansi(false)
                .with_writer(Arc::new(file))
                .try_init();

            return;
        }
    }

    aujar_log::init("aujar-mwb");
}

#[cfg(windows)]
#[allow(unsafe_code)]
fn detach_console() {
    // SAFETY: a plain Win32 call; failure (no console) is fine.
    unsafe {
        windows_sys::Win32::System::Console::FreeConsole();
    }
}

async fn wait_for_shutdown() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};

        if let Ok(mut terminate) = signal(SignalKind::terminate()) {
            tokio::select! {
                _ = tokio::signal::ctrl_c() => {}
                _ = terminate.recv() => {}
            }

            return;
        }
    }

    let _ = tokio::signal::ctrl_c().await;
}

pub async fn run_agent(background: bool) -> Result<()> {
    #[cfg(windows)]
    {
        aujar_mouse_borders::backend::windows::init_process();

        if background {
            detach_console();
        }
    }

    init_logging(background);

    let endpoint = Endpoint::user_default();

    // One agent per user: a running one answers on the control channel.
    if control::request(&endpoint, &MouseBordersRequest::Status)
        .await
        .is_ok()
    {
        bail!(
            "the Mouse Borders agent is already running ({})",
            endpoint.describe()
        );
    }

    let supervisor = Supervisor::spawn(Profile::user(denied_capabilities()?));
    let (stop, shutdown) = watch::channel(false);

    let server = tokio::spawn({
        let endpoint = endpoint.clone();
        let handler = Arc::new(supervisor.handle());

        async move { control::serve(&endpoint, handler, shutdown).await }
    });

    tracing::info!(control = %endpoint.describe(), "Mouse Borders agent running; try `aujar-mwb status`");

    wait_for_shutdown().await;

    let _ = stop.send(true);

    if let Ok(Err(error)) = server.await {
        tracing::warn!(%error, "the control channel stopped with an error");
    }

    supervisor.shutdown().await;

    Ok(())
}
