//! `aujar notes`: read and change notes without the UI, by hand, in a script or from an AI
//! agent. An open window shows the change within a second. The vault is out of reach here.

use crate::cli::{KindName, NotesAction, OnOff, SyncAction};
use anyhow::{Context, Result, anyhow, bail, ensure};
use aujar_vault::notes::{
    Note, NoteKind, Notes, Place, clean_folder,
    database::Database,
    diff, library,
    sync::{self, Gone, SyncError, VaultHere, VaultWaits},
    takeout,
};
use serde_json::{Value, json};
use std::{
    io::{BufRead, IsTerminal, Read, Write},
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

pub fn run(action: NotesAction) -> Result<()> {
    let path = aujar_vault::notes_path();
    let mut notes =
        Notes::open(&path).with_context(|| format!("could not read {}", path.display()))?;
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_secs());

    match action {
        // The app does these: they are for the window and GNOME.
        NotesAction::New | NotesAction::ShortcutInstall { .. } => {}
        NotesAction::Add {
            text,
            title,
            folder,
            tags,
            kind,
        } => {
            let note = new_note(&words_or_input(text)?, title, folder, tags, kind)?;

            ensure!(!note.is_empty(), "the note is empty");

            let id = notes.add(note, now).context("could not save the note")?;

            println!("Saved {id}.");
        }
        NotesAction::List {
            words,
            folder,
            json,
        } => {
            let mut found = notes.search(Place::Notes, &words.join(" "));

            if let Some(folder) = folder {
                let folder = clean_folder(&folder);

                found.retain(|note| folder.is_empty() || note.is_in(&folder));
            }

            if json {
                let found: Vec<Value> = found.into_iter().map(about).collect();

                return print_json(&Value::Array(found));
            }

            if found.is_empty() {
                println!("No notes.");
            }

            for (index, note) in found.into_iter().enumerate() {
                if index > 0 {
                    println!();
                }

                println!("{}", note.plain_text());
            }
        }
        NotesAction::Show { note, json } => {
            let note = find(&notes, &note)?;

            if json {
                return print_json(&whole(note));
            }

            print!("{}", library::markdown(note));
        }
        NotesAction::Edit {
            note,
            find: old,
            replace,
            all,
            rev,
        } => {
            let note = find(&notes, &note)?;

            if let Some(rev) = rev {
                check_revision(note, &rev)?;
            }

            let text = replaced(&note.text, &old, &replace, all)?;
            let id = note.id.clone();

            save_text(&mut notes, &id, text, now)?;
        }
        NotesAction::Write { note, rev } => {
            let note = find(&notes, &note)?;

            check_revision(note, &rev)?;

            let id = note.id.clone();
            let text = input()?;

            save_text(&mut notes, &id, text.trim_end().to_owned(), now)?;
        }
        NotesAction::Append { note, text } => {
            let note = find(&notes, &note)?;
            let added = words_or_input(text)?;

            ensure!(!added.trim().is_empty(), "there is nothing to add");
            ensure!(
                note.kind.is_text(),
                "text cannot be added to a database or a board; see show --json and write"
            );

            let text = if note.text.trim().is_empty() {
                added.trim_end().to_owned()
            } else {
                format!("{}\n{}", note.text.trim_end(), added.trim_end())
            };
            let id = note.id.clone();

            save_text(&mut notes, &id, text, now)?;
        }
        NotesAction::Rename { note, title } => {
            let note = find(&notes, &note)?;
            let (id, old) = (note.id.clone(), note.heading().to_owned());
            let title = title.trim().to_owned();

            ensure!(!title.is_empty(), "the title is empty");
            notes.rewrite(&id, now, true, |note| note.title.clone_from(&title))?;

            let linked = notes.relink(&old, &title)?;

            println!("Renamed. {linked} notes with links to it changed.");
        }
        NotesAction::Move { note, folder } => {
            let id = find(&notes, &note)?.id.clone();
            let folder = clean_folder(&folder);

            notes.file_under(&id, &folder)?;
            println!("Moved.");
        }
        NotesAction::Folders => {
            for folder in notes.folders() {
                println!("{folder}");
            }
        }
        NotesAction::Backlinks { note } => {
            let title = find(&notes, &note)?.heading().to_owned();

            for note in notes.all().iter().filter(|note| {
                note.place != Place::Trash && note.heading() != title && note.links_to(&title)
            }) {
                println!("{}  {}", note.id, note.heading());
            }
        }
        NotesAction::Trash { note } => {
            let id = find(&notes, &note)?.id.clone();

            notes.move_to(&id, Place::Trash, now)?;
            println!("In the Trash. It can be restored in the window for 7 days.");
        }
        NotesAction::History { note, version } => {
            history(&notes, find(&notes, &note)?, version, now)?
        }
        NotesAction::Restore { note, version } => {
            let id = find(&notes, &note)?.id.clone();
            let versions = notes.versions(&id)?;
            let version = pick(&versions, version)?.clone();

            notes.rewrite(&id, now, true, |note| version.restore_to(note))?;
            println!("Restored. The text from before is version 1 now.");
        }
        NotesAction::Import { folder } => import(&mut notes, &folder, now)?,
        NotesAction::Export { folder } => {
            let (root, count) = library::write(notes.all(), notes.path(), &folder)
                .with_context(|| format!("could not write into {}", folder.display()))?;

            println!("Wrote {count} notes to {}.", root.display());
        }
        NotesAction::Sync { action } => run_sync(action, &path, now)?,
    }

    Ok(())
}

