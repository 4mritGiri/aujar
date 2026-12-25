//! The vault: setting it up, unlocking it, and the password or private note that is open.

use super::{Confirm, Notebook, look::Look, notes::parse_labels, when};
use crate::{
    secret_parts::{self, Ink},
    support::{time::now_secs, vault_session},
    text_area::TextArea,
    theme::{MONO, rounded_px},
};
use aujar_vault::{
    Item, Kind, Secret, Vault, disk,
    generate::{self, Strength},
    import,
    totp::Totp,
};
use gpui::{
    AnyElement, App, ClipboardItem, Context, Entity, FocusHandle, Focusable, FontWeight,
    PathPromptOptions, Window, div, prelude::*, px, rgb, rgba,
};

/// What the password fields are for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Auth {
    /// No vault yet: choose a master password.
    Create,
    Unlock,
    /// Unlock with the recovery key instead.
    Recover,
    /// A new master password, right after the recovery key.
    Reset,
    /// The current master password and a new one.
    Change,
}

pub(super) struct VaultUi {
    auth: Option<Auth>,
    /// Asked for: without it, a locked vault only shows as such in the sidebar.
    asking: bool,
    /// The master password, its repetition, and the current one ([`Auth::Change`]).
    typed: [Entity<TextArea>; 3],
    /// Deriving a key on another thread.
    busy: bool,
    /// Just made: shown once.
    recovery_key: Option<Secret>,
    selected: Option<String>,
    /// The selected entry's password (and private text) is shown.
    revealed: bool,
    pub(super) form: Option<ItemForm>,
    was_unlocked: bool,
}

/// The entry being added or changed.
pub(super) struct ItemForm {
    old: Item,
    title: Entity<TextArea>,
    username: Entity<TextArea>,
    password: Entity<TextArea>,
    url: Entity<TextArea>,
    totp: Entity<TextArea>,
    notes: Entity<TextArea>,
    labels: Entity<TextArea>,
    revealed: bool,
}

impl ItemForm {
    fn fields(&self) -> Vec<Entity<TextArea>> {
        match self.old.kind {
            Kind::Note => vec![self.title.clone(), self.notes.clone(), self.labels.clone()],
            Kind::Login => vec![
                self.title.clone(),
                self.username.clone(),
                self.password.clone(),
                self.url.clone(),
                self.totp.clone(),
                self.notes.clone(),
                self.labels.clone(),
            ],
        }
    }

    /// Every field, those this kind of entry does not show included.
    fn all_fields(&self) -> Vec<Entity<TextArea>> {
        [
            &self.title,
            &self.username,
            &self.password,
            &self.url,
            &self.totp,
            &self.notes,
            &self.labels,
        ]
        .map(Clone::clone)
        .to_vec()
    }

    fn item(&self, cx: &App) -> Item {
        let text = |area: &Entity<TextArea>| area.read(cx).text().trim().to_owned();

        Item {
            title: text(&self.title),
            username: text(&self.username),
            // Spaces can be part of a password.
            password: Secret::new(self.password.read(cx).text()),
            url: text(&self.url),
            totp: Secret::new(self.totp.read(cx).text().trim()),
            notes: Secret::new(self.notes.read(cx).text()),
            labels: parse_labels(self.labels.read(cx).text()),
            ..self.old.clone()
        }
    }
}

impl VaultUi {
    pub(super) fn new(look: Look, window: &mut Window, cx: &mut Context<Notebook>) -> Self {
        let typed = [0; 3].map(|_| {
            let style = look.text_style(14., FontWeight::NORMAL, cx);
            let area = cx.new(|cx| TextArea::new("", style, cx).editable(true).password());

            cx.subscribe_in(&area, window, Notebook::on_field).detach();
            area
        });

        Self {
            auth: None,
            asking: false,
            typed,
            busy: false,
            recovery_key: None,
            selected: None,
            revealed: false,
            form: None,
            was_unlocked: vault_session::is_unlocked(),
        }
    }

    pub(super) fn select(&mut self, id: Option<String>) {
        if self.selected != id {
            self.revealed = false;
        }

        self.selected = id;
    }

    pub(super) fn selected(&self) -> Option<&str> {
        self.selected.as_deref()
    }

    /// Whether anything of the vault takes the place of what else would be open.
    pub(super) fn is_shown(&self) -> bool {
        self.selected.is_some() || self.form.is_some() || self.is_asking()
    }

    pub(super) fn shows_recovery_key(&self) -> bool {
        self.recovery_key.is_some()
    }

    pub(super) fn ask_to_unlock(&mut self) {
        self.asking = true;
    }

    pub(super) fn is_asking(&self) -> bool {
        self.asking || self.auth.is_some()
    }

