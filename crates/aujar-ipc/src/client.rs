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

#[cfg(unix)]
async fn connect(socket: impl AsRef<Path>) -> Result<LocalStream> {
    UnixStream::connect(socket)
        .await
        .context("failed to connect to Aujar daemon. Start it with: systemctl --user start aujar")
}

#[cfg(windows)]
async fn connect(socket: impl AsRef<Path>) -> Result<LocalStream> {
    ClientOptions::new()
        .open(socket.as_ref())
        .context("failed to connect to Aujar daemon. Start it with: aujar daemon")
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
             (try `systemctl --user restart aujar`)"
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
