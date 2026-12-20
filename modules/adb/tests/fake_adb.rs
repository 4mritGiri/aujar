//! The pairing flows against a fake `adb` (a shell script) that plays a phone on the network:
//! it advertises a pairing service, checks the secret, and then accepts `adb connect`.
#![cfg(unix)]
// Helpers outside `#[test]` functions may unwrap too: here a panic is a failed test.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    sync::OnceLock,
    time::Duration,
};

use aujar_adb::{AdbError, AdbModule, QrPairing};

// Run through a per-test symlink, so `$0`'s folder is that test's phone.
const SCRIPT: &str = r#"#!/bin/sh
D="${0%/*}"
case "$1" in
version)
  echo "Android Debug Bridge version 1.0.41"
  echo "Version 99.0.0-test"
  ;;
mdns)
  if [ "$2" = check ]; then echo "mdns daemon version [fake]"; exit 0; fi
  echo "List of discovered mdns services"
  if [ -f "$D/qr_name" ] && [ ! -f "$D/paired" ]; then
    printf '%s\t_adb-tls-pairing._tcp\t192.168.7.9:37000\n' "$(cat "$D/qr_name")"
  fi
  if [ -f "$D/code_wait" ] && [ ! -f "$D/paired" ]; then
    printf 'adb-FAKE-xyz\t_adb-tls-pairing._tcp\t192.168.7.9:37001\n'
  fi
  if [ -f "$D/paired" ]; then
    printf 'adb-FAKE-xyz\t_adb-tls-connect._tcp\t192.168.7.9:41000\n'
  fi
  ;;
pair)
  echo "$2 $3" >> "$D/pair_calls"
  if [ "$3" = "$(cat "$D/secret")" ]; then
    touch "$D/paired"
    echo "Successfully paired to $2 [guid=adb-FAKE-xyz]"
  else
    echo "Failed: Wrong password or connection was dropped."
    exit 1
  fi
  ;;
connect)
  if [ -f "$D/paired" ]; then touch "$D/connected"; echo "connected to $2"
  else echo "failed to connect to '$2': Connection refused"; fi
  ;;
devices)
  echo "List of devices attached"
  if [ -f "$D/connected" ]; then
    printf '192.168.7.9:41000\tdevice product:x model:Fake_Phone transport_id:1\n'
  fi
  ;;
disconnect)
  rm -f "$D/connected"
  echo "disconnected $2"
  ;;
esac
"#;

struct Phone {
    _temp: tempfile::TempDir,
    dir: PathBuf,
    module: AdbModule,
}

/// The fake `adb`, written once before any test runs it. A script written per test fails at
/// random with "Text file busy" (ETXTBSY): while one test still has its script open for writing,
/// another test's fork can inherit that descriptor, and Linux refuses to run a file someone may
/// be writing. Each test links to this one instead, and a symlink never opens it for writing.
fn shared_script() -> &'static Path {
    static SCRIPT_PATH: OnceLock<PathBuf> = OnceLock::new();

    SCRIPT_PATH.get_or_init(|| {
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR"));
        let path = dir.join("aujar-fake-adb.sh");
        // Written aside and renamed into place: a run still using the old file keeps its copy.
        let fresh = dir.join(format!("aujar-fake-adb.{}.tmp", std::process::id()));

        fs::write(&fresh, SCRIPT).unwrap();
        fs::set_permissions(&fresh, fs::Permissions::from_mode(0o755)).unwrap();
        fs::rename(&fresh, &path).unwrap();
        path
    })
}

fn phone() -> Phone {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path().to_path_buf();
    let script = dir.join("adb");

    std::os::unix::fs::symlink(shared_script(), &script).unwrap();

    Phone {
        module: AdbModule::with_binary(Some(script), Duration::from_millis(20)),
        _temp: temp,
        dir,
    }
}

fn write(dir: &Path, name: &str, text: &str) {
    fs::write(dir.join(name), text).unwrap();
}

