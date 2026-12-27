//! What lies around the board: the tools, the menus, how things look, zoom and undo.

use super::{
    BoardUi, Hold, Pop, Tool,
    acts::{Act, deed, key_text, keys_of},
    combine::Mix,
    family,
    retouch::Retouch,
};
use crate::{notebook::Notebook, theme::rounded_px};
use aujar_vault::notes::{
    arrange::{Edge, Face, Side},
    board::{Element, color, shown},
    design::{Brush, Figure},
};
use gpui::{
    AnyElement, Context, Focusable, FontWeight, MouseButton, MouseDownEvent, SharedString, Window,
    canvas, div, prelude::*, px, rgb, rgba,
};

const TOOLS: [Tool; 11] = [
    Tool::Hand,
    Tool::Select,
    Tool::Rectangle,
    Tool::Diamond,
    Tool::Ellipse,
    Tool::Arrow,
    Tool::Line,
    Tool::Draw,
    Tool::Text,
    Tool::Sticky,
    Tool::Eraser,
];

const STROKES: [&str; 5] = ["#1e1e1e", "#e03131", "#2f9e44", "#1971c2", "#f08c00"];
const GROUNDS: [&str; 5] = ["transparent", "#ffc9c9", "#b2f2bb", "#a5d8ff", "#ffec99"];
const PAPERS: [&str; 5] = ["#ffffff", "#f8f9fa", "#f5faff", "#fffce8", "#fdf8f6"];
/// All that is offered, from light to dark.
const COLORS: [[&str; 5]; 10] = [
    ["#ffffff", "#e9ecef", "#adb5bd", "#495057", "#1e1e1e"],
    ["#ffe3e3", "#ffc9c9", "#ff8787", "#fa5252", "#e03131"],
    ["#ffdeeb", "#fcc2d7", "#f783ac", "#e64980", "#c2255c"],
    ["#f3d9fa", "#eebefa", "#da77f2", "#be4bdb", "#9c36b5"],
    ["#e5dbff", "#d0bfff", "#9775fa", "#7950f2", "#6741d9"],
    ["#d0ebff", "#a5d8ff", "#4dabf7", "#228be6", "#1971c2"],
    ["#c3fae8", "#96f2d7", "#38d9a9", "#12b886", "#099268"],
    ["#d3f9d8", "#b2f2bb", "#69db7c", "#40c057", "#2f9e44"],
    ["#fff3bf", "#ffec99", "#ffd43b", "#fab005", "#f08c00"],
    ["#ffe8cc", "#ffd8a8", "#ffa94d", "#fd7e14", "#e8590c"],
];
/// Small, medium, large and very large words.
const SIZES: [(&str, &str, f64); 4] = [
    ("S", "Small", 16.),
    ("M", "Medium", 20.),
    ("L", "Large", 28.),
    ("XL", "Very large", 36.),
];
/// How wide the panel at the left is, and the typefaces listed at once.
const PANEL: f32 = 204.;
const FONTS: usize = 40;

type Change = Box<dyn Fn(&mut Element)>;
/// A figure and how many corners it has.
type Cornered = (Figure, u32);

/// A choice in a row of them.
struct Choice {
    icon: &'static str,
    /// Written, in place of the icon.
    text: &'static str,
    tip: &'static str,
    on: bool,
    change: Change,
}

fn choice(
    icon: &'static str,
    tip: &'static str,
    on: bool,
    change: impl Fn(&mut Element) + 'static,
) -> Choice {
    Choice {
        icon,
        text: "",
        tip,
        on,
        change: Box::new(change),
    }
}

/// Whether `element` is words, or how new ones look.
fn is_words(element: &Element) -> bool {
    element.kind == "text" || element.kind.is_empty()
}

/// Which of the looks what is picked has, or what the tool makes.
#[derive(Default)]
struct Looks {
    stroke: bool,
    ground: bool,
    line: bool,
    rough: bool,
    edges: bool,
    words: bool,
    /// Words in a shape, which stand high or low in it.
    level: bool,
    figure: bool,
    brush: bool,
    picture: bool,
}

impl BoardUi {
    fn looks(&self) -> Looks {
        let mut looks = Looks::default();

        for id in &self.picked {
            let Some(element) = self.board.get(id) else {
                continue;
            };
            let kind = element.kind.as_str();
            let sticky = element.made().is_some();
            let shape = element.is_shape();
            let line = matches!(kind, "line" | "arrow");
            let page = matches!(kind, "embeddable" | "iframe");
            let label = self.board.label(id).is_some();

            looks.stroke |= !matches!(kind, "image" | "frame") && !page;
            looks.ground |= element.is_solid();
            looks.figure |= kind == "line" && element.figure().is_some();
            looks.brush |= kind == "freedraw";
            looks.picture |= element.file().is_some();
            looks.line |= (shape && !sticky) || element.is_line();
            looks.rough |= shape || line;
            looks.edges |= (shape && kind != "ellipse") || line || kind == "image";
            looks.words |= kind == "text" || label || sticky;
            looks.level |= shape && (label || sticky);
        }

        if self.picked.is_empty() {
            let shape = matches!(
                self.tool,
                Tool::Rectangle | Tool::Diamond | Tool::Ellipse | Tool::Shape | Tool::Figure
            );
            let line = matches!(self.tool, Tool::Arrow | Tool::Line);

            looks = Looks {
                stroke: shape || line || matches!(self.tool, Tool::Draw | Tool::Text),
                ground: shape || self.tool == Tool::Bucket,
                line: shape || line || self.tool == Tool::Draw,
                rough: shape || line,
                edges: (shape && !matches!(self.tool, Tool::Ellipse | Tool::Figure)) || line,
                words: self.tool == Tool::Text,
                figure: self.tool == Tool::Figure,
                brush: self.tool == Tool::Draw,
                ..Looks::default()
            };
        }

        looks
    }

    /// What the panel shows the look of, and the words of it.
    fn shown(&self) -> (&Element, &Element) {
        let first = self.picked.first().and_then(|id| self.board.get(id));
        let words = first.map(|first| {
            if first.kind == "text" {
                first
            } else {
                self.board.label(&first.id).unwrap_or(&self.style)
            }
        });

        (first.unwrap_or(&self.style), words.unwrap_or(&self.style))
    }
}

impl Notebook {
    /// A box that floats over the board: clicks in it are not for what is under it.
    pub(super) fn floating(&self, radius: f32) -> gpui::Div {
        self.raised(radius)
            .shadow(self.soft_shadow())
            .absolute()
            .occlude()
            .cursor_default()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
    }

    /// A light one: nothing dark lies on the board.
    fn soft_shadow(&self) -> Vec<gpui::BoxShadow> {
        vec![gpui::BoxShadow {
            color: rgba(if self.look.dark {
                0x0000_0066
            } else {
                0x0f17_2a1a
            })
            .into(),
            offset: gpui::point(px(0.), px(2.)),
            blur_radius: px(10.),
            spread_radius: px(-2.),
            inset: false,
        }]
    }

