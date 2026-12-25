//! What a browser may ask of the vault, and the answers. A browser is let in once, by a person who
//! compares a code; then it is told which entries belong to the page it is on, and gets one
//! password at a time, for the entry that was chosen. The page is said by the browser's extension,
//! never by the page.

use crate::{
    Address, Secret, Vault, disk,
    site::Site,
    totp::{self, Totp},
    vault::{Item, Kind},
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path};

/// The name both sides know Aujar by.
pub const HOST: &str = "dev.aujar.vault";
/// The extension, as Firefox and as Chromium browsers call it.
pub const FIREFOX_ID: &str = "vault@aujar.dev";
/// A question is never this long. Only a picture ([`Ask::Scan`]) comes near.
pub const LONGEST: usize = 3 * 1024 * 1024;
/// Any other question.
const LONGEST_WORDS: usize = 64 * 1024;
const TOKEN: std::ops::RangeInclusive<usize> = 32..=128;
/// So many entries are offered at most.
const OFFERED: usize = 20;
const LONG: usize = 1024;

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "ask", rename_all = "lowercase")]
pub enum Ask {
    /// Let me in: `name` is what the browser is called.
    Hello {
        name: String,
    },
    /// The entries for this page.
    Find {
        page: String,
    },
    /// The secrets of one of them.
    Fill {
        page: String,
        id: String,
    },
    /// A new random password.
    New,
    /// Is this sign-in in the vault?
    Known {
        page: String,
        username: String,
        password: Secret,
    },
    /// Keep it: in the entry `id`, or a new one.
    Save {
        page: String,
        username: String,
        password: Secret,
        id: Option<String>,
    },
    /// The QR code in a picture of the page, which the person asked for. `pixels` are its shades
    /// of gray, a byte for each, in Base64.
    Scan {
        width: u32,
        height: u32,
        pixels: String,
    },
    /// Keep the key of one-time codes that was scanned: in the entry `id`, or a new one.
    KeepCode {
        page: String,
        id: Option<String>,
        key: Secret,
    },
    /// The payment cards, without their numbers.
    Cards {
        page: String,
    },
    /// The whole of one.
    Card {
        page: String,
        id: String,
    },
    /// The addresses.
    Addresses {
        page: String,
    },
    Address {
        page: String,
        id: String,
    },
    /// Show the vault, to unlock it.
    Open,
    /// Unlock it with the master password or the PIN, typed in the extension's own window.
    Unlock {
        password: Secret,
    },
}

#[derive(Debug, Clone, Deserialize)]
pub struct Message {
    /// What the browser is known by. Random, made by the extension.
    pub token: Secret,
    #[serde(flatten)]
    pub ask: Ask,
}

/// An entry as a browser sees it before one is chosen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Login {
    pub id: String,
    pub title: String,
    pub username: String,
    /// It has one-time codes.
    pub codes: bool,
}

/// A card or an address before one is chosen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Choice {
    pub id: String,
    pub title: String,
    pub about: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    New,
    Same,
    Changed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "answer", rename_all = "lowercase")]
pub enum Answer {
    /// This browser was not let in.
    Stranger,
    /// Aujar asks the person, who compares this code.
    Waiting {
        code: String,
    },
    Ready,
    Locked {
        /// A PIN will do.
        pin: bool,
    },
    /// There is no vault.
    None,
    Logins {
        logins: Vec<Login>,
    },
    Filled {
        username: String,
        password: Secret,
        /// The one-time code now.
        code: Option<Secret>,
    },
    Password {
        password: Secret,
    },
    Known {
        state: State,
        id: Option<String>,
        title: String,
    },
    Saved,
    /// What a set-up code says.
    Scanned {
        key: Secret,
        issuer: String,
        account: String,
    },
    /// It was kept, and this is the one-time code now.
    Code {
        code: Secret,
        title: String,
    },
    Choices {
        choices: Vec<Choice>,
    },
    Card {
        holder: String,
        number: Secret,
        month: Option<u8>,
        year: Option<u16>,
        code: Secret,
    },
    Address {
        #[serde(flatten)]
        address: Box<Address>,
    },
    Error {
        message: String,
    },
}

