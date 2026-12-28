//! Finding the other devices on the same network, and calling them.
//!
//! * A question goes to everybody on the network, with a mark that only a device with one of the
//!   keys can make and answer. Others see that somebody uses Aujar Link, not who.
//! * Whoever has something new calls the others at once, and now and then all the same.
//! * Only addresses of a home or work network are listened to.
//! * While the door is open ([`Service::open_door`], or [`Service::invite`] with a code to scan), a new
//!   device may come in: [`crate::pair`].
//! * A phone that is called wakes up, which takes its battery. While nothing is new it is called seldom,
//!   and calls seldom itself while nobody looks at it ([`Service::rest`]).

use crate::{
    LinkError, PORT, Result,
    channel::{CODE_CALLS, Channel, KNOWN_CALLS, UNKNOWN_CALLS, is_over},
    exchange::{Device, Files},
    keyed,
    keys::{Identity, Key, to_32},
    members::{Chain, Kind},
    pair::{Invite, Pairing, card_of},
    plain_name, random,
};
use std::{
    collections::BTreeMap,
    io::Read,
    net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream, UdpSocket},
    sync::{
        Arc, Condvar, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};

/// Ports that are tried and asked, in case one is taken.
const PORTS: u16 = 4;
/// How long the door is open, and how long the digits can be compared.
pub const OPEN: Duration = Duration::from_secs(120);
/// A caller has to say who it is within this time, ...
const FIRST: Duration = Duration::from_secs(5);
/// ... and one that says nothing for longer is gone.
const IDLE: Duration = Duration::from_secs(60);
/// On the same network an answer takes milliseconds.
const REACH: Duration = Duration::from_millis(700);
/// A phone may have to wake its Wi-Fi first.
const CALLED: Duration = Duration::from_millis(2500);
const LISTEN: Duration = Duration::from_millis(500);
/// Calls at once.
const CALLS: usize = 32;
/// Call the others although nothing is new here: they may have come back.
const AGAIN: Duration = Duration::from_secs(20);
/// The same for a phone, and for a phone itself that nobody looks at.
const SELDOM: Duration = Duration::from_secs(300);
/// Addresses remembered for a device.
const PLACES: usize = 3;

const FIND: &[u8; 4] = b"AJL?";
const HERE: &[u8; 4] = b"AJL!";
const DOORS: &[u8; 4] = b"AJL+";
const DOOR: &[u8; 4] = b"AJL=";
const ONCE: usize = 16;
const MARK: usize = 32;

fn hold<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// An address of a network at home or at work, never one on the internet.
fn is_near(from: SocketAddr) -> bool {
    matches!(from.ip(), IpAddr::V4(address)
        if address.is_private() || address.is_link_local() || address.is_loopback())
}

// ---- Letting a device in -------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PairState {
    /// Nobody has called yet, or the other one has not answered.
    Waiting,
    /// Both screens show these digits: a person has to compare them.
    Compare {
        digits: String,
        name: String,
    },
    /// A phone that has read the code on this screen: may it come in?
    Allow {
        name: String,
    },
    /// It was said here that they are the same; the other screen has not. Without digits: a
    /// computer that was scanned asks its user now.
    Agreed {
        digits: String,
        name: String,
    },
    Done {
        name: String,
    },
    Failed(String),
}

impl PairState {
    pub fn is_over(&self) -> bool {
        matches!(self, Self::Done { .. } | Self::Failed(_))
    }
}

struct Asked {
    state: PairState,
    same: Option<bool>,
    /// Nobody can come any more after this.
    until: Instant,
}

/// What a window holds while a device comes in.
#[derive(Clone)]
pub struct Handle(Arc<Mutex<Asked>>);

impl Handle {
    fn new() -> Self {
        Self(Arc::new(Mutex::new(Asked {
            state: PairState::Waiting,
            same: None,
            until: Instant::now() + OPEN,
        })))
    }

    pub fn state(&self) -> PairState {
        let asked = hold(&self.0);

        // A code that lets nobody in any more does not stay on the screen.
        if asked.state == PairState::Waiting && Instant::now() >= asked.until {
            return PairState::Failed(
                "Nobody came within two minutes. Please start again".to_owned(),
            );
        }

        asked.state.clone()
    }

