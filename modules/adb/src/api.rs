//! Android (adb) request and response types, shared by the daemon, the CLI and the UI.

use std::time::Duration;

use aujar_runtime::Capability;
use serde::{Deserialize, Serialize};

use crate::{AdbDevice, AdbError, AdbModule, MdnsService, parse};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum AdbRequest {
    /// Is adb installed, which devices are connected, and which phones wait to be paired?
    Status,
    /// Wait for a phone to scan the QR code made from these (see [`crate::QrPairing`]), then
    /// pair and connect. The answer arrives once that is done, fails or times out.
    PairQr {
        service: String,
        password: String,
        /// How long to wait for the phone (at most 10 minutes).
        wait_seconds: u64,
    },
    /// Stop waiting for a QR code to be scanned.
    CancelQr,
    /// Pair with the six-digit code the phone shows, then connect. Without an address, the
    /// one phone showing a pairing code on the network is used.
    PairCode {
        address: Option<String>,
        code: String,
    },
    /// `adb connect <ip:port>` (a phone paired before).
    Connect { address: String },
    /// `adb disconnect` a Wi-Fi device (an address or the name adb shows).
    Disconnect { serial: String },
}

impl AdbRequest {
    /// Capability the daemon must grant before serving this request.
    pub fn required_capability(&self) -> Option<Capability> {
        match self {
            Self::CancelQr => None,
            _ => Some(Capability::ExecuteCommand),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdbStatus {
    pub installed: bool,
    /// Full path of the adb that is used.
    pub path: Option<String>,
    /// `platform-tools 37.0.3-…`.
    pub version: Option<String>,
    pub devices: Vec<AdbDevice>,
    /// Phones on the network showing a pairing code right now.
    pub pairing: Vec<MdnsService>,
    /// Why adb could not be asked, when it is installed but failed.
    pub error: Option<String>,
}

/// The result of pairing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Paired {
    /// Where the phone was paired (its pairing port, not the one to connect to).
    pub address: String,
    /// adb's name for the phone (`adb-<serial>-<random>`), when it said.
    pub guid: Option<String>,
    /// The connected device, once it is ready.
    pub device: Option<AdbDevice>,
    /// What still needs doing, when the phone is paired but not connected.
    pub note: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum AdbResponse {
    Status(AdbStatus),
    Paired(Paired),
    Connected {
        address: String,
        /// adb was connected to it already.
        already: bool,
    },
    Disconnected {
        serial: String,
    },
    /// The QR pairing that was waiting (if any) has stopped.
    Cancelled,
}

/// Serve one request. Errors are user-facing messages.
pub async fn handle(request: AdbRequest, module: &AdbModule) -> Result<AdbResponse, String> {
    let message = |error: AdbError| error.to_string();

    match request {
        AdbRequest::Status => Ok(AdbResponse::Status(module.status().await)),
        AdbRequest::PairQr {
            service,
            password,
            wait_seconds,
        } => module
            .pair_qr(&service, &password, Duration::from_secs(wait_seconds))
            .await
            .map(AdbResponse::Paired)
            .map_err(message),
        AdbRequest::CancelQr => {
            module.cancel_qr();
            Ok(AdbResponse::Cancelled)
        }
        AdbRequest::PairCode { address, code } => {
            let address = address
                .as_deref()
                .map(str::trim)
                .filter(|address| !address.is_empty())
                .map(parse::address)
                .transpose()?;

            module
                .pair_code(address, &code)
                .await
                .map(AdbResponse::Paired)
                .map_err(message)
        }
        AdbRequest::Connect { address } => {
            let address = parse::address(&address)?;

            module
                .connect(address)
                .await
                .map(|already| AdbResponse::Connected {
                    address: address.to_string(),
                    already,
                })
                .map_err(message)
        }
        AdbRequest::Disconnect { serial } => module
            .disconnect(&serial)
            .await
            .map(|()| AdbResponse::Disconnected {
                serial: serial.trim().to_owned(),
            })
            .map_err(message),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn missing() -> AdbModule {
        AdbModule::with_binary(None, Duration::from_millis(10))
    }

    #[test]
    fn only_cancel_needs_no_capability() {
        assert_eq!(AdbRequest::CancelQr.required_capability(), None);
        assert_eq!(
            AdbRequest::Status.required_capability(),
            Some(Capability::ExecuteCommand)
        );
        assert_eq!(
            AdbRequest::Connect {
                address: "1.2.3.4:5".to_owned()
            }
            .required_capability(),
            Some(Capability::ExecuteCommand)
        );
    }

    #[test]
    fn requests_and_responses_round_trip_as_json() {
        let request = AdbRequest::PairCode {
            address: Some("192.168.1.5:37123".to_owned()),
            code: "482913".to_owned(),
        };
        let json = serde_json::to_string(&request).unwrap();
        assert_eq!(serde_json::from_str::<AdbRequest>(&json).unwrap(), request);

        let response = AdbResponse::Connected {
            address: "192.168.1.5:41231".to_owned(),
            already: false,
        };
        let json = serde_json::to_string(&response).unwrap();
        assert_eq!(
            serde_json::from_str::<AdbResponse>(&json).unwrap(),
            response
        );
    }

    #[tokio::test]
    async fn status_reports_a_missing_install() {
        let Ok(AdbResponse::Status(status)) = handle(AdbRequest::Status, &missing()).await else {
            panic!("expected a status");
        };

        assert!(!status.installed);
        assert!(status.devices.is_empty());
    }

    #[tokio::test]
    async fn bad_input_is_refused_before_adb_runs() {
        let error = handle(
            AdbRequest::Connect {
                address: "--help".to_owned(),
            },
            &missing(),
        )
        .await
        .unwrap_err();
        assert!(error.contains("not an IP address"), "{error}");

        let error = handle(
            AdbRequest::PairCode {
                address: None,
                code: "12".to_owned(),
            },
            &missing(),
        )
        .await
        .unwrap_err();
        assert!(error.contains("6 digits"), "{error}");

        let error = handle(
            AdbRequest::PairQr {
                service: "a;b".to_owned(),
                password: "x".to_owned(),
                wait_seconds: 1,
            },
            &missing(),
        )
        .await
        .unwrap_err();
        assert!(error.contains("letters, digits"), "{error}");
    }

    #[tokio::test]
    async fn pairing_without_adb_says_how_to_install_it() {
        let error = handle(
            AdbRequest::PairCode {
                address: Some("192.168.1.5:37123".to_owned()),
                code: "482913".to_owned(),
            },
            &missing(),
        )
        .await
        .unwrap_err();

        assert!(error.contains("adb is not installed"), "{error}");
    }
}
