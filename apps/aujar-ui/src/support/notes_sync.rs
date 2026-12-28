//! Keeps the notes in sync with the other computers while Aujar runs, off the UI thread. The
//! windows only read what is said here.

use super::time::now_secs;
use aujar_vault::{
    VaultKey,
    notes::sync::{self, Device, Gone, Report, SyncError, VaultHere, VaultWaits},
    notes_path, vault_path,
};
use std::{
    path::PathBuf,
    sync::{Mutex, MutexGuard, PoisonError},
    time::{Duration, Instant, SystemTime},
};

/// Notes changed less than this long ago are likely still being written, ...
const REST: Duration = Duration::from_secs(8);
/// ... for a folder that no cloud carries a little less, ...
const SHORT_REST: Duration = Duration::from_secs(3);
/// ... and with Aujar Link hardly at all, ...
const LINK_REST: Duration = Duration::from_secs(1);
/// ... but what is written for longer goes out now and then.
const LONGEST: Duration = Duration::from_secs(60);
/// Look again although nothing changed: something has not arrived, or it did not work.
const AGAIN: Duration = Duration::from_secs(30);

/// How the last run went.
#[derive(Debug, Clone)]
pub enum Last {
    Done {
        at: u64,
        waiting: usize,
    },
    /// So many notes are gone here that it is asked what to do.
    ManyGone(usize),
    Failed(String),
}

#[derive(Default)]
struct Shared {
    busy: bool,
    /// The folder that was chosen, while sync is on.
    folder: Option<PathBuf>,
    /// What the notes and the folder were when the last run began.
    stamp: Option<u64>,
    ran: Option<Instant>,
    last: Option<Last>,
    devices: Vec<Device>,
    /// Whether the vault goes along, and what it waits for.
    vault: bool,
    vault_waits: Option<VaultWaits>,
    /// To be said once, in a window.
    news: Vec<String>,
    /// Counts what a window shows of this.
    changes: u64,
}

static SHARED: Mutex<Shared> = Mutex::new(Shared {
    busy: false,
    folder: None,
    stamp: None,
    ran: None,
    last: None,
    devices: Vec::new(),
    vault: false,
    vault_waits: None,
    news: Vec::new(),
    changes: 0,
});

fn shared() -> MutexGuard<'static, Shared> {
    SHARED.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What a window shows.
pub struct Status {
    pub busy: bool,
    /// `None` when sync is off.
    pub folder: Option<PathBuf>,
    pub last: Option<Last>,
    pub devices: Vec<Device>,
    pub vault: bool,
    pub vault_waits: Option<VaultWaits>,
}

pub fn status() -> Status {
    let shared = shared();

    Status {
        busy: shared.busy,
        folder: shared.folder.clone(),
        last: shared.last.clone(),
        devices: shared.devices.clone(),
        vault: shared.vault,
        vault_waits: shared.vault_waits.clone(),
    }
}

/// Another number when [`status`] is not what it was.
pub fn changes() -> u64 {
    shared().changes
}

/// A window has to draw again.
pub fn changed() {
    shared().changes += 1;
}

/// Do something while no sync runs, and let none begin.
pub fn while_idle<T>(act: impl FnOnce() -> T) -> T {
    while std::mem::replace(&mut shared().busy, true) {
        std::thread::sleep(Duration::from_millis(50));
    }

    let done = act();

    shared().busy = false;
    done
}

/// What to tell, each once.
pub fn take_news() -> Vec<String> {
    std::mem::take(&mut shared().news)
}

