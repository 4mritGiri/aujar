//! Aujar's notes on a phone. The page (`web/`) reads and writes the files of the sync folder;
//! what is in them is only understood here, by the same code as on the computers
//! (`aujar_vault::notes::sync::phone`). It goes nowhere but to the computers that the phone was connected
//! with: the app carries it (`apps/aujar-phone-link`), or in the older way this does (`wifi`).

mod canvas;
mod nepali;
mod ops;
mod page;
mod wifi;

pub use canvas::Canvas;

use aujar_math::{Options, graph::View};
use aujar_vault::notes::{
    Color, Note, NoteKind, Order, Place,
    blocks::{self, Block},
    board::Board,
    database::{Database, FieldKind, Layout, Test},
    demo, docx, epub, html, kits, library, office,
    sketch::Sketch,
    sync::phone,
    zip,
};
use serde_json::{Value, json};
use wasm_bindgen::prelude::*;

/// Longer notes are cut in the list.
const PREVIEW: usize = 160;
/// The pages that look out of a folder.
const PEEKS: usize = 3;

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

/// What a line of a note says, without its Markdown. Nothing for one that only holds marks.
fn said(line: &str) -> String {
    let line = line.trim_start_matches(['#', '>', ' ']);
    let line = ["- ", "* ", "+ "]
        .iter()
        .find_map(|mark| line.strip_prefix(mark))
        .unwrap_or(line)
        .trim_start();
    let line = ["[ ]", "[x]", "[X]"]
        .iter()
        .find_map(|mark| line.strip_prefix(mark))
        .unwrap_or(line);
    // The first line of a callout: its kind, and maybe a title.
    let line = line
        .strip_prefix("[!")
        .and_then(|rest| rest.split_once(']'))
        .map_or(line, |(_, title)| title);

    if line.starts_with("```") || matches!(line.trim(), "$$" | "---" | "***") {
        return String::new();
    }

    // A formula says nothing as plain letters.
    let is_formula = line.contains("^{")
        || line.contains("_{")
        || line
            .split('\\')
            .skip(1)
            .any(|word| word.chars().take_while(char::is_ascii_lowercase).count() > 1);

    if is_formula && !line.contains(". ") {
        return String::new();
    }

    let line = if is_formula {
        line.replace('\\', "")
    } else {
        line.to_owned()
    };

    html::plain(&line).trim().to_owned()
}

