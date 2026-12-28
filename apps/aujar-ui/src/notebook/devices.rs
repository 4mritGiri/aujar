//! Settings › Sync with Aujar Link: letting a computer in, joining one, and the list of devices.
//! The work is done in [`crate::support::links`].

use super::{Confirm, Notebook, when};
use crate::{
    qr_view::qr_view,
    support::{
        links::{self, View},
        notes_sync, phones,
        time::now_secs,
        vault_session,
    },
};
use aujar_link::{
    PORT,
    members::Kind,
    net::{Door, Handle, PairState},
};
use aujar_vault::Secret;
use gpui::{AnyElement, Context, Div, FontWeight, Stateful, div, prelude::*, px};
use std::time::Duration;

/// How often it is asked who lets a computer in.
const ASK: Duration = Duration::from_secs(2);
/// As wide as the code for a phone may be.
const CODE_WIDTH: f32 = 230.;

pub(super) enum Linking {
    /// A moment, until the other computer can come.
    Starting,
    /// This computer lets one in.
    Host(Handle),
    /// Looking for one that lets this in; `None` until it was asked once.
    Look(Option<Vec<Door>>),
    /// This computer comes in there.
    Guest(Handle),
    /// A phone comes in that scans this code.
    Phone(Handle, Code),
}

pub(super) struct Code {
    text: Secret,
    matrix: aujar_adb::QrMatrix,
}

impl Linking {
    fn handle(&self) -> Option<&Handle> {
        match self {
            Self::Host(handle) | Self::Guest(handle) | Self::Phone(handle, _) => Some(handle),
            Self::Starting | Self::Look(_) => None,
        }
    }
}

impl Drop for Linking {
    fn drop(&mut self) {
        match self {
            // Of no effect once it was answered.
            Self::Host(handle) | Self::Phone(handle, _) => {
                handle.answer(false);
                links::close_door();
            }
            Self::Guest(handle) => handle.answer(false),
            Self::Starting | Self::Look(_) => {}
        }
    }
}

