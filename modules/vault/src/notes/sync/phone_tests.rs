use super::*;
use crate::notes::{
    Notes,
    sync::{Clock, VaultHere, compare, run, start_with},
};
use std::{fs, path::Path};

const PASSWORD: &str = "a long sync password";

struct Computer(tempfile::TempDir);

impl Computer {
    fn new(cloud: &Path) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let quick = crate::vault::Kdf {
            memory_kib: 8,
            passes: 1,
            lanes: 1,
        };

        start_with(
            &dir.path().join("notes.json"),
            cloud,
            PASSWORD,
            "Desk",
            quick,
        )
        .unwrap();
        Self(dir)
    }

    fn file(&self) -> PathBuf {
        self.0.path().join("notes.json")
    }

    fn notes(&self) -> Notes {
        Notes::open(&self.file()).unwrap()
    }

    fn run(&self, now: u64) {
        let vault = self.0.path().join("vault");
        let here = VaultHere {
            path: &vault,
            key: None,
        };

        run(&self.file(), here, now, Gone::Ask).unwrap();
    }
}

fn root(cloud: &Path) -> PathBuf {
    cloud.join(super::super::NAME)
}

fn phone(cloud: &Path, kept: Option<&[u8]>) -> Phone {
    let key = fs::read(root(cloud).join("key")).unwrap();

    Phone::open(&key, PASSWORD, "Phone", kept).unwrap()
}

/// What the page does.
fn sync(phone: &mut Phone, cloud: &Path, now: u64) -> usize {
    let root = root(cloud);
    let names = |folder: &str| -> Vec<String> {
        fs::read_dir(root.join(folder))
            .into_iter()
            .flatten()
            .map(|file| file.unwrap().file_name().into_string().unwrap())
            .collect()
    };

    phone.look_again();

    for name in names("devices") {
        let path = format!("devices/{name}");
        let bytes = fs::read(root.join(&path)).unwrap();

        phone.hand_over(&path, bytes);
    }

    let mut asked = BTreeSet::new();

    loop {
        let missing = phone.take_in(false).unwrap();
        let mut new = false;

        for path in missing {
            if asked.insert(path.clone())
                && let Ok(bytes) = fs::read(root.join(&path))
            {
                phone.hand_over(&path, bytes);
                new = true;
            }
        }

        if !new {
            break;
        }
    }

    assert!(phone.take_in(true).unwrap().is_empty());

    let out = phone.outgoing(&names("objects"), now).unwrap();
    let count = out.len();

    for write in out {
        fs::create_dir_all(root.join(&write.path).parent().unwrap()).unwrap();
        fs::write(root.join(&write.path), write.bytes).unwrap();
    }

    phone.sent();
    count
}

fn note(title: &str, text: &str) -> Note {
    Note {
        title: title.to_owned(),
        text: text.to_owned(),
        ..Note::default()
    }
}

#[test]
fn notes_go_to_the_phone_and_back() {
    let cloud = tempfile::tempdir().unwrap();
    let desk = Computer::new(cloud.path());
    let id = desk.notes().add(note("Shop", "rice"), 1).unwrap();

    desk.run(2);

    let mut phone = phone(cloud.path(), None);

    sync(&mut phone, cloud.path(), 3);
    assert_eq!(phone.get(&id).unwrap().text, "rice");
    assert_eq!(phone.computers(), ["Desk"]);
    // Nothing changed: nothing is written.
    assert_eq!(sync(&mut phone, cloud.path(), 4), 0);

    assert!(phone.write(&id, "Shop", "rice", "rice\nsalt", 5));

    let new = phone
        .add(Phone::note_from("from the bus", "", "Trips", false), 5)
        .unwrap();

    // The note and the sheet of each: two contents, one sheet.
    assert_eq!(sync(&mut phone, cloud.path(), 6), 3);
    desk.run(7);

    let notes = desk.notes();

    assert_eq!(notes.get(&id).unwrap().text, "rice\nsalt");
    assert_eq!(notes.get(&new).unwrap().folder, "Trips");
    assert_eq!(phone.folders(), ["Trips"]);
}

#[test]
fn both_changed_the_same_note() {
    let cloud = tempfile::tempdir().unwrap();
    let desk = Computer::new(cloud.path());
    let id = desk.notes().add(note("List", "a\nb\nc\nd"), 1).unwrap();

    desk.run(2);

    let mut phone = phone(cloud.path(), None);

    sync(&mut phone, cloud.path(), 3);
    phone.write(&id, "List", "a\nb\nc\nd", "a\nb\nc\nd on the phone", 4);
    desk.notes()
        .edit(&id, Some(5), |note| {
            note.text = "a at home\nb\nc\nd".to_owned()
        })
        .unwrap();
    desk.run(5);
    sync(&mut phone, cloud.path(), 6);
    desk.run(7);

    let want = "a at home\nb\nc\nd on the phone";

    assert_eq!(phone.get(&id).unwrap().text, want);
    assert_eq!(desk.notes().get(&id).unwrap().text, want);
    assert_eq!(phone.notes().len(), 1);
}

