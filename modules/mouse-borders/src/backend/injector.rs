//! Injecting input while remembering what is held down.

use std::collections::BTreeSet;

use aujar_core::{Position, Size};

use super::InputSink;
use crate::{error::Result, input::Button, protocol::InputEvent};

/// Wraps an [`InputSink`] and remembers which keys and buttons it holds down, so control
/// can be taken away without leaving anything stuck.
pub struct Injector {
    sink: Box<dyn InputSink>,
    keys: BTreeSet<u16>,
    buttons: BTreeSet<Button>,
}

impl Injector {
    pub fn new(sink: Box<dyn InputSink>) -> Self {
        Self {
            sink,
            keys: BTreeSet::new(),
            buttons: BTreeSet::new(),
        }
    }

    pub fn apply(&mut self, event: &InputEvent) -> Result<()> {
        match *event {
            InputEvent::PointerAbs { x, y } => self.sink.pointer_abs(Position { x, y }),
            InputEvent::PointerRel { dx, dy } => self.sink.pointer_rel(dx, dy),
            InputEvent::Button { button, pressed } => {
                track(&mut self.buttons, button, pressed);
                self.sink.button(button, pressed)
            }
            InputEvent::Wheel {
                horizontal,
                vertical,
            } => self.sink.wheel(horizontal, vertical),
            InputEvent::Key { key, pressed } => {
                track(&mut self.keys, key, pressed);
                self.sink.key(key, pressed)
            }
        }
    }

    pub fn warp(&mut self, position: Position) -> Result<()> {
        self.sink.pointer_abs(position)
    }

    pub fn nudge(&mut self) -> Result<()> {
        self.sink.nudge()
    }

    pub fn set_screen(&mut self, size: Size) {
        self.sink.set_screen(size);
    }

    /// Release keys that were held on the physical keyboard when it was grabbed. The desktop
    /// saw them go down; this lets it see them go up.
    pub fn release_keys(&mut self, keys: &[u16]) -> Result<()> {
        let mut result = Ok(());

        for &key in keys {
            if let Err(error) = self.sink.key(key, false) {
                result = Err(error);
            }
        }

        result
    }

    /// Release everything this injector pressed.
    pub fn release_all(&mut self) -> Result<()> {
        let mut result = Ok(());

        for key in std::mem::take(&mut self.keys) {
            if let Err(error) = self.sink.key(key, false) {
                result = Err(error);
            }
        }

        for button in std::mem::take(&mut self.buttons) {
            if let Err(error) = self.sink.button(button, false) {
                result = Err(error);
            }
        }

        result
    }
}

fn track<T: Ord>(held: &mut BTreeSet<T>, item: T, pressed: bool) {
    if pressed {
        held.insert(item);
    } else {
        held.remove(&item);
    }
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::memory::MemorySink;

    #[test]
    fn injector_releases_only_what_it_pressed() {
        let (sink, log) = MemorySink::new();
        let mut injector = Injector::new(Box::new(sink));

        injector
            .apply(&InputEvent::Key {
                key: 0x04,
                pressed: true,
            })
            .unwrap();
        injector
            .apply(&InputEvent::Key {
                key: 0x16,
                pressed: true,
            })
            .unwrap();
        injector
            .apply(&InputEvent::Key {
                key: 0x16,
                pressed: false,
            })
            .unwrap();
        injector
            .apply(&InputEvent::Button {
                button: Button::Left,
                pressed: true,
            })
            .unwrap();
        log.clear();

        injector.release_all().unwrap();

        let events = log.take();
        assert_eq!(events.len(), 2, "{events:?}");

        // Nothing left to release the second time.
        injector.release_all().unwrap();
        assert!(log.take().is_empty());
    }

    #[test]
    fn release_keys_lets_the_desktop_see_key_ups() {
        let (sink, log) = MemorySink::new();
        let mut injector = Injector::new(Box::new(sink));

        injector.release_keys(&[0xE0, 0xE1]).unwrap();

        assert_eq!(log.take().len(), 2);
    }
}

// endregion: --- Tests
