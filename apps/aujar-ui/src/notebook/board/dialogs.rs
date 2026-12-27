//! What is asked over the board: help, the palette, the picture to export, a link, a name, a
//! page to embed, and a chart to draw from its words.

use super::{
    BoardUi, Pop, Sheet,
    acts::{Act, DEEDS, Deed, key_text},
};
use crate::{notebook::Notebook, text_area::TextAreaEvent, theme::rounded_px};
use aujar_vault::notes::{board::color, mermaid, shape::is_address};
use gpui::{AnyElement, Context, FontWeight, MouseButton, Window, div, prelude::*, px, rgb, rgba};

/// Rows of the palette drawn at once.
const ROWS: usize = 12;
const CHART: &str = "flowchart TD\n  A[Idea] --> B{Good?}\n  B -->|Yes| C[Build it]\n  B -->|No| A";

type Lines = &'static [(&'static str, &'static [&'static str])];

/// The keys as the help lists them.
const TOOLS: Lines = &[
    ("Hand (panning tool)", &["h"]),
    ("Selection", &["v", "1"]),
    ("Rectangle", &["r", "2"]),
    ("Diamond", &["d", "3"]),
    ("Ellipse", &["o", "4"]),
    ("Arrow", &["a", "5"]),
    ("Line", &["l", "6"]),
    ("Draw", &["p", "7"]),
    ("Text", &["t", "8"]),
    ("Sticky note", &["n"]),
    ("Insert image", &["9"]),
    ("Eraser", &["e", "0"]),
    ("Frame tool", &["f"]),
    ("Laser pointer", &["k"]),
    ("Bucket fill", &["b"]),
    ("Draw to shape", &["shift+x"]),
    ("Pick color from canvas", &["i", "shift+s", "shift+g"]),
    ("Edit line/arrow points", &["ctrl+enter"]),
    ("Edit text/add label", &["enter"]),
    ("Add new line (text)", &["enter", "shift+enter"]),
    ("Finish editing (text)", &["esc", "ctrl+enter"]),
    ("Curved arrow", &["a", "click", "click", "click"]),
    ("Curved line", &["l", "click", "click", "click"]),
    ("Crop image", &["double-click"]),
    ("Finish image cropping", &["enter", "esc"]),
    ("Keep selected tool active", &["q"]),
    ("Prevent arrow binding", &["ctrl"]),
    ("Toggle shape type", &["tab", "shift+tab"]),
];

const VIEW: Lines = &[
    ("Zoom in", &["ctrl++"]),
    ("Zoom out", &["ctrl+-"]),
    ("Reset zoom", &["ctrl+0"]),
    ("Zoom to fit all elements", &["shift+1"]),
    ("Zoom to selection", &["shift+2"]),
    ("Move page up/down", &["pageup", "pagedown"]),
    ("Move page left/right", &["shift+pageup", "shift+pagedown"]),
    ("Zen mode", &["alt+z"]),
    ("Snap to objects", &["alt+s"]),
    ("Toggle grid", &["ctrl+'"]),
    ("View mode", &["alt+r"]),
    ("Toggle light/dark theme", &["alt+shift+d"]),
    ("Canvas & Shape properties", &["alt+/"]),
    ("Find on canvas", &["ctrl+f"]),
    ("Command palette", &["ctrl+/", "ctrl+shift+p"]),
    ("Exit board", &["esc"]),
];