fn new_note(
    text: &str,
    title: Option<String>,
    folder: Option<String>,
    tags: Vec<String>,
    kind: KindName,
) -> Result<Note> {
    let kind = match kind {
        KindName::Markdown => NoteKind::Markdown,
        KindName::Document => NoteKind::Document,
        KindName::Database => NoteKind::Database,
        KindName::Board => NoteKind::Board,
    };
    // One line is a quick note with `#tags`; more is Markdown, where `#` means other things.
    let mut note = if kind == NoteKind::Database && !text.trim_start().starts_with('{') {
        Note {
            text: Database::from_csv(text)
                .context("give the rows as CSV, with a line of names first")?
                .to_text(),
            ..Note::default()
        }
    } else if kind != NoteKind::Markdown || text.trim().contains('\n') {
        Note {
            text: text.trim_end().to_owned(),
            ..Note::default()
        }
    } else {
        Note::from_text(text)
    };

    kind.check(&note.text).map_err(|error| anyhow!(error))?;
    note.kind = kind;
    note.title = title.unwrap_or_default().trim().to_owned();
    note.folder = clean_folder(&folder.unwrap_or_default());

    for tag in tags {
        let tag = tag.trim().trim_start_matches('#').to_owned();

        if !tag.is_empty() && !note.labels.contains(&tag) {
            note.labels.push(tag);
        }
    }

    Ok(note)
}

fn input() -> Result<String> {
    ensure!(
        !std::io::stdin().is_terminal(),
        "give the text, or send it through standard input"
    );

    let mut text = String::new();

    std::io::stdin()
        .read_to_string(&mut text)
        .context("could not read standard input")?;
    Ok(text)
}

fn words_or_input(words: Vec<String>) -> Result<String> {
    if words.is_empty() {
        input()
    } else {
        Ok(words.join(" "))
    }
}

/// The note with this id, title, or start of an id, outside the trash.
fn find<'a>(notes: &'a Notes, wanted: &str) -> Result<&'a Note> {
    let wanted = wanted.trim();
    let all = || notes.all().iter().filter(|note| note.place != Place::Trash);

    if let Some(note) = all().find(|note| note.id == wanted) {
        return Ok(note);
    }

    let mut found: Vec<&Note> = all()
        .filter(|note| note.heading().to_lowercase() == wanted.to_lowercase())
        .collect();

    if found.is_empty() && wanted.len() >= 4 {
        found = all().filter(|note| note.id.starts_with(wanted)).collect();
    }

    match found.as_slice() {
        [note] => Ok(note),
        [] => bail!("no note is called \u{201c}{wanted}\u{201d}; see: aujar notes list --json"),
        many => {
            let ids: Vec<&str> = many.iter().map(|note| note.id.as_str()).collect();

            bail!(
                "several notes are called \u{201c}{wanted}\u{201d}; use an id: {}",
                ids.join(", ")
            )
        }
    }
}

