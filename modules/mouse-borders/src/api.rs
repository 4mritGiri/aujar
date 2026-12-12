//! The Mouse Borders control API: what `aujar mwb ...`, the settings window and the agent's
//! control channel ask of the running service, and what it answers.
//!
//! These types and the handler live here (not in the daemon's IPC crate) so every front end
//! on every platform shares one implementation.

use std::path::PathBuf;

use aujar_core::Capability;
use serde::{Deserialize, Serialize};

use crate::{
    engine::Command,
    layout::MachineName,
    service::{ServiceHandle, ServiceReport, ServiceState},
    status::Status,
};

/// Operations on the Mouse Borders service (`aujar mwb ...`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum MouseBordersRequest {
    Status,
    /// Create the security key; `force` replaces an existing one.
    GenerateKey {
        force: bool,
    },
    ShowKey,
    /// Store a key copied from another machine.
    SetKey {
        key: String,
        force: bool,
    },
    /// Re-read settings and the key now.
    Reload,
    /// Give the keyboard and mouse to a machine (`None`: this one).
    Switch {
        machine: Option<String>,
    },
    SetEasyMouse {
        enabled: bool,
    },
    LockAll,
    Reconnect,
    MultiMachineInput {
        enabled: bool,
    },
    /// Send files (absolute paths) to a connected machine.
    SendFiles {
        machine: String,
        paths: Vec<String>,
    },
    /// Stop every copied-files paste on its way, both directions.
    CancelPastes,
}

impl MouseBordersRequest {
    /// Capability needed on top of the request itself. Reading status (and explaining why
    /// the service is off) always works.
    pub fn required_capability(&self) -> Option<Capability> {
        match self {
            Self::Status
            | Self::ShowKey
            | Self::Reload
            | Self::GenerateKey { .. }
            | Self::SetKey { .. } => None,
            Self::SendFiles { .. } | Self::CancelPastes => Some(Capability::FileSystem),
            Self::Switch { .. }
            | Self::SetEasyMouse { .. }
            | Self::LockAll
            | Self::Reconnect
            | Self::MultiMachineInput { .. } => Some(Capability::ControlInput),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum MouseBordersResponse {
    Status(Box<MouseBordersStatus>),
    /// The security key, in its copyable form.
    Key(String),
    /// A command ran; this is what to tell the user.
    Done(String),
    /// There is no security key yet.
    NoKey,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MouseBordersPeer {
    pub name: String,
    pub connected: bool,
    pub address: Option<String>,
    pub screen: Option<(u32, u32)>,
    pub slot: Option<u8>,
    pub last_error: Option<String>,
}

/// One screen edge and the machine the pointer reaches by crossing it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MouseBordersLink {
    pub from: String,
    /// `left`, `right`, `top` or `bottom`.
    pub edge: String,
    pub to: String,
}

/// Copied files on their way to or from another machine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MouseBordersPaste {
    pub peer: String,
    /// `true` when this machine sends them.
    pub sending: bool,
    pub files_done: u64,
    pub files: u64,
    pub bytes_done: u64,
    pub bytes: u64,
    /// Where they land (receiving only).
    pub folder: Option<String>,
}

impl MouseBordersPaste {
    /// `Receiving 340 of 1,200 files from laptop (2.1 of 4.0 GB)`.
    pub fn line(&self) -> String {
        let (verb, way) = if self.sending {
            ("Sending", "to")
        } else {
            ("Receiving", "from")
        };

        let (done, _) = scaled(self.bytes_done, self.bytes);
        let (total, unit) = scaled(self.bytes, self.bytes);

        format!(
            "{verb} {} of {} files {way} {} ({done} of {total} {unit})",
            thousands(self.files_done),
            thousands(self.files),
            self.peer,
        )
    }

    /// How much is done, from 0.0 to 1.0, by bytes (by files when there are no bytes).
    pub fn fraction(&self) -> f32 {
        let (done, total) = if self.bytes > 0 {
            (self.bytes_done, self.bytes)
        } else {
            (self.files_done, self.files)
        };

        if total == 0 {
            1.0
        } else {
            (done as f64 / total as f64).clamp(0.0, 1.0) as f32
        }
    }
}

/// `1,200`.
fn thousands(value: u64) -> String {
    let digits = value.to_string();
    let mut out = String::new();

    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index) % 3 == 0 {
            out.push(',');
        }

        out.push(digit);
    }

    out
}

/// `value` in the unit that suits `scale`: `("2.1", "GB")`, `("340.0", "MB")`, `("12", "KB")`.
fn scaled(value: u64, scale: u64) -> (String, &'static str) {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;

    let value = value as f64;

    if scale as f64 >= GB {
        (format!("{:.1}", value / GB), "GB")
    } else if scale as f64 >= MB {
        (format!("{:.1}", value / MB), "MB")
    } else {
        (format!("{:.0}", (value / KB).ceil()), "KB")
    }
}

