//! Aujar's notes on a phone. The page (`web/`) reads and writes the files of the sync folder;
//! what is in them is only understood here, by the same code as on the computers
//! (`aujar_vault::notes::sync::phone`). Nothing is sent anywhere.

use aujar_vault::notes::{Color, Note, Place, html, sync::phone};
use serde_json::{Value, json};
use wasm_bindgen::prelude::*;

/// Longer notes are cut in the list.
const PREVIEW: usize = 160;

fn failed(error: impl ToString) -> JsError {
    JsError::new(&error.to_string())
}

fn place(name: &str) -> Place {
    match name {
        "archive" => Place::Archive,
        "trash" => Place::Trash,
        _ => Place::Notes,
    }
}

fn row(phone: &phone::Phone, note: &Note) -> Value {
    let done = note.checks.iter().filter(|check| check.done).count();
    let heading = note.heading();
    let preview = if note.kind.is_text() {
        note.words()
            .lines()
            .map(|line| {
                let line = line.trim_start_matches(['#', '>', '-', '*', ' ']);
                let line = ["[ ]", "[x]", "[!"]
                    .iter()
                    .find_map(|mark| line.strip_prefix(mark))
                    .unwrap_or(line);

                html::plain(line).trim().to_owned()
            })
            .filter(|line| !line.is_empty() && *line != heading && !line.starts_with('|'))
            .take(3)
            .collect::<Vec<_>>()
            .join(" \u{b7} ")
            .chars()
            .take(PREVIEW)
            .collect()
    } else {
        note.kind.label().to_owned()
    };

    json!({
        "id": note.id,
        "title": heading.trim_start_matches(['#', ' ']),
        "about": preview,
        "kind": note.kind.label(),
        "folder": note.folder,
        "labels": note.labels,
        "pinned": note.pinned,
        "color": (note.color != Color::Default)
            .then(|| note.color.rgb())
            .flatten()
            .map(|color| format!("#{color:06x}")),
        "checks": [done, note.checks.len()],
        "updated": note.updated,
        "locked": phone.is_locked(note),
    })
}

/// The notes of one sync folder.
#[wasm_bindgen]
pub struct Notes(phone::Phone);

#[wasm_bindgen]
impl Notes {
    /// With the sync password or a computer's code. `kept` is what [`Notes::keep`] gave.
    #[wasm_bindgen(constructor)]
    pub fn new(
        key_file: &[u8],
        password: &str,
        name: &str,
        kept: Option<Vec<u8>>,
    ) -> Result<Notes, JsError> {
        phone::Phone::open(key_file, password, name, kept.as_deref())
            .map(Self)
            .map_err(failed)
    }

    /// With the key from [`Notes::key`].
    pub fn again(
        key_file: &[u8],
        key: &[u8],
        name: &str,
        kept: Option<Vec<u8>>,
    ) -> Result<Notes, JsError> {
        phone::Phone::open_again(key_file, key, name, kept.as_deref())
            .map(Self)
            .map_err(failed)
    }

    pub fn key(&self) -> Option<Vec<u8>> {
        self.0.key()
    }

    pub fn keep(&self) -> Result<Vec<u8>, JsError> {
        self.0.keep().map_err(failed)
    }

    #[wasm_bindgen(js_name = lookAgain)]
    pub fn look_again(&mut self) {
        self.0.look_again();
    }

    #[wasm_bindgen(js_name = handOver)]
    pub fn hand_over(&mut self, path: &str, bytes: Vec<u8>) {
        self.0.hand_over(path, bytes);
    }

    /// Which files are still needed; see `Phone::take_in`.
    #[wasm_bindgen(js_name = takeIn)]
    pub fn take_in(&mut self, last: bool) -> Result<Vec<String>, JsError> {
        self.0.take_in(last).map_err(failed)
    }

    /// The files to write, as `path, bytes` one after the other.
    pub fn outgoing(&mut self, there: Vec<String>, now: f64) -> Result<Vec<JsValue>, JsError> {
        let out = self.0.outgoing(&there, now as u64).map_err(failed)?;

        Ok(out
            .into_iter()
            .flat_map(|write| [write.path.into(), write.bytes.into()])
            .collect())
    }

    pub fn sent(&mut self) {
        self.0.sent();
    }

    /// The name of this phone's file in `devices`.
    pub fn device(&self) -> String {
        self.0.device().to_owned()
    }

    pub fn computers(&self) -> Vec<String> {
        self.0.computers()
    }

    // ---- Notes ---------------------------------------------------------------------------------

    pub fn folders(&self) -> Vec<String> {
        self.0.folders()
    }

