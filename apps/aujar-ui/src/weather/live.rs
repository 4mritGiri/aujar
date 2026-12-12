//! Runs the weather simulation ([`super::physics`]) in the launcher: one canvas that,
//! every frame, steps the world by the time that really passed, feeds it the window's motion
//! (so moving the window sloshes the water and slumps the snow), paints it, and asks for the
//! next frame.
//!
//! Where the window is on screen is known on X11. GNOME on Wayland does not tell apps where
//! their windows are (the origin stays at 0, 0), so moving the window cannot reach the weather
//! there. Grabbing the weather does, everywhere: hold the mouse button over it and shake, and
//! the pointer's movement counts as the window's ([`Hand`]).

use super::paint;
use super::physics::{Motion, World};
use aujar_weather::{Intensity, Sky};
use gpui::{
    AnyElement, DispatchPhase, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, canvas,
    prelude::*,
};
use std::cell::RefCell;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::rc::Rc;
use std::time::Instant;

/// A hand shaking the weather: while the mouse button is held over it, the pointer's
/// movement is added to the window's position, as if the window were being shaken.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct Hand {
    /// Everything the hand has moved, added to the window's origin. Only its changes matter,
    /// so it is never reset (a reset would be a jolt).
    offset: (f32, f32),
    /// Where the pointer was last, while the button is held.
    grip: Option<(f32, f32)>,
}

impl Hand {
    pub(crate) fn press(&mut self, at: (f32, f32)) {
        self.grip = Some(at);
    }

    /// The pointer moved to `at`; it moves the weather only while held.
    pub(crate) fn drag(&mut self, at: (f32, f32)) {
        if let Some(grip) = self.grip.replace(at) {
            self.offset.0 += at.0 - grip.0;
            self.offset.1 += at.1 - grip.1;
        } else {
            self.grip = None;
        }
    }

    pub(crate) fn release(&mut self) {
        self.grip = None;
    }

    /// The window's origin as the weather feels it.
    pub(crate) fn moved(&self, origin: (f32, f32)) -> (f32, f32) {
        (origin.0 + self.offset.0, origin.1 + self.offset.1)
    }
}

/// The running weather and what it needs between frames.
#[derive(Debug, Default)]
pub(crate) struct LiveWeather {
    key: Option<String>,
    world: Option<World>,
    motion: Motion,
    hand: Hand,
    last_frame: Option<Instant>,
}

/// Shared by the launcher (which says what weather to show) and its canvas (which runs it).
pub(crate) type SharedWeather = Rc<RefCell<LiveWeather>>;

impl LiveWeather {
    /// Show `sky` (by day or night) at `intensity`, known by `key` (place, sky, intensity). The
    /// same key keeps what has gathered; a different one starts fresh.
    pub(crate) fn show(&mut self, key: &str, sky: Sky, is_day: bool, intensity: Intensity) {
        if self.key.as_deref() == Some(key) {
            return;
        }

        let mut hasher = DefaultHasher::new();

        key.hash(&mut hasher);
        self.key = Some(key.to_owned());
        self.world = World::new(sky, is_day, intensity, hasher.finish());
        self.last_frame = None;
    }

    /// No weather shown: forget it, so it starts fresh next time.
    pub(crate) fn clear(&mut self) {
        *self = Self::default();
    }

    /// Step by the time since the last frame, with the window's top-left at `origin`.
    fn advance(&mut self, now: Instant, origin: (f32, f32), size: (f32, f32)) {
        let dt = self.last_frame.replace(now).map_or(0.0, |last| {
            now.saturating_duration_since(last).as_secs_f32()
        });
        let push = self.motion.sample(self.hand.moved(origin), dt);

        if let Some(world) = self.world.as_mut() {
            world.step(dt, size, push);
        }
    }
}

