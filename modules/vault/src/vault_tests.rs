use super::*;

const PASSWORD: &str = "correct horse battery";

/// Quick key settings: these tests are not about how slow guessing is.
fn quick(path: &Path) -> Vault {
    quick_with_recovery(path).0
}

fn quick_with_recovery(path: &Path) -> (Vault, Secret) {
    let kdf = Kdf {
        memory_kib: 8,
        passes: 1,
        lanes: 1,
    };

    Vault::create_with(path, PASSWORD, kdf).unwrap()
}

fn login(title: &str, password: &str) -> Item {
    Item {
        title: title.to_owned(),
        username: "sita".to_owned(),
        password: Secret::new(password),
        url: "example.com".to_owned(),
        ..Item::default()
    }
}

#[test]
fn entries_come_back_with_the_password_and_only_with_it() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("vault.json");
    let mut vault = quick(&path);
    let id = vault.put(login("Mail", "hunter2-secret"), 100).unwrap();

    drop(vault);

    // Nothing of the entry is readable in the file.
    let raw = fs::read(&path).unwrap();
    for word in ["Mail", "sita", "hunter2", "example.com"] {
        assert!(!raw.windows(word.len()).any(|part| part == word.as_bytes()));
    }

    let vault = Vault::open(&path, PASSWORD).unwrap();
    assert_eq!(vault.get(&id).unwrap().password.reveal(), "hunter2-secret");

    assert!(matches!(
        Vault::open(&path, "correct horse batterz"),
        Err(VaultError::WrongPassword)
    ));
}

#[test]
fn the_standard_key_settings_open_too() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("vault.json");

    Vault::create(&path, PASSWORD).unwrap();
    assert!(
        Vault::open(&path, PASSWORD)
            .unwrap()
            .items()
            .next()
            .is_none()
    );
    // Never replaced by a new one.
    assert!(matches!(
        Vault::create(&path, PASSWORD),
        Err(VaultError::Exists)
    ));
}

#[test]
fn a_changed_file_does_not_open() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("vault");

    quick(&path).put(login("Mail", "pw"), 1).unwrap();

    let good = fs::read(&path).unwrap();
    // The magic, the salt, both wrapped keys, the nonce, the entries and the last byte.
    for at in [0, 20, 40, 120, HEADER + 2, HEADER + 40, good.len() - 1] {
        let mut changed = good.clone();

        changed[at] ^= 1;
        fs::write(&path, changed).unwrap();
        assert!(Vault::open(&path, PASSWORD).is_err(), "byte {at}");
    }

    for length in [0, 3, 30, HEADER, HEADER + 10] {
        fs::write(&path, &good[..length]).unwrap();
        assert!(Vault::open(&path, PASSWORD).is_err(), "{length} bytes");
    }

    // A file that asks for absurd amounts of memory is refused before trying.
    let mut huge = good.clone();
    huge[4..8].copy_from_slice(&u32::MAX.to_le_bytes());
    fs::write(&path, huge).unwrap();
    assert!(matches!(
        Vault::open(&path, PASSWORD),
        Err(VaultError::Damaged)
    ));
}

#[test]
fn every_save_differs_and_hides_the_number_of_entries() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("vault");
    let mut vault = quick(&path);
    let empty = fs::read(&path).unwrap();
    let id = vault.put(login("A", "a"), 1).unwrap();
    let one = fs::read(&path).unwrap();

    assert_eq!((one.len() - HEADER - NONCE - 16) % PAD, 0);
    assert_eq!(empty.len(), one.len());
    assert_ne!(empty[HEADER..HEADER + NONCE], one[HEADER..HEADER + NONCE]);
    assert!(vault.get(&id).is_some());
}

