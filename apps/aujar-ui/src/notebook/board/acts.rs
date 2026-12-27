//! Everything that can be done on a board, in one table: the keys, the menus and the palette
//! all come from it.

use super::{
    BoardUi, Pop, Sheet, Tool, combine::Mix, pictures::embed, retouch::Retouch, web, words_of,
};
use crate::notebook::Notebook;
use aujar_config::NotesBoard;
use aujar_vault::notes::{
    arrange::{Edge, Way},
    board::{At, Board, Element, Shot, Tint},
    mermaid,
};
use gpui::{ClipboardItem, Context, KeyDownEvent, PathPromptOptions, Pixels, Point, Window};

/// Between something and its copy.
const BESIDE: f64 = 16.;
/// How far the page keys go, of what is seen.
const PAGE: f64 = 0.8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Act {
    Use(Tool),
    KeepTool,
    Open,
    Save,
    Export,
    Palette,
    Find,
    Library,
    Help,
    Clear,
    Overlap(bool),
    Mouse(bool),
    Snap,
    Grid,
    Zen,
    View,
    Numbers,
    Binding,
    Midpoints,
    Hints,
    Theme,
    Image,
    Embed,
    Mermaid,
    ZoomIn,
    ZoomOut,
    ZoomOne,
    Fit,
    FitPicked,
    Page(Way),
    Undo,
    Redo,
    All,
    Cut,
    Copy,
    Paste,
    PastePlain,
    CopyPicture,
    CopyLook,
    PasteLook,
    Duplicate,
    Delete,
    ToBack,
    Backward,
    Forward,
    ToFront,
    Align(Edge),
    Spread(bool),
    Flip(bool),
    Group,
    Ungroup,
    Lock,
    UnlockAll,
    Wrap,
    NextKind(bool),
    Write,
    Points,
    Link,
    Rename,
    Keep,
    StrokeColor,
    GroundColor,
    Fonts,
    Smaller,
    Larger,
    Grow(Way),
    Go(Way),
    Combine(Mix),
    Retouch(Retouch),
}

/// What it does, how it is called, its icon, and its keys; the first are those shown.
pub(super) type Deed = (Act, &'static str, &'static str, &'static [&'static str]);

