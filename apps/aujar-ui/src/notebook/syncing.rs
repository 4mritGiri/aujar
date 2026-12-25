//! The same notes on several computers: how it is set up, and what Settings says about it. The
//! work is done in [`crate::support::notes_sync`].

use super::{Confirm, Notebook, when};
use crate::{
    support::{
        notes_sync::{self, Last, Status},
        time::now_secs,
    },
    text_area::{TextArea, TextAreaEvent},
};
use aujar_vault::{
    Secret,
    notes::sync::{self, Gone},
    notes_path,
};
use gpui::{
    AnyElement, Context, Entity, Focusable, FontWeight, PathPromptOptions, Window, div, prelude::*,
    px,
};
use std::path::PathBuf;

/// The folder is chosen, and the password is asked for.
pub(super) struct Joining {
    folder: PathBuf,
    /// Other computers use it already: it has a password.
    known: bool,
    typed: [Entity<TextArea>; 2],
    busy: bool,
}

impl Joining {
    pub(super) fn fields(&self) -> Vec<Entity<TextArea>> {
        self.typed[..if self.known { 1 } else { 2 }].to_vec()
    }
}

impl Notebook {
    pub(super) fn choose_sync_folder(&mut self, window: &Window, cx: &mut Context<Self>) {
        let prompt = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Sync Here".into()),
        });

        cx.spawn_in(window, async move |this, cx| {
            let chosen = match prompt.await {
                Ok(Ok(Some(paths))) => paths.into_iter().next(),
                Ok(Ok(None)) => return,
                _ => None,
            };
            let _ = this.update_in(cx, |this, window, cx| {
                match chosen {
                    Some(folder) => this.ask_sync_password(folder, window, cx),
                    None => this.fail(
                        "No file dialog on this desktop. In a terminal: aujar notes sync start",
                    ),
                }

                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn ask_sync_password(
        &mut self,
        folder: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let known = sync::is_in_use(&folder);
        let names = if known {
            ["The password from your other computers", ""]
        } else {
            ["New sync password", "The same again"]
        };
        let typed = names.map(|name| {
            let style = self.look.text_style(13., FontWeight::NORMAL, cx);
            let area = cx.new(|cx| {
                TextArea::new("", style, cx)
                    .editable(true)
                    .password()
                    .placeholder(name)
            });

            cx.subscribe_in(&area, window, Self::on_field).detach();
            area
        });

        window.focus(&typed[0].focus_handle(cx), cx);
        self.joining = Some(Joining {
            folder,
            known,
            typed,
            busy: false,
        });
    }

    /// Whether `area` is one of the password fields; does what the key asks for.
    pub(super) fn joining_event(
        &mut self,
        area: &Entity<TextArea>,
        event: &TextAreaEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let ours = self
            .joining
            .as_ref()
            .is_some_and(|joining| joining.typed.contains(area));

        if ours {
            match event {
                TextAreaEvent::Submit => self.start_joining(window, cx),
                TextAreaEvent::Escape => self.escape(window, cx),
                _ => cx.notify(),
            }
        }

        ours
    }

    fn start_joining(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(joining) = self.joining.as_mut().filter(|joining| !joining.busy) else {
            return;
        };
        let [password, again] =
            [0, 1].map(|index| Secret::new(joining.typed[index].read(cx).text()));

        if !joining.known {
            if again.is_empty() && !password.is_empty() {
                window.focus(&joining.typed[1].focus_handle(cx), cx);
                return;
            }

            if password != again {
                self.fail("The two passwords are not the same");
                cx.notify();
                return;
            }
        }

        joining.busy = true;

        let folder = joining.folder.clone();
        // Making the key from the password is slow on purpose.
        let work = cx.background_executor().spawn(async move {
            let name = aujar_mouse_borders::config::hostname_as_machine_name().to_string();

            sync::start(&notes_path(), &folder, password.reveal(), &name)
        });

        cx.spawn_in(window, async move |this, cx| {
            let started = work.await;
            let _ = this.update_in(cx, |this, window, cx| {
                match started {
                    Ok(()) => {
                        this.joining = None;
                        this.save_note(cx);
                        notes_sync::reset();
                        notes_sync::start(Gone::Ask);
                        this.say("Sync is on");
                        window.focus(&this.focus_handle, cx);
                    }
                    Err(error) => {
                        if let Some(joining) = &mut this.joining {
                            joining.busy = false;
                        }

                        this.fail(error.to_string());
                    }
                }

                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub(super) fn sync_computers_now(&mut self, gone: Gone, cx: &mut Context<Self>) {
        self.save_note(cx);
        notes_sync::start(gone);
    }

    pub(super) fn leave_sync(&mut self) {
        if self.report(sync::stop(&notes_path()).map_err(|error| error.to_string())) {
            notes_sync::reset();
            self.say("Not synced any more. Your notes stay");
        }
    }

    pub(super) fn forget_computer(&mut self, id: &str) {
        if self.report(sync::forget(&notes_path(), id).map_err(|error| error.to_string())) {
            notes_sync::start(Gone::Ask);
        }
    }

    /// Once a second. `true` when the page must be drawn again.
    pub(super) fn syncing_tick(&mut self) -> bool {
        if let Some(news) = notes_sync::take_news().into_iter().next_back() {
            self.fail(news);
        }

        let changes = notes_sync::changes();

        std::mem::replace(&mut self.sync_seen, changes) != changes
    }

    /// Settings › Sync, the first part.
    pub(super) fn computers_prefs(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let about = self
            .dim(
                "The same notes on all your computers, with their pictures. Choose a folder that \
                 Syncthing, Dropbox, Google Drive, Nextcloud or a USB stick carries between them, \
                 then choose it on each computer. What is in it is encrypted with a password of \
                 its own. The vault is not synced.",
            )
            .text_size(px(13.))
            .line_height(px(19.))
            .into_any_element();
        let mut groups = Vec::new();

        let status = notes_sync::status();

        if let Some(folder) = status.folder.clone() {
            groups.extend(self.synced_prefs(folder, status, cx));
        } else if let Some(joining) = &self.joining {
            groups.push(self.joining_prefs(joining, cx));
        } else {
            groups.push(self.pref_group(
                "Between your computers",
                vec![self.pref_button(
                    ("Sync folder", "Not set"),
                    "Choose\u{2026}",
                    |this, window, cx| this.choose_sync_folder(window, cx),
                    cx,
                )],
            ));
        }

        groups.push(about);
        groups
    }

    fn joining_prefs(&self, joining: &Joining, cx: &mut Context<Self>) -> AnyElement {
        let help = if joining.known {
            "Your other computers use this folder already. Type the password you chose there."
        } else {
            "Choose a password for this folder, and type it on your other computers too. A long \
             one: whoever gets the folder can try to guess it. It cannot be looked up later."
        };
        let fields = joining
            .fields()
            .into_iter()
            .map(|field| self.boxed(field).flex_none().w_full());
        let form = div()
            .flex()
            .flex_col()
            .gap_2()
            .px(px(14.))
            .py(px(12.))
            .child(self.dim(help).line_height(px(17.)))
            .children(fields)
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap_2()
                    .child(
                        self.button("sync-cancel", "Cancel", false)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.joining = None;
                                window.focus(&this.focus_handle, cx);
                                cx.notify();
                            })),
                    )
                    .child(
                        self.button(
                            "sync-start",
                            if joining.busy {
                                "One moment\u{2026}"
                            } else {
                                "Start Syncing"
                            },
                            true,
                        )
                        .on_click(
                            cx.listener(|this, _, window, cx| this.start_joining(window, cx)),
                        ),
                    ),
            )
            .into_any_element();

        self.pref_group(
            "Between your computers",
            vec![
                self.pref("Sync folder", joining.folder.display().to_string(), div()),
                form,
            ],
        )
    }

    fn synced_prefs(
        &self,
        folder: PathBuf,
        status: Status,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let now = now_secs();
        let state = match &status.last {
            _ if status.busy => "Syncing\u{2026}".to_owned(),
            Some(Last::Done { at, waiting: 0 }) => format!("Up to date, {}", when::text(*at, now)),
            Some(Last::Done { waiting, .. }) => {
                format!("Waiting for {waiting} notes or files to arrive in the folder")
            }
            Some(Last::ManyGone(_)) => "Stopped until you choose above".to_owned(),
            Some(Last::Failed(error)) => error.clone(),
            None => "Starts in a moment".to_owned(),
        };
        let mut groups = Vec::new();

        if let Some(Last::ManyGone(count)) = status.last {
            groups.push(self.pref_group(
                "Many notes are gone from this computer",
                vec![
                    self.pref_button(
                        (
                            "They were lost",
                            format!("Take the {count} notes from the sync folder again"),
                        ),
                        "Bring Back",
                        |this, _, cx| this.sync_computers_now(Gone::BringBack, cx),
                        cx,
                    ),
                    self.pref_button(
                        ("I deleted them", "Delete them on the other computers too"),
                        "Delete\u{2026}",
                        |this, window, cx| this.ask(Confirm::DeleteEverywhere, window, cx),
                        cx,
                    ),
                ],
            ));
        }

        groups.push(self.pref_group(
            "Between your computers",
            vec![
                self.pref_button(
                    ("Synced", state),
                    "Sync Now",
                    |this, _, cx| this.sync_computers_now(Gone::Ask, cx),
                    cx,
                ),
                self.pref(
                    "Sync folder",
                    folder.join(sync::NAME).display().to_string(),
                    div(),
                ),
                self.pref_button(
                    (
                        "Stop on this computer",
                        "The notes stay here and on the others",
                    ),
                    "Stop\u{2026}",
                    |this, window, cx| this.ask(Confirm::LeaveSync, window, cx),
                    cx,
                ),
            ],
        ));

        let computers: Vec<AnyElement> = status
            .devices
            .into_iter()
            .map(|device| {
                let about = format!("Last change {}", when::text(device.at, now));

                if device.here {
                    return self.pref(device.name, format!("This computer. {about}"), div());
                }

                let button = self
                    .button(format!("forget-{}", device.id), "Remove\u{2026}", false)
                    .on_click(cx.listener({
                        let name = device.name.clone();

                        move |this, _, window, cx| {
                            this.ask(
                                Confirm::ForgetComputer(device.id.clone(), name.clone()),
                                window,
                                cx,
                            );
                        }
                    }));

                self.pref(device.name, about, button)
            })
            .collect();

        if !computers.is_empty() {
            groups.push(self.pref_group("Computers", computers));
        }

        groups
    }
}
