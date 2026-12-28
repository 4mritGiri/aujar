use super::*;
use crate::notes::{
    Note, Notes, files,
    sync::{Gone, Report, VaultHere, devices, phone::Phone, run, start_with},
};
use aujar_link::{
    book::Book,
    channel::Channel,
    exchange::{Device, Talked},
    keys::Identity,
    members::{Kind, Member},
};
use std::{
    io::Read,
    net::{TcpListener, TcpStream},
};

/// A computer with everything it has on its disk.
struct Computer {
    dir: tempfile::TempDir,
    name: String,
    link: Option<Device<Kept>>,
    is_phone: bool,
}

impl Computer {
    fn bare(name: &str) -> Self {
        Self {
            dir: tempfile::tempdir().unwrap(),
            name: name.to_owned(),
            link: None,
            is_phone: false,
        }
    }

    fn phone(name: &str) -> Self {
        Self {
            is_phone: true,
            ..Self::bare(name)
        }
    }

    /// The notes of a phone, as its page opens them.
    fn page(&self) -> Phone {
        let (key, copy) = (fs::read(self.path("key")), fs::read(self.path("copy")));

        match key {
            Ok(key) => Phone::open_again(&[], &key, &self.name, copy.ok().as_deref()).unwrap(),
            Err(_) => Phone::open_again(&[], &self.keys(), &self.name, None).unwrap(),
        }
    }

    fn keep(&self, page: &Phone) {
        fs::write(self.path("key"), page.key().unwrap()).unwrap();
        fs::write(self.path("copy"), page.keep().unwrap()).unwrap();
    }

    fn keys(&self) -> Vec<u8> {
        let keys = self.link().book().keys().unwrap();

        keys.iter().flat_map(|key| key.0).collect()
    }

    /// What `store.js` does. Whether nothing had to be done.
    fn sync_page(&self, now: u64) -> bool {
        let kept = &self.link().files;
        let mut page = self.page();
        let before = self.texts();

        page.set_keys(&self.keys()).unwrap();
        page.look_again();

        let names = |folder: &str| list(&self.path("link").join(folder)).unwrap();
        let give = |page: &mut Phone, path: String| {
            if let Ok(bytes) = fs::read(self.path("link").join(&path)) {
                page.hand_over(&path, bytes);
            }
        };

        let parted = format!("{PARTED}/{}", page.device());

        give(&mut page, parted);

        for name in names("devices") {
            give(&mut page, format!("devices/{name}"));
        }

        let mut asked = HashSet::new();

        loop {
            let mut wanted = page.take_in(false).unwrap();

            wanted.retain(|path| asked.insert(path.clone()));

            if wanted.is_empty() {
                break;
            }

            for path in wanted {
                give(&mut page, path);
            }
        }

        page.take_in(true).unwrap();

        let out = page.outgoing(&names("objects"), now).unwrap();

        self.keep(&page);

        for write in &out {
            kept.write(&write.path, &write.bytes).unwrap();
        }

        page.sent();
        self.keep(&page);
        out.is_empty() && self.texts() == before
    }

    fn first(name: &str) -> Self {
        let mut one = Self::bare(name);
        let book = Book::found(&one.path("link.json"), name, first_key(&one.file())).unwrap();

        one.go(book);
        one
    }

    fn path(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }

    fn file(&self) -> PathBuf {
        self.path("notes.json")
    }

    fn kept(&self) -> Kept {
        if self.is_phone {
            Kept::phone(&self.path("link"))
        } else {
            Kept::new(&self.file(), &self.path("link"))
        }
    }

    fn go(&mut self, book: Book) {
        let folder = self.path("link");

        if self.is_phone {
            self.link = Some(Device::new(book, self.kept()).unwrap());
            return;
        }

        start(&self.file(), &folder, &book.keys().unwrap(), &self.name).unwrap();
        self.link = Some(Device::new(book, self.kept()).unwrap());
    }

    fn joins(&mut self, host: &Self) {
        let me = Identity::new().unwrap();
        let kind = if self.is_phone {
            Kind::Phone
        } else {
            Kind::Computer
        };

        host.link()
            .change(|book| book.add(Member::new(&me, &self.name, kind)))
            .unwrap();

        let chain = host.link().book().chain.clone();
        let book = Book::joined(&self.path("link.json"), me, &self.name, kind, chain).unwrap();

        self.go(book);
    }

    fn link(&self) -> &Device<Kept> {
        self.link.as_ref().unwrap()
    }

    fn notes(&self) -> Notes {
        Notes::open(&self.file()).unwrap()
    }

