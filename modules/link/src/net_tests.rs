use super::*;
use crate::{
    book::Book,
    exchange::tests::{Bench, Shelf},
};

type Heard = Arc<Mutex<Vec<Event>>>;

fn start(device: Device<Shelf>) -> (Service<Shelf>, Heard) {
    let heard = Heard::default();
    let service = Service::start(device, {
        let heard = Arc::clone(&heard);

        move |event| hold(&heard).push(event)
    })
    .unwrap();

    (service, heard)
}

fn wait_for(what: &str, mut is: impl FnMut() -> bool) {
    let until = Instant::now() + Duration::from_secs(15);

    while !is() {
        assert!(Instant::now() < until, "{what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// The ports are the same for all tests: one after the other.
static ONE: Mutex<()> = Mutex::new(());

#[test]
fn a_computer_comes_in_syncs_and_is_removed() {
    let _one = hold(&ONE);
    let bench = Bench::new();
    let (a, heard) = start(bench.first("Laptop"));

    a.device().files.write(&["one"]);
    assert!(doors().unwrap().iter().all(|door| door.name != "Laptop"));

    let host = a.open_door().unwrap();
    let door = doors()
        .unwrap()
        .into_iter()
        .find(|door| door.name == "Laptop")
        .unwrap();
    let path = bench.path("Desk");
    let guest = enter(
        SocketAddr::from((Ipv4Addr::LOCALHOST, door.at.port())),
        "Desk",
        Kind::Computer,
        {
            let path = path.clone();

            move |me, chain| Book::joined(&path, me, "Desk", Kind::Computer, chain).map(|_| ())
        },
        || Ok(()),
    );

    wait_for("digits", || {
        matches!(
            (host.state(), guest.state()),
            (PairState::Compare { .. }, PairState::Compare { .. })
        )
    });

    let digits = |handle: &Handle| match handle.state() {
        PairState::Compare { digits, name } => (digits, name),
        other => panic!("{other:?}"),
    };

    assert_eq!(digits(&host).0, digits(&guest).0);
    assert_eq!(
        (digits(&host).1.as_str(), digits(&guest).1.as_str()),
        ("Desk", "Laptop")
    );
    // Nothing is given out before both said yes.
    assert_eq!(a.device().book().chain.members().len(), 1);
    guest.answer(true);
    std::thread::sleep(Duration::from_millis(150));
    assert!(matches!(guest.state(), PairState::Agreed { .. }));
    assert!(!path.exists());
    host.answer(true);
    wait_for("both are done", || {
        host.state().is_over() && guest.state().is_over()
    });
    assert_eq!(
        guest.state(),
        PairState::Done {
            name: "Laptop".into()
        }
    );

    let book = Book::open(&path).unwrap().unwrap();
    let (b, _) = start(Bench::device(book, "Desk"));

    wait_for("it has what was there", || {
        b.device().files.texts() == ["one"]
    });

    // What is new is there soon.
    let before = Instant::now();

    b.device().files.write(&["two"]);
    b.poke();
    wait_for("the other way", || {
        a.device().files.texts() == ["one", "two"]
    });
    assert!(before.elapsed() < Duration::from_secs(5));
    wait_for("it is told", || hold(&heard).contains(&Event::Got));

    let id = b.device().book().id();

    a.device().change(|book| book.remove(&id)).unwrap();
    b.call_all();
    assert_eq!(b.device().book().removed.as_deref(), Some("Laptop"));
}

#[test]
fn a_no_on_either_side_lets_nobody_in() {
    let _one = hold(&ONE);
    let bench = Bench::new();
    let (a, _) = start(bench.first("Laptop"));
    let at = SocketAddr::from((Ipv4Addr::LOCALHOST, a.port()));

    for (here, there) in [(false, true), (true, false)] {
        let host = a.open_door().unwrap();
        let guest = enter(
            at,
            "Desk",
            Kind::Computer,
            |_, _| panic!("it came in"),
            || Ok(()),
        );

        wait_for("digits", || {
            matches!(host.state(), PairState::Compare { .. })
        });
        host.answer(here);
        guest.answer(there);
        wait_for("it ends", || {
            host.state().is_over() && guest.state().is_over()
        });
        assert!(matches!(host.state(), PairState::Failed(_)));
        assert!(matches!(guest.state(), PairState::Failed(_)));
        assert_eq!(a.device().book().chain.members().len(), 1);
    }

    // The door is closed again, and does not open by knocking.
    let guest = enter(
        at,
        "Desk",
        Kind::Computer,
        |_, _| panic!("it came in"),
        || Ok(()),
    );

    wait_for("it ends", || guest.state().is_over());
}

#[test]
fn a_question_is_answered_only_to_who_has_the_key() {
    let _one = hold(&ONE);
    let bench = Bench::new();
    let (a, _) = start(bench.first("Laptop"));
    let key = a.shared.keys().pop().unwrap();
    let once = [3; ONCE];
    let answer = a.shared.answer_to(&question(&key, &once)).unwrap();
    let id = a.device().book().id();

    assert_eq!(answer[6..], here(&key, &once, &id, a.port()));
    assert_eq!(a.shared.answer_to(&question(&Key([1; 32]), &once)), None);
    assert_eq!(a.shared.answer_to(b"AJL?"), None);
    assert_eq!(a.shared.answer_to(b""), None);
    assert_eq!(a.shared.answer_to(&[&DOORS[..], &once].concat()), None);
}

/// The code of an invitation, with the address of this computer that a test can always reach.
fn invited(a: &Service<Shelf>) -> (Handle, Invite) {
    let (host, invite) = a.invite(vec![Ipv4Addr::LOCALHOST]).unwrap();

    (host, Invite::read(&invite.code()).unwrap())
}

#[test]
fn a_phone_that_scans_the_code_comes_in_when_the_computer_allows_it() {
    let _one = hold(&ONE);
    let bench = Bench::new();
    let (a, _) = start(bench.first("Laptop"));

    a.device().files.write(&["one"]);

    let (host, invite) = invited(&a);

    // A door for phones is none for a computer.
    assert!(doors().unwrap().iter().all(|door| door.name != "Laptop"));
    assert!(matches!(
        {
            let at = SocketAddr::from((Ipv4Addr::LOCALHOST, a.port()));
            let guest = enter(
                at,
                "Desk",
                Kind::Computer,
                |_, _| panic!("it came in"),
                || Ok(()),
            );

            wait_for("it ends", || guest.state().is_over());
            guest.state()
        },
        PairState::Failed(_)
    ));

    // Nor for one that guesses, and the right one can still come.
    let guess = Invite::new(invite.at.clone(), invite.port).unwrap();
    let guest = enter_with(
        guess,
        "Pixel 8",
        Kind::Phone,
        |_, _| panic!("it came in"),
        || Ok(()),
    );

    wait_for("it ends", || guest.state().is_over());
    assert_eq!(
        guest.state(),
        PairState::Failed(LinkError::WrongCode.to_string())
    );
    assert_eq!(host.state(), PairState::Waiting);

    let path = bench.path("Pixel 8");
    let guest = enter_with(
        invite.clone(),
        "Pixel 8",
        Kind::Phone,
        {
            let path = path.clone();

            move |me, chain| Book::joined(&path, me, "Pixel 8", Kind::Phone, chain).map(|_| ())
        },
        || Ok(()),
    );

    wait_for("it is asked", || {
        host.state()
            == PairState::Allow {
                name: "Pixel 8".into(),
            }
            && matches!(guest.state(), PairState::Agreed { .. })
    });
    assert_eq!(a.device().book().chain.members().len(), 1);
    assert!(!path.exists());
    host.answer(true);
    wait_for("both are done", || {
        host.state().is_over() && guest.state().is_over()
    });

    let (b, _) = start(Bench::device(
        Book::open(&path).unwrap().unwrap(),
        "Pixel 8",
    ));

    assert!(!b.device().book().may_change());
    wait_for("it has what was there", || {
        b.device().files.texts() == ["one"]
    });

    // The code is used up.
    let late = enter_with(
        invite,
        "Another",
        Kind::Phone,
        |_, _| panic!("it came in"),
        || Ok(()),
    );

    wait_for("it ends", || late.state().is_over());
    assert_eq!(a.device().book().chain.members().len(), 2);

    // While nothing is new a phone is left asleep, and it still gets what is new at once.
    let id = b.device().book().id();

    b.rest(true);
    a.call_all();
    assert!(a.shared.may_sleep(&id));

    let before = Instant::now();

    a.device().files.write(&["two"]);
    a.poke();
    wait_for("it is there", || b.device().files.texts() == ["one", "two"]);
    assert!(before.elapsed() < Duration::from_secs(5));
}

#[test]
fn a_code_is_over_after_its_time() {
    let _one = hold(&ONE);
    let bench = Bench::new();
    let (a, _) = start(bench.first("Laptop"));
    let (host, _) = invited(&a);

    assert_eq!(host.state(), PairState::Waiting);
    hold(&host.0).until = Instant::now();
    assert!(matches!(host.state(), PairState::Failed(_)));

    // Whoever is being asked about has come in time.
    host.set(PairState::Allow {
        name: "Pixel 8".to_owned(),
    });
    assert!(!host.state().is_over());
}

#[test]
fn a_code_lets_nobody_in_who_is_refused_or_leaves_or_is_no_phone() {
    let _one = hold(&ONE);
    let bench = Bench::new();
    let (a, _) = start(bench.first("Laptop"));
    let try_with = |kind: Kind, then: &dyn Fn(&Handle, &Handle)| {
        let (host, invite) = invited(&a);
        let guest = enter_with(
            invite,
            "Pixel 8",
            kind,
            |_, _| panic!("it came in"),
            || Ok(()),
        );

        then(&host, &guest);
        wait_for("it ends", || {
            host.state().is_over() && guest.state().is_over()
        });
        assert!(matches!(guest.state(), PairState::Failed(_)));
        assert_eq!(a.device().book().chain.members().len(), 1);
    };
    let asked = |host: &Handle| {
        wait_for("it is asked", || {
            matches!(host.state(), PairState::Allow { .. })
        });
    };

    try_with(Kind::Phone, &|host, _| {
        asked(host);
        host.answer(false);
    });
    try_with(Kind::Phone, &|host, guest| {
        asked(host);
        guest.answer(false);
        wait_for("it left", || guest.state().is_over());
        host.answer(true);
    });
    try_with(Kind::Computer, &|_, _| {});

    // Nobody is there at all.
    let nobody = Invite::new(vec![Ipv4Addr::LOCALHOST], 9).unwrap();
    let guest = enter_with(
        nobody,
        "Pixel 8",
        Kind::Phone,
        |_, _| panic!("it came in"),
        || Ok(()),
    );

    wait_for("it ends", || guest.state().is_over());
    assert_eq!(
        guest.state(),
        PairState::Failed(LinkError::NotReached.to_string())
    );
}