    /// The notes in `kept` (notes, archive, trash) and `folder` that match, as JSON.
    pub fn list(&self, kept: &str, folder: &str, query: &str) -> String {
        let kept = place(kept);
        let rows: Vec<Value> = self
            .0
            .notes()
            .into_iter()
            .filter(|note| note.place == kept && (folder.is_empty() || note.is_in(folder)))
            .filter(|note| note.matches(query))
            .map(|note| row(&self.0, note))
            .collect();

        Value::Array(rows).to_string()
    }

    /// One note as JSON, with its text as HTML to read.
    pub fn note(&self, id: &str, dark: bool) -> Option<String> {
        let note = self.0.get(id)?;
        let mut out = row(&self.0, note);

        out["heading"] = out["title"].take();
        out["title"] = note.title.clone().into();
        out["text"] = if note.kind.is_text() {
            note.text.clone().into()
        } else {
            Value::Null
        };
        out["html"] = html::note(note).into();
        out["board"] = html::board_of(note, dark).into();
        out["place"] = match note.place {
            Place::Notes => "notes",
            Place::Archive => "archive",
            Place::Trash => "trash",
        }
        .into();
        out["tasks"] = note
            .checks
            .iter()
            .map(|check| json!([html::inline(&check.text), check.done]))
            .collect();
        out["comments"] = note
            .comments
            .iter()
            .filter(|comment| !comment.done)
            .map(|comment| {
                let replies: Vec<Value> = comment
                    .replies
                    .iter()
                    .map(|reply| json!([reply.by, reply.text]))
                    .collect();

                json!({
                    "about": comment.about,
                    "by": comment.by,
                    "text": comment.text,
                    "replies": replies,
                })
            })
            .collect();
        Some(out.to_string())
    }

    /// The note with this title, for a link.
    pub fn find(&self, title: &str) -> Option<String> {
        let title = title.trim().to_lowercase();

        self.0
            .notes()
            .into_iter()
            .find(|note| {
                note.place != Place::Trash && note.heading().trim().to_lowercase() == title
            })
            .map(|note| note.id.clone())
    }

    pub fn add(
        &mut self,
        title: &str,
        text: &str,
        folder: &str,
        now: f64,
    ) -> Result<String, JsError> {
        self.0
            .add(
                phone::Phone::note_from(text, title, folder, true),
                now as u64,
            )
            .map_err(failed)
    }

    /// `false` when the note changed meanwhile: `before` is the text it was opened with.
    pub fn write(&mut self, id: &str, title: &str, before: &str, text: &str, now: f64) -> bool {
        self.0.write(id, title, before, text, now as u64)
    }

    /// Tick a to-do in the text, or take the tick away.
    pub fn toggle(&mut self, id: &str, at: usize, now: f64) -> bool {
        let Some(text) = self
            .0
            .get(id)
            .filter(|note| note.kind.is_text())
            .and_then(|note| html::toggle(&note.text, at))
        else {
            return false;
        };

        self.0.edit(id, Some(now as u64), |note| note.text = text)
    }

    /// The same in the checklist under the text.
    pub fn check(&mut self, id: &str, at: usize, now: f64) -> bool {
        self.0.edit(id, Some(now as u64), |note| {
            if let Some(check) = note.checks.get_mut(at) {
                check.done = !check.done;
            }
        })
    }

    pub fn pin(&mut self, id: &str, on: bool) -> bool {
        self.0.edit(id, None, |note| note.pinned = on)
    }

    #[wasm_bindgen(js_name = moveTo)]
    pub fn move_to(&mut self, id: &str, to: &str, now: f64) -> bool {
        self.0.move_to(id, place(to), now as u64)
    }

    // ---- Pictures ------------------------------------------------------------------------------

    /// The file of the folder that has the picture.
    #[wasm_bindgen(js_name = pictureFile)]
    pub fn picture_file(&self, name: &str) -> Option<String> {
        self.0.picture_file(name)
    }

    pub fn picture(&self, name: &str, bytes: &[u8]) -> Option<Vec<u8>> {
        self.0.picture(name, bytes)
    }

    /// Its name in a note, the file to write, and what goes into that.
    #[wasm_bindgen(js_name = addPicture)]
    pub fn add_picture(&mut self, ending: &str, bytes: &[u8]) -> Result<Vec<JsValue>, JsError> {
        let (name, write) = self.0.add_picture(ending, bytes).map_err(failed)?;

        Ok(vec![name.into(), write.path.into(), write.bytes.into()])
    }
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_have_names() {
        assert_eq!(place("archive"), Place::Archive);
        assert_eq!(place("trash"), Place::Trash);
        assert_eq!(place("anything"), Place::Notes);
    }
}

// endregion: --- Tests
