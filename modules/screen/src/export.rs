//! Snips as PNG files, with text chunks saying what made them and when, and (when the
//! organisation wants it, `[snip] audit_metadata`) by whom and on which machine, for tracing a
//! picture that leaked. The audit fields are off by default: a shared picture would otherwise
//! carry the user's name and computer name. Also the text of the visible footer
//! (`[snip] watermark`).

use anyhow::{Context, Result};
use std::time::{SystemTime, UNIX_EPOCH};

/// `2026-11-28T06:15:04Z` for Unix time `secs` (UTC, no time zone database needed).
pub fn utc_timestamp(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let rest = secs % 86_400;

    // Civil date from days since 1970-01-01 (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let day_of_era = z.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_index + 2) / 5 + 1;
    let month = if month_index < 10 {
        month_index + 3
    } else {
        month_index - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);

    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        rest / 3600,
        rest % 3600 / 60,
        rest % 60
    )
}

fn user_name() -> Option<String> {
    ["USER", "USERNAME", "LOGNAME"]
        .iter()
        .find_map(|name| std::env::var(name).ok().filter(|value| !value.is_empty()))
}

fn machine_name() -> Option<String> {
    std::env::var("COMPUTERNAME")
        .ok()
        .or_else(|| std::env::var("HOSTNAME").ok())
        .or_else(|| std::fs::read_to_string("/etc/hostname").ok())
        .map(|name| name.trim().to_owned())
        .filter(|name| !name.is_empty())
}

/// The text chunks for a snip taken now.
pub fn metadata(audit: bool) -> Vec<(String, String)> {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs());
    let mut chunks = vec![
        (
            "Software".to_owned(),
            format!("Aujar {}", env!("CARGO_PKG_VERSION")),
        ),
        ("Creation Time".to_owned(), utc_timestamp(now)),
    ];

    if audit {
        if let Some(user) = user_name() {
            chunks.push(("Author".to_owned(), user));
        }

        if let Some(machine) = machine_name() {
            chunks.push(("Aujar Machine".to_owned(), machine));
        }
    }

    chunks
}

/// The footer text for `[snip] watermark` on a snip taken now: `{user}`, `{machine}`, `{time}`
/// (`2026-12-11 07:40 UTC`) and `{date}` filled in. Unlike the audit metadata, this is what
/// the organisation chose to show, so the user and machine names are filled in when asked for.
pub fn watermark_text(template: &str) -> String {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs());

    fill_watermark(
        template,
        user_name().as_deref(),
        machine_name().as_deref(),
        now,
    )
}

fn fill_watermark(template: &str, user: Option<&str>, machine: Option<&str>, secs: u64) -> String {
    let stamp = utc_timestamp(secs);
    let date = &stamp[..10];
    let time = format!("{date} {} UTC", &stamp[11..16]);

    template
        .replace("{user}", user.unwrap_or("unknown user"))
        .replace("{machine}", machine.unwrap_or("unknown machine"))
        .replace("{time}", &time)
        .replace("{date}", date)
}

/// Encode `picture` as a PNG with `chunks` (keyword, text) as tEXt chunks.
pub fn png_with_text(picture: &image::RgbaImage, chunks: &[(String, String)]) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, picture.width(), picture.height());

    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);

    for (keyword, text) in chunks {
        encoder
            .add_text_chunk(keyword.clone(), text.clone())
            .with_context(|| format!("could not add the PNG text `{keyword}`"))?;
    }

    let mut writer = encoder.write_header().context("could not start the PNG")?;

    writer
        .write_image_data(picture.as_raw())
        .context("could not write the PNG")?;
    writer.finish().context("could not finish the PNG")?;

    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utc_dates() {
        assert_eq!(utc_timestamp(0), "1970-01-01T00:00:00Z");
        assert_eq!(utc_timestamp(951_782_400), "2000-02-29T00:00:00Z");
        assert_eq!(utc_timestamp(1_795_846_504), "2026-11-28T06:15:04Z");
    }

    #[test]
    fn audit_fields_only_when_asked() {
        let plain = metadata(false);

        assert_eq!(plain.len(), 2);
        assert!(plain[0].1.starts_with("Aujar "));
        assert!(!plain.iter().any(|(key, _)| key == "Author"));

        let audited = metadata(true);
        assert!(audited.len() >= plain.len());
    }

    #[test]
    fn the_watermark_fills_in_who_where_and_when() {
        let text = fill_watermark(
            "CONFIDENTIAL · {user}@{machine} · {time} ({date})",
            Some("asha"),
            Some("desk-7"),
            1_795_846_504,
        );

        assert_eq!(
            text,
            "CONFIDENTIAL · asha@desk-7 · 2026-11-28 06:15 UTC (2026-11-28)"
        );
    }

    #[test]
    fn the_watermark_says_so_when_a_name_is_unknown() {
        assert_eq!(
            fill_watermark("{user} on {machine}", None, None, 0),
            "unknown user on unknown machine"
        );
        assert_eq!(fill_watermark("plain", None, None, 0), "plain");
    }

    #[test]
    fn the_png_carries_the_text_and_the_pixels() {
        let picture = image::RgbaImage::from_pixel(3, 2, image::Rgba([10, 20, 30, 255]));
        let bytes = png_with_text(&picture, &[("Software".into(), "Aujar test".into())]).unwrap();

        let decoder = png::Decoder::new(std::io::Cursor::new(&bytes));
        let reader = decoder.read_info().unwrap();
        let text = &reader.info().uncompressed_latin1_text;

        assert_eq!(text[0].keyword, "Software");
        assert_eq!(text[0].text, "Aujar test");
        assert_eq!(image::load_from_memory(&bytes).unwrap().to_rgba8(), picture);
    }
}
