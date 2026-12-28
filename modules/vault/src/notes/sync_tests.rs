use super::*;
use crate::{Item, notes::Check};

const PASSWORD: &str = "a long sync password";
const MASTER: &str = "correct horse battery";
const QUICK: Kdf = Kdf {
    memory_kib: 8,
    passes: 1,
    lanes: 1,
};

/// A computer: its notes and its own copy of the folder, so that nothing travels by itself.
struct Computer {
    dir: tempfile::TempDir,
    cloud: PathBuf,
}

impl Computer {
    fn new(name: &str, cloud: &Path) -> Self {
        let computer = Self {
            dir: tempfile::tempdir().unwrap(),
            cloud: cloud.to_owned(),
        };

        start_with(&computer.file(), cloud, PASSWORD, name, QUICK).unwrap();
        computer
    }

    fn file(&self) -> PathBuf {
        self.dir.path().join("notes.json")
    }

    fn notes(&self) -> Notes {
        Notes::open(&self.file()).unwrap()
    }

    fn vault_file(&self) -> PathBuf {
        self.dir.path().join("vault")
    }

    /// With the vault locked.
    fn run(&self, now: u64, gone: Gone) -> Result<Report> {
        let path = self.vault_file();

        run(
            &self.file(),
            VaultHere {
                path: &path,
                key: None,
            },
            now,
            gone,
        )
    }

    /// With the vault unlocked.
    fn open_sync(&self, now: u64) -> Report {
        let path = self.vault_file();
        let key = Vault::open(&path, MASTER).unwrap().key();

        run(
            &self.file(),
            VaultHere {
                path: &path,
                key: Some(&key),
            },
            now,
            Gone::Ask,
        )
        .unwrap()
    }

    fn vault(&self) -> Vault {
        Vault::open(&self.vault_file(), MASTER).unwrap()
    }

    fn put(&self, item: Item, now: u64) -> String {
        self.vault().put(item, now).unwrap()
    }

    fn entries(&self) -> Vec<(String, String)> {
        self.vault()
            .items()
            .map(|item| (item.title.clone(), item.password.reveal().to_owned()))
            .collect()
    }

    fn sync(&self, now: u64) -> Report {
        self.run(now, Gone::Ask).unwrap()
    }

    fn add(&self, text: &str, now: u64) -> String {
        let note = Note {
            text: text.to_owned(),
            ..Note::default()
        };

        self.notes().add(note, now).unwrap()
    }

    fn write(&self, id: &str, text: &str, now: u64) {
        self.notes()
            .rewrite(id, now, false, |note| note.text = text.to_owned())
            .unwrap();
    }

    fn text(&self, id: &str) -> Option<String> {
        self.notes().get(id).map(|note| note.text.clone())
    }

    fn texts(&self) -> Vec<String> {
        let mut texts: Vec<String> = self.notes().all().iter().map(|n| n.text.clone()).collect();

        texts.sort();
        texts
    }
}

/// Sync all of them until nothing changes any more; it has to end, and all have to be the same.
fn settle(computers: &[&Computer], now: u64) {
    for _ in 0..10 {
        let reports: Vec<Report> = computers.iter().map(|one| one.sync(now)).collect();

        if reports.iter().all(|report| *report == Report::default()) {
            let state = |one: &Computer| {
                let notes = one.notes();
                let mut all = notes.all().to_vec();

                all.sort_by(|a, b| a.id.cmp(&b.id));
                (all, notes.kept.clone(), notes.marks.clone())
            };

            for one in computers {
                assert_eq!(state(one), state(computers[0]));
            }

            return;
        }
    }

    panic!("it does not come to rest");
}

