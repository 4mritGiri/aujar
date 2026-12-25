//! A board that is open on the page: what is done to it with a finger, and going back.

use crate::page;
use aujar_vault::notes::{
    arrange::{Side, Way, new_frame, recognized},
    board::{Binding, Board, Element, LINE, Shot, Tint},
    mermaid,
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::HashMap;
use wasm_bindgen::prelude::*;

const STEPS: usize = 60;
/// Room between a label and the edge of its shape.
const ROOM: f64 = 10.;

#[wasm_bindgen]
pub struct Canvas {
    board: Board,
    past: Vec<Board>,
    ahead: Vec<Board>,
    /// Pictures on it as addresses, by their ids.
    pictures: HashMap<String, String>,
    now: u64,
}

/// How things look; what is not given stays.
#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Look {
    stroke: Option<String>,
    background: Option<String>,
    width: Option<f64>,
    style: Option<String>,
    opacity: Option<f64>,
    roughness: Option<f64>,
    round: Option<bool>,
    font_size: Option<f64>,
}

impl Look {
    fn put_on(&self, element: &mut Element) {
        if let Some(stroke) = &self.stroke {
            element.stroke_color.clone_from(stroke);
        }

        if let Some(background) = self.background.as_ref().filter(|_| element.is_shape()) {
            element.background_color.clone_from(background);
        }

        if let Some(width) = self.width {
            element.stroke_width = width;
        }

        if let Some(style) = &self.style {
            element.stroke_style.clone_from(style);
        }

        if let Some(opacity) = self.opacity {
            element.opacity = opacity;
        }

        if let Some(roughness) = self.roughness {
            element.roughness = roughness;
        }

        if let Some(round) = self.round {
            element.roundness = round.then(|| json!({"type": 3}));
        }
    }
}

fn list(ids: &str) -> Vec<String> {
    serde_json::from_str(ids).unwrap_or_default()
}

fn boxed(area: Option<(f64, f64, f64, f64)>) -> Option<Vec<f64>> {
    area.map(|(left, top, right, bottom)| vec![left, top, right, bottom])
}

impl Canvas {
    fn change<T>(&mut self, change: impl FnOnce(&mut Board) -> T) -> T {
        let before = self.board.clone();
        let result = change(&mut self.board);

        if self.board != before {
            self.past.push(before);
            self.ahead.clear();

            if self.past.len() > STEPS {
                self.past.remove(0);
            }
        }

        result
    }

    fn all_of(&self, ids: &str) -> Vec<String> {
        self.board.with_groups(&list(ids))
    }

    fn draw(&self, dark: bool, paper: Option<u32>) -> Option<String> {
        page::board_with_sums(&self.board).to_svg(&Shot {
            tint: Tint {
                ink: if dark { 0xe3_e3_e8 } else { 0x1e_1e_1e },
                dark,
            },
            paper,
            only: &[],
            margin: 24.,
            faces: ["cursive", "sans-serif", "monospace"],
            pictures: &|id| self.pictures.get(id).cloned(),
            day: &|_| String::new(),
        })
    }
}

#[wasm_bindgen]
impl Canvas {
    #[wasm_bindgen(constructor)]
    pub fn new(text: &str, now: f64) -> Result<Canvas, JsError> {
        Ok(Self {
            board: Board::parse(text).map_err(|error| JsError::new(&error))?,
            past: Vec::new(),
            ahead: Vec::new(),
            pictures: HashMap::new(),
            now: now as u64,
        })
    }

    /// The text of the note.
    pub fn text(&self) -> String {
        self.board.to_text()
    }

    /// The picture to show; its `viewBox` is in the measure of the board.
    pub fn svg(&self, dark: bool) -> Option<String> {
        self.draw(dark, None)
    }

    /// The picture to give away.
    pub fn export(&self) -> Option<String> {
        self.draw(false, Some(0xff_ff_ff))
    }

    /// The color of the ground, when it has its own.
    pub fn paper(&self) -> Option<String> {
        self.board.paper().map(str::to_owned)
    }

