//! Which passwords of the vault are in known leaks, asked of Have I Been Pwned only when
//! `[vault] check_leaks` is on. It gets the first five of the forty digits of a password's hash,
//! nothing else. What was found is kept in memory, by the entry and not by its password.

use super::{no_console, time::now_secs, vault_session};
use aujar_vault::{Item, leaks::Mark};
use std::{
    collections::{BTreeMap, HashMap},
    process::{Command, Stdio},
    sync::{
        LazyLock, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
};

/// New leaks are looked for after this long.
const FRESH: u64 = 7 * 86_400;
/// After a lookup that failed.
const PAUSE: u64 = 300;

/// An entry as it was at one time.
type Which = (String, u64);

#[derive(Default)]
struct Found {
    /// How often its password was in leaks, and when that was asked.
    counts: HashMap<Which, (u64, u64)>,
    /// When the last lookup failed, and why.
    failed: Option<(u64, String)>,
}

static FOUND: LazyLock<Mutex<Found>> = LazyLock::new(Mutex::default);
static BUSY: AtomicBool = AtomicBool::new(false);
/// Changes when the vault is locked: a lookup going on ends then.
static ROUND: AtomicU64 = AtomicU64::new(0);

fn found() -> MutexGuard<'static, Found> {
    FOUND.lock().unwrap_or_else(PoisonError::into_inner)
}

fn which(item: &Item) -> Which {
    (item.id.clone(), item.updated)
}

/// How often this entry's password was in leaks; 0 when that is not known.
pub fn count(item: &Item) -> u64 {
    found()
        .counts
        .get(&which(item))
        .map_or(0, |(count, _)| *count)
}

/// What the settings say about it.
pub fn state() -> Option<String> {
    if BUSY.load(Ordering::Acquire) {
        return Some("Looking them up now\u{2026}".to_owned());
    }

    found().failed.as_ref().map(|(_, why)| why.clone())
}

/// The vault was locked.
pub fn stop() {
    ROUND.fetch_add(1, Ordering::AcqRel);
}

/// It was turned off.
pub fn forget() {
    stop();
    *found() = Found::default();
}

/// Look up, on another thread, the passwords that were not yet.
pub fn check() {
    let now = now_secs();

    if found()
        .failed
        .as_ref()
        .is_some_and(|(when, _)| now < when + PAUSE)
        || BUSY.load(Ordering::Acquire)
    {
        return;
    }

    let wanted: Vec<(Which, Mark)> = vault_session::read(|vault| {
        let found = found();

        vault
            .items()
            .filter(|item| {
                found
                    .counts
                    .get(&which(item))
                    .is_none_or(|(_, when)| now >= when + FRESH)
            })
            .filter_map(|item| Some((which(item), Mark::of(&item.password)?)))
            .collect()
    })
    .unwrap_or_default();

    if wanted.is_empty() || BUSY.swap(true, Ordering::AcqRel) {
        return;
    }

    let round = ROUND.load(Ordering::Acquire);

    std::thread::spawn(move || {
        look_up(wanted, round);
        BUSY.store(false, Ordering::Release);
    });
}

fn look_up(wanted: Vec<(Which, Mark)>, round: u64) {
    // The same password twice is asked for once.
    let mut asked: BTreeMap<String, Vec<(Which, Mark)>> = BTreeMap::new();

    for (which, mark) in wanted {
        asked.entry(mark.start()).or_default().push((which, mark));
    }

    for entries in asked.into_values() {
        let Some((_, first)) = entries.first() else {
            continue;
        };
        let answer = ask(&first.address());
        let mut found = found();

        // Locked or turned off meanwhile.
        if ROUND.load(Ordering::Acquire) != round {
            return;
        }

        let counts: Result<Vec<_>, String> = answer.and_then(|answer| {
            entries
                .into_iter()
                .map(|(which, mark)| {
                    mark.count(&answer)
                        .map(|count| (which, count))
                        .ok_or_else(|| "haveibeenpwned.com sent something else".to_owned())
                })
                .collect()
        });

        match counts {
            Ok(counts) => {
                let now = now_secs();

                found.failed = None;

                for (which, count) in counts {
                    // What the entry was before is of no use.
                    found
                        .counts
                        .retain(|(id, updated), _| *id != which.0 || *updated == which.1);
                    found.counts.insert(which, (count, now));
                }
            }
            Err(why) => {
                found.failed = Some((now_secs(), why));
                return;
            }
        }
    }
}

fn ask(address: &str) -> Result<String, String> {
    let output = no_console(Command::new("curl").args([
        // Settings of the person's own `.curlrc` could write it down somewhere.
        "--disable",
        "-sS",
        "--fail",
        "--max-time",
        "20",
        "--max-filesize",
        "1000000",
        "--proto",
        "=https",
        "--user-agent",
        "aujar",
        // Every answer is about as long: its length does not tell which was asked for.
        "--header",
        "Add-Padding: true",
        "--",
        address,
    ]))
    .stdin(Stdio::null())
    .stderr(Stdio::null())
    .output()
    .map_err(|_| "`curl` is not installed".to_owned())?;

    match output.status.code() {
        Some(0) => {
            String::from_utf8(output.stdout).map_err(|_| "The answer cannot be read".to_owned())
        }
        Some(5..=7) => Err("No internet connection".to_owned()),
        _ => Err("haveibeenpwned.com could not be asked".to_owned()),
    }
}
