//! Aujar Link on this computer (`docs/adr/0003-aujar-link.md`): runs while the notes are synced
//! over it, off the UI thread. The windows only read what is said here.

use super::{notes_sync, phones, vault_session};
use aujar_link::{
    LinkError,
    book::Book,
    exchange::Device,
    members::Kind,
    net::{self, Door, Event, Handle, Service},
    pair::Invite,
};
use aujar_vault::{
    data_dir,
    notes::sync::{
        self, Gone,
        linked::{self, Kept},
    },
    notes_path,
};
use std::{
    path::PathBuf,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::{Duration, SystemTime},
};

/// How often the notes are looked at, and how long they rest before they go out.
const TICK: Duration = Duration::from_millis(500);
const REST: Duration = Duration::from_secs(1);

static SERVICE: Mutex<Option<Arc<Service<Kept>>>> = Mutex::new(None);
static VIEW: Mutex<Option<View>> = Mutex::new(None);
static WATCHED: Mutex<bool> = Mutex::new(false);
/// Held until everything of the last time is gone.
static LEAVING: Mutex<()> = Mutex::new(());
static NEWS: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// What a window shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct View {
    pub devices: Vec<Row>,
    /// This one may let others in and remove them.
    pub may_change: bool,
    /// Devices that have not heard of the last change of the list.
    pub not_told: Vec<String>,
    /// Two devices removed each other: who would stay with the list here, and with the other.
    pub conflict: Option<[String; 2]>,
    /// Who removed this computer; may be empty.
    pub removed: Option<String>,
    pub port: u16,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub id: String,
    pub name: String,
    pub kind: Kind,
    pub here: bool,
    /// When both had the same, 0 for never.
    pub seen: u64,
    pub trouble: Option<String>,
}

fn hold<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// To be used without the lock: a call takes a while.
fn service() -> Option<Arc<Service<Kept>>> {
    hold(&SERVICE).clone()
}

fn running() -> Result<Arc<Service<Kept>>, String> {
    service().ok_or_else(|| "Aujar Link does not run".to_owned())
}

fn text(error: impl std::fmt::Display) -> String {
    error.to_string()
}

fn book_path() -> PathBuf {
    notes_path().with_file_name("link.json")
}

/// Where the encrypted copy is that goes to the others.
pub fn folder() -> PathBuf {
    data_dir().join("link")
}

fn own_name() -> String {
    aujar_mouse_borders::config::hostname_as_machine_name().to_string()
}

/// `None` when it is not on.
pub fn view() -> Option<View> {
    hold(&VIEW).clone()
}

/// What to tell, each once.
pub fn take_news() -> Vec<String> {
    std::mem::take(&mut *hold(&NEWS))
}

