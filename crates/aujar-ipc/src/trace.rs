//! Debug trace lines for IPC (`AUJAR_IPC_TRACE=1` or `RUST_LOG=aujar::ipc=debug`). They
//! name the kind of each message only, never its contents.

use crate::contract::Response;
use anyhow::Result;
use std::path::Path;

/// Whether IPC trace lines are wanted (`AUJAR_IPC_TRACE=1` or `RUST_LOG=aujar::ipc=debug`).
/// Check this before doing any work that only the trace needs.
pub fn trace_enabled() -> bool {
    tracing::enabled!(target: "aujar::ipc", tracing::Level::DEBUG)
}

/// Trace one request the daemon has answered. Call only when [`trace_enabled`].
pub fn trace_handled(kind: &str, started: std::time::Instant, response: &Response) {
    let elapsed_ms = started.elapsed().as_millis() as u64;

    match response {
        Response::Error(message) => tracing::debug!(
            target: "aujar::ipc",
            request = %kind,
            elapsed_ms,
            error = %message,
            "handled, answered with an error"
        ),
        other => tracing::debug!(
            target: "aujar::ipc",
            request = %kind,
            response = %other.kind(),
            elapsed_ms,
            "handled"
        ),
    }
}

pub(crate) fn trace_sent(
    socket: &Path,
    kind: &str,
    started: std::time::Instant,
    result: &Result<Response>,
) {
    let elapsed_ms = started.elapsed().as_millis() as u64;
    let socket = socket.display();

    match result {
        Ok(Response::Error(message)) => tracing::debug!(
            target: "aujar::ipc",
            %socket,
            request = %kind,
            elapsed_ms,
            error = %message,
            "sent, the daemon answered with an error"
        ),
        Ok(response) => tracing::debug!(
            target: "aujar::ipc",
            %socket,
            request = %kind,
            response = %response.kind(),
            elapsed_ms,
            "sent"
        ),
        Err(error) => tracing::debug!(
            target: "aujar::ipc",
            %socket,
            request = %kind,
            elapsed_ms,
            error = %format!("{error:#}"),
            "request failed"
        ),
    }
}