    fn add(&self, text: &str, now: u64) -> String {
        let note = Note {
            text: text.to_owned(),
            ..Note::default()
        };

        if self.is_phone {
            let mut page = self.page();
            let id = page.add(note, now).unwrap();

            self.keep(&page);
            return id;
        }

        self.notes().add(note, now).unwrap()
    }

    fn write(&self, id: &str, text: &str, now: u64) {
        if self.is_phone {
            let mut page = self.page();

            assert!(page.edit(id, Some(now), |note| note.text = text.to_owned()));
            self.keep(&page);
            return;
        }

        self.notes()
            .rewrite(id, now, false, |note| note.text = text.to_owned())
            .unwrap();
    }

    /// Every note, with its id.
    fn all(&self) -> Vec<(String, String)> {
        let of = |note: &Note| (note.id.clone(), note.text.clone());

        if self.is_phone {
            self.page().notes().into_iter().map(of).collect()
        } else {
            self.notes().all().iter().map(of).collect()
        }
    }

    /// Whether nothing had to be done.
    fn rests(&self, now: u64) -> bool {
        if self.is_phone {
            self.sync_page(now)
        } else {
            self.sync(now) == Report::default()
        }
    }

    fn sync(&self, now: u64) -> Report {
        let vault = self.path("vault");
        let here = VaultHere {
            path: &vault,
            key: None,
        };

        run(&self.file(), here, now, Gone::Ask).unwrap()
    }

    fn texts(&self) -> Vec<String> {
        let mut texts: Vec<String> = self.all().into_iter().map(|(_, text)| text).collect();

        texts.sort();
        texts
    }

    /// All that is on its disk, elsewhere.
    fn backup(&self) -> tempfile::TempDir {
        let to = tempfile::tempdir().unwrap();

        copy(self.dir.path(), to.path());
        to
    }

    fn put_back(&mut self, from: &Path) {
        self.link = None;
        fs::remove_dir_all(self.dir.path()).unwrap();
        copy(from, self.dir.path());

        let book = Book::open(&self.path("link.json")).unwrap().unwrap();

        self.link = Some(Device::new(book, self.kept()).unwrap());

        // The folder is written down with its whole path; it is the same one.
        if !self.is_phone {
            assert_eq!(super::super::folder(&self.file()), Some(self.path("link")));
        }
    }
}

fn copy(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();

    for file in fs::read_dir(from).unwrap() {
        let file = file.unwrap();
        let to = to.join(file.file_name());

        if file.file_type().unwrap().is_dir() {
            copy(&file.path(), &to);
        } else {
            fs::copy(file.path(), to).unwrap();
        }
    }
}

fn talk(from: &Computer, to: &Computer) -> aujar_link::Result<(Talked, Talked)> {
    let id = to.link().book().id();

    // It has not heard of that one yet, and so would not call it.
    if from.link().book().chain.member(&id).is_none() {
        return talk(to, from).map(|(there, here)| (here, there));
    }

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let here = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    let mut there = listener.accept().unwrap().0;
    let key = unhex(&to.link().book().me.public().call)
        .unwrap()
        .try_into()
        .unwrap();

    std::thread::scope(|scope| {
        let answers = scope.spawn(move || {
            there.read_exact(&mut [0; 4])?;

            let me = to.link().book().me.clone();

            to.link().answer(&mut Channel::answer(there, &me)?)
        });
        let me = from.link().book().me.clone();
        let called =
            Channel::call(here, &me, &key).and_then(|mut channel| from.link().call(&mut channel));
        let answered = answers.join().unwrap();

        Ok((called?, answered?))
    })
}

fn meet(a: &Computer, b: &Computer) {
    talk(a, b).unwrap();
}

/// Everybody syncs and meets everybody, until nothing happens any more.
fn settle(all: &[&Computer], now: u64) {
    for _ in 0..12 {
        let mut quiet = true;

        for one in all {
            quiet &= one.rests(now);
        }

        for (at, a) in all.iter().enumerate() {
            for b in &all[at + 1..] {
                let (here, there) = talk(a, b).unwrap();

                quiet &= !here.got && !there.got;
            }
        }

        if quiet {
            for one in all {
                assert_eq!(one.texts(), all[0].texts());
            }

            return;
        }
    }

    panic!("it does not come to rest");
}