pub(super) const DEEDS: &[Deed] = &[
    (Act::Use(Tool::Hand), "Hand", "icons/hand.svg", &["h"]),
    (
        Act::Use(Tool::Select),
        "Selection",
        "icons/pointer.svg",
        &["v", "1"],
    ),
    (
        Act::Use(Tool::Rectangle),
        "Rectangle",
        "icons/square.svg",
        &["r", "2"],
    ),
    (
        Act::Use(Tool::Diamond),
        "Diamond",
        "icons/diamond.svg",
        &["d", "3"],
    ),
    (
        Act::Use(Tool::Ellipse),
        "Ellipse",
        "icons/ellipse.svg",
        &["o", "4"],
    ),
    (
        Act::Use(Tool::Arrow),
        "Arrow",
        "icons/arrow.svg",
        &["a", "5"],
    ),
    (Act::Use(Tool::Line), "Line", "icons/line.svg", &["l", "6"]),
    (Act::Use(Tool::Draw), "Draw", "icons/pen.svg", &["p", "7"]),
    (Act::Use(Tool::Text), "Text", "icons/type.svg", &["t", "8"]),
    (
        Act::Use(Tool::Sticky),
        "Sticky note",
        "icons/sticky.svg",
        &["n"],
    ),
    (
        Act::Use(Tool::Figure),
        "Polygon, star or gear",
        "icons/star.svg",
        &["y"],
    ),
    (
        Act::Combine(Mix::Join),
        "Join shapes",
        "icons/mix-join.svg",
        &["ctrl+alt+u"],
    ),
    (
        Act::Combine(Mix::Cut),
        "Cut the upper shapes out",
        "icons/mix-cut.svg",
        &["ctrl+alt+s"],
    ),
    (
        Act::Combine(Mix::Meet),
        "Keep where shapes meet",
        "icons/mix-meet.svg",
        &["ctrl+alt+i"],
    ),
    (
        Act::Combine(Mix::Except),
        "Leave out where shapes meet",
        "icons/mix-except.svg",
        &["ctrl+alt+x"],
    ),
    (
        Act::Retouch(Retouch::CutOut),
        "Remove background",
        "icons/cut-out.svg",
        &["ctrl+alt+b"],
    ),
    (
        Act::Retouch(Retouch::Pencil),
        "Turn into a pencil drawing",
        "icons/sketchy.svg",
        &[],
    ),
    (Act::Image, "Insert image", "icons/image.svg", &["9"]),
    (
        Act::Use(Tool::Eraser),
        "Eraser",
        "icons/eraser.svg",
        &["e", "0"],
    ),
    (
        Act::Use(Tool::Frame),
        "Frame tool",
        "icons/frame.svg",
        &["f"],
    ),
    (
        Act::Use(Tool::Laser),
        "Laser pointer",
        "icons/laser.svg",
        &["k"],
    ),
    (
        Act::Use(Tool::Bucket),
        "Bucket fill",
        "icons/bucket.svg",
        &["b"],
    ),
    (
        Act::Use(Tool::Shape),
        "Draw to shape",
        "icons/shapes.svg",
        &["shift+x"],
    ),
    (
        Act::Use(Tool::Lasso),
        "Lasso selection",
        "icons/lasso.svg",
        &[],
    ),
    (
        Act::Use(Tool::Pick(false)),
        "Pick stroke color from canvas",
        "icons/eyedropper.svg",
        &["i", "shift+s"],
    ),
    (
        Act::Use(Tool::Pick(true)),
        "Pick background color from canvas",
        "icons/eyedropper.svg",
        &["shift+g"],
    ),
    (
        Act::KeepTool,
        "Keep selected tool active",
        "icons/lock.svg",
        &["q"],
    ),
    (
        Act::Points,
        "Edit line/arrow points",
        "icons/line.svg",
        &["ctrl+enter"],
    ),
    (
        Act::Write,
        "Edit text/add label",
        "icons/type.svg",
        &["enter"],
    ),
    (
        Act::NextKind(false),
        "Toggle shape type",
        "icons/shapes.svg",
        &["tab"],
    ),
    (
        Act::NextKind(true),
        "Toggle shape type, backwards",
        "icons/shapes.svg",
        &["shift+tab"],
    ),
    (Act::Embed, "Web embed", "icons/code.svg", &[]),
    (Act::Mermaid, "Mermaid to Excalidraw", "icons/flow.svg", &[]),
    (Act::Open, "Open", "icons/folder.svg", &["ctrl+o"]),
    (Act::Save, "Save to...", "icons/save.svg", &["ctrl+shift+s"]),
    (
        Act::Export,
        "Export image...",
        "icons/image.svg",
        &["ctrl+shift+e"],
    ),
    (
        Act::Palette,
        "Command palette",
        "icons/terminal.svg",
        &["ctrl+/", "ctrl+shift+p"],
    ),
    (Act::Find, "Find on canvas", "icons/search.svg", &["ctrl+f"]),
    (Act::Library, "Library", "icons/book.svg", &[]),
    (Act::Help, "Help", "icons/help.svg", &["?"]),
    (
        Act::Clear,
        "Reset the canvas",
        "icons/trash.svg",
        &["ctrl+delete"],
    ),
    (
        Act::ZoomIn,
        "Zoom in",
        "icons/zoom-in.svg",
        &["ctrl++", "ctrl+="],
    ),
    (Act::ZoomOut, "Zoom out", "icons/zoom-out.svg", &["ctrl+-"]),
    (
        Act::ZoomOne,
        "Reset zoom",
        "icons/actual-size.svg",
        &["ctrl+0"],
    ),
    (
        Act::Fit,
        "Zoom to fit all elements",
        "icons/maximize.svg",
        &["shift+1"],
    ),
    (
        Act::FitPicked,
        "Zoom to selection",
        "icons/maximize.svg",
        &["shift+2"],
    ),
    (
        Act::Page(Way::Up),
        "Move page up",
        "icons/move.svg",
        &["pageup"],
    ),
    (
        Act::Page(Way::Down),
        "Move page down",
        "icons/move.svg",
        &["pagedown"],
    ),
    (
        Act::Page(Way::Left),
        "Move page left",
        "icons/move.svg",
        &["shift+pageup"],
    ),
    (
        Act::Page(Way::Right),
        "Move page right",
        "icons/move.svg",
        &["shift+pagedown"],
    ),
    (Act::Zen, "Zen mode", "icons/minimize.svg", &["alt+z"]),
    (
        Act::Snap,
        "Snap to objects",
        "icons/edge-center.svg",
        &["alt+s"],
    ),
    (Act::Grid, "Toggle grid", "icons/grid.svg", &["ctrl+'"]),
    (Act::View, "View mode", "icons/eye.svg", &["alt+r"]),
    (
        Act::Theme,
        "Toggle light/dark theme",
        "icons/moon.svg",
        &["alt+shift+d"],
    ),
    (
        Act::Numbers,
        "Canvas & Shape properties",
        "icons/sliders.svg",
        &["alt+/"],
    ),
    (Act::Binding, "Arrow binding", "icons/arrow.svg", &[]),
    (
        Act::Midpoints,
        "Snap to midpoints",
        "icons/edge-middle.svg",
        &[],
    ),
    (Act::Hints, "Toolbar hints", "icons/info.svg", &[]),
    (
        Act::Grow(Way::Right),
        "Create a flowchart from a shape",
        "icons/flow.svg",
        &["ctrl+right"],
    ),
    (
        Act::Grow(Way::Left),
        "Create a flowchart from a shape, left",
        "icons/flow.svg",
        &["ctrl+left"],
    ),
    (
        Act::Grow(Way::Up),
        "Create a flowchart from a shape, up",
        "icons/flow.svg",
        &["ctrl+up"],
    ),
    (
        Act::Grow(Way::Down),
        "Create a flowchart from a shape, down",
        "icons/flow.svg",
        &["ctrl+down"],
    ),
    (
        Act::Go(Way::Right),
        "Navigate a flowchart",
        "icons/flow.svg",
        &["alt+right"],
    ),
    (
        Act::Go(Way::Left),
        "Navigate a flowchart, left",
        "icons/flow.svg",
        &["alt+left"],
    ),
    (
        Act::Go(Way::Up),
        "Navigate a flowchart, up",
        "icons/flow.svg",
        &["alt+up"],
    ),
    (
        Act::Go(Way::Down),
        "Navigate a flowchart, down",
        "icons/flow.svg",
        &["alt+down"],
    ),
    (
        Act::Delete,
        "Delete",
        "icons/trash.svg",
        &["delete", "backspace"],
    ),
    (Act::Cut, "Cut", "icons/scissors.svg", &["ctrl+x"]),
    (Act::Copy, "Copy", "icons/copy.svg", &["ctrl+c"]),
    (Act::Paste, "Paste", "icons/clipboard.svg", &["ctrl+v"]),
    (
        Act::PastePlain,
        "Paste as plaintext",
        "icons/clipboard.svg",
        &["ctrl+shift+v"],
    ),
    (Act::All, "Select all", "icons/selection.svg", &["ctrl+a"]),
    (
        Act::CopyPicture,
        "Copy to clipboard as PNG",
        "icons/image.svg",
        &["alt+shift+c"],
    ),
    (
        Act::CopyLook,
        "Copy styles",
        "icons/palette.svg",
        &["ctrl+alt+c"],
    ),
    (
        Act::PasteLook,
        "Paste styles",
        "icons/palette.svg",
        &["ctrl+alt+v"],
    ),
    (
        Act::ToBack,
        "Send to back",
        "icons/to-back.svg",
        &["ctrl+shift+["],
    ),
    (
        Act::ToFront,
        "Bring to front",
        "icons/to-front.svg",
        &["ctrl+shift+]"],
    ),
    (
        Act::Backward,
        "Send backward",
        "icons/backward.svg",
        &["ctrl+["],
    ),
    (
        Act::Forward,
        "Bring forward",
        "icons/forward.svg",
        &["ctrl+]"],
    ),
    (
        Act::Align(Edge::Top),
        "Align top",
        "icons/edge-top.svg",
        &["ctrl+shift+up"],
    ),
    (
        Act::Align(Edge::Bottom),
        "Align bottom",
        "icons/edge-bottom.svg",
        &["ctrl+shift+down"],
    ),
    (
        Act::Align(Edge::Left),
        "Align left",
        "icons/edge-left.svg",
        &["ctrl+shift+left"],
    ),
    (
        Act::Align(Edge::Right),
        "Align right",
        "icons/edge-right.svg",
        &["ctrl+shift+right"],
    ),
    (
        Act::Align(Edge::Center),
        "Center horizontally",
        "icons/edge-center.svg",
        &[],
    ),
    (
        Act::Align(Edge::Middle),
        "Center vertically",
        "icons/edge-middle.svg",
        &[],
    ),
    (
        Act::Spread(true),
        "Distribute horizontally",
        "icons/spread-across.svg",
        &[],
    ),
    (
        Act::Spread(false),
        "Distribute vertically",
        "icons/spread-down.svg",
        &[],
    ),
    (
        Act::Duplicate,
        "Duplicate",
        "icons/duplicate.svg",
        &["ctrl+d"],
    ),
    (
        Act::Lock,
        "Lock/unlock selection",
        "icons/lock.svg",
        &["ctrl+shift+l"],
    ),
    (Act::UnlockAll, "Unlock all", "icons/unlock.svg", &[]),
    (Act::Undo, "Undo", "icons/undo.svg", &["ctrl+z"]),
    (
        Act::Redo,
        "Redo",
        "icons/redo.svg",
        &["ctrl+y", "ctrl+shift+z"],
    ),
    (
        Act::Group,
        "Group selection",
        "icons/group.svg",
        &["ctrl+g"],
    ),
    (
        Act::Ungroup,
        "Ungroup selection",
        "icons/ungroup.svg",
        &["ctrl+shift+g"],
    ),
    (
        Act::Wrap,
        "Wrap or unwrap selection",
        "icons/frame.svg",
        &["w"],
    ),
    (
        Act::Flip(true),
        "Flip horizontal",
        "icons/flip-across.svg",
        &["shift+h"],
    ),
    (
        Act::Flip(false),
        "Flip vertical",
        "icons/flip-down.svg",
        &["shift+v"],
    ),
    (
        Act::StrokeColor,
        "Show stroke color picker",
        "icons/palette.svg",
        &["s"],
    ),
    (
        Act::GroundColor,
        "Show background color picker",
        "icons/palette.svg",
        &["g"],
    ),
    (
        Act::Fonts,
        "Show font picker",
        "icons/type.svg",
        &["shift+f"],
    ),
    (
        Act::Smaller,
        "Decrease font size",
        "icons/minus.svg",
        &["ctrl+shift+,"],
    ),
    (
        Act::Larger,
        "Increase font size",
        "icons/plus.svg",
        &["ctrl+shift+."],
    ),
    (Act::Link, "Link", "icons/link.svg", &["ctrl+l"]),
    (Act::Rename, "Rename frame", "icons/pen.svg", &[]),
    (Act::Keep, "Add to library", "icons/book.svg", &[]),
];

