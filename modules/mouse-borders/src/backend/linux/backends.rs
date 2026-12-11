//! Choosing the best Linux backends for this session.

use aujar_core::Size;

use super::{
    CliClipboard, EvdevSource, LogindLocker, PortalEdges, Session, UinputSink, X11Desktop,
    blind_desktop::blind_desktop,
};
use crate::{
    backend::{
        Backends, Clipboard, Desktop, EdgeWatcher, InputSink, InputSource,
        unavailable::{UnavailableSink, UnavailableSource},
    },
    config::EngineConfig,
    layout::Edge,
};

/// Build the best backends this machine supports.
pub fn backends(config: &EngineConfig) -> Backends {
    backends_for(config, Session::detect())
}

pub fn backends_for(config: &EngineConfig, session: Session) -> Backends {
    let mut notes = Vec::new();

    let source: Box<dyn InputSource> = match EvdevSource::new() {
        Ok(source) => Box::new(source),
        Err(error) => {
            notes.push(error.to_string());

            Box::new(UnavailableSource::new(error.reason()))
        }
    };

    let desktop: Box<dyn Desktop> = match session {
        Session::X11 => match X11Desktop::connect() {
            Ok(desktop) => Box::new(desktop),
            Err(error) => {
                notes.push(format!("{error}; switching at screen edges is unavailable"));

                Box::new(blind_desktop(config, session))
            }
        },
        other => Box::new(blind_desktop(config, other)),
    };

    let screen = desktop
        .screen_size()
        .ok()
        .or(config.screen_override)
        .unwrap_or(Size {
            width: 1920,
            height: 1080,
        });

    let sink: Box<dyn InputSink> = match UinputSink::new(screen) {
        Ok(sink) => Box::new(sink),
        Err(error) => {
            notes.push(format!(
                "this machine cannot be controlled: {}",
                error.reason()
            ));

            Box::new(UnavailableSink::new(error.reason()))
        }
    };

    let clipboard: Option<Box<dyn Clipboard>> = match (config.share_clipboard, session) {
        (false, _) | (_, Session::Headless) => None,
        (true, session) => match CliClipboard::detect(session == Session::Wayland) {
            Ok(clipboard) => Some(Box::new(clipboard)),
            Err(error) => {
                notes.push(error.to_string());

                None
            }
        },
    };

    // Wayland cannot tell us where the pointer is, but the desktop can tell us when it reaches an
    // edge (see `portal_edges`). Only worth asking when some edge leads to another machine.
    let edges: Option<Box<dyn EdgeWatcher>> = (session == Session::Wayland
        && config.edge_portal
        && [Edge::Left, Edge::Right, Edge::Top, Edge::Bottom]
            .into_iter()
            .any(|edge| config.layout.neighbor(&config.local, edge).is_some()))
    .then(|| Box::new(PortalEdges) as Box<dyn EdgeWatcher>);

    Backends {
        edges,
        source,
        sink,
        desktop,
        clipboard,
        locker: Box::new(LogindLocker),
        notes,
    }
}
