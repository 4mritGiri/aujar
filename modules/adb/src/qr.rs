//! Pairing by QR code, the way Android Studio does it.
//!
//! The QR code holds `WIFI:T:ADB;S:<name>;P:<password>;;`. After the phone scans it (Wireless
//! debugging → Pair device with QR code), it advertises an `_adb-tls-pairing._tcp` service
//! named `<name>` on the local network; we find it with `adb mdns services` and run
//! `adb pair <address> <password>`. The name and password are random and used once.

use qrcode::{Color, EcLevel, QrCode};

/// The prefix of the service names Aujar makes, so they are recognisable in adb's output.
pub const SERVICE_PREFIX: &str = "aujar-";

/// One QR pairing attempt: a random service name and password.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QrPairing {
    pub service: String,
    pub password: String,
}

impl QrPairing {
    /// Fresh random credentials.
    pub fn generate() -> Self {
        let name = uuid::Uuid::new_v4().simple().to_string();
        let secret = uuid::Uuid::new_v4().simple().to_string();

        Self {
            service: format!("{SERVICE_PREFIX}{}", &name[..10]),
            password: secret[..16].to_owned(),
        }
    }

    /// What the QR code encodes.
    pub fn payload(&self) -> String {
        format!("WIFI:T:ADB;S:{};P:{};;", self.service, self.password)
    }

    /// The QR code to show.
    pub fn matrix(&self) -> Result<QrMatrix, String> {
        QrMatrix::encode(&self.payload())
    }
}

/// Whether `text` can be a service name or password in the QR payload: letters, digits and
/// `-` only, so nothing needs escaping and adb cannot read it as an option.
pub fn valid_credential(text: &str) -> bool {
    (1..=64).contains(&text.len())
        && !text.starts_with('-')
        && text.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

/// A QR code as a square of dark (`true`) and light modules, without the quiet zone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QrMatrix {
    width: usize,
    dark: Vec<bool>,
}

impl QrMatrix {
    pub fn encode(payload: &str) -> Result<Self, String> {
        let code = QrCode::with_error_correction_level(payload.as_bytes(), EcLevel::M)
            .map_err(|error| format!("could not make the QR code: {error}"))?;

        Ok(Self {
            width: code.width(),
            dark: code
                .to_colors()
                .into_iter()
                .map(|color| color == Color::Dark)
                .collect(),
        })
    }

    /// Modules per side.
    pub fn width(&self) -> usize {
        self.width
    }

    /// Whether the module at `x`, `y` is dark; outside the code is light.
    pub fn is_dark(&self, x: usize, y: usize) -> bool {
        x < self.width && y < self.width && self.dark[y * self.width + x]
    }

    /// The code for a terminal: two modules per character cell, dark on white whatever the
    /// terminal's colors, with a quiet zone of `quiet` modules.
    pub fn to_terminal(&self, quiet: usize) -> String {
        const START: &str = "\x1b[30;107m";
        const END: &str = "\x1b[0m";

        let side = self.width + 2 * quiet;
        let dark =
            |x: usize, y: usize| x >= quiet && y >= quiet && self.is_dark(x - quiet, y - quiet);

        let mut out = String::new();

        for y in (0..side).step_by(2) {
            out.push_str(START);

            for x in 0..side {
                out.push(match (dark(x, y), y + 1 < side && dark(x, y + 1)) {
                    (true, true) => '\u{2588}',
                    (true, false) => '\u{2580}',
                    (false, true) => '\u{2584}',
                    (false, false) => ' ',
                });
            }

            out.push_str(END);
            out.push('\n');
        }

        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_credentials_are_safe_and_fresh() {
        let one = QrPairing::generate();
        let two = QrPairing::generate();

        assert!(one.service.starts_with(SERVICE_PREFIX));
        assert!(valid_credential(&one.service));
        assert!(valid_credential(&one.password));
        assert_eq!(one.password.len(), 16);
        assert_ne!(one, two);
    }

    #[test]
    fn the_payload_is_what_android_expects() {
        let pairing = QrPairing {
            service: "aujar-abc".to_owned(),
            password: "secret1".to_owned(),
        };

        assert_eq!(pairing.payload(), "WIFI:T:ADB;S:aujar-abc;P:secret1;;");
    }

    #[test]
    fn credentials_that_need_escaping_are_refused() {
        assert!(!valid_credential(""));
        assert!(!valid_credential("a;b"));
        assert!(!valid_credential("a:b"));
        assert!(!valid_credential("-flag"));
        assert!(!valid_credential(&"a".repeat(65)));
    }

    #[test]
    fn the_matrix_is_a_square_qr_code() {
        let matrix = QrPairing::generate().matrix().unwrap();

        assert!(matrix.width() >= 21);
        assert_eq!(
            (matrix.width() - 17) % 4,
            0,
            "QR sizes are 17 + 4 × version"
        );
        // Every QR code has a dark finder pattern corner at the top left.
        assert!(matrix.is_dark(0, 0));
        assert!(!matrix.is_dark(matrix.width(), 0));
    }

    #[test]
    fn the_code_reads_back_as_the_payload() {
        let pairing = QrPairing::generate();
        let matrix = pairing.matrix().unwrap();
        let scale = 4;
        let quiet = 4;
        let side = (matrix.width() + 2 * quiet) * scale;

        let mut picture = rqrr::PreparedImage::prepare_from_greyscale(side, side, |x, y| {
            let (x, y) = (x / scale, y / scale);
            let dark = x >= quiet && y >= quiet && matrix.is_dark(x - quiet, y - quiet);

            if dark { 0 } else { 255 }
        });

        let grids = picture.detect_grids();
        assert_eq!(grids.len(), 1);

        let (_, content) = grids[0].decode().unwrap();
        assert_eq!(content, pairing.payload());
    }

    #[test]
    fn the_terminal_picture_has_one_line_per_two_rows() {
        let matrix = QrPairing::generate().matrix().unwrap();
        let picture = matrix.to_terminal(2);
        let side = matrix.width() + 4;

        assert_eq!(picture.lines().count(), side.div_ceil(2));
    }
}
