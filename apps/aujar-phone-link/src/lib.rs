//! Aujar Link on a phone (`docs/adr/0003-aujar-link.md`). The page puts the notes together and shows them;
//! this carries what it wrote to the computers, and brings what they have. It needs no page for that, so
//! the app runs it in the background. `Linked.kt` is the other side of it.
//!
//! Everything is in one folder of the app: the book with the keys of this phone, encrypted with a key that
//! Android keeps in its hardware, and in `files` the encrypted sheets and contents.

#[cfg(target_os = "android")]
mod android;

use aujar_link::{
    LinkError, Result,
    book::Book,
    exchange::Device,
    keys::Key,
    members::Kind,
    net::{self, Event, Handle, PairState, Service},
    pair::Invite,
};
use aujar_vault::notes::sync::linked::Kept;
use std::{
    collections::VecDeque,
    fs, io,
    path::{Path, PathBuf},
    sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError},
    time::{Duration, Instant},
};

/// What happened, until the app asks. The same is not said twice.
type News = Arc<(Mutex<VecDeque<String>>, Condvar)>;

pub struct Phone {
    root: PathBuf,
    lock: Mutex<Key>,
    service: Mutex<Option<Arc<Service<Kept>>>>,
    joining: Mutex<Option<Handle>>,
    news: News,
}

fn hold<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn say(news: &News, what: String) {
    let mut waiting = hold(&news.0);

    if !waiting.contains(&what) {
        waiting.push_back(what);
    }

    news.1.notify_all();
}

fn book_in(root: &Path) -> PathBuf {
    root.join("link.json")
}

/// Where the sheets and contents are.
pub fn files_in(root: &Path) -> PathBuf {
    root.join("files")
}

