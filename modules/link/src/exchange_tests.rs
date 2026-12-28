use super::*;
use crate::{channel::tests::wire, keys::to_32, members::Kind};
use std::{net::TcpStream, path::PathBuf, sync::Mutex};

/// Sheets that are lists of names, not encrypted; contents are named by their hash.
#[derive(Default)]
pub(crate) struct Shelf {
    own: Mutex<String>,
    sheets: Mutex<BTreeMap<String, Vec<u8>>>,
    contents: Mutex<BTreeMap<String, Vec<u8>>>,
    keys: Mutex<Vec<Key>>,
    /// See [`Files::was_put_back`].
    later: Mutex<Option<Vec<u8>>>,
}

fn name_of(bytes: &[u8]) -> String {
    hex(&hash(&[bytes]))
}

impl Shelf {
    /// Have `texts`, and say so.
    pub(crate) fn write(&self, texts: &[&str]) {
        let names: Vec<String> = texts.iter().map(|text| name_of(text.as_bytes())).collect();

        for text in texts {
            self.contents
                .lock()
                .unwrap()
                .insert(name_of(text.as_bytes()), text.as_bytes().to_vec());
        }

        self.sheets.lock().unwrap().insert(
            self.own.lock().unwrap().clone(),
            names.join("\n").into_bytes(),
        );
    }

    pub(crate) fn texts(&self) -> Vec<String> {
        let mut texts: Vec<String> = self
            .contents
            .lock()
            .unwrap()
            .values()
            .map(|bytes| String::from_utf8(bytes.clone()).unwrap())
            .collect();

        texts.sort();
        texts
    }
}

impl Files for Shelf {
    fn use_keys(&self, keys: &[Key]) -> io::Result<()> {
        *self.keys.lock().unwrap() = keys.to_vec();
        Ok(())
    }

    fn own(&self) -> Vec<String> {
        vec![self.own.lock().unwrap().clone()]
    }

    fn sheet(&self, id: &str) -> Option<Vec<u8>> {
        self.sheets.lock().unwrap().get(id).cloned()
    }

    fn is_sheet(&self, _: &str, bytes: &[u8]) -> bool {
        std::str::from_utf8(bytes).is_ok()
    }

    fn put_sheet(&self, id: &str, bytes: &[u8]) -> io::Result<()> {
        self.sheets.lock().unwrap().insert(id.into(), bytes.into());
        Ok(())
    }

    fn was_put_back(&self, _: &str, bytes: &[u8]) -> io::Result<()> {
        *self.later.lock().unwrap() = Some(bytes.into());
        Ok(())
    }

    fn missing(&self, new: &[(String, Vec<u8>)]) -> Vec<String> {
        let sheets = self.sheets.lock().unwrap();
        let here = self.contents.lock().unwrap();

        sheets
            .values()
            .chain(new.iter().map(|(_, bytes)| bytes))
            .flat_map(|bytes| std::str::from_utf8(bytes).unwrap().lines())
            .filter(|name| !here.contains_key(*name))
            .map(str::to_owned)
            .collect()
    }

    fn content(&self, name: &str) -> Option<Vec<u8>> {
        self.contents.lock().unwrap().get(name).cloned()
    }

    fn put_content(&self, name: &str, bytes: &[u8]) -> io::Result<bool> {
        let fits = name_of(bytes) == name;

        if fits {
            self.contents
                .lock()
                .unwrap()
                .insert(name.into(), bytes.into());
        }

        Ok(fits)
    }

    fn largest(&self) -> usize {
        10_000_000
    }
}

pub(crate) struct Bench {
    dir: tempfile::TempDir,
}

impl Bench {
    pub(crate) fn new() -> Self {
        Self {
            dir: tempfile::tempdir().unwrap(),
        }
    }

    pub(crate) fn path(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }

    pub(crate) fn device(book: Book, name: &str) -> Device<Shelf> {
        let shelf = Shelf::default();

        *shelf.own.lock().unwrap() = format!("sheet of {name}");
        Device::new(book, shelf).unwrap()
    }

    pub(crate) fn first(&self, name: &str) -> Device<Shelf> {
        Self::device(Book::found(&self.path(name), name, None).unwrap(), name)
    }

