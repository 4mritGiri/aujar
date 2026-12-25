//! `aujar browser`: passwords of the vault in browsers. A browser starts `aujar` itself to talk to
//! Aujar ("native messaging"), when a small file in its settings says so; that file and the
//! extension are written here. What the extension asks is handed on to the window, where the
//! unlocked vault is; see `aujar_vault::browser`.

use crate::{cli::BrowserAction, socket::resolve_socket};
use anyhow::{Context, Result, bail};
use aujar_config::platform::{Os, home_dir};
use aujar_vault::browser::{Browsers, FIREFOX_ID, HOST, LONGEST};
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    time::Duration,
};

/// The extension in browsers made from Chromium. It follows from the `key` in its manifest.
const CHROMIUM_ID: &str = "alopkflconpaedclbhdibhmamgjgaemp";
/// Longer than the window takes to answer.
const PATIENCE: Duration = Duration::from_secs(25);
const PACKED: &str = "aujar-passwords.xpi";

macro_rules! extension_files {
    ($($name:literal),+ $(,)?) => {
        &[$((
            $name,
            include_bytes!(concat!("../../../integrations/browser/", $name)) as &[u8],
        )),+]
    };
}

const FILES: &[(&str, &[u8])] = extension_files![
    "manifest.json",
    "background.js",
    "fields.js",
    "content.js",
    "popup.html",
    "popup.css",
    "popup.js",
    "icon-48.png",
    "icon-128.png",
];

// ---- Started by a browser --------------------------------------------------------------------

/// Whether a browser started this program: Chromium says which extension asks, Firefox where its
/// file is and then the extension.
pub fn is_host(args: &[String]) -> bool {
    match args {
        [first, ..] if first.starts_with("chrome-extension://") => true,
        [file, id, ..] => id == FIREFOX_ID && file.ends_with(".json"),
        _ => false,
    }
}

/// One message: its length as four bytes, then JSON. `None` at the end.
fn read_message(from: &mut impl Read) -> Result<Option<String>> {
    let mut length = [0; 4];

    match from.read_exact(&mut length) {
        Err(error) if error.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(None),
        result => result?,
    }

    let length = u32::from_ne_bytes(length) as usize;

    anyhow::ensure!(length <= LONGEST, "the browser's message is too long");

    let mut text = vec![0; length];

    from.read_exact(&mut text)?;
    // A line for the window: JSON has no line breaks that matter.
    Ok(Some(String::from_utf8(text)?.replace(['\n', '\r'], " ")))
}

fn write_message(to: &mut impl Write, text: &str) -> Result<()> {
    to.write_all(&u32::try_from(text.len())?.to_ne_bytes())?;
    to.write_all(text.as_bytes())?;
    to.flush()?;
    Ok(())
}

/// Hand messages on until the browser closes the pipe. Nothing else may be printed.
pub async fn host() -> Result<()> {
    let socket = aujar_ipc::browser_socket(&resolve_socket());

    while let Some(line) = read_message(&mut std::io::stdin().lock())? {
        let asked = tokio::time::timeout(PATIENCE, aujar_ipc::ask_line(&socket, &line)).await;
        let reply = match asked {
            Ok(Ok(reply)) if !reply.is_empty() => reply,
            _ => r#"{"answer":"closed"}"#.to_owned(),
        };

        write_message(&mut std::io::stdout().lock(), &reply)?;
    }

    Ok(())
}

// ---- Setting up ------------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Family {
    Firefox,
    Chromium,
}

/// A browser, and where it looks for the file.
#[derive(Debug, PartialEq, Eq)]
struct Place {
    name: &'static str,
    family: Family,
    /// It is there when the browser was ever used.
    sign: PathBuf,
    hosts: PathBuf,
}