#[test]
fn it_goes_on_from_its_copy() {
    let cloud = tempfile::tempdir().unwrap();
    let desk = Computer::new(cloud.path());
    let id = desk.notes().add(note("Secret plan", "one"), 1).unwrap();

    desk.run(2);

    let mut first = phone(cloud.path(), None);

    sync(&mut first, cloud.path(), 3);
    // Written without the folder.
    first.write(&id, "Secret plan", "one", "two", 4);

    let copy = first.keep().unwrap();

    assert!(!copy.windows(6).any(|part| part == b"Secret"));

    let mut again = phone(cloud.path(), Some(&copy));

    assert_eq!(again.get(&id).unwrap().text, "two");
    sync(&mut again, cloud.path(), 5);
    desk.run(6);
    assert_eq!(desk.notes().get(&id).unwrap().text, "two");
    // Still one phone.
    assert_eq!(
        fs::read_dir(root(cloud.path()).join("devices"))
            .unwrap()
            .count(),
        2
    );

    // Signed in without the password.
    let key_file = fs::read(root(cloud.path()).join("key")).unwrap();
    let key = again.key().unwrap();
    let kept = again.keep().unwrap();
    let signed_in = Phone::open_again(&key_file, &key, "Phone", Some(&kept)).unwrap();

    assert_eq!(signed_in.notes().len(), 1);
    assert!(matches!(
        Phone::open(&key_file, "wrong password", "Phone", None),
        Err(SyncError::WrongPassword)
    ));
}

#[test]
fn a_folder_that_is_not_complete_yet_loses_nothing() {
    let cloud = tempfile::tempdir().unwrap();
    let desk = Computer::new(cloud.path());
    let kept = desk.notes().add(note("Here", "1"), 1).unwrap();

    desk.run(2);

    let mut phone = phone(cloud.path(), None);

    sync(&mut phone, cloud.path(), 3);

    let late = desk.notes().add(note("Late", "2"), 4).unwrap();

    desk.run(5);

    // Its contents have not arrived.
    let objects = root(cloud.path()).join("objects");
    let away = cloud.path().join("away");

    fs::rename(&objects, &away).unwrap();
    fs::create_dir(&objects).unwrap();
    sync(&mut phone, cloud.path(), 6);
    assert!(phone.get(&kept).is_some() && phone.get(&late).is_none());

    fs::remove_dir_all(&objects).unwrap();
    fs::rename(&away, &objects).unwrap();
    sync(&mut phone, cloud.path(), 7);
    assert!(phone.get(&late).is_some());
    desk.run(8);
    assert_eq!(desk.notes().all().len(), 2);
}

#[test]
fn locked_notes_databases_and_changed_ones_are_left_alone() {
    let cloud = tempfile::tempdir().unwrap();
    let desk = Computer::new(cloud.path());
    let mut notes = desk.notes();
    let locked = notes
        .add(
            Note {
                locked: true,
                ..note("Locked", "x")
            },
            1,
        )
        .unwrap();
    let inside = notes
        .add(
            Note {
                folder: "Safe/In".to_owned(),
                ..note("Inside", "x")
            },
            1,
        )
        .unwrap();
    let open = notes.add(note("Open", "x"), 1).unwrap();

    notes.lock_folder("Safe", true).unwrap();
    desk.run(2);

    let mut phone = phone(cloud.path(), None);

    sync(&mut phone, cloud.path(), 3);

    for id in [&locked, &inside] {
        assert!(!phone.edit(id, Some(4), |note| note.text.clear()));
        assert!(!phone.move_to(id, Place::Trash, 4));
    }

    // Shown before something newer arrived.
    phone.write(&open, "Open", "older", "y", 4);
    assert_eq!(phone.get(&open).unwrap().text, "x");
    assert!(phone.move_to(&open, Place::Trash, 4));
    sync(&mut phone, cloud.path(), 5);
    desk.run(6);
    assert_eq!(desk.notes().get(&open).unwrap().place, Place::Trash);
}

#[test]
fn pictures_go_both_ways() {
    let cloud = tempfile::tempdir().unwrap();
    let desk = Computer::new(cloud.path());
    let name = files::keep(&desk.file(), "lake.png", b"a lake").unwrap();

    desk.notes()
        .add(note("Lake", &format!("![Lake]({name})")), 1)
        .unwrap();
    desk.run(2);

    let mut phone = phone(cloud.path(), None);

    sync(&mut phone, cloud.path(), 3);

    let file = phone.picture_file(&name).unwrap();
    let bytes = fs::read(root(cloud.path()).join(file)).unwrap();

    assert_eq!(
        phone.picture(&name, &bytes).as_deref(),
        Some(&b"a lake"[..])
    );

    let (new, write) = phone.add_picture("jpg", b"a bus").unwrap();

    fs::write(root(cloud.path()).join(&write.path), write.bytes).unwrap();
    phone
        .add(note("Bus", &format!("![Bus]({new})")), 4)
        .unwrap();
    sync(&mut phone, cloud.path(), 5);
    desk.run(6);

    let found = files::find(&desk.file(), &new).unwrap();

    assert_eq!(fs::read(found).unwrap(), b"a bus");
}

