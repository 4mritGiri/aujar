//! Two versions of a note, made apart on two computers, as one.
//!
//! Both computers do this by themselves and must get the same: nothing here depends on which of
//! the versions is from here. What cannot be put together is never dropped: it comes back as a
//! note of its own.

use super::{
    Check, Comment, Note, NoteKind, Place, board::Board, database::Database, diff, gathered,
};
use serde_json::{Map, Value, json};
use std::{
    cmp::Ordering,
    collections::{BTreeSet, HashSet},
};

pub(super) struct Merged {
    pub note: Note,
    /// The version that could not be put into it as a whole.
    pub other: Option<Note>,
}

/// What belongs together and is taken from one version.
const REMINDER: [&str; 4] = ["remind_at", "repeat", "snoozed", "rang"];
const PLACE: [&str; 2] = ["place", "trashed_at"];
/// Where a thing on a board is.
const GEOMETRY: [&str; 6] = ["x", "y", "width", "height", "angle", "points"];
/// Of a board or a database, what is no loss when both changed it.
const LIGHT: [&str; 12] = [
    "views",
    "appState",
    "version",
    "versionNonce",
    "updated",
    "seed",
    "index",
    "boundElements",
    "startBinding",
    "endBinding",
    "groupIds",
    "color",
];

/// `base` is what both were made from, when it is known.
pub(super) fn merge(base: Option<&Note>, one: &Note, two: &Note) -> Merged {
    // The newer one counts where only one can.
    let (a, b) = if newer(one, two) == Ordering::Less {
        (two, one)
    } else {
        (one, two)
    };

    match base {
        Some(base) => with_base(base, a, b),
        None => without_base(a, b),
    }
}

fn newer(one: &Note, two: &Note) -> Ordering {
    let whole = |note: &Note| serde_json::to_string(note).unwrap_or_default();

    one.updated
        .cmp(&two.updated)
        .then_with(|| whole(one).cmp(&whole(two)))
}

fn same_words(a: &Note, b: &Note) -> bool {
    a.kind == b.kind
        && a.title == b.title
        && a.text == b.text
        && a.checks == b.checks
        && a.sketch == b.sketch
}

/// Whether everything written in `b` is in `a` too.
fn holds(a: &Note, b: &Note) -> bool {
    let title = b.title.trim();

    same_words(a, b)
        || (a.kind == b.kind
            && a.kind.is_text()
            && (title.is_empty() || title == a.title.trim())
            && (b.sketch.is_none() || a.sketch == b.sketch)
            && is_within(&lines(&b.text), &lines(&a.text))
            && is_within(&b.checks, &a.checks))
}

fn without_base(a: &Note, b: &Note) -> Merged {
    let other = (!holds(a, b)).then(|| b.clone());
    let mut note = a.clone();

    for label in &b.labels {
        if !note.labels.contains(label) {
            note.labels.push(label.clone());
        }
    }

    note.comments = comments(&[], &a.comments, &b.comments);
    note.gathered = gathered::merge(&[], &a.gathered, &b.gathered);

    // One that was not thrown away is still wanted.
    if a.place == Place::Trash {
        note.place = b.place;
        note.trashed_at = b.trashed_at;
    }

    note.created = a.created.min(b.created);
    Merged { note, other }
}