/// The browsers known on Linux and macOS.
fn places(os: Os, home: &Path, config: &Path) -> Vec<Place> {
    use Family::{Chromium, Firefox};

    let place = |name, family, sign: &str, hosts: &str| Place {
        name,
        family,
        sign: home.join(sign),
        hosts: home.join(hosts),
    };
    let chromium = |name, folder: &str| {
        place(
            name,
            Chromium,
            folder,
            &format!("{folder}/NativeMessagingHosts"),
        )
    };

    if os == Os::MacOs {
        const APPS: &str = "Library/Application Support";

        return vec![
            place(
                "Firefox",
                Firefox,
                &format!("{APPS}/Firefox"),
                &format!("{APPS}/Mozilla/NativeMessagingHosts"),
            ),
            chromium("Google Chrome", &format!("{APPS}/Google/Chrome")),
            chromium("Chromium", &format!("{APPS}/Chromium")),
            chromium("Brave", &format!("{APPS}/BraveSoftware/Brave-Browser")),
            chromium("Microsoft Edge", &format!("{APPS}/Microsoft Edge")),
            chromium("Vivaldi", &format!("{APPS}/Vivaldi")),
        ];
    }

    // Joined to `home`, an absolute path replaces it.
    let config = |folder: &str| config.join(folder).display().to_string();
    let firefox = ".mozilla/native-messaging-hosts";

    vec![
        place("Firefox", Firefox, ".mozilla", firefox),
        place("Firefox", Firefox, &config("mozilla"), firefox),
        place("Firefox", Firefox, "snap/firefox", firefox),
        chromium("Google Chrome", &config("google-chrome")),
        chromium("Chromium", &config("chromium")),
        chromium("Chromium", "snap/chromium/common/chromium"),
        chromium("Brave", &config("BraveSoftware/Brave-Browser")),
        chromium("Microsoft Edge", &config("microsoft-edge")),
        chromium("Vivaldi", &config("vivaldi")),
    ]
}

/// Where Linux browsers have their settings.
fn config_dir(home: &Path) -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .unwrap_or_else(|| home.join(".config"))
}

/// Those that are used here, each file once.
fn found(os: Os, home: &Path, config: &Path) -> Vec<Place> {
    let mut found: Vec<Place> = Vec::new();

    for place in places(os, home, config) {
        if place.sign.is_dir() && !found.iter().any(|other| other.hosts == place.hosts) {
            found.push(place);
        }
    }

    found
}

/// Where Windows' browsers look, in `HKEY_CURRENT_USER`.
const KEYS: &[(&str, Family, &str)] = &[
    ("Firefox", Family::Firefox, r"SOFTWARE\Mozilla"),
    ("Google Chrome", Family::Chromium, r"SOFTWARE\Google\Chrome"),
    ("Chromium", Family::Chromium, r"SOFTWARE\Chromium"),
    (
        "Microsoft Edge",
        Family::Chromium,
        r"SOFTWARE\Microsoft\Edge",
    ),
];

fn key_of(folder: &str) -> String {
    format!(r"HKCU\{folder}\NativeMessagingHosts\{HOST}")
}

fn reg(args: &[&str]) -> Result<bool> {
    let output = std::process::Command::new("reg")
        .args(args)
        .output()
        .context("could not run reg")?;

    Ok(output.status.success())
}

/// The file that lets a browser start `program`, only for Aujar's extension.
fn host_file(family: Family, program: &Path) -> Result<Vec<u8>> {
    let mut file = serde_json::json!({
        "name": HOST,
        "description": "Passwords from the Aujar vault",
        "path": program,
        "type": "stdio",
    });

    match family {
        Family::Firefox => file["allowed_extensions"] = serde_json::json!([FIREFOX_ID]),
        Family::Chromium => {
            file["allowed_origins"] =
                serde_json::json!([format!("chrome-extension://{CHROMIUM_ID}/")]);
        }
    }

    Ok(serde_json::to_vec_pretty(&file)?)
}

/// Write `bytes` unless they are there already.
fn write(path: &Path, bytes: &[u8]) -> Result<()> {
    if fs::read(path).is_ok_and(|there| there == bytes) {
        return Ok(());
    }

    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)
            .with_context(|| format!("could not make {}", folder.display()))?;
    }

    fs::write(path, bytes).with_context(|| format!("could not write {}", path.display()))
}

fn extension_dir() -> PathBuf {
    aujar_vault::data_dir().join("browser-extension")
}

/// The extension as a folder, and as one file beside it.
fn write_extension(folder: &Path) -> Result<PathBuf> {
    for (name, bytes) in FILES {
        write(&folder.join(name), bytes)?;
    }

    let packed = folder.with_file_name(PACKED);

    write(&packed, &zip_for_firefox()?)?;
    Ok(packed)
}

/// Let the browsers here start this program. Says which.
fn connect() -> Result<Vec<&'static str>> {
    let program = std::env::current_exe().context("cannot find this program")?;

    if Os::current() == Os::Windows {
        let mut names = Vec::new();

        for (name, family, folder) in KEYS {
            let file = aujar_vault::data_dir().join("browser-hosts").join(format!(
                "{}.json",
                if *family == Family::Firefox {
                    "firefox"
                } else {
                    "chromium"
                }
            ));

            write(&file, &host_file(*family, &program)?)?;

            if reg(&[
                "add",
                &key_of(folder),
                "/ve",
                "/t",
                "REG_SZ",
                "/d",
                &file.display().to_string(),
                "/f",
            ])? {
                names.push(*name);
            }
        }

        return Ok(names);
    }

    let home = home_dir().context("the home directory is unknown")?;
    let found = found(Os::current(), &home, &config_dir(&home));

    for place in &found {
        write(
            &place.hosts.join(format!("{HOST}.json")),
            &host_file(place.family, &program)?,
        )?;
    }

    Ok(found.iter().map(|place| place.name).collect())
}

