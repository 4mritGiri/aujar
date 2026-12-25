//! Whether an entry belongs to the page a browser is on. This decides who gets a password, so in
//! doubt the answer is no: a page that only looks alike gets nothing.

/// Names under which anyone can have a site: an entry for one says nothing about the others.
const SHARED: [&str; 26] = [
    "appspot.com",
    "azurewebsites.net",
    "blogspot.com",
    "cloudfront.net",
    "firebaseapp.com",
    "fly.dev",
    "github.dev",
    "github.io",
    "gitlab.io",
    "glitch.me",
    "herokuapp.com",
    "myshopify.com",
    "neocities.org",
    "netlify.app",
    "ngrok.app",
    "ngrok.io",
    "onrender.com",
    "pages.dev",
    "repl.co",
    "surge.sh",
    "trycloudflare.com",
    "vercel.app",
    "web.app",
    "windows.net",
    "wordpress.com",
    "workers.dev",
];
/// `com.np`, `co.uk`: such a word before a country is not anyone's name.
const KINDS: [&str; 16] = [
    "ac", "co", "com", "edu", "go", "gob", "gov", "info", "mil", "name", "ne", "net", "nom", "or",
    "org", "sch",
];

/// The part of an address that says whose page it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Site {
    pub host: String,
    pub secure: bool,
    /// Only one that is not usual.
    pub port: Option<u16>,
}

impl Site {
    /// Of an `http(s)` address; none for anything else.
    pub fn of(address: &str) -> Option<Self> {
        let address = address.trim();
        let (scheme, rest) = address.split_once("://")?;
        let secure = match scheme.to_ascii_lowercase().as_str() {
            "https" => true,
            "http" => false,
            _ => return None,
        };
        // Browsers take `\` for `/`.
        let place = rest.split(['/', '?', '#', '\\']).next()?;
        // `https://bank.com@evil.com` is evil.com.
        let place = place.rsplit('@').next()?;
        let (host, port) = if place.starts_with('[') {
            let end = place.find(']')? + 1;

            (&place[..end], place[end..].strip_prefix(':'))
        } else {
            place
                .split_once(':')
                .map_or((place, None), |(host, port)| (host, Some(port)))
        };
        let port = match port {
            None | Some("") => None,
            Some(port) => Some(port.parse::<u16>().ok()?),
        };
        let host = host.trim_end_matches('.').to_ascii_lowercase();
        let fine = |c: char| c.is_alphanumeric() || matches!(c, '.' | '-' | '_' | '[' | ']' | ':');

        (!host.is_empty() && host.chars().all(fine)).then_some(Self {
            host,
            secure,
            port: port.filter(|port| *port != if secure { 443 } else { 80 }),
        })
    }

    /// The host as an entry is named after it.
    pub fn name(&self) -> &str {
        self.host.strip_prefix("www.").unwrap_or(&self.host)
    }

    /// The address without the page.
    pub fn address(&self) -> String {
        let scheme = if self.secure { "https" } else { "http" };
        let port = self.port.map(|port| format!(":{port}")).unwrap_or_default();

        format!("{scheme}://{}{port}", self.host)
    }

    /// Whether nobody between can read what is sent there: `https`, or this computer itself.
    pub fn is_private(&self) -> bool {
        self.secure || matches!(self.host.as_str(), "localhost" | "127.0.0.1" | "[::1]")
    }

    fn is_number(&self) -> bool {
        self.host.starts_with('[') || self.host.split('.').all(|part| part.parse::<u8>().is_ok())
    }

    /// Whether other names under this one belong to the same people.
    fn has_own_names(&self) -> bool {
        let name = self.name();
        let parts: Vec<&str> = name.split('.').collect();

        match parts.as_slice() {
            [] | [_] => false,
            [kind, country] if country.len() == 2 && KINDS.contains(kind) => false,
            _ => !self.is_number() && !SHARED.contains(&name),
        }
    }

    /// Whether what was saved for `self` may be filled in on `page`.
    pub fn covers(&self, page: &Self) -> bool {
        let host = self.name();
        let same = page.name() == host;
        let under = self.has_own_names()
            && page
                .host
                .strip_suffix(host)
                .is_some_and(|before| before.ends_with('.'));
        // Saved with a port: only there. A page at an odd port is another program.
        let port = self.port == page.port;
        // What was saved for a page that no one can listen to does not go to one they can.
        let safe = page.secure || !self.secure;

        (same || under) && port && safe
    }
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    fn covers(saved: &str, page: &str) -> bool {
        match (Site::of(saved), Site::of(page)) {
            (Some(saved), Some(page)) => saved.covers(&page),
            _ => false,
        }
    }

    #[test]
    fn an_entry_is_for_its_site_and_the_names_under_it() {
        for page in [
            "https://example.com/login?next=/a@b",
            "https://www.example.com",
            "https://accounts.example.com/",
            "https://EXAMPLE.com:443/",
            "https://example.com./",
        ] {
            assert!(covers("https://example.com", page), "{page}");
            assert!(covers("https://www.example.com/start", page), "{page}");
        }

        assert!(covers("http://router.local", "http://router.local/"));
        assert!(covers("http://example.com", "https://example.com"));
        assert!(covers(
            "http://localhost:8000",
            "http://localhost:8000/admin"
        ));
        assert!(covers("https://nabil.com.np", "https://ebank.nabil.com.np"));
    }

    #[test]
    fn others_get_nothing() {
        for page in [
            "https://example.com.evil.net/",
            "https://evilexample.com/",
            "https://example.com@evil.net/",
            "https://evil.net/?https://example.com",
            "https://evil.net\\@example.com/",
            "https://evil.net#@example.com",
            "https://example.co/",
            "http://example.com/",
            "https://example.com:8443/",
            "https://com/",
            "ftp://example.com/",
            "javascript://example.com/%0aalert(1)",
            "about:blank",
            "https://ex\u{430}mple.com/",
            "",
        ] {
            assert!(!covers("https://example.com", page), "{page}");
        }

        // Saved for one part of a site, not for all of it.
        assert!(!covers("https://mail.example.com", "https://example.com"));
        assert!(!covers("https://github.io", "https://evil.github.io"));
        assert!(!covers("https://com.np", "https://evil.com.np"));
        assert!(!covers("https://co.uk", "https://evil.co.uk"));
        assert!(!covers("http://1.1.1.1", "http://9.1.1.1.1"));
        assert!(!covers("http://localhost:8000", "http://localhost:9000"));
        assert!(!covers("http://localhost", "http://evil.localhost"));
    }

    #[test]
    fn an_address_is_written_without_its_page() {
        let site = Site::of("https://www.Example.com:8443/a?b#c").unwrap();

        assert_eq!(site.address(), "https://www.example.com:8443");
        assert_eq!(site.name(), "example.com");
        assert_eq!(
            Site::of("http://[::1]:80/").unwrap().address(),
            "http://[::1]"
        );
    }
}

// endregion: --- Tests
