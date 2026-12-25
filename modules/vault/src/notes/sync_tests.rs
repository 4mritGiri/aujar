use super::*;
use crate::notes::Check;

const PASSWORD: &str = "a long sync password";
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

    fn sync(&self, now: u64) -> Report {
        run(&self.file(), now, Gone::Ask).unwrap()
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

/// Both saw the other's change before either had put them together.
#[test]
fn both_put_the_same_two_versions_together() {
    let clouds = [tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap()];
    let carry = |from: usize, to: usize, device: &Computer| {
        // The sheet of one computer and all contents, as a slow service would.
        let state = State::load(&device.file()).unwrap();
        let [from, to] = [from, to].map(|at| clouds[at].path().join(NAME));

        for folder in ["objects", "devices"] {
            fs::create_dir_all(to.join(folder)).unwrap();

            for name in list(&from.join(folder)).unwrap() {
                if folder == "objects" || name == state.device {
                    fs::copy(from.join(folder).join(&name), to.join(folder).join(&name)).unwrap();
                }
            }
        }
    };
    let a = Computer::new("Laptop", clouds[0].path());

    fs::create_dir(clouds[1].path().join(NAME)).unwrap();
    fs::copy(
        clouds[0].path().join(NAME).join("key"),
        clouds[1].path().join(NAME).join("key"),
    )
    .unwrap();

    let b = Computer::new("Desk", clouds[1].path());
    let id = a.add("one\ntwo", 1);

    a.sync(1);
    carry(0, 1, &a);
    b.sync(1);
    carry(1, 0, &b);
    assert_eq!(b.text(&id).unwrap(), "one\ntwo");

    a.write(&id, "A\ntwo", 2);
    b.write(&id, "B\ntwo\nthree", 3);
    a.sync(3);
    b.sync(3);
    carry(0, 1, &a);
    carry(1, 0, &b);
    a.sync(4);
    b.sync(4);

    for _ in 0..3 {
        carry(0, 1, &a);
        carry(1, 0, &b);
        a.sync(5);
        b.sync(5);
    }

    assert_eq!(a.texts(), ["A\ntwo", "B\ntwo\nthree"]);
    assert_eq!(a.texts(), b.texts());
    assert_eq!(a.sync(6), Report::default());
    assert_eq!(b.sync(6), Report::default());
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
    assert!(matches!(
        run(&a.file(), 2, Gone::Ask),
        Err(SyncError::NotThere(_))
    ));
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
    assert!(matches!(
        run(&a.file(), 21, Gone::Ask),
        Err(SyncError::ManyGone(12))
    ));
    assert_eq!(b.sync(21), Report::default());
    run(&a.file(), 22, Gone::BringBack).unwrap();
    settle(&[&a, &b], 23);
    assert_eq!(a.notes().all().len(), 13);
    assert_eq!(b.notes().get(&trashed).unwrap().place, Place::Trash);

    // On purpose.
    let ids: Vec<String> = a.notes().all().iter().map(|note| note.id.clone()).collect();

    for id in ids {
        a.notes().remove(&id).unwrap();
    }

    assert!(run(&a.file(), 24, Gone::Ask).is_err());
    run(&a.file(), 24, Gone::Delete).unwrap();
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
    a.sync(6 + KEEP);
    assert_eq!(count(), 1);

    // What is missing is written again.
    let object = list(&cloud.path().join(NAME).join("objects")).unwrap()[0].clone();

    fs::remove_file(cloud.path().join(NAME).join("objects").join(object)).unwrap();
    a.sync(7 + KEEP);
    assert_eq!(count(), 1);
}

/// Many random changes on three computers, seen in any order: all end up the same, and no line
/// that was only ever added is lost.
#[test]
fn any_order_ends_the_same() {
    // The same numbers each time.
    let mut seed = 7_u64;
    let mut random = move |below: u64| {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        (seed >> 33) % below
    };

    for round in 0..12 {
        let cloud = tempfile::tempdir().unwrap();
        let computers = ["A", "B", "C"].map(|name| Computer::new(name, cloud.path()));
        let all: Vec<&Computer> = computers.iter().collect();
        let mut added = Vec::new();

        computers[0].add("start", 1);
        settle(&all, 1);

        for step in 0..40 {
            let now = 10 + step;
            let one = all[random(3) as usize];
            let ids: Vec<String> = one.notes().all().iter().map(|n| n.id.clone()).collect();

            match random(5) {
                0 => {
                    one.sync(now);
                }
                1 => {
                    let line = format!("new {round}-{step}");

                    one.add(&line, now);
                    added.push(line);
                }
                2 => {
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

        settle(&all, 100);

        let texts = all[0].texts().join("\n");

        for line in added {
            assert!(texts.lines().any(|one| one == line), "{line} is lost");
        }
    }
}
