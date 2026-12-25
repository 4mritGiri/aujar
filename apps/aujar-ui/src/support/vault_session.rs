//! The vault while it is unlocked, shared by the launcher and the Notes & Vault window. It lives
//! on the UI thread only, locks itself when unused, and copies passwords so that they leave
//! the clipboard again.

use super::time::now_secs;
use aujar_vault::{
    Secret, Vault, VaultError, VaultKey,
    pin::{self, PinError, PinLock},
    vault_path,
};
use std::{
    cell::RefCell,
    sync::{Mutex, MutexGuard, PoisonError},
    time::Duration,
};

struct Session {
    vault: Vault,
    /// When it was last used. Wall-clock time: hours asleep count as unused too.
    used: u64,
}

thread_local! {
    static SESSION: RefCell<Option<Session>> = const { RefCell::new(None) };
}

pub fn exists() -> bool {
    Vault::exists(&aujar_vault::vault_path())
}

pub fn is_unlocked() -> bool {
    SESSION.with_borrow(|session| session.is_some())
}

/// What a PIN opens while the vault is locked. It is there once the vault was unlocked since Aujar
/// started, and only in memory.
static PIN: Mutex<Option<PinLock>> = Mutex::new(None);

fn pin_lock() -> MutexGuard<'static, Option<PinLock>> {
    PIN.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Whether the vault can be unlocked with a PIN now.
pub fn takes_pin() -> bool {
    // Somebody's PIN is being tried just now.
    PIN.try_lock().is_ok_and(|lock| lock.is_some()) && pin::is_set(&vault_path())
}

/// What to ask for.
pub fn password_name() -> &'static str {
    if takes_pin() {
        "PIN or master password"
    } else {
        "Master password"
    }
}

/// Open the vault with what someone typed, the master password or the PIN. Slow on purpose: keep
/// it off the UI thread.
pub fn open(typed: &Secret) -> Result<Vault, String> {
    let path = vault_path();

    if pin::is_pin(typed.reveal()) {
        let mut lock = pin_lock();

        if let Some(own) = lock.as_mut().filter(|_| pin::is_set(&path)) {
            let key = match own.open(typed.reveal()) {
                Ok(key) => key,
                Err(error) => {
                    if error == PinError::TooMany {
                        *lock = None;
                    }

                    return Err(error.to_string());
                }
            };

            return Vault::open_with_key(&path, &key).map_err(|_| {
                // Another vault is there now.
                *lock = None;
                "The vault was changed. Type the master password".to_owned()
            });
        }
    }

    Vault::open(&path, typed.reveal()).map_err(|error| error.to_string())
}

/// Let the PIN that is set open this vault again after it is locked.
fn arm(vault: &Vault) {
    let key = vault.key();

    std::thread::spawn(move || {
        let path = vault_path();
        let mut lock = pin_lock();

        *lock = pin::read(&path, &key).and_then(|pin| PinLock::new(pin.reveal(), &key).ok());
    });
}

/// Set a PIN for this computer, or none.
pub fn set_pin(new: Option<&Secret>) -> Result<(), String> {
    if let Some(new) = new {
        pin::check(new.reveal())?;
    }

    read(|vault| {
        pin::set(&vault_path(), &vault.key(), new.map(Secret::reveal))
            .map_err(|error| error.to_string())?;
        arm(vault);
        Ok(())
    })
    .unwrap_or_else(|| Err("The vault is locked".to_owned()))
}

/// Keep an unlocked vault for the launcher and the window to use.
pub fn unlocked(vault: Vault) {
    arm(&vault);
    SESSION.set(Some(Session {
        vault,
        used: now_secs(),
    }));
}

/// Lock: the key and every entry are wiped from memory. With a PIN, the key stays there encrypted
/// with it.
pub fn lock() {
    SESSION.set(None);
    super::leaks::stop();
}

/// Take the vault out for slow work on another thread; give it back with [`unlocked`].
pub fn take() -> Option<Vault> {
    SESSION.take().map(|session| session.vault)
}

/// For work on another thread with the unlocked vault.
pub fn key() -> Option<VaultKey> {
    read(Vault::key)
}

/// Sync brought a newer one: read it again. One that this key does not open any more is locked.
pub fn refresh() {
    let broken = SESSION.with_borrow_mut(|session| {
        session
            .as_mut()
            .is_some_and(|session| session.vault.refresh().is_err())
    });

    if broken {
        lock();
    }
}

/// The vault is being used: start counting the idle time again.
pub fn touch() {
    SESSION.with_borrow_mut(|session| {
        if let Some(session) = session {
            session.used = now_secs();
        }
    });
}

