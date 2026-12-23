//! `aujar timer ...`: countdown timers that end with a notification (also `timer 5m tea` in
//! the launcher). See [`aujar_launcher::timers`] for how running timers are kept.

use anyhow::{Context, Result, bail};
use aujar_launcher::timers::{self, Timer};
use clap::Subcommand;

#[derive(Debug, Subcommand)]
pub enum TimerAction {
    /// Start a timer and wait for it, e.g. `aujar timer start 5m tea` or `... 1h30m`.
    Start {
        /// How long: `90s`, `5m`, `1h30m`, `1d` (a bare number is minutes; up to 7 days).
        time: String,
        /// What it is for; shown in the notification.
        label: Vec<String>,
        /// Return at once; the timer keeps running in the background.
        #[arg(long)]
        background: bool,
    },

    /// List the running timers with the time left.
    #[command(alias = "ls")]
    List {
        /// Print JSON.
        #[arg(long)]
        json: bool,
    },

    /// Cancel a timer by its id (from `aujar timer list`), or `all`.
    Cancel { id: String },
}

pub fn run(action: TimerAction) -> Result<()> {
    match action {
        TimerAction::Start {
            time,
            label,
            background,
        } => {
            let Some(seconds) = timers::parse_duration(&time) else {
                bail!("`{time}` is not a time: use 90s, 5m, 1h30m or 1d (up to 7 days)");
            };

            let label = label.join(" ");

            if background {
                return start_in_background(&time, &label);
            }

            start(seconds, &label)
        }
        TimerAction::List { json } => {
            let running = timers::list();

            if json {
                println!("{}", serde_json::to_string(&running)?);
            } else if running.is_empty() {
                println!("No timers running. Start one: aujar timer start 5m tea");
            } else {
                let now = timers::now();

                for timer in running {
                    println!(
                        "{}  {:>9} left  {}",
                        timer.id,
                        timers::clock(timer.left(now)),
                        timer.name()
                    );
                }
            }

            Ok(())
        }
        TimerAction::Cancel { id } => match timers::cancel_in(&timers::dir(), &id) {
            0 if id == "all" => {
                println!("No timers running");
                Ok(())
            }
            0 => bail!("no running timer `{id}` (see aujar timer list)"),
            1 => {
                println!("Timer cancelled");
                Ok(())
            }
            count => {
                println!("{count} timers cancelled");
                Ok(())
            }
        },
    }
}

/// Record the timer, wait, then notify (unless it was cancelled).
fn start(seconds: u64, label: &str) -> Result<()> {
    let timer = Timer::new(seconds, label, timers::now());
    let path = timers::save_in(&timers::dir(), &timer)
        .with_context(|| format!("could not record the timer in {}", timers::dir().display()))?;

    if std::io::IsTerminal::is_terminal(&std::io::stdout()) {
        println!(
            "{} set for {} (id {}). Ctrl+C or `aujar timer cancel {}` stops it",
            timer.name(),
            timers::describe(seconds),
            timer.id,
            timer.id
        );
    }

    if !timers::wait(&timer, &path) {
        return Ok(());
    }

    let body = if timer.label.is_empty() {
        format!("{} is up", timers::describe(seconds))
    } else {
        format!("{} timer is up", timers::describe(seconds))
    };

    if !aujar_platform::notify::show(&format!("\u{23f0} {}", timer.name()), &body, true) {
        // Nobody may see this, but it is all that is left.
        println!("\u{7}{}: {body}", timer.name());
    }

    Ok(())
}

/// Run `aujar timer start` again, detached, so this command can return.
fn start_in_background(time: &str, label: &str) -> Result<()> {
    let exe = std::env::current_exe().context("could not find the aujar executable")?;
    let mut command = std::process::Command::new(exe);

    command.args(["timer", "start", time]);

    if !label.is_empty() {
        command.arg(label);
    }

    command
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());

    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;

        command.process_group(0);
    }

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;

        const DETACHED_PROCESS: u32 = 0x0000_0008;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;

        command.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
    }

    command.spawn().context("could not start the timer")?;
    println!("Timer started; `aujar timer list` shows it");

    Ok(())
}