    #[wasm_bindgen(js_name = setPaper)]
    pub fn set_paper(&mut self, color: &str) {
        self.change(|board| board.set_paper(color));
    }

    pub fn undo(&mut self) -> bool {
        let Some(before) = self.past.pop() else {
            return false;
        };

        self.ahead.push(std::mem::replace(&mut self.board, before));
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(after) = self.ahead.pop() else {
            return false;
        };

        self.past.push(std::mem::replace(&mut self.board, after));
        true
    }

    #[wasm_bindgen(js_name = canUndo)]
    pub fn can_undo(&self) -> bool {
        !self.past.is_empty()
    }

    #[wasm_bindgen(js_name = canRedo)]
    pub fn can_redo(&self) -> bool {
        !self.ahead.is_empty()
    }

    // ---- Finding -------------------------------------------------------------------------------

    pub fn hit(&self, x: f64, y: f64, near: f64) -> Option<String> {
        self.board.hit((x, y), near).map(str::to_owned)
    }

    /// The ids in the box between two corners, as JSON.
    pub fn within(&self, ax: f64, ay: f64, bx: f64, by: f64) -> String {
        json!(self.board.within((ax, ay), (bx, by), true)).to_string()
    }

    /// These and those in a group with them.
    pub fn whole(&self, ids: &str) -> String {
        json!(self.all_of(ids)).to_string()
    }

    /// Left, top, right and bottom of these; of everything without any.
    pub fn around(&self, ids: &str) -> Option<Vec<f64>> {
        boxed(self.board.around(&list(ids)))
    }

    /// What the panel says about these.
    pub fn about(&self, ids: &str) -> String {
        let ids = list(ids);
        let first = ids.first().and_then(|id| self.board.get(id));

        json!({
            "kind": first.map(|element| &element.kind),
            "stroke": first.map(|element| &element.stroke_color),
            "background": first.map(|element| &element.background_color),
            "width": first.map(|element| element.stroke_width),
            "style": first.map(|element| &element.stroke_style),
            "opacity": first.map(|element| element.opacity),
            "roughness": first.map(|element| element.roughness),
            "canGroup": self.board.can_group(&ids),
            "hasGroup": self.board.has_group(&ids),
        })
        .to_string()
    }

    /// The words in or on it, and how large they are.
    pub fn words(&self, id: &str) -> String {
        let element = self.board.get(id);
        let words = match element {
            Some(element) if element.kind == "text" => Some(element),
            _ => self.board.label(id),
        };

        json!({
            "text": match element {
                Some(frame) if frame.kind == "frame" => frame.name(),
                _ => words.map_or("", |words| words.text.as_str()),
            },
            "size": words.map_or(20., |words| words.font_size),
        })
        .to_string()
    }

    /// The pictures on it whose addresses are wanted: their ids and paths, as JSON.
    #[wasm_bindgen(js_name = picturesWanted)]
    pub fn pictures_wanted(&self) -> String {
        let wanted: Vec<Value> = self
            .board
            .elements
            .iter()
            .filter_map(|element| element.file())
            .filter(|id| !self.pictures.contains_key(*id))
            .filter_map(|id| Some(json!([id, self.board.file(id)?])))
            .collect();

        Value::Array(wanted).to_string()
    }

    /// Only an address of the page itself, or one with the picture in it.
    #[wasm_bindgen(js_name = setPicture)]
    pub fn set_picture(&mut self, id: &str, address: &str) {
        if ["blob:", "data:image/"]
            .iter()
            .any(|start| address.starts_with(start))
        {
            self.pictures.insert(id.to_owned(), address.to_owned());
        }
    }

    // ---- Changing ------------------------------------------------------------------------------

