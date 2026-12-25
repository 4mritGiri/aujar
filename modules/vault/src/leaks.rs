//! Whether a password is in a known leak, by Have I Been Pwned's list of them. It is asked for
//! all leaked passwords whose SHA-1 starts with the same five of forty digits, about a thousand;
//! which of them was meant, and whether any, only this computer knows.

use crate::Secret;
use sha1::{Digest, Sha1};

/// What a password is looked up by.
#[derive(Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Mark([u8; 20]);

impl Mark {
    /// `None` for no password.
    pub fn of(password: &Secret) -> Option<Self> {
        (!password.is_empty()).then(|| Self(Sha1::digest(password.reveal()).into()))
    }

    fn hex(&self) -> String {
        self.0.iter().map(|byte| format!("{byte:02X}")).collect()
    }

    /// The only part that is sent.
    pub fn start(&self) -> String {
        self.hex()[..5].to_owned()
    }

    pub fn address(&self) -> String {
        format!("https://api.pwnedpasswords.com/range/{}", self.start())
    }

    /// How often the password was found in leaks, from the answer for [`Self::address`]. `None`
    /// when that is not such an answer.
    pub fn count(&self, answer: &str) -> Option<u64> {
        let end = &self.hex()[5..];
        let mut found = 0;
        let mut lines = 0;

        for line in answer
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
        {
            let (other, count) = line.split_once(':')?;
            let count = count.trim().parse().ok()?;

            lines += 1;

            if other.eq_ignore_ascii_case(end) {
                found = count;
            }
        }

        (lines > 0).then_some(found)
    }
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_five_digits_leave_the_computer() {
        // SHA-1 of "password": 5BAA6 1E4C9B93F3F0682250B6CF8331B7EE68FD8
        let mark = Mark::of(&Secret::new("password")).unwrap();

        assert_eq!(mark.address(), "https://api.pwnedpasswords.com/range/5BAA6");
        assert!(Mark::of(&Secret::default()).is_none());
    }

    #[test]
    fn the_answer_is_read_here() {
        let mark = Mark::of(&Secret::new("password")).unwrap();
        let answer = "0018A45C4D1DEF81644B54AB7F969B88D65:3\r\n\
                      1E4C9B93F3F0682250B6CF8331B7EE68FD8:9545824\r\n\
                      00D4F6E8FA6EECAD2A3AA415EEC418D38EC:0";

        assert_eq!(mark.count(answer), Some(9_545_824));
        assert_eq!(mark.count("0018A45C4D1DEF81644B54AB7F969B88D65:3"), Some(0));
        // A login page of some Wi-Fi is no answer.
        assert_eq!(mark.count("<html>Welcome</html>"), None);
        assert_eq!(mark.count(""), None);
    }
}

// endregion: --- Tests