#[test]
fn notes_go_both_ways() {
    let cloud = tempfile::tempdir().unwrap();
    let a = Computer::new("Laptop", cloud.path());
    let id = a.add("one", 1);

    a.sync(1);
    assert!(is_in_use(cloud.path()));

    let b = Computer::new("Desk", cloud.path());
    let own = b.add("two", 2);

    settle(&[&b, &a], 2);
    assert_eq!(a.texts(), ["one", "two"]);

    b.write(&id, "one more", 3);
    a.write(&own, "two more", 3);
    settle(&[&a, &b], 3);
    assert_eq!(a.texts(), ["one more", "two more"]);

    // To the Trash, and deleted for good.
    a.notes().move_to(&id, Place::Trash, 4).unwrap();
    settle(&[&a, &b], 4);
    assert_eq!(b.notes().get(&id).unwrap().place, Place::Trash);
    b.notes().empty_trash().unwrap();
    settle(&[&a, &b], 5);
    assert_eq!(a.texts(), ["two more"]);

    let names: Vec<String> = devices(&a.file())
        .unwrap()
        .into_iter()
        .map(|device| device.name)
        .collect();

    assert_eq!(names, ["Laptop", "Desk"]);
}

#[test]
fn changes_made_apart_come_together_or_stay_beside_each_other() {
    let cloud = tempfile::tempdir().unwrap();
    let (a, b) = (
        Computer::new("Laptop", cloud.path()),
        Computer::new("Desk", cloud.path()),
    );
    let id = a.add("one\ntwo\nthree", 1);

    settle(&[&a, &b], 1);
    a.write(&id, "ONE\ntwo\nthree", 2);
    b.write(&id, "one\ntwo\nthree\nfour", 3);
    settle(&[&a, &b], 3);
    assert_eq!(a.text(&id).unwrap(), "ONE\ntwo\nthree\nfour");
    assert_eq!(a.notes().all().len(), 1);

    // The same line, before either knows of the other.
    a.write(&id, "first\ntwo\nthree\nfour", 4);
    b.write(&id, "1\ntwo\nthree\nfour", 5);
    a.sync(5);

    let report = b.sync(5);

    assert_eq!(report.twice, ["first (from Laptop)"]);
    settle(&[&a, &b], 5);
    assert_eq!(
        a.texts(),
        ["1\ntwo\nthree\nfour", "first\ntwo\nthree\nfour"]
    );
    assert_eq!(a.text(&id).unwrap(), "1\ntwo\nthree\nfour");
}

/// A computer with a folder of its own, for a service that takes its time: [`carry`] brings what
/// it wrote to another one.
fn apart(names: &[&str]) -> Vec<Computer> {
    let mut computers: Vec<Computer> = Vec::new();

    for name in names {
        let cloud = tempfile::tempdir().unwrap().keep();

        if let Some(first) = computers.first() {
            fs::create_dir(cloud.join(NAME)).unwrap();
            fs::copy(
                first.cloud.join(NAME).join("key"),
                cloud.join(NAME).join("key"),
            )
            .unwrap();
        }

        computers.push(Computer::new(name, &cloud));
    }

    computers
}

fn carry(from: &Computer, to: &Computer) {
    let device = State::load(&from.file()).unwrap().device;

    for folder in ["objects", "devices"] {
        let [here, there] = [from, to].map(|one| one.cloud.join(NAME).join(folder));

        fs::create_dir_all(&there).unwrap();

        for name in list(&here).unwrap() {
            if folder == "objects" || name == device {
                fs::copy(here.join(&name), there.join(&name)).unwrap();
            }
        }
    }
}

/// Both saw the other's change before either had put them together.
#[test]
fn both_put_the_same_two_versions_together() {
    for (from_a, from_b, wanted) in [
        ("A\ntwo", "B\ntwo\nthree", &["A\ntwo", "B\ntwo\nthree"][..]),
        // Different lines: one note.
        ("A\ntwo", "one\ntwo\nthree", &["A\ntwo\nthree"][..]),
    ] {
        let computers = apart(&["Laptop", "Desk"]);
        let [a, b] = [&computers[0], &computers[1]];
        let id = a.add("one\ntwo", 1);

        a.sync(1);
        carry(a, b);
        b.sync(1);
        carry(b, a);
        assert_eq!(b.text(&id).unwrap(), "one\ntwo");

        // Many versions each, all of them sent, none seen.
        for now in 2..20 {
            a.write(&id, &format!("{from_a} {now}"), now);
            b.write(&id, &format!("{from_b} {now}"), now);
            a.sync(now);
            b.sync(now);
        }

        a.write(&id, from_a, 20);
        b.write(&id, from_b, 21);

        for now in 21..26 {
            a.sync(now);
            b.sync(now);
            carry(a, b);
            carry(b, a);
        }

        assert_eq!(a.texts(), wanted);
        assert_eq!(a.texts(), b.texts());
        assert_eq!(a.sync(26), Report::default());
        assert_eq!(b.sync(26), Report::default());

        for one in &computers {
            fs::remove_dir_all(&one.cloud).unwrap();
        }
    }
}