    /// Everything over the board.
    pub(super) fn around(
        &self,
        ui: &BoardUi,
        view: bool,
        fixed: bool,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let mut parts = Vec::new();
        let prefs = self.settings.notes.board;

        if !view {
            parts.push(self.tools(ui, cx));
        }

        if view || ui.zen {
            if !fixed {
                parts.push(self.leave_mode(ui, cx));
            }
        } else {
            parts.extend(self.style_panel(ui, cx));
        }

        if !ui.zen {
            parts.push(
                self.floating(9.)
                    .left(px(12.))
                    .top(px(12.))
                    .p(px(3.))
                    .child(
                        self.icon_button(
                            "board-menu",
                            "icons/menu.svg",
                            "Menu",
                            matches!(ui.pop, Some(Pop::Main { .. })),
                        )
                        .on_click(cx.listener(|this, _, window, cx| {
                            let open = matches!(
                                this.board().and_then(|ui| ui.pop),
                                Some(Pop::Main { .. })
                            );

                            this.set_pop((!open).then_some(Pop::Main { prefs: false }));
                            window.focus(&this.focus_handle, cx);
                            cx.notify();
                        })),
                    )
                    .into_any_element(),
            );
            parts.push(
                self.floating(9.)
                    .right(px(12.))
                    .top(px(12.))
                    .p(px(3.))
                    .child(
                        self.icon_button(
                            "board-shelf",
                            "icons/panel-right.svg",
                            "Library and search",
                            ui.shelf.is_some(),
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            let open = this.board().is_some_and(|ui| ui.shelf.is_some());

                            if open {
                                if let Some(ui) = this.board_mut() {
                                    ui.shelf = None;
                                }
                            } else {
                                this.open_library(cx);
                            }

                            cx.notify();
                        })),
                    )
                    .into_any_element(),
            );
            parts.push(self.board_corner(ui, view, cx));
            parts.push(
                self.floating(9.)
                    .right(px(12.))
                    .bottom(px(12.))
                    .p(px(3.))
                    .child(
                        self.icon_button("board-help", "icons/help.svg", "Help   ?", false)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.act(Act::Help, window, cx);
                            })),
                    )
                    .into_any_element(),
            );
        }

        if prefs.numbers {
            parts.push(self.numbers(ui));
        }

        parts.extend(ui.shelf.map(|shelf| self.shelf(ui, shelf, cx)));

        if !(view && matches!(ui.pop, Some(Pop::Context(_)))) {
            parts.extend(self.pops(ui, cx));
        }

        parts.extend(self.sheet(ui, cx));
        parts
    }

    fn set_pop(&mut self, pop: Option<Pop>) {
        if let Some(ui) = self.board_mut() {
            ui.pop = pop;
            ui.ask = None;
        }
    }

    /// Open a menu; one with a field gets the keyboard.
    pub(super) fn open_pop(&mut self, pop: Pop, window: &mut Window, cx: &mut Context<Self>) {
        let open = self.board().and_then(|ui| ui.pop) == Some(pop);

        self.set_pop((!open).then_some(pop));

        let field = match pop {
            _ if open => None,
            Pop::Fonts => Some(("", "Quick search")),
            Pop::Stroke | Pop::Ground | Pop::Paper | Pop::Fade => Some(("", "#1971c2")),
            _ => None,
        };

        if pop == Pop::Fonts
            && !open
            && let Some(ui) = self.board_mut()
            && ui.fonts.is_empty()
        {
            let mut fonts = cx.text_system().all_font_names();

            // Those with a dot are not for people.
            fonts.retain(|font| !font.starts_with('.') && font != crate::theme::HAND);
            fonts.sort_by_key(|font| font.to_lowercase());
            fonts.dedup();
            ui.fonts = fonts;
        }

        if let Some((text, hint)) = field {
            self.open_field(text, hint, false, window, cx);
        }

        cx.notify();
    }

    /// The field of a menu or a dialog.
    pub(super) fn open_field(
        &mut self,
        text: &str,
        hint: &'static str,
        many: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let field = self.field_sized(text, hint, many, (13., FontWeight::NORMAL), window, cx);

        field.update(cx, |field, cx| field.select_all(cx));
        window.focus(&field.focus_handle(cx), cx);

        if let Some(ui) = self.board_mut() {
            ui.ask = Some(field);
            ui.row = 0;
        }
    }

    // ---- The tools -------------------------------------------------------------------------

    fn tools(&self, ui: &BoardUi, cx: &mut Context<Self>) -> AnyElement {
        let look = self.look;
        let buttons: Vec<AnyElement> = TOOLS
            .into_iter()
            .map(|tool| {
                let (act, name, icon, keys) = deed(Act::Use(tool));
                let letter = keys.first().copied().unwrap_or_default().to_uppercase();

                self.icon_button(
                    name,
                    icon,
                    format!(
                        "{name}   {}",
                        keys.iter()
                            .map(|key| key_text(key))
                            .collect::<Vec<_>>()
                            .join(" or ")
                    ),
                    ui.tool == tool,
                )
                .relative()
                .size(px(32.))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.set_pop(None);
                    this.act(act, window, cx);
                }))
                .when(tool != Tool::Hand, |this| {
                    this.child(
                        div()
                            .absolute()
                            .right(px(3.))
                            .bottom(px(1.))
                            .text_size(px(8.))
                            .line_height(px(10.))
                            .text_color(rgb(look.ink3))
                            .child(letter),
                    )
                })
                .into_any_element()
            })
            .collect();
        let more = !TOOLS.contains(&ui.tool);
        let hints = self.settings.notes.board.hints;

        div()
            .absolute()
            .top(px(12.))
            .left(px(56.))
            .right(px(56.))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(6.))
            .child(
                self.floating(11.)
                    .relative()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_center()
                    .gap(px(2.))
                    .p(px(3.))
                    .child(
                        self.icon_button(
                            "tool-lock",
                            if ui.locked {
                                "icons/lock.svg"
                            } else {
                                "icons/unlock.svg"
                            },
                            "Keep selected tool active   Q",
                            ui.locked,
                        )
                        .size(px(32.))
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.act(Act::KeepTool, window, cx);
                        })),
                    )
                    .child(self.separator())
                    .children(buttons)
                    .child(self.separator())
                    .child(
                        self.icon_button(
                            "tool-more",
                            if more {
                                deed(Act::Use(ui.tool)).2
                            } else {
                                "icons/more.svg"
                            },
                            "More tools",
                            more || ui.pop == Some(Pop::More),
                        )
                        .size(px(32.))
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.open_pop(Pop::More, window, cx);
                        })),
                    )
                    .when(ui.pop == Some(Pop::More), |this| {
                        this.child(self.more_tools(ui, cx))
                    }),
            )
            .when(hints, |this| {
                this.child(self.dim(hint(ui)).text_size(px(11.)).text_center())
            })
            .into_any_element()
    }

    fn more_tools(&self, ui: &BoardUi, cx: &mut Context<Self>) -> AnyElement {
        let tools = [
            Act::Image,
            Act::Use(Tool::Frame),
            Act::Embed,
            Act::Use(Tool::Figure),
            Act::Use(Tool::Shape),
            Act::Use(Tool::Laser),
            Act::Use(Tool::Bucket),
            Act::Use(Tool::Lasso),
        ]
        .map(|act| self.deed_row(ui, act, false, cx));

        self.floating(10.)
            .id("more-tools")
            .top(px(44.))
            .right_0()
            .w(px(220.))
            .flex()
            .flex_col()
            .p(px(5.))
            .children(tools)
            .child(
                self.dim("Generate")
                    .text_size(px(11.))
                    .px_2()
                    .pt(px(6.))
                    .pb(px(2.)),
            )
            .child(self.deed_row(ui, Act::Mermaid, false, cx))
            .into_any_element()
    }

    // ---- The menus -------------------------------------------------------------------------

    /// A row that does something. A `switch` has no icon but a mark while it is on, and its
    /// menu stays open.
    fn deed_row(&self, ui: &BoardUi, act: Act, switch: bool, cx: &mut Context<Self>) -> AnyElement {
        let look = self.look;
        // These two hide the menu themselves.
        let stays = switch && !matches!(act, Act::Zen | Act::View);
        let (_, name, icon, _) = deed(act);
        let on = act.is_on(ui, self.settings.notes.board);
        let (name, icon) = match act {
            Act::KeepTool if switch => ("Tool lock", icon),
            Act::Theme if look.dark => ("Light mode", "icons/sun.svg"),
            Act::Theme => ("Dark mode", icon),
            Act::Lock if ui.only().is_some_and(Element::is_locked) => {
                ("Unlock", "icons/unlock.svg")
            }
            Act::CopyPicture => ("Copy as PNG", icon),
            Act::Lock => ("Lock", icon),
            Act::Link if ui.only().is_some_and(|only| only.link().is_some()) => ("Edit link", icon),
            _ => (name, icon),
        };
        let can = act.can(ui);

        self.menu_row_if(format!("act-{act:?}"), (!switch).then_some(icon), name, can)
            .child(self.dim(keys_of(act)).text_size(px(11.)))
            .when(switch, |this| {
                this.child(div().size(px(14.)).when(on == Some(true), |this| {
                    this.child(self.icon("icons/check.svg", 14., look.accent_ink))
                }))
            })
            .when(can, |this| {
                this.on_click(cx.listener(move |this, _, window, cx| {
                    if !stays {
                        this.set_pop(None);
                        window.focus(&this.focus_handle, cx);
                    }

                    this.act(act, window, cx);
                }))
            })
            .into_any_element()
    }

    /// The menus that are open.
    fn pops(&self, ui: &BoardUi, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let high = f32::from(ui.stage.get().size.height);
        // Beside the panel, when there is one.
        let looks = ui.looks();
        let beside = if ui.picked.is_empty() && !looks.stroke && !looks.ground {
            12.
        } else {
            12. + PANEL + 8.
        };

        match ui.pop {
            Some(Pop::Main { prefs }) => {
                let mut parts = vec![self.main_menu(ui, prefs, high, cx)];

                if prefs {
                    parts.push(self.prefs_menu(ui, high, cx));
                }

                parts
            }
            Some(Pop::Context(at)) => vec![self.context_menu(ui, at, cx)],
            Some(Pop::Stroke) => {
                vec![self.colors(ui, Pop::Stroke, (beside, 64.), cx)]
            }
            Some(Pop::Ground) => {
                vec![self.colors(ui, Pop::Ground, (beside, 110.), cx)]
            }
            Some(Pop::Fade) => vec![self.colors(ui, Pop::Fade, (beside, 150.), cx)],
            Some(Pop::Paper) => vec![self.colors(ui, Pop::Paper, (264., 120.), cx)],
            Some(Pop::Fonts) => vec![self.font_list(ui, beside, cx)],
            Some(Pop::More) | None => Vec::new(),
        }
    }

    fn main_menu(
        &self,
        ui: &BoardUi,
        prefs: bool,
        high: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let look = self.look;
        let rows = [
            Act::Open,
            Act::Save,
            Act::Export,
            Act::Palette,
            Act::Find,
            Act::Help,
            Act::Clear,
        ]
        .map(|act| self.deed_row(ui, act, false, cx));
        let paper = ui.board.paper().unwrap_or("#ffffff").to_owned();
        let papers = PAPERS.map(|name| {
            self.swatch(format!("paper-{name}"), name, paper == name)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.set_paper(name, cx);
                }))
        });

        self.floating(10.)
            .id("board-main")
            .left(px(12.))
            .top(px(54.))
            .w(px(236.))
            .max_h(px((high - 64.).max(120.)))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .p(px(5.))
            .children(rows)
            .child(self.menu_line())
            .child(
                self.menu_row("board-prefs", Some("icons/settings.svg"), "Preferences")
                    .when(prefs, |this| this.bg(rgba(look.fill2)))
                    .child(self.icon("icons/chevron-right.svg", 13., look.ink3))
                    .on_hover(cx.listener(|this, over: &bool, _, cx| {
                        if *over {
                            this.set_pop(Some(Pop::Main { prefs: true }));
                            cx.notify();
                        }
                    }))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.set_pop(Some(Pop::Main { prefs: true }));
                        cx.notify();
                    })),
            )
            .child(self.deed_row(ui, Act::Theme, false, cx))
            .child(self.menu_line())
            .child(
                self.dim("Canvas background")
                    .text_size(px(11.))
                    .px_2()
                    .pb(px(4.)),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.))
                    .px_2()
                    .pb(px(4.))
                    .children(papers)
                    .child(self.separator())
                    .child(
                        self.swatch("paper-own".to_owned(), &paper, false)
                            .size(px(28.))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.open_pop(Pop::Paper, window, cx);
                            })),
                    ),
            )
            .into_any_element()
    }

    /// Two choices beside their name.
    fn either(
        &self,
        name: &'static str,
        choices: [(&'static str, Act); 2],
        ui: &BoardUi,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let choices = choices.map(|(label, act)| {
            let on = act.is_on(ui, self.settings.notes.board) == Some(true);

            self.chip(label, on, label)
                .on_click(cx.listener(move |this, _, window, cx| this.act(act, window, cx)))
        });

        div()
            .flex()
            .items_center()
            .h(px(30.))
            .px_2()
            .text_size(px(13.))
            .child(div().flex_1().child(name))
            .children(choices)
            .into_any_element()
    }

    fn prefs_menu(&self, ui: &BoardUi, high: f32, cx: &mut Context<Self>) -> AnyElement {
        let rows = [
            Act::KeepTool,
            Act::Snap,
            Act::Grid,
            Act::Zen,
            Act::View,
            Act::Numbers,
            Act::Binding,
            Act::Midpoints,
            Act::Hints,
        ]
        .map(|act| self.deed_row(ui, act, true, cx));
        // As low as there is room for all of it.
        let top = (high - 350.).clamp(54., 226.);

        self.floating(10.)
            .id("board-prefs-menu")
            .left(px(252.))
            .top(px(top))
            .w(px(256.))
            .max_h(px((high - top - 10.).max(120.)))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .p(px(5.))
            .child(self.either(
                "Select on",
                [
                    ("Wrap", Act::Overlap(false)),
                    ("Overlap", Act::Overlap(true)),
                ],
                ui,
                cx,
            ))
            .child(self.either(
                "Input",
                [("Trackpad", Act::Mouse(false)), ("Mouse", Act::Mouse(true))],
                ui,
                cx,
            ))
            .children(rows)
            .into_any_element()
    }

    fn context_menu(
        &self,
        ui: &BoardUi,
        at: gpui::Point<gpui::Pixels>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let groups: &[&[Act]] = if ui.picked.is_empty() {
            &[
                &[Act::Paste, Act::PastePlain, Act::All, Act::UnlockAll],
                &[Act::CopyPicture, Act::Export, Act::Fit],
                &[Act::Grid, Act::Snap, Act::Zen, Act::View, Act::Numbers],
            ]
        } else {
            &[
                &[Act::Cut, Act::Copy, Act::Paste, Act::CopyPicture],
                &[
                    Act::Retouch(Retouch::CutOut),
                    Act::Retouch(Retouch::Pencil),
                    Act::Combine(Mix::Join),
                    Act::Combine(Mix::Cut),
                ],
                &[Act::CopyLook, Act::PasteLook, Act::Keep],
                &[
                    Act::Group,
                    Act::Ungroup,
                    Act::Wrap,
                    Act::Rename,
                    Act::Points,
                ],
                &[Act::ToFront, Act::Forward, Act::Backward, Act::ToBack],
                &[Act::Flip(true), Act::Flip(false)],
                &[Act::Link, Act::Duplicate, Act::Lock, Act::Delete],
            ]
        };
        let mut rows = Vec::new();

        for group in groups {
            let some: Vec<AnyElement> = group
                .iter()
                .filter(|act| {
                    // What does not fit what is picked is not listed at all.
                    !matches!(
                        act,
                        Act::Retouch(_)
                            | Act::Combine(_)
                            | Act::Group
                            | Act::Ungroup
                            | Act::Rename
                            | Act::Points
                            | Act::UnlockAll
                    ) || act.can(ui)
                })
                .map(|act| self.deed_row(ui, *act, false, cx))
                .collect();

            if !rows.is_empty() && !some.is_empty() {
                rows.push(self.menu_line());
            }

            rows.extend(some);
        }

        let stage = ui.stage.get().size;
        let tall = if ui.picked.is_empty() { 390. } else { 600. };
        let (wide, high) = (f32::from(stage.width), f32::from(stage.height));
        let left = f32::from(at.x).min(wide - 272.).max(8.);
        let top = f32::from(at.y).min(high - tall - 8.).max(8.);

        self.floating(10.)
            .id("board-context")
            .left(px(left))
            .top(px(top))
            .w(px(264.))
            .max_h(px(high - top - 8.))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .p(px(5.))
            .children(rows)
            .into_any_element()
    }

    // ---- How things look -------------------------------------------------------------------

    /// A small square in a color.
    fn swatch(&self, id: String, name: &str, on: bool) -> gpui::Stateful<gpui::Div> {
        let look = self.look;
        let fill = shown(name, self.tint());

        rounded_px(div(), 7.)
            .id(SharedString::from(id))
            .size(px(23.))
            .flex_shrink_0()
            .cursor_pointer()
            .p(px(2.))
            .border_1()
            .border_color(if on { rgb(look.accent) } else { rgba(0) })
            .hover(move |style| style.border_color(rgba(look.line2)))
            .child(
                rounded_px(div(), 5.)
                    .size_full()
                    .overflow_hidden()
                    .border_1()
                    .border_color(rgba(look.line2))
                    .map(|this| match fill {
                        Some(color) => this.bg(rgb(color)),
                        None => this.child(checkers(look.fill2)),
                    }),
            )
    }

    /// Change how what is picked looks. `refit` when its words may need more room.
    fn restyle(
        &mut self,
        change: impl Fn(&mut Element),
        refit: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(ui) = self.board_mut() {
            ui.restyle(change);

            if refit {
                self.refit(window, cx);
            } else if self.board().is_some_and(|ui| !ui.picked.is_empty()) {
                self.note_changed(cx);
            }
        }

        cx.notify();
    }

    /// Give what a menu of colors is for this color.
    pub(super) fn set_color(
        &mut self,
        pop: Pop,
        name: &str,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let name = name.to_owned();

        match pop {
            Pop::Paper => self.set_paper(&name, cx),
            Pop::Ground => self.restyle(
                move |element| {
                    if element.is_solid() || element.kind.is_empty() {
                        element.background_color.clone_from(&name);
                    }
                },
                false,
                window,
                cx,
            ),
            Pop::Fade => self.restyle(
                move |element| {
                    if element.is_solid() || element.kind.is_empty() {
                        let angle = element.fade().map_or(180., |(_, angle)| angle);

                        element.set_fade(Some((&name, angle)));
                    }
                },
                false,
                window,
                cx,
            ),
            _ => self.restyle(
                move |element| {
                    // A sticky note has no lines: it is the color of its words.
                    if element.made().is_none() && element.kind != "image" {
                        element.stroke_color.clone_from(&name);
                    }
                },
                false,
                window,
                cx,
            ),
        }
    }

    fn set_paper(&mut self, name: &str, cx: &mut Context<Self>) {
        if let Some(ui) = self.board_mut() {
            ui.remember();
            ui.board.set_paper(name);
        }

        self.note_changed(cx);
        cx.notify();
    }

    /// Joined buttons, one of which is on.
    fn choices(
        &self,
        id: &'static str,
        choices: Vec<Choice>,
        refit: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let look = self.look;
        let last = choices.len().saturating_sub(1);
        let cells: Vec<AnyElement> = choices
            .into_iter()
            .enumerate()
            .map(|(at, choice)| {
                let change = choice.change;

                self.joined(
                    format!("{id}-{at}"),
                    (choice.icon, choice.text, choice.tip),
                    choice.on,
                    at == last,
                )
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.restyle(&change, refit, window, cx);
                }))
                .into_any_element()
            })
            .collect();

        rounded_px(div(), 8.)
            .flex()
            .overflow_hidden()
            .border_1()
            .border_color(rgba(look.line2))
            .children(cells)
            .into_any_element()
    }

    /// One of some joined buttons.
    fn joined(
        &self,
        id: String,
        (icon, text, tip): (&'static str, &'static str, &'static str),
        on: bool,
        last: bool,
    ) -> gpui::Stateful<gpui::Div> {
        let look = self.look;
        let ink = if on { look.accent_ink } else { look.ink2 };

        div()
            .id(SharedString::from(id))
            .flex_1()
            .h(px(28.))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .text_size(px(12.))
            .font_weight(FontWeight::MEDIUM)
            .text_color(rgb(ink))
            .when(on, |this| this.bg(rgba(look.selected)))
            .when(!last, |this| {
                this.border_r_1().border_color(rgba(look.line2))
            })
            .hover(move |style| style.bg(rgba(look.fill2)))
            .tooltip(look.tip(tip))
            .when(!icon.is_empty(), |this| {
                this.child(self.icon(icon, 15., ink))
            })
            .when(icon.is_empty(), |this| this.child(text))
    }

    /// Joined buttons that each do something.
    fn act_cells(&self, ui: &BoardUi, acts: &[Act], cx: &mut Context<Self>) -> AnyElement {
        let last = acts.len().saturating_sub(1);
        let cells: Vec<AnyElement> = acts
            .iter()
            .enumerate()
            .map(|(at, act)| {
                let act = *act;
                let (_, name, icon, _) = deed(act);

                self.joined(format!("cell-{act:?}"), (icon, "", name), false, at == last)
                    .when(!act.can(ui), |this| this.opacity(0.4))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        if this.board().is_some_and(|ui| act.can(ui)) {
                            this.act(act, window, cx);
                        }
                    }))
                    .into_any_element()
            })
            .collect();

        rounded_px(div(), 8.)
            .flex()
            .overflow_hidden()
            .border_1()
            .border_color(rgba(self.look.line2))
            .children(cells)
            .into_any_element()
    }

    /// How the picked things look, or the next one made.
    fn style_panel(&self, ui: &BoardUi, cx: &mut Context<Self>) -> Option<AnyElement> {
        let looks = ui.looks();

        if ui.picked.is_empty() && !looks.stroke && !looks.ground {
            return None;
        }

        let look = self.look;
        let (now, words) = ui.shown();
        let sticky = now.made().is_some();
        // The color of a sticky note's lines is the one of its words.
        let stroke = if sticky { words } else { now }.stroke_color.clone();
        let ground = now.background_color.clone();
        let part = |name: &'static str, content: AnyElement| {
            div()
                .flex()
                .flex_col()
                .gap(px(5.))
                .child(self.dim(name).text_size(px(11.)))
                .child(content)
        };
        let colors = |pop: Pop, names: [&'static str; 5], own: &str, cx: &mut Context<Self>| {
            let swatches = names.map(|name| {
                self.swatch(format!("{pop:?}-{name}"), name, own == name)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.set_color(pop, name, window, cx);
                    }))
            });

            div()
                .flex()
                .items_center()
                .gap(px(2.))
                .children(swatches)
                .child(self.separator())
                .child(
                    self.swatch(format!("{pop:?}-own"), own, ui.pop == Some(pop))
                        .size(px(29.))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.open_pop(pop, window, cx);
                        })),
                )
                .into_any_element()
        };
        let mut parts: Vec<AnyElement> = Vec::new();

        if looks.stroke {
            parts
                .push(part("Stroke", colors(Pop::Stroke, STROKES, &stroke, cx)).into_any_element());
        }

        if looks.ground {
            parts.push(
                part("Background", colors(Pop::Ground, GROUNDS, &ground, cx)).into_any_element(),
            );

            if color(&ground).is_some() && !sticky {
                parts.push(part("Gradient", self.fade_part(ui, now, cx)).into_any_element());
            }
        }

        if looks.figure {
            parts.push(part("Figure", self.figure_part(now, cx)).into_any_element());
        }

        if looks.brush {
            parts.push(part("Brush", self.brush_part(now, cx)).into_any_element());
        }

        if looks.picture {
            parts.push(part("Picture", self.picture_part(cx)).into_any_element());
        }

        if looks.line {
            let widths = [
                ("icons/minus.svg", "", "Thin", 1.),
                ("", "━", "Bold", 2.),
                ("", "▬", "Very bold", 4.),
            ]
            .map(|(icon, text, tip, width)| Choice {
                text,
                ..choice(icon, tip, now.stroke_width == width, move |element| {
                    element.stroke_width = width;
                })
            });
            let styles = [
                ("—", "Solid", "solid"),
                ("- -", "Dashed", "dashed"),
                ("· · ·", "Dotted", "dotted"),
            ]
            .map(|(text, tip, style)| Choice {
                text,
                ..choice("", tip, now.stroke_style == style, move |element| {
                    style.clone_into(&mut element.stroke_style);
                })
            });

            parts.push(
                part(
                    "Stroke width",
                    self.choices("width", widths.into(), false, cx),
                )
                .into_any_element(),
            );
            parts.push(
                part(
                    "Stroke style",
                    self.choices("dash", styles.into(), false, cx),
                )
                .into_any_element(),
            );
        }

        if looks.rough {
            let rough = [
                ("icons/exact.svg", "Architect", 0.),
                ("icons/sketchy.svg", "Artist", 1.),
                ("icons/wild.svg", "Cartoonist", 2.),
            ]
            .map(|(icon, tip, rough)| {
                choice(icon, tip, now.roughness == rough, move |element| {
                    element.roughness = rough;
                })
            });

            parts.push(
                part("Sloppiness", self.choices("rough", rough.into(), false, cx))
                    .into_any_element(),
            );
        }

        if looks.edges {
            let edges = [
                ("icons/sharp.svg", "Sharp", false),
                ("icons/round.svg", "Round", true),
            ]
            .map(|(icon, tip, round)| {
                choice(
                    icon,
                    tip,
                    now.roundness.is_some() == round,
                    move |element| {
                        let kind = if element.is_line() { 2 } else { 3 };

                        if !is_words(element) || element.kind.is_empty() {
                            element.roundness = round.then(|| serde_json::json!({ "type": kind }));
                        }
                    },
                )
            });

            parts.push(
                part("Edges", self.choices("edges", edges.into(), false, cx)).into_any_element(),
            );
        }

        if looks.words {
            parts.extend(self.word_parts(ui, words, looks.level, cx));
        }

        parts.push(self.opacity_part(ui, now, cx));

        if !ui.picked.is_empty() {
            parts.push(
                part(
                    "Layers",
                    self.act_cells(
                        ui,
                        &[Act::ToBack, Act::Backward, Act::Forward, Act::ToFront],
                        cx,
                    ),
                )
                .into_any_element(),
            );

            if ui.can_combine() {
                let mixes = [Mix::Join, Mix::Cut, Mix::Meet, Mix::Except].map(Act::Combine);

                parts.push(part("Combine", self.act_cells(ui, &mixes, cx)).into_any_element());
            }

            if ui.picked.len() > 1 {
                parts.push(
                    part(
                        "Align",
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(5.))
                            .child(self.act_cells(
                                ui,
                                &[
                                    Act::Align(Edge::Left),
                                    Act::Align(Edge::Center),
                                    Act::Align(Edge::Right),
                                    Act::Spread(true),
                                ],
                                cx,
                            ))
                            .child(self.act_cells(
                                ui,
                                &[
                                    Act::Align(Edge::Top),
                                    Act::Align(Edge::Middle),
                                    Act::Align(Edge::Bottom),
                                    Act::Spread(false),
                                ],
                                cx,
                            ))
                            .into_any_element(),
                    )
                    .into_any_element(),
                );
            }

            let mut acts = vec![Act::Duplicate, Act::Delete, Act::Link];

            if Act::Group.can(ui) {
                acts.push(Act::Group);
            }

            if Act::Ungroup.can(ui) {
                acts.push(Act::Ungroup);
            }

            parts.push(part("Actions", self.act_cells(ui, &acts, cx)).into_any_element());
        }

        let high = f32::from(ui.stage.get().size.height);

        Some(
            self.floating(11.)
                .id("style-panel")
                .left(px(12.))
                .top(px(56.))
                .w(px(PANEL))
                .max_h(px((high - 56. - 62.).max(120.)))
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .gap(px(11.))
                .p(px(11.))
                .text_color(rgb(look.ink))
                .children(
                    parts
                        .into_iter()
                        .map(|part| div().flex_shrink_0().child(part)),
                )
                .into_any_element(),
        )
    }

    /// Whether a ground goes to another color, where to, and that color.
    fn fade_part(&self, ui: &BoardUi, now: &Element, cx: &mut Context<Self>) -> AnyElement {
        let fade = now.fade().map(|(to, angle)| (to.to_owned(), angle));
        let to = fade.as_ref().map_or("transparent", |(to, _)| to).to_owned();
        let ways = [
            ("—", "One color", None),
            ("↓", "Downwards", Some(180.)),
            ("→", "To the right", Some(90.)),
            ("↘", "Across", Some(135.)),
        ]
        .map(|(text, tip, way)| {
            let on = fade.as_ref().map(|(_, angle)| *angle) == way;

            Choice {
                text,
                ..choice("", tip, on, move |element| {
                    // White at first: that goes with every color.
                    let to = element.fade().map_or("#ffffff", |(to, _)| to).to_owned();

                    if element.is_solid() || element.kind.is_empty() {
                        element.set_fade(way.map(|way| (to.as_str(), way)));
                    }
                })
            }
        });

        div()
            .flex()
            .items_center()
            .gap(px(6.))
            .child(
                div()
                    .flex_1()
                    .child(self.choices("fade", ways.into(), false, cx)),
            )
            .when(fade.is_some(), |this| {
                this.child(
                    self.swatch("fade-own".to_owned(), &to, ui.pop == Some(Pop::Fade))
                        .size(px(29.))
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.open_pop(Pop::Fade, window, cx);
                        })),
                )
            })
            .into_any_element()
    }

    fn figure_part(&self, now: &Element, cx: &mut Context<Self>) -> AnyElement {
        let (figure, corners) = now.figure().unwrap_or((Figure::Star, 5));
        let set = |change: fn(Cornered, Cornered) -> Cornered, to: Cornered| {
            move |element: &mut Element| {
                if let Some(own) = element.figure() {
                    let (figure, corners) = change(own, to);

                    element.set_figure(figure, corners);
                }
            }
        };
        let kinds = [
            ("icons/polygon.svg", "Polygon", Figure::Polygon),
            ("icons/star.svg", "Star", Figure::Star),
            ("icons/settings.svg", "Gear", Figure::Gear),
        ]
        .map(|(icon, tip, kind)| {
            choice(
                icon,
                tip,
                figure == kind,
                set(|own, to| (to.0, own.1), (kind, 0)),
            )
        });
        let counts = [
            ("3", 3),
            ("5", 5),
            ("6", 6),
            ("8", 8),
            ("12", 12),
            ("24", 24),
        ]
        .map(|(text, count)| Choice {
            text,
            ..choice(
                "",
                "Corners or teeth",
                corners == count,
                set(|own, to| (own.0, to.1), (figure, count)),
            )
        });

        div()
            .flex()
            .flex_col()
            .gap(px(5.))
            .child(self.choices("figure", kinds.into(), false, cx))
            .child(self.choices("corners", counts.into(), false, cx))
            .into_any_element()
    }

    fn brush_part(&self, now: &Element, cx: &mut Context<Self>) -> AnyElement {
        let row = |id: &'static str,
                   brushes: [(&'static str, &'static str, Brush); 3],
                   cx: &mut Context<Self>| {
            let brushes = brushes.map(|(text, tip, brush)| Choice {
                text,
                ..choice("", tip, now.brush() == brush, move |element| {
                    if element.kind == "freedraw" || element.kind.is_empty() {
                        element.set_brush(brush);
                    }
                })
            });

            self.choices(id, brushes.into(), false, cx)
        };

        div()
            .flex()
            .flex_col()
            .gap(px(5.))
            .child(row(
                "brush-fine",
                [
                    ("Pen", "The same everywhere", Brush::Pen),
                    ("Ink", "Thinner where the hand is quick", Brush::Ink),
                    ("Pencil", "Gray and grainy", Brush::Pencil),
                ],
                cx,
            ))
            .child(row(
                "brush-broad",
                [
                    ("Marker", "What is under it shows through", Brush::Marker),
                    ("Paint", "Broad, and runs out", Brush::Paint),
                    ("Shade", "Soft shadows, for faces", Brush::Shade),
                ],
                cx,
            ))
            .into_any_element()
    }

    /// What can be done to a picture.
    fn picture_part(&self, cx: &mut Context<Self>) -> AnyElement {
        let rows = [
            ("Remove background", Retouch::CutOut),
            ("Pencil drawing", Retouch::Pencil),
        ]
        .map(|(name, how)| {
            let act = Act::Retouch(how);

            self.menu_row(format!("picture-{how:?}"), Some(deed(act).2), name)
                .on_click(cx.listener(move |this, _, window, cx| this.act(act, window, cx)))
        });

        div().flex().flex_col().children(rows).into_any_element()
    }

    /// The typeface, size and place of words.
    fn word_parts(
        &self,
        ui: &BoardUi,
        now: &Element,
        level: bool,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let part = |name: &'static str, content: AnyElement| {
            div()
                .flex()
                .flex_col()
                .gap(px(5.))
                .child(self.dim(name).text_size(px(11.)))
                .child(content)
                .into_any_element()
        };
        let face = now.face();
        let faces = [
            ("icons/pen.svg", "Hand-drawn", Face::Hand),
            ("icons/type.svg", "Normal", Face::Normal),
            ("icons/code.svg", "Code", Face::Code),
        ]
        .map(|(icon, tip, own)| {
            choice(icon, tip, face == own, move |element| {
                if is_words(element) {
                    element.set_face(&own);
                }
            })
        });
        let sizes = SIZES.map(|(text, tip, size)| Choice {
            text,
            ..choice("", tip, now.font_size == size, move |element| {
                if is_words(element) {
                    element.font_size = size;
                }
            })
        });
        let sides = [
            ("icons/align-left.svg", "Left", Side::Start),
            ("icons/align-center.svg", "Center", Side::Middle),
            ("icons/align-right.svg", "Right", Side::End),
        ]
        .map(|(icon, tip, side)| {
            choice(icon, tip, now.text_side() == side, move |element| {
                if is_words(element) {
                    element.set_text_side(side);
                }
            })
        });
        let levels = [
            ("icons/level-top.svg", "Top", Side::Start),
            ("icons/level-middle.svg", "Middle", Side::Middle),
            ("icons/level-bottom.svg", "Bottom", Side::End),
        ]
        .map(|(icon, tip, side)| {
            choice(icon, tip, now.text_level() == side, move |element| {
                if element.kind == "text" {
                    element.set_text_level(side);
                }
            })
        });

        vec![
            part(
                "Font family",
                div()
                    .flex()
                    .items_center()
                    .child(
                        div()
                            .flex_1()
                            .child(self.choices("face", faces.into(), true, cx)),
                    )
                    .child(self.separator())
                    .child(
                        self.chip(
                            "face-own",
                            ui.pop == Some(Pop::Fonts) || matches!(face, Face::Other(_)),
                            "T",
                        )
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.open_pop(Pop::Fonts, window, cx);
                        })),
                    )
                    .into_any_element(),
            ),
            part("Font size", self.choices("size", sizes.into(), true, cx)),
            part(
                "Text align",
                div()
                    .flex()
                    .flex_col()
                    .gap(px(5.))
                    .child(self.choices("side", sides.into(), true, cx))
                    .when(level, |this| {
                        this.child(self.choices("level", levels.into(), true, cx))
                    })
                    .into_any_element(),
            ),
        ]
    }

    fn opacity_part(&self, ui: &BoardUi, now: &Element, cx: &mut Context<Self>) -> AnyElement {
        let look = self.look;
        let slider = ui.slider.clone();
        let part = (now.opacity / 100.).clamp(0., 1.) as f32;
        let room = PANEL - 22. - 2. - 14.;

        div()
            .flex()
            .flex_col()
            .gap(px(3.))
            .child(
                div()
                    .flex()
                    .justify_between()
                    .child(self.dim("Opacity").text_size(px(11.)))
                    .child(self.dim(format!("{:.0}", now.opacity)).text_size(px(11.))),
            )
            .child(
                div()
                    .id("opacity")
                    .relative()
                    .h(px(18.))
                    .cursor_pointer()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, event: &MouseDownEvent, window, cx| {
                            // Else the mouse selects words while it slides.
                            window.prevent_default();
                            cx.stop_propagation();

                            if let Some(ui) = this.board_mut() {
                                if !ui.picked.is_empty() {
                                    ui.remember();
                                }

                                ui.hold = Some(Hold::Opacity);
                                ui.slide(event.position);
                            }

                            cx.notify();
                        }),
                    )
                    .child(
                        canvas(move |bounds, _, _| slider.set(bounds), |_, (), _, _| {})
                            .absolute()
                            .left(px(7.))
                            .right(px(7.))
                            .top_0()
                            .bottom_0(),
                    )
                    .child(
                        rounded_px(div(), 2.)
                            .absolute()
                            .left_0()
                            .right_0()
                            .top(px(7.))
                            .h(px(4.))
                            .bg(rgba(look.line2)),
                    )
                    .child(
                        rounded_px(div(), 2.)
                            .absolute()
                            .left_0()
                            .w(px(room * part + 7.))
                            .top(px(7.))
                            .h(px(4.))
                            .bg(rgb(look.accent)),
                    )
                    .child(
                        div()
                            .absolute()
                            .left(px(room * part))
                            .top(px(2.))
                            .size(px(14.))
                            .rounded_full()
                            .bg(rgb(look.raise))
                            .border_2()
                            .border_color(rgb(look.accent)),
                    ),
            )
            .into_any_element()
    }

    /// Every color, and a field for one's own.
    fn colors(
        &self,
        ui: &BoardUi,
        pop: Pop,
        (left, top): (f32, f32),
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (now, words) = ui.shown();
        let own = match pop {
            Pop::Paper => ui.board.paper().unwrap_or("#ffffff").to_owned(),
            Pop::Ground => now.background_color.clone(),
            Pop::Fade => now.fade().map_or("#ffffff", |(to, _)| to).to_owned(),
            _ if now.made().is_some() => words.stroke_color.clone(),
            _ => now.stroke_color.clone(),
        };
        let own = own.as_str();
        // Those on the board that are not among the others.
        let mut used: Vec<&str> = Vec::new();

        for element in &ui.board.elements {
            for name in [&element.stroke_color, &element.background_color] {
                if used.len() < 5
                    && color(name).is_some()
                    && !COLORS.iter().flatten().any(|known| known == name)
                    && !used.contains(&name.as_str())
                {
                    used.push(name);
                }
            }
        }

        let one = |name: &str, cx: &mut Context<Self>| {
            let given = name.to_owned();

            self.swatch(format!("color-{name}"), name, own == name)
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.set_color(pop, &given, window, cx);
                }))
                .into_any_element()
        };
        // A column for each hue would be too wide: a row, light to dark.
        let rows: Vec<AnyElement> = COLORS
            .iter()
            .map(|shades| {
                div()
                    .flex()
                    .children(shades.map(|name| one(name, cx)))
                    .into_any_element()
            })
            .collect();
        let mut halves = rows.into_iter();
        let first: Vec<AnyElement> = halves.by_ref().take(5).collect();
        let used: Vec<AnyElement> = used.into_iter().map(|name| one(name, cx)).collect();
        let high = f32::from(ui.stage.get().size.height);

        self.floating(11.)
            .id("board-colors")
            .left(px(left))
            .top(px(top.min((high - 260.).max(8.))))
            .p(px(11.))
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(
                div()
                    .flex()
                    .gap(px(8.))
                    .child(div().children(first))
                    .child(div().children(halves)),
            )
            .when(!used.is_empty(), |this| {
                this.child(self.dim("Most used on this board").text_size(px(11.)))
                    .child(div().flex().children(used))
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .when(pop == Pop::Ground, |this| {
                        this.child(one("transparent", cx))
                    })
                    .children(ui.ask.clone().map(|field| self.boxed(field)))
                    .child(
                        self.icon_button(
                            "color-pick",
                            "icons/eyedropper.svg",
                            if pop == Pop::Ground {
                                "Pick from the board   Shift+G"
                            } else {
                                "Pick from the board   I"
                            },
                            false,
                        )
                        .when(pop == Pop::Paper, gpui::Styled::invisible)
                        .on_click(cx.listener(
                            move |this, _, window, cx| {
                                this.set_pop(None);
                                this.act(Act::Use(Tool::Pick(pop == Pop::Ground)), window, cx);
                            },
                        )),
                    ),
            )
            .into_any_element()
    }

    /// The typefaces to choose from.
    fn font_list(&self, ui: &BoardUi, left: f32, cx: &mut Context<Self>) -> AnyElement {
        let look = self.look;
        let needle = ui
            .ask
            .as_ref()
            .map(|field| field.read(cx).text().trim().to_lowercase())
            .unwrap_or_default();
        let now = ui.shown().1.face();
        let name = |face: &Face| match face {
            Face::Hand => "Kalam (hand-drawn)".to_owned(),
            Face::Normal => format!("{} (normal)", family(face, cx)),
            Face::Code => format!("{} (code)", family(face, cx)),
            Face::Other(name) => name.clone(),
        };
        let mut used: Vec<Face> = Vec::new();

        for element in &ui.board.elements {
            if element.kind == "text" && !used.contains(&element.face()) {
                used.push(element.face());
            }
        }

        let others: Vec<Face> = [Face::Hand, Face::Normal, Face::Code]
            .into_iter()
            .chain(ui.fonts.iter().cloned().map(Face::Other))
            .filter(|face| !used.contains(face))
            .collect();
        let fits = |face: &Face| needle.is_empty() || name(face).to_lowercase().contains(&needle);
        let [used, others] = [used, others].map(|faces| {
            faces
                .into_iter()
                .filter(fits)
                .take(FONTS)
                .map(|face| {
                    let label = name(&face);
                    let on = face == now;
                    let icon = match face {
                        Face::Hand => "icons/pen.svg",
                        Face::Code => "icons/code.svg",
                        _ => "icons/type.svg",
                    };
                    let lower = label.to_lowercase();
                    // The names of these cannot be read in their own signs.
                    let typeface = if ["dingbat", "symbol", "emoji", "icon"]
                        .iter()
                        .any(|sign| lower.contains(sign))
                    {
                        family(&Face::Normal, cx)
                    } else {
                        family(&face, cx)
                    };

                    self.menu_row(format!("font-{label}"), Some(icon), "")
                        .child(
                            div()
                                .absolute()
                                .left(px(30.))
                                .right(px(26.))
                                .truncate()
                                .font_family(typeface)
                                .child(label),
                        )
                        .relative()
                        .when(on, |this| {
                            this.child(self.icon("icons/check.svg", 14., look.accent_ink))
                        })
                        .on_click(cx.listener(move |this, _, window, cx| {
                            let face = face.clone();

                            this.restyle(
                                move |element| {
                                    if is_words(element) {
                                        element.set_face(&face);
                                    }
                                },
                                true,
                                window,
                                cx,
                            );
                        }))
                        .into_any_element()
                })
                .collect::<Vec<_>>()
        });
        let head = |text: &'static str| {
            self.dim(text)
                .text_size(px(11.))
                .px_2()
                .pt(px(6.))
                .pb(px(2.))
                .flex_shrink_0()
        };
        let none = used.is_empty() && others.is_empty();
        let high = f32::from(ui.stage.get().size.height);

        self.floating(11.)
            .left(px(left))
            .top(px(120_f32.min((high - 320.).max(8.))))
            .w(px(246.))
            .p(px(6.))
            .flex()
            .flex_col()
            .children(ui.ask.clone().map(|field| {
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .child(self.icon("icons/search.svg", 13., look.ink3))
                    .child(self.boxed(field))
            }))
            .child(
                div()
                    .id("font-list")
                    .max_h(px(300_f32.min((high - 140.).max(100.))))
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .when(!used.is_empty(), |this| {
                        this.child(head("In this scene")).children(used)
                    })
                    .when(!others.is_empty(), |this| {
                        this.child(head("Available fonts")).children(others)
                    })
                    .when(none, |this| this.child(head("No typeface has this name"))),
            )
            .into_any_element()
    }

    // ---- The corners -----------------------------------------------------------------------

    /// The zoom, and undo.
    fn board_corner(&self, ui: &BoardUi, view: bool, cx: &mut Context<Self>) -> AnyElement {
        let small = |act: Act, tip: &'static str, cx: &mut Context<Self>| {
            let can = act.can(ui);

            self.icon_button(
                format!("corner-{act:?}"),
                deed(act).2,
                format!("{tip}   {}", keys_of(act)),
                false,
            )
            .when(!can, |this| this.opacity(0.4))
            .on_click(cx.listener(move |this, _, window, cx| {
                if this.board().is_some_and(|ui| act.can(ui)) {
                    this.act(act, window, cx);
                }
            }))
        };

        div()
            .absolute()
            .left(px(12.))
            .bottom(px(12.))
            .flex()
            .gap_2()
            .child(
                self.floating(9.)
                    .relative()
                    .flex()
                    .items_center()
                    .p(px(3.))
                    .child(small(Act::ZoomOut, "Zoom out", cx))
                    .child(
                        self.chip("zoom-one", false, format!("{}%", (ui.zoom * 100.).round()))
                            .w(px(48.))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.act(Act::ZoomOne, window, cx);
                            })),
                    )
                    .child(small(Act::ZoomIn, "Zoom in", cx))
                    .child(small(Act::Fit, "Show everything", cx)),
            )
            .when(!view, |this| {
                this.child(
                    self.floating(9.)
                        .relative()
                        .flex()
                        .p(px(3.))
                        .child(small(Act::Undo, "Undo", cx))
                        .child(small(Act::Redo, "Redo", cx)),
                )
            })
            .into_any_element()
    }

    /// The way out of looking only, or of the quiet mode.
    fn leave_mode(&self, ui: &BoardUi, cx: &mut Context<Self>) -> AnyElement {
        let (act, name) = if ui.view {
            (Act::View, "Exit view mode   Alt+R")
        } else {
            (Act::Zen, "Exit zen mode   Alt+Z")
        };

        div()
            .absolute()
            .bottom(px(12.))
            .left_0()
            .right_0()
            .flex()
            .justify_center()
            .child(self.floating(9.).relative().p(px(3.)).child(
                self.button("leave-mode", name, false).on_click(cx.listener(
                    move |this, _, window, cx| {
                        this.act(act, window, cx);
                    },
                )),
            ))
            .into_any_element()
    }

    /// How large the board and what is picked are, and where.
    fn numbers(&self, ui: &BoardUi) -> AnyElement {
        let row = |name: &'static str, value: String| {
            div()
                .flex()
                .justify_between()
                .gap_4()
                .child(self.dim(name).text_size(px(11.)))
                .child(div().text_size(px(12.)).child(value))
        };
        let head = |name: &'static str| {
            div()
                .text_size(px(12.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(name)
        };
        let whole = |area: Option<(f64, f64, f64, f64)>| area.unwrap_or_default();
        let all = whole(ui.board.around(&[]));
        let mine = whole(
            ui.only()
                .map(Element::bounds)
                .or_else(|| ui.board.around(&ui.picked)),
        );
        let right = if ui.shelf.is_some() { 12. + 292. } else { 12. };

        self.floating(11.)
            .right(px(right))
            .top(px(56.))
            .w(px(180.))
            .p(px(11.))
            .flex()
            .flex_col()
            .gap(px(4.))
            .child(head("Canvas"))
            .child(row("Things", ui.count_text()))
            .child(row("Width", format!("{:.0}", all.2 - all.0)))
            .child(row("Height", format!("{:.0}", all.3 - all.1)))
            .when(!ui.picked.is_empty(), |this| {
                this.child(self.menu_line())
                    .child(head("Selection"))
                    .child(row("X", format!("{:.0}", mine.0)))
                    .child(row("Y", format!("{:.0}", mine.1)))
                    .child(row("Width", format!("{:.0}", mine.2 - mine.0)))
                    .child(row("Height", format!("{:.0}", mine.3 - mine.1)))
                    .children(ui.only().map(|only| {
                        row(
                            "Angle",
                            format!("{:.0}°", only.angle.to_degrees().rem_euclid(360.)),
                        )
                    }))
            })
            .into_any_element()
    }

    /// What an empty board says.
    pub(super) fn welcome(&self, cx: &mut Context<Self>) -> AnyElement {
        let look = self.look;

        div()
            .absolute()
            .inset_0()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_3()
            .child(
                div()
                    .text_size(px(24.))
                    .font_family(crate::theme::HAND)
                    .text_color(rgb(look.ink2))
                    .child("Draw it. Join it. Done."),
            )
            .child(self.dim("Pick a tool and start drawing"))
            .child(
                self.press_help()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(|this, _, window, cx| this.act(Act::Help, window, cx))),
            )
            .into_any_element()
    }

    fn press_help(&self) -> gpui::Stateful<gpui::Div> {
        let look = self.look;

        rounded_px(div(), 7.)
            .id("welcome-help")
            .flex()
            .items_center()
            .gap_2()
            .px_2()
            .py_1()
            .cursor_pointer()
            .text_size(px(13.))
            .hover(move |style| style.bg(rgba(look.fill2)))
            .child(self.icon("icons/help.svg", 14., look.ink2))
            .child("Help")
            .child(self.dim("?"))
    }
}

