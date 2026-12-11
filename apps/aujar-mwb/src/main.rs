//! `aujar-mwb`: the Mouse Borders agent and its command line, for Linux, macOS and Windows.
//!
//! `aujar-mwb run` is the agent: it connects to your other machines and shares the keyboard,
//! mouse, clipboard and files. Every other command (`status`, `pair`, `join`, `doctor`, ...)
//! talks to the running agent over a local control channel, or works on files directly.

// region:    --- Modules

mod agent;
mod app;
mod cli;
mod policy;

// endregion: --- Modules

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    app::run().await
}
