//! The launcher window. `launcher_view` holds [`LauncherView`]'s state, its lifecycle, searching
//! and launching; each other file adds one concern as its own `impl LauncherView` block:
//!
//! - `query`: editing the search field (selection, words, undo) and drawing it;
//! - `keys`: keyboard handling in search mode;
//! - `scope`, `chips`: the quick buttons and keywords, and the chips under the field;
//! - `results`, `grid`: a row of the results list, and the tile grid;
//! - `preview`: the preview pane; `item_pane` draws a file's (or an application's) preview and
//!   `file_view` reads its PDF pages and text;
//! - `menu`: the actions menu and the "..." menu;
//! - `nepali_calendar`, `patro_day`, `patro_jump`: the month calendar of a Nepali date
//!   answer, the picked day's events and notes, and going to a BS or AD date;
//! - `tips`, `clip_list`: the empty state, and clipboard history;
//! - `clip_consent`: "Allow Clipboard History?", asked before anything is recorded;
//! - `keep`: Enter on a note or vault result; `secrets`: a login in the preview pane, and the
//!   master password asked before anything secret is shown or copied;
//!   `new_password`: the password generator;
//! - `folders`: browsing folders, and the file manager's actions (Open in File Manager, Trash);
//!   `network_page`: the Files view's Network chip (file servers to connect to);
//! - `confirm`: the red bar that asks before anything is deleted;
//! - `drag`: dragging files out, and moving the window;
//! - `render`: drawing the whole window; `fit`: the results card's height, fitted to them;
//! - `quick`, `resize`, `split`, `settings`: quick settings, resizing, the preview divider and
//!   settings mode.

// region:    --- Modules

mod chips;
mod clip_consent;
mod clip_list;
mod confirm;
mod drag;
mod file_actions;
mod file_view;
mod fit;
mod folders;
mod grid;
mod item_pane;
mod keep;
mod keys;
mod launcher_view;
mod menu;
mod nepali_calendar;
mod network_page;
mod new_password;
mod paging;
mod patro_day;
mod patro_jump;
mod preview;
mod preview_text;
mod query;
mod quick;
mod render;
mod resize;
mod results;
mod scope;
mod secrets;
mod settings;
mod split;
mod tips;

pub use drag::{DRAG_ACTIVE, DragGhost, begin_window_move};
pub use launcher_view::*;

// endregion: --- Modules
