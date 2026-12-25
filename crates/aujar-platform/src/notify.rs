//! Desktop notifications on every platform, best effort:
//!
//! - Linux: `notify-send` (libnotify), and a sound through `canberra-gtk-play` or `paplay`.
//! - macOS: `osascript` `display notification`, with a sound.
//! - Windows: a toast through PowerShell's Windows Runtime classes (no window flashes).
//!
//! The text always travels as program arguments or environment variables, never inside a
//! script or a shell line.

use std::process::{Command, Stdio};

/// Run `command` quietly and say whether it worked.
fn quietly(command: &mut Command) -> bool {
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

/// Show `title` and `body`; `loud` also plays a sound and, on Linux, keeps it on screen
/// until it is dismissed. `false` when no notification could be shown.
pub fn show(title: &str, body: &str, loud: bool) -> bool {
    platform_show(title, body, loud)
}

/// The sound of a loud notification.
#[cfg(all(unix, not(target_os = "macos")))]
pub fn chime() {
    let sound = "/usr/share/sounds/freedesktop/stereo/complete.oga";

    let _ = quietly(Command::new("canberra-gtk-play").args(["-i", "complete"]))
        || (std::path::Path::new(sound).exists() && quietly(Command::new("paplay").arg(sound)));
}

#[cfg(all(unix, not(target_os = "macos")))]
fn platform_show(title: &str, body: &str, loud: bool) -> bool {
    let shown = quietly(Command::new("notify-send").args([
        "--app-name=Aujar",
        "--icon=alarm-symbolic",
        if loud {
            "--urgency=critical"
        } else {
            "--urgency=normal"
        },
        "--",
        title,
        body,
    ]));

    if loud {
        chime();
    }

    shown
}

#[cfg(target_os = "macos")]
fn platform_show(title: &str, body: &str, loud: bool) -> bool {
    let script = if loud {
        "display notification (item 2 of argv) with title (item 1 of argv) sound name \"Glass\""
    } else {
        "display notification (item 2 of argv) with title (item 1 of argv)"
    };

    quietly(Command::new("osascript").args([
        "-e",
        "on run argv",
        "-e",
        script,
        "-e",
        "end run",
        title,
        body,
    ]))
}

#[cfg(windows)]
fn platform_show(title: &str, body: &str, loud: bool) -> bool {
    use std::os::windows::process::CommandExt;

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    // Windows shows a toast only for a registered app; PowerShell's own id always is.
    const SCRIPT: &str = r#"
$ErrorActionPreference = 'Stop'
[void][Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType = WindowsRuntime]
[void][Windows.Data.Xml.Dom.XmlDocument, Windows.Data.Xml.Dom, ContentType = WindowsRuntime]
$e = [Security.SecurityElement]
$audio = if ($env:AUJAR_LOUD -eq '1') { "<audio src='ms-winsoundevent:Notification.Looping.Alarm' loop='false'/>" } else { '' }
$xml = New-Object Windows.Data.Xml.Dom.XmlDocument
$xml.LoadXml("<toast><visual><binding template='ToastGeneric'><text>" + $e::Escape($env:AUJAR_TITLE) + "</text><text>" + $e::Escape($env:AUJAR_BODY) + "</text></binding></visual>$audio</toast>")
$app = '{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\WindowsPowerShell\v1.0\powershell.exe'
[Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier($app).Show([Windows.UI.Notifications.ToastNotification]::new($xml))
"#;

    quietly(
        Command::new("powershell")
            .args(["-NoProfile", "-NonInteractive", "-Command", SCRIPT])
            .env("AUJAR_TITLE", title)
            .env("AUJAR_BODY", body)
            .env("AUJAR_LOUD", if loud { "1" } else { "0" })
            .creation_flags(CREATE_NO_WINDOW),
    )
}