#[test]
fn what_is_deleted_here_and_changed_there_stays() {
    let cloud = tempfile::tempdir().unwrap();
    let (a, b) = (
        Computer::new("Laptop", cloud.path()),
        Computer::new("Desk", cloud.path()),
    );
    let id = a.add("one", 1);

    settle(&[&a, &b], 1);
    a.notes().remove(&id).unwrap();
    b.write(&id, "one, still needed", 2);
    settle(&[&a, &b], 2);
    assert_eq!(a.texts(), ["one, still needed"]);
}

#[test]
fn pictures_come_along_and_may_come_later() {
    let cloud = tempfile::tempdir().unwrap();
    let a = Computer::new("Laptop", cloud.path());
    let picture = files::keep(&a.file(), "a.png", b"a picture").unwrap();
    let id = a.add(&format!("![]({picture})"), 1);

    a.sync(1);

    let b = Computer::new("Desk", cloud.path());
    let object = State::load(&a.file()).unwrap().sheet.files[&picture].clone();
    let object = cloud.path().join(NAME).join("objects").join(object);
    let away = cloud.path().join("away");

    fs::rename(&object, &away).unwrap();

    let report = b.sync(2);

    assert_eq!((report.received, report.waiting), (1, 1));
    assert!(b.text(&id).is_some());
    fs::rename(&away, &object).unwrap();
    assert_eq!(b.sync(3).waiting, 0);
    assert_eq!(
        fs::read(files::find(&b.file(), &picture).unwrap()).unwrap(),
        b"a picture"
    );
    settle(&[&a, &b], 4);
}

#[test]
fn the_shelf_of_a_note_comes_along_with_its_files() {
    use crate::notes::Clip;

    let cloud = tempfile::tempdir().unwrap();
    let (a, b) = (
        Computer::new("Laptop", cloud.path()),
        Computer::new("Desk", cloud.path()),
    );
    let version = |of: &Computer| State::load(&of.file()).unwrap().sheet.version;
    let id = a.add("a trip", 1);

    settle(&[&a, &b], 1);
    // An Aujar without shelves can go on.
    assert_eq!((version(&a), version(&b)), (PLAIN, PLAIN));

    let file = files::keep(&a.file(), "map.pdf", b"a map").unwrap();
    let map = Clip::file(&file, "map.pdf", "~/Downloads", 2).unwrap();
    let words = Clip::text("a hotel", "https://example.com", 3)
        .unwrap()
        .unwrap();

    a.notes()
        .edit(&id, None, |note| note.gathered.push(map.clone()))
        .unwrap();
    b.notes()
        .edit(&id, None, |note| note.gathered.push(words.clone()))
        .unwrap();
    settle(&[&a, &b], 4);

    for computer in [&a, &b] {
        assert_eq!(
            computer.notes().get(&id).unwrap().gathered,
            [map.clone(), words.clone()]
        );
        // Otherwise an older one would take it for a shelf that was cleared.
        assert_eq!(version(computer), VERSION);
    }

    let there = files::find(&b.file(), &file).unwrap();

    assert_eq!(fs::read(there).unwrap(), b"a map");

    b.notes()
        .edit(&id, None, |note| note.gathered.clear())
        .unwrap();
    settle(&[&a, &b], 5);
    assert!(a.notes().get(&id).unwrap().gathered.is_empty());
    assert_eq!(version(&a), PLAIN);
}