    /// The digits are the same on both screens, or they are not, or nobody wants it any more.
    pub fn answer(&self, same: bool) {
        hold(&self.0).same.get_or_insert(same);
    }

    fn set(&self, state: PairState) {
        hold(&self.0).state = state;
    }

    fn end(&self, result: Result<String>) {
        self.set(match result {
            Ok(name) => PairState::Done { name },
            Err(error) if is_over(&error) => {
                PairState::Failed("The other device is gone, or was stopped there".to_owned())
            }
            Err(error) => PairState::Failed(error.to_string()),
        });
    }

    /// Wait until a person has compared.
    fn compare<S>(&self, pairing: &Pairing<S>, until: Instant) -> Result<()> {
        let name = pairing.other.name.clone();

        self.ask(
            PairState::Compare {
                digits: pairing.digits.clone(),
                name: name.clone(),
            },
            PairState::Agreed {
                digits: pairing.digits.clone(),
                name,
            },
            until,
        )
    }

    /// Show `question` until a person has answered, and `then` when it was a yes.
    fn ask(&self, question: PairState, then: PairState, until: Instant) -> Result<()> {
        self.set(question);

        while Instant::now() < until {
            let same = hold(&self.0).same;

            match same {
                Some(true) => {
                    self.set(then);
                    return Ok(());
                }
                Some(false) => break,
                None => std::thread::sleep(Duration::from_millis(50)),
            }
        }

        Err(LinkError::Refused)
    }
}

/// A computer that lets a device in now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Door {
    pub name: String,
    pub at: SocketAddr,
}

/// The computers on this network whose door is open.
pub fn doors() -> Result<Vec<Door>> {
    let once: [u8; ONCE] = random()?;
    let mut doors: Vec<Door> = Vec::new();

    ask_all(&[&DOORS[..], &once].concat(), PORT, |from, answer| {
        let Some((port, name)) = answer
            .strip_prefix(DOOR)
            .and_then(|rest| rest.strip_prefix(&once))
            .and_then(<[u8]>::split_first_chunk::<2>)
        else {
            return;
        };
        let door = Door {
            name: plain_name(&String::from_utf8_lossy(name)),
            at: SocketAddr::new(from.ip(), u16::from_be_bytes(*port)),
        };

        // One computer answers on each of its networks.
        if doors
            .iter()
            .all(|known| known.name != door.name || known.at.port() != door.at.port())
        {
            doors.push(door);
        }
    })?;
    Ok(doors)
}

/// Come in at the computer `at`, whose door is open. When both have agreed, `keep` gets the keys
/// of this device and the list it is in, and
/// has written them down when it gives back. `then` gets what the others have, however long it takes: the
/// other device does not wait for it.
pub fn enter(
    at: SocketAddr,
    name: &str,
    kind: Kind,
    keep: impl FnOnce(Identity, Chain) -> Result<()> + Send + 'static,
    then: impl FnOnce() -> Result<()> + Send + 'static,
) -> Handle {
    let handle = Handle::new();
    let asked = handle.clone();
    let name = name.to_owned();

    std::thread::spawn(move || {
        let result = (|| {
            let until = Instant::now() + OPEN;
            let me = Identity::new()?;
            let stream = TcpStream::connect_timeout(&at, FIRST)?;

            set_up(&stream, FIRST)?;

            let channel = Channel::meet(stream, Some(UNKNOWN_CALLS))?;
            let pairing = Pairing::join(channel, card_of(&me, &name, kind))?;
            let other = pairing.other.name.clone();

            asked.compare(&pairing, until)?;
            // Until somebody has compared on the other screen too.
            pairing.stream().set_read_timeout(Some(OPEN + FIRST))?;

            let mine = me.clone();

            pairing.enter(&me, |chain| keep(mine, chain))?;
            then()?;
            Ok(other)
        })();

        asked.end(result);
    });
    handle
}