/// Service state in a form independent of the module crate.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MouseBordersStatus {
    /// `disabled`, `blocked`, `waiting_for_key`, `error` or `running`.
    pub state: String,
    /// Why, for every state except `running`.
    pub detail: String,
    pub local: String,
    /// Machine holding the keyboard and mouse.
    pub focus: String,
    pub controlled_by: Option<String>,
    pub multi_machine_input: bool,
    pub easy_mouse: String,
    pub listening: Option<String>,
    pub edge_switching_unavailable: Option<String>,
    pub capture_unavailable: Option<String>,
    pub peers: Vec<MouseBordersPeer>,
    /// This machine's number for Ctrl+Alt+number (counting from 0).
    #[serde(default)]
    pub local_slot: Option<u8>,
    /// Which machine each screen edge leads to.
    #[serde(default)]
    pub layout: Vec<MouseBordersLink>,
    /// Copied files on their way, both directions.
    #[serde(default)]
    pub pastes: Vec<MouseBordersPaste>,
    pub log: Vec<String>,
}

impl MouseBordersStatus {
    /// While another machine has the keyboard and mouse: how to get back, by pointer and by
    /// shortcut. `None` when this machine has them.
    pub fn way_home(&self) -> Option<String> {
        if self.focus == self.local {
            return None;
        }

        let by_pointer: Vec<String> = self
            .layout
            .iter()
            .filter(|link| link.from == self.focus)
            .map(|link| format!("past the {} edge to {}", link.edge, link.to))
            .collect();
        let by_shortcut = self
            .local_slot
            .map(|slot| format!("press Ctrl+Alt+{}", u16::from(slot) + 1));

        let mut ways = Vec::new();

        if !by_pointer.is_empty() {
            ways.push(format!("push the pointer {}", by_pointer.join(", or ")));
        }

        ways.extend(by_shortcut);

        (!ways.is_empty())
            .then(|| format!("To come back from {}: {}.", self.focus, ways.join(", or ")))
    }
}

/// Carry out a request against the running service. The error is a message for the user.
pub async fn handle(
    request: MouseBordersRequest,
    service: &ServiceHandle,
) -> Result<MouseBordersResponse, String> {
    run(request, service).await
}

async fn run(
    request: MouseBordersRequest,
    service: &ServiceHandle,
) -> Result<MouseBordersResponse, String> {
    let engine = |command| async move {
        service
            .request(command)
            .await
            .map(MouseBordersResponse::Done)
            .map_err(|error| error.to_string())
    };

    match request {
        MouseBordersRequest::Status => Ok(MouseBordersResponse::Status(Box::new(status(
            service.report(),
        )))),

        MouseBordersRequest::GenerateKey { force } => service
            .generate_key(force)
            .await
            .map(|key| MouseBordersResponse::Key(key.to_display()))
            .map_err(|error| error.to_string()),

        MouseBordersRequest::ShowKey => service
            .show_key()
            .map(|key| {
                key.map_or(MouseBordersResponse::NoKey, |key| {
                    MouseBordersResponse::Key(key.to_display())
                })
            })
            .map_err(|error| error.to_string()),

        MouseBordersRequest::SetKey { key, force } => service
            .set_key(&key, force)
            .await
            .map(|()| MouseBordersResponse::Done("security key saved".into()))
            .map_err(|error| error.to_string()),

        MouseBordersRequest::Reload => {
            service.reload().await;

            Ok(MouseBordersResponse::Done(
                "reloading settings and key".into(),
            ))
        }

        MouseBordersRequest::Switch { machine } => {
            let target = machine
                .as_deref()
                .map(MachineName::new)
                .transpose()
                .map_err(|error| error.to_string())?;

            engine(Command::SwitchTo(target)).await
        }

        MouseBordersRequest::SetEasyMouse { enabled } => {
            engine(Command::SetEasyMouse(enabled)).await
        }
        MouseBordersRequest::LockAll => engine(Command::LockAll).await,
        MouseBordersRequest::Reconnect => engine(Command::Reconnect).await,
        MouseBordersRequest::MultiMachineInput { enabled } => {
            engine(Command::MultiMachineInput(enabled)).await
        }

        MouseBordersRequest::CancelPastes => engine(Command::CancelPastes).await,

        MouseBordersRequest::SendFiles { machine, paths } => {
            let machine = MachineName::new(machine).map_err(|error| error.to_string())?;

            if let Some(relative) = paths.iter().find(|path| !path.starts_with('/')) {
                return Err(format!("`{relative}` must be an absolute path"));
            }

            engine(Command::SendFiles {
                machine,
                paths: paths.into_iter().map(PathBuf::from).collect(),
            })
            .await
        }
    }
}

