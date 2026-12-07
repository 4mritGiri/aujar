//! How market numbers are written.

/// `1234.5` → `1,234.50`; prices under 1 keep four decimals.
pub fn price(value: f64) -> String {
    grouped(value, if value.abs() < 1.0 { 4 } else { 2 })
}

/// A difference between prices: two decimals (`0.98`), four only when smaller than a cent.
pub fn amount(value: f64) -> String {
    grouped(
        value,
        if value.abs() < 0.01 && value != 0.0 {
            4
        } else {
            2
        },
    )
}

/// `value` with `decimals` decimals and thousands separators.
fn grouped(value: f64, decimals: usize) -> String {
    let text = format!("{:.*}", decimals, value.abs());
    let (whole, fraction) = text.split_once('.').unwrap_or((&text, ""));
    let mut grouped = String::new();

    for (index, digit) in whole.chars().enumerate() {
        if index > 0 && (whole.len() - index) % 3 == 0 {
            grouped.push(',');
        }

        grouped.push(digit);
    }

    let sign = if value < 0.0 { "-" } else { "" };

    if fraction.is_empty() {
        format!("{sign}{grouped}")
    } else {
        format!("{sign}{grouped}.{fraction}")
    }
}

/// `1_250_000` → `1.25M`.
pub fn compact(value: f64) -> String {
    match value.abs() {
        v if v >= 1e12 => format!("{:.2}T", value / 1e12),
        v if v >= 1e9 => format!("{:.2}B", value / 1e9),
        v if v >= 1e6 => format!("{:.2}M", value / 1e6),
        v if v >= 1e3 => format!("{:.1}K", value / 1e3),
        _ => format!("{value:.0}"),
    }
}

/// `+1.20 (0.78%)` / `-4.39 (2.75%)`.
pub fn change(delta: f64, percent: f64) -> String {
    let sign = if delta < 0.0 { '-' } else { '+' };

    format!("{sign}{} ({:.2}%)", amount(delta.abs()), percent.abs())
}

/// `As of 2026-12-07 14:32` from a date-time, `Business date 2026-12-07` from a date alone;
/// `None` when the text does not start with a `YYYY-MM-DD` date.
pub fn as_of(raw: &str) -> Option<String> {
    let raw = raw.trim();
    let date = raw.get(..10)?;
    let valid = date.char_indices().all(|(index, c)| match index {
        4 | 7 => c == '-',
        _ => c.is_ascii_digit(),
    });

    if !valid {
        return None;
    }

    let time = raw
        .get(10..)
        .map(|rest| rest.trim_start_matches(['T', ' ']))
        .and_then(|rest| rest.get(..5))
        .filter(|time| {
            time.char_indices().all(|(index, c)| match index {
                2 => c == ':',
                _ => c.is_ascii_digit(),
            })
        });

    Some(match time {
        Some(time) => format!("As of {date} {time}"),
        None => format!("Business date {date}"),
    })
}

/// `YYYY-MM-DDTHH:MM` for unix seconds at `utc_offset` seconds from UTC (an exchange's local
/// time), so [`as_of`] can show it.
pub fn local_time(unix: i64, utc_offset: i64) -> String {
    let local = unix + utc_offset;
    let days = local.div_euclid(86_400);
    let seconds = local.rem_euclid(86_400);
    // Civil-from-days (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);

    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}",
        seconds / 3600,
        seconds % 3600 / 60
    )
}

/// Rise and its percent from `previous` to `price`; `None` without a usable previous close.
pub fn change_from(price: f64, previous: Option<f64>) -> Option<(f64, f64)> {
    let previous = previous.filter(|previous| *previous != 0.0 && previous.is_finite())?;
    let delta = price - previous;

    Some((delta, delta / previous * 100.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prices_are_grouped() {
        assert_eq!(price(1234.5), "1,234.50");
        assert_eq!(price(-0.12345), "-0.1235");
        assert_eq!(price(155.15), "155.15");
        assert_eq!(price(1_000_000.0), "1,000,000.00");
    }

    #[test]
    fn amounts_are_compact() {
        assert_eq!(compact(54_178_000.0), "54.18M");
        assert_eq!(compact(2_500.0), "2.5K");
        assert_eq!(compact(3.0e12), "3.00T");
        assert_eq!(compact(12.0), "12");
    }

    #[test]
    fn as_of_reads_dates_and_times() {
        assert_eq!(
            as_of("2026-12-07").as_deref(),
            Some("Business date 2026-12-07")
        );
        assert_eq!(
            as_of("2026-12-07T14:32:05.4").as_deref(),
            Some("As of 2026-12-07 14:32")
        );
        assert_eq!(
            as_of("2026-12-07 09:05").as_deref(),
            Some("As of 2026-12-07 09:05")
        );
        assert_eq!(as_of("yesterday"), None);
        assert_eq!(as_of("2026/12/07"), None);
    }

    #[test]
    fn unix_times_become_local_dates() {
        // 2026-10-12 13:30 UTC is 09:30 in New York (UTC-4).
        assert_eq!(local_time(1_791_811_800, -4 * 3600), "2026-10-12T09:30");
        assert_eq!(local_time(0, 0), "1970-01-01T00:00");
        assert_eq!(
            as_of(&local_time(0, 20_700)).as_deref(),
            Some("As of 1970-01-01 05:45")
        );
    }

    #[test]
    fn changes_carry_their_sign() {
        assert_eq!(change(-4.39, -2.75), "-4.39 (2.75%)");
        assert_eq!(change(1.2, 0.78), "+1.20 (0.78%)");
        assert_eq!(change(-0.98, -0.28), "-0.98 (0.28%)");
        assert_eq!(amount(0.004), "0.0040");
        assert_eq!(change_from(110.0, Some(100.0)), Some((10.0, 10.0)));
        assert_eq!(change_from(110.0, Some(0.0)), None);
    }
}