/// Come in at the computer whose code was scanned. Its user is asked; `keep` and `then` are
/// those of [`enter`].
pub fn enter_with(
    invite: Invite,
    name: &str,
    kind: Kind,
    keep: impl FnOnce(Identity, Chain) -> Result<()> + Send + 'static,
    then: impl FnOnce() -> Result<()> + Send + 'static,
) -> Handle {
    let handle = Handle::new();
    let asked = handle.clone();
    let name = name.to_owned();

    std::thread::spawn(move || {
        let result = (|| {
            let me = Identity::new()?;
            let stream = invite
                .at
                .iter()
                .find_map(|at| TcpStream::connect_timeout(&(*at, invite.port).into(), CALLED).ok())
                .ok_or(LinkError::NotReached)?;

            set_up(&stream, FIRST)?;

            let stop = stream.try_clone()?;
            let pairing = (|| {
                let channel = Channel::meet(stream, Some(CODE_CALLS))?;
                let mut pairing = Pairing::join(channel, card_of(&me, &name, kind))?;

                pairing.prove(&invite, true)?;
                Ok(pairing)
            })()
            // It hangs up on who does not know the code that it shows now.
            .map_err(|error: LinkError| {
                if is_over(&error) {
                    LinkError::WrongCode
                } else {
                    error
                }
            })?;
            let other = pairing.other.name.clone();

            asked.set(PairState::Agreed {
                digits: String::new(),
                name: other.clone(),
            });
            pairing.stream().set_read_timeout(Some(OPEN + FIRST))?;

            // Whoever does not want it any more here hangs up, which ends the wait.
            let left = Arc::new(AtomicBool::new(false));
            let watch = std::thread::spawn({
                let (asked, left) = (asked.clone(), Arc::clone(&left));

                move || {
                    while !left.load(Ordering::Relaxed) {
                        if hold(&asked.0).same == Some(false) {
                            let _ = stop.shutdown(std::net::Shutdown::Both);
                            return;
                        }

                        std::thread::sleep(Duration::from_millis(100));
                    }
                }
            });
            let mine = me.clone();
            let entered = pairing.enter(&me, |chain| keep(mine, chain));

            left.store(true, Ordering::Relaxed);
            let _ = watch.join();
            entered?;
            then()?;
            Ok(other)
        })();

        asked.end(result);
    });
    handle
}

fn set_up(stream: &TcpStream, wait: Duration) -> Result<()> {
    stream.set_nodelay(true)?;
    stream.set_read_timeout(Some(wait))?;
    stream.set_write_timeout(Some(IDLE))?;
    Ok(())
}

// ---- Finding -------------------------------------------------------------------------------

/// Send `question` to everybody on all networks here, and hand over the answers.
fn ask_all(question: &[u8], port: u16, mut heard: impl FnMut(SocketAddr, &[u8])) -> Result<()> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))?;
    let mut to = vec![Ipv4Addr::BROADCAST, Ipv4Addr::LOCALHOST];

    for network in if_addrs::get_if_addrs().unwrap_or_default() {
        if let if_addrs::IfAddr::V4(address) = network.addr
            && let Some(all) = address.broadcast
            && !to.contains(&all)
        {
            to.push(all);
        }
    }

    socket.set_broadcast(true)?;

    for address in to {
        for port in port..port.saturating_add(PORTS) {
            // One without a network says so; the others may work.
            let _ = socket.send_to(question, (address, port));
        }
    }

    let until = Instant::now() + LISTEN;
    let mut packet = [0; 512];

    while let Some(left) = until
        .checked_duration_since(Instant::now())
        .filter(|left| !left.is_zero())
    {
        socket.set_read_timeout(Some(left))?;

        match socket.recv_from(&mut packet) {
            Ok((length, from)) if is_near(from) => heard(from, &packet[..length]),
            // Windows says here that a port is closed.
            Ok(_) | Err(_) => {}
        }
    }

    Ok(())
}

fn question(key: &Key, once: &[u8; ONCE]) -> Vec<u8> {
    [&FIND[..], once, &keyed(&key.0, &[b"find", once])].concat()
}

fn here(key: &Key, once: &[u8; ONCE], id: &str, port: u16) -> [u8; MARK] {
    keyed(&key.0, &[b"here", once, id.as_bytes(), &port.to_be_bytes()])
}

// ---- The service ---------------------------------------------------------------------------

/// What happened, for who runs the sync and for the windows. Said on a thread of the network.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// Something arrived.
    Got,
    /// Who belongs, or how it stands with one of them, is not what it was.
    Changed,
    /// This device was removed by another one.
    Removed,
}