#[test]
fn a_note_that_was_only_looked_at_is_not_changed() {
    let cloud = tempfile::tempdir().unwrap();
    let desk = Computer::new(cloud.path());
    let id = desk.notes().add(note("Seen", "x"), 1).unwrap();

    desk.run(2);

    let mut phone = phone(cloud.path(), None);

    sync(&mut phone, cloud.path(), 3);

    let clock = |phone: &Phone| -> Clock { phone.state.sheet.notes[&id].clock.clone() };
    let before = clock(&phone);

    assert!(!phone.write(&id, "Seen", "x", "x", 9) || phone.get(&id).unwrap().updated == 1);
    sync(&mut phone, cloud.path(), 10);
    assert_eq!(
        compare(&before, &clock(&phone)),
        Some(std::cmp::Ordering::Equal)
    );
}

#[test]
fn a_phone_works_alone_and_takes_its_notes_to_a_folder() {
    let mut alone = Phone::alone("Phone").unwrap();
    let id = alone.add(note("Bus", "at 9"), 1).unwrap();
    let (picture, write) = alone.add_picture("jpg", b"a bus").unwrap();

    alone.with(|notes| notes.add_folder("Trips")).unwrap();
    alone.with(|notes| notes.pin_folder("Trips", true)).unwrap();

    let (key, kept) = (alone.key().unwrap(), alone.keep().unwrap());
    let alone = Phone::open_again(&[], &key, "Phone", Some(&kept)).unwrap();

    assert_eq!(alone.get(&id).unwrap().text, "at 9");
    assert!(
        Phone::open_again(&[], &[7; 32], "Phone", Some(&kept))
            .unwrap()
            .notes()
            .is_empty()
    );

    // A computer has notes already.
    let cloud = tempfile::tempdir().unwrap();
    let desk = Computer::new(cloud.path());

    desk.notes().add(note("Shop", "rice"), 1).unwrap();
    desk.run(2);

    let mut phone = phone(cloud.path(), None);

    phone.adopt(&alone);

    for name in alone.pictures() {
        let bytes = alone.picture(&name, &write.bytes).unwrap();
        let write = phone.adopt_picture(&name, &bytes).unwrap();

        fs::write(root(cloud.path()).join(&write.path), write.bytes).unwrap();
    }

    sync(&mut phone, cloud.path(), 3);
    desk.run(4);

    let notes = desk.notes();

    assert_eq!(notes.all().len(), 2);
    assert_eq!(phone.notes().len(), 2);
    assert_eq!(notes.get(&id).unwrap().text, "at 9");
    assert!(notes.folders().contains(&"Trips".to_owned()) && notes.is_pinned("Trips"));

    let file = root(cloud.path()).join(phone.picture_file(&picture).unwrap());

    assert_eq!(
        phone.picture(&picture, &fs::read(file).unwrap()).unwrap(),
        b"a bus"
    );
}

#[test]
fn folders_are_changed_as_on_a_computer() {
    let cloud = tempfile::tempdir().unwrap();
    let desk = Computer::new(cloud.path());
    let mut inside = note("Lake", "[[Hill]]");

    inside.folder = "Trips/East".to_owned();

    let id = desk.notes().add(inside, 1).unwrap();

    desk.run(2);

    let mut phone = phone(cloud.path(), None);

    sync(&mut phone, cloud.path(), 3);
    phone
        .with(|notes| notes.move_folder("Trips", "Travel"))
        .unwrap();
    phone.with(|notes| notes.relink("Hill", "Peak")).unwrap();
    phone
        .with(|notes| notes.lock_folder("Travel", true))
        .unwrap();
    assert!(phone.with(|notes| notes.trash_folder("Travel", 4)).is_err());
    assert!(phone.look(|notes| notes.is_locked_folder("Travel/East")));
    sync(&mut phone, cloud.path(), 5);
    desk.run(6);

    let notes = desk.notes();

    assert_eq!(notes.get(&id).unwrap().folder, "Travel/East");
    assert_eq!(notes.get(&id).unwrap().text, "[[Peak]]");
    assert!(notes.has_lock("Travel"));
}

#[test]
fn earlier_versions_come_back() {
    let mut phone = Phone::alone("Phone").unwrap();
    let id = phone.add(note("Plan", "one"), 1).unwrap();

    phone.write(&id, "Plan", "one", "two", 1_000);
    // Still the same sitting.
    phone.write(&id, "Plan", "two", "three", 1_010);
    assert_eq!(phone.versions(&id).len(), 1);
    assert!(phone.restore(&id, 0, 1_020));
    assert_eq!(phone.get(&id).unwrap().text, "one");
    assert_eq!(phone.versions(&id)[0].text, "three");

    let (key, kept) = (phone.key().unwrap(), phone.keep().unwrap());
    let mut again = Phone::open_again(&[], &key, "Phone", Some(&kept)).unwrap();

    assert_eq!(again.versions(&id).len(), 2);
    again.with(|notes| notes.remove(&id)).unwrap();
    assert!(again.versions(&id).is_empty());
}
