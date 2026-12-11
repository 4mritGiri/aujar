//! The command line: `run`, `autostart`, and the `mwb` commands (clap).

use aujar_mwb_cli::MwbCommand;
use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(
    name = "aujar-mwb",
    version,
    about = "Share one keyboard and mouse between your computers"
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Subcommand)]
pub enum Command {
    /// Run the agent in the foreground.
    Run {
        /// Detach from the console window (Windows) and log to a file. Used by autostart.
        #[arg(long)]
        background: bool,
    },

    /// Start the agent automatically when you log in.
    Autostart {
        #[command(subcommand)]
        action: AutostartAction,
    },

    #[command(flatten)]
    Mwb(MwbCommand),
}

#[derive(Subcommand)]
pub enum AutostartAction {
    /// Start `aujar-mwb` at login.
    Enable,
    /// Stop starting it at login.
    Disable,
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_command_line_is_well_formed() {
        use clap::CommandFactory;

        Cli::command().debug_assert();
    }

    #[test]
    fn every_command_parses() {
        for args in [
            vec!["aujar-mwb", "run"],
            vec!["aujar-mwb", "run", "--background"],
            vec!["aujar-mwb", "status"],
            vec!["aujar-mwb", "pair"],
            vec!["aujar-mwb", "join", "aujar-pair1;row;k"],
            vec!["aujar-mwb", "doctor"],
            vec!["aujar-mwb", "audit", "-n", "5"],
            vec!["aujar-mwb", "autostart", "enable"],
            vec!["aujar-mwb", "switch", "laptop"],
            vec!["aujar-mwb", "send", "laptop", "a.txt"],
        ] {
            assert!(Cli::try_parse_from(&args).is_ok(), "{args:?}");
        }

        assert!(Cli::try_parse_from(["aujar-mwb"]).is_err());
        assert!(Cli::try_parse_from(["aujar-mwb", "nonsense"]).is_err());
    }
}

// endregion: --- Tests