fn with_base(base: &Note, a: &Note, b: &Note) -> Merged {
    let Some(mut note) = simple_fields(base, a, b) else {
        return without_base(a, b);
    };
    let mut clash = changed_apart(&base.title, &a.title, &b.title)
        || changed_apart(&base.sketch, &a.sketch, &b.sketch);

    match texts(base, a, b, &mut clash) {
        Some(text) => note.text = text,
        None => {
            // From the version that has the kind the note gets, or it could not be read.
            let from = if note.kind == a.kind { a } else { b };

            note.text.clone_from(&from.text);
            clash = true;
        }
    }

    note.checks = three(&base.checks, &a.checks, &b.checks, |old, x, y| {
        if x.text == old.text {
            vec![Check {
                done: x.done,
                ..y.clone()
            }]
        } else if y.text == old.text {
            vec![Check {
                done: y.done,
                ..x.clone()
            }]
        } else {
            vec![x.clone(), y.clone()]
        }
    })
    .unwrap_or_else(|| {
        clash = true;
        a.checks.clone()
    });
    note.comments = comments(&base.comments, &a.comments, &b.comments);
    note.gathered = gathered::merge(&base.gathered, &a.gathered, &b.gathered);
    note.labels = sets(&base.labels, &a.labels, &b.labels);

    // Thrown away on one computer and written in on the other: it is still wanted.
    if note.place == Place::Trash {
        for side in [a, b] {
            if side.place != Place::Trash && !same_words(side, base) {
                note.place = side.place;
                note.trashed_at = side.trashed_at;
            }
        }
    }

    note.updated = a.updated.max(b.updated);
    note.created = a.created.min(b.created);

    // Only when something of it is really missing.
    let other = (clash && !holds(&note, b)).then(|| b.clone());

    Merged { note, other }
}

fn changed_apart<T: PartialEq>(base: &T, a: &T, b: &T) -> bool {
    a != b && a != base && b != base
}

/// The one that changed; the first when both did.
fn pick<'a, T: PartialEq>(base: &T, a: &'a T, b: &'a T) -> &'a T {
    if a == base { b } else { a }
}

/// Every field that is taken as a whole, also those a later Aujar adds.
fn simple_fields(base: &Note, a: &Note, b: &Note) -> Option<Note> {
    let object = |note: &Note| match serde_json::to_value(note) {
        Ok(Value::Object(fields)) => Some(fields),
        _ => None,
    };

    serde_json::from_value(Value::Object(fields(
        &object(base)?,
        &object(a)?,
        &object(b)?,
        &[&REMINDER, &PLACE],
        |_, base, a, b| pick(&base, &a, &b).cloned(),
    )))
    .ok()
}

/// Two objects as one: `units` are fields that are taken together, `both` gives the others.
fn fields(
    base: &Map<String, Value>,
    a: &Map<String, Value>,
    b: &Map<String, Value>,
    units: &[&[&str]],
    mut both: impl FnMut(&str, Option<&Value>, Option<&Value>, Option<&Value>) -> Option<Value>,
) -> Map<String, Value> {
    let mut out = Map::new();
    // In one order: both computers have to write the same.
    let keys: BTreeSet<&String> = a.keys().chain(b.keys()).collect();

    for key in keys {
        let unit = units.iter().find(|unit| unit.contains(&key.as_str()));
        let value = match unit {
            Some(unit) => {
                let of = |map: &Map<String, Value>| -> Vec<Option<Value>> {
                    unit.iter().map(|key| map.get(*key).cloned()).collect()
                };

                if of(a) == of(base) { b } else { a }.get(key).cloned()
            }
            None => both(key, base.get(key), a.get(key), b.get(key)),
        };

        if let Some(value) = value {
            out.insert(key.clone(), value);
        }
    }

    out
}

fn lines(text: &str) -> Vec<&str> {
    // Not `lines()`: a newline at the end stays.
    text.split('\n').collect()
}

/// The text of the note; `None` when the versions cannot be compared.
fn texts(base: &Note, a: &Note, b: &Note, clash: &mut bool) -> Option<String> {
    if a.text == b.text || b.text == base.text {
        return Some(a.text.clone());
    }

    if a.text == base.text {
        return Some(b.text.clone());
    }

    if [base, a, b].iter().all(|note| note.kind.is_text()) {
        let lines = three(
            &lines(&base.text),
            &lines(&a.text),
            &lines(&b.text),
            |old, x, y| {
                // Written into an empty line: as good as put in.
                if old.trim().is_empty() {
                    return vec![*x, *y];
                }

                *clash = true;
                vec![*x]
            },
        )?;

        return Some(lines.join("\n"));
    }

    if a.kind != b.kind || a.kind != base.kind {
        return None;
    }

    let read = |note: &Note| {
        if note.text.trim().is_empty() {
            return Some(json!({}));
        }

        serde_json::from_str::<Value>(&note.text).ok()
    };
    let merged = values("", Some(&read(base)?), &read(a)?, &read(b)?, clash).to_string();

    // Written as it always is, and only if it can be read.
    match a.kind {
        NoteKind::Board => Board::parse(&merged).ok().map(|board| board.to_text()),
        _ => Database::parse(&merged).ok().map(|data| data.to_text()),
    }
}