/// Read the vault, if it is unlocked.
pub fn read<T>(read: impl FnOnce(&Vault) -> T) -> Option<T> {
    SESSION.with_borrow(|session| session.as_ref().map(|session| read(&session.vault)))
}

/// Change the vault, if it is unlocked. Changes are saved by the vault itself.
pub fn change<T>(change: impl FnOnce(&mut Vault) -> Result<T, VaultError>) -> Result<T, String> {
    refresh();
    SESSION.with_borrow_mut(|session| match session {
        Some(session) => {
            session.used = now_secs();
            change(&mut session.vault).map_err(|error| error.to_string())
        }
        None => Err("The vault is locked".to_owned()),
    })
}

/// Work with the vault, if it is unlocked, without counting that as using it.
pub fn with<T>(work: impl FnOnce(&mut Vault) -> T) -> Option<T> {
    SESSION.with_borrow_mut(|session| session.as_mut().map(|session| work(&mut session.vault)))
}

fn is_idle(used: u64, now: u64, minutes: u32) -> bool {
    // A clock set back would otherwise keep it open until it catches up.
    now < used || now - used >= u64::from(minutes) * 60
}

/// Seconds until the vault locks itself, when it is unlocked.
pub fn seconds_left(minutes: u32) -> Option<u64> {
    SESSION.with_borrow(|session| {
        session
            .as_ref()
            .map(|session| (session.used + u64::from(minutes) * 60).saturating_sub(now_secs()))
    })
}

/// Lock the vault if it has not been used for the time in the settings.
pub fn lock_when_idle(minutes: u32) {
    let idle = SESSION.with_borrow(|session| {
        session
            .as_ref()
            .is_some_and(|session| is_idle(session.used, now_secs(), minutes))
    });

    if idle {
        lock();
    }
}

/// Copy a password: kept out of the clipboard history and of Mouse Borders, and taken off the
/// clipboard again after the time in the settings unless something else was copied.
pub fn copy(secret: &Secret, cx: &mut gpui::App) -> Result<(), String> {
    let seconds = aujar_config::Settings::load_or_default()
        .vault
        .clear_seconds;

    touch();
    aujar_mouse_borders::secret_copy::remember(secret.reveal())
        .map_err(|error| format!("Not copied: {error}"))?;

    // Wayland lets only the focused window copy, which is Aujar's own right now.
    let wayland = cfg!(target_os = "linux") && std::env::var_os("WAYLAND_DISPLAY").is_some();

    if wayland {
        cx.write_to_clipboard(gpui::ClipboardItem::new_string(secret.reveal().to_owned()));
    } else {
        super::file_ops::set_clipboard_secret(secret.reveal())?;
    }

    let secret = secret.clone();

    cx.spawn(async move |cx| {
        cx.background_executor()
            .timer(Duration::from_secs(u64::from(seconds)))
            .await;

        if !wayland {
            cx.update(|_| super::file_ops::clear_clipboard_secret(secret.reveal()));
            return;
        }

        // Aujar's last copy is this one, and it still is the clipboard's owner.
        let last = cx.update(|cx| {
            cx.read_from_clipboard()
                .and_then(|item| item.text())
                .is_some_and(|text| text == secret.reveal())
        });

        if last {
            cx.background_executor()
                .spawn(async { clear_if_ours() })
                .await;
        }
    })
    .detach();

    Ok(())
}

/// Wayland: empty the clipboard if this process still owns it. GPUI offers every copy with the
/// type `pid/<process id>`, so the text itself is not read.
fn clear_if_ours() {
    let ours = format!("pid/{}", std::process::id());
    let types = std::process::Command::new("wl-paste")
        .arg("--list-types")
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output();

    let result = match types {
        Ok(output) => {
            let owned = String::from_utf8_lossy(&output.stdout)
                .lines()
                .any(|line| line.trim() == ours);

            if !owned {
                return;
            }

            // Replaced by an empty text, not cleared: GNOME brings back the last copy when
            // the clipboard is left without an owner.
            crate::snip::copy_with_tool(b"", "text/plain;charset=utf-8")
        }
        Err(error) => Err(format!("wl-paste: {error}")),
    };

    if let Err(error) = result {
        tracing::warn!(%error, "could not take a copied password off the clipboard");
    }
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_idle_after_the_set_minutes() {
        assert!(!is_idle(1000, 1000, 5));
        assert!(!is_idle(1000, 1299, 5));
        assert!(is_idle(1000, 1300, 5));
        // The clock was set back.
        assert!(is_idle(1000, 900, 5));
    }
}

// endregion: --- Tests