fn check_revision(note: &Note, rev: &str) -> Result<()> {
    ensure!(
        note.revision() == rev,
        "the note has changed since you read it (it is at {} now); read it again first",
        note.revision()
    );
    Ok(())
}

fn replaced(text: &str, old: &str, new: &str, all: bool) -> Result<String> {
    ensure!(!old.is_empty(), "--find is empty");

    match text.matches(old).count() {
        0 => bail!("the note does not have this text; nothing changed"),
        1 => {}
        _ if all => {}
        count => bail!("the note has this text {count} times; give more of it, or use --all"),
    }

    Ok(text.replace(old, new))
}

fn save_text(notes: &mut Notes, id: &str, text: String, now: u64) -> Result<()> {
    if let Some(note) = notes.get(id) {
        note.kind
            .check(&text)
            .map_err(|error| anyhow!("not saved: {error}"))?;
    }

    notes
        .rewrite(id, now, true, |note| note.text = text)
        .context("could not save the note")?;

    if let Some(note) = notes.get(id) {
        println!("Saved, revision {}.", note.revision());
    }

    Ok(())
}

fn about(note: &Note) -> Value {
    json!({
        "id": note.id,
        "kind": note.kind,
        "title": note.heading(),
        "folder": note.folder,
        "tags": note.labels,
        "pinned": note.pinned,
        "updated": note.updated,
        "rev": note.revision(),
    })
}

fn whole(note: &Note) -> Value {
    let mut value = about(note);

    value["text"] = json!(note.text);
    value["checklist"] = json!(note.checks);
    value["links"] = json!(note.links());
    value["created"] = json!(note.created);
    value
}

fn print_json(value: &Value) -> Result<()> {
    println!("{}", serde_json::to_string_pretty(value)?);
    Ok(())
}

type Versions = [aujar_vault::notes::history::Version];

fn pick(versions: &Versions, number: usize) -> Result<&aujar_vault::notes::history::Version> {
    number
        .checked_sub(1)
        .and_then(|index| versions.get(index))
        .with_context(|| format!("there are {} versions", versions.len()))
}

/// `5 minutes ago`.
fn ago(then: u64, now: u64) -> String {
    let seconds = now.saturating_sub(then);
    let (count, unit) = match seconds {
        0..60 => return "just now".to_owned(),
        60..3600 => (seconds / 60, "minute"),
        3600..86_400 => (seconds / 3600, "hour"),
        _ => (seconds / 86_400, "day"),
    };

    format!("{count} {unit}{} ago", if count == 1 { "" } else { "s" })
}

fn history(notes: &Notes, note: &Note, version: Option<usize>, now: u64) -> Result<()> {
    let versions = notes.versions(&note.id)?;

    let Some(number) = version else {
        if versions.is_empty() {
            println!("No earlier versions.");
        }

        for (index, version) in versions.iter().enumerate() {
            let words = version.plain_text().split_whitespace().count();

            println!("{:>3}  {}  {words} words", index + 1, ago(version.at, now));
        }

        return Ok(());
    };
    let old = pick(&versions, number)?.plain_text();

    for line in diff::lines(&old, &note.plain_text()) {
        match line {
            diff::Line::Same(line) => println!("  {line}"),
            diff::Line::Added(line) => println!("+ {line}"),
            diff::Line::Removed(line) => println!("- {line}"),
        }
    }

    Ok(())
}

