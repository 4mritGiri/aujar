use super::*;
use crate::notes::sync::{CODE, Gone, VaultHere, run, start, wifi};

struct Desk {
    dir: tempfile::TempDir,
    server: Server,
    arrived: Arc<AtomicUsize>,
}

impl Desk {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("notes.json");
        let vault = dir.path().join("vault");

        start(&file, dir.path(), "a long sync password", "Desk").unwrap();
        run(
            &file,
            VaultHere {
                path: &vault,
                key: None,
            },
            1,
            Gone::Ask,
        )
        .unwrap();

        // One of its own: tests run beside each other.
        let free = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = free.local_addr().unwrap().port();

        drop(free);
        change(&file, |book| book.port = port).unwrap();

        let arrived = Arc::new(AtomicUsize::new(0));
        let server = Server::start(&file, "Desk", {
            let arrived = Arc::clone(&arrived);

            move |heard| {
                if heard == Heard::Wrote {
                    arrived.fetch_add(1, Ordering::Relaxed);
                }
            }
        })
        .unwrap();

        Self {
            dir,
            server,
            arrived,
        }
    }

    fn file(&self) -> PathBuf {
        self.dir.path().join("notes.json")
    }

    fn invite(&self) -> Invite {
        self.server.invite(vec![Ipv4Addr::LOCALHOST]).unwrap()
    }

    fn joined(&self) -> (Invite, Welcome) {
        let invite = self.invite();
        let said = Phone::call(&invite)
            .unwrap()
            .ask(&Ask::Join("Tablet".into()))
            .unwrap();
        let welcome: Welcome = serde_json::from_slice(&said).unwrap();

        (welcome.next(&invite), welcome)
    }
}

struct Phone(TcpStream, Link);

impl Phone {
    fn call(invite: &Invite) -> Result<Self> {
        let mut stream = TcpStream::connect((invite.addresses[0], invite.port))?;
        let call = invite.call()?;

        write_frame(&mut stream, &call.hello)?;

        let part = read_frame(&mut stream, SHORT)?;

        Ok(Self(stream, call.answered(&part)?))
    }

    fn ask(&mut self, ask: &Ask) -> std::result::Result<Vec<u8>, String> {
        let sealed = self.1.seal(&ask.to_bytes()).unwrap();

        write_frame(&mut self.0, &sealed).map_err(|error| error.to_string())?;

        let said = read_frame(&mut self.0, LARGEST).map_err(|error| error.to_string())?;

        wifi::read_answer(&self.1.open(&said).unwrap()).map(<[u8]>::to_vec)
    }
}

#[test]
fn a_phone_is_let_in_once_with_the_code_and_then_with_its_own() {
    let desk = Desk::new();
    let invite = desk.invite();
    let read = Invite::read(invite.code().reveal()).unwrap();
    let mut phone = Phone::call(&read).unwrap();
    let mut late = Phone::call(&read).unwrap();
    let said = phone.ask(&Ask::Join("Tablet".into())).unwrap();
    let welcome: Welcome = serde_json::from_slice(&said).unwrap();

    assert_eq!(welcome.name, "Desk");
    assert!(welcome.code.reveal().starts_with(CODE));
    assert_eq!(
        welcome.lock,
        fs::read(desk.dir.path().join(NAME).join("key")).unwrap()
    );
    assert_eq!(desk.server.joined().as_deref(), Some("Tablet"));
    assert_eq!(desk.server.joined(), None);

    // The code is used up, also for a call that began before.
    assert!(late.ask(&Ask::Join("Other".into())).is_err());
    assert!(matches!(Phone::call(&read), Err(SyncError::Stranger)));
    assert_eq!(phones(&desk.file()).len(), 1);

    let mut again = Phone::call(&welcome.next(&read)).unwrap();
    let rows = again.ask(&Ask::List("devices".into())).unwrap();
    let rows: Vec<(String, u64, u64)> = serde_json::from_slice(&rows).unwrap();

    assert_eq!(rows.len(), 1);

    let ask = Ask::Read(vec![
        format!("devices/{}", rows[0].0),
        "objects/0123456789abcdef".into(),
        "key".into(),
    ]);
    let files = wifi::read_files(&again.ask(&ask).unwrap()).unwrap();

    assert_eq!(files[0].as_ref().unwrap().len() as u64, rows[0].1);
    assert_eq!(files[1], None);
    assert_eq!(files[2].as_ref(), Some(&welcome.lock));
}

#[test]
fn the_code_alone_gives_nothing_out() {
    let desk = Desk::new();
    let mut phone = Phone::call(&desk.invite()).unwrap();

    assert!(phone.ask(&Ask::List("devices".into())).is_err());
    assert!(phone.ask(&Ask::Join("After".into())).is_err());

    let invite = desk.invite();

    desk.server.uninvite();
    assert!(!desk.server.is_inviting());
    assert!(matches!(Phone::call(&invite), Err(SyncError::Stranger)));
}

