//! The launcher window: the view itself (`launcher_view`) and the parts of it that live in
//! their own files, each an `impl LauncherView` block for one concern.

// region:    --- Modules

mod launcher_view;
mod quick;
mod resize;
mod settings;
mod split;

pub use launcher_view::*;

// endregion: --- Modules