    /// Put a shape, a line or a frame on it. An arrow holds on to what its ends are on.
    pub fn draw_shape(
        &mut self,
        kind: &str,
        points: &[f64],
        look: &str,
        tidy: bool,
    ) -> Option<String> {
        let look: Look = serde_json::from_str(look).unwrap_or_default();
        let path: Vec<(f64, f64)> = points.chunks_exact(2).map(|p| (p[0], p[1])).collect();
        let (first, last) = (*path.first()?, *path.last()?);
        let (left, top) = (first.0.min(last.0), first.1.min(last.1));
        let (right, bottom) = (first.0.max(last.0), first.1.max(last.1));
        let mut element = Element {
            kind: kind.to_owned(),
            ..Element::default()
        };

        match kind {
            "frame" => element = new_frame((left, top, right, bottom)),
            "rectangle" | "ellipse" | "diamond" => {
                element.x = left;
                element.y = top;
                element.width = right - left;
                element.height = bottom - top;
                look.put_on(&mut element);
            }
            "arrow" | "line" | "freedraw" => {
                if let Some(found) = recognized(&path).filter(|_| tidy) {
                    element = found;
                } else {
                    element.set_path(&path);
                }

                if kind == "arrow" {
                    element.end_arrowhead = Some("arrow".to_owned());

                    // Anywhere in a shape, also in one without a ground.
                    let on = |at: (f64, f64)| {
                        self.board
                            .elements
                            .iter()
                            .rev()
                            .find(|other| other.is_shape() && other.is_at(at, 8., true))
                            .map(|other| Binding::to(&other.id))
                    };

                    element.start_binding = on(first);
                    element.end_binding = on(last);

                    // Not around itself.
                    if element.start_binding == element.end_binding {
                        element.end_binding = None;
                    }
                }

                look.put_on(&mut element);
            }
            _ => return None,
        }

        Some(self.change(|board| {
            let id = board.add(element);

            board.tie();
            board.settle(std::slice::from_ref(&id));
            id
        }))
    }

    /// A sticky note.
    pub fn sticky(&mut self, x: f64, y: f64) -> String {
        let now = self.now;
        let mut element = Element {
            x: x - 90.,
            y: y - 90.,
            width: 180.,
            height: 180.,
            ..Element::default()
        };

        element.make_sticky(now);
        self.change(|board| board.add(element))
    }

    /// Write in a shape, on a line or, without an id, at a place. `wide` and `high` is the room
    /// that the words take. Empty words are taken away.
    #[allow(clippy::too_many_arguments)]
    pub fn write(
        &mut self,
        id: Option<String>,
        x: f64,
        y: f64,
        text: &str,
        size: f64,
        wide: f64,
        high: f64,
        color: &str,
    ) -> Option<String> {
        let text = text.trim_end();

        self.change(|board| {
            let made = |container: Option<String>, x: f64, y: f64| {
                let mut element = Element {
                    kind: "text".to_owned(),
                    x,
                    y,
                    width: wide,
                    height: high.max(size * LINE),
                    text: text.to_owned(),
                    font_size: size,
                    stroke_color: color.to_owned(),
                    container_id: container,
                    ..Element::default()
                };

                element.set_face(&aujar_vault::notes::arrange::Face::Hand);
                element
            };
            let Some(id) = id else {
                return (!text.is_empty()).then(|| board.add(made(None, x, y)));
            };
            let target = board.get_mut(&id)?;

            if target.kind == "frame" {
                target.set_name(text);
                return Some(id);
            }

            if target.kind == "text" {
                if text.is_empty() {
                    board.remove(std::slice::from_ref(&id));
                    return None;
                }

                text.clone_into(&mut target.text);
                target.width = wide;
                target.height = high;
                return Some(id);
            }

            // A shape grows with its words.
            if target.is_shape() {
                target.width = target.width.max(wide + 2. * ROOM);
                target.height = target.height.max(high + 2. * ROOM);
            }

            let label = board.label(&id).map(|label| label.id.clone());

            match label {
                Some(label) if text.is_empty() => board.remove(&[label]),
                Some(label) => {
                    let label = board.get_mut(&label)?;

                    text.clone_into(&mut label.text);
                    label.width = wide;
                    label.height = high;
                }
                None if text.is_empty() => {}
                None => {
                    let mut label = made(Some(id.clone()), 0., 0.);

                    label.set_text_side(Side::Middle);
                    label.set_text_level(Side::Middle);
                    board.add(label);
                }
            }

            board.tie();
            Some(id)
        })
    }