fn row(phone: &phone::Phone, note: &Note) -> Value {
    let done = note.checks.iter().filter(|check| check.done).count();
    let heading = note.heading();
    let preview = if note.kind.is_text() {
        note.words()
            .lines()
            .map(said)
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
        "colorName": note.color,
        "checks": [done, note.checks.len()],
        "comments": note.comments.iter().filter(|comment| !comment.done).count(),
        "picture": note.first_picture(),
        "remind": note.next_reminder(),
        "repeats": note.repeat.is_some(),
        "rang": note.rang,
        "created": note.created,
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

    /// Without a sync folder: only on this phone.
    pub fn alone(name: &str) -> Result<Notes, JsError> {
        phone::Phone::alone(name).map(Self).map_err(failed)
    }

    /// Take over the notes of a phone that had no folder.
    pub fn adopt(&mut self, other: &Notes) {
        self.0.adopt(&other.0);
    }

    pub fn pictures(&self) -> Vec<String> {
        self.0.pictures()
    }

    /// The file to write for a picture that was taken over, and what goes into it.
    #[wasm_bindgen(js_name = adoptPicture)]
    pub fn adopt_picture(&mut self, name: &str, bytes: &[u8]) -> Result<Vec<JsValue>, JsError> {
        let write = self.0.adopt_picture(name, bytes).map_err(failed)?;

        Ok(vec![write.path.into(), write.bytes.into()])
    }

    pub fn key(&self) -> Option<Vec<u8>> {
        self.0.key()
    }

    /// Whether they are others than before; see `Phone::set_keys`.
    #[wasm_bindgen(js_name = setKeys)]
    pub fn set_keys(&mut self, keys: &[u8]) -> Result<bool, JsError> {
        self.0.set_keys(keys).map_err(failed)
    }

    /// From a folder to Aujar Link, with the same notes.
    #[wasm_bindgen(js_name = moveToLink)]
    pub fn move_to_link(&mut self) -> Result<(), JsError> {
        self.0.move_to_link().map_err(failed)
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

    /// The folders directly in `parent`, as JSON: the pinned ones first.
    #[wasm_bindgen(js_name = foldersIn)]
    pub fn folders_in(&self, parent: &str) -> String {
        let notes = self.0.notes();

        let folders = self.0.folders();

        self.0.look(|marks| {
            let mut found: Vec<Value> = folders
                .iter()
                .filter(|folder| folder.rsplit_once('/').map_or("", |(around, _)| around) == parent)
                .map(|folder| {
                    let mut inside: Vec<&Note> = notes
                        .iter()
                        .copied()
                        .filter(|note| note.place == Place::Notes && note.is_in(folder))
                        .collect();
                    let around =
                        |path: &str| path.rsplit_once('/').is_some_and(|(at, _)| at == folder);
                    let direct = inside.iter().filter(|note| note.folder == *folder).count()
                        + folders.iter().filter(|other| around(other)).count();

                    inside.sort_by_key(|note| std::cmp::Reverse((note.pinned, note.updated)));

                    json!({
                        "path": folder,
                        "name": folder.rsplit('/').next(),
                        // What is seen when it is opened.
                        "count": direct,
                        // The ones that look out of it.
                        "pages": inside
                            .iter()
                            .take(PEEKS)
                            .map(|note| row(&self.0, note))
                            .collect::<Vec<_>>(),
                        "pinned": marks.is_pinned(folder),
                        "locked": marks.is_locked_folder(folder),
                        "ownLock": marks.has_lock(folder),
                    })
                })
                .collect();

            found.sort_by_key(|folder| folder["pinned"] != true);
            Value::Array(found).to_string()
        })
    }

    pub fn labels(&self) -> Vec<String> {
        let mut labels: Vec<String> = self
            .0
            .notes()
            .into_iter()
            .filter(|note| note.place != Place::Trash)
            .flat_map(|note| note.labels.iter().cloned())
            .collect();

        labels.sort_by_key(|label| label.to_lowercase());
        labels.dedup();
        labels
    }

    /// The notes that `wanted` asks for, as JSON: `place`, `folder` (with `deep` also those in the
    /// folders inside), `query`, `label`, `order`, and `only` reminders.
    pub fn list(&self, wanted: &str) -> String {
        let wanted: Value = serde_json::from_str(wanted).unwrap_or_default();
        let text = |name: &str| wanted[name].as_str().unwrap_or_default();
        let kept = place(text("place"));
        let folder = text("folder");
        let label = text("label").to_lowercase();
        let mut found: Vec<&Note> = self
            .0
            .notes()
            .into_iter()
            .filter(|note| note.place == kept)
            .filter(|note| {
                if wanted["deep"] == true {
                    folder.is_empty() || note.is_in(folder)
                } else {
                    note.folder == folder
                }
            })
            .filter(|note| {
                label.is_empty() || note.labels.iter().any(|own| own.to_lowercase() == label)
            })
            .filter(|note| wanted["only"] != "reminders" || note.has_reminder())
            .filter(|note| note.matches(text("query")))
            .collect();
        let own = self.0.look(|marks| marks.folder_order(folder));

        match (own, text("order")) {
            _ if wanted["only"] == "reminders" => {
                found.sort_by_key(|note| (note.rang.is_none(), note.next_reminder()));
            }
            (Some(Order::Title), _) | (None, "title") => {
                found.sort_by_cached_key(|note| (!note.pinned, note.heading().to_lowercase()));
            }
            (Some(Order::Created), _) | (None, "created") => {
                found.sort_by_key(|note| (!note.pinned, std::cmp::Reverse(note.created)));
            }
            _ => {}
        }

        let rows: Vec<Value> = found.into_iter().map(|note| row(&self.0, note)).collect();

        Value::Array(rows).to_string()
    }

    /// One note as JSON, with everything but what its text is shown as.
    pub fn note(&self, id: &str) -> Option<String> {
        let note = self.0.get(id)?;
        let mut out = row(&self.0, note);

        out["heading"] = out["title"].take();
        out["title"] = note.title.clone().into();
        out["text"] = note.text.clone().into();
        out["isText"] = note.kind.is_text().into();
        out["place"] = json!(note.place);
        out["tasks"] = json!(note.checks);
        out["remarks"] = json!(note.comments);
        out["paper"] = json!(note.paper);
        out["width"] = json!(note.width);
        out["indented"] = note.indented.into();
        out["ownLock"] = note.locked.into();
        out["sketch"] = json!(note.sketch);
        out["remindAt"] = note.remind_at.into();
        out["repeat"] = json!(note.repeat);
        out["versions"] = self
            .0
            .versions(id)
            .iter()
            .map(|version| json!([version.at, version.plain_text()]))
            .collect();
        out["links"] = self
            .0
            .notes()
            .into_iter()
            .filter(|other| {
                other.id != id && other.place == Place::Notes && other.links_to(note.heading())
            })
            .map(|other| json!([other.id, other.heading()]))
            .collect();

        let words = note.words();

        out["counts"] = json!([words.split_whitespace().count(), words.chars().count()]);
        Some(out.to_string())
    }

    /// Change something: see `ops::Op`. `None` when nothing changed, else what was made.
    pub fn act(&mut self, op: &str, now: f64) -> Result<Option<String>, JsError> {
        let op = serde_json::from_str(op).map_err(failed)?;

        ops::run(&mut self.0, op, now as u64).map_err(failed)
    }

    /// The reminders that have come, as JSON: id, when, and how it repeats.
    pub fn due(&self, now: f64) -> String {
        let due: Vec<Value> = self
            .0
            .notes()
            .into_iter()
            .filter(|note| note.place != Place::Trash)
            .filter(|note| note.next_reminder().is_some_and(|at| at <= now as u64))
            .map(|note| json!([note.id, note.remind_at, note.repeat, note.heading()]))
            .collect();

        Value::Array(due).to_string()
    }

    /// Those to come: id, title, when it was put off to, when it comes, and how it repeats.
    pub fn coming(&self) -> String {
        let coming: Vec<Value> = self
            .0
            .notes()
            .into_iter()
            .filter(|note| note.place != Place::Trash && note.next_reminder().is_some())
            .map(|note| {
                json!([
                    note.id,
                    note.heading().trim_start_matches(['#', ' ']),
                    note.snoozed,
                    note.remind_at,
                    note.repeat
                ])
            })
            .collect();

        Value::Array(coming).to_string()
    }

    /// The note as a file for others: its name, its kind and what is in it.
    pub fn file(&self, id: &str) -> Option<Vec<String>> {
        let note = self.0.get(id)?;
        let (ending, mime, text) = match note.kind {
            NoteKind::Database => (
                "csv",
                "text/csv",
                Database::parse(&note.text).ok()?.to_csv(),
            ),
            NoteKind::Board => ("excalidraw", "application/json", note.text.clone()),
            _ => ("md", "text/markdown", library::markdown(note)),
        };

        Some(vec![
            format!("{}.{ending}", library::file_name(note.heading())),
            mime.to_owned(),
            text,
        ])
    }

    /// The note as plain text.
    #[wasm_bindgen(js_name = plainText)]
    pub fn plain_text(&self, id: &str) -> Option<String> {
        self.0.get(id).map(Note::plain_text)
    }

    /// Make notes of a file. Its id.
    #[wasm_bindgen(js_name = takeFile)]
    pub fn take_file(
        &mut self,
        name: &str,
        bytes: &[u8],
        folder: &str,
        now: f64,
    ) -> Result<String, JsError> {
        let (stem, ending) = name.rsplit_once('.').unwrap_or((name, ""));
        let text = || {
            std::str::from_utf8(bytes)
                .map(|text| text.trim_start_matches('\u{feff}').to_owned())
                .map_err(|_| JsError::new("This file is no text"))
        };
        let of = |kind, text| Note {
            kind,
            title: stem.to_owned(),
            text,
            ..Note::default()
        };
        let ending = ending.to_ascii_lowercase();
        let mut note = match ending.as_str() {
            "docx" => of(
                NoteKind::Document,
                docx::to_markdown(bytes).map_err(failed)?,
            ),
            "xlsx" | "xlsm" | "pptx" | "odt" | "ods" | "odp" => {
                of(NoteKind::Document, words_of(&ending, bytes)?)
            }
            "csv" => of(
                NoteKind::Database,
                Database::from_csv(&text()?)
                    .ok_or_else(|| JsError::new("There is no table in this file"))?
                    .to_text(),
            ),
            "excalidraw" | "json" => {
                let text = text()?;

                if !text.contains("\"excalidraw\"") {
                    return Err(JsError::new("This file is no board"));
                }

                of(
                    NoteKind::Board,
                    Board::parse(&text).map_err(failed)?.to_text(),
                )
            }
            "md" | "markdown" | "txt" | "" => library::parse(stem, &text()?),
            _ => return Err(JsError::new("Files of this kind cannot be read")),
        };

        if !folder.is_empty() {
            note.folder = aujar_vault::notes::clean_folder(folder);
        }

        self.0.add(note, now as u64).map_err(failed)
    }

    /// All notes but those in the Trash as files in a zip file. `pictures` are the names and the
    /// contents of their pictures, one after the other.
    pub fn pack(&self, pictures: Vec<JsValue>) -> Option<Vec<u8>> {
        let mut files: Vec<(String, Vec<u8>)> = Vec::new();

        for note in self.0.notes() {
            if note.place == Place::Trash {
                continue;
            }

            let [name, _, text] = <[String; 3]>::try_from(self.file(&note.id)?).ok()?;
            let folder = if note.folder.is_empty() {
                String::new()
            } else {
                let parts: Vec<String> = note.folder.split('/').map(library::file_name).collect();

                parts.join("/") + "/"
            };
            let (stem, ending) = name.rsplit_once('.').unwrap_or((&name, "md"));
            let mut path = format!("{folder}{name}");
            let mut count = 2;

            while files
                .iter()
                .any(|(known, _)| known.eq_ignore_ascii_case(&path))
            {
                path = format!("{folder}{stem} {count}.{ending}");
                count += 1;
            }

            // The pictures are beside the topmost folder.
            let up = "../".repeat(folder.matches('/').count());

            files.push((
                path,
                text.replace("](files/", &format!("]({up}files/"))
                    .into_bytes(),
            ));
        }

        for two in pictures.chunks_exact(2) {
            let name = two[0].as_string()?;

            files.push((name, js_bytes(&two[1])));
        }

        zip::pack(&files)
    }

    /// Notes as an e-book, one chapter each. `pictures` as in [`Notes::pack`].
    pub fn book(&self, ids: Vec<String>, title: &str, pictures: Vec<JsValue>) -> Option<Vec<u8>> {
        let chapters: Vec<_> = ids
            .iter()
            .filter_map(|id| self.0.get(id))
            .map(|note| (note.heading().to_owned(), html::note(note)))
            .collect();
        let pictures = pictures
            .chunks_exact(2)
            .filter_map(|two| Some((two[0].as_string()?, js_bytes(&two[1]))))
            .collect();
        let id = format!("urn:aujar:{}", ids.first()?);

        zip::pack(&epub::files_of(title, &id, &chapters, pictures))
    }

    // ---- Databases -----------------------------------------------------------------------------

    /// A view of a database, worked out: its fields, its rows in groups, and what is under them.
    pub fn table(&self, id: &str, view: usize) -> Result<String, JsError> {
        let note = self
            .0
            .get(id)
            .ok_or_else(|| JsError::new("The note is not there any more"))?;
        let data = Database::parse(&note.text).map_err(failed)?;
        let at = view.min(data.views.len().saturating_sub(1));
        let view = &data.views[at];
        let shown = data.shown(view);
        let groups: Vec<Value> = data
            .groups(view)
            .into_iter()
            .map(|group| {
                let rows: Vec<&_> = group.rows.iter().map(|row| &data.rows[*row]).collect();

                json!({"value": group.value, "color": hue(group.color), "rows": rows})
            })
            .collect();
        let sums: Vec<String> = data
            .fields
            .iter()
            .map(|field| data.summary(field, &shown))
            .collect();
        let hues: serde_json::Map<String, Value> = data
            .fields
            .iter()
            .map(|field| {
                let choices: serde_json::Map<String, Value> = field
                    .choices
                    .iter()
                    .map(|choice| (choice.name.clone(), json!(hue(choice.color))))
                    .collect();

                (field.id.to_string(), Value::Object(choices))
            })
            .collect();

        Ok(json!({
            "fields": data.fields,
            "views": data.views,
            "at": at,
            "groups": groups,
            "sums": sums,
            "hues": hues,
            "count": [shown.len(), data.rows.len()],
        })
        .to_string())
    }

    /// Change a database: see `ops::Data`. The id of what was made.
    #[wasm_bindgen(js_name = actTable)]
    pub fn act_table(&mut self, id: &str, op: &str, now: f64) -> Result<Option<u32>, JsError> {
        let op = serde_json::from_str(op).map_err(failed)?;
        let note = self
            .0
            .get(id)
            .ok_or_else(|| JsError::new("The note is not there any more"))?;
        let before = note.text.clone();
        let mut data = Database::parse(&before).map_err(failed)?;
        let made = ops::change(&mut data, op);
        let text = ops::Op::Text {
            id: id.to_owned(),
            before,
            text: data.to_text(),
        };

        ops::run(&mut self.0, text, now as u64).map_err(failed)?;
        Ok(made)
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

    /// Put the demo folders in, or what is missing of them. The files that go with them, each with
    /// its path first.
    pub fn demo(&mut self, now: f64) -> Result<Vec<JsValue>, JsError> {
        let mut new = demo::notes();
        let mut out = Vec::new();

        if self.0.look(|marks| marks.is_locked_folder(demo::NAME)) {
            return Err(JsError::new("The folder Demo is locked. Unlock it first"));
        }

        new.retain(|note| {
            !self.0.notes().iter().any(|old| {
                old.place != Place::Trash && old.title == note.title && old.is_in(demo::NAME)
            })
        });

        for (name, svg) in demo::PICTURES {
            let link = format!("]({name})");

            if !new.iter().any(|note| note.text.contains(&link)) {
                continue;
            }

            let (kept, write) = self.0.add_picture("svg", svg.as_bytes()).map_err(failed)?;

            for note in &mut new {
                note.text = note.text.replace(&link, &format!("]({kept})"));
            }

            out.extend([write.path.into(), write.bytes.into()]);
        }

        // One minute apart, so that they stand in the order they are written in.
        for (index, note) in (0_u64..).zip(new) {
            self.0
                .add(note, (now as u64).saturating_sub(index * 60))
                .map_err(failed)?;
        }

        Ok(out)
    }
}

fn hue(color: Color) -> Option<String> {
    color.rgb().map(|color| format!("#{color:06x}"))
}

fn js_bytes(value: &JsValue) -> Vec<u8> {
    use wasm_bindgen::JsCast as _;

    value
        .dyn_ref::<js_sys::Uint8Array>()
        .map(js_sys::Uint8Array::to_vec)
        .unwrap_or_default()
}

// ---- Without a folder --------------------------------------------------------------------------

fn options(places: u8, lakh: bool) -> Options {
    Options { places, lakh }
}

/// The blocks of a text, each with how it is shown, as JSON.
#[wasm_bindgen]
pub fn page_of(text: &str, places: u8, lakh: bool, dark: bool) -> String {
    let mut blocks = blocks::parse(text);

    Value::Array(page::page(&mut blocks, options(places, lakh), dark)).to_string()
}

/// The same from blocks as JSON.
#[wasm_bindgen]
pub fn page_from(blocks: &str, places: u8, lakh: bool, dark: bool) -> Result<String, JsError> {
    let mut blocks: Vec<Block> = serde_json::from_str(blocks).map_err(failed)?;

    Ok(Value::Array(page::page(&mut blocks, options(places, lakh), dark)).to_string())
}

/// The text of blocks as JSON.
#[wasm_bindgen]
pub fn text_from(blocks: &str) -> Result<String, JsError> {
    let blocks: Vec<Block> = serde_json::from_str(blocks).map_err(failed)?;

    Ok(blocks::write(&blocks))
}

/// The blocks of a text as JSON, not worked out.
#[wasm_bindgen]
pub fn blocks_of(text: &str) -> String {
    json!(blocks::parse(text)).to_string()
}

/// The templates that come with the app, as JSON: for each use its `id`, `name` and `notes`.
#[wasm_bindgen]
pub fn kits() -> String {
    let all: Vec<Value> = kits::KITS
        .iter()
        .map(|kit| {
            let notes: Vec<Value> = kit
                .notes()
                .iter()
                .map(|note| {
                    json!({
                        "name": kits::name_of(&note.title),
                        "title": note.title,
                        "kind": note.kind.label(),
                        "text": note.text,
                    })
                })
                .collect();

            json!({ "id": kit.id, "name": kit.name, "notes": notes })
        })
        .collect();

    Value::Array(all).to_string()
}

/// The block that typing this at the start of a line makes.
#[wasm_bindgen]
pub fn typed(start: &str) -> Option<String> {
    Block::typed(start).map(|block| json!(block).to_string())
}

/// Change a table of a document: see `ops::Cells`.
#[wasm_bindgen]
pub fn reshape(table: &str, op: &str) -> Result<String, JsError> {
    let mut table: Block = serde_json::from_str(table).map_err(failed)?;

    ops::reshape(&mut table, serde_json::from_str(op).map_err(failed)?);
    Ok(json!(table).to_string())
}

/// A graph after `blocks`: its SVG and what part it shows, as JSON.
#[wasm_bindgen]
pub fn graph(blocks: &str, text: &str, view: &[f64], dark: bool) -> Result<String, JsError> {
    let mut blocks: Vec<Block> = serde_json::from_str(blocks).map_err(failed)?;
    let view = match view {
        [ax, bx, ay, by] if ax < bx && ay < by => Some(View {
            x: (*ax, *bx),
            y: (*ay, *by),
        }),
        _ => None,
    };
    let (svg, view) = page::graph(text, page::names(&mut blocks), view, (640., 400.), dark);

    Ok(json!({"svg": svg, "view": [view.x.0, view.x.1, view.y.0, view.y.1]}).to_string())
}

/// A drawing pad as SVG.
#[wasm_bindgen]
pub fn sketch_svg(sketch: &str, width: u32, dark: bool) -> Result<String, JsError> {
    let sketch: Sketch = serde_json::from_str(sketch).map_err(failed)?;
    let (ink, paper) = if dark {
        (0xec_ee_f2, 0x1a_1d_22)
    } else {
        (0x14_16_1a, 0xff_ff_ff)
    };

    Ok(sketch.to_svg(width, ink, paper))
}

/// Rub out in a drawing pad.
#[wasm_bindgen]
pub fn sketch_erase(sketch: &str, x: i32, y: i32, radius: i32) -> Result<String, JsError> {
    let mut sketch: Sketch = serde_json::from_str(sketch).map_err(failed)?;

    sketch.erase((x, y), radius);
    Ok(json!(sketch).to_string())
}

/// What there is to choose from: colors, kinds of fields, tests and layouts, with their names.
#[wasm_bindgen]
pub fn choices() -> String {
    let colors: Vec<Value> = Color::ALL
        .iter()
        .map(|color| json!([color, color.label(), hue(*color)]))
        .collect();
    let kinds: Vec<Value> = FieldKind::ALL
        .iter()
        .map(|kind| json!([kind, kind.label()]))
        .collect();
    let tests: Vec<Value> = Test::ALL
        .iter()
        .map(|test| json!([test, test.label(), test.takes_value()]))
        .collect();
    let layouts: Vec<Value> = Layout::ALL
        .iter()
        .map(|layout| json!([layout, layout.label()]))
        .collect();

    json!({"colors": colors, "kinds": kinds, "tests": tests, "layouts": layouts}).to_string()
}

/// What changed from one text to another, as JSON: `[sign, line]`.
#[wasm_bindgen]
pub fn changes(old: &str, new: &str) -> String {
    use aujar_vault::notes::diff::{Line, lines};

    let lines: Vec<Value> = lines(old, new)
        .into_iter()
        .map(|line| match line {
            Line::Same(text) => json!([" ", text]),
            Line::Removed(text) => json!(["-", text]),
            Line::Added(text) => json!(["+", text]),
        })
        .collect();

    Value::Array(lines).to_string()
}

/// An office document as the text of a note.
#[wasm_bindgen]
pub fn words_of(ending: &str, bytes: &[u8]) -> Result<String, JsError> {
    if ending == "docx" {
        return docx::to_markdown(bytes).map_err(failed);
    }

    office::to_markdown(ending, bytes)
        .ok_or_else(|| JsError::new("Files of this kind cannot be read"))?
        .map_err(failed)
}

/// An e-book.
#[wasm_bindgen]
pub struct Epub(epub::Book);

#[wasm_bindgen]
impl Epub {
    #[wasm_bindgen(constructor)]
    pub fn new(bytes: Vec<u8>) -> Result<Epub, JsError> {
        epub::Book::open(bytes).map(Self).map_err(failed)
    }

    #[wasm_bindgen(getter)]
    pub fn title(&self) -> String {
        self.0.title.clone()
    }

    #[wasm_bindgen(getter)]
    pub fn author(&self) -> String {
        self.0.author.clone()
    }

    /// The names of the chapters; those without one are empty.
    pub fn chapters(&self) -> Vec<String> {
        self.0
            .chapters
            .iter()
            .map(|chapter| chapter.title.clone())
            .collect()
    }

    pub fn chapter(&self, at: usize) -> Result<String, JsError> {
        self.0.chapter(at).map_err(failed)
    }

    pub fn picture(&self, path: &str) -> Option<Vec<u8>> {
        self.0.picture(path)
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

    #[test]
    fn a_row_says_the_words_and_not_the_marks() {
        for (line, words) in [
            ("> [!TIP]", ""),
            ("> [!TIP] Good to know", "Good to know"),
            ("$$", ""),
            ("```rust", ""),
            ("---", ""),
            ("**Before 1700:** in China", "Before 1700: in China"),
            ("- [ ] **Milk** and tea", "Milk and tea"),
            ("## Where to start", "Where to start"),
        ] {
            assert_eq!(said(line), words, "{line}");
        }
    }
}

// endregion: --- Tests
