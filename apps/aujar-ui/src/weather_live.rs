//! Runs the weather simulation ([`crate::weather_physics`]) in the launcher: one canvas that,
//! every frame, steps the world by the time that really passed, feeds it the window's motion
//! (so moving the window sloshes the water and slumps the snow), paints it, and asks for the
//! next frame.
//!
//! Where the window is on screen is known on X11. GNOME on Wayland does not tell apps where
//! their windows are, so there the weather still falls, gathers and flows, but moving the
//! window does not reach it.

use crate::weather_paint;
use crate::weather_physics::{Motion, World};
use aujar_weather::{Intensity, Sky};
use gpui::{AnyElement, canvas, prelude::*};
use std::cell::RefCell;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::rc::Rc;
use std::time::Instant;

/// The running weather and what it needs between frames.
#[derive(Debug, Default)]
pub(crate) struct LiveWeather {
    key: Option<String>,
    world: Option<World>,
    motion: Motion,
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
        let push = self.motion.sample(origin, dt);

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
            let mut live = live.borrow_mut();

            live.advance(Instant::now(), origin, size);

            if let Some(world) = live.world.as_ref() {
                weather_paint::paint(&world.marks(), bounds, strength, window);
            }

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
}