#[test]
fn the_recovery_key_opens_it_and_sets_a_new_password() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("vault");
    let (mut vault, recovery) = quick_with_recovery(&path);

    assert_eq!(recovery.reveal().split('-').count(), 13);
    vault.put(login("Mail", "pw"), 1).unwrap();
    drop(vault);

    // Typed by hand: lower case, spaces instead of dashes.
    let typed = recovery.reveal().to_lowercase().replace('-', " ");
    let mut vault = Vault::open_with_recovery(&path, &typed).unwrap();

    vault.change_password("a new password").unwrap();
    assert!(Vault::open(&path, "a new password").is_ok());
    assert!(Vault::open_with_recovery(&path, recovery.reveal()).is_ok());

    let wrong = encode_recovery(&Zeroizing::new([7; 32]));
    for key in ["", "ABCD", wrong.reveal()] {
        assert!(matches!(
            Vault::open_with_recovery(&path, key),
            Err(VaultError::WrongRecoveryKey)
        ));
    }
}

#[test]
fn changing_the_master_password_retires_the_old_one() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("vault");
    let mut vault = quick(&path);

    vault.put(login("Mail", "pw"), 1).unwrap();
    assert!(vault.is_password(PASSWORD));
    assert!(!vault.is_password("not the one"));
    assert!(matches!(
        vault.change_password("short"),
        Err(VaultError::ShortPassword)
    ));
    vault.change_password("a new password").unwrap();

    assert!(Vault::open(&path, PASSWORD).is_err());
    // No copy that the old password still opens.
    assert!(!disk::backup_path(&path).exists());

    // And the open vault goes on saving under the new password.
    vault.put(login("Bank", "pw2"), 2).unwrap();
    let again = Vault::open(&path, "a new password").unwrap();
    assert_eq!(again.items().count(), 2);
}

#[test]
fn two_programs_do_not_undo_each_other() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("vault");
    let mut first = quick(&path);
    let mut second = Vault::open(&path, PASSWORD).unwrap();

    // Longer than one padding block, so the size changes even if the clock does not.
    first.put(login("Mail", &"p".repeat(700)), 1).unwrap();
    assert!(matches!(
        second.put(login("Bank", "pw"), 2),
        Err(VaultError::Changed)
    ));
    assert!(second.items().next().is_none());
    assert_eq!(Vault::open(&path, PASSWORD).unwrap().items().count(), 1);
}

#[test]
fn a_replaced_password_is_kept_in_the_history() {
    let dir = tempfile::tempdir().unwrap();
    let mut vault = quick(&dir.path().join("vault.json"));
    let id = vault.put(login("Mail", "one"), 10).unwrap();

    for (now, password) in (20..).zip(["two", "two", "3", "4", "5", "6", "7"]) {
        let mut item = vault.get(&id).unwrap().clone();
        item.password = Secret::new(password);
        vault.put(item, now).unwrap();
    }

    let item = vault.get(&id).unwrap();
    let old: Vec<_> = item
        .old_passwords
        .iter()
        .map(|old| old.password.reveal())
        .collect();

    assert_eq!(old, ["6", "5", "4", "3", "two"]);
    assert_eq!((item.created, item.updated), (10, 26));
}

#[test]
fn a_deleted_entry_is_gone_from_the_backup_too() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("vault.json");
    let mut vault = quick(&path);
    let id = vault.put(login("Mail", "pw"), 1).unwrap();

    vault.remove(&id).unwrap();
    assert!(vault.items().next().is_none());
    assert!(!disk::backup_path(&path).exists());
}

#[test]
fn imports_skip_what_is_already_there() {
    let dir = tempfile::tempdir().unwrap();
    let mut vault = quick(&dir.path().join("vault.json"));
    let new = vec![login("Mail", "a"), login("Bank", "b"), login("Mail", "a")];

    assert_eq!(vault.import(new.clone(), 1).unwrap(), (2, 1));
    assert_eq!(vault.import(new, 2).unwrap(), (0, 3));
}