    /// Close the password fields.
    pub(super) fn stop_asking(&mut self) {
        // A key being derived finishes first.
        if !self.busy {
            self.asking = false;
            self.auth = None;
        }
    }

    pub(super) fn all_fields(&self) -> Vec<Entity<TextArea>> {
        let mut fields = self.typed.to_vec();

        fields.extend(self.form.iter().flat_map(ItemForm::all_fields));
        fields
    }

    pub(super) fn first_field(&self, cx: &App) -> FocusHandle {
        self.typed[0].focus_handle(cx)
    }

    pub(super) fn fields(&self) -> Option<Vec<Entity<TextArea>>> {
        let [new, again, current] = self.typed.clone();

        match (&self.form, self.auth) {
            (_, Some(Auth::Create | Auth::Reset)) => Some(vec![new, again]),
            (_, Some(Auth::Unlock | Auth::Recover)) => Some(vec![new]),
            (_, Some(Auth::Change)) => Some(vec![current, new, again]),
            (Some(form), None) => Some(form.fields()),
            (None, None) => None,
        }
    }
}

impl Notebook {
    /// Once a second. `true` when the page must be drawn again.
    pub(super) fn vault_tick(&mut self) -> bool {
        let unlocked = vault_session::is_unlocked();
        let changed = unlocked != self.vault.was_unlocked;

        // Locked (it was unused, or from the launcher): nothing of it stays on screen. While
        // `busy` it is only away on another thread.
        if changed && !unlocked && !self.vault.busy {
            self.vault.form = None;
            self.vault.select(None);

            if matches!(
                self.confirm,
                Some(
                    Confirm::DeleteItem(_)
                        | Confirm::TrashItem(_)
                        | Confirm::DiscardItem
                        | Confirm::ExportCsv
                        | Confirm::NoteToVault(_)
                )
            ) {
                self.confirm = None;
            }
        }

        if changed && unlocked {
            self.sweep_vault();
        }

        self.vault.was_unlocked = unlocked;

        // Unlocked, the sidebar counts down to when it locks itself.
        changed || unlocked
    }

    /// Delete for good what has been in the vault's trash for long enough.
    fn sweep_vault(&mut self) {
        let swept = vault_session::change(|vault| vault.empty_trash(Some(now_secs())));

        self.report(swept);
    }

    /// Hide the secrets being edited while another window is used.
    pub(super) fn veil(&mut self, active: bool, cx: &mut Context<Self>) {
        if let Some(form) = &self.vault.form {
            let hidden = !active || !form.revealed;

            for (area, masked) in [
                (&form.password, hidden),
                (&form.totp, hidden),
                (&form.notes, !active),
            ] {
                area.update(cx, |area, cx| area.set_masked(masked, cx));
            }
        }
    }

    /// Ask for the master password beside the list (or for a new one, without a vault).
    pub(super) fn start_unlocking(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.may_leave(window, cx) {
            self.put_away();
            self.vault.ask_to_unlock();
            window.focus(&self.vault.first_field(cx), cx);
        }

        cx.notify();
    }

    /// Whether the vault is unlocked; asks for the password when it is not.
    pub(super) fn has_vault(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let open = vault_session::is_unlocked();

        if !open {
            self.start_unlocking(window, cx);
        }

        open
    }

    pub(super) fn change_master(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.has_vault(window, cx) && self.may_leave(window, cx) {
            self.put_away();
            self.set_auth(Some(Auth::Change), window, cx);
        }
    }

    pub(super) fn open_item(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.vault.selected() == Some(id) && self.vault.form.is_none() {
            return;
        }

        if self.may_leave(window, cx) {
            self.put_away();
            self.vault.select(Some(id.to_owned()));

            if !vault_session::is_unlocked() {
                self.vault.ask_to_unlock();
            }
        }

        cx.notify();
    }

    fn selected_item(&self) -> Option<Item> {
        let id = self.vault.selected.as_deref()?;

        vault_session::read(|vault| vault.get(id).cloned()).flatten()
    }

    pub(super) fn vault_form_changed(&self, cx: &App) -> bool {
        self.vault
            .form
            .as_ref()
            .is_some_and(|form| form.item(cx) != form.old)
    }

    /// Esc; `false` when nothing of the vault was open.
    pub(super) fn vault_escape(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.vault.shows_recovery_key() {
            self.fail("Write down the recovery key first");
        } else if self.vault_form_changed(cx) {
            self.ask(Confirm::DiscardItem, window, cx);
        } else if self.vault.form.take().is_some() {
            window.focus(&self.focus_handle, cx);
        } else if self.vault.auth == Some(Auth::Recover) {
            self.set_auth(Some(Auth::Unlock), window, cx);
        } else if self.vault.is_asking() {
            self.vault.stop_asking();
            window.focus(&self.focus_handle, cx);
        } else if self.vault.selected.is_some() {
            self.vault.select(None);
        } else {
            return false;
        }

        true
    }