/// What a key is on the keyboard, under the sign it makes with Shift. On Linux the sign comes.
const SIGNS: [(&str, &str); 14] = [
    ("!", "1"),
    ("@", "2"),
    ("#", "3"),
    ("$", "4"),
    ("%", "5"),
    ("^", "6"),
    ("&", "7"),
    ("(", "9"),
    (")", "0"),
    ("{", "["),
    ("}", "]"),
    ("\"", "'"),
    ("<", ","),
    (">", "."),
];

/// A key press as the table writes it: `ctrl+alt+shift+k`. Cmd is Ctrl.
fn pressed(event: &KeyDownEvent) -> String {
    let stroke = &event.keystroke;
    let modifiers = &stroke.modifiers;
    let plain = SIGNS
        .iter()
        .find(|(sign, _)| *sign == stroke.key)
        .map(|(_, key)| *key);
    let key = plain.unwrap_or(&stroke.key).to_lowercase();
    // These are written as the sign they are.
    let sign = matches!(key.as_str(), "?" | "+");
    let mut out = String::new();

    if modifiers.control || modifiers.platform {
        out.push_str("ctrl+");
    }

    if modifiers.alt {
        out.push_str("alt+");
    }

    if (modifiers.shift && !sign) || plain.is_some() {
        out.push_str("shift+");
    }

    if key == "/" && modifiers.shift && !modifiers.control && !modifiers.alt {
        return "?".to_owned();
    }

    out + &key
}

/// `ctrl+shift+s` as people read it: `Ctrl+Shift+S`.
pub(super) fn key_text(keys: &str) -> String {
    let (before, last) = match keys.strip_suffix("++") {
        Some(before) => (before, "+"),
        None => keys.rsplit_once('+').unwrap_or(("", keys)),
    };

    before
        .split('+')
        .filter(|part| !part.is_empty())
        .chain([last])
        .map(|part| match part {
            "left" => "←".to_owned(),
            "right" => "→".to_owned(),
            "up" => "↑".to_owned(),
            "down" => "↓".to_owned(),
            "pageup" => "PgUp".to_owned(),
            "pagedown" => "PgDn".to_owned(),
            part => {
                let mut letters = part.chars();

                letters
                    .next()
                    .map(|first| first.to_uppercase().collect::<String>() + letters.as_str())
                    .unwrap_or_default()
            }
        })
        .collect::<Vec<_>>()
        .join("+")
}

pub(super) fn deed(act: Act) -> Deed {
    DEEDS
        .iter()
        .find(|deed| deed.0 == act)
        .copied()
        .unwrap_or((act, "", "icons/more.svg", &[]))
}

/// The keys of something, as people read them; empty without any.
pub(super) fn keys_of(act: Act) -> String {
    deed(act)
        .3
        .first()
        .map(|keys| key_text(keys))
        .unwrap_or_default()
}

impl Act {
    /// Whether it changes nothing on the board, and so can be done while it is only looked at.
    fn is_calm(self) -> bool {
        matches!(
            self,
            Self::Use(Tool::Hand | Tool::Select | Tool::Laser)
                | Self::Save
                | Self::Export
                | Self::Palette
                | Self::Find
                | Self::Help
                | Self::Grid
                | Self::Zen
                | Self::View
                | Self::Numbers
                | Self::Theme
                | Self::Mouse(_)
                | Self::ZoomIn
                | Self::ZoomOut
                | Self::ZoomOne
                | Self::Fit
                | Self::Page(_)
                | Self::CopyPicture
        )
    }

