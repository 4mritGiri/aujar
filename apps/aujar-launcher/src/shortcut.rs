//! Install a GNOME custom keyboard shortcut that runs `aujar launcher toggle`.
//!
//! This uses GNOME's own settings (`gsettings`), so it needs no portal and no app id,
//! unlike the native `GlobalShortcuts` portal route, which GNOME only offers to
//! applications it can identify.

use anyhow::{Context, Result, bail};
use std::process::Command;

const SCHEMA: &str = "org.gnome.settings-daemon.plugins.media-keys";
const LIST_KEY: &str = "custom-keybindings";
pub(crate) const ENTRY_PATH: &str =
    "/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/aujar/";
pub(crate) const COLOR_ENTRY_PATH: &str =
    "/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/aujar-color/";
const SNIP_ENTRY_PATH: &str =
    "/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/aujar-snip/";
pub(crate) const CLIPBOARD_ENTRY_PATH: &str =
    "/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/aujar-clipboard/";
pub(crate) const NOTE_ENTRY_PATH: &str =
    "/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/aujar-note/";
const TEXT_ENTRY_PATH: &str =
    "/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/aujar-text/";
const RULER_ENTRY_PATH: &str =
    "/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/aujar-ruler/";

/// Default key combination in GNOME's accelerator syntax.
pub const DEFAULT_KEYS: &str = "<Control><Alt>space";

