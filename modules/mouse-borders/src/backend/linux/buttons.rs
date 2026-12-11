//! Linux `BTN_*` codes and the neutral mouse buttons.

use crate::input::Button;

/// Linux `BTN_*` codes for the mouse buttons we forward.
const BTN_LEFT: u16 = 0x110;
const BTN_RIGHT: u16 = 0x111;
const BTN_MIDDLE: u16 = 0x112;
const BTN_SIDE: u16 = 0x113;
const BTN_EXTRA: u16 = 0x114;
const BTN_FORWARD: u16 = 0x115;
const BTN_BACK: u16 = 0x116;

/// The neutral button for a Linux `BTN_*` code (`None` for buttons we do not forward).
pub(super) fn button_from_evdev(code: u16) -> Option<Button> {
    match code {
        BTN_LEFT => Some(Button::Left),
        BTN_RIGHT => Some(Button::Right),
        BTN_MIDDLE => Some(Button::Middle),
        // Mice report their thumb buttons as SIDE/EXTRA or as BACK/FORWARD.
        BTN_SIDE | BTN_BACK => Some(Button::Back),
        BTN_EXTRA | BTN_FORWARD => Some(Button::Forward),
        _ => None,
    }
}

pub(super) fn button_to_evdev(button: Button) -> u16 {
    match button {
        Button::Left => BTN_LEFT,
        Button::Right => BTN_RIGHT,
        Button::Middle => BTN_MIDDLE,
        Button::Back => BTN_SIDE,
        Button::Forward => BTN_EXTRA,
    }
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buttons_convert_both_ways() {
        for button in Button::ALL {
            assert_eq!(button_from_evdev(button_to_evdev(button)), Some(button));
        }

        assert_eq!(button_from_evdev(BTN_BACK), Some(Button::Back));
        assert_eq!(button_from_evdev(BTN_FORWARD), Some(Button::Forward));
        // Tool and touch codes are not mouse buttons.
        assert_eq!(button_from_evdev(0x14a), None);
        assert_eq!(button_from_evdev(0x117), None);
    }
}

// endregion: --- Tests