/// Take back what [`connect`] and [`write_extension`] wrote.
fn disconnect() -> Result<()> {
    let gone = |result: std::io::Result<()>| match result {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    };

    if Os::current() == Os::Windows {
        for (_, _, folder) in KEYS {
            reg(&["delete", &key_of(folder), "/f"])?;
        }

        gone(fs::remove_dir_all(
            aujar_vault::data_dir().join("browser-hosts"),
        ))?;
    } else {
        let home = home_dir().context("the home directory is unknown")?;

        for place in places(Os::current(), &home, &config_dir(&home)) {
            gone(fs::remove_file(place.hosts.join(format!("{HOST}.json"))))?;
        }
    }

    let folder = extension_dir();

    // Only what was put there.
    for (name, _) in FILES {
        gone(fs::remove_file(folder.join(name)))?;
    }

    let _ = fs::remove_dir(&folder);

    gone(fs::remove_file(folder.with_file_name(PACKED)))?;
    Ok(())
}

/// After an update: where it was set up, the extension's files and the path of this program are
/// brought up to date.
pub fn refresh() -> Result<()> {
    if extension_dir().join("manifest.json").is_file() {
        write_extension(&extension_dir())?;
        connect()?;
    }

    Ok(())
}

pub fn run(action: BrowserAction) -> Result<()> {
    match action {
        BrowserAction::Install => {
            let folder = extension_dir();
            let packed = write_extension(&folder)?;
            let names = connect()?;

            if names.is_empty() {
                bail!("no browser was found that Aujar knows (Flatpak ones cannot start it)");
            }

            println!("Ready for {}.", names.join(", "));
            println!();
            println!("Now add the extension to the browser:");
            println!("- Chrome, Chromium, Brave, Edge, Vivaldi: open chrome://extensions, turn on");
            println!("  Developer mode, choose \"Load unpacked\" and this folder:");
            println!("  {}", folder.display());
            println!("- Firefox, until it is closed: open about:debugging#/runtime/this-firefox,");
            println!("  choose \"Load Temporary Add-on\" and this file:");
            println!("  {}", packed.display());
            println!("  To keep it there Firefox wants it signed: see docs/NOTES_AND_VAULT.md.");
            println!();
            println!("Then click its button in the browser, and Connect.");
        }
        BrowserAction::Remove => {
            disconnect()?;
            println!("Browsers cannot start Aujar any more. Remove the extension in the browser.");
        }
        BrowserAction::Status => {
            let set_up = extension_dir().join("manifest.json").is_file();
            let browsers = Browsers::open(&aujar_vault::browsers_path())?;

            println!(
                "Set up: {}",
                if set_up {
                    "yes"
                } else {
                    "no (aujar browser install)"
                }
            );

            if browsers.all().is_empty() {
                println!("No browser was let in.");
            }

            for browser in browsers.all() {
                println!("Let in: {}", browser.name);
            }
        }
        BrowserAction::Extension { folder } => {
            let folder = std::path::absolute(folder)?;
            let packed = write_extension(&folder)?;

            println!("{}\n{}", folder.display(), packed.display());
        }
    }

    Ok(())
}

// ---- One file --------------------------------------------------------------------------------

/// The file is for Firefox, which warns about Chromium's `key` in the manifest.
fn zip_for_firefox() -> Result<Vec<u8>> {
    let mut manifest: serde_json::Value = serde_json::from_slice(FILES[0].1)?;

    if let Some(manifest) = manifest.as_object_mut() {
        manifest.remove("key");
    }

    let manifest = serde_json::to_vec_pretty(&manifest)?;
    let mut files = FILES.to_vec();

    files[0].1 = &manifest;
    zip(&files)
}

fn crc32(bytes: &[u8]) -> u32 {
    !bytes.iter().fold(u32::MAX, |crc, byte| {
        (0..8).fold(crc ^ u32::from(*byte), |crc, _| {
            (crc >> 1) ^ (0xEDB8_8320 & 0_u32.wrapping_sub(crc & 1))
        })
    })
}

