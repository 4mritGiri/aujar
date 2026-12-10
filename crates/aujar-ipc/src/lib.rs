//! Aujar's IPC: the messages the CLI, the launcher UI and the daemon exchange over a local
//! socket (a Unix socket; a named pipe on Windows), and a client for them.
//!
//! - `contract`: requests, responses, events and the protocol version;
//! - `wire`: one versioned JSON line per message (see `docs/IPC.md`);
//! - `client`: [`send`] a request, or [`subscribe`] to events;
//! - `trace`: debug trace lines that never log message contents.
//!
//! Everything is re-exported at the crate root.

// region:    --- Modules

mod client;
mod contract;
mod trace;
mod wire;

pub use client::*;
pub use contract::*;
pub use trace::*;
pub use wire::*;

// endregion: --- Modules