#[test]
fn nothing_in_the_folder_can_be_read() {
    let cloud = tempfile::tempdir().unwrap();
    let a = Computer::new("Laptop", cloud.path());

    a.notes().add_folder("Private plans").unwrap();
    a.add("my secret words", 1);
    a.sync(1);

    let mut folders = vec![cloud.path().to_owned()];
    let mut count = 0;

    while let Some(folder) = folders.pop() {
        for file in fs::read_dir(folder).unwrap().flatten() {
            if file.path().is_dir() {
                folders.push(file.path());
                continue;
            }

            let bytes = String::from_utf8_lossy(&fs::read(file.path()).unwrap()).into_owned();

            count += 1;

            for word in ["secret", "Private", "Laptop"] {
                assert!(!bytes.contains(word), "{word} in {:?}", file.path());
            }
        }
    }

    assert_eq!(count, 4, "the key, a sheet, a note and the folders");

    let other = tempfile::tempdir().unwrap();
    let file = other.path().join("notes.json");

    assert!(matches!(
        start_with(&file, cloud.path(), "another password", "x", QUICK),
        Err(SyncError::WrongPassword)
    ));
    assert!(folder(&file).is_none());

    // A changed file is not believed.
    let object = list(&cloud.path().join(NAME).join("objects")).unwrap()[0].clone();
    let path = cloud.path().join(NAME).join("objects").join(&object);
    let mut bytes = fs::read(&path).unwrap();

    bytes[40] ^= 1;
    fs::write(&path, bytes).unwrap();

    let store = State::load(&a.file()).unwrap().store().unwrap();

    assert!(store.read_object(&object).is_none());
}

#[test]
fn a_folder_that_is_not_there_changes_nothing() {
    let cloud = tempfile::tempdir().unwrap();
    let a = Computer::new("Laptop", cloud.path());

    a.add("one", 1);
    a.sync(1);
    fs::rename(cloud.path().join(NAME), cloud.path().join("gone")).unwrap();
    assert!(matches!(a.run(2, Gone::Ask), Err(SyncError::NotThere(_))));
    assert!(!cloud.path().join(NAME).exists());
    assert_eq!(a.texts(), ["one"]);

    // Half of it has arrived on a new computer.
    let half = cloud.path().join(NAME);

    fs::create_dir_all(half.join("objects")).unwrap();
    assert!(matches!(
        start_with(&a.file(), cloud.path(), PASSWORD, "x", QUICK),
        Err(SyncError::Incomplete)
    ));
}

#[test]
fn lost_notes_are_not_deleted_everywhere() {
    let cloud = tempfile::tempdir().unwrap();
    let (a, b) = (
        Computer::new("Laptop", cloud.path()),
        Computer::new("Desk", cloud.path()),
    );

    for at in 0..12 {
        a.add(&format!("note {at}"), at);
    }

    let trashed = a.add("in the Trash", 13);

    a.notes().move_to(&trashed, Place::Trash, 14).unwrap();
    settle(&[&a, &b], 20);
    fs::remove_file(a.file()).unwrap();
    assert!(matches!(a.run(21, Gone::Ask), Err(SyncError::ManyGone(12))));
    assert_eq!(b.sync(21), Report::default());
    a.run(22, Gone::BringBack).unwrap();
    settle(&[&a, &b], 23);
    assert_eq!(a.notes().all().len(), 13);
    assert_eq!(b.notes().get(&trashed).unwrap().place, Place::Trash);

    // On purpose.
    let ids: Vec<String> = a.notes().all().iter().map(|note| note.id.clone()).collect();

    for id in ids {
        a.notes().remove(&id).unwrap();
    }

    assert!(a.run(24, Gone::Ask).is_err());
    a.run(24, Gone::Delete).unwrap();
    settle(&[&a, &b], 25);
    assert!(b.notes().all().is_empty());
}

#[test]
fn a_copied_computer_gets_a_name_of_its_own() {
    let cloud = tempfile::tempdir().unwrap();
    let a = Computer::new("Laptop", cloud.path());
    let id = a.add("one", 1);

    a.sync(1);

    // Everything copied to a second computer.
    let b = Computer {
        dir: tempfile::tempdir().unwrap(),
        cloud: a.cloud.clone(),
    };

    for name in ["notes.json", "sync.json"] {
        fs::copy(a.dir.path().join(name), b.dir.path().join(name)).unwrap();
    }

    a.write(&id, "one\nfrom a", 2);
    b.write(&id, "from b\none", 3);
    a.sync(3);
    settle(&[&b, &a], 3);
    assert_eq!(a.text(&id).unwrap(), "from b\none\nfrom a");
    assert_eq!(devices(&b.file()).unwrap().len(), 2);
}