fn erase(root: &Path) -> io::Result<()> {
    match fs::remove_dir_all(root) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

fn run(root: &Path, book: Book, news: &News) -> Result<Service<Kept>> {
    let device = Device::new(book, Kept::phone(&files_in(root)))?;
    let news = Arc::clone(news);

    Service::start(device, move |event| {
        say(
            &news,
            match event {
                Event::Got => "got",
                Event::Changed => "changed",
                Event::Removed => "removed",
            }
            .to_owned(),
        );
    })
}

impl Phone {
    /// `lock` is what the book is encrypted with.
    pub fn new(root: &Path, lock: Key) -> Self {
        Self {
            root: root.to_owned(),
            lock: Mutex::new(lock),
            service: Mutex::new(None),
            joining: Mutex::new(None),
            news: News::default(),
        }
    }

    /// The one before could not be read any more. What is encrypted with it is of no use.
    pub fn set_lock(&self, lock: Key) {
        if self.service().is_none() {
            *hold(&self.lock) = lock;
        }
    }

    fn service(&self) -> Option<Arc<Service<Kept>>> {
        hold(&self.service).clone()
    }

    fn running(&self) -> Result<Arc<Service<Kept>>> {
        self.service().ok_or(LinkError::Off)
    }

    /// Go on, if this phone belongs to a computer. Whether it does.
    pub fn start(&self) -> Result<bool> {
        let mut service = hold(&self.service);

        if service.is_some() {
            return Ok(true);
        }

        let Some(book) = Book::open_with(&book_in(&self.root), Some(hold(&self.lock).clone()))?
        else {
            return Ok(false);
        };

        // The app ended before it had taken its notes away.
        if book.removed.is_some() {
            say(&self.news, "removed".to_owned());
        }

        let running = Arc::new(run(&self.root, book, &self.news)?);

        *service = Some(Arc::clone(&running));
        drop(service);
        std::thread::spawn(move || {
            // The next time it starts, it is tried again.
            let _ = running.device().files.tidy();
        });
        Ok(true)
    }

    /// Come in at the computer whose code was scanned, and get what it has. Takes until its user has
    /// answered there; `asked <name>` is said when that is asked. Gives the name of the computer. When it does not
    /// work, all is as before.
    pub fn join(&self, code: &str, name: &str) -> Result<String> {
        let invite = Invite::read(code).ok_or(LinkError::WrongCode)?;

        let new = self.root.with_extension("new");

        erase(&new)?;

        let slot = Arc::new(Mutex::new(None));
        let keep = {
            let (root, lock, news, slot) = (
                new.clone(),
                hold(&self.lock).clone(),
                Arc::clone(&self.news),
                Arc::clone(&slot),
            );
            let name = name.to_owned();

            move |me, chain| {
                let book =
                    Book::joined_with(&book_in(&root), Some(lock), me, &name, Kind::Phone, chain)?;

                *hold(&slot) = Some(Arc::new(run(&root, book, &news)?));
                Ok(())
            }
        };
        let get = {
            let slot = Arc::clone(&slot);

            move || {
                if let Some(service) = hold(&slot).as_ref() {
                    service.call_all();
                }

                Ok(())
            }
        };
        let handle = net::enter_with(invite, name, Kind::Phone, keep, get);
        let mut is_asked = false;

        *hold(&self.joining) = Some(handle.clone());

        let ended = loop {
            match handle.state() {
                PairState::Done { name } => break Ok(name),
                PairState::Failed(why) => break Err(LinkError::Said(why)),
                PairState::Agreed { name, .. } if !is_asked => {
                    is_asked = true;
                    say(&self.news, format!("asked {name}"));
                }
                _ => std::thread::sleep(Duration::from_millis(50)),
            }
        };

        *hold(&self.joining) = None;

        let service = hold(&slot).take();

        // Before its folder gets its name, or is gone.
        drop(service);

        match ended {
            Ok(name) => {
                self.leave()?;
                fs::rename(&new, &self.root)?;
                hold(&self.news.0).clear();
                self.start()?;
                Ok(name)
            }
            Err(error) => {
                erase(&new)?;
                Err(error)
            }
        }
    }

    /// Nobody waits for the computer's answer any more.
    pub fn cancel(&self) {
        if let Some(handle) = hold(&self.joining).as_ref() {
            handle.answer(false);
        }
    }

    /// Keep what the page wrote, and send it on.
    pub fn write(&self, path: &str, bytes: &[u8]) -> Result<()> {
        let service = self.running()?;

        service.device().files.write(path, bytes)?;

        // A sheet comes last, after all that it names.
        if path.starts_with("devices/") {
            service.poke();
        }

        Ok(())
    }

    /// What the notes are encrypted with: all keys one after the other, the oldest first.
    pub fn keys(&self) -> Result<zeroize::Zeroizing<Vec<u8>>> {
        let keys = self.running()?.device().book().keys()?;

        Ok(zeroize::Zeroizing::new(
            keys.iter().flat_map(|key| key.0).collect(),
        ))
    }

    /// Who belongs, as JSON for the page; `null` when it is not on.
    pub fn view(&self) -> String {
        let Ok(service) = self.running() else {
            return "null".to_owned();
        };
        let book = service.device().book();
        let me = book.id();
        let devices: Vec<_> = book
            .chain
            .members()
            .iter()
            .map(|member| {
                let id = member.id();

                serde_json::json!({
                    "name": member.name,
                    "phone": member.kind == Kind::Phone,
                    "here": id == me,
                    "seen": book.peers.get(&id).map_or(0, |peer| peer.seen),
                    "trouble": service.trouble(&id),
                })
            })
            .collect();

        serde_json::json!({ "devices": devices }).to_string()
    }

    /// Call the computers now: somebody looks, or there is a network again.
    pub fn hurry(&self) {
        if let Some(service) = self.service() {
            service.hurry();
        }
    }

    /// See [`Service::rest`].
    pub fn rest(&self, rests: bool) {
        if let Some(service) = self.service() {
            service.rest(rests);
        }
    }

    /// Wait for what happens, and say it: `got`, `changed`, `asked <name>`, or `removed <by whom>`. Then all is
    /// gone from here. Nothing when nothing happened for `most`.
    pub fn next(&self, most: Duration) -> Result<String> {
        let until = Instant::now() + most;
        let said = {
            let mut waiting = hold(&self.news.0);

            loop {
                if let Some(said) = waiting.pop_front() {
                    break said;
                }

                let left = until.saturating_duration_since(Instant::now());

                if left.is_zero() {
                    return Ok(String::new());
                }

                waiting = self
                    .news
                    .1
                    .wait_timeout(waiting, left)
                    .unwrap_or_else(PoisonError::into_inner)
                    .0;
            }
        };

        if said != "removed" {
            return Ok(said);
        }

        // Only what the book says counts: it is from a signed list.
        let by = self
            .service()
            .and_then(|service| service.device().book().removed.clone());

        let Some(by) = by else {
            return Ok(String::new());
        };

        self.leave()?;
        Ok(format!("removed {by}"))
    }

    fn stop(&self) {
        let service = hold(&self.service).take();

        // Waits for its threads.
        drop(service);
    }

    /// Forget the computers, the keys, and all notes that are kept here.
    pub fn leave(&self) -> Result<()> {
        self.stop();
        erase(&self.root)?;
        Ok(())
    }
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;
    use aujar_link::net::OPEN;
    use aujar_vault::notes::{
        Note, Notes,
        sync::{
            Gone, VaultHere,
            linked::{self, first_key},
            phone, run,
        },
    };
    use std::{net::Ipv4Addr, thread};

    const LOCK: Key = Key([5; 32]);

    struct Computer {
        dir: tempfile::TempDir,
        link: Service<Kept>,
    }

    impl Computer {
        fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            let (notes, folder) = (dir.path().join("notes.json"), dir.path().join("link"));
            let book =
                Book::found(&dir.path().join("link.json"), "Laptop", first_key(&notes)).unwrap();

            linked::start(&notes, &folder, &book.keys().unwrap(), "Laptop").unwrap();

            let device = Device::new(book, Kept::new(&notes, &folder)).unwrap();

            Self {
                dir,
                link: Service::start(device, |_| ()).unwrap(),
            }
        }

        fn notes(&self) -> Notes {
            Notes::open(&self.dir.path().join("notes.json")).unwrap()
        }

        fn sync(&self) {
            let vault = self.dir.path().join("vault");
            let here = VaultHere {
                path: &vault,
                key: None,
            };

            run(&self.dir.path().join("notes.json"), here, 5, Gone::Ask).unwrap();
            self.link.poke();
        }

        /// Show a code, and say yes to the phone that reads it.
        fn lets_in(&self, phone: &Phone) -> Result<String> {
            let (handle, invite) = self.link.invite(vec![Ipv4Addr::LOCALHOST])?;

            thread::scope(|scope| {
                let joins = scope.spawn(|| phone.join(&invite.code(), "Pixel 8"));
                let until = Instant::now() + OPEN;

                news(phone, "asked Laptop");

                while !matches!(handle.state(), PairState::Allow { .. }) {
                    assert!(Instant::now() < until && !joins.is_finished());
                    thread::sleep(Duration::from_millis(20));
                }

                handle.answer(true);
                joins.join().unwrap()
            })
        }
    }

    /// What the page does with the files.
    fn page(phone: &Phone, page: &mut phone::Phone) {
        let files = files_in(&phone.root);
        let names = |folder: &str| -> Vec<String> {
            fs::read_dir(files.join(folder))
                .into_iter()
                .flatten()
                .map(|file| file.unwrap().file_name().into_string().unwrap())
                .collect()
        };
        let give = |page: &mut phone::Phone, path: String| {
            if let Ok(bytes) = fs::read(files.join(&path)) {
                page.hand_over(&path, bytes);
            }
        };

        page.set_keys(&phone.keys().unwrap()).unwrap();
        page.look_again();

        for name in names("devices") {
            give(page, format!("devices/{name}"));
        }

        for path in page.take_in(false).unwrap() {
            give(page, path);
        }

        page.take_in(true).unwrap();

        for write in page.outgoing(&names("objects"), 5).unwrap() {
            phone.write(&write.path, &write.bytes).unwrap();
        }

        page.sent();
    }

    fn wait_for(what: &str, mut is: impl FnMut() -> bool) {
        let until = Instant::now() + Duration::from_secs(15);

        while !is() {
            assert!(Instant::now() < until, "{what}");
            thread::sleep(Duration::from_millis(20));
        }
    }

    fn news(phone: &Phone, wanted: &str) {
        let until = Instant::now() + Duration::from_secs(15);

        while phone.next(Duration::from_secs(1)).unwrap() != wanted {
            assert!(Instant::now() < until, "{wanted}");
        }
    }

    #[test]
    fn a_phone_comes_in_syncs_starts_again_and_is_removed() {
        let desk = Computer::new();
        let note = |text: &str| Note {
            text: text.to_owned(),
            ..Note::default()
        };
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("link");
        let phone = Phone::new(&root, LOCK);

        assert!(!phone.start().unwrap());
        assert_eq!(phone.view(), "null");
        assert!(phone.join("AUJAR-LINK:1:00", "Pixel 8").is_err());

        desk.notes().add(note("from the desk"), 1).unwrap();
        desk.sync();
        assert_eq!(desk.lets_in(&phone).unwrap(), "Laptop");
        // All of it is here when it has come in.
        let mut open =
            phone::Phone::open_again(&[], &phone.keys().unwrap(), "Pixel 8", None).unwrap();

        page(&phone, &mut open);
        assert_eq!(open.notes().len(), 1);

        open.add(note("from the phone"), 2).unwrap();
        page(&phone, &mut open);
        wait_for("it is on the computer", || {
            desk.sync();
            desk.notes().all().len() == 2
        });

        // The app ended, and begins again without its page.
        drop(phone);

        let phone = Phone::new(&root, LOCK);

        assert!(phone.start().unwrap());
        assert!(Phone::new(&root, Key([6; 32])).start().is_err());
        desk.notes().add(note("while it was closed"), 3).unwrap();
        desk.sync();
        news(&phone, "got");
        page(&phone, &mut open);
        assert_eq!(open.notes().len(), 3);

        let view: serde_json::Value = serde_json::from_str(&phone.view()).unwrap();
        let devices = view["devices"].as_array().unwrap();

        assert_eq!(devices.len(), 2);
        assert!(
            devices
                .iter()
                .any(|one| one["name"] == "Laptop" && one["phone"] == false)
        );
        assert!(
            devices
                .iter()
                .any(|one| one["here"] == true && one["phone"] == true)
        );

        let id = desk.link.device().book().others().next().unwrap().id();

        desk.link.device().change(|book| book.remove(&id)).unwrap();
        desk.link.call_all();
        news(&phone, "removed Laptop");
        assert!(!root.exists());
        assert!(phone.keys().is_err());
        assert!(!phone.start().unwrap());
    }

    #[test]
    fn a_phone_that_waits_can_be_stopped_and_leaves_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("link");
        let phone = Phone::new(&root, LOCK);
        // Somebody listens there and never answers.
        let deaf = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = deaf.local_addr().unwrap().port();
        let code = Invite::new(vec![Ipv4Addr::LOCALHOST], port).unwrap().code();
        let before = Instant::now();

        assert!(phone.join(&code, "Pixel 8").is_err());
        assert!(before.elapsed() < Duration::from_secs(8));
        assert!(!root.exists() && !root.with_extension("new").exists());
        phone.cancel();
        assert_eq!(phone.next(Duration::from_millis(10)).unwrap(), "");
    }
}

// endregion: --- Tests