pub fn status(report: ServiceReport) -> MouseBordersStatus {
    let (state, detail) = match &report.state {
        ServiceState::Disabled => (
            "disabled",
            "set `enabled = true` under [mouse_borders] in settings.toml".to_owned(),
        ),
        ServiceState::BlockedByPolicy(reason) => ("blocked", reason.clone()),
        ServiceState::WaitingForKey => (
            "waiting_for_key",
            "run `aujar mwb key generate` on one machine and `aujar mwb key set` on the others"
                .to_owned(),
        ),
        ServiceState::Error(message) => ("error", message.clone()),
        ServiceState::Running => ("running", String::new()),
    };

    let engine = report.engine.unwrap_or_else(Status::stopped);

    MouseBordersStatus {
        state: state.to_owned(),
        detail,
        local: engine.local,
        focus: engine.focus,
        controlled_by: engine.controlled_by,
        multi_machine_input: engine.multi_machine_input,
        easy_mouse: format!("{:?}", engine.easy_mouse),
        listening: engine.listening.map(|address| address.to_string()),
        edge_switching_unavailable: engine.edge_switching_unavailable,
        capture_unavailable: engine.capture_unavailable,
        peers: engine
            .peers
            .into_iter()
            .map(|peer| MouseBordersPeer {
                name: peer.name,
                connected: peer.connected,
                address: peer.address,
                screen: peer.screen.map(|size| (size.width, size.height)),
                slot: peer.slot,
                last_error: peer.last_error,
            })
            .collect(),
        local_slot: engine.local_slot,
        layout: engine
            .layout
            .into_iter()
            .map(|link| MouseBordersLink {
                from: link.from,
                edge: link.edge,
                to: link.to,
            })
            .collect(),
        pastes: engine
            .pastes
            .into_iter()
            .map(|paste| MouseBordersPaste {
                peer: paste.peer,
                sending: paste.sending,
                files_done: paste.files_done,
                files: paste.files,
                bytes_done: paste.bytes_done,
                bytes: paste.bytes,
                folder: paste.folder,
            })
            .collect(),
        log: engine.log.into_iter().collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn two_machines() -> MouseBordersStatus {
        let mut status = status(ServiceReport {
            state: ServiceState::Running,
            engine: None,
        });

        status.local = "desk".into();
        status.focus = "desk".into();
        status.local_slot = Some(0);
        status.layout = vec![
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
        ];

        status
    }

    #[test]
    fn the_way_home_is_named_only_while_away() {
        let mut status = two_machines();

        assert_eq!(status.way_home(), None);

        status.focus = "laptop".into();

        assert_eq!(
            status.way_home().as_deref(),
            Some(
                "To come back from laptop: push the pointer past the left edge to desk, \
                 or press Ctrl+Alt+1."
            )
        );

        // Without a layout or a slot there is less to say, but never nothing wrong.
        status.layout.clear();
        assert_eq!(
            status.way_home().as_deref(),
            Some("To come back from laptop: press Ctrl+Alt+1.")
        );

        status.local_slot = None;
        assert_eq!(status.way_home(), None);
    }

    #[test]
    fn every_service_state_has_a_stable_name_and_helpful_detail() {
        let name = |state| {
            status(ServiceReport {
                state,
                engine: None,
            })
            .state
        };
        let detail = |state| {
            status(ServiceReport {
                state,
                engine: None,
            })
            .detail
        };

        assert_eq!(name(ServiceState::Disabled), "disabled");
        assert_eq!(name(ServiceState::WaitingForKey), "waiting_for_key");
        assert_eq!(name(ServiceState::Error("x".into())), "error");
        assert_eq!(name(ServiceState::BlockedByPolicy("y".into())), "blocked");
        assert_eq!(name(ServiceState::Running), "running");

        assert!(detail(ServiceState::WaitingForKey).contains("aujar mwb key generate"));
        assert_eq!(detail(ServiceState::Error("boom".into())), "boom");
        assert_eq!(detail(ServiceState::Running), "");
    }

    #[test]
    fn a_paste_reads_as_a_line_with_a_fraction() {
        let paste = MouseBordersPaste {
            peer: "laptop".into(),
            sending: false,
            files_done: 340,
            files: 1_200,
            bytes_done: 2_254_857_830,
            bytes: 4_294_967_296,
            folder: Some("/tmp/x".into()),
        };

        assert_eq!(
            paste.line(),
            "Receiving 340 of 1,200 files from laptop (2.1 of 4.0 GB)"
        );
        assert!((paste.fraction() - 0.525).abs() < 0.01);

        let small = MouseBordersPaste {
            sending: true,
            files_done: 0,
            files: 3,
            bytes_done: 0,
            bytes: 0,
            ..paste
        };

        assert_eq!(small.line(), "Sending 0 of 3 files to laptop (0 of 0 KB)");
        assert_eq!(small.fraction(), 0.0);
        assert_eq!(thousands(1_234_567), "1,234,567");
        assert_eq!(
            scaled(5 * 1024 * 1024 + 1, 10 * 1024 * 1024),
            ("5.0".to_owned(), "MB")
        );
    }

    #[test]
    fn engine_status_is_flattened() {
        let mut engine = Status::stopped();
        engine.running = true;
        engine.local = "desk".into();
        engine.focus = "laptop".into();
        engine.push_log("connected to laptop");

        let dto = status(ServiceReport {
            state: ServiceState::Running,
            engine: Some(engine),
        });

        assert_eq!((dto.local.as_str(), dto.focus.as_str()), ("desk", "laptop"));
        assert_eq!(dto.log, ["connected to laptop"]);
    }
}