fn run_sync(action: Option<SyncAction>, notes: &Path, now: u64) -> Result<()> {
    let gone = match action {
        None => Gone::Ask,
        Some(SyncAction::Start { folder, name }) => {
            ensure!(
                sync::folder(notes).is_none(),
                "sync is on already; stop it first: aujar notes sync stop"
            );

            // The folder is remembered, and used from elsewhere.
            let folder = std::path::absolute(&folder)?;
            let new = !sync::is_in_use(&folder);
            let password = ask_password(if new {
                "New sync password: "
            } else {
                "Sync password of your other computers, or a connect code: "
            })?;

            if new && std::io::stdin().is_terminal() {
                ensure!(
                    ask_password("The same again: ")? == password,
                    "the two passwords are not the same"
                );
            }

            let name = name.unwrap_or_else(|| {
                aujar_mouse_borders::config::hostname_as_machine_name().to_string()
            });

            sync::start(notes, &folder, &password, &name)?;
            Gone::Ask
        }
        Some(SyncAction::Status) => {
            let Some(folder) = sync::folder(notes) else {
                println!("Sync is not set up. See: aujar notes sync start --help");
                return Ok(());
            };

            println!("Through {}", folder.join(sync::NAME).display());

            for device in sync::devices(notes)? {
                let here = if device.here { " (this computer)" } else { "" };

                println!(
                    "  {}{here}: last change {}",
                    device.name,
                    ago(device.at, now)
                );
            }

            println!(
                "The vault is {}synced from this computer.",
                if sync::has_vault(notes) { "" } else { "not " }
            );

            return Ok(());
        }
        Some(SyncAction::Stop) => {
            sync::stop(notes)?;
            println!("Not synced any more. Your notes stay.");
            return Ok(());
        }
        Some(SyncAction::Code) => {
            let code = sync::code(notes)?;
            let matrix = aujar_adb::QrMatrix::encode(code.reveal()).map_err(anyhow::Error::msg)?;

            println!("{}", matrix.to_terminal(2));
            println!("{}", code.reveal());
            println!("\nWhoever has this code and the sync folder can read your notes.");
            return Ok(());
        }
        Some(SyncAction::Vault { state }) => {
            sync::set_vault(notes, state == OnOff::On)?;
            Gone::Ask
        }
        Some(SyncAction::BringBack) => Gone::BringBack,
        Some(SyncAction::DeleteEverywhere { yes }) => {
            if !yes {
                ensure!(
                    std::io::stdin().is_terminal(),
                    "this deletes notes on every computer; add --yes to do it without a question"
                );
                eprint!(
                    "Delete for good, on every computer, the notes that are gone from this one? [y/N] "
                );
                std::io::stderr().flush()?;

                let mut answer = String::new();

                std::io::stdin().read_line(&mut answer)?;
                ensure!(
                    matches!(answer.trim(), "y" | "Y" | "yes"),
                    "nothing is deleted"
                );
            }

            Gone::Delete
        }
    };
    let vault = VaultHere {
        path: &aujar_vault::vault_path(),
        key: None,
    };
    let report = sync::run(notes, vault, now, gone).map_err(|error| match error {
        SyncError::ManyGone(_) => anyhow!(
            "{error}. Were they lost? Then run: aujar notes sync bring-back\nWere they deleted on \
             purpose? Then run: aujar notes sync delete-everywhere"
        ),
        error => error.into(),
    })?;

    println!(
        "Synced: {} notes came from other computers, {} go to them.",
        report.received, report.sent
    );

    for title in &report.twice {
        println!("Changed on two computers; the other version is \u{201c}{title}\u{201d}.");
    }

    match &report.vault_waits {
        None if report.vault_changed => println!("The vault here is up to date again."),
        None => {}
        Some(VaultWaits::Unlock) => println!(
            "The vault was changed on two computers. Unlock it in the Notes & Vault window to put \
             both together."
        ),
        Some(VaultWaits::Other) => println!(
            "Your other computers have another vault. Join the two in the Notes & Vault window, \
             under Settings \u{203a} Sync."
        ),
        Some(VaultWaits::Failed(error)) => println!("The vault is not synced: {error}"),
    }

    if report.waiting > 0 {
        println!(
            "{} notes or files have not arrived in the folder yet. Sync again later.",
            report.waiting
        );
    }

    Ok(())
}

/// A line from standard input. In a terminal it is not shown while it is typed, where `stty` can
/// do that.
fn ask_password(question: &str) -> Result<String> {
    let stdin = std::io::stdin();
    let asked = stdin.is_terminal();
    let show = |on: bool| {
        if asked && cfg!(unix) {
            let _ = std::process::Command::new("stty")
                .arg(if on { "echo" } else { "-echo" })
                .status();
        }
    };

    if asked {
        eprint!("{question}");
        std::io::stderr().flush()?;
    }

    show(false);

    let mut line = String::new();
    let read = stdin.lock().read_line(&mut line);

    show(true);

    if asked {
        eprintln!();
    }

    read.context("could not read the password")?;
    Ok(line.trim_end_matches(['\r', '\n']).to_owned())
}

