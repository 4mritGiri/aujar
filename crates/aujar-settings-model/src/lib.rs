//! The domain model behind Aujar's in-launcher settings (Ctrl+, in the launcher).
//!
//! The launcher shows settings in place of its results: a sidebar of pages grouped into
//! sections, group chips under the search field, a badge with each page's current value, and
//! a content pane. This crate owns every rule of that panel that does not need a window:
//!
//! - [`PageId`] / [`PageMeta`]: the catalog of pages, their [`Group`] and sidebar [`Section`];
//! - [`badge`]: the short value shown beside each page (`980px`, `14/17`, `Subnet`);
//! - [`filter`]: which pages a typed query and a group chip let through, and the best match;
//! - [`Navigator`]: the current page, chip and query, and what Esc and Backspace do;
//! - [`PanelLayout`]: validated sizes the UI lays the panel out with;
//! - [`SliderScale`]: the stepped range behind a slider control;
//! - [`ResizeDrag`]: the launcher size while an edge is dragged, within [`SizeLimits`];
//! - [`SplitDrag`]: the preview pane's width while its divider is dragged, within [`SplitLimits`];
//! - [`QuickSetting`]: settings changed in place from a search result's preview pane.
//!
//! It performs no I/O: settings are passed in, and live values that come from the daemon
//! (Awake's state, saved connections, backup jobs) arrive as a [`LiveStatus`] the caller fills.

mod badge;
mod catalog;
mod error;
pub mod filter;
mod layout;
mod navigator;
mod quick;
mod resize;
mod scale;
mod split;

pub use badge::{AndroidLive, AwakeLive, LiveStatus, badge, short_size};
pub use catalog::{Group, PageId, PageMeta, Section};
pub use error::ModelError;
pub use layout::PanelLayout;
pub use navigator::{BackAction, EscapeAction, Navigator, NavigatorConfig};
pub use quick::QuickSetting;
pub use resize::{LauncherSize, ResizeDrag, ResizeEdge, SizeLimits};
pub use scale::SliderScale;
pub use split::{SplitDrag, SplitLimits};
