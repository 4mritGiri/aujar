//! Fixtures shared by the tests of several modules.

use aujar_mouse_borders::api::MouseBordersStatus;
use aujar_mouse_borders::api::{MouseBordersLink, MouseBordersPeer};

pub(crate) fn running() -> MouseBordersStatus {
    MouseBordersStatus {
        state: "running".into(),
        detail: String::new(),
        local: "desk".into(),
        focus: "desk".into(),
        controlled_by: None,
        multi_machine_input: false,
        easy_mouse: "Enabled".into(),
        listening: Some("0.0.0.0:15101".into()),
        edge_switching_unavailable: None,
        capture_unavailable: None,
        local_slot: Some(0),
        layout: vec![
            MouseBordersLink {
                from: "desk".into(),
                edge: "right".into(),
                to: "laptop".into(),
            },
            MouseBordersLink {
                from: "laptop".into(),
                edge: "left".into(),
                to: "desk".into(),
            },
        ],
        peers: vec![
            MouseBordersPeer {
                name: "laptop".into(),
                connected: true,
                address: Some("192.168.1.20:15101".into()),
                screen: Some((1920, 1080)),
                slot: Some(1),
                last_error: None,
            },
            MouseBordersPeer {
                name: "tv".into(),
                connected: false,
                address: None,
                screen: None,
                slot: Some(2),
                last_error: Some("connection refused".into()),
            },
        ],
        pastes: Vec::new(),
        log: vec!["connected to laptop".into()],
    }
}