    /// Show the password fields for `auth` (empty), or none.
    fn set_auth(&mut self, auth: Option<Auth>, window: &mut Window, cx: &mut Context<Self>) {
        let names = match auth {
            Some(Auth::Create) => ["Master password", "The same again", ""],
            Some(Auth::Recover) => ["Recovery key: ABCD-EFGH-\u{2026}", "", ""],
            Some(Auth::Change | Auth::Reset) => [
                "New master password",
                "The same again",
                "Current master password",
            ],
            _ => ["Master password", "", ""],
        };

        for (area, name) in self.vault.typed.iter().zip(names) {
            area.update(cx, |area, cx| {
                area.set_text("", cx);
                area.set_placeholder(name, cx);
            });
        }

        self.vault.auth = auth;

        let focus = match auth {
            Some(Auth::Change) => self.vault.typed[2].focus_handle(cx),
            Some(_) => self.vault.typed[0].focus_handle(cx),
            None => self.focus_handle.clone(),
        };

        window.focus(&focus, cx);
        cx.notify();
    }

    /// The password fields the vault's state calls for.
    fn wanted_auth(&mut self) -> Option<Auth> {
        let auth = self.vault.auth;

        if vault_session::is_unlocked() && !self.vault.busy {
            self.vault.asking = false;
        }

        if self.vault.busy {
            auth
        } else if vault_session::is_unlocked() {
            auth.filter(|auth| matches!(auth, Auth::Change | Auth::Reset))
        } else if !self.vault.asking {
            None
        } else if !vault_session::exists() {
            Some(Auth::Create)
        } else if auth == Some(Auth::Recover) {
            auth
        } else {
            Some(Auth::Unlock)
        }
    }

    /// Enter, or the main button.
    pub(super) fn vault_submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(auth) = self.vault.auth else {
            self.save_item(window, cx);
            return;
        };

        if self.vault.busy {
            return;
        }

        let [new, again, current] =
            [0, 1, 2].map(|index| Secret::new(self.vault.typed[index].read(cx).text()));

        if matches!(auth, Auth::Create | Auth::Reset | Auth::Change) {
            if again.is_empty() && !new.is_empty() {
                window.focus(&self.vault.typed[1].focus_handle(cx), cx);
                return;
            }

            if new != again {
                self.fail("The two passwords are not the same");
                cx.notify();
                return;
            }
        }

        // Away from the session while its key is changed on the other thread.
        let open = match auth {
            Auth::Reset | Auth::Change => match vault_session::take() {
                Some(vault) => Some(vault),
                None => return,
            },
            _ => None,
        };

        self.vault.busy = true;
        cx.notify();

        let path = aujar_vault::vault_path();
        let work = cx.background_executor().spawn(async move {
            match (auth, open) {
                (Auth::Create, _) => match Vault::create(&path, new.reveal()) {
                    Ok((vault, key)) => (Some(vault), Ok(Some(key))),
                    Err(error) => (None, Err(error.to_string())),
                },
                (Auth::Recover, _) => match Vault::open_with_recovery(&path, new.reveal()) {
                    Ok(vault) => (Some(vault), Ok(None)),
                    Err(error) => (None, Err(error.to_string())),
                },
                (_, Some(mut vault)) => {
                    let changed = if auth == Auth::Change && !vault.is_password(current.reveal()) {
                        Err("The current master password is wrong".to_owned())
                    } else {
                        vault
                            .change_password(new.reveal())
                            .map_err(|error| error.to_string())
                    };

                    (Some(vault), changed.map(|()| None))
                }
                (_, None) => match Vault::open(&path, new.reveal()) {
                    Ok(vault) => (Some(vault), Ok(None)),
                    Err(error) => (None, Err(error.to_string())),
                },
            }
        });

