//! The client side: connect to the daemon, send a request, or subscribe to its events.

use crate::contract::{Event, Request, Response};
use crate::trace::{trace_enabled, trace_sent};
use crate::wire::{decode_line, encode_line};
use anyhow::{Context, Result};
use std::path::Path;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

#[cfg(unix)]
use tokio::net::UnixStream;
#[cfg(windows)]
use tokio::net::windows::named_pipe::{ClientOptions, NamedPipeClient};

/// The local byte stream used by Aujar IPC. Linux and macOS use a user-owned Unix socket;
/// Windows uses a named pipe. Both carry the same versioned JSON-line protocol.
#[cfg(unix)]
type LocalStream = UnixStream;
#[cfg(windows)]
type LocalStream = NamedPipeClient;

/// How to start the daemon, to finish a sentence: systemd on Linux; on Windows and macOS the
/// launcher (the Aujar app) starts it.
pub const START_DAEMON: &str = if cfg!(target_os = "linux") {
    "start it with `systemctl --user start aujar`"
} else {
    "open Aujar, which starts it, or run `aujar daemon`"
};

/// How to restart the daemon (after an upgrade), to finish a sentence.
pub const RESTART_DAEMON: &str = if cfg!(target_os = "linux") {
    "`systemctl --user restart aujar`"
} else {
    "quit `aujar` (Activity Monitor or Task Manager), then open Aujar"
};

/// How to start the launcher UI, to finish a sentence.
pub const START_UI: &str = if cfg!(target_os = "linux") {
    "start it with `systemctl --user start aujar-ui`"
} else {
    "open Aujar"
};

#[cfg(unix)]
async fn connect(socket: impl AsRef<Path>) -> Result<LocalStream> {
    UnixStream::connect(socket)
        .await
        .with_context(|| format!("failed to connect to the Aujar daemon ({START_DAEMON})"))
}

#[cfg(windows)]
async fn connect(socket: impl AsRef<Path>) -> Result<LocalStream> {
    ClientOptions::new()
        .open(socket.as_ref())
        .with_context(|| format!("failed to connect to the Aujar daemon ({START_DAEMON})"))
}

async fn open(socket: impl AsRef<Path>, request: Request) -> Result<LocalStream> {
    let mut stream = connect(socket).await?;

    stream.write_all(&encode_line(request)?).await?;

    Ok(stream)
}

async fn read_reply(reader: &mut BufReader<LocalStream>) -> Result<String> {
    let mut line = String::new();

    if reader.read_line(&mut line).await? == 0 {
        anyhow::bail!(
            "the daemon closed the connection without answering; it may be an older version \
             (restart it: {RESTART_DAEMON})"
        );
    }

    Ok(line)
}

/// Send one request and wait for its single response.
pub async fn send(socket: impl AsRef<Path>, request: Request) -> Result<Response> {
    let socket = socket.as_ref();
    let traced = trace_enabled().then(|| (request.kind(), std::time::Instant::now()));

    let result = send_untraced(socket, request).await;

    if let Some((kind, started)) = traced {
        trace_sent(socket, &kind, started, &result);
    }

    result
}

async fn send_untraced(socket: &Path, request: Request) -> Result<Response> {
    let stream = open(socket, request).await?;

    let mut reader = BufReader::new(stream);
    let line = read_reply(&mut reader).await?;

    decode_line(&line)
}

/// A live subscription to daemon events.
pub struct EventStream {
    reader: BufReader<LocalStream>,
}

impl EventStream {
    /// Wait for the next event. `Ok(None)` means the daemon closed the stream.
    pub async fn recv(&mut self) -> Result<Option<Event>> {
        let mut line = String::new();

        if self.reader.read_line(&mut line).await? == 0 {
            return Ok(None);
        }

        decode_line(&line).map(Some)
    }
}

/// Subscribe to daemon events (launcher show/hide/toggle, shutdown).
pub async fn subscribe(socket: impl AsRef<Path>) -> Result<EventStream> {
    let stream = open(socket, Request::Subscribe).await?;

    let mut reader = BufReader::new(stream);
    let line = read_reply(&mut reader).await?;

    match decode_line::<Response>(&line)? {
        Response::Subscribed => Ok(EventStream { reader }),
        Response::Error(message) => anyhow::bail!(message),
        other => anyhow::bail!("unexpected response to Subscribe: {other:?}"),
    }
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    #[test]
    fn local_transport_is_selected_at_compile_time() {
        #[cfg(unix)]
        const {
            assert!(cfg!(unix))
        };
        #[cfg(windows)]
        const {
            assert!(cfg!(windows))
        };
    }
}

// endregion: --- Tests
