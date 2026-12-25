//! Running a command: parse the command line, then do what it asks.

use crate::cli::{
    AutostartAction, Cli, ClipboardAction, ColorAction, Command, ExtensionAction, ImageAction,
    NotesAction, RulerAction, ShortcutAction, SnipAction,
};
use crate::clipboard::copy_to_clipboard;
use crate::doctor::{doctor, print_platform_report};
use crate::output::{print_health, print_rename_response};
use crate::socket::resolve_socket;
use crate::{
    adb, awake, backup, gnome_extension, mouse_borders, nepali_date, nexdesk, shortcut, text,
};
use anyhow::Result;
use aujar_ipc::{
    Event, ExecuteRequest, LauncherCommand, RenameRequest, Request, Response, SearchRequest, send,
    subscribe,
};
use clap::{CommandFactory, Parser};
use std::path::PathBuf;

/// Parse the command line and run the command.
/// Send a launcher command to the running UI (through the daemon).
async fn deliver(command: LauncherCommand) -> Result<()> {
    match send(&resolve_socket(), Request::Launcher(command)).await? {
        Response::Delivered { subscribers: 0 } => {
            eprintln!("No launcher UI is running: {}.", aujar_ipc::START_UI);
            eprintln!("Open it at every login: aujar autostart enable");
        }
        Response::Delivered { subscribers } => {
            println!("Delivered to {subscribers} subscriber(s).");
        }
        Response::Error(message) => anyhow::bail!(message),
        other => println!("{other:?}"),
    }

    Ok(())
}