impl Answer {
    pub fn error(message: impl Into<String>) -> Self {
        Self::Error {
            message: message.into(),
        }
    }
}

/// What a line from the browser says.
pub fn read(line: &str) -> Result<Message, Answer> {
    if line.len() > LONGEST {
        return Err(Answer::error("The question is too long"));
    }

    // The parser's own words could repeat a password.
    let message: Message = serde_json::from_str(line)
        .map_err(|_| Answer::error("Aujar does not know this question: update both"))?;

    if line.len() > LONGEST_WORDS && !matches!(message.ask, Ask::Scan { .. }) {
        return Err(Answer::error("The question is too long"));
    }

    let token = message.token.reveal();

    if TOKEN.contains(&token.len()) && token.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        Ok(message)
    } else {
        Err(Answer::Stranger)
    }
}

fn site_of(item: &Item) -> Option<Site> {
    Site::of(&item.web_address()?)
}

/// The entries for `page`, those for exactly this host first.
fn fitting<'a>(vault: &'a Vault, page: &Site) -> Vec<&'a Item> {
    let mut found: Vec<(bool, &Item)> = vault
        .items()
        .filter(|item| item.kind == Kind::Login)
        .filter_map(|item| {
            let site = site_of(item)?;

            site.covers(page)
                .then(|| (site.name() == page.name(), item))
        })
        .collect();

    found.sort_by_key(|(same, item)| (!same, !item.favorite, item.title.to_lowercase()));
    found.into_iter().map(|(_, item)| item).collect()
}

/// Whether two usernames are of one person.
fn same_name(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

/// What was read in a QR code: the key of one-time codes, or why it is none.
pub fn scanned(text: &str) -> Answer {
    if Totp::parse(text).is_none() || !text.to_ascii_lowercase().starts_with("otpauth://") {
        return Answer::error(if text.starts_with("otpauth-migration:") {
            "This code moves many accounts at once. Show the code of one website"
        } else {
            "This QR code is not for one-time codes"
        });
    }

    let label = totp::label(text);

    Answer::Scanned {
        key: Secret::new(text),
        issuer: label.issuer,
        account: label.account,
    }
}

fn choices<'a>(items: impl Iterator<Item = &'a Item>, about: fn(&Item) -> String) -> Answer {
    Answer::Choices {
        choices: items
            .take(OFFERED)
            .map(|item| Choice {
                id: item.id.clone(),
                title: item.title.clone(),
                about: about(item),
            })
            .collect(),
    }
}

/// Cards and addresses belong to no website: any page gets the one that was chosen for it, but a
/// card only where nobody can listen.
fn wallet(vault: &Vault, page: &Site, ask: &Ask) -> Option<Answer> {
    let of = |kind| vault.items().filter(move |item| item.kind == kind);
    let missing = || Answer::error("This entry is not there any more");

    if matches!(ask, Ask::Cards { .. } | Ask::Card { .. }) && !page.is_private() {
        return Some(Answer::error(
            "This page is not secure (https): cards are not filled in",
        ));
    }

    Some(match ask {
        Ask::Cards { .. } => choices(of(Kind::Card), |item| {
            let card = item.card.clone().unwrap_or_default();

            [card.name(), card.until]
                .into_iter()
                .filter(|part| !part.is_empty())
                .collect::<Vec<_>>()
                .join(" \u{b7} ")
        }),
        Ask::Addresses { .. } => choices(of(Kind::Address), |item| {
            item.address
                .as_ref()
                .map(Address::about)
                .unwrap_or_default()
        }),
        Ask::Card { id, .. } => of(Kind::Card)
            .find(|item| item.id == *id)
            .and_then(|item| item.card.as_ref())
            .map_or_else(missing, |card| {
                let (month, year) = card.ends().unzip();

                Answer::Card {
                    holder: card.holder.clone(),
                    number: card.digits(),
                    month,
                    year,
                    code: card.code.clone(),
                }
            }),
        Ask::Address { id, .. } => of(Kind::Address)
            .find(|item| item.id == *id)
            .and_then(|item| item.address.clone())
            .map_or_else(missing, |address| Answer::Address {
                address: Box::new(address),
            }),
        _ => return None,
    })
}