#[test]
fn only_what_the_folder_can_hold_is_written() {
    let desk = Desk::new();
    let (invite, _) = desk.joined();
    let mut phone = Phone::call(&invite).unwrap();
    let state = State::load(&desk.file()).unwrap();
    let store = state.store().unwrap();
    let name = store.name_of(b"a note");
    let sealed = store.seal(&name, b"a note").unwrap();
    let mut write = |path: String, bytes: &[u8]| phone.ask(&Ask::Write(path, bytes.to_vec()));

    write(format!("objects/{name}"), &sealed).unwrap();
    assert_eq!(store.read_object(&name).unwrap(), b"a note");
    assert_eq!(desk.arrived.load(Ordering::Relaxed), 0);

    let other = store.name_of(b"another");

    // Not encrypted with the folder's key, under another name, or for this computer.
    assert!(write(format!("objects/{name}"), b"plain").is_err());
    assert!(write(format!("objects/{other}"), &sealed).is_err());
    assert!(
        write(
            format!("objects/{other}"),
            &store.seal(&other, b"no").unwrap()
        )
        .is_err()
    );

    let own = store.seal(&state.device, b"{}").unwrap();

    assert!(write(format!("devices/{}", state.device), &own).is_err());

    let device = "00112233445566aa";

    write(
        format!("devices/{device}"),
        &store.seal(device, b"{}").unwrap(),
    )
    .unwrap();
    assert_eq!(desk.arrived.load(Ordering::Relaxed), 1);
    assert_eq!(phones(&desk.file())[0].device, device);

    // Gone by itself, it is not on the list of what syncs either.
    phone.ask(&Ask::Leave).unwrap();
    assert!(phones(&desk.file()).is_empty());
    assert!(!store.sheet(device).exists());
}

#[test]
fn large_files_come_in_parts() {
    let desk = Desk::new();
    let (invite, _) = desk.joined();
    let mut phone = Phone::call(&invite).unwrap();
    let names = ["a", "b", "c"].map(|letter| format!("objects/{}", letter.repeat(16)));

    for name in &names {
        put(
            &desk.dir.path().join(NAME).join(name),
            &vec![7; TOGETHER * 2 / 3],
        )
        .unwrap();
    }

    let said = phone.ask(&Ask::Read(names.to_vec())).unwrap();

    assert_eq!(wifi::read_files(&said).unwrap().len(), 1);
}

#[test]
fn much_is_taken_only_after_something_short() {
    let desk = Desk::new();
    let (invite, _) = desk.joined();
    let store = State::load(&desk.file()).unwrap().store().unwrap();
    let photo = vec![7; 20_000];
    let name = store.name_of(&photo);
    let write = Ask::Write(
        format!("objects/{name}"),
        store.seal(&name, &photo).unwrap(),
    );

    assert!(Phone::call(&invite).unwrap().ask(&write).is_err());

    // What the page says first.
    let mut phone = Phone::call(&invite).unwrap();

    assert_eq!(phone.ask(&Ask::Read(Vec::new())), Ok(Vec::new()));
    phone.ask(&write).unwrap();
    assert_eq!(store.read_object(&name).unwrap(), photo);
}

#[test]
fn one_taken_off_the_list_is_a_stranger() {
    let desk = Desk::new();
    let (invite, _) = desk.joined();
    let mut phone = Phone::call(&invite).unwrap();

    remove(&desk.file(), &phones(&desk.file())[0].id).unwrap();
    assert!(phone.ask(&Ask::List("devices".into())).is_err());
    assert!(matches!(Phone::call(&invite), Err(SyncError::Stranger)));

    // It can go by itself too.
    let (invite, _) = desk.joined();

    Phone::call(&invite).unwrap().ask(&Ask::Leave).unwrap();
    assert!(phones(&desk.file()).is_empty());
}

#[test]
fn who_does_not_know_the_secret_gets_no_answer() {
    let desk = Desk::new();
    let invite = desk.invite();
    let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, invite.port)).unwrap();
    let call = invite.call().unwrap();

    // The id can be heard on the network; the rest cannot be made from it.
    write_frame(&mut stream, &call.hello).unwrap();
    read_frame(&mut stream, SHORT).unwrap();
    write_frame(&mut stream, &[0; 80]).unwrap();
    assert!(read_frame(&mut stream, SHORT).is_err());

    // Nor may it send a lot.
    let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, invite.port)).unwrap();

    stream.write_all(&u32::MAX.to_be_bytes()).unwrap();
    assert!(read_frame(&mut stream, SHORT).is_err());
}

#[test]
fn a_computer_that_moved_is_found_by_its_phones_only() {
    let desk = Desk::new();
    let (invite, _) = desk.joined();
    let socket = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let mut packet = [0; 64];

    socket
        .set_read_timeout(Some(Duration::from_millis(400)))
        .unwrap();
    socket
        .send_to(&invite.find(), (Ipv4Addr::LOCALHOST, invite.port))
        .unwrap();

    let (length, _) = socket.recv_from(&mut packet).unwrap();

    assert_eq!(invite.found(&packet[..length]), Some(desk.server.port()));

    let stranger = Invite::new(invite.port, Vec::new()).unwrap();

    assert_eq!(stranger.found(&packet[..length]), None);
    socket
        .send_to(&stranger.find(), (Ipv4Addr::LOCALHOST, invite.port))
        .unwrap();
    assert!(socket.recv_from(&mut packet).is_err());
}

#[test]
fn it_stops_and_starts_at_the_same_port() {
    let desk = Desk::new();
    let (port, file) = (desk.server.port(), desk.file());
    let Desk { dir, server, .. } = desk;

    drop(server);
    assert!(TcpStream::connect((Ipv4Addr::LOCALHOST, port)).is_err());

    let server = Server::start(&file, "Desk", |_| {}).unwrap();

    assert_eq!(server.port(), port);
    drop(server);
    drop(dir);
}