/// Two values of a board or a database as one. `key` is what the value is called.
fn values(key: &str, base: Option<&Value>, a: &Value, b: &Value, clash: &mut bool) -> Value {
    if a == b || base == Some(b) {
        return a.clone();
    }

    if base == Some(a) {
        return b.clone();
    }

    match (a, b) {
        _ if LIGHT.contains(&key) => a.clone(),
        (Value::Object(x), Value::Object(y)) => {
            let none = Map::new();
            let base = base.and_then(Value::as_object).unwrap_or(&none);

            Value::Object(fields(base, x, y, &[&GEOMETRY], |key, base, a, b| {
                match (a, b) {
                    (Some(a), Some(b)) => Some(values(key, base, a, b, clash)),
                    // Taken out on one side: it stays only if the other side changed it.
                    (Some(one), None) | (None, Some(one)) => {
                        (base != Some(one)).then(|| one.clone())
                    }
                    (None, None) => None,
                }
            }))
        }
        (Value::Array(x), Value::Array(y)) => {
            let base = base
                .and_then(Value::as_array)
                .map_or(&[][..], Vec::as_slice);

            if [base, x, y].iter().copied().flatten().all(has_id) {
                return Value::Array(by_id(key, base, x, y, clash));
            }

            let merged = three(base, x, y, |_, x, _| {
                *clash = true;
                vec![x.clone()]
            });

            Value::Array(merged.unwrap_or_else(|| {
                *clash = true;
                x.clone()
            }))
        }
        _ => {
            *clash = true;
            a.clone()
        }
    }
}

fn has_id(value: &Value) -> bool {
    value.get("id").is_some_and(|id| !id.is_null())
}

/// Lists of things with ids: those on a board, the rows and fields of a database.
fn by_id(key: &str, base: &[Value], a: &[Value], b: &[Value], clash: &mut bool) -> Vec<Value> {
    fn ids(list: &[Value]) -> Vec<&Value> {
        list.iter().map(|thing| &thing["id"]).collect()
    }

    let find = |list: &'_ [Value], id: &Value| list.iter().position(|thing| thing["id"] == *id);
    let order = three(&ids(base), &ids(a), &ids(b), |_, x, y| vec![*x, *y]).unwrap_or_default();
    let mut next = ids(base)
        .into_iter()
        .chain(ids(a))
        .chain(ids(b))
        .filter_map(Value::as_u64)
        .max()
        .unwrap_or(0);
    let mut seen = HashSet::new();
    let mut out = Vec::new();

    // Those taken out on one side but changed on the other are not in `order`.
    for id in order.into_iter().chain(ids(a)).chain(ids(b)) {
        if !seen.insert(id.to_string()) {
            continue;
        }

        let old = find(base, id).map(|at| &base[at]);

        match (find(a, id).map(|at| &a[at]), find(b, id).map(|at| &b[at])) {
            (Some(x), Some(y)) if old.is_none() && x != y && key == "rows" => {
                // Two new rows that happened to get the same number.
                let mut y = y.clone();

                next += 1;
                y["id"] = next.into();
                out.extend([x.clone(), y]);
            }
            (Some(x), Some(y)) => {
                // Two new fields with one number: the cells of one would be in the other.
                *clash |= old.is_none() && x != y;
                out.push(values("", old, x, y, clash));
            }
            (Some(one), None) | (None, Some(one)) if old != Some(one) => out.push(one.clone()),
            _ => {}
        }
    }

    out
}