impl Notebook {
    /// Turn Link on if it is not, and wait for another computer.
    pub(super) fn let_device_in(&mut self, cx: &mut Context<Self>) {
        self.save_note(cx);
        self.linking = Some(Linking::Starting);

        let opened = cx.background_executor().spawn(async { links::open_door() });

        cx.spawn(async move |this, cx| {
            let opened = opened.await;
            let _ = this.update(cx, |this, cx| {
                match opened {
                    // Unless it was closed in the meantime.
                    Ok(handle) if matches!(this.linking, Some(Linking::Starting)) => {
                        this.linking = Some(Linking::Host(handle));
                    }
                    Ok(_) => links::close_door(),
                    Err(error) => {
                        this.linking = None;
                        this.fail(error);
                    }
                }

                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// Show the code that lets a phone in. Turns Link on if it is not.
    pub(super) fn let_phone_in(&mut self, cx: &mut Context<Self>) {
        self.save_note(cx);
        self.linking = Some(Linking::Starting);

        let made = cx.background_executor().spawn(async {
            let (handle, invite) = links::invite_phone()?;
            let text = Secret::new(invite.code().to_string());
            let matrix = aujar_adb::QrMatrix::encode(text.reveal())?;

            Ok::<_, String>(Linking::Phone(handle, Code { text, matrix }))
        });

        cx.spawn(async move |this, cx| {
            let made = made.await;
            let _ = this.update(cx, |this, cx| {
                match made {
                    // Unless it was closed in the meantime; then the code ends here.
                    Ok(linking) if matches!(this.linking, Some(Linking::Starting)) => {
                        this.linking = Some(linking);
                    }
                    Ok(_) => {}
                    Err(error) => {
                        this.linking = None;
                        this.fail(error);
                    }
                }

                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// Look for a computer that lets this one in, for as long as the list is shown.
    fn look_for_devices(&mut self, cx: &mut Context<Self>) {
        self.save_note(cx);
        self.linking = Some(Linking::Look(None));
        cx.spawn(async move |this, cx| {
            loop {
                let found = cx
                    .background_executor()
                    .spawn(async { links::doors() })
                    .await;
                let goes_on = this.update(cx, |this, cx| {
                    let Some(Linking::Look(doors)) = &mut this.linking else {
                        return false;
                    };

                    match found {
                        Ok(found) => {
                            *doors = Some(found);
                            cx.notify();
                            true
                        }
                        Err(error) => {
                            this.linking = None;
                            this.fail(error);
                            cx.notify();
                            false
                        }
                    }
                });

                if !goes_on.unwrap_or(false) {
                    return;
                }

                cx.background_executor().timer(ASK).await;
            }
        })
        .detach();
        cx.notify();
    }

    /// Once a second. `true` when the page must be drawn again.
    pub(super) fn linking_tick(&mut self) -> bool {
        let Some(state) = self
            .linking
            .as_ref()
            .and_then(Linking::handle)
            .map(Handle::state)
        else {
            return false;
        };

        match state {
            PairState::Done { name } => {
                self.linking = None;
                self.say(format!("Connected with {name}"));
            }
            PairState::Failed(why) => {
                self.linking = None;
                self.fail(why);
            }
            _ => {}
        }

        true
    }

    pub(super) fn remove_device(&mut self, id: &str) {
        self.report(links::remove(id));
    }

    pub(super) fn delete_notes_here(&mut self) {
        self.put_away();
        self.leave_sync();

        // Only when nothing carries this to the other devices any more.
        if links::view().is_some() || notes_sync::status().folder.is_some() {
            return;
        }

        let cleared = self.notes.clear().map_err(|error| error.to_string());

        if self.report(cleared) {
            self.say("The notes on this computer are deleted");
        }
    }

    pub(super) fn link_buttons(&self, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .flex_wrap()
            .justify_center()
            .gap_2()
            .child(
                self.button("link-add", "Add a Computer\u{2026}", true)
                    .h(px(34.))
                    .px_4()
                    .on_click(cx.listener(|this, _, _, cx| this.let_device_in(cx))),
            )
            .child(
                self.button("link-join", "Join Another Computer\u{2026}", false)
                    .h(px(34.))
                    .px_4()
                    .on_click(cx.listener(|this, _, _, cx| this.look_for_devices(cx))),
            )
            .into_any_element()
    }

    /// Offered while the notes are synced through a folder.
    pub(super) fn to_link(&self, phone_only: bool, cx: &mut Context<Self>) -> AnyElement {
        let about = if phone_only {
            "Sync with them too, over the same Wi-Fi. After you join another one, connect your \
             phone again"
        } else {
            "Over the same Wi-Fi, without the folder"
        };
        let buttons = div()
            .flex()
            .gap_2()
            .child(
                self.button("link-add", "Add\u{2026}", false)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        if phone_only {
                            this.let_device_in(cx);
                        } else {
                            this.ask(Confirm::MoveToLink, window, cx);
                        }
                    })),
            )
            .child(
                self.button("link-join", "Join\u{2026}", false)
                    .on_click(cx.listener(|this, _, _, cx| this.look_for_devices(cx))),
            );

        self.pref("Connect computers directly", about, buttons)
    }

    /// What is done to connect two computers, one step after the other.
    pub(super) fn linking_prefs(&self, linking: &Linking, cx: &mut Context<Self>) -> AnyElement {
        let state = linking.handle().map_or(PairState::Waiting, Handle::state);
        let stop = |label: &'static str, cx: &mut Context<Self>| {
            self.button("link-stop", label, false)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.linking = None;
                    cx.notify();
                }))
        };

        if let Linking::Phone(_, code) = linking {
            return self.phone_prefs(code, &state, stop("Cancel", cx), cx);
        }

        if let PairState::Compare { digits, name } | PairState::Agreed { name, digits } = &state {
            let agreed = matches!(state, PairState::Agreed { .. });
            let text = if agreed {
                format!("Now say the same on \u{201c}{name}\u{201d}.")
            } else {
                format!(
                    "Does \u{201c}{name}\u{201d} show the same number? If it does not, somebody may be between \
                     the two: stop then."
                )
            };
            let buttons = div()
                .flex()
                .justify_center()
                .gap_2()
                .child(stop(if agreed { "Cancel" } else { "No, Stop" }, cx))
                .when(!agreed, |this| {
                    this.child(self.button("link-same", "Yes, the Same", true).on_click(
                        cx.listener(|this, _, _, cx| {
                            this.agree_to_device();

                            cx.notify();
                        }),
                    ))
                });
            let card = div()
                .flex()
                .flex_col()
                .items_center()
                .gap_3()
                .px(px(14.))
                .py(px(20.))
                .child(
                    div()
                        .text_size(px(34.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(digits.clone()),
                )
                .child(
                    self.dim(text)
                        .max_w(px(400.))
                        .text_center()
                        .line_height(px(18.)),
                )
                .child(buttons)
                .into_any_element();

            return self.pref_group("Compare the numbers", vec![card]);
        }

        let mut rows = Vec::new();
        let title = match linking {
            // A phone has its own page, above.
            Linking::Starting | Linking::Phone(..) => {
                rows.push(self.pref("One moment\u{2026}", "", stop("Cancel", cx)));
                "Add a computer"
            }
            Linking::Host(_) => {
                rows.push(self.pref(
                    "Waiting for the other computer",
                    "Open Aujar\u{2019}s notes there, and in Settings \u{203a} Sync choose Join. It has to be \
                     on the same Wi-Fi or network. This waits for two minutes.",
                    stop("Cancel", cx),
                ));
                "Add a computer"
            }
            Linking::Guest(_) => {
                rows.push(self.pref("Connecting\u{2026}", "", stop("Cancel", cx)));
                "Join another computer"
            }
            Linking::Look(doors) => {
                let found = doors.as_deref().unwrap_or_default();

                rows.push(self.pref(
                    if found.is_empty() {
                        "Looking for your other computer\u{2026}"
                    } else {
                        "Which one is it?"
                    },
                    "On the computer that has your notes: Settings \u{203a} Sync, Add a computer. It then shows \
                     up here. The notes of both are put together.",
                    stop("Cancel", cx),
                ));
                rows.extend(found.iter().enumerate().map(|(at, door)| {
                    let button =
                        self.button(format!("door-{at}"), "Join", true)
                            .on_click(cx.listener({
                                let door = door.clone();

                                move |this, _, _, cx| {
                                    this.linking = Some(Linking::Guest(links::enter(&door)));
                                    cx.notify();
                                }
                            }));

                    self.pref(door.name.clone(), door.at.ip().to_string(), button)
                }));
                "Join another computer"
            }
        };

        let port = links::view().map_or(PORT, |view| view.port);

        if !matches!(linking, Linking::Starting)
            && let Some(command) = phones::firewall(port)
        {
            rows.push(self.pref(
                "This computer has a firewall",
                format!("If the two do not find each other, run this in a terminal: {command}"),
                div(),
            ));
        }

        self.pref_group(title, rows)
    }

    fn agree_to_device(&self) {
        if let Some(handle) = self.linking.as_ref().and_then(Linking::handle) {
            handle.answer(true);
        }
    }

    /// The code for a phone, and then the question whether it may come in.
    fn phone_prefs(
        &self,
        code: &Code,
        state: &PairState,
        cancel: Stateful<Div>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let card = div()
            .flex()
            .flex_col()
            .items_center()
            .gap_3()
            .px(px(14.))
            .py(px(20.));
        let line = |text: String| {
            self.dim(text)
                .max_w(px(420.))
                .text_center()
                .line_height(px(18.))
        };
        let buttons = div().flex().justify_center().gap_2();

        let (title, card) = match state {
            PairState::Allow { name } => (
                "Is this your phone?",
                card.child(
                    div()
                        .text_size(px(20.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(name.clone()),
                )
                .child(line(
                    "It has read the code. If you add it, it gets all your notes. If it is not yours, \
                     cancel: somebody else has seen the code."
                        .to_owned(),
                ))
                .child(
                    buttons.child(cancel).child(
                        self.button("link-allow", "Add This Phone", true)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.agree_to_device();
                                cx.notify();
                            })),
                    ),
                ),
            ),
            PairState::Agreed { name, .. } => (
                "Add a phone",
                card.child(line(format!("Connecting \u{201c}{name}\u{201d}\u{2026}")))
                    .child(buttons.child(cancel)),
            ),
            _ => {
                // Whole pixels: a blurred code is hard to read.
                let module = (CODE_WIDTH / (code.matrix.width() + 8) as f32)
                    .floor()
                    .max(2.);
                let port = links::view().map_or(PORT, |view| view.port);

                (
                    "Add a phone",
                    card.child(qr_view(&code.matrix, module))
                        .child(line(
                            "Open Aujar Notes on the phone, on the same Wi-Fi, and tap Scan the Code. If \
                             it has notes already: Settings there, Connect your computers. They are put \
                             together. The code lets one phone in, within two minutes."
                                .to_owned(),
                        ))
                        .children(phones::firewall(port).map(|command| {
                            line(format!(
                                "This computer has a firewall. If the phone cannot connect, run this in \
                                 a terminal: {command}"
                            ))
                        }))
                        .child(
                            buttons
                                .child(cancel)
                                .child(self.button("link-code-copy", "Copy as Text", false).on_click(
                                    cx.listener(|this, _, _, cx| {
                                        let Some(Linking::Phone(_, code)) = &this.linking else {
                                            return;
                                        };
                                        let copied = vault_session::copy(&code.text, cx);

                                        if this.report(copied) {
                                            this.say(
                                                "Copied. It leaves the clipboard again by itself",
                                            );
                                        }

                                        cx.notify();
                                    }),
                                ))
                                // As long as such apps are about.
                                .child(
                                    self.button("link-old-app", "The App Is Older\u{2026}", false)
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.linking = None;
                                            this.invite_phone(window, cx);
                                            cx.notify();
                                        })),
                                ),
                        ),
                )
            }
        };

        self.pref_group(title, vec![card.into_any_element()])
    }

    /// What the user has to know or decide.
    pub(super) fn link_troubles(&self, link: &View, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut groups = Vec::new();

        if let Some(by) = &link.removed {
            let about = if by.is_empty() {
                "It gets nothing new, and gives nothing out".to_owned()
            } else {
                format!(
                    "\u{201c}{by}\u{201d} removed it. It gets nothing new, and gives nothing out"
                )
            };

            groups.push(self.pref_group(
                "This computer was removed from your devices",
                vec![
                    self.pref_button(
                        ("Keep the notes here", about),
                        "Turn Sync Off",
                        |this, _, _| this.leave_sync(),
                        cx,
                    ),
                    self.pref_button(
                        (
                            "Delete the notes here",
                            "For a computer that you give away or do not use any more",
                        ),
                        "Delete\u{2026}",
                        |this, window, cx| this.ask(Confirm::DeleteHere, window, cx),
                        cx,
                    ),
                ],
            ));
        }

        if let Some([ours, theirs]) = &link.conflict {
            groups.push(self.pref_group(
                "Two of your computers removed each other. Which devices are yours?",
                vec![
                    self.pref_button(
                        ("As on this computer", ours.clone()),
                        "Keep These",
                        |this, _, _| {
                            this.report(links::settle(false));
                        },
                        cx,
                    ),
                    self.pref_button(
                        ("As on the other one", theirs.clone()),
                        "Take Those",
                        |this, _, _| {
                            this.report(links::settle(true));
                        },
                        cx,
                    ),
                ],
            ));
        }

        groups
    }

    pub(super) fn device_rows(&self, link: &View, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let now = now_secs();
        let mut rows = Vec::new();

        if link.may_change && self.linking.is_none() {
            rows.push(self.pref_button(
                ("Add a computer", "It has to be on the same Wi-Fi"),
                "Add\u{2026}",
                |this, _, cx| this.let_device_in(cx),
                cx,
            ));
            rows.push(self.pref_button(
                (
                    "Add a phone",
                    "With Aujar\u{2019}s Android app. It stays in sync while the app is closed too",
                ),
                "Add\u{2026}",
                |this, _, cx| this.let_phone_in(cx),
                cx,
            ));
        }

        for device in &link.devices {
            if device.here {
                rows.push(self.pref(device.name.clone(), "This computer", div()));
                continue;
            }

            let kind = match device.kind {
                Kind::Computer => "Computer",
                Kind::Phone => "Phone",
            };
            let mut about = match (&device.trouble, device.seen) {
                (Some(trouble), _) => trouble.clone(),
                (None, 0) => format!("{kind}. Not here yet"),
                (None, seen) => format!("{kind}. The same as here {}", when::text(seen, now)),
            };

            if link.not_told.contains(&device.name) && device.seen > 0 {
                about.push_str(". It has not heard yet who belongs to your devices now");
            }

            let button = self
                .button(format!("device-{}", device.id), "Remove\u{2026}", false)
                .on_click(cx.listener({
                    let (id, name) = (device.id.clone(), device.name.clone());

                    move |this, _, window, cx| {
                        this.ask(Confirm::RemoveDevice(id.clone(), name.clone()), window, cx);
                    }
                }));

            rows.push(self.pref(
                device.name.clone(),
                about,
                div().when(link.may_change, |this| this.child(button)),
            ));
        }

        rows
    }
}