#[test]
fn notes_and_pictures_go_over_link_and_are_passed_on() {
    let a = Computer::first("Laptop");
    let mut b = Computer::bare("Desk");
    let mut c = Computer::bare("Old");
    let picture = files::keep(&a.file(), "a.png", b"a picture").unwrap();

    b.joins(&a);
    c.joins(&a);
    a.add(&format!("![]({picture})"), 1);
    b.add("from the desk", 1);
    a.sync(1);
    b.sync(1);
    meet(&a, &b);
    b.sync(2);

    // A and C never meet.
    meet(&b, &c);
    c.sync(2);
    assert_eq!(c.texts().len(), 2);
    assert_eq!(
        fs::read(files::find(&c.file(), &picture).unwrap()).unwrap(),
        b"a picture"
    );
    settle(&[&a, &b, &c], 3);
    assert_eq!(devices(&a.file()).unwrap().len(), 3);
}

#[test]
fn a_folder_that_was_synced_goes_on_over_link_without_a_copy() {
    let cloud = tempfile::tempdir().unwrap();
    let mut both = [Computer::bare("Laptop"), Computer::bare("Desk")];

    for one in &both {
        start_with(
            &one.file(),
            cloud.path(),
            "a long password",
            &one.name,
            QUICK,
        )
        .unwrap();
    }

    let id = both[0].add("one\ntwo\nthree", 1);

    for now in 1..4 {
        both[0].sync(now);
        both[1].sync(now);
    }

    // Changed on both after the last sync over the folder.
    both[0].write(&id, "ONE\ntwo\nthree", 5);
    both[1].write(&id, "one\ntwo\nTHREE", 5);

    let book = Book::found(
        &both[0].path("link.json"),
        "Laptop",
        first_key(&both[0].file()),
    )
    .unwrap();

    both[0].go(book);

    let [a, b] = &mut both;

    b.joins(a);
    settle(&[a, b], 6);
    assert_eq!(a.texts(), ["ONE\ntwo\nTHREE"]);
    // The folder of before is as it was.
    assert!(cloud.path().join(NAME).join("key").is_file());
    assert_eq!(
        list(&cloud.path().join(NAME).join("devices"))
            .unwrap()
            .len(),
        2
    );
}

#[test]
fn the_same_notes_from_elsewhere_do_not_come_twice() {
    let a = Computer::first("Laptop");
    let mut b = Computer::bare("Desk");

    for one in [&a, &b] {
        one.add("imported", 1);
    }

    a.sync(1);
    b.joins(&a);
    // As the app does it: first what is there, then the notes.
    meet(&b, &a);
    settle(&[&a, &b], 2);
    assert_eq!(a.texts(), ["imported"]);
}

#[test]
fn a_removed_computer_reads_nothing_that_comes_later() {
    let a = Computer::first("Laptop");
    let mut b = Computer::bare("Desk");
    let mut lost = Computer::bare("Lost");

    b.joins(&a);
    lost.joins(&a);
    a.add("before", 1);
    settle(&[&a, &b, &lost], 1);

    let id = lost.link().book().id();
    let before = lost.link().files.state().unwrap().store().unwrap();

    a.link().change(|book| book.remove(&id)).unwrap();
    a.add("after", 2);
    settle(&[&a, &b], 2);
    assert_eq!(b.texts(), ["after", "before"]);
    assert!(talk(&lost, &a).is_err());
    assert!(lost.link().book().removed.is_some());
    assert_eq!(lost.texts(), ["before"]);

    // Even with all the files: what is new is closed to it, and what is old is not.
    let folder = a.path("link").join(NAME).join("objects");
    let (mut opens, mut closed) = (0, 0);

    for name in list(&folder).unwrap() {
        match before.open_bytes(&name, &fs::read(folder.join(&name)).unwrap()) {
            Some(plain) => {
                assert!(!String::from_utf8_lossy(&plain).contains("after"));
                opens += 1;
            }
            None => closed += 1,
        }
    }

    assert!(opens > 0 && closed > 0);

    // Another one still comes in, and reads all of it.
    let mut new = Computer::bare("New");

    new.joins(&b);
    settle(&[&a, &b, &new], 3);
    assert_eq!(new.texts(), ["after", "before"]);
}

#[test]
fn a_phone_syncs_and_carries_what_others_wrote_while_its_page_is_closed() {
    let a = Computer::first("Laptop");
    let mut b = Computer::bare("Desk");
    let mut phone = Computer::phone("Pixel 8");
    let picture = files::keep(&a.file(), "a.png", b"a picture").unwrap();

    b.joins(&a);
    phone.joins(&a);
    meet(&b, &a);

    let id = a.add(&format!("one\n![]({picture})"), 1);

    a.sync(1);
    // The two computers never meet, and nobody opens the notes on the phone.
    meet(&phone, &a);
    meet(&phone, &b);
    b.sync(2);
    assert_eq!(b.texts(), a.texts());
    assert!(phone.texts().is_empty());

    phone.sync_page(3);
    assert_eq!(phone.texts(), a.texts());

    // The picture is on the phone, and can be read.
    let page = phone.page();
    let sealed = fs::read(
        phone
            .path("link")
            .join(page.picture_file(&picture).unwrap()),
    );

    assert_eq!(
        page.picture(&picture, &sealed.unwrap()).unwrap(),
        b"a picture"
    );

    phone.write(&id, "changed on the phone", 4);
    phone.sync_page(4);
    settle(&[&a, &b, &phone], 5);
    assert_eq!(a.texts(), ["changed on the phone"]);
}