pub async fn run() -> Result<()> {
    // A browser starts it with words of its own.
    let args: Vec<String> = std::env::args_os()
        .skip(1)
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();

    if crate::browser::is_host(&args) {
        return crate::browser::host().await;
    }

    let cli = Cli::parse();

    // Silent unless asked for with -v, RUST_LOG, AUJAR_DEBUG, AUJAR_IPC_TRACE or AUJAR_LOG_FILE,
    // so ordinary command output stays clean.
    aujar_log::init_cli("aujar", cli.verbose);

    match cli.command {
        Command::Platform => print_platform_report(),

        Command::Ping => {
            let response = send(&resolve_socket(), Request::Ping).await?;
            println!("{response:?}");
        }

        Command::Health => {
            let response = send(&resolve_socket(), Request::Health).await?;

            match response {
                Response::Health(health) => print_health(&health),
                other => println!("{other:?}"),
            }
        }

        Command::Windows => {
            let response = send(&resolve_socket(), Request::Windows).await?;
            println!("{response:?}");
        }

        Command::Modules => {
            let response = send(&resolve_socket(), Request::Modules).await?;

            match response {
                Response::Modules(modules) => {
                    for module in modules.modules {
                        println!(
                            "{} {} (api v{}) - {}",
                            module.id, module.version, module.api_version, module.description
                        );
                    }
                }
                Response::Error(message) => anyhow::bail!(message),
                other => println!("{other:?}"),
            }
        }

        Command::Search { query, limit } => {
            let request = Request::Search(SearchRequest {
                query,
                limit: Some(limit),
            });

            match send(&resolve_socket(), request).await? {
                Response::Search(search) => {
                    for hit in search.results {
                        match hit.subtitle {
                            Some(subtitle) => println!(
                                "{:>5}  [{}] {} - {}  ({})",
                                hit.score, hit.kind, hit.title, subtitle, hit.id
                            ),
                            None => println!(
                                "{:>5}  [{}] {}  ({})",
                                hit.score, hit.kind, hit.title, hit.id
                            ),
                        }
                    }
                }
                Response::Error(message) => anyhow::bail!(message),
                other => println!("{other:?}"),
            }
        }

        Command::Run { id } => {
            let request = Request::Execute(ExecuteRequest { id });

            match send(&resolve_socket(), request).await? {
                Response::Executed(done) => match done.pid {
                    Some(pid) => println!("Launched {} (pid {pid})", done.title),
                    None => println!("Launched {}", done.title),
                },
                Response::Error(message) => anyhow::bail!(message),
                other => println!("{other:?}"),
            }
        }

        Command::Launcher { action } => deliver(action.into()).await?,

        Command::Events => {
            let mut stream = subscribe(&resolve_socket()).await?;

            eprintln!("Subscribed. Waiting for events (Ctrl-C to stop).");

            while let Some(event) = stream.recv().await? {
                println!("{event:?}");

                if event == Event::Shutdown {
                    break;
                }
            }
        }

        Command::Completions { shell } => {
            clap_complete::generate(shell, &mut Cli::command(), "aujar", &mut std::io::stdout());
        }

        Command::Doctor { dev } => doctor(dev).await?,

        Command::Setup { auto } => crate::setup::run(auto).await?,

        Command::Autostart { action } => {
            let message = match action {
                AutostartAction::Enable => crate::autostart::enable(),
                AutostartAction::Disable => crate::autostart::disable(),
            }?;

            println!("{message}");
        }

        Command::FocusWindow { id } => {
            aujar_screen::windows::activate(&id).map_err(|error| anyhow::anyhow!(error))?;
        }

        Command::Clipboard {
            action: ClipboardAction::ShortcutInstall { keys },
        } => {
            let keys = keys
                .unwrap_or_else(|| aujar_config::Settings::load_or_default().clipboard.shortcut);

            shortcut::install_clipboard(&keys)?;
        }

        Command::Clipboard {
            action: ClipboardAction::Show,
        } => deliver(LauncherCommand::Clipboard).await?,

        Command::Browser { action } => crate::browser::run(action)?,
        Command::Vault => deliver(LauncherCommand::Vault).await?,
        Command::Notes { action: None } => deliver(LauncherCommand::Notes).await?,
        Command::Notes {
            action: Some(NotesAction::New),
        } => deliver(LauncherCommand::NewNote).await?,
        Command::Notes {
            action: Some(NotesAction::ShortcutInstall { keys }),
        } => {
            let keys =
                keys.unwrap_or_else(|| aujar_config::Settings::load_or_default().notes.shortcut);

            shortcut::install_new_note(&keys)?;
        }
        Command::Notes {
            action: Some(action),
        } => crate::notes::run(action)?,

        Command::GnomeExtension { action } => match action {
            ExtensionAction::Install => gnome_extension::install()?,
            ExtensionAction::Remove => gnome_extension::remove()?,
            ExtensionAction::Status => gnome_extension::status()?,
        },
        Command::Shortcut { action } => match action {
            ShortcutAction::Install { keys } => shortcut::install(&keys)?,
            ShortcutAction::Remove => shortcut::remove()?,
        },

        Command::Text(args) => text::run(args, resolve_socket()).await?,

        Command::Snip {
            action: None,
            delay,
        } => {
            if let Some(seconds) = delay.filter(|seconds| *seconds > 0) {
                eprintln!("Capturing in {seconds} s...");
                tokio::time::sleep(std::time::Duration::from_secs(seconds)).await;
            }

            match send(&resolve_socket(), Request::Launcher(LauncherCommand::Snip)).await? {
                Response::Delivered { subscribers } if subscribers > 0 => {}
                Response::Delivered { .. } => anyhow::bail!(
                    "Aujar Snip draws its overlay in the Aujar UI, which is not running: {}.",
                    aujar_ipc::START_UI
                ),
                Response::Error(message) => anyhow::bail!(message),
                other => println!("{other:?}"),
            }
        }

        Command::Snip {
            action: Some(SnipAction::Allow { revoke }),
            ..
        } => {
            use aujar_text_extractor::permission;

            permission::set(!revoke)?;

            if revoke {
                println!(
                    "Removed: {} must be allowed again before Aujar Snip can freeze the screen.",
                    permission::PORTAL_APP_ID
                );
            } else {
                println!(
                    "Allowed: {} may take screenshots without asking (portal permission store, \
                     table `screenshot`). Undo with `aujar snip allow --revoke`.",
                    permission::PORTAL_APP_ID
                );
            }
        }

        Command::Snip {
            action: Some(SnipAction::ShortcutInstall { keys }),
            ..
        } => {
            let keys =
                keys.unwrap_or_else(|| aujar_config::Settings::load_or_default().snip.shortcut);

            shortcut::install_snip(&keys)?;
        }

        Command::Color { action } => match action {
            ColorAction::Editor => {
                match send(
                    &resolve_socket(),
                    Request::Launcher(LauncherCommand::ColorEditor),
                )
                .await?
                {
                    Response::Delivered { subscribers: 0 } => {
                        anyhow::bail!("the Aujar UI is not running ({})", aujar_ipc::START_UI)
                    }
                    Response::Error(message) => anyhow::bail!(message),
                    _ => {}
                }
            }
            ColorAction::Pick => {
                // The UI shows the picker. Only when nothing is listening, use the desktop's own.
                let delivered = send(
                    &resolve_socket(),
                    Request::Launcher(LauncherCommand::ColorPicker),
                )
                .await;

                if matches!(delivered, Ok(Response::Delivered { subscribers }) if subscribers > 0) {
                    return Ok(());
                }

                match send(&resolve_socket(), Request::PickColor).await? {
                    Response::Color(color) => {
                        let settings = aujar_config::Settings::load_or_default();
                        let picked = aujar_color::Rgb::parse_hex(&color.hex)
                            .unwrap_or(aujar_color::Rgb::new(0, 0, 0));
                        let format = settings.color_picker.formats.iter().find(|format| {
                            format.enabled
                                && format
                                    .name
                                    .eq_ignore_ascii_case(&settings.color_picker.default_format)
                        });
                        let copied = format.map_or_else(
                            || picked.to_hex(),
                            |format| picked.format(&format.pattern),
                        );
                        if let Err(error) = copy_to_clipboard(&copied) {
                            eprintln!("Could not copy color to clipboard: {error}");
                        }
                        println!("{}\n{}\n{}", color.hex, color.rgb, color.hsl);
                    }
                    Response::Error(message) => anyhow::bail!(message),
                    other => println!("{other:?}"),
                }
            }
            ColorAction::Convert { value } => {
                let color = aujar_color::Rgb::parse_hex(&value).ok_or_else(|| {
                    anyhow::anyhow!("`{value}` is not a hex color (try #FF8800 or f80)")
                })?;

                println!(
                    "{}\n{}\n{}",
                    color.to_hex(),
                    color.to_rgb_string(),
                    color.to_hsl_string()
                );
            }
            ColorAction::ShortcutInstall { keys } => {
                shortcut::install_color_picker(&keys)?;
            }
        },

        Command::Image { action } => match action {
            ImageAction::Resize {
                input,
                output,
                width,
                height,
                shrink_only,
            } => {
                let result = aujar_image_resizer::resize(
                    &input,
                    &output,
                    aujar_image_resizer::ResizeOptions {
                        width,
                        height,
                        shrink_only,
                    },
                )?;
                println!(
                    "Resized {} ({}×{}) -> {} ({}×{})",
                    result.input.display(),
                    result.source_width,
                    result.source_height,
                    result.output.display(),
                    result.width,
                    result.height,
                );
            }
        },

        Command::MouseBorders { action } => mouse_borders::run(action, resolve_socket()).await?,

        Command::NexDesk { action } => nexdesk::run(action, resolve_socket()).await?,

        Command::Adb { action } => adb::run(action, resolve_socket()).await?,

        Command::Backup { action } => backup::run(action)?,

        Command::Awake { action, json } => awake::run(action, json, resolve_socket()).await?,

        Command::NepaliDate { action, json } => nepali_date::run(action, json)?,

        Command::Timer { action } => crate::timer::run(action)?,

        Command::Ruler {
            action: Some(RulerAction::ShortcutInstall { keys }),
            ..
        } => {
            let keys = keys.unwrap_or_else(|| {
                aujar_config::Settings::load_or_default()
                    .snip
                    .ruler_shortcut
            });

            shortcut::install_ruler(&keys)?;
        }

        Command::Ruler {
            action: None,
            delay,
        } => {
            if let Some(seconds) = delay.filter(|seconds| (1..=60).contains(seconds)) {
                eprintln!("Measuring in {seconds} s...");
                tokio::time::sleep(std::time::Duration::from_secs(seconds)).await;
            }

            match send(&resolve_socket(), Request::Launcher(LauncherCommand::Ruler)).await? {
                Response::Delivered { subscribers } if subscribers > 0 => {}
                Response::Delivered { .. } => anyhow::bail!(
                    "The Screen Ruler draws in the Aujar UI, which is not running: {}.",
                    aujar_ipc::START_UI
                ),
                Response::Error(message) => anyhow::bail!(message),
                other => println!("{other:?}"),
            }
        }

        Command::Daemon { socket } => {
            let socket_path = socket.unwrap_or_else(resolve_socket);
            run_daemon(socket_path).await?;
        }

        Command::Rename {
            pattern,
            replacement,
            regex,
            apply,
            paths,
        } => {
            let request = Request::Rename(RenameRequest {
                paths,
                pattern,
                replacement,
                regex,
                apply,
            });

            let response = send(&resolve_socket(), request).await?;

            match response {
                Response::Rename(rename_response) => {
                    print_rename_response(&rename_response.plan, rename_response.applied);
                }

                Response::Error(message) => {
                    anyhow::bail!(message);
                }

                other => {
                    println!("{other:?}");
                }
            }
        }
    }

    Ok(())
}

async fn run_daemon(socket: PathBuf) -> Result<()> {
    if let Err(error) = aujar_daemon::run(&socket).await {
        if error
            .downcast_ref::<aujar_daemon::AlreadyRunning>()
            .is_some()
        {
            eprintln!("aujar: {error}");
            std::process::exit(aujar_daemon::EXIT_ALREADY_RUNNING);
        }

        return Err(error);
    }

    Ok(())
}
