use super::*;
use crate::contract::{
    AwakeMode, AwakeRequest, AwakeResponse, AwakeStatus, Event, MouseBordersRequest,
    MouseBordersResponse,
};

#[test]
fn lines_round_trip_and_reject_other_versions() {
    let line = String::from_utf8(encode_line(Event::Shutdown).unwrap()).unwrap();

    assert!(line.ends_with('\n'));
    assert_eq!(decode_line::<Event>(&line).unwrap(), Event::Shutdown);

    let wrong = r#"{"version":999,"payload":"Shutdown"}"#;
    let error = decode_line::<Event>(wrong).unwrap_err().to_string();
    assert!(error.contains("daemon uses v999"), "{error}");
    assert!(error.contains("restart the daemon"), "{error}");
}

#[test]
fn a_newer_payload_in_a_known_version_is_unrecognised_not_a_mismatch() {
    let line = r#"{"version":1,"payload":"SomethingFromTheFuture"}"#;
    let error = format!("{:#}", decode_line::<Event>(line).unwrap_err());

    assert!(error.contains("unrecognised"), "{error}");
}

#[test]
fn daemon_parses_supported_requests() {
    let line = String::from_utf8(encode_line(Request::Version).unwrap()).unwrap();

    match Incoming::parse(&line) {
        Incoming::Request { version, request } => {
            assert_eq!(version, PROTOCOL_VERSION);
            assert!(matches!(request, Request::Version));
        }
        other => panic!("refused: {other:?}"),
    }
}

#[test]
fn daemon_refuses_other_versions_in_the_clients_version() {
    let line = r#"{"version":7,"payload":"Ping"}"#;

    let Incoming::Refused { version, response } = Incoming::parse(line) else {
        panic!("accepted an unsupported version");
    };

    // A v7 client can read the refusal: same version, frozen `Error` shape.
    assert_eq!(version, 7);
    let encoded = String::from_utf8(encode_line_as(version, &response).unwrap()).unwrap();
    assert!(
        encoded.starts_with(r#"{"version":7,"payload":{"Error":"#),
        "{encoded}"
    );

    let Response::Error(message) = response else {
        panic!("not an error")
    };
    assert!(message.contains("client uses v7"), "{message}");
}

#[test]
fn daemon_refuses_garbage_and_unknown_requests() {
    assert!(matches!(
        Incoming::parse("not json"),
        Incoming::Refused { .. }
    ));
    assert!(matches!(
        Incoming::parse(r#"{"version":1,"payload":"Teleport"}"#),
        Incoming::Refused { version: 1, .. }
    ));
}

#[test]
fn awake_requests_and_responses_cross_the_socket_as_lines() {
    let request = Request::Awake(AwakeRequest::For { seconds: 1800 });
    let line = String::from_utf8(encode_line(request.clone()).unwrap()).unwrap();

    assert_eq!(
        format!("{:?}", decode_line::<Request>(line.trim_end()).unwrap()),
        format!("{request:?}")
    );

    let response = Response::Awake(AwakeResponse::Status(AwakeStatus {
        mode: AwakeMode::Timed,
        active: true,
        remaining_seconds: Some(1700),
        keep_screen_on: true,
        error: None,
        app: None,
    }));
    let line = String::from_utf8(encode_line(response.clone()).unwrap()).unwrap();

    assert_eq!(
        format!("{:?}", decode_line::<Response>(line.trim_end()).unwrap()),
        format!("{response:?}")
    );
}

#[test]
fn mouse_borders_messages_round_trip() {
    let request = Request::MouseBorders(MouseBordersRequest::SendFiles {
        machine: "laptop".into(),
        paths: vec!["/tmp/a b".into()],
    });
    let line = String::from_utf8(encode_line(&request).unwrap()).unwrap();

    match decode_line::<Request>(&line).unwrap() {
        Request::MouseBorders(MouseBordersRequest::SendFiles { machine, paths }) => {
            assert_eq!(machine, "laptop");
            assert_eq!(paths, ["/tmp/a b"]);
        }
        other => panic!("unexpected {other:?}"),
    }

    let response = Response::MouseBorders(MouseBordersResponse::Key("AAAA".into()));
    let line = String::from_utf8(encode_line(&response).unwrap()).unwrap();

    assert!(matches!(
        decode_line::<Response>(&line).unwrap(),
        Response::MouseBorders(MouseBordersResponse::Key(key)) if key == "AAAA"
    ));
}
