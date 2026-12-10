//! The weather card and the weather drawn over the launcher.
//!
//! - `card`: the card pane and its effects, as methods on `LauncherView`;
//! - `scene`: the looping sky (clouds, sun, moon, lightning) as pure marks;
//! - `physics`: the rain and snow simulation stepped every frame;
//! - `live`: runs the simulation in a canvas, reacting to window motion;
//! - `paint`: draws marks with GPUI.

// region:    --- Modules

mod card;
mod live;
mod paint;
mod physics;
mod scene;

pub(crate) use live::SharedWeather;

// endregion: --- Modules
