//! Notes and the vault in the launcher: `note buy milk` adds a note, `notes milk` finds one,
//! `pw mail` copies a password. These queries are answered here: what you type after them
//! never reaches the daemon or an online lookup, and is not remembered.

use super::{text::first_chars, vault_session};
use aujar_config::Plugins;
use aujar_ipc::SearchHit;
use aujar_vault::{
    Address, Card, Kind, Vault,
    notes::{Note, Notes, Place},
    totp::Totp,
};

const MAX_HITS: usize = 100;
/// With this few entries left, each also gets rows for its username, code and website.
const DETAILED: usize = 3;

/// What a query asks for, with the text after the word.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Query<'a> {
    /// `note <text>`: a new one first.
    Note(&'a str),
    /// `notes <text>`: those there are.
    Notes(&'a str),
    Vault(&'a str),
}

/// Read a query. `note 2083-08-27 Pay rent` stays the Nepali calendar's.
pub fn query<'a>(query: &'a str, plugins: &Plugins) -> Option<Query<'a>> {
    let query = query.trim_start();
    let (word, rest) = query.split_once(char::is_whitespace).unwrap_or((query, ""));
    let rest = rest.trim();

    match word.to_lowercase().as_str() {
        "note" if plugins.notes && !(plugins.nepali_date && starts_with_date(rest)) => {
            Some(Query::Note(rest))
        }
        "notes" if plugins.notes => Some(Query::Notes(rest)),
        "pw" | "vault" | "password" | "passwords" if plugins.vault => Some(Query::Vault(rest)),
        _ => None,
    }
}

fn starts_with_date(text: &str) -> bool {
    let word = text.split_whitespace().next().unwrap_or_default();
    let word = aujar_nepali_date::names::ascii_digits(word).to_lowercase();

    matches!(word.as_str(), "today" | "aaja" | "आज")
        || aujar_nepali_date::notes::parse_bs(&word).is_some()
}

fn hit(id: String, title: String, subtitle: &str, kind: &str, score: u32) -> SearchHit {
    SearchHit {
        id,
        title,
        subtitle: (!subtitle.is_empty()).then(|| subtitle.to_owned()),
        kind: kind.to_owned(),
        score,
        icon: None,
        detail: None,
        weather: None,
        quote: None,
    }
}

/// The results of `query`.
pub fn hits(query: Query<'_>, plugins: &Plugins) -> Vec<SearchHit> {
    match query {
        Query::Note(text) | Query::Notes(text) => {
            let notes = match Notes::open(&aujar_vault::notes_path()) {
                Ok(notes) => notes,
                Err(error) => {
                    return vec![hit(
                        "keep:error".to_owned(),
                        "Your notes could not be read".to_owned(),
                        &error.to_string(),
                        "notice",
                        0,
                    )];
                }
            };
            let mut hits = note_hits(&notes, text, matches!(query, Query::Note(_)));

            if matches!(query, Query::Notes(_)) && plugins.nepali_date {
                hits.extend(calendar_hits(text));
            }

            hits
        }
        Query::Vault(text) => {
            vault_session::read(|vault| vault_hits(vault, text)).unwrap_or_else(|| {
                let (id, title, about) = if vault_session::exists() {
                    (
                        "vault:unlock",
                        "Unlock Vault",
                        if vault_session::takes_pin() {
                            "Type your PIN or master password to use your passwords"
                        } else {
                            "Type your master password to use your passwords"
                        },
                    )
                } else {
                    (
                        "vault:open",
                        "Set Up Vault",
                        "Keep passwords and private notes, encrypted",
                    )
                };

                vec![hit(id.to_owned(), title.to_owned(), about, "secret", 0)]
            })
        }
    }
}

fn note_hits(notes: &Notes, text: &str, new_first: bool) -> Vec<SearchHit> {
    let mut hits = Vec::new();

    if !text.is_empty() {
        let mut new = hit(
            "keep:new".to_owned(),
            format!("New note: {}", first_chars(text, 80)),
            "Enter saves it",
            "note",
            if new_first { 2_000 } else { 1 },
        );

        new.detail = Some(text.to_owned());
        hits.push(new);
    }

    let found = notes.search(Place::Notes, text).into_iter();
    let archived = notes.search(Place::Archive, text).into_iter();

    for (index, note) in found.chain(archived).take(MAX_HITS).enumerate() {
        hits.push(note_hit(note, 1_000 - index as u32));
    }

    hits.push(hit(
        "keep:open".to_owned(),
        "Open Notes".to_owned(),
        "All your notes, checklists and reminders",
        "note",
        0,
    ));
    hits
}

fn note_hit(note: &Note, score: u32) -> SearchHit {
    let mut about = Vec::new();

    if note.pinned {
        about.push("Pinned".to_owned());
    }

    if note.place == Place::Archive {
        about.push("Archived".to_owned());
    }

    if !note.checks.is_empty() {
        let done = note.checks.iter().filter(|check| check.done).count();

        about.push(format!("{done} of {} done", note.checks.len()));
    }

    about.extend(note.labels.iter().map(|label| format!("#{label}")));

    // The line under the heading.
    let text = note.plain_text();
    let second = text
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty() && *line != note.heading());

    about.extend(second.map(|line| first_chars(line, 80)));

    let mut found = hit(
        format!("keep:note:{}", note.id),
        first_chars(note.heading(), 100),
        &about.join(" \u{b7} "),
        "note",
        score,
    );

    found.detail = Some(text);
    found
}

