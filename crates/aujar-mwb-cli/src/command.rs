//! The `mwb` subcommands and their arguments (clap).

use std::path::PathBuf;

use clap::{Subcommand, ValueEnum};

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum Toggle {
    On,
    Off,
}

impl Toggle {
    pub(crate) fn enabled(self) -> bool {
        matches!(self, Self::On)
    }
}

#[derive(Debug, Subcommand)]
pub enum KeyAction {
    /// Create the security key that pairs your machines.
    Generate {
        /// Replace an existing key (disconnects machines paired with the old one).
        #[arg(long)]
        force: bool,
    },

    /// Print the security key to copy to your other machines.
    Show,

    /// Store the key created on another machine.
    Set {
        /// The key, e.g. `K7QD-2XJP-...` (all 32 characters).
        key: String,

        #[arg(long)]
        force: bool,
    },
}

#[derive(Debug, Subcommand)]
pub enum MwbCommand {
    /// Show whether sharing works, which machines are connected and what happened recently.
    Status,

    /// Print a pairing code: the security key and the layout in one line to paste on your
    /// other machines. Creates the key and adds this machine to the layout if needed.
    Pair,

    /// Join the machines of a pairing code made with `pair` on another machine.
    Join {
        /// The code, starting with `aujar-pair1`.
        code: String,

        /// Replace this machine's security key if it has a different one.
        #[arg(long)]
        force: bool,
    },

    /// Manage the security key.
    Key {
        #[command(subcommand)]
        action: KeyAction,
    },

    /// Give the keyboard and mouse to a machine by name, or `local` for this one.
    Switch { machine: String },

    /// Switch machines by moving the pointer across screen edges.
    EasyMouse {
        #[arg(value_enum)]
        state: Toggle,
    },

    /// Send your keyboard and mouse input to every connected machine at once.
    MultiInput {
        #[arg(value_enum)]
        state: Toggle,
    },

    /// Lock every connected machine (and this one).
    LockAll,

    /// Drop all connections and connect again.
    Reconnect,

    /// Re-read settings and the key now.
    Reload,

    /// Send files (up to 100 MB each) to a connected machine.
    Send {
        machine: String,

        #[arg(required = true)]
        files: Vec<PathBuf>,
    },

    /// Stop copied files on their way to or from other machines.
    Cancel,

    /// Check that this machine is ready, and say how to fix what is not.
    Doctor,

    /// Print a report to paste when something does not work: the desktop session, whether screen
    /// edges and pointer hiding can work here, the checks, the status and the latest log lines.
    Report,

    /// Give your account the keyboard and mouse access Mouse Borders needs (Linux). Asks for
    /// your password once; nothing to do on macOS and Windows.
    Setup {
        /// Ask first, and say nothing when access already works. For installers and scripts.
        #[arg(long)]
        ask: bool,
    },

    /// Show the latest entries of the audit log (connections, control, files, key changes).
    Audit {
        /// How many entries to show.
        #[arg(short = 'n', long, default_value_t = 20)]
        lines: usize,
    },
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pair_and_join_parse_as_commands() {
        use clap::Parser;

        #[derive(Parser)]
        struct Cli {
            #[command(subcommand)]
            action: MwbCommand,
        }

        assert!(matches!(
            Cli::try_parse_from(["x", "pair"]).unwrap().action,
            MwbCommand::Pair
        ));
        assert!(matches!(
            Cli::try_parse_from(["x", "join", "aujar-pair1;row;k", "--force"])
                .unwrap()
                .action,
            MwbCommand::Join { force: true, .. }
        ));
        assert!(Cli::try_parse_from(["x", "join"]).is_err());
    }
}

// endregion: --- Tests
