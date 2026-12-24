//! The picture just taken with the desktop's own screenshot tool (`[snip] overlay`, GNOME by
//! default), in a window to mark it up and use it.
//!
//! The top bar has the window buttons, the file name, undo/redo and the zoom. The mark-up
//! tools (arrow, line, box, ellipse, pen, highlighter, numbered step, text, magnify, hide,
//! crop), the mark size (thin, medium, thick) and the colours are on the left. The side panel has three tabs: OCR Text (the text laid out as it looks), Backdrop
//! (the picture on a gradient with rounded corners and a shadow, as it is copied and saved) and
//! Layers (each mark, to turn off or delete). The bottom bar has Copy, Extract Text,
//! Auto-Redact, Backdrop, Pin and Save, the colour under the pointer, the layers and the size.
//! The picture is already on the clipboard when the window opens, as on Windows, and every
//! edit copies the edited picture again.
//!
//! | Key | Action |
//! |---|---|
//! | 1 to 9, 0, C | the tools, top to bottom; C is Crop (again: put the tool down) |
//! | [ / ] | thinner / thicker marks (and smaller / larger text and steps) |
//! | Ctrl+Z, Ctrl+Shift+Z / Ctrl+Y | undo, redo |
//! | Ctrl+C, Enter | copy the picture as shown |
//! | Ctrl+= / Ctrl+- / Ctrl+0 | zoom in, out, fit (also Ctrl+scroll; scroll moves around) |
//! | T, B, L | the OCR Text, Backdrop and Layers tabs |
//! | F | the backdrop on or off |
//! | R | Auto-Redact (again: undo) |
//! | P | pin it above other windows |
//! | Ctrl+S | save a PNG |
//! | Esc | stop typing / put the tool down / close the panel / close |
//!
//! While typing a text mark, keys type; Enter ends the mark (Shift+Enter: new line).
//!
//! The parts: [`layout`] (sizes, zoom and the window-to-picture mapping), [`drawing`] (marks
//! with the mouse), [`panel`] (the side panel's tabs), [`text_panel`] (OCR Text), [`view`]
//! (the bars and the stage) and [`window`] (its state, and what its buttons and keys do).

// region:    --- Modules

mod drawing;
mod layout;
mod panel;
mod text_panel;
mod view;
mod window;

pub(crate) use window::{edit, open};

// endregion: --- Modules