#[test]
fn search_never_looks_into_secrets() {
    let mut item = login("Nepal Bank", "tiger");
    item.notes = Secret::new("pin 4321");

    assert!(item.matches("bank sita"));
    assert!(item.matches("EXAMPLE"));
    assert!(!item.matches("tiger"));
    assert!(!item.matches("4321"));
    assert!(!format!("{item:?}").contains("tiger"));
}

#[test]
fn only_websites_are_opened() {
    let address = |url: &str| {
        Item {
            url: url.to_owned(),
            ..Item::default()
        }
        .web_address()
    };

    assert_eq!(
        address("example.com/in").as_deref(),
        Some("https://example.com/in")
    );
    assert_eq!(
        address("nas.local:5001").as_deref(),
        Some("https://nas.local:5001")
    );
    assert_eq!(
        address("http://10.0.0.1").as_deref(),
        Some("http://10.0.0.1")
    );
    assert_eq!(address("javascript:alert(1.0)"), None);
    assert_eq!(address("file:///etc/passwd"), None);
    assert_eq!(address("android://abc@com.app/"), None);
    assert_eq!(address(""), None);
}

#[cfg(unix)]
#[test]
fn the_file_is_readable_by_its_owner_only() {
    use std::os::unix::fs::PermissionsExt;

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("inner/vault.json");
    let mut vault = quick(&path);

    vault.put(login("Mail", "pw"), 1).unwrap();

    let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(&path), 0o600);
    assert_eq!(mode(&disk::backup_path(&path)), 0o600);
    assert_eq!(mode(path.parent().unwrap()), 0o700);
}

#[test]
fn trashed_entries_are_hidden_and_go_after_a_week() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("vault");
    let mut vault = quick(&path);
    let mut add = |title: &str| {
        let item = Item {
            title: title.to_owned(),
            ..Item::default()
        };

        vault.put(item, 1).unwrap()
    };
    let (mail, bank) = (add("Mail"), add("Bank"));

    vault.set_trashed(&mail, Some(1000)).unwrap();
    assert_eq!(vault.search("").len(), 1);
    assert_eq!(vault.trash().count(), 1);

    vault.empty_trash(Some(1000 + 6 * DAY)).unwrap();
    assert_eq!(vault.trash().count(), 1, "still within the week");

    vault.set_trashed(&mail, None).unwrap();
    assert_eq!(vault.items().count(), 2);

    vault.set_trashed(&bank, Some(1000)).unwrap();
    vault.empty_trash(Some(1000 + 7 * DAY)).unwrap();
    assert!(vault.get(&bank).is_none());
    assert!(!disk::backup_path(&path).exists());
}

#[test]
fn a_card_changed_on_two_computers_is_not_lost() {
    use super::apart::{Together, together};

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("vault");
    let mut vault = quick(&path);
    let id = vault
        .put(
            Item {
                kind: Kind::Card,
                title: "Bank".to_owned(),
                card: Some(Card::default()),
                ..Item::default()
            },
            1,
        )
        .unwrap();
    let key = vault.key();
    let base = fs::read(&path).unwrap();
    let mut with = |until: &str, now| {
        fs::write(&path, &base).unwrap();
        vault.refresh().unwrap();

        let mut item = vault.get(&id).unwrap().clone();

        item.card = Some(Card {
            until: until.to_owned(),
            ..Card::default()
        });
        vault.put(item, now).unwrap();
        fs::read(&path).unwrap()
    };
    let (a, b) = (with("01/30", 2), with("02/31", 3));
    let Together::File(file) = together(&key, Some(&base), &a, &b).unwrap() else {
        panic!("they differ")
    };

    fs::write(&path, file).unwrap();

    let vault = Vault::open(&path, PASSWORD).unwrap();
    let mut ends: Vec<_> = vault
        .items()
        .filter_map(|item| Some(item.card.as_ref()?.until.clone()))
        .collect();

    ends.sort();
    assert_eq!(ends, ["01/30", "02/31"]);
}