    #[wasm_bindgen(js_name = moveBy)]
    pub fn move_by(&mut self, ids: &str, dx: f64, dy: f64) {
        let ids = self.board.with_frames(&self.all_of(ids));

        self.change(|board| {
            board.move_by(&ids, dx, dy);
            board.settle(&ids);
        });
    }

    pub fn resize(&mut self, ids: &str, from: &[f64], to: &[f64]) {
        let area = |of: &[f64]| match of {
            [left, top, right, bottom] => Some((*left, *top, *right, *bottom)),
            _ => None,
        };
        let ids = self.all_of(ids);

        if let (Some(from), Some(to)) = (area(from), area(to)) {
            self.change(|board| board.resize(&ids, from, to));
        }
    }

    pub fn rotate(&mut self, ids: &str, by: f64) {
        let ids = self.all_of(ids);
        let Some((left, top, right, bottom)) = self.board.around(&ids) else {
            return;
        };
        let center = (f64::midpoint(left, right), f64::midpoint(top, bottom));

        self.change(|board| board.rotate(&ids, center, by));
    }

    pub fn remove(&mut self, ids: &str) {
        let ids = self.all_of(ids);

        self.change(|board| board.remove(&ids));
    }

    pub fn copy(&mut self, ids: &str) -> String {
        let ids = self.all_of(ids);

        json!(self.change(|board| {
            let copies = board.copy(&ids);

            board.paste(&copies, 24.)
        }))
        .to_string()
    }

    pub fn stack(&mut self, ids: &str, back: bool) {
        let ids = self.all_of(ids);

        self.change(|board| board.stack(&ids, back));
    }

    pub fn group(&mut self, ids: &str, on: bool) {
        let ids = self.all_of(ids);

        self.change(|board| {
            if on {
                board.group(&ids);
            } else {
                board.ungroup(&ids);
            }
        });
    }

    /// Locked things are not picked any more; without ids everything is unlocked.
    pub fn lock(&mut self, ids: &str) {
        let ids = self.all_of(ids);

        self.change(|board| {
            if ids.is_empty() {
                let locked = board.locked();

                board.set_locked(&locked, false);
            } else {
                board.set_locked(&ids, true);
            }
        });
    }

    #[wasm_bindgen(js_name = hasLocked)]
    pub fn has_locked(&self) -> bool {
        !self.board.locked().is_empty()
    }

    pub fn frame(&mut self, ids: &str) -> Option<String> {
        let ids = self.all_of(ids);

        self.change(|board| board.frame_around(&ids))
    }

    /// The next shape of a flowchart, right of this one.
    pub fn sprout(&mut self, id: &str, down: bool) -> Option<String> {
        let way = if down { Way::Down } else { Way::Right };

        self.change(|board| board.sprout(id, way))
    }

    pub fn style(&mut self, ids: &str, look: &str) {
        let ids = self.all_of(ids);
        let look: Look = serde_json::from_str(look).unwrap_or_default();

        self.change(|board| {
            for element in &mut board.elements {
                let label = element
                    .container_id
                    .as_ref()
                    .is_some_and(|id| ids.contains(id));

                if ids.contains(&element.id) {
                    look.put_on(element);
                }

                if let Some(size) = look
                    .font_size
                    .filter(|_| element.kind == "text" && (label || ids.contains(&element.id)))
                {
                    let by = size / element.font_size.max(1.);

                    element.width *= by;
                    element.height *= by;
                    element.font_size = size;
                }
            }

            board.tie();
        });
    }

    /// Take away what is at a place; whether there was something.
    pub fn erase(&mut self, x: f64, y: f64, near: f64) -> bool {
        let Some(id) = self.hit(x, y, near) else {
            return false;
        };

        self.change(|board| board.remove(&[id]));
        true
    }