/// The Nepali calendar's events and notes, which `notes` has always listed.
fn calendar_hits(text: &str) -> Vec<SearchHit> {
    use aujar_nepali_date::notes;

    let (Ok(kept), Ok(today)) = (
        notes::Notes::load(&notes::notes_path()),
        aujar_nepali_date::today(),
    ) else {
        return Vec::new();
    };
    let found: Vec<_> = if text.is_empty() {
        kept.upcoming((today.bs_year, today.bs_month, today.bs_day), 12)
    } else {
        kept.search(text)
            .into_iter()
            .filter_map(|note| Some((note, note.date()?)))
            .take(12)
            .collect()
    };

    found
        .into_iter()
        .enumerate()
        .filter_map(|(index, (note, date))| {
            let day = aujar_nepali_date::day_info(date.0, date.1, date.2).ok()?;
            // Enter shows the day on the calendar.
            let mut found = hit(
                format!("nepnote:open:{}", note.id),
                note.title.clone(),
                &day.text_np,
                "calculation",
                900 - index as u32,
            );

            found.detail = Some(day.bs);
            Some(found)
        })
        .collect()
}

/// Titles, usernames and addresses only: a result never carries a secret.
fn vault_hits(vault: &Vault, text: &str) -> Vec<SearchHit> {
    let found = vault.search(text);
    let detailed = !text.is_empty() && found.len() <= DETAILED;
    let mut hits = Vec::new();

    for item in found.iter().take(MAX_HITS) {
        let id = &item.id;
        let mut row = |what: &str, title: String, about: &str| {
            let score = 1_000 - hits.len() as u32;

            hits.push(hit(
                format!("vault:{what}:{id}"),
                title,
                about,
                "secret",
                score,
            ));
        };

        match item.kind {
            Kind::Login => {}
            Kind::Note => {
                row(
                    "show",
                    item.title.clone(),
                    "Private note \u{b7} Enter opens it",
                );
                continue;
            }
            Kind::Card => {
                let name = item.card.as_ref().map(Card::name).unwrap_or_default();

                row(
                    "number",
                    item.title.clone(),
                    &format!("{name} \u{b7} Enter copies the number"),
                );
                continue;
            }
            Kind::Address => {
                let about = item.address.as_ref().map(Address::about);

                row("show", item.title.clone(), &about.unwrap_or_default());
                continue;
            }
        }

        let about: Vec<&str> = [item.username.as_str(), item.url.as_str()]
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect();
        let about = about.join(" \u{b7} ");

        if item.password.is_empty() {
            row("show", item.title.clone(), &about);
        } else {
            row("password", item.title.clone(), &about);
        }

        if detailed {
            if !item.password.is_empty() {
                row("reveal", format!("Show password of {}", item.title), "");
            }

            if !item.username.is_empty() {
                row(
                    "user",
                    format!("Copy username of {}", item.title),
                    &item.username,
                );
            }

            if Totp::parse(item.totp.reveal()).is_some() {
                row("code", format!("Copy one-time code of {}", item.title), "");
            }

            if let Some(address) = item.web_address() {
                row("web", format!("Open website of {}", item.title), &address);
            }

            if !item.password.is_empty() {
                row("show", format!("Open {} in the vault", item.title), "");
            }
        }
    }

    let mut last = |id: &str, title: &str, about: &str, score: u32| {
        hits.push(hit(id.to_owned(), title.to_owned(), about, "secret", score));
    };

    last(
        "vault:generate",
        "New Random Password",
        "Make, change and copy a strong one",
        3,
    );
    last("vault:open", "Open Vault", "Add, edit and import", 2);
    last("vault:lock", "Lock Vault", "It locks itself when unused", 1);
    hits
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;
    use aujar_vault::{Item, Secret};

    #[test]
    fn words_are_read_and_calendar_notes_left_alone() {
        let on = Plugins::default();

        assert_eq!(query("note buy milk", &on), Some(Query::Note("buy milk")));
        assert_eq!(query("Notes  milk ", &on), Some(Query::Notes("milk")));
        assert_eq!(query("pw", &on), Some(Query::Vault("")));
        assert_eq!(query("vault mail", &on), Some(Query::Vault("mail")));
        assert_eq!(query("notepad", &on), None);
        assert_eq!(query("note 2083-08-27 Pay rent", &on), None);
        assert_eq!(query("note today Pay rent", &on), None);

        let off = Plugins {
            nepali_date: false,
            vault: false,
            ..Plugins::default()
        };
        assert_eq!(query("note today x", &off), Some(Query::Note("today x")));
        assert_eq!(query("pw mail", &off), None);
    }

    #[test]
    fn results_never_carry_a_secret() {
        let dir = std::env::temp_dir().join(format!("aujar-keep-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (mut vault, _) = Vault::create(&dir.join("vault"), "correct horse").expect("vault");

        for (kind, title) in [(Kind::Login, "Mail"), (Kind::Note, "Mail PIN")] {
            vault
                .put(
                    Item {
                        kind,
                        title: title.to_owned(),
                        username: "sita".to_owned(),
                        password: Secret::new(if kind == Kind::Login { "tiger" } else { "" }),
                        totp: Secret::new(if kind == Kind::Login { "GEZDGNBV" } else { "" }),
                        notes: Secret::new("tiger too"),
                        url: "mail.com".to_owned(),
                        ..Item::default()
                    },
                    1,
                )
                .expect("saved");
        }

        let hits = vault_hits(&vault, "mail");
        let ids: Vec<&str> = hits
            .iter()
            .filter_map(|hit| hit.id.split(':').nth(1))
            .collect();

        assert_eq!(
            ids,
            [
                "password", "reveal", "user", "code", "web", "show", "show", "generate", "open",
                "lock"
            ]
        );
        assert!(!format!("{hits:?}").contains("tiger"));
        assert!(!format!("{hits:?}").contains("GEZDGNBV"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}

// endregion: --- Tests
