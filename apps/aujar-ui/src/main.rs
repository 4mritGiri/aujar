//! Aujar launcher UI (GPUI): a Spotlight-style search window with PowerToys-style plugins, and
//! settings shown inside it. The launcher itself is `view::launcher`; startup and the
//! windows' lifecycle are in `app`; the daemon connection is in `bridge`.

// A window program on Windows: started from the Start Menu, at login or by double-click it
// must not open a console window, test builds included. The log goes to a file
// (`%LOCALAPPDATA%\Aujar\logs`), and `aujar-ui` started from a terminal stays quiet.
#![cfg_attr(windows, windows_subsystem = "windows")]

// region:    --- Modules

mod app;
mod assets;
mod bridge;
mod clips;
mod code_ink;
mod color_editor;
mod color_picker;
mod formula;
mod ime;
mod keyword;
mod live_page;
mod lookahead;
mod markup;
mod model;
mod news_detail;
mod news_doc;
mod notebook;
mod pdf_pages;
mod pin;
mod qr_view;
mod quote_card;
mod quote_plot;
mod quote_resize;
mod quote_zoom;
mod ruler;
mod secret_parts;
mod settings_view;
mod snip;
mod snip_result;
mod support;
mod text_area;
mod theme;
mod thumbs;
mod view;
mod watermark;
mod weather;
mod window_open;

// endregion: --- Modules

fn main() {
    app::run();
}
