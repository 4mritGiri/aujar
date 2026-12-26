//! The computer's side: listens for phones that were let in, and for one that brings the code
//! which is shown. Only the files of the sync folder are given out, and only to addresses of the
//! same network.

use super::{
    Ask, FIND, HELLO, HERE, ID, Invite, Link, PART, PORT, STRANGER, Welcome, answer, id_of,
    is_near, plain_name, put_file,
};
use crate::{
    Secret, disk,
    notes::sync::{
        LARGEST, NAME, Result, State, SyncError, code, forget, hex, is_plain, put, read_plain,
        unhex,
    },
    vault::{random, take},
};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{self, Read, Write},
    net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream, UdpSocket},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    thread::JoinHandle,
    time::{Duration, Instant, SystemTime},
};

/// How long the code works that is shown.
pub const SHOWN: Duration = Duration::from_secs(120);
/// A caller has to say who it is within this time, ...
const FIRST: Duration = Duration::from_secs(5);
/// ... and one that says nothing for longer is gone.
const IDLE: Duration = Duration::from_secs(90);
/// At once: phones have one call each.
const CALLS: usize = 16;
/// The longest a caller may say before it has shown that it knows the secret.
const SHORT: u64 = 4096;
/// Files are given out together up to this size, or one that is larger.
const TOGETHER: usize = 4 * 1024 * 1024;
/// When a phone was here is written down this often, in seconds.
const NOTED: u64 = 300;

/// A phone that was let in.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Phone {
    pub id: String,
    pub name: String,
    /// When it was last here.
    pub seen: u64,
    /// What it is called in the folder, once it has written something.
    pub device: String,
    secret: Secret,
    /// The key file of the folder it was let into: one set up again is another.
    lock: String,
}

/// In a file beside the notes.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Book {
    port: u16,
    phones: Vec<Phone>,
}

static BOOK: Mutex<()> = Mutex::new(());

fn hold<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn book_path(notes_file: &Path) -> PathBuf {
    notes_file.with_file_name("wifi.json")
}

fn book(notes_file: &Path) -> io::Result<Book> {
    match fs::read(book_path(notes_file)) {
        Ok(bytes) => Ok(serde_json::from_slice(&bytes)?),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Book::default()),
        Err(error) => Err(error),
    }
}

fn change<T>(notes_file: &Path, change: impl FnOnce(&mut Book) -> T) -> io::Result<T> {
    let _one = hold(&BOOK);
    let mut book = book(notes_file)?;
    let result = change(&mut book);

    disk::replace_only(&book_path(notes_file), &serde_json::to_vec(&book)?)?;
    Ok(result)
}

/// The phones that may call.
pub fn phones(notes_file: &Path) -> Vec<Phone> {
    book(notes_file).unwrap_or_default().phones
}

/// Do not let a phone in any more. It keeps the notes it has.
pub fn remove(notes_file: &Path, id: &str) -> Result<()> {
    change(notes_file, |book| {
        book.phones.retain(|phone| phone.id != id)
    })?;
    Ok(())
}

/// Forget all of them.
pub fn clear(notes_file: &Path) -> Result<()> {
    match fs::remove_file(book_path(notes_file)) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error.into()),
        _ => Ok(()),
    }
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |age| age.as_secs())
}

/// What a phone did, for who runs the sync.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Heard {
    /// It asks whether there is something new.
    Asks,
    /// It has written what is new on it.
    Wrote,
}

struct Shared {
    notes_file: PathBuf,
    name: String,
    port: u16,
    stop: AtomicBool,
    calls: AtomicUsize,
    invite: Mutex<Option<(Invite, Instant)>>,
    joined: Mutex<Option<String>>,
    heard: Box<dyn Fn(Heard) + Send + Sync>,
}

/// Listens until it is dropped.
pub struct Server {
    shared: Arc<Shared>,
    threads: Vec<JoinHandle<()>>,
}