/// A device may come in.
#[derive(Clone)]
struct Opened {
    handle: Handle,
    until: Instant,
    /// Only one that has read this.
    invite: Option<Invite>,
}

impl Opened {
    fn is_open(&self) -> bool {
        self.until > Instant::now()
    }
}

struct Shared<F> {
    device: Device<F>,
    port: u16,
    stop: AtomicBool,
    calls: AtomicUsize,
    door: Mutex<Option<Opened>>,
    /// Somebody wants it to be looked whether something is new.
    poked: Mutex<bool>,
    /// The others are to be called, whether something is new or not.
    soon: AtomicBool,
    /// Nobody looks at this device.
    rests: AtomicBool,
    /// When a phone was called last, by its id.
    woken: Mutex<BTreeMap<String, Instant>>,
    wake: Condvar,
    /// Why it does not work with a device, by its id.
    troubles: Mutex<BTreeMap<String, String>>,
    /// The keys of the list with this hash: getting them takes a while.
    keys: Mutex<(String, Vec<Key>)>,
    event: Box<dyn Fn(Event) + Send + Sync>,
}

/// Runs until it is dropped.
pub struct Service<F: Files + 'static> {
    shared: Arc<Shared<F>>,
    threads: Vec<JoinHandle<()>>,
}

impl<F: Files + 'static> Service<F> {
    pub fn start(device: Device<F>, event: impl Fn(Event) + Send + Sync + 'static) -> Result<Self> {
        let mut found = Err(std::io::ErrorKind::AddrInUse.into());

        for port in PORT..PORT + PORTS {
            // Both or none: the others ask where they call.
            found = TcpListener::bind((Ipv4Addr::UNSPECIFIED, port)).and_then(|listener| {
                Ok((
                    listener,
                    UdpSocket::bind((Ipv4Addr::UNSPECIFIED, port))?,
                    port,
                ))
            });

            if found.is_ok() {
                break;
            }
        }

        let (listener, socket, port) = found?;
        let shared = Arc::new(Shared {
            device,
            port,
            stop: AtomicBool::new(false),
            calls: AtomicUsize::new(0),
            door: Mutex::new(None),
            poked: Mutex::new(true),
            soon: AtomicBool::new(false),
            rests: AtomicBool::new(false),
            woken: Mutex::new(BTreeMap::new()),
            wake: Condvar::new(),
            troubles: Mutex::new(BTreeMap::new()),
            keys: Mutex::new((String::new(), Vec::new())),
            event: Box::new(event),
        });
        let threads = vec![
            std::thread::spawn({
                let shared = Arc::clone(&shared);

                move || shared.listen(&listener)
            }),
            std::thread::spawn({
                let shared = Arc::clone(&shared);

                move || shared.be_found(&socket)
            }),
            std::thread::spawn({
                let shared = Arc::clone(&shared);

                move || shared.keep_calling()
            }),
        ];

        Ok(Self { shared, threads })
    }

    pub fn port(&self) -> u16 {
        self.shared.port
    }

    pub fn device(&self) -> &Device<F> {
        &self.shared.device
    }

    /// Something may be new here: look, and call the others.
    pub fn poke(&self) {
        *hold(&self.shared.poked) = true;
        self.shared.wake.notify_all();
    }

    /// Call the others soon, also when nothing is new here: there is a network again, or somebody looks.
    pub fn hurry(&self) {
        self.shared.hurry();
    }

    /// Nobody looks at this device, or somebody does again. While it rests it calls seldom when nothing
    /// is new; the others still reach it.
    pub fn rest(&self, rests: bool) {
        self.shared.rests.store(rests, Ordering::Relaxed);

        if !rests {
            self.hurry();
        }
    }

    /// Call the others now, once, and wait for it.
    pub fn call_all(&self) {
        self.shared.round(false);
    }

    /// Why it does not work with the device `id`.
    pub fn trouble(&self, id: &str) -> Option<String> {
        hold(&self.shared.troubles).get(id).cloned()
    }

    /// Let one device in, within [`OPEN`].
    pub fn open_door(&self) -> Result<Handle> {
        self.open(None)
    }

    /// Let one phone in that scans the code of the invitation, within [`OPEN`]. `at` are the addresses of this
    /// computer.
    pub fn invite(&self, at: Vec<Ipv4Addr>) -> Result<(Handle, Invite)> {
        let invite = Invite::new(at, self.shared.port)?;

        Ok((self.open(Some(invite.clone()))?, invite))
    }

    fn open(&self, invite: Option<Invite>) -> Result<Handle> {
        if !self.shared.device.book().may_change() {
            return Err(LinkError::NotAllowed);
        }

        let handle = Handle::new();
        let until = hold(&handle.0).until;
        let before = hold(&self.shared.door).replace(Opened {
            handle: handle.clone(),
            until,
            invite,
        });

        if let Some(before) = before {
            before.handle.answer(false);
        }

        Ok(handle)
    }

    pub fn close_door(&self) {
        if let Some(door) = hold(&self.shared.door).take() {
            door.handle.answer(false);
        }
    }
}