/// The running weather as a canvas filling its parent; `strength` scales every alpha.
pub(crate) fn live_canvas(live: SharedWeather, strength: f32) -> AnyElement {
    canvas(
        |_bounds, _window, _cx| {},
        move |bounds, (), window, _cx| {
            let screen = window.bounds().origin;
            let origin = (f32::from(screen.x), f32::from(screen.y));
            let size = (f32::from(bounds.size.width), f32::from(bounds.size.height));
            {
                let mut live = live.borrow_mut();

                live.advance(Instant::now(), origin, size);

                if let Some(world) = live.world.as_ref() {
                    paint::paint(&world.marks(), bounds, strength, window);
                }
            }

            // The hand: watched, never consumed, so clicks and drags still do their own thing.
            let at = |position: gpui::Point<gpui::Pixels>| {
                (f32::from(position.x), f32::from(position.y))
            };
            let held = Rc::clone(&live);

            window.on_mouse_event(move |event: &MouseDownEvent, phase, _window, _cx| {
                if phase == DispatchPhase::Bubble
                    && event.button == MouseButton::Left
                    && bounds.contains(&event.position)
                {
                    held.borrow_mut().hand.press(at(event.position));
                }
            });

            let moving = Rc::clone(&live);

            window.on_mouse_event(move |event: &MouseMoveEvent, phase, _window, _cx| {
                if phase == DispatchPhase::Bubble {
                    let mut live = moving.borrow_mut();

                    if event.pressed_button == Some(MouseButton::Left) {
                        live.hand.drag(at(event.position));
                    } else {
                        live.hand.release();
                    }
                }
            });

            let letting_go = Rc::clone(&live);

            window.on_mouse_event(move |event: &MouseUpEvent, phase, _window, _cx| {
                if phase == DispatchPhase::Bubble && event.button == MouseButton::Left {
                    letting_go.borrow_mut().hand.release();
                }
            });

            window.request_animation_frame();
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
    .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn the_same_weather_keeps_what_has_gathered() {
        let mut live = LiveWeather::default();
        let start = Instant::now();

        live.show("Bergen|Rain", Sky::Rain, true, Intensity::Heavy);

        for frame in 0..200 {
            live.advance(
                start + Duration::from_millis(frame * 33),
                (0.0, 0.0),
                (400.0, 300.0),
            );
        }

        let level = |live: &LiveWeather| live.world.as_ref().map_or(0.0, World::water_level);
        let gathered = level(&live);

        assert!(gathered > 0.5);

        live.show("Bergen|Rain", Sky::Rain, true, Intensity::Heavy);
        assert_eq!(level(&live), gathered);

        live.show("Oslo|Snow", Sky::Snow, true, Intensity::Heavy);
        assert_eq!(level(&live), 0.0);

        live.show("Oslo|Clear", Sky::Clear, true, Intensity::Heavy);
        assert!(live.world.is_none());

        live.clear();
        assert!(live.key.is_none());
    }

    #[test]
    fn a_held_drag_moves_the_window_as_the_weather_feels_it() {
        let mut hand = Hand::default();

        hand.press((100.0, 50.0));
        hand.drag((130.0, 40.0));
        hand.drag((160.0, 40.0));

        assert_eq!(hand.moved((0.0, 0.0)), (60.0, -10.0));

        // Letting go keeps where it got to: no jolt back.
        hand.release();
        hand.drag((500.0, 500.0));

        assert_eq!(hand.moved((10.0, 10.0)), (70.0, 0.0));
    }

    #[test]
    fn shaking_by_hand_pushes_the_contents_the_other_way() {
        let mut live = LiveWeather::default();
        let start = Instant::now();
        let frame = std::time::Duration::from_millis(16);

        live.advance(start, (0.0, 0.0), (300.0, 200.0));
        live.hand.press((0.0, 0.0));

        let mut push = (0.0, 0.0);

        for step in 1..=3u32 {
            live.hand.drag((40.0 * step as f32, 0.0));
            push = live
                .motion
                .sample(live.hand.moved((0.0, 0.0)), frame.as_secs_f32());
        }

        // Speeding up to the right presses everything to the left.
        assert!(push.0 < 0.0, "{push:?}");
    }
}