impl Server {
    /// `name` is what the phone calls this computer.
    pub fn start(
        notes_file: &Path,
        name: &str,
        heard: impl Fn(Heard) + Send + Sync + 'static,
    ) -> Result<Self> {
        let saved = book(notes_file)?.port;
        let ports = (saved > 0).then_some(saved).into_iter();
        let mut listener = Err(io::ErrorKind::AddrInUse.into());

        // The same one as the last time: phones know it.
        for port in ports.chain(PORT..PORT + 20) {
            listener = TcpListener::bind((Ipv4Addr::UNSPECIFIED, port));

            if listener.is_ok() {
                break;
            }
        }

        let listener = listener?;
        let port = listener.local_addr()?.port();

        if port != saved {
            change(notes_file, |book| book.port = port)?;
        }

        let shared = Arc::new(Shared {
            notes_file: notes_file.to_owned(),
            name: plain_name(name),
            port,
            stop: AtomicBool::new(false),
            calls: AtomicUsize::new(0),
            invite: Mutex::new(None),
            joined: Mutex::new(None),
            heard: Box::new(heard),
        });
        let mut threads = vec![std::thread::spawn({
            let shared = Arc::clone(&shared);

            move || shared.listen(&listener)
        })];

        // Without it a phone still finds the computer where it was.
        if let Ok(socket) = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, port)) {
            let shared = Arc::clone(&shared);

            threads.push(std::thread::spawn(move || shared.be_found(&socket)));
        }

        Ok(Self { shared, threads })
    }

    pub fn port(&self) -> u16 {
        self.shared.port
    }

    /// Let the next phone in that has the code of this. `addresses` is where this computer is.
    pub fn invite(&self, addresses: Vec<Ipv4Addr>) -> Result<Invite> {
        let invite = Invite::new(self.shared.port, addresses)?;

        *hold(&self.shared.joined) = None;
        *hold(&self.shared.invite) = Some((invite.clone(), Instant::now() + SHOWN));
        Ok(invite)
    }

    /// The code is not shown any more.
    pub fn uninvite(&self) {
        *hold(&self.shared.invite) = None;
    }

    pub fn is_inviting(&self) -> bool {
        hold(&self.shared.invite)
            .as_ref()
            .is_some_and(|(_, until)| *until > Instant::now())
    }

    /// The name of the phone that used the code, once.
    pub fn joined(&self) -> Option<String> {
        hold(&self.shared.joined).take()
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let here = SocketAddr::from((Ipv4Addr::LOCALHOST, self.shared.port));

        self.shared.stop.store(true, Ordering::Relaxed);
        // Both wait for something to come.
        let _ = TcpStream::connect_timeout(&here, FIRST);
        let _ = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).and_then(|socket| {
            socket.send_to(b"-", here)?;
            Ok(())
        });

        for thread in self.threads.drain(..) {
            let _ = thread.join();
        }
    }
}

fn read_frame(stream: &mut TcpStream, most: u64) -> io::Result<Vec<u8>> {
    let mut length = [0; 4];

    stream.read_exact(&mut length)?;

    let length = u64::from(u32::from_be_bytes(length));

    if length > most {
        return Err(io::ErrorKind::InvalidData.into());
    }

    // As it comes: a length alone takes no memory.
    let mut bytes = Vec::new();

    if stream.take(length).read_to_end(&mut bytes)? as u64 == length {
        Ok(bytes)
    } else {
        Err(io::ErrorKind::UnexpectedEof.into())
    }
}

fn write_frame(stream: &mut TcpStream, bytes: &[u8]) -> io::Result<()> {
    let length = u32::try_from(bytes.len()).map_err(io::Error::other)?;

    stream.write_all(&[&length.to_be_bytes(), bytes].concat())
}

fn comes_from_near(from: SocketAddr) -> bool {
    matches!(from.ip(), IpAddr::V4(address) if is_near(address))
}

/// Who calls.
enum Caller {
    /// It has the code that is shown.
    Invited,
    Phone(String),
}

impl Shared {
    fn stopped(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }

    fn listen(self: &Arc<Self>, listener: &TcpListener) {
        while !self.stopped() {
            let Ok((stream, from)) = listener.accept() else {
                // Too many open files, or the like.
                std::thread::sleep(Duration::from_millis(200));
                continue;
            };

            if self.stopped()
                || !comes_from_near(from)
                || self.calls.load(Ordering::Relaxed) >= CALLS
            {
                continue;
            }

            // Only here: no two calls begin at once.
            self.calls.fetch_add(1, Ordering::Relaxed);

            let shared = Arc::clone(self);

            std::thread::spawn(move || {
                // A call that ends is nothing to tell.
                let _ = shared.serve(stream);

                shared.calls.fetch_sub(1, Ordering::Relaxed);
            });
        }
    }

    /// Tell phones that know this computer where it is.
    fn be_found(&self, socket: &UdpSocket) {
        let mut packet = [0; 64];

        while !self.stopped() {
            let Ok((length, from)) = socket.recv_from(&mut packet) else {
                std::thread::sleep(Duration::from_millis(200));
                continue;
            };
            let id: Option<[u8; ID]> = packet[..length]
                .strip_prefix(FIND)
                .and_then(|id| id.try_into().ok());

            if let Some(id) = id
                && comes_from_near(from)
                && self.secret_of(&id).is_some()
            {
                let here = [&HERE[..], &id, &self.port.to_be_bytes()].concat();
                let _ = socket.send_to(&here, from);
            }
        }
    }

    fn secret_of(&self, id: &[u8; ID]) -> Option<(Vec<u8>, Caller)> {
        if let Some((invite, until)) = hold(&self.invite).as_ref()
            && invite.id() == *id
            && *until > Instant::now()
        {
            return Some((invite.secret.clone(), Caller::Invited));
        }

        let id = hex(id);
        let phone = phones(&self.notes_file)
            .into_iter()
            .find(|phone| phone.id == id)?;

        Some((unhex(phone.secret.reveal())?, Caller::Phone(id)))
    }

    fn serve(&self, mut stream: TcpStream) -> Result<()> {
        stream.set_nodelay(true)?;
        stream.set_read_timeout(Some(FIRST))?;
        stream.set_write_timeout(Some(IDLE))?;

        let hello = read_frame(&mut stream, SHORT)?;
        let mut rest = hello.strip_prefix(HELLO).ok_or(SyncError::Damaged)?;
        let id: [u8; ID] = take(&mut rest).ok_or(SyncError::Damaged)?;
        let caller_part: [u8; PART] = rest.try_into().map_err(|_| SyncError::Damaged)?;
        let Some((secret, caller)) = self.secret_of(&id) else {
            write_frame(&mut stream, STRANGER)?;
            return Ok(());
        };
        let part = random::<PART>()?;
        let mut link = Link::new(&secret, &caller_part, &part, false).ok_or(SyncError::Damaged)?;

        write_frame(&mut stream, &part)?;

        // Until something opened, it may be anybody.
        let mut most = SHORT;

        loop {
            let asked = read_frame(&mut stream, most)?;
            let asked = link.open(&asked).ok_or(SyncError::Damaged)?;

            if self.stopped() {
                return Ok(());
            }

            let ask = Ask::read(&asked);
            let ends = matches!(caller, Caller::Invited) || ask == Some(Ask::Leave);
            let done = match (&caller, ask) {
                (_, None) => Err("Update Aujar on the computer first".to_owned()),
                (Caller::Invited, Some(Ask::Join(name))) => {
                    self.let_in(&id, &name).map_err(|error| error.to_string())
                }
                (Caller::Phone(id), Some(ask)) => {
                    self.done(id, ask).map_err(|error| error.to_string())
                }
                (Caller::Invited, Some(_)) => Err(SyncError::Stranger.to_string()),
            };
            let said = answer(done);

            write_frame(&mut stream, &link.seal(&said)?)?;

            if ends {
                return Ok(());
            }

            most = LARGEST + SHORT;
            stream.set_read_timeout(Some(IDLE))?;
        }
    }