#[test]
fn the_same_import_on_two_computers_is_not_doubled() {
    let cloud = tempfile::tempdir().unwrap();
    let a = Computer::new("Laptop", cloud.path());
    let imported = |text: &str| Note {
        text: text.to_owned(),
        created: 5,
        updated: 6,
        checks: vec![Check::default()],
        ..Note::default()
    };
    let import = |one: &Computer| {
        one.notes()
            .import(vec![imported("one"), imported("two")])
            .unwrap();
    };

    import(&a);
    a.sync(7);

    let b = Computer::new("Desk", cloud.path());

    import(&b);
    b.add("mine", 8);
    settle(&[&b, &a], 8);
    assert_eq!(a.texts(), ["mine", "one", "two"]);
}

#[test]
fn folders_and_what_is_set_for_them_come_along() {
    let cloud = tempfile::tempdir().unwrap();
    let (a, b) = (
        Computer::new("Laptop", cloud.path()),
        Computer::new("Desk", cloud.path()),
    );

    a.notes().add_folder("Work").unwrap();
    b.notes().add_folder("Home").unwrap();
    settle(&[&a, &b], 1);
    assert_eq!(a.notes().folders(), ["Home", "Work"]);
    a.notes().pin_folder("Home", true).unwrap();
    b.notes().trash_folder("Work", 2).unwrap();
    b.notes().lock_folder("Home", true).unwrap();
    settle(&[&a, &b], 2);
    assert_eq!(a.notes().folders(), ["Home"]);
    assert!(b.notes().is_pinned("Home") && a.notes().has_lock("Home"));
}

#[test]
fn old_contents_go_after_a_while() {
    let cloud = tempfile::tempdir().unwrap();
    let a = Computer::new("Laptop", cloud.path());
    let id = a.add("one", 1);
    let count = || {
        list(&cloud.path().join(NAME).join("objects"))
            .unwrap()
            .len()
    };

    a.sync(1);

    for at in 2..6 {
        a.write(&id, &format!("text {at}"), at);
        a.sync(at);
    }

    assert_eq!(count(), 5);
    // One is not changed any more; the versions it was made from are remembered for a while.
    for at in 6..20 {
        a.write(&id, &format!("text {at}"), at);
        a.sync(at);
    }

    a.sync(20 + KEEP);
    assert_eq!(count(), 1 + PAST);

    // What is missing is written again.
    let state = State::load(&a.file()).unwrap();
    let object = state.sheet.notes[&id].object.clone().unwrap();

    fs::remove_file(cloud.path().join(NAME).join("objects").join(object)).unwrap();
    a.sync(21 + KEEP);
    assert_eq!(count(), PAST + 1);
}

/// Many random changes on three computers, with a folder that brings them in any order: all end up
/// the same, and no line that was only ever added is lost.
#[test]
fn any_order_ends_the_same() {
    // The same numbers each time.
    let mut seed = 7_u64;
    let mut random = move |below: u64| {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        (seed >> 33) % below
    };

    for round in 0..12 {
        let computers = apart(&["A", "B", "C"]);
        let everywhere = |now: u64| {
            let mut quiet = true;

            for one in &computers {
                quiet &= one.sync(now) == Report::default();

                for other in &computers {
                    if other.cloud != one.cloud {
                        carry(one, other);
                    }
                }
            }

            quiet
        };
        let mut added = Vec::new();

        computers[0].add("start", 1);
        everywhere(1);
        everywhere(1);

        for step in 0..60 {
            let now = 10 + step;
            let one = &computers[random(3) as usize];
            let ids: Vec<String> = one.notes().all().iter().map(|n| n.id.clone()).collect();

            match random(7) {
                0 | 1 => {
                    one.sync(now);
                }
                2 | 3 => {
                    let other = &computers[random(3) as usize];

                    if other.cloud != one.cloud {
                        carry(one, other);
                    }
                }
                4 => {
                    let line = format!("new {round}-{step}");

                    one.add(&line, now);
                    added.push(line);
                }
                5 => {
                    let id = &ids[random(ids.len() as u64) as usize];
                    let folder = format!("F{}", random(3));

                    one.notes().file_under(id, &folder).unwrap();
                }
                _ => {
                    let id = &ids[random(ids.len() as u64) as usize];
                    let line = format!("line {round}-{step}");
                    let text = one.text(id).unwrap();

                    if random(2) == 0 {
                        one.write(id, &format!("{text}\n{line}"), now);
                    } else {
                        one.write(id, &format!("{line}\n{text}"), now);
                    }

                    added.push(line);
                }
            }
        }

        assert!((0..12).any(|_| everywhere(100)), "it does not come to rest");

        let all = |one: &Computer| {
            let mut all = one.notes().all().to_vec();

            all.sort_by(|a, b| a.id.cmp(&b.id));
            all
        };

        assert_eq!(all(&computers[0]), all(&computers[1]));
        assert_eq!(all(&computers[0]), all(&computers[2]));

        let texts = computers[0].texts().join("\n");

        for line in added {
            let times = texts.lines().filter(|one| *one == line).count();

            assert_eq!(times, 1, "{line}");
        }

        // Only added lines: always one note, never a second version.
        assert!(
            !all(&computers[0])
                .iter()
                .any(|note| note.title.contains("(from"))
        );

        for one in &computers {
            fs::remove_dir_all(&one.cloud).unwrap();
        }
    }
}

