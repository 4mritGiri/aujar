//! `mwb doctor` and `mwb report`: what is set up, what is running, recent events.

use crate::run::{Cli, ask};
use crate::status::format_status;

use anyhow::{Context, Result, bail};
use aujar_config::Settings;
use aujar_mouse_borders::{
    api::{MouseBordersRequest, MouseBordersResponse},
    audit::{self, AuditRecord},
    doctor,
    keystore::KeyStore,
    report,
};

/// The text of `report`: what this machine looks like, `doctor`'s checks, and the status of the
/// running service (or why it could not be asked).
pub(crate) async fn build_report(cli: &Cli<'_>) -> String {
    let settings = Settings::load_or_default();
    let facts = report::collect(&settings.mouse_borders);
    let checks = doctor::run(&settings.mouse_borders, &KeyStore::user_default());
    let status = match ask(cli, MouseBordersRequest::Status).await {
        Ok(MouseBordersResponse::Status(status)) => Ok(format_status(&status)),
        Ok(other) => Err(format!("unexpected answer: {other:?}")),
        Err(error) => Err(format!("{error:#}")),
    };

    report::format_report(&facts, &checks, &status)
}

pub(crate) fn doctor_report() -> Result<()> {
    let settings = Settings::load_or_default();
    let checks = doctor::run(&settings.mouse_borders, &KeyStore::user_default());

    print!("{}", doctor::format(&checks));

    if doctor::healthy(&checks) {
        Ok(())
    } else {
        bail!("some checks failed: fix them and run this again")
    }
}

pub(crate) fn audit_tail(lines: usize) -> Result<()> {
    let path = audit::user_log_path();
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            println!("No audit log yet ({}).", path.display());

            return Ok(());
        }
        Err(error) => return Err(error).with_context(|| format!("cannot read {}", path.display())),
    };

    let all: Vec<&str> = text.lines().collect();
    let start = all.len().saturating_sub(lines);

    for line in &all[start..] {
        match serde_json::from_str::<AuditRecord>(line) {
            Ok(record) => println!("{}", record.summary()),
            Err(_) => println!("{line}"),
        }
    }

    Ok(())
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::running;
    use crate::transport::Transport;
    use async_trait::async_trait;

    struct Fixed(Result<MouseBordersResponse, String>);

    #[async_trait]
    impl Transport for Fixed {
        async fn call(&self, _request: MouseBordersRequest) -> Result<MouseBordersResponse> {
            match &self.0 {
                Ok(response) => Ok(response.clone()),
                Err(reason) => bail!("{reason}"),
            }
        }
    }

    #[tokio::test]
    async fn the_report_includes_the_running_status() {
        let transport = Fixed(Ok(MouseBordersResponse::Status(Box::new(running()))));
        let cli = Cli {
            transport: &transport,
            program: "aujar mwb",
        };
        let text = build_report(&cli).await;

        assert!(text.contains("== This machine =="), "{text}");
        assert!(text.contains("== Checks =="), "{text}");
        assert!(text.contains("== Status =="), "{text}");
        assert!(text.contains("Screen layout"), "{text}");
        assert!(text.contains("== Recent log =="), "{text}");
    }

    #[tokio::test]
    async fn the_report_still_works_when_the_service_is_not_running() {
        let transport = Fixed(Err("the daemon is not running".into()));
        let cli = Cli {
            transport: &transport,
            program: "aujar mwb",
        };
        let text = build_report(&cli).await;

        assert!(
            text.contains("not available: the daemon is not running"),
            "{text}"
        );
        assert!(
            text.contains("== Checks =="),
            "the checks need no daemon: {text}"
        );
    }
}

// endregion: --- Tests
