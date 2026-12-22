//! Installing the logger: [`init`] for long-running programs, [`init_cli`] for commands.

use crate::file::{DESKTOP_FILE_BY_DEFAULT, open_log_file};
use crate::filter::{env_filter, logging_requested};
use std::io::IsTerminal;
use std::sync::Mutex;
use tracing_subscriber::fmt;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;

/// For long-running programs (daemon, UI, agent): `info` by default.
///
/// `RUST_LOG` and the variables in the crate documentation change that. Safe to call more than
/// once (tests, a CLI that starts the daemon in-process): only the first call has an effect.
pub fn init(app: &str) {
    setup(app, 0, "info", false);
}

/// Like [`init`], for the desktop programs (daemon and UI): on Windows and macOS, which start
/// them without a terminal, the log also goes to a file unless `AUJAR_LOG_FILE=0`. See
/// [`crate::desktop_log_file_path`].
pub fn init_desktop(app: &str) {
    setup(app, 0, "info", DESKTOP_FILE_BY_DEFAULT);
}

/// Like [`init`], with a verbosity from the command line: 0 = default, 1 = Aujar's debug
/// messages, 2 or more = Aujar's trace messages.
pub fn init_with(app: &str, verbosity: u8) {
    setup(app, verbosity, "info", false);
}

/// For short-lived command-line programs: stays silent (exactly as if this were not called)
/// unless the user asked for logging with `-v`, `RUST_LOG` or one of the variables in the crate
/// documentation, so ordinary command output is never mixed with log lines.
pub fn init_cli(app: &str, verbosity: u8) {
    if verbosity == 0 && !logging_requested() {
        return;
    }

    setup(app, verbosity, "warn", false);
}

fn setup(app: &str, verbosity: u8, base: &str, file_by_default: bool) {
    let filter = env_filter(verbosity, base);

    let stderr = fmt::layer()
        .with_writer(std::io::stderr)
        .with_ansi(std::io::stderr().is_terminal());

    let file = open_log_file(app, file_by_default)
        .map(|file| fmt::layer().with_writer(Mutex::new(file)).with_ansi(false));

    let installed = tracing_subscriber::registry()
        .with(filter)
        .with(stderr)
        .with(file)
        .try_init()
        .is_ok();

    if installed {
        log_panics();
    }
}

/// Send panic messages through `tracing` (and so into the log file), then to the previous hook.
fn log_panics() {
    let previous = std::panic::take_hook();

    std::panic::set_hook(Box::new(move |info| {
        tracing::error!("panic: {info}");

        previous(info);
    }));
}
