//! Android (adb) through the daemon: IPC socket, runtime registration, and a missing adb.
//! The real adb is never run: the executable override points nowhere.
// These test the Unix socket daemon (`run_with`); Windows has its own named-pipe transport.
#![cfg(unix)]

use std::time::Duration;

use aujar_ipc::{AdbRequest, AdbResponse, Request, Response, send};

#[tokio::test]
#[allow(unsafe_code)]
async fn adb_is_registered_and_reports_a_missing_install() {
    let dir = tempfile::tempdir().unwrap();

    // SAFETY: this test binary has a single test, so changing the environment cannot race.
    unsafe { std::env::set_var("AUJAR_ADB_BIN", dir.path().join("no-such-adb")) };

    let socket = dir.path().join("aujar.sock");
    let server = tokio::spawn({
        let socket = socket.clone();

        async move { aujar_daemon::run_with(socket, aujar_daemon::Options { hotkeys: false }).await }
    });

    for _ in 0..100 {
        if socket.exists() {
            break;
        }

        tokio::time::sleep(Duration::from_millis(20)).await;
    }

    let Response::Modules(modules) = send(&socket, Request::Modules).await.unwrap() else {
        panic!("expected modules");
    };
    assert!(modules.modules.iter().any(|m| m.id == "adb"));

    match send(&socket, Request::Adb(AdbRequest::Status))
        .await
        .unwrap()
    {
        Response::Adb(AdbResponse::Status(status)) => {
            assert!(!status.installed);
            assert!(status.devices.is_empty());
        }
        other => panic!("unexpected {other:?}"),
    }

    match send(
        &socket,
        Request::Adb(AdbRequest::Connect {
            address: "192.168.1.5:41231".into(),
        }),
    )
    .await
    .unwrap()
    {
        Response::Error(message) => assert!(message.contains("adb is not installed"), "{message}"),
        other => panic!("unexpected {other:?}"),
    }

    match send(&socket, Request::Adb(AdbRequest::CancelQr))
        .await
        .unwrap()
    {
        Response::Adb(AdbResponse::Cancelled) => {}
        other => panic!("unexpected {other:?}"),
    }

    server.abort();
}