/// What stands for no color.
fn checkers(color: u32) -> impl IntoElement {
    let cell = move |on: bool| div().flex_1().when(on, |this| this.bg(rgba(color)));
    let row = move |first: bool| {
        div()
            .flex()
            .flex_1()
            .children((0..4).map(move |at| cell((at % 2 == 0) == first)))
    };

    div()
        .size_full()
        .flex()
        .flex_col()
        .children((0..4).map(move |at| row(at % 2 == 0)))
}

/// What the tool does now.
fn hint(ui: &BoardUi) -> &'static str {
    if ui.using.is_some() {
        return "The mouse and the keys are the page's. Esc or a click beside it to leave";
    }

    if ui.only().is_some_and(super::web::is_page) {
        return "Double-click to use the page";
    }

    if ui.cropping.is_some() {
        return "Drag the corners or the picture. Enter or Esc to finish";
    }

    if ui.drafting.is_some() {
        return "Click for the next point, or the first one to close it. Esc or Enter to finish";
    }

    match (ui.tool, &ui.hold) {
        (_, Some(Hold::Turn { .. })) => "Shift turns in steps of 15°",
        (_, Some(Hold::Stretch { .. })) => "Shift keeps the proportions",
        (_, Some(Hold::Move { .. })) => "Shift moves straight, Alt makes a copy, Ctrl snaps or not",
        (Tool::Hand, _) => "Drag to move the board",
        (Tool::Select, _) if ui.typing.is_some() => "Esc or Ctrl+Enter to finish",
        (Tool::Select, _) if ui.picked.is_empty() => {
            "Drag around things to pick them. Double-click to write. Space and drag to move"
        }
        (Tool::Select, _) => "Double-click or Enter to write. Ctrl+Arrow adds a joined shape",
        (Tool::Arrow | Tool::Line, _) => "Drag for one line, click for many points",
        (Tool::Figure, _) => "Drag to draw. Choose the figure and its corners at the left",
        (Tool::Draw, _) => "Drag to draw",
        (Tool::Text, _) => "Click to write",
        (Tool::Sticky, _) => "Click to put a sticky note",
        (Tool::Eraser, _) => "Drag over what is to go",
        (Tool::Frame, _) => "Drag a frame around things to move them together",
        (Tool::Shape, _) => "Draw a shape by hand; it becomes a clean one",
        (Tool::Laser, _) => "Drag to point at something. It leaves no trace",
        (Tool::Bucket, _) => "Click a shape to fill it",
        (Tool::Lasso, _) => "Draw around things to pick them",
        (Tool::Pick(_), _) => "Click something to take its color",
        _ => "Drag to draw. Shift keeps the sides even",
    }
}
