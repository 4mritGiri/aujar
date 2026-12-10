//! Aujar launcher UI (GPUI): a Spotlight-style search window with PowerToys-style plugins, and
//! settings shown inside it. The launcher itself is `view::launcher_view`; startup and the
//! windows' lifecycle are in `app`; the daemon connection is in `bridge`.

// region:    --- Modules

mod app;
mod assets;
mod bridge;
mod clips;
mod color_editor;
mod color_picker;
mod ime;
mod keyword;
mod launcher_quick;
mod launcher_resize;
mod launcher_settings;
mod launcher_split;
mod lookahead;
mod markup;
mod model;
mod pin;
mod quote_card;
mod settings_view;
mod snip;
mod snip_result;
mod support;
mod theme;
mod thumbs;
mod view;
mod weather;
mod window_open;

// endregion: --- Modules

fn main() {
    app::run();
}