/// What one version made of the lines of another: what stands for each (`None`: taken out), and
/// what was put in before each and at the end.
struct Side<T> {
    lines: Vec<Option<T>>,
    gaps: Vec<Vec<T>>,
}

impl<T: PartialEq> Side<T> {
    /// What is new, in any place.
    fn added<'a>(&'a self, base: &'a [T]) -> impl Iterator<Item = &'a T> {
        let changed = self
            .lines
            .iter()
            .zip(base)
            .filter_map(|(new, old)| new.as_ref().filter(|new| *new != old));

        self.gaps.iter().flatten().chain(changed)
    }
}

fn side<T: Clone + PartialEq>(base: &[T], new: &[T]) -> Option<Side<T>> {
    let mut lines: Vec<Option<T>> = base.iter().cloned().map(Some).collect();
    let mut gaps = vec![Vec::new(); base.len() + 1];
    let (mut i, mut j) = (0, 0);

    for (a, b) in diff::pairs(base, new)?
        .into_iter()
        .chain([(base.len(), new.len())])
    {
        // One for one as far as they go: then a change in the next line is no clash.
        for at in 0..(a - i).max(b - j) {
            let added = new[j..b].get(at).cloned();

            if i + at < a {
                lines[i + at] = added;
            } else {
                gaps[a].extend(added);
            }
        }

        (i, j) = (a + 1, b + 1);
    }

    Some(Side { lines, gaps })
}

/// One of a list that is merged.
trait Piece {
    /// Says nothing by itself, and may be there any number of times.
    fn is_blank(&self) -> bool {
        false
    }
}

impl Piece for &str {
    fn is_blank(&self) -> bool {
        self.trim().is_empty()
    }
}

impl Piece for Check {}
impl Piece for Value {}
impl Piece for &Value {}

/// The comments of both, or the answers to one: they are told apart by when and what about they
/// were written. One that was deleted stays if the other changed it.
fn comments(base: &[Comment], a: &[Comment], b: &[Comment]) -> Vec<Comment> {
    // Two can have the same second: then their order tells.
    let key = |list: &[Comment], at: usize| {
        let one = &list[at];
        let same = |other: &&Comment| (other.at, &other.about) == (one.at, &one.about);

        (
            one.at,
            one.about.clone(),
            list[..at].iter().filter(same).count(),
        )
    };
    let find = |list: &[Comment], wanted: &(u64, String, usize)| {
        (0..list.len())
            .find(|at| key(list, *at) == *wanted)
            .map(|at| list[at].clone())
    };
    let mut keys: Vec<(u64, String, usize)> = (0..a.len()).map(|at| key(a, at)).collect();

    for at in 0..b.len() {
        let key = key(b, at);

        if !keys.contains(&key) {
            keys.push(key);
        }
    }

    // As they were written, whichever side they are from.
    keys.sort();
    keys.iter()
        .flat_map(|key| {
            let old = find(base, key);

            match (find(a, key), find(b, key)) {
                (Some(x), Some(y)) => comment(old.as_ref(), &x, &y),
                (Some(one), None) | (None, Some(one)) if old.as_ref() != Some(&one) => vec![one],
                _ => Vec::new(),
            }
        })
        .collect()
}

/// One comment as both have it; both, when each was written anew.
fn comment(old: Option<&Comment>, x: &Comment, y: &Comment) -> Vec<Comment> {
    let words = old.map(|old| &old.text);
    let text = if x.text == y.text || words == Some(&y.text) {
        &x.text
    } else if words == Some(&x.text) {
        &y.text
    } else {
        return vec![x.clone(), y.clone()];
    };
    let blank = Comment::default();
    let old = old.unwrap_or(&blank);

    vec![Comment {
        text: text.clone(),
        done: if x.done == old.done { y.done } else { x.done },
        likes: sets(&old.likes, &x.likes, &y.likes),
        replies: comments(&old.replies, &x.replies, &y.replies),
        ..x.clone()
    }]
}

