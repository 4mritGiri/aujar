//! "Open the copied link on the other machine" (`Ctrl+Alt+O`): what counts as a link, and
//! opening one in this machine's browser.
//!
//! Only `http` and `https` links are opened, one line, without spaces or control characters,
//! and the opener is run directly with the link as its only argument (no shell).

use std::process::{Command, Stdio};

use crate::error::{Error, Result};

/// Longest link opened.
pub const MAX_LINK_LEN: usize = 2048;

/// The link in copied text, when the text is one: `https://example.com/a?b=c`.
pub fn web_link(text: &str) -> Option<String> {
    let link = text.trim();
    let lower = link.get(..8).unwrap_or(link).to_ascii_lowercase();
    let scheme_ok = lower.starts_with("https://") || lower.starts_with("http://");

    let host_ok = link
        .split_once("://")
        .map(|(_, rest)| rest.split(['/', '?', '#']).next().unwrap_or(""))
        .is_some_and(|host| !host.is_empty());

    (scheme_ok
        && host_ok
        && link.len() <= MAX_LINK_LEN
        && !link.chars().any(|c| c.is_whitespace() || c.is_control()))
    .then(|| link.to_owned())
}

/// The host of a link, for the audit log (never the whole link).
pub fn host(link: &str) -> String {
    link.split_once("://")
        .map(|(_, rest)| rest.split(['/', '?', '#']).next().unwrap_or(""))
        .map(|host| host.rsplit('@').next().unwrap_or(host).to_owned())
        .unwrap_or_default()
}

/// Open `link` (already checked by [`web_link`]) in the default browser.
pub fn open(link: &str) -> Result<()> {
    let link = web_link(link).ok_or_else(|| Error::Other("not a web link".into()))?;

    #[cfg(target_os = "macos")]
    let mut command = {
        let mut command = Command::new("open");
        command.arg(&link);
        command
    };

    #[cfg(windows)]
    let mut command = {
        let mut command = Command::new("rundll32");
        command.args(["url.dll,FileProtocolHandler", &link]);
        command
    };

    #[cfg(not(any(windows, target_os = "macos")))]
    let mut command = {
        let mut command = Command::new("xdg-open");
        command.arg(&link);
        command
    };

    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|mut child| {
            // Reap it when it exits (the opener hands the link over and quits at once).
            std::thread::spawn(move || child.wait());
        })
        .map_err(|error| Error::Other(format!("cannot open the link: {error}")))
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_web_links_count() {
        assert_eq!(
            web_link("  https://example.com/a?b=c#d \n").as_deref(),
            Some("https://example.com/a?b=c#d")
        );
        assert!(web_link("HTTP://Example.com").is_some());
        assert!(web_link("file:///etc/passwd").is_none());
        assert!(web_link("javascript:alert(1)").is_none());
        assert!(web_link("https://").is_none());
        assert!(web_link("https://a b.com").is_none());
        assert!(web_link("https://a.com\nhttps://b.com").is_none());
        assert!(web_link("see https://a.com").is_none());
        assert!(web_link(&format!("https://a.com/{}", "x".repeat(MAX_LINK_LEN))).is_none());
    }

    #[test]
    fn the_audit_log_gets_the_host_only() {
        assert_eq!(
            host("https://user:pw@example.com:8080/path?q=1"),
            "example.com:8080"
        );
        assert_eq!(host("http://nepalstock.com.np"), "nepalstock.com.np");
        assert_eq!(host("nonsense"), "");
    }
}

// endregion: --- Tests