impl<F: Files + 'static> Drop for Service<F> {
    fn drop(&mut self) {
        let here = SocketAddr::from((Ipv4Addr::LOCALHOST, self.shared.port));

        self.close_door();
        self.shared.stop.store(true, Ordering::Relaxed);
        self.poke();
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

impl<F: Files + 'static> Shared<F> {
    fn stopped(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }

    fn keys(&self) -> Vec<Key> {
        let mut known = hold(&self.keys);
        let book = self.device.book();
        let hash = book.chain.hash();

        // One that takes itself off the list still tells the others.
        if known.0 != hash
            && let Ok(keys) = book.keys()
        {
            *known = (hash, keys);
        }

        known.1.clone()
    }

    fn listen(self: &Arc<Self>, listener: &TcpListener) {
        while !self.stopped() {
            let Ok((stream, from)) = listener.accept() else {
                // Too many open files, or the like.
                std::thread::sleep(Duration::from_millis(200));
                continue;
            };

            if self.stopped() || !is_near(from) || self.calls.load(Ordering::Relaxed) >= CALLS {
                continue;
            }

            // Only here: no two calls begin at once.
            self.calls.fetch_add(1, Ordering::Relaxed);

            let shared = Arc::clone(self);

            std::thread::spawn(move || {
                let _ = shared.serve(stream, from);

                shared.calls.fetch_sub(1, Ordering::Relaxed);
            });
        }
    }

    fn serve(&self, mut stream: TcpStream, from: SocketAddr) -> Result<()> {
        let mut kind = [0; 4];

        set_up(&stream, FIRST)?;
        stream.read_exact(&mut kind)?;

        match &kind {
            KNOWN_CALLS => {
                let me = self.device.book().me.clone();
                let mut channel = Channel::answer(stream, &me)?;
                let caller = self.id_of(&channel.other);

                if caller.is_some() {
                    channel.stream().set_read_timeout(Some(IDLE))?;
                }

                let talked = self.device.answer(&mut channel);

                self.came_of(caller.as_deref(), from.ip(), None, talked)
            }
            UNKNOWN_CALLS => {
                // The first who comes: while it is there, nobody else.
                let Some(door) =
                    hold(&self.door).take_if(|door| door.invite.is_none() && door.is_open())
                else {
                    return Ok(());
                };
                let let_in = || {
                    let pairing = Pairing::host(Channel::meet(stream, None)?, self.card())?;

                    door.handle.compare(&pairing, door.until)?;
                    self.let_in(pairing)
                };

                door.handle.end(let_in());
                Ok(())
            }
            CODE_CALLS => {
                let Some((door, invite)) = hold(&self.door)
                    .clone()
                    .filter(Opened::is_open)
                    .and_then(|door| Some((door.clone(), door.invite?)))
                else {
                    return Ok(());
                };
                let mut pairing = Pairing::host(Channel::meet(stream, None)?, self.card())?;

                // Who does not know it does not close the door for who does.
                pairing.prove(&invite, false)?;

                // Not twice, and only while it is shown.
                let is_first = hold(&self.door)
                    .take_if(|now| now.invite.as_ref() == Some(&invite))
                    .is_some();

                if !is_first {
                    return Ok(());
                }

                let let_in = || {
                    // A code never lets in one that could change who belongs.
                    if pairing.other.kind != Kind::Phone {
                        return Err(LinkError::NotAllowed);
                    }

                    let name = pairing.other.name.clone();

                    door.handle.ask(
                        PairState::Allow { name: name.clone() },
                        PairState::Agreed {
                            digits: String::new(),
                            name,
                        },
                        door.until,
                    )?;
                    self.let_in(pairing)
                };

                door.handle.end(let_in());
                Ok(())
            }
            _ => Ok(()),
        }
    }

    fn card(&self) -> crate::members::Member {
        let book = self.device.book();

        card_of(&book.me, &book.name, book.kind)
    }

    /// The person has said yes.
    fn let_in(&self, pairing: Pairing<TcpStream>) -> Result<String> {
        let other = pairing.other.clone();

        self.device.change(|book| book.add(other.clone()))?;

        let chain = self.device.book().chain.clone();

        pairing.stream().set_read_timeout(Some(OPEN + FIRST))?;

        // Somebody said no on the other screen, or it was switched off.
        if let Err(error) = pairing.let_in(&chain) {
            self.device.change(|book| book.remove(&other.id()))?;
            return Err(error);
        }

        (self.event)(Event::Changed);
        Ok(other.name)
    }

    fn id_of(&self, call: &str) -> Option<String> {
        self.device
            .book()
            .chain
            .members()
            .iter()
            .find(|member| member.public.call == call)
            .map(crate::members::Member::id)
    }

    /// Tell devices that know a key where this one is.
    fn be_found(&self, socket: &UdpSocket) {
        let mut packet = [0; 128];

        while !self.stopped() {
            let Ok((length, from)) = socket.recv_from(&mut packet) else {
                std::thread::sleep(Duration::from_millis(50));
                continue;
            };

            if is_near(from)
                && let Some(answer) = self.answer_to(&packet[..length])
            {
                let _ = socket.send_to(&answer, from);
            }
        }
    }

    fn answer_to(&self, asked: &[u8]) -> Option<Vec<u8>> {
        let port = self.port.to_be_bytes();

        if let Some(once) = asked.strip_prefix(DOORS) {
            let once: &[u8; ONCE] = once.try_into().ok()?;
            let open = hold(&self.door)
                .as_ref()
                .is_some_and(|door| door.invite.is_none() && door.is_open());

            return open
                .then(|| [&DOOR[..], once, &port, self.device.book().name.as_bytes()].concat());
        }

        let (once, mark) = asked.strip_prefix(FIND)?.split_first_chunk::<ONCE>()?;
        let key = self
            .keys()
            .into_iter()
            .find(|key| keyed(&key.0, &[b"find", once])[..] == *mark)?;
        let id = self.device.book().id();

        Some([&HERE[..], &port, &here(&key, once, &id, self.port)].concat())
    }

    fn keep_calling(&self) {
        let mut last: Option<Instant> = None;

        while !self.stopped() {
            // A failed write is tried again with the next look.
            let new = self.device.sign().unwrap_or(false);
            let new = self.soon.swap(false, Ordering::Relaxed) || new;
            let pause = if self.rests.load(Ordering::Relaxed) {
                SELDOM
            } else {
                AGAIN
            };

            if new || last.is_none_or(|last| last.elapsed() >= pause) {
                self.round(!new);
                last = Some(Instant::now());
            }

            let mut poked = hold(&self.poked);

            if !*poked {
                poked = self
                    .wake
                    .wait_timeout(poked, pause)
                    .unwrap_or_else(PoisonError::into_inner)
                    .0;
            }

            *poked = false;
        }
    }

    fn hurry(&self) {
        self.soon.store(true, Ordering::Relaxed);
        *hold(&self.poked) = true;
        self.wake.notify_all();
    }

    /// Whether to leave the phone `id` asleep: nothing is new, and it was called a while ago.
    fn may_sleep(&self, id: &str) -> bool {
        hold(&self.woken)
            .get(id)
            .is_some_and(|last| last.elapsed() < SELDOM)
    }

    /// Call every other device that is there. `idle`: nothing is new, it is only to see.
    fn round(&self, idle: bool) {
        let others: Vec<(String, [u8; 32], Vec<SocketAddr>)> = {
            let book = self.device.book();

            if book.removed.is_some() {
                return;
            }

            book.others()
                .filter_map(|member| {
                    let id = member.id();

                    if member.kind == Kind::Phone {
                        if idle && self.may_sleep(&id) {
                            return None;
                        }

                        hold(&self.woken).insert(id.clone(), Instant::now());
                    }

                    let at = book.peers.get(&id).map_or_else(Vec::new, |p| p.at.clone());

                    Some((id, to_32(&member.public.call)?, at))
                })
                .collect()
        };

        if others.is_empty() {
            return;
        }

        let found = self.find(&others.iter().map(|(id, ..)| id.clone()).collect::<Vec<_>>());

        for (id, key, mut places) in others {
            if self.stopped() {
                return;
            }

            if let Some(at) = found.get(&id) {
                places.retain(|place| place != at);
                places.insert(0, *at);
            }

            let me = self.device.book().me.clone();

            for at in places {
                let Ok(stream) = TcpStream::connect_timeout(&at, REACH) else {
                    continue;
                };
                let talked = set_up(&stream, IDLE)
                    .and_then(|()| Channel::call(stream, &me, &key))
                    .and_then(|mut channel| self.device.call(&mut channel));
                // Another device has this address now.
                let gone = matches!(&talked, Err(error) if is_over(error));

                let _ = self.came_of(Some(&id), at.ip(), Some(at.port()), talked);

                if !gone {
                    break;
                }
            }
        }
    }

    fn find(&self, ids: &[String]) -> BTreeMap<String, SocketAddr> {
        let mut found = BTreeMap::new();

        if let (Some(key), Ok(once)) = (self.keys().pop(), random::<ONCE>()) {
            let _ = ask_all(&question(&key, &once), PORT, |from, answer| {
                let Some((port, mark)) = answer
                    .strip_prefix(HERE)
                    .and_then(<[u8]>::split_first_chunk::<2>)
                else {
                    return;
                };
                let port = u16::from_be_bytes(*port);

                if let Some(id) = ids
                    .iter()
                    .find(|id| here(&key, &once, id, port)[..] == *mark)
                {
                    found
                        .entry(id.clone())
                        .or_insert_with(|| SocketAddr::new(from.ip(), port));
                }
            });
        }

        found
    }

    /// Write down what came of a conversation, and tell.
    fn came_of(
        &self,
        id: Option<&str>,
        from: IpAddr,
        port: Option<u16>,
        talked: Result<crate::exchange::Talked>,
    ) -> Result<()> {
        match talked {
            Ok(talked) => {
                hold(&self.troubles).remove(&talked.id);

                if let Some(port) = port {
                    let at = SocketAddr::new(from, port);
                    let mut book = self.device.book();
                    let peer = book.peers.entry(talked.id.clone()).or_default();

                    if peer.at.first() != Some(&at) {
                        peer.at.retain(|place| *place != at);
                        peer.at.insert(0, at);
                        peer.at.truncate(PLACES);
                        book.save()?;
                    }
                }

                if talked.got {
                    (self.event)(Event::Got);
                }

                (self.event)(Event::Changed);

                // The others may not have heard of it. A phone passes on what it got at once: there it is only
                // put together, and signed as new, when somebody opens the app.
                let passes_on = {
                    let book = self.device.book();

                    book.kind == Kind::Phone && book.others().count() > 1
                };

                if talked.list || talked.got && passes_on {
                    self.hurry();
                }

                Ok(())
            }
            Err(LinkError::Removed) => {
                // Also said of a stranger that calls: only when it is about this device.
                if self.device.book().removed.is_some() {
                    (self.event)(Event::Removed);
                }

                Err(LinkError::Removed)
            }
            Err(error) => {
                if let Some(id) = id
                    && !is_over(&error)
                {
                    let text = error.to_string();
                    let before = hold(&self.troubles).insert(id.to_owned(), text.clone());

                    if before.as_ref() != Some(&text) {
                        (self.event)(Event::Changed);
                    }
                } else if matches!(error, LinkError::Conflict) {
                    (self.event)(Event::Changed);
                }

                Err(error)
            }
        }
    }
}

// region:    --- Tests

#[cfg(test)]
#[path = "net_tests.rs"]
mod tests;

// endregion: --- Tests
