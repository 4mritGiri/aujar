//! Android: pair a phone for wireless debugging with a QR code or a pairing code, see the
//! connected devices, connect and disconnect. The daemon runs the user's own `adb`
//! (docs/ANDROID.md); the status refreshes while the page is open.

use std::time::Duration;

use aujar_adb::{QrMatrix, QrPairing, parse};
use aujar_ipc::{AdbRequest, AdbResponse, AdbStatus, Paired, Request, Response};
use aujar_settings_model::{AndroidLive, PageId};
use gpui::{AnyElement, Context, SharedString, div, prelude::*, px, rgb};

use super::{EditTarget, SettingsView};

/// How often the status refreshes while the page is open.
const REFRESH: Duration = Duration::from_secs(3);
/// How long the QR code waits for the phone.
const QR_WAIT: Duration = Duration::from_secs(120);
/// Side of one QR module, in pixels.
const MODULE: f32 = 5.;
/// Light modules around the code; scanners need some.
const QUIET: usize = 3;

#[derive(Default)]
pub(super) struct State {
    status: Option<Result<AdbStatus, String>>,
    refreshing: bool,
    /// The QR code on screen, while the daemon waits for a phone to scan it.
    qr: Option<QrMatrix>,
    /// Which QR attempt is current; answers to older ones are dropped.
    qr_attempt: u64,
    /// Something is running (`Pairing…`, `Connecting…`).
    busy: Option<String>,
    /// The result of the last action: the text and whether it is an error.
    note: Option<(String, bool)>,
}

/// Ask the daemon, waiting up to `limit`. Blocking: run it off the UI thread.
fn ask(request: AdbRequest, limit: Duration) -> Result<AdbResponse, String> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| error.to_string())?;

    runtime.block_on(async {
        let answer = tokio::time::timeout(
            limit,
            aujar_ipc::send(crate::bridge::socket_path(), Request::Adb(request)),
        )
        .await;

        match answer {
            Err(_) => Err("The Aujar daemon did not answer in time.".to_owned()),
            Ok(Err(_)) => Err(
                "The Aujar daemon is not running. Start it with `systemctl --user start aujar`."
                    .to_owned(),
            ),
            Ok(Ok(Response::Adb(response))) => Ok(response),
            Ok(Ok(Response::Error(message))) => Err(message),
            Ok(Ok(_)) => Err("The daemon sent an unexpected answer.".to_owned()),
        }
    })
}

fn fetch_status() -> Result<AdbStatus, String> {
    match ask(AdbRequest::Status, Duration::from_secs(20))? {
        AdbResponse::Status(status) => Ok(status),
        _ => Err("The daemon sent an unexpected answer.".to_owned()),
    }
}

/// What to tell the user after pairing.
fn describe_paired(paired: &Paired) -> (String, bool) {
    match &paired.device {
        Some(device) => (
            format!(
                "Paired and connected: {} ({}).",
                device.model.as_deref().unwrap_or("phone"),
                device.serial
            ),
            false,
        ),
        None => (
            paired
                .note
                .clone()
                .unwrap_or_else(|| format!("Paired with the phone at {}.", paired.address)),
            false,
        ),
    }
}

impl SettingsView {
    /// The sidebar badge's input; `None` until the daemon answered.
    pub(super) fn android_live(&self) -> Option<AndroidLive> {
        let status = self.android.status.as_ref()?.as_ref().ok()?;

        Some(if status.installed {
            AndroidLive::Devices(status.devices.iter().filter(|d| d.ready()).count())
        } else {
            AndroidLive::Missing
        })
    }

    pub(super) fn refresh_android(&mut self, cx: &mut Context<Self>) {
        if self.android.refreshing {
            return;
        }

        self.android.refreshing = true;

        cx.spawn(async move |this, cx| {
            let status = cx
                .background_executor()
                .spawn(async { fetch_status() })
                .await;

            let _ = this.update(cx, |this, cx| {
                this.android.refreshing = false;
                this.android.status = Some(status);
                cx.notify();
            });
        })
        .detach();
    }

