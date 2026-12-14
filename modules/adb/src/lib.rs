//! Android wireless debugging for Aujar.
//!
//! Pair a phone with this computer over Wi-Fi and connect `adb` to it, without a USB cable:
//!
//! - **QR code** ([`qr`]): Aujar shows a code; on the phone, Wireless debugging → Pair device
//!   with QR code. Aujar finds the phone on the network and pairs and connects by itself.
//! - **Pairing code**: on the phone, Pair device with pairing code; type the six digits (and,
//!   when the phone cannot be found on the network, the address it shows).
//!
//! The module only runs the user's own `adb` ([`locate`]) with fixed arguments; it keeps no
//! keys of its own (adb stores the pairing in `~/.android`). See docs/ANDROID.md.

pub mod api;
pub mod locate;
pub mod parse;
pub mod qr;

use std::{
    net::SocketAddr,
    path::PathBuf,
    process::Stdio,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

use async_trait::async_trait;
use aujar_runtime::{Capability, Module, ModuleContext, ModuleMetadata, RuntimeError};

pub use api::{AdbRequest, AdbResponse, AdbStatus, Paired};
pub use parse::{AdbDevice, MdnsService, ServiceKind};
pub use qr::{QrMatrix, QrPairing};

const CAPABILITIES: &[Capability] = &[Capability::ExecuteCommand, Capability::Network];

static METADATA: ModuleMetadata = ModuleMetadata::new(
    "adb",
    "Android",
    env!("CARGO_PKG_VERSION"),
    "Pair an Android phone for wireless debugging (QR code or pairing code) and connect adb.",
    CAPABILITIES,
);

/// How long a quick adb command (`devices`, `mdns services`, `connect`) may take.
const QUICK: Duration = Duration::from_secs(15);
/// How long `adb pair` may take (it talks to the phone).
const PAIRING: Duration = Duration::from_secs(30);
/// How long to wait after pairing for the phone to appear and be connected.
const SETTLE: Duration = Duration::from_secs(12);
/// The longest a QR code may wait for a phone.
pub const MAX_QR_WAIT: Duration = Duration::from_secs(600);

#[derive(Debug, thiserror::Error)]
pub enum AdbError {
    #[error(
        "adb is not installed: install Android SDK platform-tools (or your distribution's \
         `adb` package), or set AUJAR_ADB_BIN for the daemon (see docs/ANDROID.md)"
    )]
    NotInstalled,

    #[error("failed to run {path}: {source}")]
    Spawn {
        path: String,
        source: std::io::Error,
    },

    #[error("`adb {command}` did not finish within {seconds} s")]
    TimedOut { command: String, seconds: u64 },

    #[error(
        "adb cannot look for phones on the network (`adb mdns check` failed). Update \
         platform-tools, or pair with the code and the address the phone shows"
    )]
    NoDiscovery,

    #[error(
        "no phone scanned the QR code within {0} s. On the phone: Developer options → Wireless \
         debugging → Pair device with QR code; the phone and this computer must be on the same \
         Wi-Fi network"
    )]
    NoPhone(u64),

    #[error(
        "no phone is showing a pairing code. On the phone: Wireless debugging → Pair device with \
         pairing code, or type the IP address and port it shows as well"
    )]
    NoPairingService,

    #[error(
        "several phones are showing a pairing code ({0}); type the IP address and port as well"
    )]
    SeveralPairingServices(String),

    #[error("pairing was cancelled")]
    Cancelled,

    /// Bad input or adb's own explanation of a failure.
    #[error("{0}")]
    Failed(String),
}

/// What an adb run printed.
#[derive(Debug, Clone, Default)]
struct Output {
    stdout: String,
    stderr: String,
}

/// Cheap to clone; every clone shares the record of the running QR pairing.
#[derive(Clone)]
pub struct AdbModule {
    /// A fixed executable, used by tests. `None` means look it up each time.
    binary: Option<PathBuf>,
    /// Bumped to cancel the QR pairing that is waiting (a newer one, or a Cancel request).
    qr_generation: Arc<AtomicU64>,
    /// How often to look for the phone while waiting.
    poll: Duration,
}

impl Default for AdbModule {
    fn default() -> Self {
        Self {
            binary: None,
            qr_generation: Arc::default(),
            poll: Duration::from_secs(1),
        }
    }
}

impl AdbModule {
    pub fn new() -> Self {
        Self::default()
    }

    /// Use a fixed executable instead of searching (`None` behaves as "not installed"), and
    /// look for the phone every `poll` (tests).
    pub fn with_binary(binary: Option<PathBuf>, poll: Duration) -> Self {
        Self {
            binary: Some(binary.unwrap_or_default()),
            qr_generation: Arc::default(),
            poll,
        }
    }

    fn executable(&self) -> Option<PathBuf> {
        match &self.binary {
            Some(path) if path.as_os_str().is_empty() => None,
            Some(path) => Some(path.clone()),
            None => locate::locate(),
        }
    }