fn gsettings(args: &[&str]) -> Result<String> {
    let output = Command::new("gsettings")
        .args(args)
        .output()
        .context("could not run `gsettings` (is this a GNOME session?)")?;

    if !output.status.success() {
        bail!(
            "`gsettings {}` failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }

    Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

/// Whether GNOME's custom shortcut list has the entry at `path` (one of Aujar's).
pub(crate) fn has_entry(path: &str) -> Result<bool> {
    Ok(parse_list(&gsettings(&["get", SCHEMA, LIST_KEY])?)
        .iter()
        .any(|item| item == path))
}

/// Parse a GVariant string array as printed by `gsettings get`:
/// `['a', 'b']` or `@as []`.
pub fn parse_list(raw: &str) -> Vec<String> {
    let raw = raw.trim().trim_start_matches("@as").trim();
    let inner = raw.trim_start_matches('[').trim_end_matches(']');

    inner
        .split(',')
        .map(|item| item.trim().trim_matches('\'').trim_matches('"'))
        .filter(|item| !item.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Format a string array in the syntax `gsettings set` expects.
pub fn format_list(items: &[String]) -> String {
    if items.is_empty() {
        return "@as []".to_owned();
    }

    let quoted: Vec<String> = items.iter().map(|item| format!("'{item}'")).collect();

    format!("[{}]", quoted.join(", "))
}

fn toggle_command() -> Result<String> {
    let exe = std::env::current_exe().context("could not determine the path of `aujar`")?;
    let exe = exe.display().to_string();

    // GNOME splits the command like a shell; quote paths containing spaces.
    let exe = if exe.contains(char::is_whitespace) {
        format!("'{exe}'")
    } else {
        exe
    };

    Ok(format!("{exe} launcher toggle"))
}

/// Encode a string as a GVariant string literal for `gsettings set`.
/// `gsettings` parses its final argument as a variant, so a command containing
/// spaces must be quoted as a value even though it is passed as one argv item.
fn variant_string(value: &str) -> String {
    format!("\"{}\"", value.replace('\\', "\\\\").replace('"', "\\\""))
}

pub fn install(keys: &str) -> Result<()> {
    let command = toggle_command()?;
    let keys = &gnome_binding(keys)?;

    let mut items = parse_list(&gsettings(&["get", SCHEMA, LIST_KEY])?);

    if !items.iter().any(|item| item == ENTRY_PATH) {
        items.push(ENTRY_PATH.to_owned());
    }

    gsettings(&["set", SCHEMA, LIST_KEY, &format_list(&items)])?;

    let entry = format!("{SCHEMA}.custom-keybinding:{ENTRY_PATH}");

    gsettings(&["set", &entry, "name", "Aujar launcher"])?;
    let command_value = variant_string(&command);
    gsettings(&["set", &entry, "command", &command_value])?;
    gsettings(&["set", &entry, "binding", keys])?;

    println!("Shortcut installed: {keys} runs `{command}`.");
    println!("The launcher UI must be running for it to show anything (see `aujar doctor`).");

    Ok(())
}

/// Install a second GNOME custom shortcut for the screen color picker.
pub fn install_color_picker(keys: &str) -> Result<()> {
    install_tool(COLOR_ENTRY_PATH, "Aujar Color Picker", "color pick", keys)?;
    println!("The color picker shortcut is installed.");
    Ok(())
}

/// Install a GNOME custom shortcut for Text Extractor (`aujar text`).
pub fn install_text_extractor(keys: &str) -> Result<()> {
    install_tool(TEXT_ENTRY_PATH, "Aujar Text Extractor", "text", keys)?;
    println!("Press it, drag over some text, and the text is on the clipboard.");
    Ok(())
}

/// Install a GNOME custom shortcut for the clipboard history (`aujar launcher clipboard`).
pub fn install_clipboard(keys: &str) -> Result<()> {
    install_tool(
        CLIPBOARD_ENTRY_PATH,
        "Aujar Clipboard",
        "launcher clipboard",
        keys,
    )?;
    println!("Press it to see what you copied; Enter copies an entry back.");
    Ok(())
}

/// Install a GNOME custom shortcut for a new note (`aujar notes new`).
pub fn install_new_note(keys: &str) -> Result<()> {
    install_tool(NOTE_ENTRY_PATH, "Aujar New Note", "notes new", keys)?;
    println!("Press it to write a note in a small window of its own.");
    Ok(())
}

/// Install a GNOME custom shortcut for Aujar Snip (`aujar snip`).
pub fn install_snip(keys: &str) -> Result<()> {
    install_tool(SNIP_ENTRY_PATH, "Aujar Snip", "snip", keys)?;
    println!("Press it, drag an area, then Enter to copy, T for its text or Ctrl+S to save.");
    Ok(())
}

/// Install a GNOME custom shortcut for the Screen Ruler (`aujar ruler`).
pub fn install_ruler(keys: &str) -> Result<()> {
    install_tool(RULER_ENTRY_PATH, "Aujar Screen Ruler", "ruler", keys)?;
    println!("Press it, then point at something to measure; click copies, Esc closes.");
    Ok(())
}

/// A GNOME custom shortcut at `path` that runs `aujar <arguments>`.
fn install_tool(path: &str, name: &str, arguments: &str, keys: &str) -> Result<()> {
    let binding = gnome_binding(keys)?;
    let executable = std::env::current_exe().context("could not determine the path of `aujar`")?;
    let executable = executable.display().to_string();
    let command = format!("'{}' {arguments}", executable.replace('\'', "'\\''"));
    let mut items = parse_list(&gsettings(&["get", SCHEMA, LIST_KEY])?);
    if !items.iter().any(|item| item == path) {
        items.push(path.to_owned());
    }
    gsettings(&["set", SCHEMA, LIST_KEY, &format_list(&items)])?;
    let entry = format!("{SCHEMA}.custom-keybinding:{path}");
    gsettings(&["set", &entry, "name", name])?;
    let command_value = variant_string(&command);
    gsettings(&["set", &entry, "command", &command_value])?;
    gsettings(&["set", &entry, "binding", &binding])?;

    let saved_binding = gsettings(&["get", &entry, "binding"])?;
    if !saved_binding.contains(&binding) {
        bail!("GNOME did not save the {name} shortcut: {saved_binding}");
    }

    println!("Shortcut installed: {keys} runs `{command}`.");
    Ok(())
}

/// GNOME's binding for keys written as in the settings (`SUPER+SHIFT+S`, `CTRL+ALT+space`);
/// GNOME's own syntax (`<Super>space`) is passed through.
fn gnome_binding(shortcut: &str) -> Result<String> {
    if shortcut.trim_start().starts_with('<') {
        return Ok(shortcut.trim().to_owned());
    }

    shortcut
        .parse::<aujar_hotkeys::Trigger>()
        .map(|trigger| trigger.gnome())
        .map_err(anyhow::Error::msg)
}

pub fn remove() -> Result<()> {
    let mut items = parse_list(&gsettings(&["get", SCHEMA, LIST_KEY])?);

    items.retain(|item| item != ENTRY_PATH);

    gsettings(&["set", SCHEMA, LIST_KEY, &format_list(&items)])?;

    let entry = format!("{SCHEMA}.custom-keybinding:{ENTRY_PATH}");
    gsettings(&["reset-recursively", &entry])?;

    println!("Aujar shortcut removed.");

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bindings_from_settings_or_gnome_syntax() {
        assert_eq!(
            gnome_binding("SUPER+SHIFT+S").ok().as_deref(),
            Some("<Super><Shift>s")
        );
        assert_eq!(
            gnome_binding("CTRL+ALT+space").ok().as_deref(),
            Some("<Control><Alt>space")
        );
        assert_eq!(
            gnome_binding("<Super>space").ok().as_deref(),
            Some("<Super>space")
        );
        assert!(gnome_binding("S").is_err());
    }

    #[test]
    fn parses_gsettings_lists() {
        assert!(parse_list("@as []").is_empty());
        assert!(parse_list("[]").is_empty());
        assert_eq!(parse_list("['/a/']"), ["/a/"]);
        assert_eq!(parse_list("['/a/', '/b/']"), ["/a/", "/b/"]);
    }

    #[test]
    fn formats_gsettings_lists() {
        assert_eq!(format_list(&[]), "@as []");
        assert_eq!(format_list(&["/a/".into(), "/b/".into()]), "['/a/', '/b/']");
    }

    #[test]
    fn round_trips() {
        let items = vec!["/x/".to_owned(), ENTRY_PATH.to_owned()];

        assert_eq!(parse_list(&format_list(&items)), items);
    }
}