/// Keep a scanned key in the entry `id`, or in a new one for `page`.
fn keep_code(vault: &mut Vault, page: &Site, id: Option<&str>, key: &Secret, now: u64) -> Answer {
    let Some((code, _)) = Totp::parse(key.reveal()).and_then(|totp| totp.code(now)) else {
        return Answer::error("This is no key for one-time codes");
    };

    if key.reveal().len() > LONG {
        return Answer::error("This key is too long");
    }

    let item = match id {
        Some(id) => match fitting(vault, page).into_iter().find(|item| item.id == id) {
            Some(old) => Item {
                totp: key.clone(),
                ..old.clone()
            },
            None => return Answer::error("This entry is not for this website"),
        },
        None => Item {
            title: page.name().to_owned(),
            username: totp::label(key.reveal()).account,
            url: page.address(),
            totp: key.clone(),
            ..Item::default()
        },
    };
    let title = item.title.clone();

    match vault.put(item, now) {
        Ok(_) => Answer::Code {
            code: Secret::new(code),
            title,
        },
        Err(error) => Answer::error(error.to_string()),
    }
}

/// Answer what needs the unlocked vault. Only [`Ask::Save`] and [`Ask::KeepCode`] change it.
pub fn answer(vault: &mut Vault, ask: &Ask, now: u64) -> Answer {
    let page = match ask {
        Ask::Find { page }
        | Ask::Fill { page, .. }
        | Ask::Known { page, .. }
        | Ask::Save { page, .. }
        | Ask::KeepCode { page, .. }
        | Ask::Cards { page }
        | Ask::Card { page, .. }
        | Ask::Addresses { page }
        | Ask::Address { page, .. } => match Site::of(page) {
            Some(page) => page,
            None => return Answer::error("This is no page of a website"),
        },
        Ask::Hello { .. } | Ask::New | Ask::Open | Ask::Unlock { .. } | Ask::Scan { .. } => {
            return Answer::Ready;
        }
    };

    if let Some(answer) = wallet(vault, &page, ask) {
        return answer;
    }

    match ask {
        Ask::Find { .. } => Answer::Logins {
            logins: fitting(vault, &page)
                .into_iter()
                .take(OFFERED)
                .map(|item| Login {
                    id: item.id.clone(),
                    title: item.title.clone(),
                    username: item.username.clone(),
                    codes: Totp::parse(item.totp.reveal()).is_some(),
                })
                .collect(),
        },
        // Looked up again: the browser may ask for any number.
        Ask::Fill { id, .. } => match fitting(vault, &page).iter().find(|item| item.id == *id) {
            Some(item) => Answer::Filled {
                username: item.username.clone(),
                password: item.password.clone(),
                code: Totp::parse(item.totp.reveal())
                    .and_then(|totp| totp.code(now))
                    .map(|(code, _)| Secret::new(code)),
            },
            None => Answer::error("This entry is not for this website"),
        },
        Ask::Known {
            username, password, ..
        } => known(&fitting(vault, &page), username, password),
        Ask::Save {
            username,
            password,
            id,
            ..
        } => {
            if password.is_empty() || password.reveal().len() > LONG || username.len() > LONG {
                return Answer::error("There is no password to save");
            }

            let old = match id {
                Some(id) => {
                    let old = fitting(vault, &page)
                        .into_iter()
                        .find(|item| item.id == *id)
                        .cloned();

                    if old.is_none() {
                        return Answer::error("This entry is not for this website");
                    }

                    old
                }
                None => None,
            };
            let item = match old {
                Some(old) => Item {
                    password: password.clone(),
                    ..old
                },
                None => Item {
                    title: page.name().to_owned(),
                    username: username.trim().to_owned(),
                    password: password.clone(),
                    url: page.address(),
                    ..Item::default()
                },
            };

            match vault.put(item, now) {
                Ok(_) => Answer::Saved,
                Err(error) => Answer::error(error.to_string()),
            }
        }
        Ask::KeepCode { id, key, .. } => keep_code(vault, &page, id.as_deref(), key, now),
        _ => Answer::Ready,
    }
}

