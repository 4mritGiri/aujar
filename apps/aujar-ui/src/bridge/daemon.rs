//! The daemon connection: one thread with its own Tokio runtime that answers the UI's requests
//! (a fresh connection each) and follows the daemon's event stream, reconnecting when the
//! daemon restarts.

use std::{
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};

use anyhow::{Result, bail};
use aujar_ipc::{
    Event, ExecuteRequest, Request, Response, SearchHit, SearchRequest, send, subscribe,
};

use super::message::{UI_SENDER, UiMessage, UiRequest};
use crate::support::files::describe_files;
use crate::thumbs;

/// Wait before sending a search, so a burst of keystrokes becomes one request.
const SEARCH_DEBOUNCE: Duration = Duration::from_millis(30);

/// Wait before asking again about a lookup that is still loading.
const POLL_DELAY: Duration = Duration::from_millis(450);

/// Wait before previewing a selected suggestion, so moving quickly through the list only
/// looks up where you stop.
const LOOKAHEAD_DEBOUNCE: Duration = Duration::from_millis(160);

pub fn socket_path() -> PathBuf {
    if let Some(socket) = std::env::var_os("AUJAR_SOCKET") {
        return PathBuf::from(socket);
    }

    // The daemon's named pipe (see `aujar-daemon`'s Windows transport).
    if cfg!(windows) {
        return PathBuf::from(r"\\.\pipe\aujar");
    }

    match std::env::var_os("XDG_RUNTIME_DIR") {
        Some(dir) => PathBuf::from(dir).join("aujar.sock"),
        None => PathBuf::from("/tmp/aujar.sock"),
    }
}

async fn search(socket: &Path, query: &str) -> Result<Vec<SearchHit>> {
    let request = Request::Search(SearchRequest {
        query: query.to_owned(),
        // The UI caps each section itself; ask for enough to fill all of them. The Applications
        // grid lists everything installed.
        limit: Some(if query.trim().eq_ignore_ascii_case("kind:app") {
            150
        } else {
            40
        }),
    });

    match send(socket, request).await? {
        Response::Search(response) => {
            let mut results = response.results;

            describe_files(&mut results);

            Ok(results)
        }
        Response::Error(message) => bail!(message),
        other => bail!("unexpected response: {other:?}"),
    }
}

async fn execute(socket: &Path, id: &str) -> Result<()> {
    let request = Request::Execute(ExecuteRequest { id: id.to_owned() });

    match send(socket, request).await? {
        Response::Executed(done) => {
            tracing::info!("launched {}", done.title);
            Ok(())
        }
        Response::Error(message) => bail!(message),
        other => bail!("unexpected response: {other:?}"),
    }
}

