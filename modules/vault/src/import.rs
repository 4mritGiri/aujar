//! Passwords from another manager's CSV export: Google Password Manager, Chrome, Edge, Brave,
//! Firefox, Bitwarden, LastPass, 1Password, KeePassXC and others that name their columns alike.
//! Also the vault as CSV, to move away again.

use crate::{Item, Kind, Secret};

/// The largest file read.
pub const MAX_FILE: u64 = 20 * 1024 * 1024;

/// CSV (RFC 4180): quoted fields may hold commas, line breaks and doubled quotes.
fn rows(text: &str) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut chars = text.trim_start_matches('\u{feff}').chars().peekable();

    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                chars.next();
                field.push('"');
            }
            '"' if quoted => quoted = false,
            '"' if field.is_empty() => quoted = true,
            ',' if !quoted => row.push(std::mem::take(&mut field)),
            '\r' if !quoted && chars.peek() == Some(&'\n') => {}
            '\n' if !quoted => {
                row.push(std::mem::take(&mut field));
                rows.push(std::mem::take(&mut row));
            }
            _ => field.push(c),
        }
    }

    if !field.is_empty() || !row.is_empty() {
        row.push(field);
        rows.push(row);
    }

    rows
}

/// The site's name for entries without one: `https://www.mail.com/in` → `mail.com`.
fn host(url: &str) -> &str {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    let host = rest.split(['/', '?', '#']).next().unwrap_or(rest);
    let host = host.rsplit_once('@').map_or(host, |(_, host)| host);

    host.strip_prefix("www.").unwrap_or(host)
}

/// The entries in a CSV export, or why it cannot be read.
pub fn from_csv(text: &str) -> Result<Vec<Item>, String> {
    let mut rows = rows(text).into_iter();
    let header: Vec<String> = rows
        .next()
        .unwrap_or_default()
        .iter()
        .map(|name| name.trim().to_lowercase())
        .collect();
    let column = |names: &[&str]| {
        names
            .iter()
            .find_map(|name| header.iter().position(|column| column == name))
    };
    let password = column(&["password", "login_password"])
        .ok_or("No \u{201c}password\u{201d} column: is this a passwords CSV export?")?;
    let title = column(&["name", "title", "account"]);
    let url = column(&["url", "login_uri", "website", "web site", "urls", "origin"]);
    let username = column(&[
        "username",
        "login_username",
        "user name",
        "login name",
        "login",
    ]);
    let notes = column(&["note", "notes", "extra", "comments"]);
    let totp = column(&["totp", "login_totp", "otpauth", "otp"]);
    let mut items = Vec::new();

    for row in rows {
        let get = |index: Option<usize>| {
            index
                .and_then(|index| row.get(index))
                .map(|text| text.trim())
                .unwrap_or_default()
        };
        let secret = row.get(password).map(String::as_str).unwrap_or_default();
        let (url, username, notes) = (get(url), get(username), get(notes));

        if secret.is_empty() && username.is_empty() && notes.is_empty() {
            continue;
        }

        let title = match get(title) {
            "" if host(url).is_empty() => "Untitled",
            "" => host(url),
            title => title,
        };

        items.push(Item {
            // Bitwarden and LastPass export secure notes as rows without a sign-in.
            kind: if secret.is_empty() && username.is_empty() {
                Kind::Note
            } else {
                Kind::Login
            },
            title: title.to_owned(),
            username: username.to_owned(),
            password: Secret::new(secret),
            // LastPass writes this address for secure notes.
            url: if url == "http://sn" { "" } else { url }.to_owned(),
            totp: Secret::new(get(totp)),
            notes: Secret::new(notes),
            ..Item::default()
        });
    }

    Ok(items)
}

/// Every login and private note as CSV, in the columns Google and Chrome import. Not encrypted.
/// These have no place for cards and addresses, so those are left out.
pub fn to_csv<'a>(items: impl IntoIterator<Item = &'a Item>) -> Secret {
    let quote = |text: &str| format!("\"{}\"", text.replace('"', "\"\""));
    let mut csv = String::from("name,url,username,password,note,totp\n");

    for item in items {
        if matches!(item.kind, Kind::Card | Kind::Address) {
            continue;
        }

        let fields = [
            quote(&item.title),
            quote(&item.url),
            quote(&item.username),
            quote(item.password.reveal()),
            quote(item.notes.reveal()),
            quote(item.totp.reveal()),
        ];

        csv.push_str(&fields.join(","));
        csv.push('\n');
    }

    Secret::new(csv)
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_chrome_and_google_exports() {
        let items = from_csv(
            "name,url,username,password,note\r\n\
             Mail,https://mail.com/in,sita,\"p,w\"\"d\",\"two\nlines\"\r\n\
             ,https://www.bank.com/x,ram,pw2,\r\n",
        )
        .unwrap();

        assert_eq!(items.len(), 2);
        assert_eq!(items[0].password.reveal(), "p,w\"d");
        assert_eq!(items[0].notes.reveal(), "two\nlines");
        assert_eq!(items[1].title, "bank.com");
    }

    #[test]
    fn reads_other_managers() {
        let bitwarden = from_csv(
            "folder,favorite,type,name,notes,fields,reprompt,login_uri,login_username,login_password,login_totp\n\
             ,,login,Git,,,0,https://git.dev,sita,pw,GEZDGNBV\n\
             ,,note,Wifi,the code,,0,,,,\n",
        )
        .unwrap();
        assert_eq!(bitwarden[0].totp.reveal(), "GEZDGNBV");
        assert_eq!(bitwarden[1].kind, Kind::Note);

        let firefox = from_csv(
            "\"url\",\"username\",\"password\",\"httpRealm\"\n\"https://a.org\",\"u\",\"p\",\"\"",
        )
        .unwrap();
        assert_eq!((firefox[0].title.as_str(), firefox.len()), ("a.org", 1));

        assert!(from_csv("a,b\n1,2").is_err());
        assert!(from_csv("").is_err());
    }

    #[test]
    fn a_password_keeps_its_spaces() {
        let items = from_csv("name,username,password\nA,u, pw \n").unwrap();

        assert_eq!(items[0].password.reveal(), " pw ");
    }

    #[test]
    fn an_export_reads_back_the_same() {
        let items =
            from_csv("name,url,username,password,note,totp\nA,b.com,u,\"x\"\"\n,\",n,\n").unwrap();

        assert_eq!(from_csv(to_csv(&items).reveal()).unwrap(), items);
    }
}

// endregion: --- Tests