    /// Whether there is something for it to do now.
    pub(super) fn can(self, ui: &BoardUi) -> bool {
        let shape = |test: fn(&Element) -> bool| ui.only().is_some_and(test);

        match self {
            Self::FitPicked
            | Self::Cut
            | Self::Copy
            | Self::CopyLook
            | Self::Duplicate
            | Self::Delete
            | Self::ToBack
            | Self::Backward
            | Self::Forward
            | Self::ToFront
            | Self::Lock
            | Self::Wrap
            | Self::Flip(_)
            | Self::Link
            | Self::Keep => !ui.picked.is_empty(),
            Self::PasteLook => !ui.picked.is_empty() && ui.dressed.is_some(),
            Self::Align(_) => ui.picked.len() > 1,
            Self::Spread(_) => ui.picked.len() > 2,
            Self::Group => ui.picked.len() > 1 && ui.board.can_group(&ui.picked),
            Self::Ungroup => ui.board.has_group(&ui.picked),
            Self::Undo => !ui.undo.is_empty(),
            Self::Redo => !ui.redo.is_empty(),
            Self::UnlockAll => !ui.board.locked().is_empty(),
            Self::Clear | Self::Fit | Self::All | Self::Export | Self::CopyPicture => {
                !ui.board.elements.is_empty()
            }
            Self::NextKind(_) => {
                matches!(
                    ui.tool,
                    Tool::Rectangle | Tool::Diamond | Tool::Ellipse | Tool::Arrow | Tool::Line
                ) || ui.picked.iter().any(|id| {
                    ui.board.get(id).is_some_and(|element| {
                        element.is_shape() || matches!(element.kind.as_str(), "line" | "arrow")
                    })
                })
            }
            Self::Write => shape(|element| {
                element.is_shape() || matches!(element.kind.as_str(), "text" | "arrow" | "line")
            }),
            Self::Points => shape(|element| element.is_line() && element.kind != "freedraw"),
            Self::Rename => shape(|element| element.kind == "frame"),
            Self::Grow(_) | Self::Go(_) => shape(Element::is_shape),
            Self::Combine(_) => ui.can_combine(),
            Self::Retouch(_) => ui.picked.iter().any(|id| {
                ui.board
                    .get(id)
                    .is_some_and(|element| element.file().is_some())
            }),
            _ => true,
        }
    }

    /// Whether it is a switch that is on.
    pub(super) fn is_on(self, ui: &BoardUi, prefs: NotesBoard) -> Option<bool> {
        Some(match self {
            Self::KeepTool => ui.locked,
            Self::Zen => ui.zen,
            Self::View => ui.view,
            Self::Snap => prefs.snap,
            Self::Grid => prefs.grid,
            Self::Numbers => prefs.numbers,
            Self::Binding => prefs.binding,
            Self::Midpoints => prefs.midpoints,
            Self::Hints => prefs.hints,
            Self::Overlap(overlap) => prefs.overlap == overlap,
            Self::Mouse(mouse) => prefs.mouse == mouse,
            _ => return None,
        })
    }
}

impl BoardUi {
    /// Open the menu of what is there; a thing that is locked too, or it could not be unlocked.
    pub(super) fn open_context(&mut self, at: At, position: Point<Pixels>) {
        let near = super::NEAR / self.zoom;
        let origin = self.stage.get().origin;
        let hit = self.board.hits(at, near).next().map(str::to_owned);

        match hit {
            Some(id) if !self.picked.contains(&id) => self.picked = self.board.with_groups(&[id]),
            Some(_) => {}
            None => {
                let inside = self.frame().is_some_and(|(area, _)| {
                    at.0 > area.0 && at.0 < area.2 && at.1 > area.1 && at.1 < area.3
                });

                if !inside {
                    self.picked.clear();
                }
            }
        }

        self.finish_line();
        self.tool = Tool::Select;
        self.pop = Some(Pop::Context(position - origin));
    }

    /// The ways the picked shapes are joined, one step from the picked one.
    fn go(&mut self, way: Way) {
        let next = self
            .only()
            .and_then(|only| self.board.neighbor(&only.id, way));

        if let Some(id) = next {
            self.picked = vec![id];
            self.show_picked();
        }
    }

    /// Bring what is picked into sight, when it is not.
    pub(super) fn show_picked(&mut self) {
        let Some((left, top, right, bottom)) = self
            .board
            .around(&self.picked)
            .filter(|_| !self.picked.is_empty())
        else {
            return;
        };
        let (wide, high) = self.room();
        let (wide, high) = (wide / self.zoom, high / self.zoom);
        let (x, y) = self.offset;

        if left < x || top < y || right > x + wide || bottom > y + high {
            self.offset = (
                f64::midpoint(left, right) - wide / 2.,
                f64::midpoint(top, bottom) - high / 2.,
            );
        }
    }

    /// Where pasted things go: under the mouse, or in the middle.
    fn target(&self) -> At {
        let stage = self.stage.get();

        self.mouse
            .filter(|mouse| stage.contains(mouse))
            .map_or_else(|| self.middle(), |mouse| self.at(mouse))
    }
}

impl Notebook {
    // ---- Keys ------------------------------------------------------------------------------

    pub(in crate::notebook) fn board_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.focus_handle.is_focused(window) && self.page_key(event, cx) {
            return true;
        }

        let keys = pressed(event);
        let fixed = self.is_fixed();
        let own = self.focus_handle.is_focused(window);
        let Some(ui) = self.board_mut() else {
            return false;
        };

        if ui.typing.is_some() && !own {
            return match keys.as_str() {
                "ctrl+enter" => {
                    self.keep_board_text(window, cx);
                    window.focus(&self.focus_handle, cx);
                    cx.notify();
                    true
                }
                _ => false,
            };
        }

        // Not while a title, a name or a tag is typed.
        if !own {
            return false;
        }

        let step = if event.keystroke.modifiers.shift {
            10.
        } else {
            1.
        };
        let way = match event.keystroke.key.as_str() {
            "left" => Some((-step, 0.)),
            "right" => Some((step, 0.)),
            "up" => Some((0., -step)),
            "down" => Some((0., step)),
            _ => None,
        };

        match keys.trim_start_matches("shift+") {
            "escape" => {
                if ui.close() {
                    // One thing at a time.
                } else if ui.picked.is_empty() && ui.tool == Tool::Select {
                    return false;
                } else {
                    ui.picked.clear();
                    ui.tool = Tool::Select;
                }

                cx.notify();
                return true;
            }
            "enter" if ui.drafting.is_some() || ui.points.is_some() || ui.cropping.is_some() => {
                ui.close();
                cx.notify();
                return true;
            }
            "space" => {
                ui.space = true;
                cx.notify();
                return true;
            }
            "left" | "right" | "up" | "down" => {
                if let Some(by) = way {
                    self.nudge(by, fixed, cx);
                }

                return true;
            }
            _ => {}
        }