#[test]
fn a_phone_goes_on_with_the_new_key_when_a_device_was_removed() {
    let a = Computer::first("Laptop");
    let mut phone = Computer::phone("Pixel 8");
    let mut lost = Computer::phone("Lost");

    phone.joins(&a);
    lost.joins(&a);
    a.add("before", 1);
    settle(&[&a, &phone, &lost], 1);

    let id = lost.link().book().id();
    let old = phone.page().key().unwrap();

    a.link().change(|book| book.remove(&id)).unwrap();
    a.add("after", 2);
    phone.add("written before it heard", 2);
    settle(&[&a, &phone], 3);
    assert_eq!(
        phone.texts(),
        ["after", "before", "written before it heard"]
    );
    assert_eq!(phone.page().key().unwrap().len(), old.len() + 32);
    assert!(talk(&a, &lost).is_err());
    assert_eq!(lost.texts(), ["before"]);

    // Its copy is closed to the old key.
    let copy = fs::read(phone.path("copy")).unwrap();

    assert!(
        Phone::open_again(&[], &old, "x", Some(&copy))
            .unwrap()
            .notes()
            .is_empty()
    );

    // Keys of other notes are not taken.
    let mut page = phone.page();

    assert!(page.set_keys(&[7; 32]).is_err());
    assert!(page.set_keys(&[7; 31]).is_err());
    assert!(page.set_keys(&[]).is_err());
    assert_eq!(page.notes().len(), 3);
}

#[test]
fn a_phone_that_used_the_folder_goes_on_over_link_without_a_copy() {
    let cloud = tempfile::tempdir().unwrap();
    let mut a = Computer::bare("Laptop");

    start_with(&a.file(), cloud.path(), "a long password", "Laptop", QUICK).unwrap();

    let id = a.add("one\ntwo\nthree", 1);

    a.sync(1);

    let folder = cloud.path().join(NAME);
    let key = fs::read(folder.join("key")).unwrap();
    let mut page = Phone::open(&key, "a long password", "Pixel 8", None).unwrap();

    for name in list(&folder.join("devices")).unwrap() {
        let path = format!("devices/{name}");

        page.hand_over(&path, fs::read(folder.join(&path)).unwrap());
    }

    for path in page.take_in(false).unwrap() {
        page.hand_over(&path, fs::read(folder.join(&path)).unwrap());
    }

    page.take_in(true).unwrap();
    assert_eq!(page.notes().len(), 1);

    // Both write after the last sync over the folder.
    a.write(&id, "ONE\ntwo\nthree", 5);
    assert!(page.edit(&id, Some(5), |note| note.text = "one\ntwo\nTHREE".into()));

    let book = Book::found(&a.path("link.json"), "Laptop", first_key(&a.file())).unwrap();
    let mut phone = Computer::phone("Pixel 8");
    let before = page.device().to_owned();

    a.go(book);
    phone.joins(&a);
    page.set_keys(&phone.keys()).unwrap();
    page.move_to_link().unwrap();
    assert_ne!(page.device(), before);
    phone.keep(&page);
    settle(&[&a, &phone], 6);
    assert_eq!(a.texts(), ["ONE\ntwo\nTHREE"]);
}

#[test]
fn a_phone_writes_only_its_files_and_tidies_up() {
    let a = Computer::first("Laptop");
    let mut phone = Computer::phone("Pixel 8");

    phone.joins(&a);
    a.add("one", 1);
    settle(&[&a, &phone], 1);

    let kept = &phone.link().files;

    for path in [
        "own",
        "devices/../own",
        "parted/0123456789abcdef",
        "../x",
        "",
    ] {
        assert!(kept.write(path, b"x").is_err(), "{path}");
    }

    let objects = phone.path("link").join("objects");
    let there = list(&objects).unwrap();
    let (old, new) = ("0123456789abcdef", "fedcba9876543210");
    let long_ago = std::time::SystemTime::now() - std::time::Duration::from_secs(KEEP + 60);

    for name in [old, new] {
        kept.write(&format!("objects/{name}"), b"x").unwrap();
    }

    for name in there.iter().map(String::as_str).chain([old]) {
        let file = fs::File::options()
            .write(true)
            .open(objects.join(name))
            .unwrap();

        file.set_modified(long_ago).unwrap();
    }

    kept.tidy().unwrap();

    let left = list(&objects).unwrap();

    assert!(there.iter().all(|name| left.contains(name)));
    assert!(left.contains(&new.to_owned()) && !left.contains(&old.to_owned()));
}