fn login(title: &str, password: &str) -> Item {
    Item {
        title: title.to_owned(),
        password: Secret::new(password),
        ..Item::default()
    }
}

fn pairs(entries: &[(&str, &str)]) -> Vec<(String, String)> {
    entries
        .iter()
        .map(|(title, password)| ((*title).to_owned(), (*password).to_owned()))
        .collect()
}

/// Two computers with one vault in common.
fn with_vaults(cloud: &Path) -> (Computer, Computer, String) {
    let (a, b) = (Computer::new("Laptop", cloud), Computer::new("Desk", cloud));

    Vault::create_with(&a.vault_file(), MASTER, QUICK).unwrap();

    let id = a.put(login("Mail", "one"), 1);

    set_vault(&a.file(), true).unwrap();
    a.sync(1);
    // Not asked for there: it stays away.
    b.sync(1);
    assert!(!b.vault_file().exists());
    set_vault(&b.file(), true).unwrap();
    assert!(b.sync(2).vault_changed);
    a.sync(2);
    (a, b, id)
}

#[test]
fn the_vault_goes_along_while_it_is_locked() {
    let cloud = tempfile::tempdir().unwrap();
    let (a, b, id) = with_vaults(cloud.path());

    assert_eq!(b.entries(), pairs(&[("Mail", "one")]));

    let item = Item {
        id,
        ..login("Mail", "two")
    };

    b.put(item, 3);
    b.sync(3);
    assert!(a.sync(3).vault_changed);
    assert_eq!(a.entries(), pairs(&[("Mail", "two")]));

    // A new master password too.
    a.vault()
        .change_password("another master password")
        .unwrap();
    a.sync(4);
    b.sync(4);
    assert!(Vault::open(&b.vault_file(), "another master password").is_ok());
    settle(&[&a, &b], 5);

    // A vault that is gone from one computer is not deleted anywhere.
    fs::remove_file(b.vault_file()).unwrap();
    b.sync(6);
    a.sync(6);
    assert!(a.vault_file().exists() && b.vault_file().exists());
}

#[test]
fn two_changed_vaults_wait_for_the_key_and_come_together() {
    let cloud = tempfile::tempdir().unwrap();
    let (a, b, id) = with_vaults(cloud.path());
    let with = |password: &str, username: &str| Item {
        id: id.clone(),
        username: username.to_owned(),
        ..login("Mail", password)
    };

    a.put(with("from a", ""), 3);
    a.put(login("Bank", "b"), 3);
    b.put(with("from b", "sita"), 4);
    a.sync(4);

    let report = b.sync(4);

    assert_eq!(report.vault_waits, Some(VaultWaits::Unlock));
    assert_eq!(b.entries(), pairs(&[("Mail", "from b")]));

    // Both do it, before either knows of the other's.
    a.sync(5);
    assert!(a.open_sync(5).vault_changed);
    b.open_sync(5);

    for now in 6..9 {
        a.open_sync(now);
        b.open_sync(now);
    }

    assert_eq!(a.entries(), pairs(&[("Bank", "b"), ("Mail", "from b")]));
    assert_eq!(a.entries(), b.entries());
    assert_eq!(
        fs::read(a.vault_file()).unwrap(),
        fs::read(b.vault_file()).unwrap()
    );
    settle(&[&a, &b], 9);

    // The password that lost can still be found.
    let vault = a.vault();
    let mail = vault.get(&id).unwrap();

    assert_eq!(mail.username, "sita");
    assert!(
        mail.old_passwords
            .iter()
            .any(|old| old.password.reveal() == "from a")
    );
}

