//! Reading what `adb` prints, and checking what the user typed before it reaches `adb`.
//!
//! adb has no machine-readable output for these commands, so each parser is lenient about
//! spacing and skips lines it does not understand (such as `* daemon started successfully`).

use std::net::SocketAddr;

use serde::{Deserialize, Serialize};

/// A device as `adb devices -l` lists it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdbDevice {
    /// What adb calls it: `192.168.1.5:41231`, `adb-R58M…-Wc7x._adb-tls-connect._tcp` or a
    /// USB serial number.
    pub serial: String,
    /// `device` when usable; also `offline`, `unauthorized`, `authorizing`, ...
    pub state: String,
    /// The phone's model (`Pixel 7`), when adb says.
    pub model: Option<String>,
    /// Connected over Wi-Fi rather than USB.
    pub wireless: bool,
}

impl AdbDevice {
    /// Ready for `adb shell`, `adb install`, ...
    pub fn ready(&self) -> bool {
        self.state == "device"
    }
}

/// Which wireless-debugging service a phone advertises on the network.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ServiceKind {
    /// Waiting to be paired (the phone shows a pairing code, or scanned a QR code).
    Pairing,
    /// Paired, and accepting `adb connect`.
    Connect,
}

/// A phone found on the network by `adb mdns services`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MdnsService {
    /// The service's name: `adb-<serial>-<random>`, or the name in our QR code.
    pub instance: String,
    pub kind: ServiceKind,
    /// The phone's IP address and the port of this service.
    pub address: SocketAddr,
}

/// Devices from `adb devices -l`.
pub fn devices(text: &str) -> Vec<AdbDevice> {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .filter(|line| !line.starts_with("List of devices") && !line.starts_with('*'))
        .filter_map(|line| {
            let mut tokens = line.split_whitespace();
            let serial = tokens.next()?.to_owned();
            let state = tokens.next()?.to_owned();
            let model = tokens
                .find_map(|token| token.strip_prefix("model:"))
                .filter(|model| !model.is_empty())
                .map(|model| model.replace('_', " "));

            Some(AdbDevice {
                wireless: is_wireless_serial(&serial),
                serial,
                state,
                model,
            })
        })
        .collect()
}

/// A serial adb gives a device connected over the network.
pub fn is_wireless_serial(serial: &str) -> bool {
    serial.contains("._adb-tls-connect.") || serial.parse::<SocketAddr>().is_ok()
}

/// Services from `adb mdns services`. Recent adb prints `name<TAB>_adb-tls-pairing._tcp<TAB>
/// ip:port`; older releases joined the first two (`name._adb-tls-pairing._tcp.`). Both are read.
pub fn mdns_services(text: &str) -> Vec<MdnsService> {
    text.lines()
        .filter_map(|line| {
            let tokens: Vec<&str> = line.split_whitespace().collect();
            let address = tokens.last()?.parse::<SocketAddr>().ok()?;
            let first = *tokens.first()?;

            let kind = if line.contains("_adb-tls-pairing.") {
                ServiceKind::Pairing
            } else if line.contains("_adb-tls-connect.") {
                ServiceKind::Connect
            } else {
                return None;
            };

            let instance = first
                .split_once("._adb")
                .map_or(first, |(name, _)| name)
                .to_owned();

            (!instance.is_empty() && !instance.starts_with("_adb")).then_some(MdnsService {
                instance,
                kind,
                address,
            })
        })
        .collect()
}

/// What `adb pair` said: `Ok(guid)` on success (the guid names the phone's connect service),
/// or adb's own explanation.
pub fn pair_result(stdout: &str, stderr: &str) -> Result<Option<String>, String> {
    let text = format!("{stdout}\n{stderr}");

    let Some(line) = text
        .lines()
        .find(|line| line.contains("Successfully paired"))
    else {
        return Err(explain(&text, "adb could not pair with the phone."));
    };

    let guid = line
        .split_once("[guid=")
        .and_then(|(_, rest)| rest.split_once(']'))
        .map(|(guid, _)| guid.trim().to_owned())
        .filter(|guid| !guid.is_empty());

    Ok(guid)
}

/// What `adb connect` said: `Ok(true)` when it was connected already.
pub fn connect_result(stdout: &str, stderr: &str) -> Result<bool, String> {
    let text = format!("{stdout}\n{stderr}");
    let lower = text.to_lowercase();

    // adb exits 0 even when connecting fails, so the words decide.
    if ["failed", "cannot", "unable", "error"]
        .iter()
        .any(|word| lower.contains(word))
    {
        return Err(explain(&text, "adb could not connect to the phone."));
    }

    if lower.contains("already connected") {
        Ok(true)
    } else if lower.contains("connected to") {
        Ok(false)
    } else {
        Err(explain(&text, "adb could not connect to the phone."))
    }
}

/// What `adb disconnect` said.
pub fn disconnect_result(stdout: &str, stderr: &str) -> Result<(), String> {
    let text = format!("{stdout}\n{stderr}");
    let lower = text.to_lowercase();

    if lower.contains("disconnected") && !lower.contains("error") {
        Ok(())
    } else {
        Err(explain(&text, "adb could not disconnect the device."))
    }
}