    pub(crate) fn joins(&self, host: &Device<Shelf>, name: &str, kind: Kind) -> Device<Shelf> {
        let me = Identity::new().unwrap();

        host.change(|book| book.add(Member::new(&me, name, kind)))
            .unwrap();

        let chain = host.book().chain.clone();

        Self::device(
            Book::joined(&self.path(name), me, name, kind, chain).unwrap(),
            name,
        )
    }
}

fn talk(from: &Device<Shelf>, to: &Device<Shelf>) -> (Result<Talked>, Result<Talked>) {
    let (here, mut there) = wire();
    let key = to_32(&to.book().me.public().call).unwrap();

    std::thread::scope(|scope| {
        let answers = scope.spawn(move || {
            there.read_exact(&mut [0; 4])?;

            let me = to.book().me.clone();
            let mut channel = Channel::answer(there, &me)?;

            to.answer(&mut channel)
        });
        let called = (|| {
            let me = from.book().me.clone();
            let mut channel: Channel<TcpStream> = Channel::call(here, &me, &key)?;

            from.call(&mut channel)
        })();

        (called, answers.join().unwrap())
    })
}

fn meet(from: &Device<Shelf>, to: &Device<Shelf>) -> (Talked, Talked) {
    let (a, b) = talk(from, to);

    (a.unwrap(), b.unwrap())
}

#[test]
fn both_have_the_same_afterwards_and_pass_it_on() {
    let bench = Bench::new();
    let a = bench.first("A");
    let b = bench.joins(&a, "B", Kind::Computer);
    let phone = bench.joins(&a, "Phone", Kind::Phone);

    a.files.write(&["one", "two"]);
    b.files.write(&["three"]);

    let (here, there) = meet(&a, &b);

    assert!(here.got && there.got);
    assert_eq!(a.files.texts(), ["one", "three", "two"]);
    assert_eq!(b.files.texts(), a.files.texts());

    let (here, there) = meet(&b, &a);

    assert!(!here.got && !there.got);

    // B has not heard of the phone from A, but sees that A let it in; and it has what A wrote.
    let (here, there) = meet(&phone, &b);

    assert!(here.got && !there.got);
    assert_eq!(phone.files.texts(), a.files.texts());

    // A lot, in pieces, one of them large.
    let large = "x".repeat(6_000_000);
    let many: Vec<String> = (0..1000).map(|n| format!("note {n}")).collect();
    let mut texts: Vec<&str> = many.iter().map(String::as_str).collect();

    texts.push(&large);
    phone.files.write(&texts);
    meet(&phone, &a);
    assert_eq!(a.files.texts(), phone.files.texts());
    assert!(a.book().not_told().is_empty() || a.book().not_told() == ["B"]);
}

#[test]
fn a_removed_device_is_told_and_gets_nothing() {
    let bench = Bench::new();
    let a = bench.first("A");
    let b = bench.joins(&a, "B", Kind::Computer);
    let c = bench.joins(&a, "C", Kind::Computer);

    a.files.write(&["one"]);
    meet(&b, &a);
    a.change(|book| book.remove(&c.book().id())).unwrap();
    assert_eq!(a.files.keys.lock().unwrap().len(), 2);
    a.files.write(&["one", "secret"]);

    let (told, _) = talk(&c, &a);

    assert!(matches!(told, Err(LinkError::Removed)));
    assert_eq!(c.book().removed.as_deref(), Some("A"));
    assert!(c.files.texts().is_empty());
    assert!(!c.book().may_change());

    // B learns it from A, and so do the keys.
    assert_eq!(a.book().not_told(), ["B"]);
    assert!(meet(&a, &b).1.list);
    assert_eq!(b.files.keys.lock().unwrap().len(), 2);
    assert!(a.book().not_told().is_empty());
}

#[test]
fn a_stranger_gets_nothing() {
    let bench = Bench::new();
    let a = bench.first("A");
    let other = bench.first("Evil");

    a.files.write(&["one"]);

    // It knows the key of A, and says that A belongs to it.
    let card = a.book().chain.members()[0].clone();

    other.change(|book| book.add(card)).unwrap();

    let (called, answered) = talk(&other, &a);

    assert!(called.is_err() && answered.is_err());
    assert!(other.files.texts().is_empty());
    assert_eq!(a.book().chain.members().len(), 1);
}