fn import(notes: &mut Notes, folder: &Path, now: u64) -> Result<()> {
    let unreadable = || format!("could not read {}", folder.display());
    let keep = takeout::read(folder, now).with_context(unreadable)?;

    if !keep.is_empty() {
        let brought = keep.bring(notes).context("could not save the notes")?;

        println!(
            "Imported {} notes; {} were here already.",
            brought.added, brought.known
        );

        if brought.completed > 0 {
            println!(
                "{} that were here got their pictures and recordings.",
                brought.completed
            );
        }

        if brought.lost > 0 {
            println!(
                "{} pictures or recordings are not in the folder, or could not be copied.",
                brought.lost
            );
        }

        return Ok(());
    }

    let library = library::read(folder).with_context(unreadable)?;

    ensure!(!library.notes.is_empty(), "there are no notes in there");

    let lost = library.keep_files(notes.path());
    let (added, skipped) = notes
        .import(library.notes)
        .context("could not save the notes")?;

    println!("Imported {added} notes; {skipped} were here already.");

    if lost > 0 {
        println!("{lost} pictures could not be copied.");
    }

    if library.others > 0 {
        println!("Other files stay in the folder: {}.", library.others);
    }

    if library.unread > 0 {
        println!(
            "{} could not be read, or are too large for a note.",
            library.unread
        );
    }

    Ok(())
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_database_is_made_from_csv_and_never_broken() {
        let new = |text: &str, kind| new_note(text, None, None, Vec::new(), kind);
        let table = new("Item,Price\nBus,20\n", KindName::Database).unwrap();

        assert_eq!(table.kind, NoteKind::Database);
        assert!(table.plain_text().contains("| Bus | 20 |"));
        assert!(new("not a board", KindName::Board).is_err());
    }

    #[test]
    fn a_replacement_must_be_clear() {
        assert_eq!(replaced("a b a", "b", "c", false).unwrap(), "a c a");
        assert!(replaced("a b a", "a", "c", false).is_err());
        assert_eq!(replaced("a b a", "a", "c", true).unwrap(), "c b c");
        assert!(replaced("a", "x", "c", true).is_err());
        assert!(replaced("a", "", "c", true).is_err());
    }

    #[test]
    fn markdown_is_not_read_for_tags() {
        let quick = new_note(
            "buy milk #home",
            None,
            None,
            vec!["#shop".to_owned()],
            KindName::Markdown,
        )
        .unwrap();

        assert_eq!(quick.labels, ["home", "shop"]);

        let long = new_note(
            "## Plan\n#include\n",
            Some(" Plan ".to_owned()),
            Some("/Work/".to_owned()),
            Vec::new(),
            KindName::Document,
        )
        .unwrap();

        assert_eq!(
            (long.title.as_str(), long.folder.as_str()),
            ("Plan", "Work")
        );
        assert_eq!(long.text, "## Plan\n#include");
        assert!(long.labels.is_empty());
    }

    #[test]
    fn a_note_is_found_by_title_or_id() {
        let dir = std::env::temp_dir().join(format!("aujar-notes-cli-{}", std::process::id()));
        let mut notes = Notes::open(&dir.join("notes.json")).unwrap();
        let mut add = |title: &str| {
            let note = new_note(
                "x",
                Some(title.to_owned()),
                None,
                Vec::new(),
                KindName::Markdown,
            )
            .unwrap();

            notes.add(note, 1).unwrap()
        };
        let (trip, _, _) = (add("Trip"), add("Twice"), add("twice"));

        assert_eq!(find(&notes, "trip").unwrap().id, trip);
        assert_eq!(find(&notes, &trip[..8]).unwrap().id, trip);
        assert!(find(&notes, "Twice").is_err());
        assert!(find(&notes, "").is_err());

        let note = find(&notes, "trip").unwrap();

        assert!(check_revision(note, &note.revision()).is_ok());
        assert!(check_revision(note, "old").is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}

// endregion: --- Tests