/// Whether `adb mdns check` says discovery works.
pub fn mdns_available(stdout: &str, stderr: &str) -> bool {
    let text = format!("{stdout}\n{stderr}").to_lowercase();

    text.contains("mdns daemon version") && !text.contains("unavailable")
}

/// The version line of `adb version` (`Version 37.0.3-16887417`), else its first line.
pub fn version(stdout: &str) -> Option<String> {
    let mut lines = stdout
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty());
    let first = lines.clone().next();

    lines
        .find_map(|line| line.strip_prefix("Version "))
        .map(|version| format!("platform-tools {version}"))
        .or_else(|| first.map(str::to_owned))
}

/// adb's message without its noise (`* daemon not running; starting now`), or `fallback`.
fn explain(text: &str, fallback: &str) -> String {
    let message: Vec<&str> = text
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('*'))
        .collect();

    if message.is_empty() {
        fallback.to_owned()
    } else {
        message.join(" ")
    }
}

// ---- What the user typed ----

/// An address typed by the user, such as `192.168.1.5:37123` or `[fe80::1]:37123`.
pub fn address(text: &str) -> Result<SocketAddr, String> {
    let text = text.trim();

    let address = text.parse::<SocketAddr>().map_err(|_| {
        format!(
            "`{text}` is not an IP address with a port. Type it as the phone shows it, \
             such as 192.168.1.5:37123."
        )
    })?;

    if address.port() == 0 {
        return Err("The port cannot be 0.".to_owned());
    }

    Ok(address)
}

/// The six-digit pairing code from the phone's "Pair device with pairing code" dialog. Spaces
/// are allowed (`482 913`).
pub fn pairing_code(text: &str) -> Result<String, String> {
    let code: String = text.chars().filter(|c| !c.is_whitespace()).collect();

    if code.len() == 6 && code.chars().all(|c| c.is_ascii_digit()) {
        Ok(code)
    } else {
        Err("The pairing code is the 6 digits the phone shows.".to_owned())
    }
}

/// A device serial to disconnect: an address, or the name adb gave a device it found on the
/// network. Never something adb could read as an option.
pub fn wireless_serial(text: &str) -> Result<String, String> {
    let text = text.trim();

    let plain = !text.is_empty()
        && text.len() <= 200
        && !text.starts_with('-')
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | '_' | ':' | '[' | ']'));

    if plain && is_wireless_serial(text) {
        Ok(text.to_owned())
    } else {
        Err(format!(
            "`{text}` is not a Wi-Fi device. Use the address or name `aujar adb devices` shows."
        ))
    }
}

