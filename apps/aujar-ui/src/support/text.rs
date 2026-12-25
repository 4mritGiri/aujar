//! Small text helpers.

/// `1,234,567`
pub fn thousands(count: u64) -> String {
    let digits = count.to_string();
    let mut out = String::new();

    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index) % 3 == 0 {
            out.push(',');
        }

        out.push(digit);
    }

    out
}

pub fn first_chars(text: &str, limit: usize) -> String {
    let mut out: String = text.chars().take(limit).collect();

    if text.chars().count() > limit {
        out.push('\u{2026}');
    }

    out
}
