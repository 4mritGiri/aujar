//! Payment cards and postal addresses, to fill in where something is bought.

use crate::Secret;
use serde::{Deserialize, Serialize};

/// A payment card.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Card {
    /// The name on it.
    pub holder: String,
    pub number: Secret,
    /// The month it ends, as typed: `08/29`. See [`Card::ends`].
    pub until: String,
    /// The three or four digits on the back.
    pub code: Secret,
}

impl Card {
    /// The number without spaces and dashes.
    pub fn digits(&self) -> Secret {
        Secret::new(
            self.number
                .reveal()
                .chars()
                .filter(char::is_ascii_digit)
                .collect::<String>(),
        )
    }

    /// The number as it is printed: `4242 4242 4242 4242`.
    pub fn grouped(&self) -> String {
        let digits = self.digits();
        let digits: Vec<char> = digits.reveal().chars().collect();

        digits
            .chunks(4)
            .map(|part| part.iter().collect::<String>())
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// The month and the year it ends.
    pub fn ends(&self) -> Option<(u8, u16)> {
        let parts: Vec<&str> = self
            .until
            .split(|c: char| !c.is_ascii_digit())
            .filter(|part| !part.is_empty())
            .collect();
        let (month, year) = match parts.as_slice() {
            // `2029-08`
            [year, month] if year.len() == 4 => (*month, *year),
            [month, year] => (*month, *year),
            [both] if both.len() == 4 || both.len() == 6 => both.split_at(2),
            _ => return None,
        };
        let year: u16 = match year.len() {
            2 => 2000 + year.parse::<u16>().ok()?,
            4 => year.parse().ok()?,
            _ => return None,
        };

        month
            .parse()
            .ok()
            .filter(|month| (1..=12).contains(month))
            .map(|month| (month, year))
    }

    /// Whose card it is, by how its number starts.
    pub fn brand(&self) -> &'static str {
        let digits = self.digits();
        let start = |length: usize| {
            digits
                .reveal()
                .get(..length)
                .and_then(|start| start.parse::<u32>().ok())
                .unwrap_or_default()
        };

        match (start(1), start(2), start(4)) {
            (4, ..) => "Visa",
            (_, 51..=55, _) | (_, _, 2221..=2720) => "Mastercard",
            (_, 34 | 37, _) => "American Express",
            (_, 36 | 38, _) => "Diners Club",
            (_, 62, _) => "UnionPay",
            (_, 65, _) | (_, _, 6011) => "Discover",
            (_, 35, _) => "JCB",
            _ => "Card",
        }
    }

    /// The last four digits, to tell cards apart.
    pub fn last(&self) -> String {
        let digits = self.digits();
        let digits = digits.reveal();

        // Four of a short number would be most of it.
        if digits.len() < 12 {
            return String::new();
        }

        digits[digits.len() - 4..].to_owned()
    }

    /// `Visa 4242`
    pub fn name(&self) -> String {
        format!("{} {}", self.brand(), self.last())
            .trim_end()
            .to_owned()
    }

    /// Whether the number can be one: its last digit follows from the others.
    pub fn is_valid(&self) -> bool {
        let digits = self.digits();
        let digits = digits.reveal();
        let sum: u32 = digits
            .bytes()
            .rev()
            .enumerate()
            .map(|(at, byte)| {
                let digit = u32::from(byte - b'0') * if at % 2 == 1 { 2 } else { 1 };

                digit / 10 + digit % 10
            })
            .sum();

        (12..=19).contains(&digits.len()) && sum % 10 == 0
    }
}

/// Where someone lives, and how to reach them.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Address {
    pub name: String,
    pub company: String,
    pub street: String,
    /// The second line: floor, ward, landmark.
    pub more: String,
    pub city: String,
    pub state: String,
    pub code: String,
    pub country: String,
    pub phone: String,
    pub email: String,
}

impl Address {
    pub const LABELS: [&'static str; 10] = [
        "Full name",
        "Company",
        "Street and number",
        "Second line",
        "City",
        "State or province",
        "Postal code",
        "Country",
        "Phone",
        "Email",
    ];

    /// The fields, in the order of [`Self::LABELS`].
    pub fn fields(&self) -> [&str; 10] {
        [
            &self.name,
            &self.company,
            &self.street,
            &self.more,
            &self.city,
            &self.state,
            &self.code,
            &self.country,
            &self.phone,
            &self.email,
        ]
    }

    pub fn from_fields(fields: [String; 10]) -> Self {
        let [
            name,
            company,
            street,
            more,
            city,
            state,
            code,
            country,
            phone,
            email,
        ] = fields;

        Self {
            name,
            company,
            street,
            more,
            city,
            state,
            code,
            country,
            phone,
            email,
        }
    }

    /// `12 Lake Road, Pokhara`
    pub fn about(&self) -> String {
        [&self.street, &self.city]
            .into_iter()
            .filter(|part| !part.is_empty())
            .cloned()
            .collect::<Vec<_>>()
            .join(", ")
    }

    pub fn is_empty(&self) -> bool {
        self.fields().iter().all(|field| field.is_empty())
    }
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    fn card(number: &str, until: &str) -> Card {
        Card {
            number: Secret::new(number),
            until: until.to_owned(),
            ..Card::default()
        }
    }

    #[test]
    fn a_card_is_known_by_its_number() {
        assert_eq!(card("4242 4242 4242 4242", "").name(), "Visa 4242");
        assert_eq!(card("5555-5555-5555-4444", "").name(), "Mastercard 4444");
        assert_eq!(card("378282246310005", "").name(), "American Express 0005");
        assert_eq!(card("", "").name(), "Card");
        // Not half of a short number.
        assert_eq!(card("41234567", "").name(), "Visa");
    }

    #[test]
    fn a_mistyped_number_is_noticed() {
        assert!(card("4242 4242 4242 4242", "").is_valid());
        assert!(card("378282246310005", "").is_valid());
        assert!(!card("4242 4242 4242 4243", "").is_valid());
        assert!(!card("0", "").is_valid());
    }

    #[test]
    fn when_it_ends() {
        for until in ["08/29", "8/29", "08 / 2029", "2029-08", "0829", "082029"] {
            assert_eq!(card("", until).ends(), Some((8, 2029)), "{until}");
        }

        for until in ["", "13/29", "00/29", "8", "08/299", "August"] {
            assert_eq!(card("", until).ends(), None, "{until}");
        }
    }

    #[test]
    fn an_address_keeps_its_fields_in_order() {
        let fields = std::array::from_fn(|at| Address::LABELS[at].to_owned());
        let address = Address::from_fields(fields);

        assert_eq!(address.fields(), Address::LABELS);
        assert_eq!(address.about(), "Street and number, City");
        assert!(Address::default().is_empty() && !address.is_empty());
    }
}

// endregion: --- Tests