/// The address and pairing code from one line typed in the settings page: `482913`, or
/// `192.168.1.5:37123 482913` (either order).
pub fn pairing_line(text: &str) -> Result<(Option<SocketAddr>, String), String> {
    let mut address_part = None;
    let mut code_parts = Vec::new();

    for token in text.split_whitespace() {
        if token.contains(':') || token.contains('.') {
            if address_part.is_some() {
                return Err("Type one address and the 6-digit code.".to_owned());
            }

            address_part = Some(address(token)?);
        } else {
            code_parts.push(token);
        }
    }

    Ok((address_part, pairing_code(&code_parts.join(""))?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn devices_are_read_with_their_model() {
        let text = "\
* daemon not running; starting now at tcp:5037
* daemon started successfully
List of devices attached
192.168.1.5:41231      device product:panther model:Pixel_7 device:panther transport_id:2
adb-28141FDH2000ZB-Wc7xYz._adb-tls-connect._tcp device product:a54x model:SM_A546E transport_id:3
R58M123ABC             unauthorized usb:1-1 transport_id:1
emulator-5554          offline

";

        let found = devices(text);

        assert_eq!(found.len(), 4);
        assert_eq!(found[0].serial, "192.168.1.5:41231");
        assert_eq!(found[0].model.as_deref(), Some("Pixel 7"));
        assert!(found[0].wireless && found[0].ready());
        assert!(found[1].wireless);
        assert_eq!(found[1].model.as_deref(), Some("SM A546E"));
        assert!(!found[2].wireless && !found[2].ready());
        assert_eq!(found[2].state, "unauthorized");
        assert_eq!(found[3].model, None);
    }

    #[test]
    fn no_devices_is_an_empty_list() {
        assert!(devices("List of devices attached\n\n").is_empty());
    }

    #[test]
    fn mdns_services_are_read_in_both_formats() {
        let text = "\
List of discovered mdns services
adb-28141FDH2000ZB-Wc7xYz\t_adb-tls-connect._tcp\t192.168.1.5:41231
aujar-1a2b3c4d5e\t_adb-tls-pairing._tcp\t192.168.1.5:37123
adb-OLD-abc._adb-tls-pairing._tcp.\t192.168.1.9:40001
something\t_other._tcp\t192.168.1.9:1
garbage line
";

        let found = mdns_services(text);

        assert_eq!(
            found,
            vec![
                MdnsService {
                    instance: "adb-28141FDH2000ZB-Wc7xYz".to_owned(),
                    kind: ServiceKind::Connect,
                    address: "192.168.1.5:41231".parse().unwrap(),
                },
                MdnsService {
                    instance: "aujar-1a2b3c4d5e".to_owned(),
                    kind: ServiceKind::Pairing,
                    address: "192.168.1.5:37123".parse().unwrap(),
                },
                MdnsService {
                    instance: "adb-OLD-abc".to_owned(),
                    kind: ServiceKind::Pairing,
                    address: "192.168.1.9:40001".parse().unwrap(),
                },
            ]
        );
    }

    #[test]
    fn a_successful_pair_gives_the_guid() {
        let out = "Successfully paired to 192.168.1.5:37123 [guid=adb-28141FDH2000ZB-Wc7xYz]\n";

        assert_eq!(
            pair_result(out, ""),
            Ok(Some("adb-28141FDH2000ZB-Wc7xYz".to_owned()))
        );
        assert_eq!(
            pair_result("Successfully paired to 1.2.3.4:5\n", ""),
            Ok(None)
        );
    }

    #[test]
    fn a_failed_pair_explains_why() {
        let error = pair_result(
            "",
            "* daemon started successfully\nFailed: Wrong password or connection was dropped.\n",
        )
        .unwrap_err();

        assert_eq!(error, "Failed: Wrong password or connection was dropped.");
        assert_eq!(
            pair_result("", "").unwrap_err(),
            "adb could not pair with the phone."
        );
    }

    #[test]
    fn connect_results() {
        assert_eq!(
            connect_result("connected to 192.168.1.5:41231\n", ""),
            Ok(false)
        );
        assert_eq!(
            connect_result("already connected to 192.168.1.5:41231\n", ""),
            Ok(true)
        );
        assert!(
            connect_result(
                "failed to connect to '192.168.1.5:41231': Connection refused\n",
                ""
            )
            .unwrap_err()
            .contains("Connection refused")
        );
        assert!(connect_result("failed to authenticate to 192.168.1.5:41231\n", "").is_err());
        assert!(connect_result("", "").is_err());
    }

    #[test]
    fn disconnect_results() {
        assert_eq!(
            disconnect_result("disconnected 192.168.1.5:41231\n", ""),
            Ok(())
        );
        assert!(disconnect_result("", "error: no such device '1.2.3.4:5'\n").is_err());
    }

    #[test]
    fn mdns_check() {
        assert!(mdns_available(
            "mdns daemon version [adb discovery 0.0.0]\n",
            ""
        ));
        assert!(!mdns_available("", "ERROR: mdns daemon unavailable\n"));
    }

    #[test]
    fn version_line() {
        let text =
            "Android Debug Bridge version 1.0.41\nVersion 37.0.3-16887417\nInstalled as /x/adb\n";

        assert_eq!(
            version(text).as_deref(),
            Some("platform-tools 37.0.3-16887417")
        );
        assert_eq!(
            version("Android Debug Bridge version 1.0.39\n").as_deref(),
            Some("Android Debug Bridge version 1.0.39")
        );
        assert_eq!(version(""), None);
    }

    #[test]
    fn typed_addresses() {
        assert_eq!(
            address(" 192.168.1.5:37123 ").unwrap(),
            "192.168.1.5:37123".parse().unwrap()
        );
        assert!(address("[fe80::1]:37123").is_ok());
        assert!(address("192.168.1.5").is_err());
        assert!(address("phone.local:5555").is_err());
        assert!(address("--help").is_err());
        assert!(address("192.168.1.5:0").is_err());
    }

    #[test]
    fn typed_codes() {
        assert_eq!(pairing_code("482913").unwrap(), "482913");
        assert_eq!(pairing_code(" 482 913 ").unwrap(), "482913");
        assert!(pairing_code("48291").is_err());
        assert!(pairing_code("48291a").is_err());
        assert!(pairing_code("4829131").is_err());
    }

    #[test]
    fn typed_pairing_lines() {
        assert_eq!(pairing_line("482913").unwrap(), (None, "482913".to_owned()));
        assert_eq!(
            pairing_line("192.168.1.5:37123 482913").unwrap(),
            (
                Some("192.168.1.5:37123".parse().unwrap()),
                "482913".to_owned()
            )
        );
        assert_eq!(
            pairing_line("482 913 192.168.1.5:37123").unwrap(),
            (
                Some("192.168.1.5:37123".parse().unwrap()),
                "482913".to_owned()
            )
        );
        assert!(pairing_line("192.168.1.5:1 192.168.1.5:2 482913").is_err());
        assert!(pairing_line("192.168.1.5 482913").is_err());
        assert!(pairing_line("").is_err());
    }

    #[test]
    fn serials_to_disconnect() {
        assert!(wireless_serial("192.168.1.5:41231").is_ok());
        assert!(wireless_serial("adb-28141FDH2000ZB-Wc7xYz._adb-tls-connect._tcp").is_ok());
        assert!(wireless_serial("R58M123ABC").is_err());
        assert!(wireless_serial("-s").is_err());
        assert!(wireless_serial("a b._adb-tls-connect._tcp").is_err());
    }
}
