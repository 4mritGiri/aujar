//! Types shared by every part of Aujar: screen geometry, the platform and desktop session,
//! the daemon's health, and the capabilities a request can need.

// region:    --- Modules

mod capability;
mod geometry;
mod health;
mod ids;
mod platform;

pub use capability::Capability;
pub use geometry::{Position, Rect, Size};
pub use health::Health;
pub use ids::{ModuleId, WindowId};
pub use platform::{DesktopFeature, FeatureSupport, Platform, Session, SupportLevel};

// endregion: --- Modules
