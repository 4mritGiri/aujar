//! `aujar notes`: add, list and import notes without the UI. An open window shows the change
//! within a second.

use crate::cli::NotesAction;
use anyhow::{Context, Result};
use aujar_vault::notes::{Note, Notes, Place, takeout};
use std::time::{SystemTime, UNIX_EPOCH};

pub fn run(action: NotesAction) -> Result<()> {
    let path = aujar_vault::notes_path();
    let mut notes =
        Notes::open(&path).with_context(|| format!("could not read {}", path.display()))?;
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_secs());

    match action {
        NotesAction::Add { text } => {
            let note = Note::from_text(&text.join(" "));

            anyhow::ensure!(!note.is_empty(), "the note is empty");
            notes.add(note, now).context("could not save the note")?;
            println!("Saved.");
        }
        NotesAction::List { words } => {
            let found = notes.search(Place::Notes, &words.join(" "));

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
        NotesAction::Import { folder } => {
            let takeout = takeout::read(&folder, now)
                .with_context(|| format!("could not read {}", folder.display()))?;
            let (added, skipped) = notes
                .import(takeout.notes)
                .context("could not save the notes")?;

            println!("Imported {added} notes; {skipped} were here already.");

            if takeout.with_attachments > 0 {
                println!(
                    "{} had pictures, drawings or recordings, which stay in the folder.",
                    takeout.with_attachments
                );
            }
        }
    }

    Ok(())
}
