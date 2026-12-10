//! The wire format: every message is one JSON line in a versioned [`Envelope`].

use crate::contract::{PROTOCOL_VERSION, Request, Response, supports_version, version_mismatch};
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize, de::DeserializeOwned};

/// Wire envelope: every line on the socket is one JSON-encoded `Envelope`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Envelope<T> {
    pub version: u16,
    pub payload: T,
}

/// Serialize `payload` as one protocol line (JSON followed by a newline).
pub fn encode_line<T: Serialize>(payload: T) -> Result<Vec<u8>> {
    encode_line_as(PROTOCOL_VERSION, payload)
}

/// Serialize `payload` as one protocol line in protocol `version` (the daemon answers each
/// client in the version it spoke).
pub fn encode_line_as<T: Serialize>(version: u16, payload: T) -> Result<Vec<u8>> {
    let mut bytes = serde_json::to_vec(&Envelope { version, payload })?;

    bytes.push(b'\n');

    Ok(bytes)
}

/// Only the version of an envelope, read before the payload so a payload from another protocol
/// version is reported as a version mismatch rather than as malformed JSON.
#[derive(Deserialize)]
struct Header {
    version: u16,
}

/// Parse one line from the daemon (a response or an event) and verify the protocol version.
pub fn decode_line<T: DeserializeOwned>(line: &str) -> Result<T> {
    let header: Header = serde_json::from_str(line).context("malformed Aujar IPC message")?;

    if !supports_version(header.version) {
        anyhow::bail!(version_mismatch(header.version, "daemon"));
    }

    let envelope: Envelope<T> = serde_json::from_str(line).with_context(|| {
        "unrecognised Aujar IPC message (is the daemon newer than this program? \
         restart both after upgrading)"
    })?;

    Ok(envelope.payload)
}

/// A request line the daemon read, or why it cannot be served.
#[derive(Debug)]
pub enum Incoming {
    /// Serve `request` and answer in protocol `version`.
    Request { version: u16, request: Request },
    /// Answer `response` (always [`Response::Error`]) in protocol `version`, then close.
    Refused { version: u16, response: Response },
}

impl Incoming {
    /// Decode one request line on the daemon side.
    ///
    /// The refusal is written in the client's own version when the envelope says which one it
    /// is, because [`Response::Error`] reads the same in every version.
    pub fn parse(line: &str) -> Self {
        let version = match serde_json::from_str::<Header>(line) {
            Ok(header) => header.version,
            Err(error) => {
                return Self::Refused {
                    version: PROTOCOL_VERSION,
                    response: Response::Error(format!("malformed request: {error}")),
                };
            }
        };

        if !supports_version(version) {
            return Self::Refused {
                version,
                response: Response::Error(version_mismatch(version, "client")),
            };
        }

        match serde_json::from_str::<Envelope<Request>>(line) {
            Ok(envelope) => Self::Request {
                version,
                request: envelope.payload,
            },
            // Most likely a newer client talking to this daemon: say so instead of hanging up.
            Err(error) => Self::Refused {
                version,
                response: Response::Error(format!(
                    "unrecognised request (is the daemon older than the client? restart it \
                     after upgrading): {error}"
                )),
            },
        }
    }
}

// region:    --- Tests

#[cfg(test)]
#[path = "wire_tests.rs"]
mod tests;

// endregion: --- Tests