#[test]
fn an_old_or_foreign_sheet_is_not_taken() {
    let bench = Bench::new();
    let a = bench.first("A");
    let b = bench.joins(&a, "B", Kind::Computer);
    let c = bench.joins(&a, "C", Kind::Computer);

    a.files.write(&["old"]);
    meet(&a, &b);

    let (old, bytes) = (
        b.book().covers["sheet of A"].clone(),
        b.files.sheet("sheet of A").unwrap(),
    );

    a.files.write(&["new"]);
    meet(&a, &c);

    // B still has the old one, and tells C.
    meet(&b, &c);
    assert_eq!(
        c.files.sheet("sheet of A").unwrap(),
        name_of(b"new").into_bytes()
    );
    assert_eq!(b.files.sheet("sheet of A"), c.files.sheet("sheet of A"));

    // B gives out the old one again, as if it were newer; and one of its own in A's name.
    let mut raised = old.clone();

    raised.revision = 99;

    let me = b.book().me.clone();
    let mut own = Cover::new(&me, "sheet of A", b"nothing", None, "s").unwrap();

    own.revision = 99;
    own.signature = me.sign(SIGNED, &own.text("sheet of A").unwrap());

    for cover in [old, raised, own] {
        b.files
            .put_sheet(
                "sheet of A",
                if cover.revision == 99 {
                    b"nothing"
                } else {
                    &bytes
                },
            )
            .unwrap();
        b.book().covers.insert("sheet of A".into(), cover);

        let _ = talk(&c, &b);

        assert_eq!(
            c.files.sheet("sheet of A").unwrap(),
            name_of(b"new").into_bytes()
        );
        assert_eq!(
            a.files.sheet("sheet of A").unwrap(),
            name_of(b"new").into_bytes()
        );
    }
}

#[test]
fn a_device_from_a_backup_gets_its_own_later_sheet() {
    let bench = Bench::new();
    let a = bench.first("A");
    let b = bench.joins(&a, "B", Kind::Computer);

    a.files.write(&["one"]);
    meet(&a, &b);

    let backup = std::fs::read(bench.path("A")).unwrap();

    a.files.write(&["one", "two"]);
    meet(&a, &b);

    let later = a.files.sheet("sheet of A").unwrap();

    // Put back. It writes much more than B knows of, and calls.
    std::fs::write(bench.path("A"), backup).unwrap();

    let again = Bench::device(Book::open(&bench.path("A")).unwrap().unwrap(), "A");

    for text in ["one", "three", "four", "five"] {
        again.files.write(&[text]);
        again.sign().unwrap();
    }

    let (here, there) = meet(&again, &b);

    assert!(here.got && !there.got);
    assert_eq!(again.files.later.lock().unwrap().take().unwrap(), later);
    assert_eq!(b.files.sheet("sheet of A").unwrap(), later);
}

#[test]
fn a_program_that_started_many_times_is_still_followed() {
    let me = Identity::new().unwrap();
    let mut cover = Cover::new(&me, "s", b"0", None, "0").unwrap();
    let first = cover.clone();

    for start in 1..100 {
        let next = Cover::new(&me, "s", b"n", Some(&cover), &start.to_string()).unwrap();

        assert!(next.follows(&cover) && !cover.follows(&next));
        cover = next;
    }

    assert!(cover.follows(&first));
    assert_eq!(cover.starts.len(), STARTS);
}

#[test]
fn what_is_not_a_conversation_ends_it() {
    let bench = Bench::new();
    let a = bench.first("A");
    let b = bench.joins(&a, "B", Kind::Computer);

    a.files.write(&["one"]);

    for words in [&b""[..], b"{}", b"null", &[255; 3000], &[b'['; 4000]] {
        let (here, mut there) = wire();
        let (me, to) = (b.book().me.clone(), a.book().me.public().call);

        std::thread::scope(|scope| {
            scope.spawn(|| {
                there.read_exact(&mut [0; 4]).unwrap();

                let me = a.book().me.clone();
                let mut channel = Channel::answer(there, &me).unwrap();

                assert!(a.answer(&mut channel).is_err());
            });

            let mut channel = Channel::call(here, &me, &to_32(&to).unwrap()).unwrap();

            channel.send(words).unwrap();
        });
    }

    assert_eq!(take_files(&[1, 0, 0, 0, 9, 1]), None);
    assert_eq!(take_files(&[]), Some(vec![]));
    // Afterwards it still answers.
    meet(&b, &a);
}
