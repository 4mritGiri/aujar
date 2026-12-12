//! Running an `mwb` command: [`run`], and the requests it sends.

use crate::command::{KeyAction, MwbCommand};
use crate::pairing::{join, pair};
use crate::report::{audit_tail, build_report, doctor_report};
use crate::setup::{offer_setup, setup};
use crate::status::format_status;
use crate::transport::Transport;

use anyhow::{Context, Result, bail};
use aujar_mouse_borders::api::{MouseBordersRequest, MouseBordersResponse};

/// Where the CLI sends requests, and what to call itself in messages.
pub struct Cli<'a> {
    pub transport: &'a dyn Transport,
    /// The command users type, e.g. `aujar mwb` or `aujar-mwb`.
    pub program: &'a str,
}

pub async fn run(command: MwbCommand, cli: &Cli<'_>) -> Result<()> {
    match command {
        MwbCommand::Doctor => doctor_report(),

        MwbCommand::Report => {
            print!("{}", build_report(cli).await);

            Ok(())
        }

        MwbCommand::Setup { ask: true } => offer_setup(cli).await,

        MwbCommand::Setup { ask: false } => setup(cli).await,

        MwbCommand::Audit { lines } => audit_tail(lines),

        MwbCommand::Pair => {
            pair(cli.program)?;

            offer_setup(cli).await
        }

        MwbCommand::Join { code, force } => {
            join(&code, force, cli.program)?;

            offer_setup(cli).await
        }

        MwbCommand::Status => match ask(cli, MouseBordersRequest::Status).await? {
            MouseBordersResponse::Status(status) => {
                print!("{}", format_status(&status));

                Ok(())
            }
            other => bail!("unexpected answer: {other:?}"),
        },

        MwbCommand::Key { action } => key(cli, action).await,

        MwbCommand::Switch { machine } => {
            let machine = (machine != "local").then_some(machine);

            done(cli, MouseBordersRequest::Switch { machine }).await
        }

        MwbCommand::EasyMouse { state } => {
            done(
                cli,
                MouseBordersRequest::SetEasyMouse {
                    enabled: state.enabled(),
                },
            )
            .await
        }

        MwbCommand::MultiInput { state } => {
            done(
                cli,
                MouseBordersRequest::MultiMachineInput {
                    enabled: state.enabled(),
                },
            )
            .await
        }

        MwbCommand::LockAll => done(cli, MouseBordersRequest::LockAll).await,
        MwbCommand::Reconnect => done(cli, MouseBordersRequest::Reconnect).await,
        MwbCommand::Reload => done(cli, MouseBordersRequest::Reload).await,
        MwbCommand::Cancel => done(cli, MouseBordersRequest::CancelPastes).await,

        MwbCommand::Send { machine, files } => {
            // The daemon has its own working directory: send absolute paths.
            let paths = files
                .iter()
                .map(|file| {
                    std::fs::canonicalize(file)
                        .with_context(|| format!("cannot find {}", file.display()))
                        .map(|path| path.display().to_string())
                })
                .collect::<Result<Vec<_>>>()?;

            done(cli, MouseBordersRequest::SendFiles { machine, paths }).await
        }
    }
}

pub(crate) async fn ask(
    cli: &Cli<'_>,
    request: MouseBordersRequest,
) -> Result<MouseBordersResponse> {
    cli.transport.call(request).await
}

async fn done(cli: &Cli<'_>, request: MouseBordersRequest) -> Result<()> {
    match ask(cli, request).await? {
        MouseBordersResponse::Done(message) => {
            println!("{message}");

            Ok(())
        }
        other => bail!("unexpected answer: {other:?}"),
    }
}

async fn key(cli: &Cli<'_>, action: KeyAction) -> Result<()> {
    let program = cli.program;

    match action {
        KeyAction::Generate { force } => {
            let MouseBordersResponse::Key(key) =
                ask(cli, MouseBordersRequest::GenerateKey { force }).await?
            else {
                bail!("the service did not return a key");
            };

            println!("Security key created:\n\n    {key}\n");
            println!("On every other machine run:\n\n    {program} key set {key}\n");
            println!("Keep it private: anyone with the key can connect to your machines.");

            Ok(())
        }

        KeyAction::Show => match ask(cli, MouseBordersRequest::ShowKey).await? {
            MouseBordersResponse::Key(key) => {
                println!("{key}");

                Ok(())
            }
            MouseBordersResponse::NoKey => {
                bail!("there is no security key yet; run `{program} key generate`")
            }
            other => bail!("unexpected answer: {other:?}"),
        },

        KeyAction::Set { key, force } => {
            done(cli, MouseBordersRequest::SetKey { key, force }).await
        }
    }
}
