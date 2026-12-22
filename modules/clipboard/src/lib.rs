//! Clipboard history: what was copied, newest first, with pinned entries that stay.
//!
//! - [`History`]: the entries, and the rules for adding, pinning, removing and trimming them
//!   ([`Limits`]: how many, how many pictures, for how long);
//! - [`Store`]: the history on disk (`history.json` and an `images/` folder, owner-only), for
//!   "Remember after logout", or a folder of pictures for this session only.
//!
//! No clipboard access here: the UI reads the clipboard and the GNOME Shell extension reports
//! copies; this crate only keeps what they give it.

// region:    --- Modules

mod history;
mod store;
pub mod system;

pub use history::{Entry, History, Limits, MAX_TEXT_CHARS, Picture};
pub use store::{MAX_IMAGE_BYTES, Store, image_name};

// endregion: --- Modules
