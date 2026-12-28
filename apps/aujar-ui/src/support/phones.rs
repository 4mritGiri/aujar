//! Phones that sync over the same Wi-Fi. This computer listens only while there is one, or while
//! the code for one is shown.

use super::{notes_sync, vault_session};
use aujar_link::pair::ADDRESSES;
use aujar_mouse_borders::net::local_networks;
use aujar_vault::{
    Secret, data_dir, new_id,
    notes::sync::{
        self, Gone,
        wifi::{
            is_near,
            serve::{self, Heard, Phone, Server},
        },
    },
    notes_path,
};
use std::{
    net::{IpAddr, Ipv4Addr, UdpSocket},
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard, PoisonError},
    time::{Duration, Instant},
};

/// After the last phone was taken off the list, it is told so when it asks within this time.
const TELL: Duration = Duration::from_secs(60);

pub(super) const NO_NETWORK: &str = "This computer is on no Wi-Fi or other network now";

static SERVER: Mutex<Option<Server>> = Mutex::new(None);
/// As they were at the last look: a window draws them.
static KNOWN: Mutex<Vec<Phone>> = Mutex::new(Vec::new());
static REMOVED: Mutex<Option<Instant>> = Mutex::new(None);

fn hold<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The sync folder of who has no other computers: beside the notes, and only for phones.
pub fn own_folder() -> PathBuf {
    data_dir().join("phone-sync")
}

/// The phones that were let in.
pub fn known() -> Vec<Phone> {
    hold(&KNOWN).clone()
}

fn refresh() {
    *hold(&KNOWN) = serve::phones(&notes_path());
}

/// Every few seconds, off the UI thread: listen when there is somebody to listen for.
pub fn look() {
    refresh();

    let wanted = !hold(&KNOWN).is_empty() && sync::folder(&notes_path()).is_some();
    let mut server = hold(&SERVER);

    match server.as_ref() {
        None if wanted => {
            if let Err(error) = listen(&mut server) {
                tracing::warn!(%error, "phones cannot connect");
            }
        }
        Some(running)
            if !wanted
                && !running.is_inviting()
                && hold(&REMOVED).is_none_or(|at| at.elapsed() >= TELL) =>
        {
            *server = None;
        }
        _ => {}
    }
}

fn listen(server: &mut Option<Server>) -> Result<(), String> {
    let name = aujar_mouse_borders::config::hostname_as_machine_name().to_string();
    // A phone that asks is waiting: do not leave it to the next look.
    let heard = |heard| match heard {
        Heard::Asks => notes_sync::look(vault_session::key()),
        Heard::Wrote => {
            refresh();
            notes_sync::start(Gone::Ask, vault_session::key());
        }
    };

    *server = Some(
        Server::start(&notes_path(), &name, heard)
            .map_err(|error| format!("This computer cannot listen for the phone: {error}"))?,
    );
    Ok(())
}

/// The code that lets one phone in, and the port it calls. Turns sync on if it is off, in a folder
/// of its own; then it is slow.
pub fn invite() -> Result<(Secret, u16), String> {
    let addresses = addresses();

    if addresses.is_empty() {
        return Err(NO_NETWORK.to_owned());
    }

    let notes = notes_path();

    if sync::folder(&notes).is_none() {
        let folder = own_folder();
        // Nobody has to know it: the phone gets the key itself.
        let password = new_id()
            .and_then(|one| Ok(Secret::new(format!("{one}{}", new_id()?))))
            .map_err(|error| error.to_string())?;
        let name = aujar_mouse_borders::config::hostname_as_machine_name().to_string();

        drop_own(&folder);
        std::fs::create_dir_all(&folder).map_err(|error| error.to_string())?;
        sync::start(&notes, &folder, password.reveal(), &name)
            .map_err(|error| error.to_string())?;
        notes_sync::reset();
        notes_sync::start(Gone::Ask, vault_session::key());
    }

    // No code that cannot work: with a newer key such a phone would only be turned away.
    sync::code(&notes).map_err(|error| error.to_string())?;

    let mut server = hold(&SERVER);

    if server.is_none() {
        listen(&mut server)?;
    }

    let server = server.as_ref().ok_or("This computer does not listen")?;
    let invite = server
        .invite(addresses)
        .map_err(|error| error.to_string())?;

    Ok((invite.code(), invite.port))
}

/// The code is not shown any more.
pub fn uninvite() {
    if let Some(server) = hold(&SERVER).as_ref() {
        server.uninvite();
    }
}

