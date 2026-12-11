//! Running a command: parse the command line, then do what it asks.

use crate::agent::run_agent;
use crate::cli::{AutostartAction, Cli, Command};
use anyhow::{Context, Result};
use aujar_mouse_borders::autostart;
use aujar_mwb_cli::{Cli as Context_, ControlTransport};
use clap::Parser;

/// Parse the command line and run the command.
pub async fn run() -> Result<()> {
    match Cli::parse().command {
        Command::Run { background } => run_agent(background).await,

        Command::Autostart { action } => {
            let message = match action {
                AutostartAction::Enable => {
                    autostart::enable(&std::env::current_exe().context("cannot find this program")?)
                }
                AutostartAction::Disable => autostart::disable(),
            }?;

            println!("{message}");

            Ok(())
        }

        Command::Mwb(command) => {
            let transport = ControlTransport::user_default();

            aujar_mwb_cli::run(
                command,
                &Context_ {
                    transport: &transport,
                    program: "aujar-mwb",
                },
            )
            .await
        }
    }
}
