//! The Nepali calendar (Bikram Sambat) for the page: which day is which, from 1975 to 2100 BS.

use npdatetime::core::date::{
    NEPALI_MONTHS, NEPALI_MONTHS_UNICODE, NepaliDate, gregorian_days_in_month,
};
use wasm_bindgen::prelude::*;

/// Year, month and day in the Nepali calendar of a day in the other one. Nothing when it is no day, or
/// too long ago or ahead.
#[wasm_bindgen]
pub fn to_nepali(year: i32, month: u8, day: u8) -> Option<Vec<i32>> {
    // The first of all that is known is 13 April 1918. An impossible day would become another one.
    if !(1..=12).contains(&month)
        || !(1..=gregorian_days_in_month(year, month)).contains(&day)
        || (year, month, day) < npdatetime::core::date::BS_EPOCH_AD
    {
        return None;
    }

    let date = NepaliDate::from_gregorian(year, month, day).ok()?;

    Some(vec![date.year, date.month.into(), date.day.into()])
}

/// The other way.
#[wasm_bindgen]
pub fn from_nepali(year: i32, month: u8, day: u8) -> Option<Vec<i32>> {
    // `new` looks a day up in its month, and so says no to one that is not there.
    let (year, month, day) = NepaliDate::new(year, month, day)
        .ok()?
        .to_gregorian()
        .ok()?;

    Some(vec![year, month.into(), day.into()])
}

/// How many days a Nepali month has: 29 to 32, as it was decided for each year.
#[wasm_bindgen]
pub fn nepali_days(year: i32, month: u8) -> Option<u8> {
    (1..=12)
        .contains(&month)
        .then(|| NepaliDate::days_in_month(year, month).ok())
        .flatten()
}

/// The names of the months: in Nepali, then the same in English letters.
#[wasm_bindgen]
pub fn nepali_months() -> Vec<String> {
    NEPALI_MONTHS_UNICODE
        .iter()
        .chain(&NEPALI_MONTHS)
        .map(|name| (*name).to_owned())
        .collect()
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_days_are_the_same_both_ways() {
        // -- Setup & Fixtures
        let days = [
            ([2026, 12, 26], [2083, 9, 11]),
            ([2023, 4, 14], [2080, 1, 1]),
            ([2024, 4, 13], [2081, 1, 1]),
            ([2025, 4, 14], [2082, 1, 1]),
            ([2026, 4, 14], [2083, 1, 1]),
            ([1918, 4, 13], [1975, 1, 1]),
        ];

        for (there, here) in days {
            // -- Exec & Check
            let part = |at: i32| u8::try_from(at).unwrap();

            assert_eq!(
                to_nepali(there[0], part(there[1]), part(there[2])),
                Some(here.to_vec())
            );
            assert_eq!(
                from_nepali(here[0], part(here[1]), part(here[2])),
                Some(there.to_vec())
            );
        }
    }

    #[test]
    fn every_day_follows_the_one_before() {
        let mut before = from_nepali(2070, 1, 1).unwrap();

        for (year, month) in (2070..2095).flat_map(|year| (1..=12).map(move |month| (year, month)))
        {
            for day in 1..=nepali_days(year, month).unwrap() {
                let now = from_nepali(year, month, day).unwrap();

                assert!(now >= before, "{year}-{month}-{day}");
                assert_eq!(
                    to_nepali(now[0], now[1] as u8, now[2] as u8),
                    Some(vec![year, month.into(), day.into()])
                );
                before = now;
            }
        }
    }

    #[test]
    fn what_is_no_day_is_nothing() {
        assert_eq!(to_nepali(2026, 2, 30), None);
        assert_eq!(to_nepali(2026, 13, 1), None);
        assert_eq!(to_nepali(1900, 1, 1), None);
        assert_eq!(to_nepali(2200, 1, 1), None);
        assert_eq!(from_nepali(2083, 9, 33), None);
        assert_eq!(from_nepali(2083, 0, 1), None);
        assert_eq!(from_nepali(2300, 1, 1), None);
        assert_eq!(from_nepali(1900, 1, 1), None);
        assert_eq!(nepali_days(2083, 13), None);
        assert_eq!(nepali_months().len(), 24);
    }
}

// endregion: --- Tests