/// Every few seconds: sync when there is something to do. Called off the UI thread. `key` is there
/// while the vault is unlocked.
pub fn look(key: Option<VaultKey>) {
    let file = notes_path();
    let now = (sync::folder(&file), sync::has_vault(&file));
    let known = {
        let shared = shared();

        (shared.folder.clone(), shared.vault)
    };

    // Also set up or stopped by `aujar notes sync`.
    if known != now {
        reset();
    }

    let Some(stamp) = sync::stamp(&file, &vault_path()) else {
        return;
    };
    let rest = if now.0.as_deref() == Some(super::links::folder().as_path()) {
        LINK_REST
    } else if now.0.as_deref() == Some(super::phones::own_folder().as_path()) {
        SHORT_REST
    } else {
        REST
    };
    let resting = std::fs::metadata(&file)
        .and_then(|meta| meta.modified())
        .ok()
        .and_then(|time| SystemTime::now().duration_since(time).ok())
        .is_none_or(|age| age >= rest);
    let due = {
        let shared = shared();
        let since = shared.ran.map(|ran| ran.elapsed());
        let restless = match &shared.last {
            Some(Last::Done { waiting, .. }) => *waiting > 0,
            Some(Last::Failed(_)) => true,
            // Until it is answered.
            Some(Last::ManyGone(_)) => return,
            None => true,
        };
        let unlocked = key.is_some() && shared.vault_waits == Some(VaultWaits::Unlock);

        !shared.busy
            && if unlocked {
                true
            } else if shared.stamp == Some(stamp) {
                restless && since.is_none_or(|since| since >= AGAIN)
            } else {
                resting || since.is_none_or(|since| since >= LONGEST)
            }
    };

    if due {
        start(Gone::Ask, key);
    }
}

/// Sync now, on a thread of its own: pictures can take a while.
pub fn start(gone: Gone, key: Option<VaultKey>) {
    {
        let mut shared = shared();

        if std::mem::replace(&mut shared.busy, true) {
            return;
        }

        shared.changes += 1;
    }

    std::thread::spawn(move || {
        let file = notes_path();
        // From before: what arrives meanwhile is looked at next time.
        let vault = vault_path();
        let stamp = sync::stamp(&file, &vault);
        let here = VaultHere {
            path: &vault,
            key: key.as_ref(),
        };
        let result = sync::run(&file, here, now_secs(), gone);
        let devices = sync::devices(&file).unwrap_or_default();

        super::links::poke();

        let mut shared = shared();

        shared.busy = false;
        shared.stamp = stamp;
        shared.ran = Some(Instant::now());
        shared.devices = devices;
        shared.changes += 1;

        match result {
            Ok(report) => {
                shared.news.extend(news(&report));

                // Said when it begins, not at every run.
                if report.vault_waits != shared.vault_waits {
                    shared.news.extend(vault_news(report.vault_waits.as_ref()));
                    shared.vault_waits.clone_from(&report.vault_waits);
                }

                shared.last = Some(Last::Done {
                    at: now_secs(),
                    waiting: report.waiting,
                });
            }
            Err(SyncError::ManyGone(count)) => {
                shared.news.push(format!(
                    "{count} notes are gone from this computer. Nothing is synced until you \
                     choose what to do in Settings \u{203a} Sync"
                ));
                shared.last = Some(Last::ManyGone(count));
            }
            // `aujar notes sync` is at it, or it was stopped just now.
            Err(SyncError::Busy | SyncError::Off) => {}
            Err(error) => {
                tracing::warn!(%error, "the notes are not synced");
                shared.last = Some(Last::Failed(error.to_string()));
            }
        }
    });
}

fn news(report: &Report) -> Option<String> {
    match report.twice.as_slice() {
        [] => None,
        [title] => Some(format!(
            "A note was changed on two computers. The other version is \u{201c}{title}\u{201d}"
        )),
        many => Some(format!(
            "{} notes were changed on two computers. Both versions are kept",
            many.len()
        )),
    }
}

fn vault_news(waits: Option<&VaultWaits>) -> Option<String> {
    Some(match waits? {
        VaultWaits::Unlock => {
            "The vault was changed on two computers. Unlock it here to put both together".to_owned()
        }
        VaultWaits::Other => {
            "Your other computers have another vault. See Settings \u{203a} Sync".to_owned()
        }
        VaultWaits::Failed(error) => format!("The vault is not synced: {error}"),
    })
}

/// It was set up or stopped: what was is of no matter.
pub fn reset() {
    let folder = sync::folder(&notes_path());
    let vault = sync::has_vault(&notes_path());
    let mut shared = shared();

    shared.folder = folder;
    shared.vault = vault;
    shared.vault_waits = None;

    shared.stamp = None;
    shared.ran = None;
    shared.last = None;
    shared.devices.clear();
    shared.news.clear();
    shared.changes += 1;
}