        cx.spawn_in(window, async move |this, cx| {
            let (vault, result) = work.await;

            let _ = this.update_in(cx, |this, window, cx| {
                this.vault.busy = false;

                if let Some(vault) = vault {
                    vault_session::unlocked(vault);
                    this.sweep_vault();
                }

                this.vault.was_unlocked = vault_session::is_unlocked();

                match result {
                    Ok(key) => {
                        if matches!(auth, Auth::Change | Auth::Reset) {
                            this.say(
                                "The master password is changed. The recovery key stays the same",
                            );
                        }

                        this.vault.recovery_key = key;

                        let next = (auth == Auth::Recover).then_some(Auth::Reset);

                        this.set_auth(next, window, cx);
                    }
                    Err(error) => {
                        this.fail(error);

                        for area in &this.vault.typed {
                            area.update(cx, |area, cx| area.select_all(cx));
                        }

                        cx.notify();
                    }
                }
            });
        })
        .detach();
    }

    // ---- Entries ---------------------------------------------------------------------------

    pub(super) fn new_item(&mut self, kind: Kind, window: &mut Window, cx: &mut Context<Self>) {
        if !self.has_vault(window, cx) || !self.may_leave(window, cx) {
            return;
        }

        self.put_away();

        self.open_item_form(
            Item {
                kind,
                ..Item::default()
            },
            window,
            cx,
        );
    }

    fn open_item_form(&mut self, old: Item, window: &mut Window, cx: &mut Context<Self>) {
        let private = |text: &str, name: &'static str, hidden: bool, cx: &mut Context<Self>| {
            let style = self.look.text_style(13., FontWeight::NORMAL, cx);
            let area = cx.new(|cx| {
                let area = TextArea::new(text, style, cx)
                    .editable(true)
                    .placeholder(name);

                if hidden {
                    area.password()
                } else {
                    area.private()
                }
            });

            cx.subscribe_in(&area, window, Self::on_field).detach();
            area
        };
        let password = private(old.password.reveal(), "Password", true, cx);
        let totp = private(
            old.totp.reveal(),
            "The key or otpauth:// address the website shows",
            true,
            cx,
        );
        let notes = private(old.notes.reveal(), "Private text", false, cx);
        let title = self.field(&old.title, "Name, for example Mail", false, window, cx);
        let username = self.field(&old.username, "Username or email", false, window, cx);
        let url = self.field(&old.url, "Website", false, window, cx);

        let labels = self.field(
            &old.labels.join(", "),
            "Tags, separated by commas",
            false,
            window,
            cx,
        );

        window.focus(&title.focus_handle(cx), cx);
        self.vault.form = Some(ItemForm {
            old,
            title,
            username,
            password,
            url,
            totp,
            notes,
            labels,
            revealed: false,
        });
        cx.notify();
    }

    pub(super) fn save_item(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(form) = &self.vault.form else {
            return;
        };
        let mut item = form.item(cx);

        if !item.totp.is_empty() && Totp::parse(item.totp.reveal()).is_none() {
            self.fail("That one-time code key is not valid: letters A to Z and digits 2 to 7");
            cx.notify();
            return;
        }

        if item.title.is_empty() {
            item.title = [item.url.as_str(), item.username.as_str(), "Untitled"]
                .into_iter()
                .find(|text| !text.is_empty())
                .unwrap_or_default()
                .to_owned();
        }

        match vault_session::change(|vault| vault.put(item, now_secs())) {
            Ok(id) => {
                self.vault.form = None;
                self.vault.select(Some(id));
                // The fields are gone; without this no key would work until the next click.
                window.focus(&self.focus_handle, cx);
                self.say("Saved in the vault");
            }
            Err(error) => self.fail(format!("Not saved: {error}")),
        }

        cx.notify();
    }

    fn generate(&mut self, cx: &mut Context<Self>) {
        let made = generate::password(20, true).map_err(|error| error.to_string());

        if let (Ok(password), Some(form)) = (&made, self.vault.form.as_mut()) {
            form.revealed = true;
            form.password.update(cx, |area, cx| {
                area.set_text(password.reveal(), cx);
                area.set_masked(false, cx);
            });
        }

        self.report(made);
        cx.notify();
    }

    pub(super) fn copy_secret(&mut self, secret: &Secret, cx: &mut Context<Self>) {
        let seconds = aujar_config::Settings::load_or_default()
            .vault
            .clear_seconds;
        let copied = vault_session::copy(secret, cx);

        if self.report(copied) {
            self.say(format!(
                "Copied. It leaves the clipboard after {seconds} seconds"
            ));
        }

        cx.notify();
    }

    pub(super) fn import_csv(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.has_vault(window, cx) {
            return;
        }

        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Import".into()),
        });

        cx.spawn_in(window, async move |this, cx| {
            let path = match chosen.await {
                Ok(Ok(Some(paths))) => paths.into_iter().next(),
                Ok(Ok(None)) => return,
                _ => None,
            };
            let _ = this.update_in(cx, |this, window, cx| {
                let imported = path
                    .ok_or_else(|| "No file dialog on this desktop".to_owned())
                    .and_then(|path| {
                        let size = std::fs::metadata(&path).map_err(|error| error.to_string())?;

                        if size.len() > import::MAX_FILE {
                            return Err("That file is too large".to_owned());
                        }

                        let text = std::fs::read_to_string(&path)
                            .map(Secret::new)
                            .map_err(|error| error.to_string())?;
                        let items = import::from_csv(text.reveal())?;
                        let counts =
                            vault_session::change(|vault| vault.import(items, now_secs()))?;

                        Ok((path, counts))
                    });

                match imported {
                    Ok((path, (added, skipped))) => {
                        this.ask(Confirm::DeleteCsv(path), window, cx);
                        this.say(format!(
                            "Imported {added} entries, {skipped} were here already"
                        ));
                    }
                    Err(error) => this.fail(format!("Nothing imported: {error}")),
                }

                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn export_csv(&mut self, cx: &mut Context<Self>) {
        let directory = aujar_config::platform::home_dir().unwrap_or_else(std::env::temp_dir);
        let chosen = cx.prompt_for_new_path(&directory, Some("aujar-passwords.csv"));

        cx.spawn(async move |this, cx| {
            let path = match chosen.await {
                Ok(Ok(Some(path))) => Some(path),
                Ok(Ok(None)) => return,
                _ => None,
            };
            let _ = this.update(cx, |this, cx| {
                let saved = path
                    .ok_or_else(|| "No file dialog on this desktop".to_owned())
                    .and_then(|path| {
                        let csv = vault_session::read(|vault| import::to_csv(vault.items()))
                            .ok_or_else(|| "The vault is locked".to_owned())?;

                        disk::write_private(&path, csv.reveal().as_bytes())
                            .map_err(|error| error.to_string())?;
                        Ok(path)
                    });

                match saved {
                    Ok(path) => this.say(format!(
                        "Exported to {}. It is not encrypted: delete it when you are done",
                        path.display()
                    )),
                    Err(error) => this.fail(format!("Not exported: {error}")),
                }

                cx.notify();
            });
        })
        .detach();
    }

    // ---- Drawing ---------------------------------------------------------------------------

    /// What the vault shows beside the list, if anything of it is open.
    pub(super) fn vault_pane(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let wanted = self.wanted_auth();

        if wanted != self.vault.auth {
            self.set_auth(wanted, window, cx);
        }

        if let Some(key) = self.vault.recovery_key.clone() {
            return Some(self.recovery_page(&key, cx));
        }

        if let Some(auth) = self.vault.auth {
            return Some(self.auth_page(auth, cx));
        }

        if let Some(form) = &self.vault.form {
            return Some(self.item_editor(form, cx));
        }

        let item = self.selected_item()?;

        Some(self.item_detail(&item, window.is_window_active(), cx))
    }

    /// A narrow centered column.
    fn column(&self) -> gpui::Div {
        div().w(px(380.)).flex().flex_col().gap_3()
    }

    fn centered(&self, column: gpui::Div) -> AnyElement {
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .items_center()
            .justify_center()
            .p_6()
            .child(column)
            .into_any_element()
    }

    fn heading(&self, text: &'static str) -> gpui::Div {
        div()
            .text_size(px(17.))
            .font_weight(FontWeight::SEMIBOLD)
            .child(text)
    }

    fn auth_page(&self, auth: Auth, cx: &mut Context<Self>) -> AnyElement {
        let (title, about, verb) = match auth {
            Auth::Create => (
                "Set up the vault",
                "Passwords and private notes are encrypted with a master password. Nobody can \
                 read them without it, so choose one you will remember: a few unrelated words \
                 work well.",
                "Create vault",
            ),
            Auth::Unlock => (
                "The vault is locked",
                "Type your master password.",
                "Unlock",
            ),
            Auth::Recover => (
                "Use the recovery key",
                "The key you were shown when the vault was made.",
                "Unlock",
            ),
            Auth::Reset => (
                "Choose a new master password",
                "The vault is open. Set a master password you will remember.",
                "Set password",
            ),
            Auth::Change => (
                "Change the master password",
                "Your recovery key stays the same.",
                "Change password",
            ),
        };
        let fields = self.vault.fields().unwrap_or_default();
        let typed = self.vault.typed[0].read(cx).text();
        let strength = (matches!(auth, Auth::Create | Auth::Reset | Auth::Change)
            && !typed.is_empty())
        .then(|| self.strength_meter(generate::strength(typed)));
        let label = if self.vault.busy {
            "One moment\u{2026}"
        } else {
            verb
        };

        self.centered(
            self.column()
                .child(self.icon("icons/lock.svg", 32., self.look.accent_ink))
                .child(self.heading(title))
                .child(self.dim(about))
                .children(
                    fields
                        .into_iter()
                        .map(|field| div().flex().child(self.boxed(field))),
                )
                .children(strength)
                .child(
                    div()
                        .flex()
                        .gap_2()
                        .child(self.button("auth", label, true).on_click(
                            cx.listener(|this, _, window, cx| this.vault_submit(window, cx)),
                        ))
                        .when(auth == Auth::Unlock, |this| {
                            this.child(self.button("recover", "Forgot it?", false).on_click(
                                cx.listener(|this, _, window, cx| {
                                    this.set_auth(Some(Auth::Recover), window, cx);
                                }),
                            ))
                        })
                        .when(auth != Auth::Unlock && !self.vault.busy, |this| {
                            this.child(self.button("auth-back", "Back", false).on_click(
                                cx.listener(|this, _, window, cx| {
                                    this.vault_escape(window, cx);
                                    cx.notify();
                                }),
                            ))
                        }),
                ),
        )
    }

    /// The new vault's recovery key, shown this once.
    fn recovery_page(&self, key: &Secret, cx: &mut Context<Self>) -> AnyElement {
        let copy = key.clone();

        self.centered(
            self.column()
                .child(self.heading("Write down your recovery key"))
                .child(self.dim(
                    "It opens the vault if you forget the master password, and is shown only \
                     now. Keep it on paper, away from this computer. Without the password and \
                     this key, your passwords cannot be recovered by anyone.",
                ))
                .child(
                    self.boxed(
                        div()
                            .text_sm()
                            .font_family(MONO)
                            .child(key.reveal().to_owned()),
                    )
                    .flex_none(),
                )
                .child(
                    div()
                        .flex()
                        .gap_2()
                        .child(self.button("key-done", "I wrote it down", true).on_click(
                            cx.listener(|this, _, _, cx| {
                                this.vault.recovery_key = None;
                                cx.notify();
                            }),
                        ))
                        .child(self.button("key-copy", "Copy", false).on_click(
                            cx.listener(move |this, _, _, cx| this.copy_secret(&copy, cx)),
                        )),
                ),
        )
    }

    fn ink(&self) -> Ink {
        let look = self.look;

        Ink {
            text: look.ink,
            dim: look.ink2,
            accent: look.accent,
            digit: look.accent_ink,
            good: look.good,
            warn: look.warn,
            bad: look.bad,
            track: rgba(look.fill2),
        }
    }

    fn strength_meter(&self, strength: Strength) -> AnyElement {
        secret_parts::strength_meter(strength, self.ink())
    }

    pub(super) fn colored(&self, text: &str) -> gpui::Div {
        secret_parts::colored(text, self.ink())
    }

    fn ring(&self, left: u64) -> AnyElement {
        secret_parts::ring(left, self.ink())
    }

    /// One field of an entry: a small label over its value, buttons at the right.
    fn value_row(
        &self,
        label: &'static str,
        value: impl IntoElement,
        buttons: Vec<AnyElement>,
        first: bool,
    ) -> gpui::Div {
        let look = self.look;

        div()
            .flex()
            .items_center()
            .gap_1()
            .px(px(14.))
            .py(px(9.))
            .when(!first, |this| {
                this.border_t_1().border_color(rgba(look.line))
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .text_size(px(10.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(look.ink3))
                            .child(label),
                    )
                    .child(div().text_size(px(14.)).child(value)),
            )
            .children(buttons)
    }

    fn item_head(&self, item: &Item, cx: &mut Context<Self>) -> AnyElement {
        let login = item.kind == Kind::Login;
        let (icon, kind) = if login {
            ("icons/key.svg", "Login")
        } else {
            ("icons/shield.svg", "Secure Note")
        };
        let head = self.detail_head(icon, kind);

        if item.trashed_at.is_some() {
            let (back, gone) = (item.id.clone(), item.id.clone());

            return head
                .child(
                    self.button("item-restore", "Restore", false)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let restored =
                                vault_session::change(|vault| vault.set_trashed(&back, None));

                            if this.report(restored) {
                                this.say("Restored");
                            }

                            cx.notify();
                        })),
                )
                .child(
                    self.danger_button("item-delete", "Delete")
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.ask(Confirm::DeleteItem(gone.clone()), window, cx);
                        })),
                )
                .into_any_element();
        }

        let (title, copied, pinned, edited, gone) = (
            item.title.clone(),
            item.clone(),
            item.clone(),
            item.clone(),
            item.id.clone(),
        );

        head.child(
            self.icon_button(
                "item-stash",
                "icons/layers.svg",
                "Send its name to the Stash",
                false,
            )
            .on_click(cx.listener(move |this, _, _, cx| this.stash(&title, cx))),
        )
        .child(
            self.icon_button("item-duplicate", "icons/duplicate.svg", "Duplicate", false)
                .on_click(cx.listener(move |this, _, _, cx| {
                    let copy = Item {
                        id: String::new(),
                        title: format!("{} (Copy)", copied.title),
                        favorite: false,
                        old_passwords: Vec::new(),
                        ..copied.clone()
                    };

                    match vault_session::change(|vault| vault.put(copy, now_secs())) {
                        Ok(id) => {
                            this.vault.select(Some(id));
                            this.say("Duplicated");
                        }
                        Err(error) => this.fail(format!("Not duplicated: {error}")),
                    }

                    cx.notify();
                })),
        )
        .child(
            self.icon_button("item-pin", "icons/pin.svg", "Pin", item.favorite)
                .on_click(cx.listener(move |this, _, _, cx| {
                    let mut item = pinned.clone();

                    item.favorite = !item.favorite;

                    let saved = vault_session::change(|vault| vault.put(item, now_secs()));

                    this.report(saved);
                    cx.notify();
                })),
        )
        .child(
            self.icon_button("item-trash", "icons/trash.svg", "Move to Trash", false)
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.ask(Confirm::TrashItem(gone.clone()), window, cx);
                })),
        )
        .child(
            self.button("item-edit", "Edit", false)
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.open_item_form(edited.clone(), window, cx);
                })),
        )
        .into_any_element()
    }

    /// The name, its tile and its website.
    fn item_name(&self, item: &Item) -> AnyElement {
        let look = self.look;
        let link = item.web_address().map(|address| {
            div()
                .id("item-link")
                .flex()
                .items_center()
                .gap(px(4.))
                .cursor_pointer()
                .text_size(px(13.))
                .text_color(rgb(look.accent_ink))
                .hover(|style| style.underline())
                .child(item.url.clone())
                .child(self.icon("icons/arrow-up-right.svg", 13., look.accent_ink))
                .on_click(move |_, _, cx| cx.open_url(&address))
        });

        div()
            .flex()
            .items_center()
            .gap_4()
            .child(self.tile(&item.title, item.kind == Kind::Note, 60.))
            .child(
                div()
                    .min_w_0()
                    .child(
                        div()
                            .text_size(px(22.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(item.title.clone()),
                    )
                    .when(item.kind == Kind::Note, |this| {
                        this.child(self.dim("Encrypted on this device"))
                    })
                    .children(link),
            )
            .into_any_element()
    }

    fn login_rows(
        &self,
        item: &Item,
        shown: bool,
        active: bool,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let copy = |id: String, secret: Secret, cx: &mut Context<Self>| {
            self.icon_button(id, "icons/copy.svg", "Copy", false)
                .on_click(cx.listener(move |this, _, _, cx| this.copy_secret(&secret, cx)))
                .into_any_element()
        };
        let mut rows: Vec<AnyElement> = Vec::new();

        if !item.username.is_empty() {
            let username = item.username.clone();
            let button = self
                .icon_button("copy-user", "icons/copy.svg", "Copy", false)
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(username.clone()));
                    this.say("Username copied");
                    cx.notify();
                }))
                .into_any_element();

            rows.push(
                self.value_row("USERNAME", item.username.clone(), vec![button], true)
                    .into_any_element(),
            );
        }

        if !item.password.is_empty() {
            let text = if shown {
                self.colored(item.password.reveal())
            } else {
                div().font_family(MONO).child("\u{2022}".repeat(14))
            };
            let value = div()
                .child(text)
                .child(self.strength_meter(generate::strength(item.password.reveal())));
            let icon = if shown {
                "icons/eye-off.svg"
            } else {
                "icons/eye.svg"
            };
            let reveal = self
                .icon_button("reveal", icon, "Show or hide", shown)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.vault.revealed = !this.vault.revealed;
                    cx.notify();
                }))
                .into_any_element();
            let button = copy("copy-password".to_owned(), item.password.clone(), cx);

            rows.push(
                self.value_row("PASSWORD", value, vec![reveal, button], rows.is_empty())
                    .into_any_element(),
            );
        }

        if let Some((code, left)) =
            Totp::parse(item.totp.reveal()).and_then(|totp| totp.code(now_secs()))
        {
            let half = code.len() / 2;
            let text = if active {
                format!("{} {}", &code[..half], &code[half..])
            } else {
                "\u{2022}".repeat(code.len())
            };
            let value = div()
                .font_family(MONO)
                .text_size(px(20.))
                .font_weight(FontWeight::MEDIUM)
                .child(text);
            let button = copy("copy-code".to_owned(), Secret::new(code), cx);

            rows.push(
                self.value_row(
                    "ONE-TIME CODE",
                    value,
                    vec![self.ring(left), button],
                    rows.is_empty(),
                )
                .into_any_element(),
            );
        }

        if shown {
            for (index, old) in item.old_passwords.iter().enumerate() {
                let button = copy(format!("copy-old-{index}"), old.password.clone(), cx);

                rows.push(
                    self.value_row(
                        "EARLIER PASSWORD",
                        self.colored(old.password.reveal()),
                        vec![button],
                        rows.is_empty(),
                    )
                    .into_any_element(),
                );
            }
        }

        rows
    }

    /// `active`: the window is the one in use. Otherwise secrets are hidden.
    fn item_detail(&self, item: &Item, active: bool, cx: &mut Context<Self>) -> AnyElement {
        let look = self.look;
        let shown = self.vault.revealed && active;
        let rows = if item.kind == Kind::Login {
            self.login_rows(item, shown, active, cx)
        } else {
            Vec::new()
        };
        let notes = (!item.notes.is_empty()).then(|| {
            let text = if active {
                item.notes.reveal().to_owned()
            } else {
                "\u{2022}".repeat(24)
            };
            let secret = item.notes.clone();

            rounded_px(div(), 12.)
                .border_1()
                .border_color(rgba(look.line2))
                .bg(rgba(look.fill))
                .px(px(14.))
                .py(px(11.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .pb_1()
                        .text_size(px(12.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(look.ink2))
                        .child(self.icon("icons/lock.svg", 13., look.ink2))
                        .child(div().flex_1().child("Encrypted Notes"))
                        .child(
                            self.icon_button("copy-notes", "icons/copy.svg", "Copy", false)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.copy_secret(&secret, cx);
                                })),
                        ),
                )
                .child(
                    div()
                        .font_family(MONO)
                        .text_size(px(13.))
                        .line_height(px(21.))
                        .child(text),
                )
        });
        let mut foot = format!("Edited {}", when::text(item.updated, now_secs()));

        if !item.labels.is_empty() {
            foot.push_str(&format!(" \u{b7} {}", item.labels.join(", ")));
        }

        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .child(self.item_head(item, cx))
            .child(
                div()
                    .id("item")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(
                        div().flex().justify_center().child(
                            div()
                                .w_full()
                                .max_w(px(560.))
                                .flex()
                                .flex_col()
                                .gap_5()
                                .px_6()
                                .py_6()
                                .child(self.item_name(item))
                                .when(!rows.is_empty(), |this| {
                                    this.child(
                                        rounded_px(div(), 12.)
                                            .overflow_hidden()
                                            .border_1()
                                            .border_color(rgba(look.line2))
                                            .bg(rgba(look.fill))
                                            .children(rows),
                                    )
                                })
                                .children(notes)
                                .children(self.references(Some(item.id.as_str()), &item.title, cx)),
                        ),
                    ),
            )
            .child(self.detail_foot(foot))
            .into_any_element()
    }

    fn item_editor(&self, form: &ItemForm, cx: &mut Context<Self>) -> AnyElement {
        let row = |label: &'static str, field: &Entity<TextArea>, buttons: Vec<AnyElement>| {
            div()
                .flex()
                .flex_col()
                .gap_1()
                .flex_shrink_0()
                .child(self.dim(label))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(self.boxed(field.clone()))
                        .children(buttons),
                )
                .into_any_element()
        };
        let mut rows = vec![row("Name", &form.title, Vec::new())];

        if form.old.kind == Kind::Login {
            let icon = if form.revealed {
                "icons/eye-off.svg"
            } else {
                "icons/eye.svg"
            };
            let typed = form.password.read(cx).text();
            let strength =
                (!typed.is_empty()).then(|| self.strength_meter(generate::strength(typed)));

            rows.push(row("Username", &form.username, Vec::new()));
            rows.push(row(
                "Password",
                &form.password,
                vec![
                    self.icon_button("form-reveal", icon, "Show or hide", form.revealed)
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Some(form) = this.vault.form.as_mut() {
                                form.revealed = !form.revealed;

                                let masked = !form.revealed;

                                for area in [&form.password, &form.totp] {
                                    area.update(cx, |area, cx| area.set_masked(masked, cx));
                                }
                            }

                            cx.notify();
                        }))
                        .into_any_element(),
                    self.button("generate", "Generate", false)
                        .on_click(cx.listener(|this, _, _, cx| this.generate(cx)))
                        .into_any_element(),
                ],
            ));
            rows.extend(strength);
            rows.push(row("Website", &form.url, Vec::new()));
            rows.push(row("One-time code key (optional)", &form.totp, Vec::new()));
        }

        rows.push(row("Private text", &form.notes, Vec::new()));
        rows.push(row("Tags", &form.labels, Vec::new()));

        let (icon, kind) = match form.old.kind {
            Kind::Login => ("icons/key.svg", "Login"),
            Kind::Note => ("icons/shield.svg", "Secure Note"),
        };

        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .child(
                self.detail_head(icon, kind)
                    .gap_2()
                    .child(
                        self.button("item-cancel", "Cancel", false)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.vault_escape(window, cx);
                                cx.notify();
                            })),
                    )
                    .child(
                        self.button("item-save", "Save", true).on_click(
                            cx.listener(|this, _, window, cx| this.save_item(window, cx)),
                        ),
                    ),
            )
            .child(
                div()
                    .id("item-form")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(
                        div().flex().justify_center().child(
                            div()
                                .w_full()
                                .max_w(px(560.))
                                .flex()
                                .flex_col()
                                .gap_3()
                                .px_6()
                                .py_5()
                                .children(rows),
                        ),
                    ),
            )
            .into_any_element()
    }
}
