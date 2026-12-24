//! Unit conversion: `10 km to mi`, `5 kg in lb`, `100 f to c`, `2 gb to mb`.

use crate::model::{Provider, ResultKind, SearchResult};
use aujar_math::units::{convert, find};

/// Format without scientific noise: up to 6 decimals, trailing zeros removed.
pub fn format_number(value: f64) -> String {
    if value != 0.0 && (value.abs() >= 1e15 || value.abs() < 1e-6) {
        return format!("{value:.4e}");
    }

    let text = format!("{value:.6}");
    let text = text.trim_end_matches('0').trim_end_matches('.');

    if text.is_empty() || text == "-" || text == "-0" {
        "0".to_owned()
    } else {
        text.to_owned()
    }
}

fn split_number(text: &str) -> Option<(f64, &str)> {
    let text = text.trim();
    let end = text
        .char_indices()
        .find(|(index, c)| {
            !(c.is_ascii_digit() || matches!(c, '.' | ',') || (*index == 0 && *c == '-'))
        })
        .map_or(text.len(), |(index, _)| index);

    let number: f64 = text[..end].replace(',', "").parse().ok()?;

    Some((number, text[end..].trim()))
}

/// Parse `"<number> <unit> to <unit>"` and return `(answer, original)`.
pub fn convert_query(query: &str) -> Option<(String, String)> {
    let lower = query.trim().to_lowercase();

    let (left, right) = [" to ", " in ", " as ", "->", "=>"]
        .iter()
        .find_map(|separator| lower.split_once(separator))?;

    let (value, from_text) = split_number(left)?;
    let from = find(from_text)?;
    let to = find(right)?;
    let answer = convert(value, from, to)?;

    Some((
        format!("{} {}", format_number(answer), to.symbol),
        format!("{} {}", format_number(value), from.symbol),
    ))
}

/// Answers conversion queries such as `10 km to mi`.
pub struct UnitsProvider;

impl Provider for UnitsProvider {
    fn id(&self) -> &'static str {
        "units"
    }

    fn search(&self, query: &str) -> Vec<SearchResult> {
        let Some((answer, original)) = convert_query(query) else {
            return Vec::new();
        };

        vec![SearchResult {
            id: format!("units:{answer}"),
            title: answer,
            subtitle: Some(format!("= {original}")),
            kind: ResultKind::Calculation,
            score: 1900,
            icon: None,
            detail: None,
            weather: None,
            quote: None,
        }]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(query: &str) -> Option<String> {
        convert_query(query).map(|(answer, _)| answer)
    }

    #[test]
    fn converts_length() {
        assert_eq!(answer("10 km to mi").as_deref(), Some("6.213712 mi"));
        assert_eq!(answer("1 mi in m").as_deref(), Some("1609.344 m"));
    }

    #[test]
    fn converts_mass_and_data() {
        assert_eq!(answer("1 kg to g").as_deref(), Some("1000 g"));
        assert_eq!(answer("2 gb to mb").as_deref(), Some("2000 MB"));
        assert_eq!(answer("1 gib to mib").as_deref(), Some("1024 MiB"));
    }

    #[test]
    fn converts_temperature() {
        assert_eq!(answer("100 c to f").as_deref(), Some("212 °F"));
        assert_eq!(answer("32 f to c").as_deref(), Some("0 °C"));
        assert_eq!(answer("0 c to k").as_deref(), Some("273.15 K"));
    }

    #[test]
    fn rejects_mixed_categories_and_garbage() {
        assert_eq!(answer("5 kg to km"), None);
        assert_eq!(answer("hello to world"), None);
        assert_eq!(answer("10 km"), None);
    }

    #[test]
    fn accepts_attached_units_and_negative_numbers() {
        assert_eq!(answer("10km to m").as_deref(), Some("10000 m"));
        assert_eq!(answer("-40 c to f").as_deref(), Some("-40 °F"));
        assert_eq!(answer("1,000 m to km").as_deref(), Some("1 km"));
    }

    #[test]
    fn formats_numbers_compactly() {
        assert_eq!(format_number(2.50), "2.5");
        assert_eq!(format_number(3.0), "3");
        assert_eq!(format_number(-0.0), "0");
    }
}