    /// Run `adb <args>`, giving up after `limit`. The process is killed if it overruns.
    async fn adb(&self, args: &[&str], limit: Duration) -> Result<Output, AdbError> {
        let path = self.executable().ok_or(AdbError::NotInstalled)?;

        let mut command = tokio::process::Command::new(&path);

        command
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);

        let child = command.spawn().map_err(|source| AdbError::Spawn {
            path: path.display().to_string(),
            source,
        })?;

        let output = tokio::time::timeout(limit, child.wait_with_output())
            .await
            .map_err(|_| AdbError::TimedOut {
                // The pairing code or password is never echoed into messages or logs.
                command: args.first().copied().unwrap_or_default().to_owned(),
                seconds: limit.as_secs(),
            })?
            .map_err(|source| AdbError::Spawn {
                path: path.display().to_string(),
                source,
            })?;

        Ok(Output {
            stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        })
    }

    /// Installed adb, its version, the devices and the phones waiting to be paired.
    pub async fn status(&self) -> AdbStatus {
        let Some(path) = self.executable() else {
            return AdbStatus::default();
        };

        let mut status = AdbStatus {
            installed: true,
            path: Some(path.display().to_string()),
            ..AdbStatus::default()
        };

        match self.adb(&["version"], QUICK).await {
            Ok(output) => status.version = parse::version(&output.stdout),
            Err(error) => {
                status.error = Some(error.to_string());
                return status;
            }
        }

        match self.devices().await {
            Ok(devices) => status.devices = devices,
            Err(error) => status.error = Some(error.to_string()),
        }

        if let Ok(services) = self.mdns_services().await {
            status.pairing = services
                .into_iter()
                .filter(|service| service.kind == ServiceKind::Pairing)
                // Our own QR service is not something to type a code for.
                .filter(|service| !service.instance.starts_with(qr::SERVICE_PREFIX))
                .collect();
        }

        status
    }

    pub async fn devices(&self) -> Result<Vec<AdbDevice>, AdbError> {
        let output = self.adb(&["devices", "-l"], QUICK).await?;

        Ok(parse::devices(&output.stdout))
    }

    pub async fn mdns_services(&self) -> Result<Vec<MdnsService>, AdbError> {
        let output = self.adb(&["mdns", "services"], QUICK).await?;

        Ok(parse::mdns_services(&output.stdout))
    }

    async fn check_discovery(&self) -> Result<(), AdbError> {
        let output = self.adb(&["mdns", "check"], QUICK).await?;

        if parse::mdns_available(&output.stdout, &output.stderr) {
            Ok(())
        } else {
            Err(AdbError::NoDiscovery)
        }
    }

    /// `adb pair`; the guid it returns names the phone's connect service.
    async fn pair(&self, address: SocketAddr, secret: &str) -> Result<Option<String>, AdbError> {
        let address = address.to_string();
        let output = self
            .adb(&["pair", &address, secret], PAIRING)
            .await
            .map_err(|error| unreachable(error, &address))?;

        parse::pair_result(&output.stdout, &output.stderr).map_err(AdbError::Failed)
    }

    /// `adb connect`. Returns whether it was connected already.
    pub async fn connect(&self, address: SocketAddr) -> Result<bool, AdbError> {
        let address = address.to_string();
        let output = self
            .adb(&["connect", &address], QUICK)
            .await
            .map_err(|error| unreachable(error, &address))?;

        parse::connect_result(&output.stdout, &output.stderr).map_err(AdbError::Failed)
    }

    /// `adb disconnect <serial>` for a Wi-Fi device.
    pub async fn disconnect(&self, serial: &str) -> Result<(), AdbError> {
        let serial = parse::wireless_serial(serial).map_err(AdbError::Failed)?;
        let output = self.adb(&["disconnect", &serial], QUICK).await?;

        parse::disconnect_result(&output.stdout, &output.stderr).map_err(AdbError::Failed)
    }

    /// Stop the QR pairing that is waiting for a phone, if any.
    pub fn cancel_qr(&self) {
        self.qr_generation.fetch_add(1, Ordering::SeqCst);
    }

    /// Wait up to `wait` for a phone to scan the QR code made from `service` and `password`,
    /// then pair and connect. A newer QR pairing or [`Self::cancel_qr`] ends the wait.
    pub async fn pair_qr(
        &self,
        service: &str,
        password: &str,
        wait: Duration,
    ) -> Result<Paired, AdbError> {
        if !qr::valid_credential(service) || !qr::valid_credential(password) {
            return Err(AdbError::Failed(
                "The QR service name and password may hold letters, digits and - only.".to_owned(),
            ));
        }

        let wait = wait.min(MAX_QR_WAIT);
        let generation = self.qr_generation.fetch_add(1, Ordering::SeqCst) + 1;
        let cancelled = || self.qr_generation.load(Ordering::SeqCst) != generation;
        let deadline = Instant::now() + wait;

        self.check_discovery().await?;

        tracing::info!(service, "waiting for a phone to scan the pairing QR code");

        loop {
            if cancelled() {
                return Err(AdbError::Cancelled);
            }

            let found = self
                .mdns_services()
                .await?
                .into_iter()
                .find(|found| found.kind == ServiceKind::Pairing && found.instance == service);

            if let Some(found) = found {
                tracing::info!(address = %found.address, "phone scanned the QR code; pairing");

                let guid = self.pair(found.address, password).await?;

                return Ok(self.settle(found.address, guid).await);
            }

            if Instant::now() >= deadline {
                return Err(AdbError::NoPhone(wait.as_secs()));
            }

            tokio::time::sleep(self.poll).await;
        }
    }

    /// Pair with the six-digit code. Without an address, the one phone showing a pairing code
    /// on the network is used.
    pub async fn pair_code(
        &self,
        address: Option<SocketAddr>,
        code: &str,
    ) -> Result<Paired, AdbError> {
        let code = parse::pairing_code(code).map_err(AdbError::Failed)?;

        let address = match address {
            Some(address) => address,
            None => self.only_pairing_service().await?,
        };

        tracing::info!(%address, "pairing with a pairing code");

        let guid = self.pair(address, &code).await?;

        Ok(self.settle(address, guid).await)
    }

    async fn only_pairing_service(&self) -> Result<SocketAddr, AdbError> {
        self.check_discovery().await?;

        let waiting: Vec<MdnsService> = self
            .mdns_services()
            .await?
            .into_iter()
            .filter(|service| service.kind == ServiceKind::Pairing)
            .filter(|service| !service.instance.starts_with(qr::SERVICE_PREFIX))
            .collect();

        match waiting.as_slice() {
            [] => Err(AdbError::NoPairingService),
            [only] => Ok(only.address),
            several => Err(AdbError::SeveralPairingServices(
                several
                    .iter()
                    .map(|service| service.address.to_string())
                    .collect::<Vec<_>>()
                    .join(", "),
            )),
        }
    }

    /// After pairing: wait for the phone to show up as a device, connecting to its connect
    /// service if adb does not do that by itself.
    async fn settle(&self, paired_at: SocketAddr, guid: Option<String>) -> Paired {
        let mut paired = Paired {
            address: paired_at.to_string(),
            guid: guid.clone(),
            device: None,
            note: None,
        };

        let is_this_phone = |serial: &str| {
            guid.as_deref().is_some_and(|guid| serial.starts_with(guid))
                || serial
                    .parse::<SocketAddr>()
                    .is_ok_and(|address| address.ip() == paired_at.ip())
        };

        let deadline = Instant::now() + SETTLE;

        loop {
            if let Ok(devices) = self.devices().await {
                if let Some(device) = devices
                    .into_iter()
                    .find(|device| device.ready() && is_this_phone(&device.serial))
                {
                    paired.device = Some(device);
                    paired.note = None;
                    return paired;
                }
            }

            let connect = self.mdns_services().await.ok().and_then(|services| {
                services.into_iter().find(|service| {
                    service.kind == ServiceKind::Connect
                        && (guid.as_deref() == Some(service.instance.as_str())
                            || service.address.ip() == paired_at.ip())
                })
            });

            if let Some(service) = connect {
                match self.connect(service.address).await {
                    Ok(_) => {
                        if let Ok(devices) = self.devices().await {
                            paired.device = devices
                                .into_iter()
                                .find(|device| is_this_phone(&device.serial));
                        }

                        paired.device.get_or_insert_with(|| AdbDevice {
                            serial: service.address.to_string(),
                            state: "device".to_owned(),
                            model: None,
                            wireless: true,
                        });
                        paired.note = None;
                        return paired;
                    }
                    Err(error) => paired.note = Some(error.to_string()),
                }
            }

            if Instant::now() >= deadline {
                break;
            }

            tokio::time::sleep(self.poll).await;
        }

        paired.note.get_or_insert_with(|| {
            "Paired, but the phone is not connected yet. Connect to the IP address and port \
             shown at the top of the phone's Wireless debugging screen."
                .to_owned()
        });

        paired
    }
}

/// A timed-out `pair` or `connect` almost always means the phone cannot be reached.
fn unreachable(error: AdbError, address: &str) -> AdbError {
    match error {
        AdbError::TimedOut { seconds, .. } => AdbError::Failed(format!(
            "No answer from {address} within {seconds} s. Check that Wireless debugging is on, \
             the phone and this computer are on the same Wi-Fi network, and the address and \
             port match what the phone shows (they change each time Wireless debugging is \
             turned on)."
        )),
        other => other,
    }
}

#[async_trait]
impl Module for AdbModule {
    fn metadata(&self) -> &'static ModuleMetadata {
        &METADATA
    }

    async fn start(&self, _context: ModuleContext) -> Result<(), RuntimeError> {
        // Not having adb is normal: the module simply stays idle.
        match self.executable() {
            Some(path) => tracing::info!(path = %path.display(), "adb found"),
            None => tracing::info!("adb is not installed; Android pairing stays idle"),
        }

        Ok(())
    }

    async fn stop(&self) -> Result<(), RuntimeError> {
        self.cancel_qr();

        Ok(())
    }
}
