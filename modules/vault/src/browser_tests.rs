use super::*;

const TOKEN: &str = "00112233445566778899aabbccddeeff";

fn vault() -> (tempfile::TempDir, Vault) {
    let dir = tempfile::tempdir().unwrap();
    let (mut vault, _) = Vault::create(&dir.path().join("vault"), "a long password").unwrap();

    for (title, username, password, url) in [
        ("Mail", "sita", "mail-1", "https://example.com/login"),
        (
            "Work mail",
            "sita@work",
            "mail-2",
            "https://mail.example.com",
        ),
        ("Other", "sita", "other-1", "other.org"),
        ("No site", "sita", "none-1", ""),
    ] {
        vault
            .put(
                Item {
                    title: title.to_owned(),
                    username: username.to_owned(),
                    password: Secret::new(password),
                    url: url.to_owned(),
                    ..Item::default()
                },
                1,
            )
            .unwrap();
    }

    (dir, vault)
}

fn ask(vault: &mut Vault, text: &str) -> Answer {
    let line = text.replacen('{', &format!("{{\"token\":\"{TOKEN}\","), 1);

    answer(vault, &read(&line).unwrap().ask, 5)
}

fn titles(answer: &Answer) -> Vec<&str> {
    match answer {
        Answer::Logins { logins } => logins.iter().map(|login| login.title.as_str()).collect(),
        _ => panic!("{answer:?}"),
    }
}

fn id_of(vault: &Vault, title: &str) -> String {
    let item = vault.items().find(|item| item.title == title).unwrap();

    item.id.clone()
}

