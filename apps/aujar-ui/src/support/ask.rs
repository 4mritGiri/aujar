//! A desktop notification with buttons, on Linux. The desktop is asked over D-Bus and not through
//! `notify-send`: version 0.8.8 says that GNOME has no buttons, shows the notification without
//! them and fails.

use aujar_platform::notify;

/// What became of a notification with buttons.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub enum Answer {
    /// The button with this name; `default` for the notification itself.
    Chosen(String),
    /// It was closed without one.
    Closed,
    /// There are no buttons here, so it was shown without.
    Plain,
}

/// Show a loud notification with buttons, each a name and what it says, and wait until one is
/// chosen or it is closed: call it on a thread of its own.
pub fn ask(title: &str, body: &str, buttons: &[(&str, &str)]) -> Answer {
    #[cfg(target_os = "linux")]
    match async_io::block_on(linux::show(title, body, buttons)) {
        Ok(Some((bus, signals, id))) => {
            notify::chime();
            return async_io::block_on(linux::answer(&bus, signals, id));
        }
        Ok(None) => {}
        Err(error) => tracing::debug!(%error, "no notification with buttons"),
    }

    #[cfg(not(target_os = "linux"))]
    let _ = buttons;

    if !notify::show(title, body, true) {
        tracing::warn!("a notification could not be shown");
    }

    Answer::Plain
}

#[cfg(target_os = "linux")]
mod linux {
    use super::Answer;
    use std::{collections::HashMap, pin::Pin, time::Duration};
    use zbus::{
        Connection, MatchRule, MessageStream, export::futures_core::Stream, zvariant::Value,
    };

    const NAME: &str = "org.freedesktop.Notifications";
    const PATH: &str = "/org/freedesktop/Notifications";

    /// `None` when the desktop has no buttons.
    pub async fn show(
        title: &str,
        body: &str,
        buttons: &[(&str, &str)],
    ) -> zbus::Result<Option<(Connection, MessageStream, u32)>> {
        let bus = zbus::connection::Builder::session()?
            .method_timeout(Duration::from_secs(10))
            .build()
            .await?;
        let can: Vec<String> = bus
            .call_method(Some(NAME), PATH, Some(NAME), "GetCapabilities", &())
            .await?
            .body()
            .deserialize()?;

        if !can.iter().any(|name| name == "actions") {
            return Ok(None);
        }

        // Listened to before it is shown, so that no answer is missed.
        let rule = MatchRule::builder()
            .msg_type(zbus::message::Type::Signal)
            .sender(NAME)?
            .interface(NAME)?
            .path(PATH)?
            .build();
        let signals = MessageStream::for_match_rule(rule, &bus, None).await?;
        let body = if can.iter().any(|name| name == "body-markup") {
            plain(body)
        } else {
            body.to_owned()
        };
        let actions: Vec<&str> = buttons
            .iter()
            .flat_map(|(name, label)| [*name, *label])
            .collect();
        // It stays until it is answered.
        let hints = HashMap::from([
            ("urgency", Value::U8(2)),
            // Whose name and icon it has.
            ("desktop-entry", Value::from("aujar")),
        ]);
        let id: u32 = bus
            .call_method(
                Some(NAME),
                PATH,
                Some(NAME),
                "Notify",
                &(
                    "Aujar",
                    0_u32,
                    "alarm-symbolic",
                    title,
                    body,
                    actions,
                    hints,
                    0_i32,
                ),
            )
            .await?
            .body()
            .deserialize()?;

        Ok(Some((bus, signals, id)))
    }

    /// Wait for what is done with the notification `id`. `_bus` stays open: some desktops take
    /// away what a program that is gone has shown.
    pub async fn answer(_bus: &Connection, mut signals: MessageStream, id: u32) -> Answer {
        loop {
            let next = std::future::poll_fn(|cx| Pin::new(&mut signals).poll_next(cx)).await;
            let Some(Ok(message)) = next else {
                return Answer::Closed;
            };
            let header = message.header();
            let body = message.body();

            match header.member().map(|member| member.as_str()) {
                Some("ActionInvoked") => {
                    if let Ok((of, name)) = body.deserialize::<(u32, String)>()
                        && of == id
                    {
                        return Answer::Chosen(name);
                    }
                }
                Some("NotificationClosed")
                    if body
                        .deserialize::<(u32, u32)>()
                        .is_ok_and(|(of, _)| of == id) =>
                {
                    return Answer::Closed;
                }
                _ => {}
            }
        }
    }

    /// Text that means nothing to a desktop that reads markup.
    pub fn plain(text: &str) -> String {
        text.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
    }
}

// region:    --- Tests

#[cfg(all(test, target_os = "linux"))]
mod tests {
    #[test]
    fn a_note_is_no_markup() {
        assert_eq!(
            super::linux::plain("a < b & <b>c"),
            "a &lt; b &amp; &lt;b&gt;c"
        );
    }
}

// endregion: --- Tests
