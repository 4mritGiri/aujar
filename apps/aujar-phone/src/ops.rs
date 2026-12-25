//! What the page asks to be changed in a note, a folder or a database, one request at a time.

use aujar_vault::notes::{
    Check, Color, Comment, Note, NoteKind, Order, Paper, Place, Width,
    blocks::{Block, Kind},
    database::{Choice, Database, FieldKind, Layout, View},
    remind::Repeat,
    shape::Align,
    sketch::Sketch,
    sync::phone::Phone,
};
use serde::Deserialize;

type Done = Result<Option<String>, String>;

/// `{"do": "color", "id": "...", "color": "red"}`.
#[derive(Debug, Deserialize)]
#[serde(tag = "do", rename_all = "camelCase")]
pub enum Op {
    // A note.
    Add {
        note: Box<Note>,
    },
    Color {
        id: String,
        color: Color,
    },
    Labels {
        id: String,
        labels: Vec<String>,
    },
    Paper {
        id: String,
        paper: Paper,
    },
    Width {
        id: String,
        width: Width,
    },
    Indent {
        id: String,
        on: bool,
    },
    Lock {
        id: String,
        on: bool,
    },
    Kind {
        id: String,
        kind: NoteKind,
    },
    Folder {
        id: String,
        folder: String,
    },
    /// The links to it follow.
    Relink {
        old: String,
        new: String,
    },
    Duplicate {
        id: String,
    },
    Checks {
        id: String,
        checks: Vec<Check>,
    },
    /// The text of a database or a board, when it still is `before`.
    Text {
        id: String,
        before: String,
        text: String,
    },
    Title {
        id: String,
        title: String,
    },
    Sketch {
        id: String,
        sketch: Option<Sketch>,
    },
    Comments {
        id: String,
        comments: Vec<Comment>,
    },
    Restore {
        id: String,
        at: usize,
    },
    Remind {
        id: String,
        at: Option<u64>,
        repeat: Option<Repeat>,
    },
    Snooze {
        id: String,
        until: u64,
    },
    Answer {
        id: String,
    },
    /// It came; `next` is when it comes again.
    Ring {
        id: String,
        next: Option<u64>,
    },
    Remove {
        id: String,
    },
    EmptyTrash,
    Sweep,
    // Folders.
    AddFolder {
        folder: String,
    },
    MoveFolder {
        from: String,
        to: String,
    },
    CopyFolder {
        from: String,
        to: String,
    },
    TrashFolder {
        folder: String,
    },
    LockFolder {
        folder: String,
        on: bool,
    },
    PinFolder {
        folder: String,
        on: bool,
    },
    OrderFolder {
        folder: String,
        order: Option<By>,
    },
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum By {
    Edited,
    Created,
    Title,
}

impl From<By> for Order {
    fn from(by: By) -> Self {
        match by {
            By::Edited => Self::Edited,
            By::Created => Self::Created,
            By::Title => Self::Title,
        }
    }
}

const LOCKED: &str = "It is locked. Unlock it first";

fn edited(changed: bool) -> Done {
    Ok(changed.then(String::new))
}

/// Do it. `None` when nothing changed, else the id of what was made, or nothing.
pub fn run(phone: &mut Phone, op: Op, now: u64) -> Done {
    let failed = |error: aujar_vault::notes::sync::SyncError| error.to_string();
    // A lock is against changes, not against taking it away or answering a reminder.
    let free = |phone: &Phone, id: &str| -> Result<(), String> {
        match phone.get(id) {
            Some(note) if phone.is_locked(note) => Err(LOCKED.to_owned()),
            Some(_) => Ok(()),
            None => Err("The note is not there any more".to_owned()),
        }
    };
    let past = |phone: &mut Phone, id: &str, edit: &mut dyn FnMut(&mut Note)| -> Done {
        let before = phone.get(id).cloned();

        phone
            .with(|notes| notes.edit(id, None, |note| edit(note)))
            .map_err(failed)?;
        edited(phone.get(id) != before.as_ref())
    };
    let made = |result: Result<(), aujar_vault::notes::sync::SyncError>| -> Done {
        result.map(|()| Some(String::new())).map_err(failed)
    };

    match op {
        Op::Add { note } => {
            note.kind.check(&note.text)?;
            phone.add(*note, now).map(Some).map_err(failed)
        }
        Op::Color { id, color } => {
            free(phone, &id)?;
            edited(phone.edit(&id, None, |note| note.color = color))
        }
        Op::Labels { id, labels } => {
            free(phone, &id)?;
            edited(phone.edit(&id, None, |note| {
                note.labels.clear();

                for label in labels {
                    let label = label.trim().trim_start_matches('#').to_owned();

                    if !label.is_empty() && !note.labels.contains(&label) {
                        note.labels.push(label);
                    }
                }
            }))
        }
        Op::Paper { id, paper } => edited(phone.edit(&id, None, |note| note.paper = paper)),
        Op::Width { id, width } => edited(phone.edit(&id, None, |note| note.width = width)),
        Op::Indent { id, on } => edited(phone.edit(&id, None, |note| note.indented = on)),
        Op::Lock { id, on } => past(phone, &id, &mut |note| note.locked = on),
        Op::Kind { id, kind } => {
            free(phone, &id)?;
            edited(phone.edit(&id, None, |note| {
                // A database is no page: only these two are the same text.
                if note.kind.is_text() && kind.is_text() {
                    note.kind = kind;
                }
            }))
        }
        Op::Folder { id, folder } => {
            free(phone, &id)?;
            phone
                .with(|notes| notes.file_under(&id, &folder))
                .map(|done| done.then(String::new))
                .map_err(failed)
        }
        Op::Relink { old, new } => phone
            .with(|notes| notes.relink(&old, &new))
            .map(|count| (count > 0).then(|| count.to_string()))
            .map_err(failed),
        Op::Duplicate { id } => {
            let Some(mut copy) = phone.get(&id).cloned() else {
                return Ok(None);
            };

            copy.title = format!("{} (copy)", copy.heading().trim_start_matches(['#', ' ']));
            copy.pinned = false;
            copy.locked = false;
            copy.place = Place::Notes;
            copy.trashed_at = None;
            copy.set_reminder(None, None);
            phone.add(copy, now).map(Some).map_err(failed)
        }
        Op::Checks { id, checks } => {
            free(phone, &id)?;
            edited(phone.edit(&id, Some(now), |note| note.checks = checks))
        }
        Op::Text { id, before, text } => {
            free(phone, &id)?;

            let note = phone.get(&id).ok_or("The note is not there any more")?;

            if note.text != before {
                return Err("It was changed on a computer meanwhile".to_owned());
            }

            note.kind.check(&text)?;
            edited(phone.edit(&id, Some(now), |note| note.text = text))
        }
        Op::Title { id, title } => {
            free(phone, &id)?;
            edited(phone.edit(&id, Some(now), |note| {
                title.trim().clone_into(&mut note.title);
            }))
        }
        Op::Sketch { id, sketch } => {
            free(phone, &id)?;
            edited(phone.edit(&id, Some(now), |note| {
                note.sketch = sketch.filter(|sketch| !sketch.is_empty());
            }))
        }
        Op::Comments { id, comments } => {
            past(phone, &id, &mut |note| note.comments.clone_from(&comments))
        }
        Op::Restore { id, at } => {
            free(phone, &id)?;
            edited(phone.restore(&id, at, now))
        }
        Op::Remind { id, at, repeat } => past(phone, &id, &mut |note| {
            note.set_reminder(at, repeat.clone());
        }),
        Op::Snooze { id, until } => past(phone, &id, &mut |note| note.snooze(until)),
        Op::Answer { id } => past(phone, &id, &mut Note::answer),
        Op::Ring { id, next } => {
            let before = phone.get(&id).cloned();

            phone
                .with(|notes| notes.ring(&id, now, next))
                .map_err(failed)?;
            edited(phone.get(&id) != before.as_ref())
        }
        Op::Remove { id } => {
            free(phone, &id)?;
            made(phone.with(|notes| notes.remove(&id)))
        }
        Op::EmptyTrash => made(phone.with(aujar_vault::notes::Notes::empty_trash)),
        Op::Sweep => {
            let before = phone.notes().len();

            phone.with(|notes| notes.sweep(now)).map_err(failed)?;
            edited(phone.notes().len() != before)
        }
        Op::AddFolder { folder } => made(phone.with(|notes| notes.add_folder(&folder))),
        Op::MoveFolder { from, to } => {
            if to == from || to.starts_with(&format!("{from}/")) {
                return Err("A folder cannot go into itself".to_owned());
            }

            made(phone.with(|notes| notes.move_folder(&from, &to).map(|_| ())))
        }
        Op::CopyFolder { from, to } => {
            if to.is_empty() || to == from || to.starts_with(&format!("{from}/")) {
                return Err("A folder cannot go into itself".to_owned());
            }

            made(phone.with(|notes| notes.copy_folder(&from, &to, now, |_| {})))
        }
        Op::TrashFolder { folder } => made(phone.with(|notes| notes.trash_folder(&folder, now))),
        Op::LockFolder { folder, on } => made(phone.with(|notes| notes.lock_folder(&folder, on))),
        Op::PinFolder { folder, on } => made(phone.with(|notes| notes.pin_folder(&folder, on))),
        Op::OrderFolder { folder, order } => {
            made(phone.with(|notes| notes.order_folder(&folder, order.map(Order::from))))
        }
    }
}

/// A change of a database.
#[derive(Debug, Deserialize)]
#[serde(tag = "do", rename_all = "camelCase")]
pub enum Data {
    Set {
        row: u32,
        field: u32,
        value: String,
    },
    AddRow {
        view: usize,
        group: String,
    },
    CopyRow {
        row: u32,
    },
    RemoveRow {
        row: u32,
    },
    MoveRow {
        row: u32,
        up: bool,
    },
    AddField {
        name: String,
        kind: FieldKind,
    },
    NameField {
        field: u32,
        name: String,
    },
    KindField {
        field: u32,
        kind: FieldKind,
    },
    MoveField {
        field: u32,
        up: bool,
    },
    RemoveField {
        field: u32,
    },
    AddChoice {
        field: u32,
        name: String,
    },
    NameChoice {
        field: u32,
        old: String,
        new: String,
    },
    ColorChoice {
        field: u32,
        name: String,
        color: Color,
    },
    AddView {
        name: String,
        layout: Layout,
    },
    View {
        at: usize,
        view: View,
    },
    RemoveView {
        at: usize,
    },
}

/// Do it. The id of a new row or field, or the place of a new view.
pub fn change(data: &mut Database, op: Data) -> Option<u32> {
    match op {
        Data::Set { row, field, value } => data.set(row, field, &value),
        Data::AddRow { view, group } => return Some(data.add_row_in(view, &group)),
        Data::CopyRow { row } => return data.copy_row(row),
        Data::RemoveRow { row } => data.rows.retain(|known| known.id != row),
        Data::MoveRow { row, up } => {
            let at = data.rows.iter().position(|known| known.id == row)?;

            let to = step(at, data.rows.len(), up)?;

            data.rows.swap(at, to);
        }
        Data::AddField { name, kind } => return Some(data.add_field(name.trim(), kind)),
        Data::NameField { field, name } => {
            name.trim().clone_into(&mut data.field_mut(field)?.name);
        }
        Data::KindField { field, kind } => data.retype(field, kind),
        Data::MoveField { field, up } => {
            let at = data.fields.iter().position(|known| known.id == field)?;
            let to = step(at, data.fields.len(), up)?;

            // The first one is the title of the rows.
            if at > 0 && to > 0 {
                data.fields.swap(at, to);
            }
        }
        Data::RemoveField { field } => data.remove_field(field),
        Data::AddChoice { field, name } => {
            let name = name.trim().replace(',', " ");
            let color = Color::ALL[1..][data.field(field)?.choices.len() % 10];
            let choices = &mut data.field_mut(field)?.choices;

            if !name.is_empty() && !choices.iter().any(|choice| choice.name == name) {
                choices.push(Choice { name, color });
            }
        }
        Data::NameChoice { field, old, new } => data.rename_choice(field, &old, &new),
        Data::ColorChoice { field, name, color } => {
            data.field_mut(field)?
                .choices
                .iter_mut()
                .find(|choice| choice.name == name)?
                .color = color;
        }
        Data::AddView { name, layout } => {
            // Columns need a field to go by.
            let group = data
                .fields
                .iter()
                .find(|field| layout == Layout::Board && field.kind == FieldKind::Select)
                .map(|field| field.id);

            data.views.push(View {
                name,
                layout,
                group,
                ..View::default()
            });
            return u32::try_from(data.views.len() - 1).ok();
        }
        Data::View { at, view } => *data.views.get_mut(at)? = view,
        Data::RemoveView { at } => {
            if data.views.len() > 1 && at < data.views.len() {
                data.views.remove(at);
            }
        }
    }

    None
}

fn step(at: usize, length: usize, up: bool) -> Option<usize> {
    if up {
        at.checked_sub(1)
    } else {
        Some(at + 1).filter(|to| *to < length)
    }
}

/// A change of a table in a document.
#[derive(Debug, Deserialize)]
#[serde(tag = "do", rename_all = "camelCase")]
pub enum Cells {
    AddRow { at: usize },
    AddColumn { at: usize },
    RemoveRow { at: usize },
    RemoveColumn { at: usize },
    MoveRow { at: usize, up: bool },
    MoveColumn { at: usize, up: bool },
    Align { at: usize, align: Align },
    Header { on: bool },
}

pub fn reshape(table: &mut Block, op: Cells) {
    if table.kind != Kind::Table {
        return;
    }

    let (rows, columns) = (table.rows.len(), table.columns());

    match op {
        Cells::AddRow { at } => table.insert_row(at.min(rows)),
        Cells::AddColumn { at } => table.insert_column(at.min(columns)),
        // The first row stays: it is the header in Markdown.
        Cells::RemoveRow { at } if rows > 1 && at < rows => table.remove_rows(at..at + 1),
        Cells::RemoveColumn { at } if columns > 1 && at < columns => {
            table.remove_columns(at..at + 1);
        }
        Cells::MoveRow { at, up } => {
            if let Some(to) = step(at, rows, up) {
                table.move_row(at, to);
            }
        }
        Cells::MoveColumn { at, up } => {
            if let Some(to) = step(at, columns, up) {
                table.move_column(at, to);
            }
        }
        Cells::Align { at, align } if at < columns => table.align_columns(at..at + 1, align),
        Cells::Header { on } => table.shape.no_header = !on,
        _ => {}
    }
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    fn done(phone: &mut Phone, op: &str, now: u64) -> Done {
        run(phone, serde_json::from_str(op).unwrap(), now)
    }

    #[test]
    fn notes_and_folders_are_changed_by_requests() {
        let mut phone = Phone::alone("Phone").unwrap();
        let id = done(
            &mut phone,
            r#"{"do":"add","note":{"title":"Bus","text":"at 9","kind":"document"}}"#,
            1,
        )
        .unwrap()
        .unwrap();
        let on = |op: &str| op.replace("ID", &id);

        for op in [
            r#"{"do":"color","id":"ID","color":"red"}"#,
            r##"{"do":"labels","id":"ID","labels":["#home"," home ","x"]}"##,
            r#"{"do":"folder","id":"ID","folder":"Trips/East"}"#,
            r#"{"do":"checks","id":"ID","checks":[{"text":"pay","done":false}]}"#,
            r#"{"do":"remind","id":"ID","at":100,"repeat":{"every":1,"unit":"day"}}"#,
        ] {
            assert!(done(&mut phone, &on(op), 2).unwrap().is_some(), "{op}");
        }

        let note = phone.get(&id).unwrap();

        assert_eq!(note.labels, ["home", "x"]);
        assert_eq!(note.folder, "Trips/East");

        done(
            &mut phone,
            &on(r#"{"do":"ring","id":"ID","next":200}"#),
            150,
        )
        .unwrap();
        assert_eq!(phone.get(&id).unwrap().remind_at, Some(200));
        assert_eq!(phone.get(&id).unwrap().rang, Some(100));

        // Locked: nothing but the lock and the reminder can be changed.
        done(&mut phone, &on(r#"{"do":"lock","id":"ID","on":true}"#), 3).unwrap();
        assert!(
            done(
                &mut phone,
                &on(r#"{"do":"color","id":"ID","color":"blue"}"#),
                3
            )
            .is_err()
        );
        assert!(done(&mut phone, &on(r#"{"do":"remove","id":"ID"}"#), 3).is_err());
        assert!(done(&mut phone, r#"{"do":"trashFolder","folder":"Trips"}"#, 3).is_err());
        done(&mut phone, &on(r#"{"do":"answer","id":"ID"}"#), 3).unwrap();
        assert_eq!(phone.get(&id).unwrap().rang, None);
        done(&mut phone, &on(r#"{"do":"lock","id":"ID","on":false}"#), 3).unwrap();

        assert!(
            done(
                &mut phone,
                r#"{"do":"moveFolder","from":"Trips","to":"Trips/A"}"#,
                4
            )
            .is_err()
        );
        done(&mut phone, r#"{"do":"trashFolder","folder":"Trips"}"#, 4).unwrap();
        assert_eq!(phone.get(&id).unwrap().place, Place::Trash);
        done(&mut phone, r#"{"do":"emptyTrash"}"#, 5).unwrap();
        assert!(phone.notes().is_empty());
    }

    #[test]
    fn a_text_that_is_no_database_is_not_written() {
        let mut phone = Phone::alone("Phone").unwrap();
        let id = done(&mut phone, r#"{"do":"add","note":{"kind":"database"}}"#, 1)
            .unwrap()
            .unwrap();
        let text = |before: &str, text: &str| Op::Text {
            id: id.clone(),
            before: before.to_owned(),
            text: text.to_owned(),
        };

        assert!(run(&mut phone, text("", "not json"), 2).is_err());
        assert!(run(&mut phone, text("older", "{}"), 2).is_err());
        assert!(run(&mut phone, text("", "{}"), 2).unwrap().is_some());
    }

    #[test]
    fn databases_are_changed_by_requests() {
        let mut data = Database::starter();
        let mut act = |op: &str| change(&mut data, serde_json::from_str(op).unwrap());
        let row = act(r#"{"do":"addRow","view":1,"group":"Doing"}"#).unwrap();

        act(&format!(
            r#"{{"do":"set","row":{row},"field":1,"value":"Paint"}}"#
        ));
        act(r#"{"do":"addField","name":" Price ","kind":"number"}"#);
        act(r#"{"do":"moveField","field":4,"up":true}"#);
        act(r#"{"do":"moveField","field":2,"up":true}"#);
        act(r#"{"do":"addChoice","field":2,"name":"Later"}"#);
        act(r#"{"do":"nameChoice","field":2,"old":"Doing","new":"Now"}"#);
        assert_eq!(
            act(r#"{"do":"addView","name":"Cards","layout":"board"}"#),
            Some(2)
        );
        assert_eq!(data.value(row, 1), "Paint");
        assert_eq!(data.value(row, 2), "Now");
        assert_eq!(data.views[2].group, Some(2));

        let names: Vec<&str> = data
            .fields
            .iter()
            .map(|field| field.name.as_str())
            .collect();

        // The title stays first.
        assert_eq!(names, ["Name", "Status", "Price", "Date"]);
    }

    #[test]
    fn a_table_keeps_a_row_and_a_column() {
        let mut table = Block::table(1, 0);

        reshape(&mut table, Cells::RemoveRow { at: 0 });
        reshape(&mut table, Cells::RemoveColumn { at: 0 });
        assert_eq!((table.rows.len(), table.columns()), (1, 1));
        reshape(&mut table, Cells::AddRow { at: 9 });
        reshape(&mut table, Cells::AddColumn { at: 9 });
        assert_eq!((table.rows.len(), table.columns()), (2, 2));
    }
}

// endregion: --- Tests