        let Some((act, ..)) = DEEDS
            .iter()
            .find(|(_, _, _, with)| with.contains(&keys.as_str()))
        else {
            return false;
        };
        let act = *act;

        // The window has these keys when there is nothing for them here.
        if !act.can(ui) && matches!(act, Act::NextKind(_)) {
            return false;
        }

        if act.can(ui) && (act.is_calm() || !(ui.view || fixed)) {
            ui.pop = None;
            self.act(act, window, cx);
        }

        cx.notify();
        true
    }

    /// The arrow keys: what is picked goes, else the board.
    fn nudge(&mut self, by: At, fixed: bool, cx: &mut Context<Self>) {
        let grid = self.settings.notes.board.grid;
        let Some(ui) = self.board_mut() else {
            return;
        };

        if ui.picked.is_empty() || ui.view || fixed {
            ui.offset.0 += by.0 * 30. / ui.zoom;
            ui.offset.1 += by.1 * 30. / ui.zoom;
        } else {
            let ids = ui.board.with_frames(&ui.picked);
            // On a grid one step is a line of it.
            let far = if grid { super::GRID } else { 1. };

            ui.remember();
            ui.board.move_by(&ids, by.0 * far, by.1 * far);
            ui.board.settle(&ids);
            self.note_changed(cx);
        }

        cx.notify();
    }

    // ---- What can be done ------------------------------------------------------------------

    /// Change the board, as one step to undo.
    fn alter(&mut self, change: impl FnOnce(&mut BoardUi), cx: &mut Context<Self>) {
        if let Some(ui) = self.board_mut() {
            ui.remember();
            change(ui);
            self.note_changed(cx);
        }

        cx.notify();
    }

    fn prefer(&mut self, change: impl FnOnce(&mut NotesBoard), cx: &mut Context<Self>) {
        self.set(|settings| change(&mut settings.notes.board), cx);
        cx.notify();
    }

    pub(super) fn act(&mut self, act: Act, window: &mut Window, cx: &mut Context<Self>) {
        self.keep_board_text(window, cx);

        let Some(ui) = self.board_mut() else {
            return;
        };

        cx.notify();

        match act {
            Act::Use(tool) => {
                ui.take_tool(tool);
                window.focus(&self.focus_handle, cx);
            }
            Act::KeepTool => ui.locked = !ui.locked,
            Act::Open => self.open_board_file(window, cx),
            Act::Save => self.save_board_file(cx),
            Act::Export => {
                let dark = self.look.dark;

                if let Some(ui) = self.board_mut() {
                    ui.export.dark = dark;
                    ui.export.only = !ui.picked.is_empty();
                }

                self.open_sheet(Sheet::Export, window, cx);
            }
            Act::Palette => self.open_sheet(Sheet::Palette, window, cx),
            Act::Find => self.find_on_board(window, cx),
            Act::Library => self.open_library(cx),
            Act::Help => ui.sheet = Some(Sheet::Help),
            Act::Clear => self.ask(crate::notebook::Confirm::ClearBoard, window, cx),
            Act::Overlap(overlap) => self.prefer(|prefs| prefs.overlap = overlap, cx),
            Act::Mouse(mouse) => self.prefer(|prefs| prefs.mouse = mouse, cx),
            Act::Snap => self.prefer(|prefs| prefs.snap = !prefs.snap, cx),
            Act::Grid => self.prefer(|prefs| prefs.grid = !prefs.grid, cx),
            Act::Numbers => self.prefer(|prefs| prefs.numbers = !prefs.numbers, cx),
            Act::Binding => self.prefer(|prefs| prefs.binding = !prefs.binding, cx),
            Act::Midpoints => self.prefer(|prefs| prefs.midpoints = !prefs.midpoints, cx),
            Act::Hints => self.prefer(|prefs| prefs.hints = !prefs.hints, cx),
            Act::Zen => ui.zen = !ui.zen,
            Act::View => {
                ui.view = !ui.view;
                ui.take_tool(Tool::Select);
                ui.picked.clear();
            }
            Act::Theme => self.switch_theme(cx),
            Act::Image => self.choose_pictures(window, cx),
            Act::Embed => self.open_sheet(Sheet::Embed, window, cx),
            Act::Mermaid => self.open_sheet(Sheet::Mermaid, window, cx),
            Act::ZoomIn => ui.zoom_to(ui.zoom * 1.1, ui.middle()),
            Act::ZoomOut => ui.zoom_to(ui.zoom / 1.1, ui.middle()),
            Act::ZoomOne => ui.zoom_to(1., ui.middle()),
            Act::Fit => ui.fit(&[], 1.),
            Act::FitPicked => {
                let picked = ui.picked.clone();

                ui.fit(&picked, 2.);
            }
            Act::Page(way) => {
                let (wide, high) = ui.room();
                let (x, y) = (wide * PAGE / ui.zoom, high * PAGE / ui.zoom);

                match way {
                    Way::Left => ui.offset.0 -= x,
                    Way::Right => ui.offset.0 += x,
                    Way::Up => ui.offset.1 -= y,
                    Way::Down => ui.offset.1 += y,
                }
            }
            Act::Undo => self.board_step(false, cx),
            Act::Redo => self.board_step(true, cx),
            Act::All => {
                ui.picked = ui
                    .board
                    .elements
                    .iter()
                    .filter(|element| element.container_id.is_none() && !element.is_locked())
                    .map(|element| element.id.clone())
                    .collect();
                ui.tool = Tool::Select;
            }
            Act::Cut => {
                self.copy_drawn(cx);
                self.drop_drawn(cx);
            }
            Act::Copy => self.copy_drawn(cx),
            Act::Paste => self.paste_drawn(false, window, cx),
            Act::PastePlain => self.paste_drawn(true, window, cx),
            Act::CopyPicture => self.copy_picture(cx),
            Act::CopyLook => {
                ui.dressed = ui
                    .picked
                    .first()
                    .and_then(|id| Some((ui.board.get(id)?.clone(), ui.board.label(id).cloned())));
                self.say("Styles copied");
            }
            Act::PasteLook => {
                if let Some((look, label)) = ui.dressed.clone() {
                    let picked = ui.picked.clone();

                    self.alter(|ui| ui.board.dress(&picked, &look, label.as_ref()), cx);
                    self.refit(window, cx);
                }
            }
            Act::Duplicate => {
                let ids = ui.board.with_frames(&ui.picked);
                let copy = ui.board.copy(&ids);

                self.put_drawn(&Board::of(copy), None, cx);
            }
            Act::Delete => self.drop_drawn(cx),
            Act::ToBack | Act::ToFront => {
                let picked = ui.picked.clone();

                self.alter(|ui| ui.board.stack(&picked, act == Act::ToBack), cx);
            }
            Act::Backward | Act::Forward => {
                let picked = ui.picked.clone();

                self.alter(|ui| ui.board.step(&picked, act == Act::Forward), cx);
            }
            Act::Align(edge) => {
                let picked = ui.picked.clone();

                self.alter(|ui| ui.board.align(&picked, edge), cx);
            }
            Act::Spread(across) => {
                let picked = ui.picked.clone();

                self.alter(|ui| ui.board.spread(&picked, across), cx);
            }
            Act::Flip(across) => {
                let picked = ui.picked.clone();

                self.alter(|ui| ui.board.flip(&picked, across), cx);
            }
            Act::Group => {
                let picked = ui.picked.clone();

                self.alter(|ui| ui.board.group(&picked), cx);
            }
            Act::Ungroup => {
                let picked = ui.picked.clone();

                self.alter(|ui| ui.board.ungroup(&picked), cx);
            }
            Act::Lock => {
                let picked = ui.picked.clone();
                let locked = picked
                    .iter()
                    .filter_map(|id| ui.board.get(id))
                    .all(Element::is_locked);

                self.alter(
                    |ui| {
                        ui.board.set_locked(&picked, !locked);

                        if !locked {
                            ui.picked.clear();
                        }
                    },
                    cx,
                );
            }
            Act::UnlockAll => {
                let locked = ui.board.locked();

                self.alter(
                    |ui| {
                        ui.board.set_locked(&locked, false);
                        ui.picked = locked;
                    },
                    cx,
                );
            }
            Act::Wrap => {
                let picked = ui.picked.clone();

                self.alter(|ui| ui.picked = ui.board.wrap(&picked), cx);
            }
            Act::NextKind(back) => self.next_kind(back, cx),
            Act::Write => {
                if let Some(id) = ui.only().map(|only| only.id.clone()) {
                    self.write_in(&id, window, cx);
                }
            }
            Act::Points => ui.points = ui.only().map(|only| only.id.clone()),
            Act::Link => self.open_sheet(Sheet::Link, window, cx),
            Act::Rename => self.open_sheet(Sheet::Name, window, cx),
            Act::Keep => self.keep_drawn(cx),
            Act::StrokeColor => self.open_pop(Pop::Stroke, window, cx),
            Act::GroundColor => self.open_pop(Pop::Ground, window, cx),
            Act::Fonts => self.open_pop(Pop::Fonts, window, cx),
            Act::Smaller | Act::Larger => {
                let by = if act == Act::Larger { 1.1 } else { 1. / 1.1 };

                ui.restyle(|element| {
                    if element.font_size > 0. {
                        element.font_size = (element.font_size * by).round().clamp(6., 400.);
                    }
                });
                self.refit(window, cx);
            }
            Act::Grow(way) => self.grow(way, window, cx),
            Act::Go(way) => ui.go(way),
            Act::Combine(mix) => {
                if ui.combine(mix) {
                    self.note_changed(cx);
                } else {
                    self.fail("Nothing would be left of these shapes");
                }
            }
            Act::Retouch(how) => self.retouch(how, cx),
        }
    }

    /// Measure the words of what is picked again, after they look different.
    pub(super) fn refit(&mut self, window: &Window, cx: &mut Context<Self>) {
        if let Some(ui) = self.board_mut()
            && !ui.picked.is_empty()
        {
            let picked = ui.picked.clone();

            ui.fit_words(&picked, window, cx);
            self.note_changed(cx);
        }

        cx.notify();
    }

    /// The next kind of what is picked, or of the tool.
    fn next_kind(&mut self, back: bool, cx: &mut Context<Self>) {
        const SHAPES: [Tool; 3] = [Tool::Rectangle, Tool::Diamond, Tool::Ellipse];

        let Some(ui) = self.board_mut() else {
            return;
        };

        if let Some(at) = SHAPES.iter().position(|tool| *tool == ui.tool) {
            ui.tool = SHAPES[(at + if back { 2 } else { 1 }) % 3];
        } else if ui.tool == Tool::Arrow {
            ui.tool = Tool::Line;
        } else if ui.tool == Tool::Line {
            ui.tool = Tool::Arrow;
        } else {
            let picked = ui.picked.clone();

            self.alter(|ui| ui.board.next_kind(&picked, back), cx);
        }
    }

    /// One more shape joined to the picked one.
    fn grow(&mut self, way: Way, window: &Window, cx: &mut Context<Self>) {
        let Some(id) = self
            .board()
            .and_then(BoardUi::only)
            .map(|only| only.id.clone())
        else {
            return;
        };

        self.alter(
            |ui| {
                if let Some(new) = ui.board.sprout(&id, way) {
                    ui.picked = vec![new];
                    ui.show_picked();
                }
            },
            cx,
        );
        self.refit(window, cx);
    }

    fn board_step(&mut self, again: bool, cx: &mut Context<Self>) {
        let Some(ui) = self.board_mut() else {
            return;
        };
        let (from, to) = if again {
            (&mut ui.redo, &mut ui.undo)
        } else {
            (&mut ui.undo, &mut ui.redo)
        };

        if let Some(board) = from.pop() {
            to.push(std::mem::replace(&mut ui.board, board));
            ui.picked.retain(|id| ui.board.get(id).is_some());
            ui.typing = None;
            ui.hold = None;
            ui.drafting = None;
            ui.cropping = None;
            ui.points = None;
            ui.touched = true;
            // As it was, answers too: nothing follows from this.
            self.work_out(false, cx);
            self.note_changed(cx);
        }

        cx.notify();
    }

    /// Take everything off the board. Ctrl+Z brings it back.
    pub(in crate::notebook) fn clear_board(&mut self, cx: &mut Context<Self>) {
        self.alter(
            |ui| {
                ui.board.elements.clear();
                ui.picked.clear();
                ui.tool = Tool::Select;
            },
            cx,
        );
    }

    // ---- The clipboard ---------------------------------------------------------------------

    /// Copy what is picked, as Excalidraw does: it can be pasted there.
    fn copy_drawn(&mut self, cx: &mut Context<Self>) {
        let notes_file = self.notes.path().to_owned();
        let Some(ui) = self.board().filter(|ui| !ui.picked.is_empty()) else {
            return;
        };
        let mut board = Board::of(ui.board.copy(&ui.board.with_frames(&ui.picked)));

        board.take_files(&ui.board);

        let text = board
            .to_excalidraw(|path| embed(&notes_file, path))
            .replacen(
                "\"type\": \"excalidraw\"",
                "\"type\": \"excalidraw/clipboard\"",
                1,
            );

        cx.write_to_clipboard(ClipboardItem::new_string(text));
    }

    fn paste_drawn(&mut self, plain: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(item) = cx.read_from_clipboard() else {
            return;
        };
        let Some(at) = self.board().map(BoardUi::target) else {
            return;
        };
        let text = item.text().unwrap_or_default();

        if text.trim().is_empty() {
            if let Some((bytes, extension)) = crate::notebook::document::picture(&item) {
                self.put_pictures(
                    move || vec![Ok((bytes, extension.to_owned()))],
                    Some(at),
                    window,
                    cx,
                );
            }

            return;
        }

        if !plain {
            if let Ok(mut board) = Board::parse(&text)
                && !board.elements.is_empty()
            {
                // The pictures this board has already are not kept again.
                if let Some(ui) = self.board() {
                    let mut known = Board::default();

                    known.take_files(&ui.board);
                    known.take_files(&board);
                    board.files = known.files;
                }

                self.keep_pictures(&mut board);
                self.put_drawn(&board, Some(at), cx);
                return;
            }

            if let Ok(board) = mermaid::read(&text) {
                self.put_drawn(&board, Some(at), cx);
                self.refit(window, cx);
                return;
            }
        }

        self.write_at(at, window, cx);

        if let Some(area) = self
            .board()
            .and_then(|ui| ui.typing.as_ref().map(|(_, area)| area.clone()))
        {
            area.update(cx, |area, cx| area.set_text(text.trim(), cx));
        }

        self.keep_board_text(window, cx);
        window.focus(&self.focus_handle, cx);
    }

    /// Put copies of these on the board: around `at`, or beside where they are.
    pub(super) fn put_drawn(&mut self, board: &Board, at: Option<At>, cx: &mut Context<Self>) {
        let Some(area) = board.around(&[]) else {
            return;
        };

        self.alter(
            |ui| {
                ui.board.take_files(board);
                ui.picked = ui
                    .board
                    .paste(&board.elements, if at.is_some() { 0. } else { BESIDE });

                if let Some(at) = at {
                    let center = super::middle_of(area);
                    let picked = ui.picked.clone();

                    ui.board.move_by(&picked, at.0 - center.0, at.1 - center.1);
                }

                let picked = ui.picked.clone();

                ui.board.settle(&picked);
                ui.tool = Tool::Select;
            },
            cx,
        );
    }

    /// Delete what is picked. Ctrl+Z brings it back.
    fn drop_drawn(&mut self, cx: &mut Context<Self>) {
        if self.board().is_none_or(|ui| ui.picked.is_empty()) {
            return;
        }

        self.alter(
            |ui| {
                let picked = std::mem::take(&mut ui.picked);

                ui.board.remove(&picked);
                ui.points = None;
                ui.cropping = None;
            },
            cx,
        );
    }

    /// The board, or what is picked, as a drawing.
    pub(super) fn svg(&self, cx: &gpui::App) -> Option<String> {
        let ui = self.board()?;
        let export = ui.export;
        let dark = export.dark;
        let look = crate::notebook::look::Look::new(
            &self.settings,
            if dark {
                aujar_config::Theme::Dark
            } else {
                aujar_config::Theme::Light
            },
        );
        let tint = Tint {
            ink: look.ink,
            dark,
        };
        let paper = ui
            .board
            .paper()
            .and_then(|paper| aujar_vault::notes::board::shown(paper, tint))
            .unwrap_or(look.canvas);
        let ids = if export.only {
            ui.board.with_frames(&ui.picked)
        } else {
            Vec::new()
        };
        let plain = super::family(&aujar_vault::notes::arrange::Face::Normal, cx);
        let notes_file = self.notes.path();

        ui.board.to_svg(&Shot {
            tint,
            paper: export.paper.then_some(paper),
            only: &ids,
            margin: 24.,
            faces: [crate::theme::HAND, plain.as_ref(), crate::theme::MONO],
            pictures: &|file| {
                ui.store
                    .page_data(file)
                    .or_else(|| embed(notes_file, ui.board.file(file)?))
            },
            day: &super::paint::day,
        })
    }

    /// What is picked, or everything, as a picture on the clipboard.
    pub(super) fn copy_picture(&mut self, cx: &mut Context<Self>) {
        if let Some(ui) = self.board_mut()
            && ui.sheet != Some(Sheet::Export)
        {
            ui.export.only = !ui.picked.is_empty();
        }

        let scale = self.board().map_or(2, |ui| ui.export.scale);
        let Some(svg) = self.svg(cx) else {
            self.fail("There is nothing on the board yet");
            return;
        };

        cx.spawn(async move |this, cx| {
            let png = cx
                .background_executor()
                .spawn(async move { crate::thumbs::svg_to_png(&svg, f32::from(scale)) })
                .await;
            let _ = this.update(cx, |this, cx| {
                match png {
                    Some(png) => {
                        cx.write_to_clipboard(ClipboardItem::new_image(&gpui::Image::from_bytes(
                            gpui::ImageFormat::Png,
                            png,
                        )));
                        this.say("Picture copied");
                    }
                    None => this.fail("The board could not be made into a picture"),
                }

                cx.notify();
            });
        })
        .detach();
    }

    /// The name of a file made from this board.
    pub(super) fn board_file_name(&self, extension: &str, cx: &gpui::App) -> String {
        let title = self
            .form
            .as_ref()
            .map(|form| form.title.read(cx).text().to_owned())
            .unwrap_or_default();

        crate::notebook::notes::file_name(&title, "board", extension)
    }

    // ---- Files -----------------------------------------------------------------------------

    /// All of the board as a file that Excalidraw opens too, its pictures in it.
    fn save_board_file(&mut self, cx: &mut Context<Self>) {
        let name = self.board_file_name("excalidraw", cx);
        let notes_file = self.notes.path().to_owned();
        let Some(board) = self.board().map(|ui| ui.board.clone()) else {
            return;
        };

        self.save_as(
            name,
            move || {
                Ok(board
                    .to_excalidraw(|path| embed(&notes_file, path))
                    .into_bytes())
            },
            cx,
        );
    }

    /// Ask for files and hand them over once they are read.
    pub(super) fn ask_files(
        &mut self,
        many: bool,
        window: &Window,
        cx: &mut Context<Self>,
        done: impl FnOnce(&mut Self, Vec<std::path::PathBuf>, &mut Window, &mut Context<Self>) + 'static,
    ) {
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: many,
            prompt: None,
        });

        cx.spawn_in(window, async move |this, cx| {
            let paths = match chosen.await {
                Ok(Ok(Some(paths))) => paths,
                Ok(Ok(None)) => return,
                _ => {
                    let _ = this.update(cx, |this, cx| {
                        this.fail("No file dialog on this desktop");
                        cx.notify();
                    });
                    return;
                }
            };
            let _ = this.update_in(cx, |this, window, cx| {
                done(this, paths, window, cx);
                cx.notify();
            });
        })
        .detach();
    }

    fn choose_pictures(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.ask_files(true, window, cx, |this, paths, window, cx| {
            this.add_pictures(paths, None, window, cx);
        });
    }

    /// Put what is in a board's file on this one. Nothing that is here goes.
    fn open_board_file(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.ask_files(false, window, cx, |this, paths, _, cx| {
            let Some(path) = paths.first() else {
                return;
            };
            let read = std::fs::read_to_string(path)
                .map_err(|error| error.to_string())
                .and_then(|text| Board::parse(&text));

            match read {
                Ok(board) if board.elements.is_empty() => {
                    this.fail("There is nothing on that board");
                }
                Ok(mut board) => {
                    let empty = this.board().is_some_and(|ui| ui.board.elements.is_empty());

                    this.keep_pictures(&mut board);
                    this.put_drawn(&board, None, cx);

                    if let Some(ui) = this.board_mut() {
                        if empty && let Some(paper) = board.paper() {
                            ui.board.set_paper(paper);
                        }

                        let picked = ui.picked.clone();

                        ui.fit(&picked, 1.);
                    }
                }
                Err(error) => this.fail(format!("Not opened: {error}")),
            }
        });
    }

    // ---- Links -----------------------------------------------------------------------------

    /// Put a web page on the board.
    pub(super) fn put_embed(&mut self, address: &str, cx: &mut Context<Self>) {
        let Some((x, y)) = self.board().map(BoardUi::middle) else {
            return;
        };

        self.alter(
            |ui| {
                let (width, height) = web::PAGE;
                let mut page = Element {
                    kind: "embeddable".to_owned(),
                    x: x - width / 2.,
                    y: y - height / 2.,
                    width,
                    height,
                    stroke_color: "transparent".to_owned(),
                    ..Element::default()
                };

                page.set_link(Some(address));
                ui.picked = vec![ui.board.add(page)];
            },
            cx,
        );
    }

    /// The words on the board that have `needle`.
    pub(super) fn seek(&mut self, needle: &str) {
        let Some(ui) = self.board_mut() else {
            return;
        };

        ui.found = if needle.trim().is_empty() {
            Vec::new()
        } else {
            ui.board.find(needle)
        };
        ui.found_at = 0;
        self.show_found();
    }

    /// Bring the one found into sight.
    pub(super) fn show_found(&mut self) {
        if let Some(ui) = self.board_mut()
            && let Some(id) = ui.found.get(ui.found_at).cloned()
        {
            let picked = std::mem::replace(&mut ui.picked, vec![id]);

            ui.show_picked();
            ui.picked = picked;
        }
    }

    pub(super) fn find_on_board_words(ui: &BoardUi, id: &str) -> String {
        ui.board
            .get(id)
            .map(|element| {
                if element.kind == "frame" {
                    element.name().to_owned()
                } else {
                    words_of(element).replace('\n', " ")
                }
            })
            .unwrap_or_default()
    }
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{Keystroke, Modifiers};
    use std::collections::HashSet;

    fn press(key: &str, held: &str) -> String {
        pressed(&KeyDownEvent {
            keystroke: Keystroke {
                key: key.to_owned(),
                modifiers: Modifiers {
                    control: held.contains('c'),
                    alt: held.contains('a'),
                    shift: held.contains('s'),
                    ..Modifiers::default()
                },
                ..Keystroke::default()
            },
            is_held: false,
            prefer_character_input: false,
        })
    }

    #[test]
    fn keys_are_the_same_on_every_keyboard() {
        assert_eq!(press("s", "cs"), "ctrl+shift+s");
        assert_eq!(press("{", "cs"), "ctrl+shift+[");
        assert_eq!(press("[", "cs"), "ctrl+shift+[");
        assert_eq!(press("!", "s"), "shift+1");
        assert_eq!(press("?", "s"), "?");
        assert_eq!(press("/", "s"), "?");
        assert_eq!(press("/", "c"), "ctrl+/");
        assert_eq!(press("+", "cs"), "ctrl++");
        assert_eq!(press("<", "cs"), "ctrl+shift+,");
    }

    #[test]
    fn keys_are_written_as_people_read_them() {
        assert_eq!(key_text("ctrl+shift+s"), "Ctrl+Shift+S");
        assert_eq!(key_text("ctrl++"), "Ctrl++");
        assert_eq!(key_text("alt+left"), "Alt+←");
        assert_eq!(key_text("?"), "?");
    }

    #[test]
    fn every_key_does_one_thing_and_every_icon_is_there() {
        let mut seen = HashSet::new();

        for (_, name, icon, keys) in DEEDS {
            for key in *keys {
                assert!(seen.insert(key), "{key} does two things: {name}");
            }

            assert!(
                gpui::AssetSource::load(&crate::assets::Assets, icon)
                    .is_ok_and(|icon| icon.is_some()),
                "{icon} of {name} is not there"
            );
        }
    }

    #[test]
    fn what_needs_something_picked_waits_for_it() {
        let mut ui = BoardUi::parse("").unwrap();

        assert!(!Act::Delete.can(&ui) && !Act::Undo.can(&ui) && !Act::Fit.can(&ui));

        let shape = |x: f64| Element {
            kind: "rectangle".to_owned(),
            x,
            width: 20.,
            height: 20.,
            ..Element::default()
        };

        ui.picked = vec![ui.board.add(shape(0.)), ui.board.add(shape(40.))];
        assert!(Act::Delete.can(&ui) && Act::Group.can(&ui) && !Act::Spread(true).can(&ui));
        assert!(!Act::Write.can(&ui));
        ui.picked.pop();
        assert!(Act::Write.can(&ui) && !Act::Group.can(&ui));
    }
}

// endregion: --- Tests