/// Both changes of a list as one. `settle` is asked when both changed the same line. `None` when
/// too much changed to compare it.
fn three<T: Clone + PartialEq + Piece>(
    base: &[T],
    a: &[T],
    b: &[T],
    mut settle: impl FnMut(&T, &T, &T) -> Vec<T>,
) -> Option<Vec<T>> {
    let (x, y) = (side(base, a)?, side(base, b)?);
    let mut out = Vec::with_capacity(a.len().max(b.len()));

    for at in 0..=base.len() {
        let (p, q) = (&x.gaps[at], &y.gaps[at]);

        if !is_within(p, q) {
            out.extend(p.iter().cloned());
        }

        if is_within(p, q) || !is_within(q, p) {
            out.extend(q.iter().cloned());
        }

        let Some(old) = base.get(at) else {
            break;
        };

        match (&x.lines[at], &y.lines[at]) {
            (p, q) if p == q => out.extend(p.clone()),
            (Some(p), Some(q)) if p != old && q != old => out.extend(settle(old, p, q)),
            // One took it out: it stays if the other changed it.
            (p, q) => out.extend(
                [p, q]
                    .into_iter()
                    .flatten()
                    .find(|line| *line != old)
                    .cloned(),
            ),
        }
    }

    // What both have already, from an earlier merge, can stand at two places by now: once is enough.
    for one in x.added(base).filter(|one| !one.is_blank()) {
        if y.added(base).any(|other| other == one) {
            let times = |list: &[T]| list.iter().filter(|other| *other == one).count();
            let mut left = times(a).max(times(b));

            out.retain(|other| {
                other != one || {
                    let stays = left > 0;

                    left = left.saturating_sub(1);
                    stays
                }
            });
        }
    }

    Some(out)
}

/// Whether all of `part` are in `whole`, in this order.
fn is_within<T: PartialEq>(part: &[T], whole: &[T]) -> bool {
    let mut rest = whole.iter();

    part.iter().all(|one| rest.any(|other| other == one))
}

