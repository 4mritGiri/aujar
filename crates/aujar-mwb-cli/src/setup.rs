//! Setting up access to this machine's input devices (`mwb setup`).

use crate::run::{Cli, ask};
use std::io::{BufRead, IsTerminal, Write as _};

use anyhow::Result;
use aujar_mouse_borders::{
    api::MouseBordersRequest,
    permissions::{self, Interaction, Outcome},
};

/// Make this machine's input devices usable, then tell the running service to look again.
pub(crate) async fn setup(cli: &Cli<'_>) -> Result<()> {
    if !permissions::needs_setup() {
        println!("Nothing to set up: this machine's input devices are ready.");

        return Ok(());
    }

    println!("Mouse Borders needs access to this machine's keyboard and mouse devices.");
    println!("This loads the `uinput` module, adds you to the `input` group and allows the");
    println!("devices for this session. It asks for your password once.\n");

    match permissions::setup(Interaction::Terminal)? {
        Outcome::Ready => println!("\nDone: Mouse Borders can use your input devices now."),
        Outcome::NeedsRelogin => println!(
            "\nDone. Log out and back in once so the new group takes effect, then check \
             with `{} status`.",
            cli.program
        ),
    }

    // A running service tried the devices when it started: have it try again. Best effort,
    // since it may simply not be running.
    let _ = ask(cli, MouseBordersRequest::Reload).await;

    Ok(())
}

/// After turning Mouse Borders on from the command line: if the devices are not usable, offer
/// to fix that now. Without a terminal to ask on, only say how.
pub(crate) async fn offer_setup(cli: &Cli<'_>) -> Result<()> {
    if !permissions::needs_setup() {
        return Ok(());
    }

    let interactive = std::io::stdin().is_terminal() && std::io::stdout().is_terminal();

    if !interactive {
        println!(
            "\nThis machine's input devices are not accessible yet. \
             Run `{} setup` once to fix that.",
            cli.program
        );

        return Ok(());
    }

    print!(
        "\nMouse Borders cannot use this machine's keyboard and mouse yet. \
         Set that up now? [Y/n] "
    );
    std::io::stdout().flush().ok();

    let mut answer = String::new();

    std::io::stdin().lock().read_line(&mut answer).ok();

    if matches!(answer.trim().to_lowercase().as_str(), "" | "y" | "yes") {
        println!();

        // A cancelled password prompt is not a failure of pairing: say so and go on.
        if let Err(error) = setup(cli).await {
            println!("Could not set up input access: {error:#}");
            println!("Try again later with `{} setup`.", cli.program);
        }
    } else {
        println!("Skipped. Run `{} setup` when you are ready.", cli.program);
    }

    Ok(())
}