#[tokio::test]
async fn a_scanned_qr_code_pairs_and_connects() {
    let phone = phone();
    let pairing = QrPairing::generate();

    write(&phone.dir, "secret", &pairing.password);

    // The phone scans the code a moment after it is shown.
    let scan = {
        let dir = phone.dir.clone();
        let service = pairing.service.clone();

        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(100)).await;
            write(&dir, "qr_name", &service);
        })
    };

    let paired = phone
        .module
        .pair_qr(&pairing.service, &pairing.password, Duration::from_secs(10))
        .await
        .unwrap();

    scan.await.unwrap();

    assert_eq!(paired.address, "192.168.7.9:37000");
    assert_eq!(paired.guid.as_deref(), Some("adb-FAKE-xyz"));
    assert_eq!(paired.note, None);

    let device = paired.device.unwrap();
    assert_eq!(device.serial, "192.168.7.9:41000");
    assert_eq!(device.model.as_deref(), Some("Fake Phone"));
    assert!(device.wireless);

    let calls = fs::read_to_string(phone.dir.join("pair_calls")).unwrap();
    assert_eq!(
        calls.trim(),
        format!("192.168.7.9:37000 {}", pairing.password)
    );
}

#[tokio::test]
async fn a_pairing_code_finds_the_phone_by_itself() {
    let phone = phone();

    write(&phone.dir, "secret", "482913");
    write(&phone.dir, "code_wait", "");

    let paired = phone.module.pair_code(None, "482 913").await.unwrap();

    assert_eq!(paired.address, "192.168.7.9:37001");
    assert_eq!(
        paired.device.map(|device| device.serial).as_deref(),
        Some("192.168.7.9:41000")
    );
}

#[tokio::test]
async fn a_wrong_code_reports_what_adb_said() {
    let phone = phone();

    write(&phone.dir, "secret", "482913");

    let error = phone
        .module
        .pair_code(Some("192.168.7.9:37001".parse().unwrap()), "111111")
        .await
        .unwrap_err();

    assert!(error.to_string().contains("Wrong password"), "{error}");
}

#[tokio::test]
async fn no_phone_showing_a_code_is_explained() {
    let phone = phone();

    let error = phone.module.pair_code(None, "482913").await.unwrap_err();

    assert!(matches!(error, AdbError::NoPairingService), "{error}");
}

#[tokio::test]
async fn an_unscanned_qr_code_times_out() {
    let phone = phone();
    let pairing = QrPairing::generate();

    let error = phone
        .module
        .pair_qr(&pairing.service, &pairing.password, Duration::ZERO)
        .await
        .unwrap_err();

    assert!(matches!(error, AdbError::NoPhone(0)), "{error}");
}

#[tokio::test]
async fn a_waiting_qr_code_can_be_cancelled() {
    let phone = phone();
    let pairing = QrPairing::generate();

    let cancel = {
        let module = phone.module.clone();

        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(100)).await;
            module.cancel_qr();
        })
    };

    let error = phone
        .module
        .pair_qr(&pairing.service, &pairing.password, Duration::from_secs(10))
        .await
        .unwrap_err();

    cancel.await.unwrap();

    assert!(matches!(error, AdbError::Cancelled), "{error}");
}

#[tokio::test]
async fn status_lists_devices_and_phones_waiting_for_a_code() {
    let phone = phone();

    write(&phone.dir, "code_wait", "");

    let status = phone.module.status().await;

    assert!(status.installed);
    assert_eq!(
        status.version.as_deref(),
        Some("platform-tools 99.0.0-test")
    );
    assert!(status.devices.is_empty());
    assert_eq!(status.pairing.len(), 1);
    assert_eq!(status.error, None);

    // Connect and disconnect a phone that was paired before.
    write(&phone.dir, "paired", "");

    let already = phone
        .module
        .connect("192.168.7.9:41000".parse().unwrap())
        .await
        .unwrap();
    assert!(!already);
    assert_eq!(phone.module.status().await.devices.len(), 1);

    phone.module.disconnect("192.168.7.9:41000").await.unwrap();
    assert!(phone.module.status().await.devices.is_empty());
}
