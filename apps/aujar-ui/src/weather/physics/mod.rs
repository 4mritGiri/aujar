//! Weather with real physics, over the launcher while a rainy or snowy result is shown.
//!
//! Unlike the looping sky ([`super::scene`]), this is a simulation stepped every frame:
//!
//! - rain and snow fall under gravity against air drag, so each reaches its own terminal
//!   speed (near drops fast, far ones slower, flakes slowest) and is carried by a gusting
//!   wind (rain slants by wind ÷ fall speed); flakes also ride swirling air;
//! - drops splash: a ripple, and droplets thrown up that fall back under gravity;
//! - water gathers along the bottom for as long as the launcher stays open (no time limit,
//!   until the area is nearly full) and flows as shallow water ([`water`]): drops dent it,
//!   and moving the window sloshes it against the sides, where it sprays;
//! - snow gathers into a pile that holds its angle of repose ([`snow`]), slumps when the
//!   window is pushed and throws powder off the top on a hard jolt;
//! - rain beads on the glass and runs down once a bead is heavy enough ([`glass`]);
//! - storms strike lightning.
//!
//! The window's motion reaches everything as an inertial push ([`Motion`]). Everything is
//! plain data: stepping and drawing need no GPU, so the physics is unit-tested.

// region:    --- Modules

mod columns;
mod glass;
mod motion;
mod rng;
mod snow;
mod water;
mod world;

pub(crate) use motion::Motion;
pub(crate) use world::World;

// endregion: --- Modules
