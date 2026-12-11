//! Windows backends: low-level hooks to capture, `SendInput` to inject, `arboard` for the
//! clipboard, `LockWorkStation` to lock.
//!
//! **Not exercised on a real Windows machine yet**: it is type-checked against the Windows
//! target and its decision logic is unit-tested (`backend::winput`), but nobody has run the
//! hooks. Treat it as experimental.
// region:    --- Modules

mod backends;
mod capture;
mod clipboard;
mod desktop;
mod inject;
mod process;

pub use backends::backends;
pub use capture::HookSource;
pub use desktop::{VirtualScreen, WindowsDesktop, WindowsLocker, virtual_screen};
pub use inject::SendInputSink;
pub use process::init_process;

// endregion: --- Modules
