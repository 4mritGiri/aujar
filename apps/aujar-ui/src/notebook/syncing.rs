//! The same notes on several computers: how it is set up, and what Settings says about it. The
//! work is done in [`crate::support::notes_sync`].

use super::{Confirm, Notebook, when};
use crate::{
    qr_view::qr_view,
    support::{
        links,
        notes_sync::{self, Last, Status},
        phones,
        time::now_secs,
        vault_session,
    },
    text_area::{TextArea, TextAreaEvent},
};
use aujar_vault::{
    Secret,
    notes::sync::{self, Gone, VaultWaits},
    notes_path, vault_path,
};
use gpui::{
    AnyElement, Context, Entity, Focusable, FontWeight, PathPromptOptions, Window, div, prelude::*,
    px,
};
use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

/// The connect code goes away by itself: it opens the notes.
const CODE_SHOWN: Duration = Duration::from_secs(120);
/// As wide as the code may be.
const CODE_WIDTH: f32 = 290.;

/// What a password is asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
enum What {
    /// A new password for the chosen folder.
    New(PathBuf),
    /// The one it has: other computers use it already.
    Known(PathBuf),
    /// The master password of the vault the other computers have.
    Vault,
}

pub(super) struct Joining {
    what: What,
    typed: [Entity<TextArea>; 2],
    busy: bool,
}

impl Joining {
    pub(super) fn fields(&self) -> Vec<Entity<TextArea>> {
        self.typed[..if matches!(self.what, What::New(_)) {
            2
        } else {
            1
        }]
            .to_vec()
    }
}

/// The code another computer is connected with, while it is shown.
pub(super) struct Connect {
    code: Secret,
    matrix: aujar_adb::QrMatrix,
    until: Instant,
    phone: Option<Inviting>,
}

/// A phone may come in for as long as this is there.
struct Inviting {
    port: u16,
}

impl Drop for Inviting {
    fn drop(&mut self) {
        phones::uninvite();
    }
}

/// What to do with the code for a phone.
fn phone_steps(port: u16) -> Vec<gpui::SharedString> {
    let mut steps: Vec<gpui::SharedString> = vec![
        "1. Open Aujar Notes on the phone. It has to be on the same Wi-Fi as this computer.".into(),
        "2. Tap Scan the Code there. If the phone has notes already: Settings \u{203a} Connect your \
         computers. They are put together."
            .into(),
        "The code lets one phone in, within two minutes. It is of no use afterwards.".into(),
    ];

    if let Some(command) = phones::firewall(port) {
        steps.push(
            format!(
                "This computer has a firewall. If the phone cannot connect, run this in a terminal: \
                 {command}"
            )
            .into(),
        );
    }

    steps
}

/// The connect code in a picture: a photo of the other screen, or a snip.
fn code_in(path: &Path) -> Result<String, String> {
    qr_in(path, |text| text.starts_with(sync::CODE))?
        .ok_or_else(|| "There is no Aujar connect code in this picture".to_owned())
}