/// The phone that used the code, once.
pub fn joined() -> Option<String> {
    let name = hold(&SERVER).as_ref()?.joined()?;

    refresh();
    Some(name)
}

/// Do not let a phone in any more, and take it off the list of what syncs.
pub fn remove(id: &str) -> Result<(), String> {
    let notes = notes_path();
    let device = known()
        .into_iter()
        .find(|phone| phone.id == id)
        .map(|phone| phone.device);

    serve::remove(&notes, id).map_err(|error| error.to_string())?;
    *hold(&REMOVED) = Some(Instant::now());
    refresh();

    device
        .filter(|device| !device.is_empty())
        .map_or(Ok(()), |device| sync::forget(&notes, &device))
        .map_err(|error| error.to_string())
}

/// Sync was turned off: forget the phones, and the folder that was only for them.
pub fn stopped() -> Result<(), String> {
    let cleared = serve::clear(&notes_path()).map_err(|error| error.to_string());

    *hold(&REMOVED) = None;
    // Stopping waits for its threads.
    std::thread::spawn(look);
    refresh();
    drop_own(&own_folder());
    cleared
}

/// What Aujar made in it, and nothing else. Its key is gone with the sync that is off.
fn drop_own(folder: &Path) {
    let _ = std::fs::remove_dir_all(folder.join(sync::NAME));
    let _ = std::fs::remove_dir(folder);
}

/// Where this computer is on its networks, the likeliest first.
pub(super) fn addresses() -> Vec<Ipv4Addr> {
    // Nothing is sent: this only asks which way it would go.
    let way = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))
        .and_then(|socket| {
            socket.connect((Ipv4Addr::new(192, 0, 2, 1), 9))?;
            socket.local_addr()
        })
        .map(|address| address.ip());
    let others = local_networks().into_iter().map(|network| network.ip);

    in_order(way.into_iter().chain(others))
}

fn in_order(all: impl Iterator<Item = IpAddr>) -> Vec<Ipv4Addr> {
    let mut addresses = Vec::new();

    for address in all {
        if let IpAddr::V4(address) = address
            && is_near(address)
            && !address.is_loopback()
            && !address.is_link_local()
            && !addresses.contains(&address)
        {
            addresses.push(address);
        }
    }

    addresses.truncate(ADDRESSES);
    addresses
}

/// How to let phones through the firewall of this computer, when it has one that is on.
pub fn firewall(port: u16) -> Option<String> {
    if !cfg!(target_os = "linux") {
        // Windows and macOS ask by themselves.
        return None;
    }

    if std::fs::read_to_string("/etc/ufw/ufw.conf").is_ok_and(|text| is_ufw_on(&text)) {
        return Some(format!("sudo ufw allow {port}"));
    }

    Path::new("/run/firewalld").exists().then(|| {
        format!(
            "sudo firewall-cmd --permanent --add-port={port}/tcp --add-port={port}/udp && sudo \
             firewall-cmd --reload"
        )
    })
}

fn is_ufw_on(config: &str) -> bool {
    config
        .lines()
        .any(|line| line.trim().eq_ignore_ascii_case("ENABLED=yes"))
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_phone_is_told_only_addresses_it_can_reach() {
        let all = [
            "192.168.1.7",
            "127.0.0.1",
            "fe80::1",
            "8.8.8.8",
            "192.168.1.7",
            "169.254.3.3",
            "172.17.0.1",
            "10.0.0.2",
            "10.0.0.3",
        ];

        assert_eq!(
            in_order(all.iter().map(|address| address.parse().unwrap())),
            [
                Ipv4Addr::new(192, 168, 1, 7),
                Ipv4Addr::new(172, 17, 0, 1),
                Ipv4Addr::new(10, 0, 0, 2)
            ]
        );
    }

    #[test]
    fn a_firewall_counts_only_when_it_is_on() {
        assert!(is_ufw_on("# ufw\nENABLED=yes\nLOGLEVEL=low\n"));
        assert!(!is_ufw_on("ENABLED=no\n"));
        assert!(!is_ufw_on("# ENABLED=yes\n"));
    }

    #[test]
    fn only_what_aujar_made_is_dropped() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("phone-sync");

        std::fs::create_dir_all(folder.join(sync::NAME).join("objects")).unwrap();
        std::fs::write(folder.join("mine.txt"), "x").unwrap();
        drop_own(&folder);
        assert!(!folder.join(sync::NAME).exists());
        assert!(folder.join("mine.txt").exists());
    }
}

// endregion: --- Tests
