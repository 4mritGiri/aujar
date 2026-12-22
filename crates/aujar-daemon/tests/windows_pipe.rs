//! The daemon on Windows, over its named pipe: the same requests as on Linux and macOS (it used
//! to answer only a handful there), including a launcher search.
#![cfg(windows)]
// Helpers outside `#[test]` functions may unwrap too: here a panic is a failed test.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::time::Duration;

use aujar_ipc::{Request, Response, SearchRequest, VersionResponse, send};

#[tokio::test]
async fn the_pipe_serves_every_request() {
    let pipe = format!(r"\\.\pipe\aujar-test-{}", std::process::id());

    let server = tokio::spawn({
        let pipe = pipe.clone();

        async move { aujar_daemon::run_with(pipe, aujar_daemon::Options { hotkeys: false }).await }
    });

    // Wait for the pipe to answer.
    let mut answered = false;

    for _ in 0..200 {
        if matches!(send(&pipe, Request::Ping).await, Ok(Response::Pong)) {
            answered = true;
            break;
        }

        tokio::time::sleep(Duration::from_millis(25)).await;
    }

    assert!(answered, "the daemon never answered on {pipe}");

    match send(&pipe, Request::Version).await.unwrap() {
        Response::Version(version) => assert_eq!(version, VersionResponse::current()),
        other => panic!("unexpected {other:?}"),
    }

    // A calculation needs no network and no installed applications.
    let search = Request::Search(SearchRequest {
        query: "2+3".to_owned(),
        limit: Some(5),
    });

    match send(&pipe, search).await.unwrap() {
        Response::Search(response) => {
            assert!(
                response.results.iter().any(|hit| hit.title.contains('5')),
                "{:?}",
                response.results
            );
        }
        other => panic!("search answered {other:?}"),
    }

    // A second daemon on the same pipe is refused, not started.
    let second = aujar_daemon::run_with(pipe.clone(), aujar_daemon::Options { hotkeys: false })
        .await
        .unwrap_err();

    assert!(
        second
            .downcast_ref::<aujar_daemon::AlreadyRunning>()
            .is_some()
    );

    server.abort();
}
