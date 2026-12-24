//! Things kept to be put on any board: a file beside the notes, in Excalidraw's own format for
//! libraries, so one from there can be opened here and this one there.

use super::board::Element;
use serde_json::{Value, json};
use std::{
    fs, io,
    path::{Path, PathBuf},
};

/// The things of one drawing.
pub type Item = Vec<Element>;

pub fn path(notes_file: &Path) -> PathBuf {
    notes_file.with_file_name("board-library.excalidrawlib")
}

/// Read a library file, of the first version too.
pub fn read(text: &str) -> Result<Vec<Item>, String> {
    let error = |error: serde_json::Error| format!("not a library: {error}");
    let mut file: Value = serde_json::from_str(text).map_err(error)?;
    let named = if file.get("libraryItems").is_some() {
        "libraryItems"
    } else {
        "library"
    };
    let items = file.get_mut(named).map(Value::take).unwrap_or_default();
    let Value::Array(items) = items else {
        return Err("not a library: it has no items".to_owned());
    };

    Ok(items
        .into_iter()
        .map(|mut item| match item.get_mut("elements") {
            Some(elements) => elements.take(),
            None => item,
        })
        .filter_map(|elements| serde_json::from_value::<Item>(elements).ok())
        .map(|mut item| {
            item.retain(|element| !element.is_deleted);
            item
        })
        .filter(|item| !item.is_empty())
        .collect())
}

pub fn write(items: &[Item]) -> String {
    let items: Vec<Value> = items
        .iter()
        .enumerate()
        .map(|(at, elements)| {
            json!({
                "id": format!("aujar-{}", at + 1),
                "status": "unpublished",
                "elements": elements,
            })
        })
        .collect();

    serde_json::to_string_pretty(&json!({
        "type": "excalidrawlib",
        "version": 2,
        "source": "https://github.com/4mritGiri/aujar",
        "libraryItems": items,
    }))
    .unwrap_or_default()
}

/// The library kept beside the notes; none is an empty one.
pub fn load(notes_file: &Path) -> Result<Vec<Item>, String> {
    match fs::read_to_string(path(notes_file)) {
        Ok(text) => read(&text),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(error) => Err(error.to_string()),
    }
}

pub fn save(notes_file: &Path, items: &[Item]) -> io::Result<()> {
    crate::disk::replace_only(&path(notes_file), write(items).as_bytes())
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_library_is_kept_and_read_from_both_versions() {
        let dir = tempfile::tempdir().unwrap();
        let notes = dir.path().join("notes.json");
        let item = vec![Element {
            id: "a".to_owned(),
            kind: "ellipse".to_owned(),
            ..Element::default()
        }];

        assert_eq!(load(&notes), Ok(Vec::new()));
        save(&notes, std::slice::from_ref(&item)).unwrap();
        assert_eq!(load(&notes), Ok(vec![item]));

        let first = r#"{"type":"excalidrawlib","version":1,"library":[[{"type":"line"}],[]]}"#;

        assert_eq!(read(first).unwrap()[0][0].kind, "line");
        assert_eq!(read(first).unwrap().len(), 1);
        assert!(read("{}").is_err());

        // One that cannot be read is not taken for an empty one.
        fs::write(path(&notes), "{").unwrap();
        assert!(load(&notes).is_err());
    }
}

// endregion: --- Tests