#[test]
fn contents_that_are_not_what_they_say_are_not_kept() {
    let a = Computer::first("Laptop");

    a.add("one", 1);
    a.sync(1);

    let kept = &a.link().files;
    let name = list(&a.path("link").join(NAME).join("objects")).unwrap()[0].clone();
    let bytes = kept.content(&name).unwrap();

    assert!(kept.put_content(&name, &bytes).unwrap());
    assert!(!kept.put_content("0123456789abcdef", &bytes).unwrap());
    assert!(!kept.put_content("../../notes.json", &bytes).unwrap());
    assert!(!kept.is_sheet("../sheet", &bytes));
    assert_eq!(kept.content("../../notes"), None);
    kept.put_sheet("../../evil", b"x").unwrap();
    assert!(!a.path("evil").exists());
}

/// A device was put back from a backup, and what was written on it afterwards has the same
/// numbers as what the others know.
#[test]
fn a_backup_that_is_put_back_loses_nothing() {
    let mut a = Computer::first("Laptop");
    let mut b = Computer::bare("Desk");

    b.joins(&a);

    let id = a.add("start", 1);

    settle(&[&a, &b], 1);

    let backup = a.backup();

    a.write(&id, "start\nafter the backup", 2);
    settle(&[&a, &b], 2);
    a.put_back(backup.path());
    a.write(&id, "written later\nstart", 3);
    a.sync(3);
    settle(&[&a, &b], 4);

    let all = a.texts().join("\n");

    assert!(
        all.contains("after the backup") && all.contains("written later"),
        "{all}"
    );
    assert_eq!(a.texts().len(), 1, "{all}");
}

/// Four devices that write, sync, meet and are put back from a backup in any order. In the end
/// all have the same, and every line that anyone still had.
#[test]
fn whatever_happens_all_have_the_same_in_the_end() {
    for round in 0..8_u64 {
        let mut all = vec![Computer::first("A")];

        for name in ["B", "C", "D"] {
            // Every second time the last one is a phone.
            let mut one = if name == "D" && round % 2 == 1 {
                Computer::phone(name)
            } else {
                Computer::bare(name)
            };

            one.joins(&all[0]);
            all.push(one);
        }

        let mut seed = round * 104_729 + 7;
        let mut dice = |most: usize| {
            seed = seed
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (seed >> 33) as usize % most
        };
        let mut backups: Vec<Option<tempfile::TempDir>> = (0..4).map(|_| None).collect();
        let mut lines: BTreeSet<String> = BTreeSet::new();
        let has = |one: &Computer| -> BTreeSet<String> {
            one.texts()
                .iter()
                .flat_map(|text| text.lines().map(str::to_owned).collect::<Vec<_>>())
                .collect()
        };

        for step in 0..70_u64 {
            let who = dice(4);
            let line = format!("line {round} {step}");

            match dice(12) {
                0 => {
                    all[who].add(&line, step);
                    lines.insert(line);
                }
                1..=4 => {
                    let ids = all[who].all();

                    if !ids.is_empty() {
                        let (id, text) = &ids[dice(ids.len())];
                        let mut text: Vec<&str> = text.lines().collect();

                        text.insert(dice(text.len() + 1), &line);
                        all[who].write(id, &text.join("\n"), step);
                        lines.insert(line.clone());
                    }
                }
                5..=7 => {
                    all[who].rests(step);
                }
                8..=9 => {
                    let other = (who + 1 + dice(3)) % 4;

                    meet(&all[who], &all[other]);
                }
                10 => backups[who] = Some(all[who].backup()),
                _ => {
                    if let Some(backup) = backups[who].take() {
                        all[who].put_back(backup.path());
                        // What was only there is gone with it.
                        lines = all.iter().flat_map(has).collect();
                    }
                }
            }
        }

        let all: Vec<&Computer> = all.iter().collect();

        settle(&all, 100);

        let left = has(all[0]);
        let lost: Vec<&String> = lines.difference(&left).collect();

        assert!(lost.is_empty(), "round {round}: {lost:?}");
    }
}
