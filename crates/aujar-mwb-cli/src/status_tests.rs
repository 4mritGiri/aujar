use super::*;
use crate::test_support::running;

#[test]
fn running_status_lists_machines_and_what_happened() {
    let text = format_status(&running());

    assert!(text.contains("running as `desk`"), "{text}");
    assert!(text.contains("are on: this machine"));
    assert!(text.contains("#2  laptop  connected  192.168.1.20:15101  1920x1080"));
    assert!(text.contains("#3  tv"));
    assert!(text.contains("not connected (connection refused)"));
    assert!(text.contains("Recent:\n  connected to laptop"));
}

#[test]
fn status_says_who_has_the_keyboard_and_who_controls_this_machine() {
    let mut status = running();
    status.focus = "laptop".into();
    status.controlled_by = Some("laptop".into());
    status.multi_machine_input = true;

    let text = format_status(&status);

    assert!(text.contains("are on: laptop"));
    assert!(text.contains("Controlled by: laptop"));
    assert!(text.contains("Multi-machine input: ON"));
}

#[test]
fn status_shows_the_layout_and_the_way_home() {
    let mut status = running();

    // The keyboard is on the laptop, which sits to the right of this machine.
    status.focus = "laptop".into();

    let text = format_status(&status);

    assert!(text.contains("Screen layout"), "{text}");
    assert!(
        text.contains("desk (this machine): right -> laptop"),
        "{text}"
    );
    assert!(text.contains("laptop: left -> desk"), "{text}");
    assert!(
        text.contains(
            "To come back from laptop: push the pointer past the left edge to desk, or press Ctrl+Alt+1."
        ),
        "{text}"
    );

    // On this machine there is no way home to explain.
    let home = format_status(&running());

    assert!(home.contains("Screen layout"));
    assert!(!home.contains("To come back"));
}

#[test]
fn problems_are_explained_not_hidden() {
    let mut status = running();
    status.edge_switching_unavailable = Some("Wayland does not allow it".into());
    status.capture_unavailable = Some("no permission".into());

    let text = format_status(&status);

    assert!(text.contains("Switching at screen edges is unavailable: Wayland"));
    assert!(text.contains("Capturing this machine's input is unavailable: no permission"));
}

#[test]
fn stopped_states_give_the_next_step() {
    let mut status = running();
    status.state = "waiting_for_key".into();
    status.detail = "run `aujar mwb key generate`".into();
    status.peers.clear();

    let text = format_status(&status);

    assert!(text.starts_with("Mouse Borders: waiting for a security key"));
    assert!(text.contains("aujar mwb key generate"));
    assert!(!text.contains("Other machines"));
}

#[test]
fn only_the_latest_log_lines_are_shown() {
    let mut status = running();
    status.log = (0..20).map(|i| format!("event {i}")).collect();

    let text = format_status(&status);

    assert!(text.contains("event 19") && text.contains("event 12"));
    assert!(!text.contains("event 11"));
}