    /// The code is used up by the first phone that brings it.
    fn let_in(&self, id: &[u8; ID], name: &str) -> Result<Vec<u8>> {
        let mut invite = hold(&self.invite);

        invite
            .take_if(|(invite, until)| invite.id() == *id && *until > Instant::now())
            .ok_or(SyncError::Stranger)?;
        drop(invite);

        let state = State::load(&self.notes_file)?;
        let secret = random::<{ super::SECRET }>()?.to_vec();
        let name = plain_name(name);
        let welcome = Welcome {
            name: self.name.clone(),
            lock: unhex(&state.lock).ok_or(SyncError::Damaged)?,
            code: code(&self.notes_file)?,
            secret: secret.clone(),
        };

        change(&self.notes_file, |book| {
            book.phones.push(Phone {
                id: hex(&id_of(&secret)),
                name: name.clone(),
                seen: now(),
                device: String::new(),
                secret: Secret::new(hex(&secret)),
                lock: state.lock.clone(),
            });
        })?;
        *hold(&self.joined) = Some(name);
        Ok(serde_json::to_vec(&welcome)?)
    }

    fn done(&self, id: &str, ask: Ask) -> Result<Vec<u8>> {
        // Also when it was taken off the list during the call.
        let phone = phones(&self.notes_file)
            .into_iter()
            .find(|phone| phone.id == id)
            .ok_or(SyncError::Stranger)?;
        let state = State::load(&self.notes_file)?;
        let root = state.folder.join(NAME);

        if phone.lock != state.lock {
            return Err(SyncError::Stranger);
        }

        if phone.seen + NOTED < now() {
            self.note(id, |phone| phone.seen = now())?;
        }

        match ask {
            Ask::Join(_) => Err(SyncError::Stranger),
            Ask::List(folder) => {
                if folder == "devices" {
                    (self.heard)(Heard::Asks);
                }

                Ok(serde_json::to_vec(&rows(&root.join(folder))?)?)
            }
            Ask::Read(paths) => {
                let mut out = Vec::new();

                for path in paths {
                    let file = read_plain(&root.join(&path));
                    let more = file.as_ref().map_or(0, Vec::len);

                    if !out.is_empty() && out.len() + more > TOGETHER {
                        break;
                    }

                    put_file(&mut out, file.as_deref());
                }

                Ok(out)
            }
            Ask::Write(path, bytes) => {
                let (folder, name) = path.split_once('/').ok_or(SyncError::Damaged)?;
                let store = state.store()?;
                let plain = store.open_bytes(name, &bytes).ok_or(SyncError::Damaged)?;

                // Under a name that is its own, and never in this computer's place.
                if match folder {
                    "objects" => store.name_of(&plain) != name,
                    _ => name == state.device,
                } {
                    return Err(SyncError::Damaged);
                }

                put(&root.join(&path), &bytes)?;

                if folder == "devices" {
                    if phone.device != name {
                        self.note(id, |phone| name.clone_into(&mut phone.device))?;
                    }

                    (self.heard)(Heard::Wrote);
                }

                Ok(Vec::new())
            }
            Ask::Leave => {
                remove(&self.notes_file, id)?;

                if !phone.device.is_empty() {
                    forget(&self.notes_file, &phone.device)?;
                }

                Ok(Vec::new())
            }
        }
    }

    fn note(&self, id: &str, edit: impl FnOnce(&mut Phone)) -> io::Result<()> {
        change(&self.notes_file, |book| {
            if let Some(phone) = book.phones.iter_mut().find(|phone| phone.id == id) {
                edit(phone);
            }
        })
    }
}

/// The files of a folder: name, size, and when it was changed.
fn rows(folder: &Path) -> io::Result<Vec<(String, u64, u64)>> {
    let files = match fs::read_dir(folder) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        files => files?,
    };

    Ok(files
        .flatten()
        .filter_map(|file| {
            let name = file.file_name().into_string().ok()?;
            let meta = file.metadata().ok()?;
            let changed = meta
                .modified()
                .ok()?
                .duration_since(SystemTime::UNIX_EPOCH)
                .ok()?;

            (is_plain(&name) && meta.is_file()).then(|| {
                let changed = u64::try_from(changed.as_millis()).unwrap_or(0);

                (name, meta.len(), changed)
            })
        })
        .collect())
}

// region:    --- Tests

#[cfg(test)]
#[path = "serve_tests.rs"]
mod tests;

// endregion: --- Tests