/// The text of the QR code in a picture that `fits`.
pub(super) fn qr_in(path: &Path, fits: fn(&str) -> bool) -> Result<Option<String>, String> {
    let picture =
        image::open(path).map_err(|error| format!("This picture could not be read: {error}"))?;
    let read = |picture: image::DynamicImage| {
        aujar_text_extractor::codes::find(&picture.to_rgba8())
            .into_iter()
            .map(|code| code.text)
            .find(|text| fits(text))
    };

    // Smaller, the grain of a photo does not matter.
    Ok(read(picture.thumbnail(1200, 1200)).or_else(|| read(picture)))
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
        let what = if sync::is_in_use(&folder) {
            What::Known(folder)
        } else {
            What::New(folder)
        };

        self.ask_password_for(what, window, cx);
    }

    fn ask_password_for(&mut self, what: What, window: &mut Window, cx: &mut Context<Self>) {
        let names = match what {
            What::New(_) => ["New sync password", "The same again"],
            What::Known(_) => [
                "The password from your other computers, or a connect code",
                "",
            ],
            What::Vault => ["Master password of the other vault", ""],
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
            what,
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

        if matches!(joining.what, What::New(_)) {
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

        let folder = match &joining.what {
            What::New(folder) | What::Known(folder) => folder.clone(),
            What::Vault => return self.start_joining_vaults(password, window, cx),
        };

        joining.busy = true;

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
                        notes_sync::start(Gone::Ask, vault_session::key());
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

    fn start_joining_vaults(
        &mut self,
        password: Secret,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(key) = vault_session::key() else {
            self.fail("Unlock the vault here first");
            cx.notify();
            return;
        };

        if let Some(joining) = &mut self.joining {
            joining.busy = true;
        }

        let work = cx.background_executor().spawn(async move {
            sync::join_vaults(&notes_path(), &vault_path(), &key, password.reveal())
        });

        cx.spawn_in(window, async move |this, cx| {
            let joined = work.await;
            let _ = this.update_in(cx, |this, window, cx| {
                match joined {
                    Ok(vault) => {
                        this.joining = None;
                        vault_session::unlocked(vault);
                        notes_sync::start(Gone::Ask, vault_session::key());
                        this.say("One vault now, with the master password you just typed");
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

    fn ask_for_other_vault(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.has_vault(window, cx) {
            self.ask_password_for(What::Vault, window, cx);
        }
    }

    /// Let the vault go along, or not.
    pub(super) fn switch_vault_sync(&mut self, on: bool) {
        if self.report(sync::set_vault(&notes_path(), on).map_err(|error| error.to_string())) {
            notes_sync::reset();
            notes_sync::start(Gone::Ask, vault_session::key());
        }
    }

    pub(super) fn show_connect_code(&mut self) {
        let made = sync::code(&notes_path())
            .map_err(|error| error.to_string())
            .and_then(|code| {
                let matrix = aujar_adb::QrMatrix::encode(code.reveal())?;

                Ok((code, matrix))
            });

        match made {
            Ok((code, matrix)) => {
                self.connect = Some(Connect {
                    code,
                    matrix,
                    until: Instant::now() + CODE_SHOWN,
                    phone: None,
                });
            }
            Err(error) => self.fail(error),
        }
    }

    /// Show the code that lets a phone in.
    pub(super) fn invite_phone(&mut self, window: &Window, cx: &mut Context<Self>) {
        // The one before ends here, not after the new one began.
        self.connect = None;
        self.save_note(cx);

        let made = cx.background_executor().spawn(async {
            let (code, port) = phones::invite()?;
            let inviting = Inviting { port };
            // Shorter in capitals, which it is.
            let matrix = aujar_adb::QrMatrix::encode(code.reveal())?;

            Ok::<_, String>((code, matrix, inviting))
        });

        cx.spawn_in(window, async move |this, cx| {
            let made = made.await;
            let _ = this.update(cx, |this, cx| {
                match made {
                    Ok((code, matrix, inviting)) => {
                        this.connect = Some(Connect {
                            code,
                            matrix,
                            until: Instant::now() + CODE_SHOWN,
                            phone: Some(inviting),
                        });
                    }
                    Err(error) => this.fail(error),
                }

                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn forget_phone(&mut self, id: &str) {
        if self.report(phones::remove(id)) {
            notes_sync::start(Gone::Ask, vault_session::key());
        }
    }

    pub(super) fn connect_dialog(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let connect = self.connect.as_ref()?;
        // Whole pixels: a blurred code is hard to read.
        let module = (CODE_WIDTH / (connect.matrix.width() + 8) as f32)
            .floor()
            .max(2.);
        let step = |text: gpui::SharedString| self.dim(text).line_height(px(18.));
        let (title, steps) = match &connect.phone {
            Some(phone) => ("Connect a phone", phone_steps(phone.port)),
            None => (
                "Connect another computer",
                vec![
                    "1. Wait until the sync folder has arrived there, and choose it in Settings \
                     \u{203a} Sync."
                        .into(),
                    "2. Take a photo of this code and open it there with Read QR Code. Or copy the \
                     code as text and paste it in place of the password."
                        .into(),
                    "Whoever has this code and the folder can read your notes. Delete the photo \
                     afterwards."
                        .into(),
                ],
            ),
        };

        Some(
            self.raised(14.)
                .w(px(360.))
                .max_w_full()
                .flex()
                .flex_col()
                .p_5()
                .gap_3()
                .child(
                    div()
                        .text_size(px(15.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(title),
                )
                .child(
                    div()
                        .flex()
                        .justify_center()
                        .child(qr_view(&connect.matrix, module)),
                )
                .children(steps.into_iter().map(step))
                .child(
                    div()
                        .flex()
                        .justify_end()
                        .gap_2()
                        .child(self.button("code-copy", "Copy as Text", false).on_click(
                            cx.listener(|this, _, _, cx| {
                                let copied = this
                                    .connect
                                    .as_ref()
                                    .map(|connect| vault_session::copy(&connect.code, cx));

                                if let Some(copied) = copied
                                    && this.report(copied)
                                {
                                    this.say("Copied. It leaves the clipboard again by itself");
                                }

                                cx.notify();
                            }),
                        ))
                        .child(
                            self.button("code-close", "Done", true)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.connect = None;
                                    cx.notify();
                                })),
                        ),
                )
                .into_any_element(),
        )
    }

    /// Read the connect code from a picture, and connect.
    fn choose_code_picture(&mut self, window: &Window, cx: &mut Context<Self>) {
        let prompt = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Read".into()),
        });

        cx.spawn_in(window, async move |this, cx| {
            let chosen = match prompt.await {
                Ok(Ok(Some(paths))) => paths.into_iter().next(),
                Ok(Ok(None)) => return,
                _ => None,
            };
            let read = match chosen {
                Some(path) => {
                    cx.background_executor()
                        .spawn(async move { code_in(&path) })
                        .await
                }
                None => Err("No file dialog on this desktop: paste the code as text".to_owned()),
            };
            let _ = this.update_in(cx, |this, window, cx| {
                match read {
                    Ok(code) => {
                        if let Some(joining) = &this.joining {
                            joining.typed[0].update(cx, |area, cx| area.set_text(code, cx));
                        }

                        this.start_joining(window, cx);
                    }
                    Err(error) => this.fail(error),
                }

                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn sync_computers_now(&mut self, gone: Gone, cx: &mut Context<Self>) {
        self.save_note(cx);
        notes_sync::start(gone, vault_session::key());
    }

    pub(super) fn leave_sync(&mut self) {
        // First, while the others can still be told.
        if links::view().is_some() {
            links::leave();
        }

        if self.report(sync::stop(&notes_path()).map_err(|error| error.to_string())) {
            notes_sync::reset();

            if self.report(phones::stopped()) {
                self.say("Not synced any more. Your notes stay");
            }
        }
    }

    pub(super) fn forget_computer(&mut self, id: &str) {
        if self.report(sync::forget(&notes_path(), id).map_err(|error| error.to_string())) {
            notes_sync::start(Gone::Ask, vault_session::key());
        }
    }

    /// Once a second. `true` when the page must be drawn again.
    pub(super) fn syncing_tick(&mut self) -> bool {
        if let Some(news) = links::take_news().into_iter().next_back() {
            self.fail(news);
        }

        let linking = self.linking_tick();

        if let Some(news) = notes_sync::take_news().into_iter().next_back() {
            self.fail(news);
        }

        let phone = self
            .connect
            .as_ref()
            .and_then(|connect| connect.phone.as_ref())
            .and_then(|_| phones::joined());

        if let Some(name) = &phone {
            self.connect = None;
            self.say(format!("{name} is connected"));
        }

        let old = self
            .connect
            .take_if(|connect| connect.until <= Instant::now())
            .is_some();
        let changes = notes_sync::changes();

        std::mem::replace(&mut self.sync_seen, changes) != changes
            || old
            || linking
            || phone.is_some()
    }

    /// Settings › Sync, between computers.
    pub(super) fn computers_prefs(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let status = notes_sync::status();

        if let Some(folder) = status.folder.clone() {
            return self.synced_prefs(folder, status, cx);
        }

        if let Some(joining) = &self.joining {
            return vec![self.joining_prefs(joining, cx)];
        }

        if let Some(linking) = &self.linking {
            return vec![self.linking_prefs(linking, cx)];
        }

        let choose = |this: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
            this.choose_sync_folder(window, cx);
            cx.notify();
        };
        let other = div()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(4.))
            .pt(px(8.))
            .child(self.dim("Not on the same Wi-Fi?"))
            .child(
                div()
                    .id("sync-folder")
                    .cursor_pointer()
                    .text_size(px(13.))
                    .hover(|style| style.underline())
                    .child("Use a folder that Syncthing, Dropbox or a USB stick carries")
                    .on_click(cx.listener(move |this, _, window, cx| choose(this, window, cx))),
            )
            .into_any_element();

        vec![
            self.pref_hero(
                "icons/cloud.svg",
                "Use these notes on all your computers",
                "They connect to each other over your Wi-Fi, encrypted. No account and no cloud. Add \
                 a computer on the first one, and join on the others.",
                self.link_buttons(cx),
                Some(other),
            ),
            self.pref_group("Phone", vec![self.connect_phone(cx)]),
        ]
    }

    fn joining_prefs(&self, joining: &Joining, cx: &mut Context<Self>) -> AnyElement {
        let help = match joining.what {
            What::Known(_) => {
                "Your other computers use this folder already. Type the password you chose there, or \
                 show a connect code on one of them, in Settings \u{203a} Sync, and read it here."
            }
            What::New(_) => {
                "Choose a password for this folder, and type it on your other computers too. A long \
                 one: whoever gets the folder can try to guess it. It cannot be looked up later."
            }
            What::Vault => {
                "Type the master password of the vault on your other computers. What is in the vault \
                 here is added to it. After that, there is one vault, and it opens with that \
                 password and its recovery key, here too."
            }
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
                    .when(matches!(joining.what, What::Known(_)), |this| {
                        this.child(
                            self.button("sync-read", "Read QR Code\u{2026}", false)
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.choose_code_picture(window, cx);
                                })),
                        )
                        .child(div().flex_1())
                    })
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
                            } else if joining.what == What::Vault {
                                "Join the Vaults"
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

        match &joining.what {
            What::New(folder) | What::Known(folder) => self.pref_group(
                "Between your computers",
                vec![
                    self.pref("Sync folder", folder.display().to_string(), div()),
                    form,
                ],
            ),
            What::Vault => self.pref_group("Join two vaults", vec![form]),
        }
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
                format!("Waiting for {waiting} notes or files to arrive")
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

        if let Some(linking) = &self.linking {
            groups.push(self.linking_prefs(linking, cx));
        }

        let own = folder == phones::own_folder();
        let link = (folder == links::folder()).then(links::view).flatten();

        if let Some(link) = &link {
            groups.extend(self.link_troubles(link, cx));

            // Nothing else can be done here then.
            if link.removed.is_some() {
                return groups;
            }
        }

        groups.push(
            self.pref_group(
                if link.is_some() {
                    ""
                } else if own {
                    "With your phone"
                } else {
                    "Between your computers"
                },
                [
                    Some(self.pref_button(
                        ("Synced", state),
                        "Sync Now",
                        |this, _, cx| this.sync_computers_now(Gone::Ask, cx),
                        cx,
                    )),
                    (!own && link.is_none()).then(|| {
                        self.pref(
                            "Sync folder",
                            folder.join(sync::NAME).display().to_string(),
                            div(),
                        )
                    }),
                    link.is_none().then(|| self.to_link(own, cx)),
                ]
                .into_iter()
                .flatten()
                .collect(),
            ),
        );

        if let Some(joining) = &self.joining {
            groups.push(self.joining_prefs(joining, cx));
        }

        if let Some(link) = &link {
            groups.push(self.pref_group("Your devices", self.device_rows(link, cx)));
        }

        // A phone does not take the vault.
        if !own {
            groups.push(self.pref_group(
                "Passwords",
                self.vault_rows(status.vault, status.vault_waits, cx),
            ));
        }

        let phones = phones::known();
        let another = (!own && link.is_none()).then(|| {
            self.pref_button(
                (
                    "Connect another computer",
                    "With a QR code, without typing the sync password",
                ),
                "Show Code\u{2026}",
                |this, window, cx| this.ask(Confirm::ShowCode, window, cx),
                cx,
            )
        });
        // Phones over Wi-Fi are listed on their own.
        let devices = status
            .devices
            .into_iter()
            .filter(|device| phones.iter().all(|phone| phone.device != device.id));
        let computers: Vec<AnyElement> = another
            .into_iter()
            .chain(devices.map(|device| {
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
            }))
            .collect();

        if link.is_none() {
            groups.push(self.pref_group("Computers", computers));
        }

        // With Link they are among the devices.
        let mut rows: Vec<AnyElement> = link
            .is_none()
            .then(|| self.connect_phone(cx))
            .into_iter()
            .collect();

        rows.extend(phones.into_iter().map(|phone| {
            let about = format!("Over Wi-Fi. Last here {}", when::text(phone.seen, now));
            let name = phone.name.clone();
            let button = self
                .button(format!("phone-{}", phone.id), "Disconnect\u{2026}", false)
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.ask(
                        Confirm::ForgetPhone(phone.id.clone(), name.clone()),
                        window,
                        cx,
                    );
                }));

            self.pref(phone.name, about, button)
        }));

        if !own
            && link.is_none()
            && let Ok(matrix) = aujar_adb::QrMatrix::encode(super::prefs::PHONE)
        {
            rows.push(self.pref(
                "In a browser, without the app",
                format!(
                    "Bring the sync folder to the phone, for example with Syncthing. Then open {} there, \
                     choose the folder and type the sync password. Chrome on Android can also \
                     change notes; an iPhone can only read them.",
                    super::prefs::PHONE
                ),
                qr_view(&matrix, 3.),
            ));
        }

        if !rows.is_empty() {
            let title = if link.is_some() {
                "Phones with an older app"
            } else {
                "Phone"
            };

            groups.push(self.pref_group(title, rows));
        }

        groups
    }

    fn connect_phone(&self, cx: &mut Context<Self>) -> AnyElement {
        self.pref_button(
            (
                "Connect a phone",
                "With Aujar\u{2019}s Android app, over the same Wi-Fi. No account and no cloud",
            ),
            "Connect\u{2026}",
            |this, window, cx| {
                // Whoever has a folder of their own goes on with it, until they choose Link.
                if sync::folder(&notes_path()).is_some_and(|at| at != phones::own_folder()) {
                    this.ask(Confirm::InvitePhone, window, cx);
                } else {
                    this.let_phone_in(cx);
                }
            },
            cx,
        )
    }

    fn vault_rows(
        &self,
        on: bool,
        waits: Option<VaultWaits>,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        if !on {
            return vec![self.pref_button(
                (
                    "Sync the vault too",
                    "Off. It stays encrypted with your master password",
                ),
                "Turn On\u{2026}",
                |this, window, cx| this.ask(Confirm::SyncVault, window, cx),
                cx,
            )];
        }

        let state = match &waits {
            None if vault_session::exists() => "On".to_owned(),
            None => "On. There is no vault yet".to_owned(),
            Some(VaultWaits::Unlock) => {
                "Changed on two computers. Unlock it to put both together".to_owned()
            }
            Some(VaultWaits::Other) => "Waits: your other computers have another vault".to_owned(),
            Some(VaultWaits::Failed(error)) => error.clone(),
        };
        let mut rows = vec![self.pref_button(
            ("Sync the vault too", state),
            "Turn Off",
            |this, _, _| this.switch_vault_sync(false),
            cx,
        )];

        match waits {
            Some(VaultWaits::Unlock) if !vault_session::is_unlocked() => {
                rows.push(self.pref_button(
                    ("The vault is locked", ""),
                    "Unlock",
                    |this, window, cx| this.start_unlocking(window, cx),
                    cx,
                ));
            }
            Some(VaultWaits::Other) if self.joining.is_none() => rows.push(self.pref_button(
                (
                    "Join the two vaults",
                    "Adds what is in this one to the other. Needs both master passwords",
                ),
                "Join\u{2026}",
                |this, window, cx| this.ask_for_other_vault(window, cx),
                cx,
            )),
            _ => {}
        }

        rows
    }
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_photo_of_the_code_is_read() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("photo.png");
        // As long as a real one.
        let code = format!("{}{}", sync::CODE, ["ABCD"; 16].join("-"));
        let matrix = aujar_adb::QrMatrix::encode(&code).unwrap();
        let photo = |module: u32| {
            image::RgbaImage::from_fn(2400, 1800, |x, y| {
                let at = |v: u32| (v.checked_sub(300)? / module).try_into().ok();
                let dark = at(x)
                    .zip(at(y))
                    .is_some_and(|(x, y): (usize, usize)| matrix.is_dark(x, y));

                image::Rgba(if dark {
                    [40, 40, 50, 255]
                } else {
                    [210, 205, 200, 255]
                })
            })
        };

        for module in [6, 20] {
            photo(module).save(&path).unwrap();
            assert_eq!(code_in(&path).unwrap(), code, "{module}");
        }

        image::RgbaImage::new(300, 300).save(&path).unwrap();
        assert!(code_in(&path).is_err());
        assert!(code_in(&dir.path().join("none.png")).is_err());
    }
}

// endregion: --- Tests
