use super::*;
use crate::wire::Incoming;

#[test]
fn execute_requires_capability_and_search_does_not() {
    let execute = Request::Execute(ExecuteRequest {
        id: "apps:x".into(),
    });
    let search = Request::Search(SearchRequest {
        query: "x".into(),
        limit: None,
    });

    assert_eq!(
        execute.required_capability(),
        Some(Capability::ExecuteCommand)
    );
    assert_eq!(search.required_capability(), None);
}

#[test]
fn version_response_describes_the_supported_range() {
    let current = VersionResponse::current();

    assert!(current.accepts(PROTOCOL_VERSION));
    assert!(current.accepts(MIN_PROTOCOL_VERSION));
    assert!(!current.accepts(PROTOCOL_VERSION + 1));
    assert!(!current.accepts(0));
}

#[test]
fn extracting_text_needs_screen_capture() {
    assert_eq!(
        Request::ExtractText(ExtractTextRequest::default()).required_capability(),
        Some(Capability::ScreenCapture)
    );

    // Older clients send no options at all.
    let line = r#"{"version":1,"payload":{"ExtractText":{}}}"#;
    assert!(matches!(
        Incoming::parse(line),
        Incoming::Request {
            request: Request::ExtractText(ExtractTextRequest {
                single_line: false,
                ..
            }),
            ..
        }
    ));
}

#[test]
fn picking_a_color_needs_screen_capture() {
    assert_eq!(
        Request::PickColor.required_capability(),
        Some(Capability::ScreenCapture)
    );
}

#[test]
fn the_color_shortcut_and_editor_read_nothing_from_the_screen() {
    // The snip shortcut only reaches the UI; the UI's `CaptureScreen` is what is gated.
    assert_eq!(
        Request::CaptureScreen.required_capability(),
        Some(Capability::ScreenCapture)
    );

    for command in [
        LauncherCommand::ColorPicker,
        LauncherCommand::ColorEditor,
        LauncherCommand::Snip,
        LauncherCommand::SnipText,
        LauncherCommand::Ruler,
        LauncherCommand::Notes,
        LauncherCommand::Vault,
        LauncherCommand::NewNote,
    ] {
        assert_eq!(Request::Launcher(command).required_capability(), None);
    }
}

#[test]
fn subscribe_and_launcher_need_no_capability() {
    assert_eq!(Request::Subscribe.required_capability(), None);
    assert_eq!(
        Request::Launcher(LauncherCommand::Toggle).required_capability(),
        None
    );
}

#[test]
fn awake_status_needs_nothing_and_changes_need_inhibit_sleep() {
    assert_eq!(
        Request::Awake(AwakeRequest::Status).required_capability(),
        None
    );

    for request in [
        AwakeRequest::Off,
        AwakeRequest::Indefinite,
        AwakeRequest::For { seconds: 600 },
    ] {
        assert_eq!(
            Request::Awake(request).required_capability(),
            Some(Capability::InhibitSleep)
        );
    }
}

#[test]
fn nexdesk_open_needs_execute_command_and_status_needs_nothing() {
    assert_eq!(
        Request::NexDesk(NexDeskRequest::Status).required_capability(),
        None
    );
    assert_eq!(
        Request::NexDesk(NexDeskRequest::Open).required_capability(),
        Some(Capability::ExecuteCommand)
    );
}

#[test]
fn adb_requests_run_adb_except_cancel() {
    assert_eq!(
        Request::Adb(AdbRequest::Status).required_capability(),
        Some(Capability::ExecuteCommand)
    );
    assert_eq!(
        Request::Adb(AdbRequest::PairCode {
            address: None,
            code: "482913".into(),
        })
        .required_capability(),
        Some(Capability::ExecuteCommand)
    );
    assert_eq!(
        Request::Adb(AdbRequest::CancelQr).required_capability(),
        None
    );
}

#[test]
fn an_adb_kind_never_contains_the_pairing_secret() {
    let kind = Request::Adb(AdbRequest::PairQr {
        service: "aujar-abc".into(),
        password: "very-secret".into(),
        wait_seconds: 60,
    })
    .kind();

    assert_eq!(kind, "Adb");
}

#[test]
fn mouse_borders_capabilities_match_what_the_request_does() {
    let capability = |request| Request::MouseBorders(request).required_capability();

    // Looking, and managing the key, never needs more than the daemon itself.
    assert_eq!(capability(MouseBordersRequest::Status), None);
    assert_eq!(capability(MouseBordersRequest::ShowKey), None);
    assert_eq!(
        capability(MouseBordersRequest::GenerateKey { force: true }),
        None
    );

    assert_eq!(
        capability(MouseBordersRequest::Switch { machine: None }),
        Some(Capability::ControlInput)
    );
    assert_eq!(
        capability(MouseBordersRequest::LockAll),
        Some(Capability::ControlInput)
    );
    assert_eq!(
        capability(MouseBordersRequest::SendFiles {
            machine: "laptop".into(),
            paths: vec!["/tmp/a".into()],
        }),
        Some(Capability::FileSystem)
    );
}

#[test]
fn kinds_name_the_variant_and_nothing_else() {
    assert_eq!(Request::Ping.kind(), "Ping");
    assert_eq!(
        Request::Launcher(LauncherCommand::Toggle).kind(),
        "Launcher"
    );
    assert_eq!(
        Request::Search(SearchRequest {
            query: "my secret query".into(),
            limit: None,
        })
        .kind(),
        "Search"
    );
    assert_eq!(Response::Pong.kind(), "Pong");
    assert_eq!(Response::Error("boom".into()).kind(), "Error");
}

#[test]
fn a_kind_never_contains_the_request_contents() {
    let kind = Request::Execute(ExecuteRequest {
        id: "apps:secret-file-name".into(),
    })
    .kind();

    assert_eq!(kind, "Execute");
    assert!(!kind.contains("secret"));
}