const EDITOR: Lines = &[
    ("Create a flowchart from a generic element", &["ctrl+arrow"]),
    ("Navigate a flowchart", &["alt+arrow"]),
    ("Move canvas", &["space+drag", "wheel+drag"]),
    ("Reset the canvas", &["ctrl+delete"]),
    ("Delete", &["delete"]),
    ("Cut", &["ctrl+x"]),
    ("Copy", &["ctrl+c"]),
    ("Paste", &["ctrl+v"]),
    ("Paste as plaintext", &["ctrl+shift+v"]),
    ("Select all", &["ctrl+a"]),
    ("Add element to selection", &["shift+click"]),
    ("Deep select", &["ctrl+click"]),
    ("Deep select within box", &["ctrl+drag"]),
    ("Copy to clipboard as PNG", &["alt+shift+c"]),
    ("Export image...", &["ctrl+shift+e"]),
    ("Save to...", &["ctrl+shift+s"]),
    ("Copy styles", &["ctrl+alt+c"]),
    ("Paste styles", &["ctrl+alt+v"]),
    ("Send to back", &["ctrl+shift+["]),
    ("Bring to front", &["ctrl+shift+]"]),
    ("Send backward", &["ctrl+["]),
    ("Bring forward", &["ctrl+]"]),
    ("Align top", &["ctrl+shift+up"]),
    ("Align bottom", &["ctrl+shift+down"]),
    ("Align left", &["ctrl+shift+left"]),
    ("Align right", &["ctrl+shift+right"]),
    ("Duplicate", &["ctrl+d", "alt+drag"]),
    ("Lock/unlock selection", &["ctrl+shift+l"]),
    ("Join shapes", &["ctrl+alt+u"]),
    ("Cut the upper shapes out", &["ctrl+alt+s"]),
    ("Keep where shapes meet", &["ctrl+alt+i"]),
    ("Leave out where shapes meet", &["ctrl+alt+x"]),
    ("Remove background", &["ctrl+alt+b"]),
    ("Undo", &["ctrl+z"]),
    ("Redo", &["ctrl+y", "ctrl+shift+z"]),
    ("Group selection", &["ctrl+g"]),
    ("Ungroup selection", &["ctrl+shift+g"]),
    ("Wrap or unwrap selection", &["w"]),
    ("Flip horizontal", &["shift+h"]),
    ("Flip vertical", &["shift+v"]),
    ("Show stroke color picker", &["s"]),
    ("Show background color picker", &["g"]),
    ("Show font picker", &["shift+f"]),
    ("Decrease font size", &["ctrl+shift+<"]),
    ("Increase font size", &["ctrl+shift+>"]),
];

/// What the palette lists for these words.
fn deeds(ui: &BoardUi, needle: &str) -> Vec<Deed> {
    let needle = needle.trim().to_lowercase();
    let mut found: Vec<Deed> = DEEDS
        .iter()
        .filter(|(act, name, ..)| {
            *act != Act::Palette && act.can(ui) && name.to_lowercase().contains(&needle)
        })
        .copied()
        .collect();

    // A name that begins like this first.
    found.sort_by_key(|(_, name, ..)| !name.to_lowercase().starts_with(&needle));
    found
}

/// A web address as it is typed, whole.
fn whole_address(text: &str) -> String {
    let text = text.trim();

    if text.is_empty() || text.contains("://") {
        text.to_owned()
    } else {
        format!("https://{text}")
    }
}

impl Notebook {
    /// Open a dialog; one with a field gets the keyboard.
    pub(super) fn open_sheet(&mut self, sheet: Sheet, window: &mut Window, cx: &mut Context<Self>) {
        let Some(ui) = self.board_mut() else {
            return;
        };

        ui.pop = None;
        ui.ask = None;
        ui.sheet = Some(sheet);

        let field = match sheet {
            Sheet::Help | Sheet::Export => None,
            Sheet::Palette => Some((String::new(), "What to do", false)),
            Sheet::Mermaid => Some((CHART.to_owned(), "flowchart TD ...", true)),
            Sheet::Link => {
                let link = ui
                    .picked
                    .iter()
                    .find_map(|id| ui.board.get(id)?.link())
                    .unwrap_or_default()
                    .to_owned();

                Some((link, "https://", false))
            }
            Sheet::Name => {
                let name = ui.only().map_or("", |frame| frame.name()).to_owned();

                Some((name, "Frame", false))
            }
            Sheet::Embed => Some((String::new(), "https://", false)),
        };

        if sheet == Sheet::Export {
            // The first picture with words waits for the fonts.
            cx.background_executor()
                .spawn(async { crate::thumbs::warm_fonts() })
                .detach();
        }

        match field {
            Some((text, hint, many)) => self.open_field(&text, hint, many, window, cx),
            None => window.focus(&self.focus_handle, cx),
        }

        cx.notify();
    }

