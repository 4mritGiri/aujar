//! `aujar adb ...`: pair an Android phone for wireless debugging and connect adb, through the
//! Aujar daemon (see docs/ANDROID.md).

use std::path::PathBuf;

use anyhow::{Result, bail};
use aujar_adb::QrPairing;
use aujar_ipc::{AdbRequest, AdbResponse, AdbStatus, Paired, Request, Response, send};
use clap::Subcommand;

#[derive(Debug, Subcommand)]
pub enum AdbAction {
    /// Show adb, the connected devices and the phones waiting to be paired.
    #[command(alias = "devices")]
    Status,

    /// Pair a phone over Wi-Fi. Without --code, show a QR code to scan with the phone
    /// (Developer options → Wireless debugging → Pair device with QR code).
    Pair {
        /// The 6-digit code from "Pair device with pairing code" on the phone.
        #[arg(long, short)]
        code: Option<String>,

        /// The IP address and port shown under the pairing code (192.168.1.5:37123). Only
        /// needed when the phone cannot be found on the network.
        #[arg(requires = "code")]
        address: Option<String>,

        /// How long to wait for the phone to scan the QR code, in seconds.
        #[arg(long, default_value_t = 120, value_parser = clap::value_parser!(u64).range(5..=600))]
        wait: u64,
    },

    /// Connect to a phone paired before: the IP address and port at the top of its Wireless
    /// debugging screen.
    Connect { address: String },

    /// Disconnect a Wi-Fi device (its address or the name `aujar adb status` shows).
    Disconnect { serial: String },
}

pub async fn run(action: AdbAction, socket: PathBuf) -> Result<()> {
    match action {
        AdbAction::Status => match ask(&socket, AdbRequest::Status).await? {
            AdbResponse::Status(status) => print_status(&status),
            other => bail!("unexpected answer: {other:?}"),
        },
        AdbAction::Pair {
            code: Some(code),
            address,
            ..
        } => match ask(&socket, AdbRequest::PairCode { address, code }).await? {
            AdbResponse::Paired(paired) => print_paired(&paired),
            other => bail!("unexpected answer: {other:?}"),
        },
        AdbAction::Pair {
            code: None, wait, ..
        } => pair_qr(&socket, wait).await?,
        AdbAction::Connect { address } => {
            match ask(&socket, AdbRequest::Connect { address }).await? {
                AdbResponse::Connected {
                    address,
                    already: true,
                } => println!("Already connected to {address}."),
                AdbResponse::Connected { address, .. } => println!("Connected to {address}."),
                other => bail!("unexpected answer: {other:?}"),
            }
        }
        AdbAction::Disconnect { serial } => {
            match ask(&socket, AdbRequest::Disconnect { serial }).await? {
                AdbResponse::Disconnected { serial } => println!("Disconnected {serial}."),
                other => bail!("unexpected answer: {other:?}"),
            }
        }
    }

    Ok(())
}

async fn ask(socket: &PathBuf, request: AdbRequest) -> Result<AdbResponse> {
    match send(socket, Request::Adb(request)).await? {
        Response::Adb(response) => Ok(response),
        Response::Error(message) => bail!(message),
        other => bail!("unexpected answer: {other:?}"),
    }
}

async fn pair_qr(socket: &PathBuf, wait: u64) -> Result<()> {
    let pairing = QrPairing::generate();
    let matrix = pairing.matrix().map_err(anyhow::Error::msg)?;

    println!("{}", matrix.to_terminal(2));
    println!("On the phone: Settings → Developer options → Wireless debugging →");
    println!("Pair device with QR code, then scan this code.");
    println!("The phone and this computer must be on the same Wi-Fi network.");
    println!("Waiting up to {wait} s… (Ctrl+C to stop)");

    let request = AdbRequest::PairQr {
        service: pairing.service.clone(),
        password: pairing.password.clone(),
        wait_seconds: wait,
    };

    tokio::select! {
        answer = ask(socket, request) => match answer? {
            AdbResponse::Paired(paired) => print_paired(&paired),
            other => bail!("unexpected answer: {other:?}"),
        },
        _ = tokio::signal::ctrl_c() => {
            // Stop the daemon waiting too; it is harmless if it already stopped.
            let _ = ask(socket, AdbRequest::CancelQr).await;
            bail!("stopped waiting for the phone");
        }
    }

    Ok(())
}

fn print_paired(paired: &Paired) {
    match &paired.device {
        Some(device) => {
            let name = device.model.as_deref().unwrap_or("the phone");

            println!("Paired and connected to {name}: {}", device.serial);
            println!("Try: adb -s {} shell", device.serial);
        }
        None => {
            println!("Paired with the phone at {}.", paired.address);

            if let Some(note) = &paired.note {
                println!("{note}");
            }

            println!("Then run: aujar adb connect <ip:port>");
        }
    }
}

fn print_status(status: &AdbStatus) {
    if !status.installed {
        println!(
            "adb:       not installed (install Android SDK platform-tools or your \
             distribution's `adb` package, or set AUJAR_ADB_BIN; see docs/ANDROID.md)"
        );
        return;
    }

    println!(
        "adb:       {}{}",
        status.path.as_deref().unwrap_or("?"),
        status
            .version
            .as_deref()
            .map(|version| format!(" ({version})"))
            .unwrap_or_default()
    );

    if let Some(error) = &status.error {
        println!("error:     {error}");
    }

    if status.devices.is_empty() {
        println!("devices:   none (pair a phone with `aujar adb pair`)");
    } else {
        println!("devices:");

        for device in &status.devices {
            println!(
                "  {:<48} {:<14} {:<13} {}",
                device.serial,
                device.model.as_deref().unwrap_or("-"),
                device.state,
                if device.wireless { "Wi-Fi" } else { "USB" }
            );
        }
    }

    if !status.pairing.is_empty() {
        println!("waiting to pair (use `aujar adb pair --code <6 digits>`):");

        for service in &status.pairing {
            println!("  {:<48} {}", service.instance, service.address);
        }
    }
}
