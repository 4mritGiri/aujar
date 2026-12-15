// These test the Unix socket daemon (`run_with`); Windows has its own named-pipe transport.
#![cfg(unix)]
// Helpers outside `#[test]` functions may unwrap too: here a panic is a failed test.
#![allow(clippy::unwrap_used, clippy::expect_used)]
use aujar_ipc::{Event, LauncherCommand, Request, Response, send, subscribe};
use std::{path::PathBuf, time::Duration};

fn temp_socket() -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();

    let dir = std::env::temp_dir().join(format!("aujar-events-{}-{nanos}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();

    dir.join("aujar.sock")
}

/// Wait until the daemon has created its socket. A busy CI machine can take a few seconds; a
/// daemon that stopped instead fails the test with its own error.
async fn wait_for_socket(
    socket: &std::path::Path,
    server: &mut tokio::task::JoinHandle<anyhow::Result<()>>,
) {
    for _ in 0..500 {
        if socket.exists() {
            return;
        }

        if server.is_finished() {
            let outcome = server.await;

            panic!("the daemon stopped before creating its socket: {outcome:?}");
        }

        tokio::time::sleep(Duration::from_millis(20)).await;
    }

    panic!("the daemon did not create its socket within 10 s");
}

#[tokio::test]
async fn launcher_commands_reach_subscribers() {
    let socket = temp_socket();

    let mut server = tokio::spawn({
        let socket = socket.clone();
        async move {
            // Never trigger the desktop's shortcut dialog from tests.
            aujar_daemon::run_with(socket, aujar_daemon::Options { hotkeys: false }).await
        }
    });

    wait_for_socket(&socket, &mut server).await;

    let mut stream = subscribe(&socket).await.unwrap();

    let response = send(&socket, Request::Launcher(LauncherCommand::Toggle))
        .await
        .unwrap();

    assert!(matches!(response, Response::Delivered { subscribers: 1 }));

    let event = tokio::time::timeout(Duration::from_secs(2), stream.recv())
        .await
        .expect("timed out waiting for event")
        .unwrap();

    assert_eq!(event, Some(Event::Launcher(LauncherCommand::Toggle)));

    server.abort();
    let _ = std::fs::remove_dir_all(socket.parent().unwrap());
}

#[tokio::test]
async fn launcher_command_without_subscribers_reports_zero() {
    let socket = temp_socket();

    let mut server = tokio::spawn({
        let socket = socket.clone();
        async move { aujar_daemon::run_with(socket, aujar_daemon::Options { hotkeys: false }).await }
    });

    wait_for_socket(&socket, &mut server).await;

    let response = send(&socket, Request::Launcher(LauncherCommand::Show))
        .await
        .unwrap();

    assert!(matches!(response, Response::Delivered { subscribers: 0 }));

    server.abort();
    let _ = std::fs::remove_dir_all(socket.parent().unwrap());
}