#[test]
fn two_private_texts_are_both_kept() {
    let cloud = tempfile::tempdir().unwrap();
    let (a, b, id) = with_vaults(cloud.path());
    let with = |notes: &str| Item {
        id: id.clone(),
        notes: Secret::new(notes),
        ..login("Mail", "one")
    };

    a.put(with("text a"), 3);
    b.put(with("text b"), 4);

    for now in 5..9 {
        a.open_sync(now);
        b.open_sync(now);
    }

    assert_eq!(
        a.entries(),
        pairs(&[("Mail", "one"), ("Mail (other version)", "one")])
    );
    assert_eq!(a.entries(), b.entries());

    // Deleted for good here, unchanged there.
    a.vault().remove(&id).unwrap();
    b.put(login("New", "n"), 10);

    for now in 11..14 {
        a.open_sync(now);
        b.open_sync(now);
    }

    assert_eq!(
        b.entries(),
        pairs(&[("Mail (other version)", "one"), ("New", "n")])
    );
}

#[test]
fn two_vaults_made_apart_become_one_with_the_password_of_the_other() {
    let cloud = tempfile::tempdir().unwrap();
    let (a, _, _) = with_vaults(cloud.path());
    let c = Computer::new("Old", cloud.path());
    let (mut own, _) = Vault::create_with(&c.vault_file(), "the password of c", QUICK).unwrap();

    own.put(login("Mail", "one"), 1).unwrap();
    own.put(login("Only here", "c"), 1).unwrap();
    set_vault(&c.file(), true).unwrap();
    assert_eq!(c.sync(5).vault_waits, Some(VaultWaits::Other));
    assert!(matches!(
        join_vaults(&c.file(), &c.vault_file(), &own.key(), "wrong password"),
        Err(SyncError::Vault(VaultError::WrongPassword))
    ));
    assert!(Vault::open(&c.vault_file(), "the password of c").is_ok());

    let joined = join_vaults(&c.file(), &c.vault_file(), &own.key(), MASTER).unwrap();

    assert_eq!(joined.items().count(), 2, "Mail is there once");
    settle(&[&c, &a], 6);
    assert_eq!(a.entries(), pairs(&[("Mail", "one"), ("Only here", "c")]));
}

#[test]
fn a_code_connects_in_place_of_the_password() {
    let cloud = tempfile::tempdir().unwrap();
    let a = Computer::new("Laptop", cloud.path());

    a.add("one", 1);
    a.sync(1);

    let code = code(&a.file()).unwrap();
    let join = |cloud: &Path, code: &str| {
        let dir = tempfile::tempdir().unwrap();
        let started = start_with(&dir.path().join("notes.json"), cloud, code, "x", QUICK);

        started.map(|()| dir)
    };
    let typed = format!(" {} ", code.reveal().to_lowercase());

    for code in [code.reveal(), typed.as_str()] {
        assert!(join(cloud.path(), code).is_ok());
    }

    // One letter off, half of it, or for another folder.
    let mut off = code.reveal().to_owned();
    let last = off.remove(CODE.len());

    off.insert(CODE.len(), if last == 'A' { 'B' } else { 'A' });

    let other = tempfile::tempdir().unwrap();

    assert!(matches!(
        join(other.path(), code.reveal()),
        Err(SyncError::WrongCode)
    ));
    Computer::new("Other", other.path());

    for (cloud, code) in [
        (cloud.path(), off.as_str()),
        (cloud.path(), &code.reveal()[..40]),
        (other.path(), code.reveal()),
    ] {
        assert!(matches!(join(cloud, code), Err(SyncError::WrongCode)));
    }
}
