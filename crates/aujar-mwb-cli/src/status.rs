//! `mwb status` for people: the machines, the layout and what happened.

use std::fmt::Write as _;

use aujar_mouse_borders::api::MouseBordersStatus;

/// Which way each machine's pointer goes, and how to get back from where the keyboard is.
fn format_layout(status: &MouseBordersStatus) -> String {
    let mut out = String::new();

    if status.layout.is_empty() {
        return out;
    }

    let _ = writeln!(
        out,
        "\nScreen layout (push the pointer past an edge to go that way):"
    );

    let mut machines: Vec<&str> = Vec::new();

    for link in &status.layout {
        if !machines.contains(&link.from.as_str()) {
            machines.push(&link.from);
        }
    }

    for machine in machines {
        let ways = status
            .layout
            .iter()
            .filter(|link| link.from == machine)
            .map(|link| format!("{} -> {}", link.edge, link.to))
            .collect::<Vec<_>>()
            .join(", ");
        let you = if machine == status.local {
            " (this machine)"
        } else {
            ""
        };

        let _ = writeln!(out, "  {machine}{you}: {ways}");
    }

    // On another machine: the way home, by pointer and by shortcut.
    if let Some(way) = status.way_home() {
        let _ = writeln!(out, "{way}");
    }

    out
}

/// Human-readable status.
pub fn format_status(status: &MouseBordersStatus) -> String {
    let mut out = String::new();

    match status.state.as_str() {
        "running" => {
            let _ = writeln!(out, "Mouse Borders: running as `{}`", status.local);

            if let Some(address) = &status.listening {
                let _ = writeln!(out, "Listening on:  {address}");
            }

            let holder = if status.focus == status.local {
                "this machine".to_owned()
            } else {
                status.focus.clone()
            };
            let _ = writeln!(out, "Keyboard and mouse are on: {holder}");

            if let Some(controller) = &status.controlled_by {
                let _ = writeln!(out, "Controlled by: {controller}");
            }

            let _ = writeln!(out, "Switching with the mouse: {}", status.easy_mouse);

            if status.multi_machine_input {
                let _ = writeln!(out, "Multi-machine input: ON (input goes to every machine)");
            }

            out.push_str(&format_layout(status));
        }
        state => {
            let label = match state {
                "disabled" => "off",
                "waiting_for_key" => "waiting for a security key",
                "blocked" => "blocked by policy",
                _ => "not working",
            };
            let _ = writeln!(out, "Mouse Borders: {label}");

            if !status.detail.is_empty() {
                let _ = writeln!(out, "  {}", status.detail);
            }
        }
    }

    if !status.peers.is_empty() {
        let _ = writeln!(out, "\nOther machines:");

        let width = status
            .peers
            .iter()
            .map(|peer| peer.name.len())
            .max()
            .unwrap_or(0);

        for peer in &status.peers {
            let slot = peer
                .slot
                .map_or_else(String::new, |slot| format!("#{}", slot + 1));
            let state = if peer.connected {
                let screen = peer
                    .screen
                    .map_or_else(String::new, |(w, h)| format!("  {w}x{h}"));
                let address = peer.address.as_deref().unwrap_or("");

                format!("connected  {address}{screen}")
            } else {
                match &peer.last_error {
                    Some(error) => format!("not connected ({error})"),
                    None => "not connected".to_owned(),
                }
            };

            let _ = writeln!(out, "  {slot:<3} {:<width$}  {state}", peer.name);
        }
    }

    for (label, problem) in [
        (
            "Switching at screen edges",
            &status.edge_switching_unavailable,
        ),
        (
            "Capturing this machine's input",
            &status.capture_unavailable,
        ),
    ] {
        if let Some(problem) = problem {
            let _ = writeln!(out, "\n{label} is unavailable: {problem}");
        }
    }

    if !status.pastes.is_empty() {
        let _ = writeln!(out, "\nCopied files on their way:");

        for paste in &status.pastes {
            let _ = writeln!(out, "  {}", paste.line());

            if let Some(folder) = &paste.folder {
                let _ = writeln!(out, "    into {folder}");
            }
        }

        let _ = writeln!(out, "  Stop them with `aujar mwb cancel`.");
    }

    if !status.log.is_empty() {
        let _ = writeln!(out, "\nRecent:");

        for line in status.log.iter().rev().take(8).rev() {
            let _ = writeln!(out, "  {line}");
        }
    }

    out
}

// region:    --- Tests

#[cfg(test)]
#[path = "status_tests.rs"]
mod tests;

// endregion: --- Tests