    fn close_sheet(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(ui) = self.board_mut() {
            ui.sheet = None;
            ui.pop = None;
            ui.ask = None;
        }

        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    /// Something happened in the field of a menu or a dialog.
    pub(super) fn asked(
        &mut self,
        event: &TextAreaEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((text, ui)) = self
            .board()
            .and_then(|ui| Some((ui.ask.as_ref()?.read(cx).text().to_owned(), ui)))
        else {
            return;
        };
        let palette = ui.sheet == Some(Sheet::Palette);
        let count = if palette { deeds(ui, &text).len() } else { 0 };

        match event {
            TextAreaEvent::Escape => self.close_sheet(window, cx),
            TextAreaEvent::Changed => {
                if let Some(ui) = self.board_mut() {
                    ui.row = 0;
                }
            }
            TextAreaEvent::Step { back } if count > 0 => {
                if let Some(ui) = self.board_mut() {
                    ui.row = (ui.row + if *back { count - 1 } else { 1 }) % count;
                }
            }
            TextAreaEvent::Submit => self.answer(&text, window, cx),
            _ => {}
        }
    }

    /// The field was filled in.
    fn answer(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(ui) = self.board() else {
            return;
        };

        if let Some(pop) = ui.pop {
            if matches!(pop, Pop::Stroke | Pop::Ground | Pop::Paper | Pop::Fade) {
                let name = text.trim();
                let name = if name.len() == 3 || name.len() == 6 {
                    format!("#{}", name.trim_start_matches('#'))
                } else {
                    name.to_owned()
                };

                if color(&name).is_some() {
                    self.set_color(pop, &name, window, cx);
                    self.close_sheet(window, cx);
                } else {
                    self.fail("A color is written like #1971c2");
                }
            }

            return;
        }

        match ui.sheet {
            Some(Sheet::Palette) => {
                let act = deeds(ui, text).get(ui.row).map(|deed| deed.0);

                self.close_sheet(window, cx);

                if let Some(act) = act {
                    self.act(act, window, cx);
                }
            }
            Some(Sheet::Link) => {
                let address = whole_address(text);

                if !address.is_empty() && !is_address(&address) {
                    self.fail("Only web addresses can be linked");
                    return;
                }

                self.link_drawn(&address, cx);
                self.close_sheet(window, cx);
            }
            Some(Sheet::Name) => {
                self.name_frame(text.trim(), cx);
                self.close_sheet(window, cx);
            }
            Some(Sheet::Embed) => {
                let address = whole_address(text);

                if is_address(&address) {
                    self.close_sheet(window, cx);
                    self.put_embed(&address, cx);
                } else {
                    self.fail("This is no web address");
                }
            }
            Some(Sheet::Mermaid) => match mermaid::read(text) {
                Ok(board) => {
                    let at = self.board().map(BoardUi::middle);

                    self.close_sheet(window, cx);
                    self.put_drawn(&board, at, cx);
                    self.refit(window, cx);

                    if let Some(ui) = self.board_mut() {
                        ui.show_picked();
                    }
                }
                Err(error) => self.fail(error),
            },
            _ => {}
        }
    }

    fn link_drawn(&mut self, address: &str, cx: &mut Context<Self>) {
        if let Some(ui) = self.board_mut() {
            ui.remember();

            for id in ui.picked.clone() {
                if let Some(element) = ui.board.get_mut(&id) {
                    element.set_link((!address.is_empty()).then_some(address));
                }
            }

            self.note_changed(cx);
        }
    }

    fn name_frame(&mut self, name: &str, cx: &mut Context<Self>) {
        if let Some(ui) = self.board_mut()
            && let Some(id) = ui.only().map(|frame| frame.id.clone())
        {
            ui.remember();

            if let Some(frame) = ui.board.get_mut(&id) {
                frame.set_name(if name.is_empty() { "Frame" } else { name });
            }

            self.note_changed(cx);
        }
    }

    // ---- Drawing ---------------------------------------------------------------------------

    pub(super) fn sheet(&self, ui: &BoardUi, cx: &mut Context<Self>) -> Option<AnyElement> {
        let sheet = ui.sheet?;
        let stage = ui.stage.get().size;
        let (wide, high) = (
            (f32::from(stage.width) - 32.).max(200.),
            (f32::from(stage.height) - 32.).max(160.),
        );
        let (width, body) = match sheet {
            Sheet::Help => (700., self.help_body(wide)),
            Sheet::Palette => (480., self.palette_body(ui, cx)),
            Sheet::Export => (620., self.export_body(ui, wide, cx)),
            Sheet::Mermaid => (560., self.mermaid_body(ui, cx)),
            Sheet::Link => (
                440.,
                self.one_field(ui, "Leave it empty to take the link away.", "Save", cx),
            ),
            Sheet::Name => (400., self.one_field(ui, "", "Save", cx)),
            Sheet::Embed => (
                440.,
                self.one_field(
                    ui,
                    "The page itself is put on the board. Double-click to use it.",
                    "Insert",
                    cx,
                ),
            ),
        };
        let (title, about) = match sheet {
            Sheet::Help => ("Help", "Keyboard shortcuts"),
            Sheet::Palette => ("Command palette", ""),
            Sheet::Export => ("Export image", ""),
            Sheet::Mermaid => ("Mermaid to Excalidraw", "Flowcharts only"),
            Sheet::Link => ("Link", ""),
            Sheet::Name => ("Name of the frame", ""),
            Sheet::Embed => ("Web embed", ""),
        };
        let look = self.look;

        Some(
            div()
                .absolute()
                .inset_0()
                .occlude()
                .cursor_default()
                .flex()
                .justify_center()
                .when(sheet == Sheet::Palette, |this| {
                    this.items_start().pt(px(56.))
                })
                .when(sheet != Sheet::Palette, gpui::Styled::items_center)
                .bg(rgba(if look.dark { 0x0000_0066 } else { 0x0f17_2a26 }))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, window, cx| {
                        window.prevent_default();
                        cx.stop_propagation();
                        this.close_sheet(window, cx);
                    }),
                )
                .child(
                    self.raised(14.)
                        .w(px(f32::min(width, wide)))
                        .max_h(px(high))
                        .flex()
                        .flex_col()
                        .overflow_hidden()
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .flex_shrink_0()
                                .gap(px(10.))
                                .h(px(46.))
                                .pl_4()
                                .pr(px(10.))
                                .child(
                                    div()
                                        .text_size(px(14.))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .child(title),
                                )
                                .child(self.dim(about).flex_1().min_w_0().truncate())
                                .child(
                                    self.icon_button(
                                        "sheet-close",
                                        "icons/x.svg",
                                        "Close   Esc",
                                        false,
                                    )
                                    .on_click(cx.listener(
                                        |this, _, window, cx| {
                                            this.close_sheet(window, cx);
                                        },
                                    )),
                                ),
                        )
                        .child(body),
                )
                .into_any_element(),
        )
    }

    /// One key on a small plate.
    fn plate(&self, key: &str) -> AnyElement {
        rounded_px(div(), 5.)
            .px(px(5.))
            .py(px(1.))
            .bg(rgba(self.look.fill2))
            .text_size(px(11.))
            .text_color(rgb(self.look.ink2))
            .child(key.to_owned())
            .into_any_element()
    }

    /// The keys of something: each on its plate, `or` between those that do the same.
    fn plates(&self, keys: &[&str]) -> Vec<AnyElement> {
        // Clicks come one after another.
        let steps = keys.contains(&"click");
        let mut plates = Vec::new();

        for (at, keys) in keys.iter().enumerate() {
            if at > 0 && !steps {
                plates.push(self.dim("or").text_size(px(11.)).into_any_element());
            }

            let text = key_text(keys);

            if text.ends_with("++") {
                plates.push(self.plate("Ctrl"));
                plates.push(self.plate("+"));
            } else {
                plates.extend(text.split('+').map(|key| self.plate(key)));
            }
        }

        plates
    }

    fn key_block(&self, title: &'static str, lines: Lines) -> AnyElement {
        let look = self.look;
        let rows = lines.iter().enumerate().map(|(at, (name, keys))| {
            div()
                .flex()
                .items_center()
                .gap(px(4.))
                .min_h(px(28.))
                .px(px(9.))
                .py(px(3.))
                .when(at > 0, |this| {
                    this.border_t_1().border_color(rgba(look.line))
                })
                .child(div().flex_1().min_w_0().text_size(px(12.)).child(*name))
                .children(self.plates(keys))
        });

        div()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .gap(px(6.))
            .child(self.dim(title))
            .child(
                rounded_px(div(), 9.)
                    .border_1()
                    .border_color(rgba(look.line2))
                    .children(rows),
            )
            .into_any_element()
    }

    fn help_body(&self, wide: f32) -> AnyElement {
        // Two columns where there is room for them.
        let two = wide > 560.;

        div()
            .id("board-help")
            .min_h_0()
            .overflow_y_scroll()
            .px_4()
            .pb_4()
            .child(
                div()
                    .flex()
                    .when(!two, gpui::Styled::flex_col)
                    .items_start()
                    .gap_4()
                    .child(
                        div()
                            .when(two, |this| this.flex_1().min_w_0())
                            .when(!two, gpui::Styled::w_full)
                            .flex()
                            .flex_col()
                            .gap_4()
                            .child(self.key_block("Tools", TOOLS))
                            .child(self.key_block("View", VIEW)),
                    )
                    .child(
                        div()
                            .when(two, |this| this.flex_1().min_w_0())
                            .when(!two, gpui::Styled::w_full)
                            .child(self.key_block("Editor", EDITOR)),
                    ),
            )
            .into_any_element()
    }

    fn palette_body(&self, ui: &BoardUi, cx: &mut Context<Self>) -> AnyElement {
        let look = self.look;
        let needle = ui
            .ask
            .as_ref()
            .map(|field| field.read(cx).text().to_owned())
            .unwrap_or_default();
        let found = deeds(ui, &needle);
        let none = found.is_empty();
        // The picked one is always among those drawn.
        let first = (ui.row + 1).saturating_sub(ROWS);
        let rows: Vec<AnyElement> = found
            .into_iter()
            .enumerate()
            .skip(first)
            .take(ROWS)
            .map(|(at, (act, name, icon, keys))| {
                self.menu_row(format!("palette-{act:?}"), Some(icon), name)
                    .when(at == ui.row, |this| this.bg(rgba(look.selected)))
                    .children(
                        keys.first()
                            .map(|keys| self.dim(key_text(keys)).text_size(px(11.))),
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.close_sheet(window, cx);
                        this.act(act, window, cx);
                    }))
                    .into_any_element()
            })
            .collect();

        div()
            .flex()
            .flex_col()
            .px(px(10.))
            .pb(px(10.))
            .gap(px(6.))
            .children(
                ui.ask
                    .clone()
                    .map(|field| div().flex().child(self.boxed(field))),
            )
            .child(div().flex().flex_col().children(rows))
            .when(none, |this| {
                this.child(self.dim("Nothing is called that").px_2())
            })
            .into_any_element()
    }

    fn one_field(
        &self,
        ui: &BoardUi,
        about: &'static str,
        button: &'static str,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        div()
            .flex()
            .flex_col()
            .gap(px(10.))
            .px_4()
            .pb_4()
            .children(
                ui.ask
                    .clone()
                    .map(|field| div().flex().child(self.boxed(field))),
            )
            .when(!about.is_empty(), |this| this.child(self.dim(about)))
            .child(
                div()
                    .flex()
                    .justify_end()
                    .child(self.answer_button(button, cx)),
            )
            .into_any_element()
    }

    fn answer_button(&self, label: &'static str, cx: &mut Context<Self>) -> AnyElement {
        self.button("sheet-done", label, true)
            .on_click(cx.listener(|this, _, window, cx| {
                let text = this
                    .board()
                    .and_then(|ui| ui.ask.as_ref())
                    .map(|field| field.read(cx).text().to_owned());

                if let Some(text) = text {
                    this.answer(&text, window, cx);
                }

                cx.notify();
            }))
            .into_any_element()
    }

    fn mermaid_body(&self, ui: &BoardUi, cx: &mut Context<Self>) -> AnyElement {
        let look = self.look;
        let read = ui
            .ask
            .as_ref()
            .map(|field| mermaid::read(field.read(cx).text()));
        let (sight, error) = match read {
            Some(Ok(board)) => (
                Some(
                    self.miniature(ui, &board.elements, cx)
                        .size_full()
                        .into_any_element(),
                ),
                None,
            ),
            Some(Err(error)) => (None, Some(error)),
            None => (None, None),
        };

        div()
            .flex()
            .flex_col()
            .gap(px(10.))
            .px_4()
            .pb_4()
            .min_h_0()
            .children(ui.ask.clone().map(|field| {
                rounded_px(div(), 8.)
                    .id("mermaid-text")
                    .h(px(150.))
                    .flex_shrink_0()
                    .overflow_y_scroll()
                    .p(px(9.))
                    .border_1()
                    .border_color(rgba(look.line2))
                    .bg(rgba(look.fill))
                    .child(field)
            }))
            .child(
                rounded_px(div(), 8.)
                    .h(px(190.))
                    .flex_shrink_0()
                    .overflow_hidden()
                    .border_1()
                    .border_color(rgba(look.line2))
                    .children(sight)
                    .children(error.map(|error| self.dim(error).p_3().text_color(rgb(look.bad)))),
            )
            .child(
                div()
                    .flex()
                    .justify_end()
                    .child(self.answer_button("Insert", cx)),
            )
            .into_any_element()
    }

    fn export_body(&self, ui: &BoardUi, wide: f32, cx: &mut Context<Self>) -> AnyElement {
        type Set = fn(&mut super::Export);

        let look = self.look;
        let export = ui.export;
        let switch =
            |id: &'static str, name: &'static str, on: bool, set: Set, cx: &mut Context<Self>| {
                div()
                    .flex()
                    .items_center()
                    .h(px(32.))
                    .text_size(px(13.))
                    .child(div().flex_1().child(name))
                    .child(
                        self.chip(id, on, if on { "On" } else { "Off" })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(ui) = this.board_mut() {
                                    set(&mut ui.export);
                                }

                                cx.notify();
                            })),
                    )
            };
        let scales = [1_u8, 2, 3].map(|scale| {
            self.chip(
                format!("scale-{scale}"),
                export.scale == scale,
                format!("{scale}×"),
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                if let Some(ui) = this.board_mut() {
                    ui.export.scale = scale;
                }

                cx.notify();
            }))
        });
        let elements = if export.only {
            ui.board.copy(&ui.board.with_frames(&ui.picked))
        } else {
            ui.board.elements.clone()
        };
        // Shown in this window's theme; the file is in the one chosen.
        let ground = if export.dark == look.dark {
            self.board_paper(ui)
        } else if export.dark {
            0x000b_0d11
        } else {
            0x00ff_ffff
        };
        let sight = rounded_px(div(), 9.)
            .h(px(230.))
            .when(wide > 520., |this| this.flex_1().min_w_0())
            .when(wide <= 520., gpui::Styled::w_full)
            .overflow_hidden()
            .border_1()
            .border_color(rgba(look.line2))
            .when(export.paper, |this| this.bg(rgb(ground)))
            .child(
                self.miniature_in(ui, &elements, export.dark, cx)
                    .size_full(),
            );

        div()
            .flex()
            .flex_col()
            .gap_3()
            .px_4()
            .pb_4()
            .child(
                div()
                    .flex()
                    .when(wide <= 520., gpui::Styled::flex_col)
                    .gap_4()
                    .child(sight)
                    .child(
                        div()
                            .w(px(200.))
                            .flex_shrink_0()
                            .flex()
                            .flex_col()
                            .when(!ui.picked.is_empty(), |this| {
                                this.child(switch(
                                    "export-only",
                                    "Only selected",
                                    export.only,
                                    |export| export.only = !export.only,
                                    cx,
                                ))
                            })
                            .child(switch(
                                "export-paper",
                                "Background",
                                export.paper,
                                |export| export.paper = !export.paper,
                                cx,
                            ))
                            .child(switch(
                                "export-dark",
                                "Dark mode",
                                export.dark,
                                |export| export.dark = !export.dark,
                                cx,
                            ))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .h(px(32.))
                                    .text_size(px(13.))
                                    .child(div().flex_1().child("Scale"))
                                    .children(scales),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .justify_end()
                    .gap_2()
                    .child(
                        self.button("export-copy", "Copy to clipboard", false)
                            .on_click(cx.listener(|this, _, _, cx| this.copy_picture(cx))),
                    )
                    .child(
                        self.button("export-svg", "SVG", false)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.export_board(false, cx);
                                this.close_sheet(window, cx);
                            })),
                    )
                    .child(self.button("export-png", "PNG", true).on_click(cx.listener(
                        |this, _, window, cx| {
                            this.export_board(true, cx);
                            this.close_sheet(window, cx);
                        },
                    ))),
            )
            .into_any_element()
    }

    /// Save the picture of the board, with dots or as a drawing.
    fn export_board(&mut self, dots: bool, cx: &mut Context<Self>) {
        let scale = self.board().map_or(2, |ui| ui.export.scale);
        let Some(svg) = self.svg(cx) else {
            self.fail("There is nothing on the board yet");
            return;
        };
        let name = self.board_file_name(if dots { "png" } else { "svg" }, cx);

        self.save_as(
            name,
            move || {
                if dots {
                    crate::thumbs::svg_to_png(&svg, f32::from(scale))
                        .ok_or_else(|| "the board could not be made into a picture".to_owned())
                } else {
                    Ok(svg.into_bytes())
                }
            },
            cx,
        );
    }
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_are_made_whole() {
        assert_eq!(whole_address(" quiet.md "), "https://quiet.md");
        assert_eq!(whole_address("http://a.b"), "http://a.b");
        assert_eq!(whole_address(" "), "");
    }

    #[test]
    fn the_palette_finds_what_begins_like_it_first() {
        let ui = BoardUi::parse("").unwrap();
        let names: Vec<&str> = deeds(&ui, "tex").iter().map(|deed| deed.1).collect();

        assert_eq!(names.first(), Some(&"Text"));
        assert!(deeds(&ui, "zzz").is_empty());
        // Nothing is picked: what needs that is not offered.
        assert!(!deeds(&ui, "").iter().any(|deed| deed.0 == Act::Delete));
    }

    #[test]
    fn the_help_says_what_the_keys_do() {
        // Where the help and the table have the same name they have the same keys.
        for (name, keys) in TOOLS.iter().chain(VIEW).chain(EDITOR) {
            if let Some((.., own)) = DEEDS.iter().find(|deed| deed.1 == *name)
                && !name.contains("font size")
                && !keys[0].ends_with("arrow")
            {
                assert!(own.contains(&keys[0]), "{name}");
            }
        }
    }

    #[test]
    fn the_first_chart_can_be_drawn() {
        assert!(mermaid::read(CHART).is_ok());
    }
}

// endregion: --- Tests