/// Handles search/execute requests from the UI, one fresh connection each.
async fn serve_requests(
    socket: PathBuf,
    tx: async_channel::Sender<UiMessage>,
    requests: async_channel::Receiver<UiRequest>,
) {
    let _ = UI_SENDER.set(tx.clone());
    let latest = Arc::new(AtomicU64::new(0));
    let latest_lookahead = Arc::new(AtomicU64::new(0));

    while let Ok(request) = requests.recv().await {
        match request {
            UiRequest::Search { query, attempt } => {
                // Searches run concurrently and only the newest one reports back: a slow
                // query (cold file index, a lookup) must not hold up the keystrokes after it.
                let id = latest.fetch_add(1, Ordering::SeqCst) + 1;
                let latest = Arc::clone(&latest);
                let socket = socket.clone();
                let tx = tx.clone();

                tokio::spawn(async move {
                    // Typing fast supersedes this search before it is sent (debounce); a
                    // re-ask for a loading lookup waits a little longer.
                    let wait = if attempt == 0 {
                        SEARCH_DEBOUNCE
                    } else {
                        POLL_DELAY
                    };

                    tokio::time::sleep(wait).await;

                    if latest.load(Ordering::SeqCst) != id {
                        return;
                    }

                    let message = match search(&socket, &query).await {
                        Ok(results) => UiMessage::Results {
                            query,
                            results,
                            attempt,
                        },
                        Err(error) => UiMessage::Failed(format!("{error:#}")),
                    };

                    if latest.load(Ordering::SeqCst) == id {
                        let _ = tx.send(message).await;
                    }
                });
            }
            UiRequest::Lookahead { query, attempt } => {
                // Only where the selection stops is looked up; a re-ask for a loading lookup
                // always goes through.
                let id = latest_lookahead.fetch_add(1, Ordering::SeqCst) + 1;
                let latest = Arc::clone(&latest_lookahead);
                let socket = socket.clone();
                let tx = tx.clone();

                tokio::spawn(async move {
                    let wait = if attempt == 0 {
                        LOOKAHEAD_DEBOUNCE
                    } else {
                        POLL_DELAY
                    };

                    tokio::time::sleep(wait).await;

                    let message = if attempt == 0 && latest.load(Ordering::SeqCst) != id {
                        UiMessage::LookaheadDropped(query)
                    } else {
                        match search(&socket, &query).await {
                            Ok(results) => UiMessage::Lookahead {
                                query,
                                results,
                                attempt,
                            },
                            // Settles as "nothing to preview": no retry loop on errors.
                            Err(error) => {
                                tracing::debug!(%error, "suggestion preview failed");
                                UiMessage::Lookahead {
                                    query,
                                    results: Vec::new(),
                                    attempt,
                                }
                            }
                        }
                    };

                    let _ = tx.send(message).await;
                });
            }
            UiRequest::Execute(id) => {
                if let Err(error) = execute(&socket, &id).await {
                    tracing::warn!("launch failed: {error:#}");
                }
            }
            UiRequest::Recents => {
                // File history: what the desktop says you opened recently, newest first.
                if let Ok(mut results) = search(&socket, "kind:recent").await {
                    results.retain(|hit| hit.kind == "file" || hit.kind == "folder");

                    if tx.send(UiMessage::RecentFiles(results)).await.is_err() {
                        break;
                    }
                }
            }
            UiRequest::Thumbnail(path) => {
                let tx = tx.clone();

                // pdftoppm, ffmpeg and the like take a moment; keep them off the async runtime's
                // threads. `thumbs::make` makes one picture at a time.
                tokio::task::spawn_blocking(move || {
                    let made = thumbs::make(&path);

                    thumbs::finish(&path, made);

                    if made {
                        let _ = tx.send_blocking(UiMessage::ThumbReady);
                    }
                });
            }
        }
    }
}

/// One subscription to the daemon's event stream.
async fn run_session(socket: &Path, tx: &async_channel::Sender<UiMessage>) -> Result<()> {
    let mut stream = subscribe(socket).await?;

    tracing::info!("subscribed to the daemon");

    while let Some(event) = stream.recv().await? {
        match event {
            Event::Launcher(command) => {
                if tx.send(UiMessage::Launcher(command)).await.is_err() {
                    return Ok(());
                }
            }
            Event::Shutdown => break,
        }
    }

    Ok(())
}

/// Talks to the daemon on its own thread; reconnects if the daemon restarts.
pub fn spawn_bridge(
    socket: PathBuf,
    tx: async_channel::Sender<UiMessage>,
    requests: async_channel::Receiver<UiRequest>,
) {
    std::thread::spawn(move || {
        let runtime = match tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
        {
            Ok(runtime) => runtime,
            Err(error) => {
                // The thread ends either way; log it rather than panic.
                tracing::error!("cannot start the daemon connection: {error}");
                return;
            }
        };

        runtime.block_on(async move {
            tokio::spawn(serve_requests(socket.clone(), tx.clone(), requests));

            // A daemon that is down would otherwise be reported every second: say each
            // distinct failure once, and keep the repeats at debug level.
            let mut last_error = String::new();

            loop {
                match run_session(&socket, &tx).await {
                    Ok(()) => {
                        last_error.clear();

                        tracing::info!("the daemon closed the event stream (reconnecting)");
                    }
                    Err(error) => {
                        let text = format!("{error:#}");

                        if text == last_error {
                            tracing::debug!("daemon still unavailable: {text}");
                        } else {
                            tracing::warn!(
                                "daemon connection failed: {text} (retrying every second)"
                            );

                            last_error = text;
                        }
                    }
                }

                tokio::time::sleep(Duration::from_secs(1)).await;
            }
        });
    });
}
