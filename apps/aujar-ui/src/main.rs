//! Aujar launcher UI (GPUI): a Spotlight-style search window with PowerToys-style plugins, and
//! settings shown inside it. The launcher itself is `view::launcher`; startup and the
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
mod lookahead;
mod markup;
mod model;
mod news_detail;
mod news_doc;
mod pdf_pages;
mod pin;
mod quote_card;
mod quote_plot;
mod quote_resize;
mod quote_zoom;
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