fn refresh() {
    let view = service().map(|service| {
        let book = service.device().book();
        let me = book.id();
        let names = |chain: &aujar_link::members::Chain| {
            chain
                .members()
                .iter()
                .map(|member| member.name.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        };

        View {
            devices: book
                .chain
                .members()
                .iter()
                .map(|member| {
                    let id = member.id();

                    Row {
                        name: member.name.clone(),
                        kind: member.kind,
                        here: id == me,
                        seen: book.peers.get(&id).map_or(0, |peer| peer.seen),
                        trouble: service.trouble(&id),
                        id,
                    }
                })
                .collect(),
            may_change: book.may_change(),
            not_told: book.not_told(),
            conflict: book
                .conflict
                .as_ref()
                .map(|theirs| [names(&book.chain), names(theirs)]),
            removed: book.removed.clone(),
            port: service.port(),
        }
    });
    let mut known = hold(&VIEW);

    if *known != view {
        *known = view;
        drop(known);
        notes_sync::changed();
    }
}

fn heard(event: Event) {
    // The one who tells may hold what is read here.
    std::thread::spawn(move || match event {
        Event::Got => {
            // The run that is on began before.
            notes_sync::while_idle(|| ());
            notes_sync::start(Gone::Ask, vault_session::key());
        }
        Event::Changed => refresh(),
        Event::Removed => {
            refresh();
            hold(&NEWS).push(
                "This computer was removed from your devices. See Settings \u{203a} Sync"
                    .to_owned(),
            );
            notes_sync::changed();
        }
    });
}

/// Every few seconds, off the UI thread: run when it is on.
pub fn look() {
    let on = sync::folder(&notes_path()) == Some(folder());
    let old = {
        let mut service = hold(&SERVICE);

        if on && service.is_none() {
            match open() {
                Ok(opened) => *service = opened.map(Arc::new),
                Err(error) => tracing::warn!(%error, "Aujar Link does not run"),
            }
        }

        service.take_if(|_| !on)
    };

    // Waits for its threads, which may want what was held.
    drop(old);

    if on {
        watch();
    }

    refresh();
}

fn open() -> Result<Option<Service<Kept>>, LinkError> {
    let Some(book) = Book::open(&book_path())? else {
        return Ok(None);
    };
    let device = Device::new(book, Kept::new(&notes_path(), &folder()))?;

    Service::start(device, heard).map(Some)
}

/// What is written goes out within seconds: the keeper looks too seldom for that.
fn watch() {
    if std::mem::replace(&mut *hold(&WATCHED), true) {
        return;
    }

    std::thread::spawn(|| {
        let changed = || {
            std::fs::metadata(notes_path())
                .and_then(|meta| meta.modified())
                .ok()
        };
        let mut last = None;

        while hold(&SERVICE).is_some() {
            let now = changed();
            let rests = now
                .and_then(|time| SystemTime::now().duration_since(time).ok())
                .is_some_and(|age| age >= REST);

            if now != last && rests && !notes_sync::status().busy {
                last = now;
                notes_sync::look(vault_session::key());
            }

            std::thread::sleep(TICK);
        }

        *hold(&WATCHED) = false;
    });
}

/// The notes were synced: there may be something for the others.
pub fn poke() {
    if let Some(service) = service() {
        service.poke();
    }
}

/// Let another computer in, and turn Link on if it is not. Notes that were synced through a
/// folder go on from there.
pub fn open_door() -> Result<Handle, String> {
    if view().is_none() {
        turn_on()?;
    }

    running()?.open_door().map_err(text)
}

/// Show a code that lets one phone in, and turn Link on if it is not.
pub fn invite_phone() -> Result<(Handle, Invite), String> {
    let addresses = phones::addresses();

    if addresses.is_empty() {
        return Err(phones::NO_NETWORK.to_owned());
    }

    if view().is_none() {
        turn_on()?;
    }

    running()?.invite(addresses).map_err(text)
}

fn turn_on() -> Result<(), String> {
    let _gone = hold(&LEAVING);
    let notes = notes_path();

    if sync::folder(&notes) != Some(folder()) {
        let book = match Book::open(&book_path()).map_err(text)? {
            Some(book) if book.removed.is_none() => book,
            _ => {
                let first = linked::first_key(&notes);

                Book::found(&book_path(), &own_name(), first).map_err(text)?
            }
        };

        notes_sync::while_idle(|| begin(&book))?;
    }

    look();
    notes_sync::reset();
    notes_sync::start(Gone::Ask, vault_session::key());
    Ok(())
}

/// Sync through Link's own folder, with what `book` says.
fn begin(book: &Book) -> Result<(), String> {
    let notes = notes_path();
    let keys = book.keys().map_err(text)?;

    linked::start(&notes, &folder(), &keys, &own_name()).map_err(text)?;
    // The folder that was only for phones is not used any more; they go on with this one.
    let _ = linked::erase_folder(&phones::own_folder());
    Ok(())
}

pub fn close_door() {
    if let Some(service) = service() {
        service.close_door();
    }
}

/// Computers that let one in now. Takes half a second.
pub fn doors() -> Result<Vec<Door>, String> {
    net::doors().map_err(text)
}

/// Come in at another computer.
pub fn enter(door: &Door) -> Handle {
    let keep = |me, chain| {
        let _gone = hold(&LEAVING);

        Book::joined(&book_path(), me, &own_name(), Kind::Computer, chain).map(|_| ())
    };

    net::enter(door.at, &own_name(), Kind::Computer, keep, || {
        let _gone = hold(&LEAVING);
        let book = Book::open(&book_path())?.ok_or(LinkError::Off)?;

        // Not before the others' notes are here: those that are the same are not taken twice.
        notes_sync::while_idle(|| {
            begin(&book).map_err(std::io::Error::other)?;
            look();

            if let Some(service) = service() {
                service.call_all();
            }

            Ok::<_, LinkError>(())
        })?;
        notes_sync::reset();
        notes_sync::start(Gone::Ask, vault_session::key());
        Ok(())
    })
}

/// Take a device off the list.
pub fn remove(id: &str) -> Result<(), String> {
    change(|book| book.remove(id))
}

/// Two devices removed each other: go on with the list here, or with the other one.
pub fn settle(theirs: bool) -> Result<(), String> {
    change(|book| book.settle(theirs))
}

fn change(change: impl FnOnce(&mut Book) -> Result<(), LinkError>) -> Result<(), String> {
    let service = running()?;

    service.device().change(change).map_err(text)?;
    refresh();
    // The others are to hear of it now, not when something is written.
    std::thread::spawn(move || {
        service.call_all();
        refresh();
    });
    Ok(())
}

/// Sync is turned off here: tell the others, and forget the keys. The notes stay. The network
/// part goes on after this.
pub fn leave() {
    let service = hold(&SERVICE).take();

    refresh();
    std::thread::spawn(move || {
        let _one = hold(&LEAVING);

        if let Some(service) = service {
            let left = service.device().change(|book| {
                if book.may_change() && book.others().next().is_some() {
                    let me = book.id();

                    book.remove(&me)?;
                }

                Ok(())
            });

            match left {
                // Whoever is not here now still shows this computer; it can be removed there.
                Ok(()) => service.call_all(),
                Err(error) => tracing::warn!(%error, "the other devices are not told"),
            }
        }

        let gone = Book::delete(&book_path())
            .map_err(text)
            .and_then(|()| linked::erase_folder(&folder()).map_err(text));

        if let Err(error) = gone {
            tracing::warn!(%error, "something of Aujar Link is left");
        }
    });
}