fn known(items: &[&Item], username: &str, password: &Secret) -> Answer {
    let named: Vec<&&Item> = items
        .iter()
        .filter(|item| username.trim().is_empty() || same_name(&item.username, username))
        .collect();
    let is = |state, item: &Item| Answer::Known {
        state,
        id: Some(item.id.clone()),
        title: item.title.clone(),
    };

    if let Some(item) = named.iter().find(|item| item.password == *password) {
        return is(State::Same, item);
    }

    match named.as_slice() {
        [item] => is(State::Changed, item),
        // Which of several, no one can say.
        _ => Answer::Known {
            state: State::New,
            id: None,
            title: String::new(),
        },
    }
}

/// A browser that was let in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Browser {
    pub name: String,
    /// The hash of its token: with this file alone no one gets in.
    mark: String,
    pub since: u64,
}

#[derive(Debug, Default)]
pub struct Browsers {
    all: Vec<Browser>,
}

fn hash(what: &str, token: &Secret) -> impl AsRef<[u8]> {
    let mut hash = Sha256::new();

    hash.update(what.as_bytes());
    hash.update(token.reveal().as_bytes());
    hash.finalize()
}

fn mark_of(token: &Secret) -> String {
    hash("aujar browser mark ", token)
        .as_ref()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// The six digits that Aujar and the browser both show.
pub fn code_of(token: &Secret) -> String {
    let number = hash("aujar browser code ", token)
        .as_ref()
        .iter()
        .take(8)
        .fold(0_u64, |number, byte| number << 8 | u64::from(*byte));

    format!("{:03} {:03}", number / 1000 % 1000, number % 1000)
}

/// What a browser says it is called, for a dialog: short, and on one line.
pub fn clean_name(name: &str) -> String {
    let name: String = name
        .chars()
        .filter(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '.' | '(' | ')'))
        .take(30)
        .collect();
    let name = name.trim();

    if name.is_empty() {
        "A browser".to_owned()
    } else {
        name.to_owned()
    }
}

impl Browsers {
    /// Those in `path`; none when there is no such file.
    pub fn open(path: &Path) -> io::Result<Self> {
        match fs::read(path) {
            Ok(bytes) => Ok(Self {
                all: serde_json::from_slice(&bytes)?,
            }),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(error),
        }
    }

    pub fn all(&self) -> &[Browser] {
        &self.all
    }

    pub fn knows(&self, token: &Secret) -> bool {
        let mark = mark_of(token);

        self.all.iter().any(|browser| browser.mark == mark)
    }

    pub fn let_in(&mut self, name: &str, token: &Secret, now: u64, path: &Path) -> io::Result<()> {
        if self.knows(token) {
            return Ok(());
        }

        self.all.push(Browser {
            name: clean_name(name),
            mark: mark_of(token),
            since: now,
        });
        self.save(path)
    }

    pub fn remove(&mut self, browser: &Browser, path: &Path) -> io::Result<()> {
        self.all.retain(|other| other != browser);
        self.save(path)
    }

    fn save(&self, path: &Path) -> io::Result<()> {
        disk::replace_only(path, &serde_json::to_vec_pretty(&self.all)?)
    }
}

// region:    --- Tests

#[cfg(test)]
#[path = "browser_tests.rs"]
mod tests;

// endregion: --- Tests