/// Both changes of a list whose order does not matter much.
pub(super) fn sets(base: &[String], a: &[String], b: &[String]) -> Vec<String> {
    let mut out: Vec<String> = a
        .iter()
        .filter(|name| b.contains(name) || !base.contains(name))
        .cloned()
        .collect();

    for name in b {
        if !base.contains(name) && !out.contains(name) {
            out.push(name.clone());
        }
    }

    out
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;
    use crate::notes::database::{Field, Row};

    fn note(text: &str, updated: u64) -> Note {
        Note {
            id: "1".to_owned(),
            title: "Trip".to_owned(),
            text: text.to_owned(),
            updated,
            ..Note::default()
        }
    }

    /// The same from both sides.
    fn both(base: Option<&Note>, a: &Note, b: &Note) -> Merged {
        let merged = merge(base, a, b);
        let again = merge(base, b, a);

        assert_eq!(merged.note, again.note);
        assert_eq!(merged.other, again.other);
        merged
    }

    #[test]
    fn changes_in_different_lines_come_together() {
        let base = note("one\ntwo\nthree", 1);
        let a = note("one\nTWO\nthree\nfour", 2);
        let b = note("zero\none\ntwo\nTHREE", 3);
        let merged = both(Some(&base), &a, &b);

        assert_eq!(merged.note.text, "zero\none\nTWO\nTHREE\nfour");
        assert!(merged.other.is_none());

        // Both wrote something at the end.
        let merged = both(Some(&base), &note("one\ntwo\nthree\na", 2), &b);

        assert!(merged.note.text.ends_with("\na"));

        let merged = both(Some(&note("", 1)), &note("a", 2), &note("b", 3));

        assert_eq!(merged.note.text, "b\na");
        assert!(merged.other.is_none());
    }

    #[test]
    fn what_both_have_already_is_there_once() {
        let base = note("one\ntwo", 1);
        let (a, b) = (note("new\none\ntwo\n\nx", 2), note("one\nnew\ntwo\n\ny", 3));
        let merged = both(Some(&base), &a, &b);

        assert_eq!(merged.note.text, "new\none\ntwo\n\ny\n\nx");
    }

    #[test]
    fn a_line_changed_twice_keeps_both_versions() {
        let base = note("one\ntwo", 1);
        let (a, b) = (note("one\nTWO", 2), note("ONE\n2", 3));
        let merged = both(Some(&base), &a, &b);

        assert_eq!(merged.note.text, "ONE\n2");
        assert_eq!(merged.other, Some(a));

        // Taken out here, changed there.
        let merged = both(Some(&base), &note("one", 5), &b);

        assert_eq!(merged.note.text, "ONE\n2");
        assert!(merged.other.is_none());
    }

    #[test]
    fn without_a_common_version_nothing_is_lost() {
        let (a, b) = (note("one", 1), note("two", 2));
        let merged = both(None, &a, &b);

        assert_eq!(merged.note.text, "two");
        assert_eq!(merged.other, Some(a.clone()));
        assert!(both(None, &a, &note("one\ntwo", 2)).other.is_none());
    }

    #[test]
    fn a_shopping_list_is_ticked_on_two_phones() {
        let check = |text: &str, done| Check {
            text: text.to_owned(),
            done,
        };
        let list = |checks: Vec<Check>, updated| Note {
            checks,
            ..note("", updated)
        };
        let base = list(vec![check("milk", false), check("rice", false)], 1);
        let a = list(vec![check("milk", true), check("rice", false)], 2);
        let b = list(
            vec![
                check("milk", false),
                check("rice", true),
                check("tea", false),
            ],
            3,
        );
        let merged = both(Some(&base), &a, &b);

        assert_eq!(
            merged.note.checks,
            [
                check("milk", true),
                check("rice", true),
                check("tea", false)
            ]
        );
        assert!(merged.other.is_none());
    }

    #[test]
    fn everything_else_follows_the_side_that_changed_it() {
        let base = Note {
            labels: vec!["home".to_owned(), "old".to_owned()],
            ..note("one", 1)
        };
        let a = Note {
            folder: "Work".to_owned(),
            labels: vec!["home".to_owned()],
            remind_at: Some(5),
            ..base.clone()
        };
        let b = Note {
            pinned: true,
            labels: vec!["home".to_owned(), "old".to_owned(), "new".to_owned()],
            text: "two".to_owned(),
            updated: 9,
            ..base.clone()
        };
        let merged = both(Some(&base), &a, &b).note;

        assert!(merged.pinned && merged.folder == "Work" && merged.text == "two");
        assert_eq!(merged.labels, ["home", "new"]);
        assert_eq!((merged.remind_at, merged.updated), (Some(5), 9));
    }

    #[test]
    fn a_note_written_in_comes_out_of_the_trash() {
        let base = note("one", 1);
        let gone = Note {
            place: Place::Trash,
            trashed_at: Some(4),
            ..base.clone()
        };
        let merged = both(Some(&base), &gone, &note("two", 3)).note;

        assert_eq!((merged.place, merged.trashed_at), (Place::Notes, None));
        assert_eq!(merged.text, "two");

        let pinned = Note {
            pinned: true,
            ..base.clone()
        };

        assert_eq!(
            both(Some(&base), &gone, &pinned).note.place,
            Place::Trash,
            "nothing was written in it"
        );
    }

    fn data(rows: &[(u32, &str)], updated: u64) -> Note {
        let data = Database {
            fields: vec![Field {
                id: 1,
                name: "Name".to_owned(),
                ..Field::default()
            }],
            rows: rows
                .iter()
                .map(|(id, name)| Row {
                    id: *id,
                    cells: [(1, (*name).to_owned())].into(),
                })
                .collect(),
            ..Database::default()
        };

        Note {
            kind: NoteKind::Database,
            ..note(&data.to_text(), updated)
        }
    }

    #[test]
    fn rows_of_a_database_come_together() {
        let base = data(&[(1, "a"), (2, "b"), (3, "c")], 1);
        let a = data(&[(1, "A"), (2, "b"), (4, "mine")], 2);
        let b = data(&[(1, "a"), (2, "B"), (3, "c"), (4, "theirs")], 3);
        let merged = both(Some(&base), &a, &b);
        let rows = Database::parse(&merged.note.text).unwrap().rows;
        let names: Vec<(u32, &str)> = rows
            .iter()
            .map(|row| (row.id, row.cells[&1].as_str()))
            .collect();

        assert_eq!(names, [(1, "A"), (2, "B"), (4, "theirs"), (5, "mine")]);
        assert!(merged.other.is_none());

        // One cell changed twice.
        let merged = both(Some(&base), &a, &data(&[(1, "x"), (2, "b"), (3, "c")], 3));

        assert!(merged.other.is_some());
    }

    #[test]
    fn a_board_is_drawn_on_from_two_sides() {
        let board = |things: &[(&str, f64, &str)], updated| {
            let elements: Vec<Value> = things
                .iter()
                .map(|(id, x, color)| {
                    json!({"id": id, "type": "rectangle", "x": x, "strokeColor": color})
                })
                .collect();
            let text = json!({ "elements": elements }).to_string();

            Note {
                kind: NoteKind::Board,
                ..note(&Board::parse(&text).unwrap().to_text(), updated)
            }
        };
        let base = board(&[("p", 0., "#000000"), ("q", 0., "#000000")], 1);
        let a = board(&[("p", 9., "#000000"), ("r", 0., "#000000")], 2);
        let b = board(
            &[
                ("p", 0., "#ff0000"),
                ("q", 0., "#000000"),
                ("s", 0., "#000000"),
            ],
            3,
        );
        let merged = both(Some(&base), &a, &b);
        let elements = Board::parse(&merged.note.text).unwrap().elements;
        let mut ids: Vec<&str> = elements.iter().map(|one| one.id.as_str()).collect();

        ids.sort_unstable();
        assert_eq!(ids, ["p", "r", "s"]);
        assert_eq!(
            (elements[0].x, elements[0].stroke_color.as_str()),
            (9., "#ff0000")
        );
        assert!(merged.other.is_none());
    }

    #[test]
    fn answers_and_reactions_from_both_sides_are_kept() {
        let say = |text: &str, at: u64| Comment {
            text: text.to_owned(),
            at,
            ..Comment::default()
        };
        let mut base = note("one", 1);

        base.comments = vec![say("Why?", 10), say("Gone", 11), say("Kept", 12)];

        let (mut a, mut b) = (base.clone(), base.clone());

        a.updated = 2;
        a.comments[0].replies.push(say("Because", 20));
        a.comments[0].likes.push("\u{1f44d}".to_owned());
        a.comments.remove(1);
        b.updated = 3;
        b.comments[0].replies.push(say("Ask Sita", 21));
        b.comments[0].done = true;
        b.comments[2].text = "Kept, and changed".to_owned();
        b.comments.push(say("New", 30));

        let merged = both(Some(&base), &a, &b).note.comments;
        let texts: Vec<&str> = merged.iter().map(|one| one.text.as_str()).collect();

        assert_eq!(texts, ["Why?", "Kept, and changed", "New"]);
        assert!(merged[0].done);
        assert_eq!(merged[0].likes, ["\u{1f44d}"]);
        assert_eq!(merged[0].replies.len(), 2);

        // The same without knowing what they come from: nothing is lost.
        assert_eq!(both(None, &a, &b).note.comments[0].replies.len(), 2);
    }
}

// endregion: --- Tests
