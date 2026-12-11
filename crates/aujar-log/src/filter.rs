//! What gets logged: `RUST_LOG`, or Aujar's defaults raised by `-v` and `AUJAR_DEBUG`.

use tracing_subscriber::EnvFilter;
use tracing_subscriber::filter::Directive;

/// The `tracing` target of IPC trace lines. Enable with `RUST_LOG=aujar::ipc=debug` or
/// `AUJAR_IPC_TRACE=1`.
pub const IPC_TARGET: &str = "aujar::ipc";

pub(crate) fn logging_requested() -> bool {
    std::env::var_os("RUST_LOG").is_some()
        || std::env::var_os("AUJAR_LOG_FILE").is_some()
        || env_flag("AUJAR_DEBUG")
        || env_flag("AUJAR_IPC_TRACE")
}

fn env_flag(name: &str) -> bool {
    std::env::var_os(name).is_some_and(|value| !value.is_empty() && value != "0")
}

/// The filter directives used when `RUST_LOG` is not set.
///
/// A target directive matches by prefix, so `aujar=debug` covers `aujar_daemon`,
/// `aujar_mouse_borders` and the rest.
fn default_directives(verbosity: u8, aujar_debug: bool, base: &str) -> String {
    let verbosity = if verbosity == 0 && aujar_debug {
        1
    } else {
        verbosity
    };

    match verbosity {
        0 => base.to_owned(),
        1 => format!("{base},aujar=debug"),
        _ => format!("{base},aujar=trace"),
    }
}

pub(crate) fn env_filter(verbosity: u8, base: &str) -> EnvFilter {
    let mut filter = match EnvFilter::try_from_default_env() {
        Ok(filter) => filter,
        Err(error) => {
            if std::env::var_os("RUST_LOG").is_some() {
                eprintln!("aujar: ignoring invalid RUST_LOG: {error}");
            }

            EnvFilter::new(default_directives(verbosity, env_flag("AUJAR_DEBUG"), base))
        }
    };

    if env_flag("AUJAR_IPC_TRACE") {
        if let Ok(directive) = format!("{IPC_TARGET}=debug").parse::<Directive>() {
            filter = filter.add_directive(directive);
        }
    }

    filter
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_level_is_the_base() {
        assert_eq!(default_directives(0, false, "info"), "info");
        assert_eq!(default_directives(0, false, "warn"), "warn");
    }

    #[test]
    fn verbosity_raises_only_aujars_own_crates() {
        assert_eq!(default_directives(1, false, "warn"), "warn,aujar=debug");
        assert_eq!(default_directives(2, false, "warn"), "warn,aujar=trace");
        assert_eq!(default_directives(5, false, "info"), "info,aujar=trace");
    }

    #[test]
    fn aujar_debug_means_one_v_but_never_lowers_an_explicit_one() {
        assert_eq!(default_directives(0, true, "info"), "info,aujar=debug");
        assert_eq!(default_directives(2, true, "info"), "info,aujar=trace");
    }

    #[test]
    fn the_default_directives_are_valid_filters() {
        for verbosity in 0..=3 {
            for debug in [false, true] {
                let directives = default_directives(verbosity, debug, "info");

                assert!(
                    EnvFilter::try_new(&directives).is_ok(),
                    "{directives} must parse"
                );
            }
        }

        assert!(format!("{IPC_TARGET}=debug").parse::<Directive>().is_ok());
    }
}

// endregion: --- Tests
