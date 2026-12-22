//! One IPC connection, whatever carries it (a Unix socket or a Windows named pipe): read the
//! request line, answer it, or stream events after `Subscribe`.

use anyhow::{Context, Result};
use aujar_ipc::{Event, Incoming, Request, Response, encode_line_as};
use std::time::Duration;
use tokio::{
    io::{
        AsyncBufRead, AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt,
        BufReader,
    },
    sync::broadcast,
};

use crate::core::{
    dispatch::dispatch,
    shared::{Shared, SubscriberGuard},
};

/// Maximum size of a single IPC request line.
const MAX_REQUEST_BYTES: u64 = 64 * 1024;

/// Maximum time a client may take to send its request line.
const READ_TIMEOUT: Duration = Duration::from_secs(5);

/// Serve one connection: `reader` and `writer` are its two halves. The transport has already
/// checked who is connecting.
pub(crate) async fn serve<R, W>(reader: R, mut writer: W, shared: &Shared) -> Result<()>
where
    R: AsyncRead + Unpin,
    W: AsyncWrite + Unpin,
{
    let mut reader = BufReader::new(reader.take(MAX_REQUEST_BYTES));
    let mut line = String::new();

    tokio::time::timeout(READ_TIMEOUT, reader.read_line(&mut line))
        .await
        .context("timed out reading IPC request")??;

    let (version, request) = match Incoming::parse(&line) {
        Incoming::Request { version, request } => (version, request),
        Incoming::Refused { version, response } => {
            writer
                .write_all(&encode_line_as(version, response)?)
                .await?;
            writer.flush().await?;

            return Ok(());
        }
    };

    if matches!(request, Request::Subscribe) {
        return stream_events(reader, writer, shared, version).await;
    }

    // Only the kind of request is ever logged, never its contents.
    let traced = aujar_ipc::trace_enabled().then(|| (request.kind(), std::time::Instant::now()));

    let response = dispatch(request, shared).await;

    if let Some((kind, started)) = traced {
        aujar_ipc::trace_handled(&kind, started, &response);
    }

    writer
        .write_all(&encode_line_as(version, response)?)
        .await?;
    writer.flush().await?;

    Ok(())
}

/// Serve a `Subscribe` connection: acknowledge, then push events until the client
/// disconnects, the daemon shuts down, or the client misbehaves.
async fn stream_events<R, W>(
    mut reader: R,
    mut writer: W,
    shared: &Shared,
    version: u16,
) -> Result<()>
where
    R: AsyncBufRead + Unpin,
    W: AsyncWrite + Unpin,
{
    let Some(_guard) = SubscriberGuard::acquire(&shared.subscribers) else {
        let error = Response::Error("too many event subscribers".into());
        writer.write_all(&encode_line_as(version, error)?).await?;
        writer.flush().await?;

        return Ok(());
    };

    // Subscribe before acknowledging so no event can slip in between.
    let mut events = shared.events.subscribe();

    writer
        .write_all(&encode_line_as(version, Response::Subscribed)?)
        .await?;
    writer.flush().await?;

    tracing::debug!(target: "aujar::ipc", "event subscriber connected");

    let mut ignored = String::new();

    loop {
        tokio::select! {
            received = events.recv() => match received {
                Ok(event) => {
                    writer.write_all(&encode_line_as(version, &event)?).await?;
                    writer.flush().await?;

                    tracing::debug!(target: "aujar::ipc", event = ?event, "event pushed");

                    if event == Event::Shutdown {
                        break;
                    }
                }
                Err(broadcast::error::RecvError::Lagged(skipped)) => {
                    tracing::warn!(skipped, "event subscriber lagged; events were dropped");
                }
                Err(broadcast::error::RecvError::Closed) => break,
            },

            // Clients send nothing after Subscribe: EOF (or any data) ends the stream.
            _ = reader.read_line(&mut ignored) => break,
        }
    }

    tracing::debug!(target: "aujar::ipc", "event subscriber disconnected");

    Ok(())
}
