use super::*;

struct One {
    me: Identity,
    member: Member,
}

fn one(name: &str, kind: Kind) -> One {
    let me = Identity::new().unwrap();
    let member = Member::new(&me, name, kind);

    One { me, member }
}

/// Four computers and a phone in one list.
fn five() -> (Chain, Vec<One>) {
    let all = vec![
        one("A", Kind::Computer),
        one("B", Kind::Computer),
        one("C", Kind::Computer),
        one("D", Kind::Computer),
        one("Phone", Kind::Phone),
    ];
    let mut chain = Chain::found(&all[0].me, "A", None).unwrap();

    for other in &all[1..] {
        chain = chain.add(&all[0].me, other.member.clone()).unwrap();
    }

    (chain, all)
}

fn names(chain: &Chain) -> Vec<&str> {
    let mut names: Vec<&str> = chain.members().iter().map(|m| m.name.as_str()).collect();

    names.sort_unstable();
    names
}

fn joined(meeting: Meeting) -> Chain {
    match meeting {
        Meeting::Joined(chain) => chain,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_removed_device_does_not_get_the_new_key() {
    let (chain, all) = five();
    let old = chain.keys(&all[4].me).unwrap();
    let phone = all[4].member.id();
    let next = chain.remove(&all[1].me, &phone).unwrap();

    assert_eq!(chain.keys(&all[0].me).unwrap(), old);
    assert!(matches!(next.keys(&all[4].me), Err(LinkError::Stranger)));

    let new = next.keys(&all[0].me).unwrap();

    assert_eq!(new.len(), 2);
    assert_eq!(new[..1], old[..]);
    assert_eq!(next.keys(&all[2].me).unwrap(), new);
    assert_eq!(next.removed_by(&phone).as_deref(), Some("B"));
    // Not back under the same name.
    assert!(next.add(&all[0].me, all[4].member.clone()).is_err());
    assert_eq!(Chain::read(&next.to_bytes().unwrap()).unwrap(), next);
}

#[test]
fn a_phone_or_a_stranger_changes_nothing() {
    let (chain, all) = five();
    let other = one("Evil", Kind::Computer);

    for me in [&all[4].me, &other.me] {
        assert!(chain.remove(me, &all[0].member.id()).is_err());
        assert!(chain.next(me, |_| {}, &[]).is_err());
    }

    // Written by hand, against the rules.
    for (me, change) in [
        (&all[4].me, true),
        (&other.me, true),
        // Allowed to, but it leaves one out without saying so.
        (&all[0].me, false),
    ] {
        let mut list = chain.list().clone();

        list.number += 1;
        list.before = chain.hash();

        if change {
            list.members.push(other.member.clone());
        } else {
            list.members.pop();
        }

        list.wrap(&chain.keys(&all[0].me).unwrap()).unwrap();

        let mut bad = chain.clone();

        bad.0.push(list.sign(me).unwrap());
        assert!(Chain::read(&bad.to_bytes().unwrap()).is_err());
    }
}

#[test]
fn a_changed_letter_is_noticed() {
    let (chain, _) = five();
    let text = String::from_utf8(chain.to_bytes().unwrap()).unwrap();

    assert!(Chain::read(text.as_bytes()).is_ok());
    assert!(Chain::read(text.replace("Phone", "Phine").as_bytes()).is_err());
    assert!(Chain::read(b"[]").is_err());
    assert!(Chain::read(b"nothing").is_err());

    // One left out in the middle.
    let mut short = chain.clone();

    short.0.remove(2);
    assert!(Chain::read(&short.to_bytes().unwrap()).is_err());
}

#[test]
fn the_later_list_holds() {
    let (chain, all) = five();
    let next = chain.remove(&all[0].me, &all[4].member.id()).unwrap();

    assert_eq!(next.meet(&chain, &all[0].me).unwrap(), Meeting::Keep);
    assert_eq!(
        chain.meet(&next, &all[1].me).unwrap(),
        Meeting::Take(next.clone())
    );
    assert_eq!(next.meet(&next, &all[1].me).unwrap(), Meeting::Keep);

    let (other, _) = five();

    assert!(matches!(
        chain.meet(&other, &all[0].me),
        Err(LinkError::OtherGroup)
    ));
}

#[test]
fn two_changes_at_once_both_count() {
    let (chain, all) = five();
    let (e, f) = (one("E", Kind::Computer), one("F", Kind::Phone));
    let left = chain
        .add(&all[0].me, e.member.clone())
        .unwrap()
        .remove(&all[0].me, &all[4].member.id())
        .unwrap();
    let right = chain
        .add(&all[1].me, f.member.clone())
        .unwrap()
        .remove(&all[1].me, &all[3].member.id())
        .unwrap();
    let both = joined(left.meet(&right, &all[0].me).unwrap());

    assert_eq!(names(&both), ["A", "B", "C", "E", "F"]);
    assert_eq!(
        names(&joined(right.meet(&left, &all[1].me).unwrap())),
        names(&both)
    );

    // The removed ones have none of the keys that are used now.
    let keys = both.keys(&all[2].me).unwrap();

    assert_eq!(keys.len(), 4);
    assert!(both.keys(&all[3].me).is_err());
    assert_eq!(both.keys(&f.me).unwrap(), keys);

    // A phone cannot write the list, and waits.
    assert_eq!(
        left.meet(&right, &f.me).unwrap_or(Meeting::Apart),
        Meeting::Apart
    );

    for (old, who) in [(&left, &e.me), (&right, &f.me), (&chain, &all[2].me)] {
        assert_eq!(old.meet(&both, who).unwrap(), Meeting::Take(both.clone()));
        assert_eq!(both.meet(old, who).unwrap(), Meeting::Keep);
    }

    // Two that put it together at once end with the same.
    let other = joined(right.meet(&left, &all[1].me).unwrap());
    let a = joined(both.meet(&other, &all[0].me).unwrap());

    assert_eq!(
        other.meet(&a, &all[1].me).unwrap(),
        Meeting::Take(a.clone())
    );
}

#[test]
fn a_stolen_computer_lets_nobody_in() {
    let (chain, all) = five();
    let evil = one("Evil", Kind::Computer);
    let friend = one("Friend", Kind::Computer);
    let ours = chain.remove(&all[0].me, &all[3].member.id()).unwrap();
    // On the stolen D: it adds one, and that one adds and removes others.
    let theirs = chain
        .add(&all[3].me, evil.member.clone())
        .unwrap()
        .add(&evil.me, friend.member.clone())
        .unwrap()
        .remove(&evil.me, &all[2].member.id())
        .unwrap();

    // B heard the stolen one first, and may have used its key: that one is still known, but what
    // is written from now on has another.
    for (one, other, me) in [(&ours, &theirs, &all[0].me), (&theirs, &ours, &all[1].me)] {
        let both = joined(one.meet(other, me).unwrap());
        let keys = both.keys(&all[2].me).unwrap();

        assert_eq!(names(&both), ["A", "B", "C", "Phone"]);
        assert!(
            !theirs
                .keys(&all[1].me)
                .unwrap()
                .contains(&keys[keys.len() - 1])
        );

        for gone in [&all[3], &evil, &friend] {
            assert!(both.is_removed(&gone.member.id()) || both.member(&gone.member.id()).is_none());
            assert!(both.keys(&gone.me).is_err());
        }
    }
}

#[test]
fn two_that_removed_each_other_are_for_the_user() {
    let (chain, all) = five();
    let a = chain.remove(&all[0].me, &all[1].member.id()).unwrap();
    let b = chain.remove(&all[1].me, &all[0].member.id()).unwrap();

    assert_eq!(a.meet(&b, &all[2].me).unwrap(), Meeting::Conflict);
    assert_eq!(b.meet(&a, &all[2].me).unwrap(), Meeting::Conflict);
}

/// Many changes on many devices, which meet in any order: in the end all have one list, and who
/// was removed anywhere is in none.
#[test]
fn all_come_to_the_same_list() {
    for round in 0..12_u64 {
        let (start, mut all) = five();
        let mut seed = round * 7919 + 1;
        let mut dice = |most: usize| {
            seed = seed
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (seed >> 33) as usize % most
        };
        let mut has: Vec<Chain> = all.iter().map(|_| start.clone()).collect();
        let mut added: Vec<String> = Vec::new();

        // Computers only add, and remove only the phone: nobody who acts is removed.
        for step in 0..30 {
            let who = dice(4);

            match dice(6) {
                0 => {
                    let new = one(&format!("N{step}"), Kind::Phone);

                    has[who] = has[who].add(&all[who].me, new.member.clone()).unwrap();
                    added.push(new.member.id());
                    has.push(has[who].clone());
                    all.push(new);
                }
                1 => {
                    let phone = all[4].member.id();

                    has[who] = has[who].remove(&all[who].me, &phone).unwrap();
                }
                _ => {
                    let other = dice(4);
                    let met = has[who].meet(&has[other], &all[who].me).unwrap();

                    if let Meeting::Take(chain) | Meeting::Joined(chain) = met {
                        has[who] = chain;
                    }
                }
            }
        }

        for _ in 0..4 {
            for (a, b) in [(0, 1), (1, 2), (2, 3), (3, 0), (0, 2), (1, 3)] {
                for (a, b) in [(a, b), (b, a)] {
                    let met = has[a].meet(&has[b], &all[a].me).unwrap();

                    if let Meeting::Take(chain) | Meeting::Joined(chain) = met {
                        has[a] = chain;
                    }
                }
            }
        }

        for chain in &has[1..4] {
            assert_eq!(chain.hash(), has[0].hash(), "round {round}");
        }

        for id in &added {
            assert!(has[0].member(id).is_some());
        }
    }
}