/// A ZIP file with `files` as they are, not compressed.
fn zip(files: &[(&str, &[u8])]) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    let mut list = Vec::new();

    for (name, bytes) in files {
        let at = u32::try_from(out.len())?;
        let size = u32::try_from(bytes.len())?.to_le_bytes();
        // Version 2.0, no flags, stored, 1 January 1980.
        let mut facts = vec![20, 0, 0, 0, 0, 0, 0, 0, 0x21, 0];

        facts.extend(crc32(bytes).to_le_bytes());
        facts.extend(size);
        facts.extend(size);
        facts.extend(u16::try_from(name.len())?.to_le_bytes());
        facts.extend([0, 0]);

        out.extend(b"PK\x03\x04");
        out.extend(&facts);
        out.extend(name.as_bytes());
        out.extend(*bytes);

        list.extend(b"PK\x01\x02\x14\x00");
        list.extend(&facts);
        // No comment, first disk, no attributes.
        list.extend([0; 10]);
        list.extend(at.to_le_bytes());
        list.extend(name.as_bytes());
    }

    let count = u16::try_from(files.len())?.to_le_bytes();
    let at = u32::try_from(out.len())?;

    out.extend(&list);
    out.extend(b"PK\x05\x06\0\0\0\0");
    out.extend(count);
    out.extend(count);
    out.extend(u32::try_from(list.len())?.to_le_bytes());
    out.extend(at.to_le_bytes());
    out.extend([0, 0]);
    Ok(out)
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    fn args(args: &[&str]) -> Vec<String> {
        args.iter().map(|arg| (*arg).to_owned()).collect()
    }

    #[test]
    fn it_knows_when_a_browser_started_it() {
        assert!(is_host(&args(&["chrome-extension://abc/"])));
        assert!(is_host(&args(&[
            "chrome-extension://abc/",
            "--parent-window=0"
        ])));
        assert!(is_host(&args(&["/home/sita/.mozilla/x.json", FIREFOX_ID])));
        assert!(!is_host(&args(&[])));
        assert!(!is_host(&args(&["browser", "install"])));
        assert!(!is_host(&args(&["search", FIREFOX_ID])));
    }

    #[test]
    fn messages_have_their_length_in_front() {
        let mut bytes = Vec::new();

        write_message(&mut bytes, "{\"ask\":\n\"new\"}").unwrap();
        assert_eq!(bytes[..4], 14_u32.to_ne_bytes());

        let mut from = bytes.as_slice();

        assert_eq!(
            read_message(&mut from).unwrap().as_deref(),
            Some("{\"ask\": \"new\"}")
        );
        assert_eq!(read_message(&mut from).unwrap(), None);
        // One that says it is huge is not waited for.
        assert!(read_message(&mut [0xff; 8].as_slice()).is_err());
    }

    #[test]
    fn only_browsers_that_are_there_get_a_file() {
        let home = std::env::temp_dir().join(format!("aujar-browsers-{}", std::process::id()));

        fs::create_dir_all(home.join("snap/firefox")).unwrap();
        fs::create_dir_all(home.join(".mozilla")).unwrap();
        fs::create_dir_all(home.join(".config/chromium")).unwrap();

        let names: Vec<_> = found(Os::Linux, &home, &home.join(".config"))
            .iter()
            .map(|place| place.name)
            .collect();

        assert_eq!(names, ["Firefox", "Chromium"]);
        fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn the_file_lets_in_only_the_extension() {
        let text = |family| {
            String::from_utf8(host_file(family, Path::new("/usr/bin/aujar")).unwrap()).unwrap()
        };

        assert!(text(Family::Firefox).contains(FIREFOX_ID));
        assert!(!text(Family::Firefox).contains("allowed_origins"));
        assert!(text(Family::Chromium).contains(&format!("chrome-extension://{CHROMIUM_ID}/")));
    }

    #[test]
    fn the_extension_has_the_names_aujar_knows() {
        let manifest: serde_json::Value = serde_json::from_slice(FILES[0].1).unwrap();
        let background = String::from_utf8_lossy(FILES[1].1);

        assert_eq!(
            manifest["browser_specific_settings"]["gecko"]["id"],
            FIREFOX_ID
        );
        assert!(background.contains(&format!("'{HOST}'")));
    }

    #[test]
    fn firefox_gets_no_key() {
        let zip = zip_for_firefox().unwrap();
        let text = String::from_utf8_lossy(&zip);

        assert_eq!(FILES[0].0, "manifest.json");
        assert!(text.contains(FIREFOX_ID));
        assert!(!text.contains("\"key\":"));
    }

    #[test]
    fn a_zip_file() {
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);

        let zip = zip(&[("a.txt", b"one"), ("b.txt", b"two")]).unwrap();

        assert!(zip.starts_with(b"PK\x03\x04"));
        assert_eq!(zip.len(), 2 * (30 + 5 + 3) + 2 * (46 + 5) + 22);
    }
}

// endregion: --- Tests