#[test]
fn a_page_is_told_of_its_own_entries_without_their_passwords() {
    let (_dir, mut vault) = vault();
    let found = ask(
        &mut vault,
        r#"{"ask":"find","page":"https://example.com/"}"#,
    );

    assert_eq!(titles(&found), ["Mail"]);
    assert!(!serde_json::to_string(&found).unwrap().contains("mail-1"));

    let found = ask(
        &mut vault,
        r#"{"ask":"find","page":"https://mail.example.com/x"}"#,
    );

    // Its own first.
    assert_eq!(titles(&found), ["Work mail", "Mail"]);

    for page in ["https://evil.net/", "http://example.com/"] {
        let found = ask(&mut vault, &format!(r#"{{"ask":"find","page":"{page}"}}"#));

        assert!(titles(&found).is_empty(), "{page}");
    }
}

#[test]
fn a_password_goes_only_to_its_own_site() {
    let (_dir, mut vault) = vault();
    let id = id_of(&vault, "Mail");
    let fill = |page: &str| format!(r#"{{"ask":"fill","page":"{page}","id":"{id}"}}"#);

    match ask(&mut vault, &fill("https://example.com/login")) {
        Answer::Filled {
            username, password, ..
        } => {
            assert_eq!(username, "sita");
            assert_eq!(password.reveal(), "mail-1");
        }
        other => panic!("{other:?}"),
    }

    for page in ["https://other.org", "http://example.com", "file:///x", ""] {
        assert!(
            matches!(ask(&mut vault, &fill(page)), Answer::Error { .. }),
            "{page}"
        );
    }

    // One in the trash is not filled in any more.
    vault.set_trashed(&id, Some(2)).unwrap();
    assert!(matches!(
        ask(&mut vault, &fill("https://example.com")),
        Answer::Error { .. }
    ));
}

#[test]
fn a_sign_in_is_new_known_or_changed() {
    let (_dir, mut vault) = vault();
    let mut state = |username: &str, password: &str| {
        let text = format!(
            r#"{{"ask":"known","page":"https://example.com","username":"{username}","password":"{password}"}}"#
        );

        match ask(&mut vault, &text) {
            Answer::Known { state, .. } => state,
            other => panic!("{other:?}"),
        }
    };

    assert_eq!(state("Sita ", "mail-1"), State::Same);
    assert_eq!(state("", "mail-1"), State::Same);
    assert_eq!(state("sita", "newer"), State::Changed);
    assert_eq!(state("ram", "newer"), State::New);
}

#[test]
fn saving_makes_an_entry_or_changes_the_password_of_one() {
    let (_dir, mut vault) = vault();
    let saved = ask(
        &mut vault,
        r#"{"ask":"save","page":"https://www.new.site:8443/join?x=1","username":" ram ","password":"fresh-1"}"#,
    );

    assert_eq!(saved, Answer::Saved);

    let made = vault
        .items()
        .find(|item| item.title == "new.site")
        .unwrap()
        .clone();

    assert_eq!(made.url, "https://www.new.site:8443");
    assert_eq!(made.username, "ram");

    let id = id_of(&vault, "Mail");
    let change = |page: &str| {
        format!(r#"{{"ask":"save","page":"{page}","username":"","password":"mail-9","id":"{id}"}}"#)
    };

    // Another site cannot change it.
    assert!(matches!(
        ask(&mut vault, &change("https://evil.net")),
        Answer::Error { .. }
    ));
    assert_eq!(vault.get(&id).unwrap().password.reveal(), "mail-1");
    assert_eq!(
        ask(&mut vault, &change("https://example.com")),
        Answer::Saved
    );

    let item = vault.get(&id).unwrap();

    assert_eq!(item.password.reveal(), "mail-9");
    assert_eq!(item.username, "sita");
    assert_eq!(item.old_passwords[0].password.reveal(), "mail-1");
}

#[test]
fn only_browsers_that_were_let_in_are_known() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("browsers.json");
    let token = Secret::new(TOKEN);
    let mut browsers = Browsers::open(&path).unwrap();

    assert!(!browsers.knows(&token));
    browsers.let_in("Firefox\n<b>", &token, 3, &path).unwrap();
    assert!(!fs::read_to_string(&path).unwrap().contains(TOKEN));

    let mut browsers = Browsers::open(&path).unwrap();

    assert!(browsers.knows(&token));
    assert!(!browsers.knows(&Secret::new("ff112233445566778899aabbccddeeff")));
    assert_eq!(browsers.all()[0].name, "Firefoxb");

    let gone = browsers.all()[0].clone();

    browsers.remove(&gone, &path).unwrap();
    assert!(!Browsers::open(&path).unwrap().knows(&token));

    // A damaged list lets no one in.
    fs::write(&path, "[").unwrap();
    assert!(Browsers::open(&path).is_err());
}

#[test]
fn a_question_must_be_whole() {
    let refused = |line: &str| read(line).unwrap_err();

    assert!(matches!(refused("{}"), Answer::Error { .. }));
    assert_eq!(
        refused(r#"{"token":"short","ask":"new"}"#),
        Answer::Stranger
    );
    assert!(matches!(
        refused(&format!(r#"{{"token":"{TOKEN}","ask":"everything"}}"#)),
        Answer::Error { .. }
    ));

    // What went wrong never repeats what was sent.
    let answer = refused(r#"{"token":"x","ask":"known","password":["hunter2"]}"#);

    assert!(!serde_json::to_string(&answer).unwrap().contains("hunter2"));

    let message = read(&format!(
        r#"{{"token":"{TOKEN}","ask":"known","page":"","username":"","password":"hunter2"}}"#
    ))
    .unwrap();

    assert!(!format!("{message:?}").contains("hunter2"));
    assert_eq!(code_of(&message.token).len(), 7);
}

#[test]
fn the_master_password_is_not_shown_when_a_question_is_logged() {
    let line = format!("{{\"token\":\"{TOKEN}\",\"ask\":\"unlock\",\"password\":\"apple tree\"}}");
    let message = read(&line).unwrap();

    assert!(matches!(&message.ask, Ask::Unlock { password } if password.reveal() == "apple tree"));
    assert!(!format!("{message:?}").contains("apple tree"));
}
