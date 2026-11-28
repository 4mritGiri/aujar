//! QR codes in a picture (`rqrr`, pure Rust, on this computer), and what they hold: a link,
//! Wi-Fi credentials, or text.

use image::{GrayImage, RgbaImage, imageops::FilterType};

/// What a code holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Payload {
    /// `https://...` or `http://...`.
    Url(String),
    /// `WIFI:T:WPA;S:name;P:secret;;`
    Wifi {
        ssid: String,
        password: Option<String>,
        security: String,
    },
    Text(String),
}

/// One code found in the picture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Code {
    /// Exactly what the code contains.
    pub text: String,
    pub payload: Payload,
    /// Where it is in the picture: left, top, width, height.
    pub bounds: (u32, u32, u32, u32),
}

impl Code {
    /// A short line for the overlay: `Link: example.com/...`, `Wi-Fi: Home`.
    pub fn summary(&self) -> String {
        match &self.payload {
            Payload::Url(url) => format!("Link: {url}"),
            Payload::Wifi { ssid, .. } => format!("Wi-Fi: {ssid}"),
            Payload::Text(text) => format!("Text: {text}"),
        }
    }

    /// What Copy puts on the clipboard: the password for Wi-Fi (what people need), else the
    /// content.
    pub fn copy_text(&self) -> &str {
        match &self.payload {
            Payload::Wifi {
                password: Some(password),
                ..
            } => password,
            _ => &self.text,
        }
    }
}

/// Undo the `\;` `\,` `\:` `\"` `\\` escapes of the Wi-Fi format.
fn unescape(value: &str) -> String {
    let mut out = String::new();
    let mut chars = value.chars();

    while let Some(c) = chars.next() {
        if c == '\\' {
            if let Some(next) = chars.next() {
                out.push(next);
            }
        } else {
            out.push(c);
        }
    }

    out
}

/// Split `T:WPA;S:a\;b;P:x;;` on unescaped `;`.
fn wifi_fields(body: &str) -> Vec<String> {
    let mut fields = Vec::new();
    let mut current = String::new();
    let mut escaped = false;

    for c in body.chars() {
        if escaped {
            current.push('\\');
            current.push(c);
            escaped = false;
        } else if c == '\\' {
            escaped = true;
        } else if c == ';' {
            fields.push(std::mem::take(&mut current));
        } else {
            current.push(c);
        }
    }

    if !current.is_empty() {
        fields.push(current);
    }

    fields
}

pub fn classify(text: &str) -> Payload {
    let trimmed = text.trim();

    if let Some(body) = trimmed.strip_prefix("WIFI:") {
        let mut ssid = None;
        let mut password = None;
        let mut security = String::from("open");

        for field in wifi_fields(body) {
            match field.split_once(':') {
                Some(("S", value)) => ssid = Some(unescape(value)),
                Some(("P", value)) if !value.is_empty() => password = Some(unescape(value)),
                Some(("T", value)) if !value.is_empty() => security = unescape(value),
                _ => {}
            }
        }

        if let Some(ssid) = ssid {
            return Payload::Wifi {
                ssid,
                password,
                security,
            };
        }
    }

    let lower = trimmed.to_ascii_lowercase();

    if (lower.starts_with("https://") || lower.starts_with("http://"))
        && !trimmed.contains(char::is_whitespace)
    {
        return Payload::Url(trimmed.to_owned());
    }

    Payload::Text(trimmed.to_owned())
}

/// Every QR code rqrr can read in `picture`.
pub fn find(picture: &RgbaImage) -> Vec<Code> {
    let (width, height) = picture.dimensions();

    if width < 21 || height < 21 {
        return Vec::new();
    }

    // Codes on screen are often small; modules a few pixels wide read better enlarged.
    let factor = if width.max(height) < 600 { 2 } else { 1 };
    let gray: GrayImage = image::DynamicImage::ImageRgba8(picture.clone()).to_luma8();
    let gray = if factor > 1 {
        image::imageops::resize(&gray, width * factor, height * factor, FilterType::Nearest)
    } else {
        gray
    };

    let mut prepared = rqrr::PreparedImage::prepare(gray);
    let mut codes = Vec::new();

    for grid in prepared.detect_grids() {
        let Ok((_, text)) = grid.decode() else {
            continue;
        };

        let xs = grid.bounds.iter().map(|point| point.x.max(0) as u32);
        let ys = grid.bounds.iter().map(|point| point.y.max(0) as u32);
        let (left, right) = (xs.clone().min().unwrap_or(0), xs.max().unwrap_or(0));
        let (top, bottom) = (ys.clone().min().unwrap_or(0), ys.max().unwrap_or(0));

        codes.push(Code {
            payload: classify(&text),
            text,
            bounds: (
                left / factor,
                top / factor,
                (right - left) / factor,
                (bottom - top) / factor,
            ),
        });
    }

    codes
}

#[cfg(test)]
mod tests {
    use super::*;

    fn qr(content: &str, module: u32) -> RgbaImage {
        let code = qrcode::QrCode::new(content.as_bytes()).unwrap();
        let luma = code
            .render::<image::Luma<u8>>()
            .module_dimensions(module, module)
            .build();

        // On a larger white canvas, as on a screen.
        let mut canvas = RgbaImage::from_pixel(
            luma.width() + 80,
            luma.height() + 60,
            image::Rgba([255, 255, 255, 255]),
        );
        image::imageops::overlay(
            &mut canvas,
            &image::DynamicImage::ImageLuma8(luma).to_rgba8(),
            40,
            30,
        );

        canvas
    }

    #[test]
    fn finds_a_link() {
        let codes = find(&qr("https://aujar.dev/docs", 6));

        assert_eq!(codes.len(), 1);
        assert_eq!(
            codes[0].payload,
            Payload::Url("https://aujar.dev/docs".into())
        );
        assert!(
            codes[0].bounds.0 >= 30 && codes[0].bounds.1 >= 20,
            "{:?}",
            codes[0].bounds
        );
        assert_eq!(codes[0].summary(), "Link: https://aujar.dev/docs");
    }

    #[test]
    fn small_codes_on_screen_are_read_too() {
        assert_eq!(find(&qr("hello", 2))[0].text, "hello");
    }

    #[test]
    fn nothing_in_a_blank_picture() {
        assert!(find(&RgbaImage::from_pixel(200, 200, image::Rgba([255; 4]))).is_empty());
        assert!(find(&RgbaImage::new(5, 5)).is_empty());
    }

    #[test]
    fn wifi_credentials_with_escapes() {
        let payload = classify(r"WIFI:T:WPA;S:Cafe\;Guest;P:pa\:ss\\word;H:false;;");

        assert_eq!(
            payload,
            Payload::Wifi {
                ssid: "Cafe;Guest".into(),
                password: Some(r"pa:ss\word".into()),
                security: "WPA".into(),
            }
        );

        let code = Code {
            text: String::new(),
            payload,
            bounds: (0, 0, 0, 0),
        };
        assert_eq!(code.copy_text(), r"pa:ss\word");
        assert_eq!(code.summary(), "Wi-Fi: Cafe;Guest");

        assert!(matches!(
            classify("WIFI:T:nopass;S:Open;;"),
            Payload::Wifi { password: None, .. }
        ));
    }

    #[test]
    fn text_is_text() {
        assert_eq!(classify("  call me  "), Payload::Text("call me".into()));
        assert_eq!(classify("http://a b"), Payload::Text("http://a b".into()));
    }
}