    /// Re-ask the daemon every few seconds while this page is showing; stops when the window
    /// closes.
    pub(super) fn keep_android_status_fresh(cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            loop {
                let alive = this.update(cx, |this, cx| {
                    if this.page() == PageId::Android {
                        this.refresh_android(cx);
                    }
                });

                if alive.is_err() {
                    break;
                }

                cx.background_executor().timer(REFRESH).await;
            }
        })
        .detach();
    }

    /// Run `request` in the background, showing `busy` meanwhile, then show the answer.
    fn run_android(
        &mut self,
        request: AdbRequest,
        busy: &str,
        limit: Duration,
        cx: &mut Context<Self>,
    ) {
        self.android.busy = Some(busy.to_owned());
        self.android.note = None;

        cx.spawn(async move |this, cx| {
            let answer = cx
                .background_executor()
                .spawn(async move { ask(request, limit) })
                .await;

            let _ = this.update(cx, |this, cx| {
                this.android.busy = None;
                this.android.note = Some(match answer {
                    Ok(AdbResponse::Paired(paired)) => describe_paired(&paired),
                    Ok(AdbResponse::Connected {
                        address,
                        already: true,
                    }) => (format!("Already connected to {address}."), false),
                    Ok(AdbResponse::Connected { address, .. }) => {
                        (format!("Connected to {address}."), false)
                    }
                    Ok(AdbResponse::Disconnected { serial }) => {
                        (format!("Disconnected {serial}."), false)
                    }
                    Ok(_) => ("The daemon sent an unexpected answer.".to_owned(), true),
                    Err(message) => (message, true),
                });

                this.refresh_android(cx);
                cx.notify();
            });
        })
        .detach();
    }

    fn show_android_qr(&mut self, cx: &mut Context<Self>) {
        let pairing = QrPairing::generate();

        let matrix = match pairing.matrix() {
            Ok(matrix) => matrix,
            Err(error) => {
                self.android.note = Some((error, true));
                cx.notify();
                return;
            }
        };

        self.android.qr_attempt += 1;
        self.android.qr = Some(matrix);
        self.android.note = None;

        let attempt = self.android.qr_attempt;
        let request = AdbRequest::PairQr {
            service: pairing.service,
            password: pairing.password,
            wait_seconds: QR_WAIT.as_secs(),
        };

        cx.spawn(async move |this, cx| {
            // Pairing and connecting take a little longer than the wait itself.
            let answer = cx
                .background_executor()
                .spawn(async move { ask(request, QR_WAIT + Duration::from_secs(60)) })
                .await;

            let _ = this.update(cx, |this, cx| {
                // Cancelled, or replaced by a newer code: nothing to report.
                if this.android.qr_attempt != attempt || this.android.qr.is_none() {
                    return;
                }

                this.android.qr = None;
                this.android.note = Some(match answer {
                    Ok(AdbResponse::Paired(paired)) => describe_paired(&paired),
                    Ok(_) => ("The daemon sent an unexpected answer.".to_owned(), true),
                    Err(message) => (message, true),
                });

                this.refresh_android(cx);
                cx.notify();
            });
        })
        .detach();

        cx.notify();
    }

    fn cancel_android_qr(&mut self, cx: &mut Context<Self>) {
        self.android.qr = None;
        self.android.qr_attempt += 1;

        cx.background_executor()
            .spawn(async {
                let _ = ask(AdbRequest::CancelQr, Duration::from_secs(5));
            })
            .detach();

        cx.notify();
    }

    /// Save for the Android editors: pair with a code, or connect to an address.
    pub(super) fn commit_android(
        &mut self,
        target: &EditTarget,
        text: &str,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        match target {
            EditTarget::AdbPairCode => {
                let (address, code) = parse::pairing_line(text)?;

                self.run_android(
                    AdbRequest::PairCode {
                        address: address.map(|address| address.to_string()),
                        code,
                    },
                    "Pairing\u{2026}",
                    Duration::from_secs(90),
                    cx,
                );
            }
            EditTarget::AdbConnect => {
                let address = parse::address(text)?;

                self.run_android(
                    AdbRequest::Connect {
                        address: address.to_string(),
                    },
                    "Connecting\u{2026}",
                    Duration::from_secs(40),
                    cx,
                );
            }
            _ => {}
        }

        Ok(())
    }

    pub(super) fn android_page(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let installed = matches!(&self.android.status, Some(Ok(status)) if status.installed);

        let mut sections = vec![self.section("Status", self.android_status_rows(cx))];

        if installed {
            sections.push(self.section("Pair a phone", self.android_pair_rows(cx)));
            sections.push(self.section("Devices", self.android_device_rows(cx)));
        }

        sections.push(self.section(
            "About",
            vec![self.row(
                "How it works",
                "Aujar runs your own adb: adb pair, then adb connect. adb keeps the pairing in ~/.android; Aujar keeps nothing. The phone and this computer must be on the same Wi-Fi network. Details: docs/ANDROID.md",
                div(),
            )],
        ));

        sections
    }

    fn android_status_rows(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let pal = self.palette;

        let (headline, detail, color) = match &self.android.status {
            None => ("Checking\u{2026}".to_owned(), String::new(), pal.text_faint),
            Some(Err(message)) => (
                "Aujar is not running".to_owned(),
                message.clone(),
                pal.danger,
            ),
            Some(Ok(status)) if !status.installed => (
                "adb is not installed".to_owned(),
                "Install Android SDK platform-tools (or your distribution's adb package), or set AUJAR_ADB_BIN for the daemon. See docs/ANDROID.md."
                    .to_owned(),
                pal.text_faint,
            ),
            Some(Ok(status)) => {
                let mut detail = status.path.clone().unwrap_or_default();

                if let Some(version) = &status.version {
                    detail = format!("{version} \u{b7} {detail}");
                }

                match &status.error {
                    Some(error) => ("adb did not answer".to_owned(), error.clone(), pal.danger),
                    None => ("adb is ready".to_owned(), detail, pal.positive),
                }
            }
        };

        let refresh = self
            .pill("adb-refresh".into(), "Refresh", false)
            .on_click(cx.listener(|this, _event, _window, cx| this.refresh_android(cx)));

        let mut rows =
            vec![
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_3()
                    .px_4()
                    .py_3()
                    .child(
                        div()
                            .size(px(10.))
                            .rounded_full()
                            .flex_shrink_0()
                            .bg(rgb(color)),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .gap_1()
                            .child(div().text_sm().text_color(rgb(pal.text)).child(headline))
                            .children((!detail.is_empty()).then(|| {
                                div().text_xs().text_color(rgb(pal.text_dim)).child(detail)
                            })),
                    )
                    .child(refresh)
                    .into_any_element(),
            ];

        let message = match (&self.android.busy, &self.android.note) {
            (Some(busy), _) => Some((busy.clone(), false)),
            (None, Some(note)) => Some(note.clone()),
            (None, None) => None,
        };

        if let Some((text, error)) = message {
            rows.push(
                div()
                    .px_4()
                    .py_3()
                    .text_sm()
                    .text_color(rgb(if error { pal.danger } else { pal.text }))
                    .child(text)
                    .into_any_element(),
            );
        }

        rows
    }

    fn android_pair_rows(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut rows = Vec::new();
        let busy = self.android.busy.is_some();

        // ---- QR code ----
        match &self.android.qr {
            Some(matrix) => {
                let cancel = self
                    .pill("adb-qr-cancel".into(), "Cancel", false)
                    .on_click(cx.listener(|this, _event, _window, cx| this.cancel_android_qr(cx)));

                rows.push(self.row(
                    "Scan this with the phone",
                    "On the phone: Settings \u{2192} Developer options \u{2192} Wireless debugging \u{2192} Pair device with QR code. Aujar pairs and connects as soon as it is scanned (waits 2 minutes).",
                    cancel,
                ));
                rows.push(self.android_qr(matrix));
            }
            None => {
                let show = self
                    .pill("adb-qr".into(), "Show QR code", true)
                    .on_click(cx.listener(|this, _event, _window, cx| this.show_android_qr(cx)));

                rows.push(self.row(
                    "Pair with a QR code",
                    "The easiest way: show a code here and scan it from the phone's Wireless debugging screen (Android 11 or later).",
                    if busy { div().into_any_element() } else { show.into_any_element() },
                ));
            }
        }

        // ---- Pairing code ----
        let waiting = match &self.android.status {
            Some(Ok(status)) => status.pairing.clone(),
            _ => Vec::new(),
        };

        let editing_code = self
            .editing
            .as_ref()
            .is_some_and(|edit| edit.target == EditTarget::AdbPairCode);

        for (index, service) in waiting.iter().enumerate() {
            let prefill = format!("{} ", service.address);
            let enter = self
                .pill(
                    SharedString::from(format!("adb-code-{index}")),
                    "Enter code",
                    false,
                )
                .on_click(cx.listener(move |this, _event, _window, cx| {
                    this.start_edit(EditTarget::AdbPairCode, prefill.clone(), cx);
                }));

            rows.push(self.row(
                &format!("Phone showing a pairing code \u{b7} {}", service.address),
                &service.instance,
                enter,
            ));
        }

        let code = self
            .pill("adb-code".into(), "Pair with code", editing_code)
            .on_click(cx.listener(|this, _event, _window, cx| {
                if this
                    .editing
                    .as_ref()
                    .is_some_and(|edit| edit.target == EditTarget::AdbPairCode)
                {
                    this.editing = None;
                    cx.notify();
                } else {
                    this.start_edit(EditTarget::AdbPairCode, String::new(), cx);
                }
            }));

        rows.push(self.row(
            "Pair with a pairing code",
            "On the phone: Wireless debugging \u{2192} Pair device with pairing code. Type the 6 digits; add the IP address and port shown under them if the phone is not listed above.",
            if busy { div().into_any_element() } else { code.into_any_element() },
        ));

        if editing_code {
            rows.extend(self.editor_row(
                "The 6-digit code, optionally after the address: 192.168.1.5:37123 482913",
                false,
                cx,
            ));
        }

        rows
    }

    /// The QR code, drawn as runs of dark and light modules on white.
    fn android_qr(&self, matrix: &QrMatrix) -> AnyElement {
        let side = matrix.width() + 2 * QUIET;
        let dark =
            |x: usize, y: usize| x >= QUIET && y >= QUIET && matrix.is_dark(x - QUIET, y - QUIET);

        let rows = (0..side).map(|y| {
            let mut row = div().flex().flex_row().h(px(MODULE));
            let mut x = 0;

            while x < side {
                let colour = dark(x, y);
                let start = x;

                while x < side && dark(x, y) == colour {
                    x += 1;
                }

                row = row.child(
                    div()
                        .h_full()
                        .w(px(MODULE * (x - start) as f32))
                        .bg(rgb(if colour { 0x000000 } else { 0xffffff })),
                );
            }

            row
        });

        div()
            .flex()
            .flex_row()
            .justify_center()
            .px_4()
            .py_3()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_shrink_0()
                    .bg(rgb(0xffffff))
                    .children(rows),
            )
            .into_any_element()
    }

    fn android_device_rows(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let devices = match &self.android.status {
            Some(Ok(status)) => status.devices.clone(),
            _ => Vec::new(),
        };

        let mut rows: Vec<AnyElement> = devices
            .into_iter()
            .enumerate()
            .map(|(index, device)| {
                let name = device
                    .model
                    .clone()
                    .unwrap_or_else(|| device.serial.clone());

                let state = match device.state.as_str() {
                    "device" => "connected".to_owned(),
                    "unauthorized" => "allow debugging on the phone".to_owned(),
                    other => other.to_owned(),
                };

                let hint = format!(
                    "{} \u{b7} {} \u{b7} {state}",
                    device.serial,
                    if device.wireless { "Wi-Fi" } else { "USB" }
                );

                let control = if device.wireless {
                    let serial = device.serial.clone();

                    self.pill(
                        SharedString::from(format!("adb-disconnect-{index}")),
                        "Disconnect",
                        false,
                    )
                    .on_click(cx.listener(move |this, _event, _window, cx| {
                        this.run_android(
                            AdbRequest::Disconnect {
                                serial: serial.clone(),
                            },
                            "Disconnecting\u{2026}",
                            Duration::from_secs(30),
                            cx,
                        );
                    }))
                    .into_any_element()
                } else {
                    div().into_any_element()
                };

                self.row(&name, &hint, control)
            })
            .collect();

        if rows.is_empty() {
            rows.push(self.row(
                "No devices",
                "Pair a phone above, or plug one in with USB debugging on.",
                div(),
            ));
        }

        let editing = self
            .editing
            .as_ref()
            .is_some_and(|edit| edit.target == EditTarget::AdbConnect);

        let connect = self
            .pill("adb-connect".into(), "Connect", editing)
            .on_click(cx.listener(|this, _event, _window, cx| {
                if this
                    .editing
                    .as_ref()
                    .is_some_and(|edit| edit.target == EditTarget::AdbConnect)
                {
                    this.editing = None;
                    cx.notify();
                } else {
                    this.start_edit(EditTarget::AdbConnect, String::new(), cx);
                }
            }));

        rows.push(self.row(
            "Connect a paired phone",
            "Phones paired before usually connect by themselves. If not, type the IP address and port shown at the top of the phone's Wireless debugging screen.",
            connect,
        ));

        if editing {
            rows.extend(self.editor_row(
                "IP address and port, such as 192.168.1.5:41231",
                false,
                cx,
            ));
        }

        rows
    }
}