    /// Put a kept picture on it.
    #[wasm_bindgen(js_name = addPicture)]
    pub fn add_picture(
        &mut self,
        path: &str,
        mime: &str,
        x: f64,
        y: f64,
        wide: f64,
        high: f64,
    ) -> String {
        self.change(|board| {
            let file = board.add_file(path, mime);
            let mut element = Element {
                kind: "image".to_owned(),
                x: x - wide / 2.,
                y: y - high / 2.,
                width: wide,
                height: high,
                ..Element::default()
            };

            element.rest.insert("fileId".to_owned(), json!(file));
            element.rest.insert("status".to_owned(), json!("saved"));
            board.add(element)
        })
    }

    /// Draw a flowchart from Mermaid text beside what is there.
    pub fn mermaid(&mut self, text: &str) -> Result<String, JsError> {
        let chart = mermaid::read(text).map_err(|error| JsError::new(&error))?;

        Ok(json!(self.change(|board| {
            let ids = board.paste(&chart.elements, 0.);

            if let (Some(others), Some(mine)) = (
                board
                    .elements
                    .iter()
                    .filter(|element| !ids.contains(&element.id) && element.container_id.is_none())
                    .map(|element| element.bounds().3)
                    .reduce(f64::max),
                board.around(&ids),
            ) {
                board.move_by(&ids, 0., others + 60. - mine.1);
            }

            ids
        }))
        .to_string())
    }

    pub fn find(&self, words: &str) -> String {
        json!(self.board.find(words)).to_string()
    }
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    fn empty() -> Canvas {
        Canvas {
            board: Board::default(),
            past: Vec::new(),
            ahead: Vec::new(),
            pictures: HashMap::new(),
            now: 5,
        }
    }

    #[test]
    fn a_board_is_drawn_on_and_goes_back() {
        let mut canvas = empty();
        let a = canvas
            .draw_shape(
                "rectangle",
                &[0., 0., 100., 60.],
                "{\"stroke\":\"#e03131\"}",
                false,
            )
            .unwrap();
        let b = canvas
            .draw_shape("ellipse", &[300., 0., 400., 60.], "{}", false)
            .unwrap();
        let arrow = canvas
            .draw_shape("arrow", &[50., 30., 350., 30.], "{}", false)
            .unwrap();

        // The arrow follows the shape it holds on to.
        let before = canvas.board.get(&arrow).unwrap().bounds();

        canvas.move_by(&json!([b]).to_string(), 0., 200.);
        assert_ne!(canvas.board.get(&arrow).unwrap().bounds(), before);

        canvas.write(
            Some(a.clone()),
            0.,
            0.,
            "2 + 3 =",
            20.,
            160.,
            25.,
            "#1e1e1e",
        );
        assert_eq!(canvas.board.get(&a).unwrap().width, 180.);
        assert!(canvas.svg(false).unwrap().contains("2 + 3 = 5"));
        assert!(!canvas.text().contains("= 5"));

        let steps = canvas.past.len();

        canvas.remove(&json!([a]).to_string());
        assert_eq!(canvas.past.len(), steps + 1);
        assert!(canvas.board.get(&a).is_none());
        assert!(canvas.undo());
        assert!(canvas.board.get(&a).is_some());
        assert!(canvas.redo());
        assert!(canvas.board.get(&a).is_none());
        // Doing nothing is no step.
        canvas.remove("[]");
        assert_eq!(canvas.past.len(), steps + 1);
        assert!(Board::parse(&canvas.text()).is_ok());
    }

    #[test]
    fn only_addresses_of_the_page_are_pictures() {
        let mut canvas = empty();

        canvas.add_picture("files/a.png", "image/png", 0., 0., 10., 10.);

        let wanted: Vec<(String, String)> =
            serde_json::from_str(&canvas.pictures_wanted()).unwrap();

        assert_eq!(wanted[0].1, "files/a.png");
        canvas.set_picture(&wanted[0].0, "https://example.org/a.png");
        assert!(!canvas.svg(false).unwrap().contains("example.org"));
        canvas.set_picture(&wanted[0].0, "blob:here");
        assert!(canvas.svg(false).unwrap().contains("blob:here"));
        assert_eq!(canvas.pictures_wanted(), "[]");
    }
}

// endregion: --- Tests
